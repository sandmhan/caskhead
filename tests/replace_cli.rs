//! F16/F17 (#16, #17): replace a collection through the real binary and keep the original.
use std::{
    fs::{self, File, TryLockError},
    os::unix::fs::PermissionsExt,
    path::Path,
    process::Command,
    time::Duration,
};

use caskhead::{
    application::{bottle_photo, collection, create_release_with_bottle, set_bottle_photo},
    domain::{
        Acquisition, Bottle, BottleContents, BottleId, BottleStatus, ReleaseDetails, ReleaseId,
    },
    media::PhotoProcessor,
    storage,
};
use tempfile::TempDir;
use tokio::time::{sleep, timeout};

const ARCHIVE: &str = "private-backup.zip";
const LIVE: &str = "private-live";
const PREVIOUS: &str = "private-previous";
const CONFIGURED: &str = "private-ignored-config";
const ENV_DIR: &str = "private-ignored-env";
const EXTRAS: [(&str, &[u8]); 2] = [
    ("private-readme", b"original only\n"),
    ("private-notes/sentinel", b"original extra\x00\xff"),
];

struct Collection {
    name: &'static str,
    bottle: Bottle,
    png: Vec<u8>,
}

impl Collection {
    async fn assert_reopens(&self, dir: &Path) {
        // A read-only reopen cannot create or upgrade a missing/broken collection.
        let pool = storage::open_current_read_only(dir).await.unwrap();
        let page = collection(&pool, &Default::default()).await.unwrap();
        assert!(!page.has_more);
        let [item] = page.items.as_slice() else {
            panic!("expected exactly one purchase in {dir:?}");
        };
        assert_eq!(item.name, self.name);
        assert_eq!(item.bottle, self.bottle);
        assert_eq!(
            bottle_photo(&pool, self.bottle.id, self.bottle.revision)
                .await
                .unwrap()
                .as_deref(),
            Some(self.png.as_slice())
        );
        pool.close().await;
    }
}

struct Fixture {
    root: TempDir,
    incoming: Collection,
    original: Collection,
    archive: Vec<u8>,
}

impl Fixture {
    async fn new() -> Self {
        let mut private = tempfile::Builder::new();
        private.permissions(fs::Permissions::from_mode(0o700));
        let root = private.tempdir().unwrap();
        let path = root.path();
        let source = private.tempdir_in(path).unwrap();
        let archive = path.join(ARCHIVE);
        let incoming = seed(source.path(), "private-backed-up-rye", 7, Some(&archive)).await;
        source.close().unwrap();
        let live = path.join(LIVE);
        let original = seed(&live, "private-original-malt", 99, None).await;
        fs::create_dir(live.join("private-notes")).unwrap();
        for (name, bytes) in EXTRAS {
            fs::write(live.join(name), bytes).unwrap();
        }
        // Neither configuration source denotes a collection. Opening either by
        // mistake must not be able to produce a passing replacement.
        fs::write(path.join(CONFIGURED), b"not a collection directory").unwrap();
        Self {
            root,
            incoming,
            original,
            archive: fs::read(archive).unwrap(),
        }
    }

    fn replace(&self, json: bool) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_caskhead"));
        cmd.current_dir(self.root.path())
            .env("CASKHEAD_DATA_DIR", ENV_DIR)
            .env("TMPDIR", self.root.path())
            .args([
                "--data-dir",
                CONFIGURED,
                "restore",
                ARCHIVE,
                "--replace",
                LIVE,
                "--keep-original",
                PREVIOUS,
                "--yes",
            ]);
        if json {
            cmd.arg("--json");
        }
        cmd
    }

    async fn assert_replaced(&self) {
        let root = self.root.path();
        let live = root.join(LIVE);
        let previous = root.join(PREVIOUS);
        assert_eq!(fs::read(root.join(ARCHIVE)).unwrap(), self.archive);
        assert_eq!(
            fs::read(root.join(CONFIGURED)).unwrap(),
            b"not a collection directory"
        );
        let mut entries: Vec<_> = fs::read_dir(root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        entries.sort_unstable();
        assert_eq!(entries, [ARCHIVE, CONFIGURED, LIVE, PREVIOUS]);
        for (name, bytes) in EXTRAS {
            assert_eq!(fs::read(previous.join(name)).unwrap(), bytes);
            assert!(!live.join(name).exists());
        }
        self.incoming.assert_reopens(&live).await;
        self.original.assert_reopens(&previous).await;
    }
}

async fn seed(dir: &Path, name: &'static str, value: u8, archive: Option<&Path>) -> Collection {
    let pool = storage::open(dir).await.unwrap();
    let id = BottleId([value; 16]);
    let initial = create_release_with_bottle(
        &pool,
        ReleaseId([value + 1; 16]),
        &ReleaseDetails {
            name: name.into(),
            ..Default::default()
        },
        id,
        BottleContents::new(750, 750, BottleStatus::Sealed).unwrap(),
        Acquisition {
            location: Some(name.into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let mut input = Vec::new();
    let mut writer = png::Encoder::new(&mut input, 2, 1).write_header().unwrap();
    writer.write_image_data(&[0, value]).unwrap();
    writer.finish().unwrap();
    let photo = PhotoProcessor::default().prepare(input).await.unwrap();
    let png = photo.png().to_vec();
    let bottle = set_bottle_photo(&pool, id, initial.revision, photo)
        .await
        .unwrap();
    if let Some(archive) = archive {
        storage::backup_zip(&pool, archive).await.unwrap();
    }
    pool.close().await;
    drop(pool);

    // Wait for SQLx background pool state to release its shared lease before
    // removing the source or invoking a command that needs an exclusive lease.
    let directory = File::open(dir).unwrap();
    timeout(Duration::from_secs(5), async {
        loop {
            match directory.try_lock() {
                Ok(()) => return,
                Err(TryLockError::WouldBlock) => sleep(Duration::from_millis(10)).await,
                Err(error) => panic!("failed to probe fixture directory lease: {error}"),
            }
        }
    })
    .await
    .expect("fixture directory lease still held after closing the pool");
    Collection { name, bottle, png }
}

#[tokio::test]
async fn replace_reports_success_and_reopens_both_collections() {
    for (json, report) in [
        (
            false,
            &b"Backup restored; original collection retained.\n"[..],
        ),
        (true, &b"{\"replaced\":true}\n"[..]),
    ] {
        let fixture = Fixture::new().await;
        let out = fixture.replace(json).output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert_eq!(out.stdout, report);
        assert!(out.stderr.is_empty(), "{out:?}");
        fixture.assert_replaced().await;
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn lost_replace_confirmation_exits_one_and_keeps_both_collections() {
    use std::process::Stdio;

    for json in [false, true] {
        let fixture = Fixture::new().await;
        let full = File::options().write(true).open("/dev/full").unwrap();
        let out = fixture
            .replace(json)
            .stdout(Stdio::from(full))
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        let stderr = std::str::from_utf8(&out.stderr).unwrap();
        let warning = stderr.to_ascii_lowercase();
        assert!(warning.contains("confirmation failed"), "{out:?}");
        assert!(
            warning.contains("restored")
                || warning.contains("replaced")
                || warning.contains("replacement completed"),
            "the warning must say the switch already happened: {out:?}"
        );
        assert!(
            warning.contains("check both")
                || warning.contains("inspect both")
                || warning.contains("before retrying")
                || warning.contains("do not retry"),
            "the warning must steer the operator away from blind retry: {out:?}"
        );
        assert!(!stderr.contains("private-"), "{out:?}");
        assert!(
            !stderr.contains(fixture.root.path().to_str().unwrap()),
            "{out:?}"
        );
        // Inspect both names immediately. Do not retry a switch just because
        // its stdout confirmation was lost.
        fixture.assert_replaced().await;
    }
}
