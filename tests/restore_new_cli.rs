//! F16/F17 (#16, #17): restore a real CLI backup without opening the live store.
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use caskhead::{
    application::{
        BottleChange, bottle, bottle_photo, bottle_revision, change_bottle,
        create_release_with_bottle, set_bottle_photo,
    },
    domain::{
        Acquisition, Bottle, BottleContents, BottleId, BottleStatus, ReleaseDetails, ReleaseId,
    },
    media::{Photo, PhotoProcessor},
    storage,
};
use tempfile::{Builder, TempDir};

const SOURCE: &str = "private-live";
const ARCHIVE: &str = "private-backup.zip";
const TEXT_DEST: &str = "private-text-recovery";
const JSON_DEST: &str = "private-json-recovery";
const ID: BottleId = BottleId([1; 16]);

fn private_root() -> TempDir {
    Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap()
}

fn run(root: &Path, configured: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_caskhead"))
        .current_dir(root)
        .env("TMPDIR", root)
        .env("CASKHEAD_DATA_DIR", configured)
        .args(args)
        .output()
        .unwrap()
}

fn backup(root: &Path) {
    let out = run(root, SOURCE, &["backup", "--output", ARCHIVE]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
}

async fn empty_backup(root: &Path) {
    storage::open(&root.join(SOURCE))
        .await
        .unwrap()
        .close()
        .await;
    backup(root);
}

fn success(out: Output, stdout: &[u8]) {
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert_eq!(out.stdout, stdout);
    assert!(out.stderr.is_empty(), "{out:?}");
}

fn failure(root: &Path, out: Output, code: i32) -> Vec<u8> {
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    let stderr = std::str::from_utf8(&out.stderr).unwrap();
    assert!(stderr.starts_with("caskhead: "), "{out:?}");
    assert!(stderr.ends_with('\n'), "{out:?}");
    assert!(!stderr.contains(root.to_str().unwrap()), "{out:?}");
    assert!(!stderr.contains("private-"), "{out:?}");
    out.stderr
}

// Snapshot names, bytes and modes (not timestamps, since reads can update atime).
#[derive(Debug, PartialEq, Eq)]
enum Entry {
    Directory(u32),
    File(u32, Vec<u8>),
}

type Tree = BTreeMap<PathBuf, Entry>;

fn snapshot(root: &Path) -> Tree {
    fn visit(root: &Path, dir: &Path, result: &mut Tree) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let metadata = fs::symlink_metadata(&path).unwrap();
            let mode = metadata.permissions().mode() & 0o777;
            let relative = path.strip_prefix(root).unwrap().to_owned();
            if metadata.is_dir() {
                result.insert(relative, Entry::Directory(mode));
                visit(root, &path, result);
            } else {
                assert!(metadata.is_file(), "unexpected entry: {}", path.display());
                result.insert(relative, Entry::File(mode, fs::read(path).unwrap()));
            }
        }
    }
    let mut result = Tree::new();
    visit(root, root, &mut result);
    result
}

fn only_new_tree(root: &Path, before: &Tree, destination: &str) {
    let mut after = snapshot(root);
    after.retain(|path, _| !path.starts_with(destination));
    assert!(
        &after == before,
        "restore changed files outside its destination"
    );

    let dest = root.join(destination);
    let mut files = snapshot(&dest);
    assert_eq!(
        fs::symlink_metadata(&dest).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert!(matches!(
        files.remove(Path::new("caskhead.sqlite3")),
        Some(Entry::File(0o600, _))
    ));
    let photo_dir = Path::new("photos");
    assert_eq!(files.remove(photo_dir), Some(Entry::Directory(0o700)));
    assert_eq!(files.len(), 2, "only the two photo versions should remain");
    for (path, entry) in files {
        assert_eq!(path.parent(), Some(photo_dir));
        assert!(path.extension().is_some_and(|extension| extension == "png"));
        assert!(matches!(entry, Entry::File(0o600, _)));
    }
}

async fn picture(value: u8) -> Photo {
    let mut input = Vec::new();
    let mut writer = png::Encoder::new(&mut input, 2, 1).write_header().unwrap();
    writer.write_image_data(&[0, value]).unwrap();
    writer.finish().unwrap();
    PhotoProcessor::default().prepare(input).await.unwrap()
}

async fn assert_recovered(dir: &Path, expected: &[Bottle; 3], pngs: &[Vec<u8>; 2]) {
    let copy = storage::open(dir).await.unwrap();
    assert_eq!(bottle(&copy, ID).await.unwrap(), expected[2]);
    for expected in expected {
        assert_eq!(
            bottle_revision(&copy, ID, expected.revision).await.unwrap(),
            *expected
        );
    }
    for (expected, png) in expected[1..].iter().zip(pngs) {
        assert_eq!(
            bottle_photo(&copy, ID, expected.revision)
                .await
                .unwrap()
                .as_deref(),
            Some(png.as_slice())
        );
    }
    copy.close().await;
}

#[tokio::test]
async fn cli_backup_recovers_private_history_and_photos_without_the_original() {
    let dir = private_root();
    let root = dir.path();
    let live = root.join(SOURCE);
    let pool = storage::open(&live).await.unwrap();
    let original = create_release_with_bottle(
        &pool,
        ReleaseId([2; 16]),
        &ReleaseDetails {
            name: "private-synthetic-release".into(),
            ..Default::default()
        },
        ID,
        BottleContents::new(750, 750, BottleStatus::Sealed).unwrap(),
        Acquisition {
            location: Some("private-backed-up-shelf".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let first = picture(7).await;
    let second = picture(99).await;
    let pngs = [first.png().to_vec(), second.png().to_vec()];
    assert_ne!(pngs[0], pngs[1]);
    let historical = set_bottle_photo(&pool, ID, original.revision, first)
        .await
        .unwrap();
    let current = set_bottle_photo(&pool, ID, historical.revision, second)
        .await
        .unwrap();
    pool.close().await;
    backup(root);

    // The configured collection now differs from the snapshot. Restore must
    // not replace it, migrate it, or read newer data instead of the backup.
    let pool = storage::open(&live).await.unwrap();
    change_bottle(
        &pool,
        ID,
        current.revision,
        BottleChange::Acquisition(Acquisition {
            location: Some("private-live-only-shelf".into()),
            ..Default::default()
        }),
    )
    .await
    .unwrap();
    pool.close().await;
    let before = snapshot(root);
    let ignored = "private-absent-config";
    success(
        run(
            root,
            ignored,
            &["--data-dir", SOURCE, "restore", ARCHIVE, "--preview"],
        ),
        b"Backup verified; no live data was changed.\n",
    );
    assert!(snapshot(root) == before, "preview changed or left files");
    success(
        run(root, ignored, &["restore", ARCHIVE, "--preview", "--json"]),
        b"{\"verified\":true}\n",
    );
    assert!(
        snapshot(root) == before,
        "JSON preview changed or left files"
    );

    success(
        run(
            root,
            ignored,
            &[
                "--data-dir",
                SOURCE,
                "restore",
                ARCHIVE,
                "--to-new",
                TEXT_DEST,
                "--yes",
            ],
        ),
        b"Backup restored to a new directory.\n",
    );
    only_new_tree(root, &before, TEXT_DEST);

    fs::remove_dir_all(&live).unwrap();
    let before = snapshot(root);
    // An empty CASKHEAD_DATA_DIR would be rejected by normal data-dir resolution.
    success(
        run(
            root,
            "",
            &["restore", ARCHIVE, "--to-new", JSON_DEST, "--yes", "--json"],
        ),
        b"{\"restored\":true}\n",
    );
    only_new_tree(root, &before, JSON_DEST);

    let expected = [original, historical, current];
    for destination in [TEXT_DEST, JSON_DEST] {
        let path = root.join(destination);
        assert_recovered(&path, &expected, &pngs).await;
        // Cold restart after shutting down the previous independent pool.
        assert_recovered(&path, &expected, &pngs).await;
    }
    // A fresh CLI process can open the recovered collection after shutdown.
    let csv = "private-restored.csv";
    let out = run(
        root,
        JSON_DEST,
        &["export", "--format", "csv", "--output", csv],
    );
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
    let csv = fs::read_to_string(root.join(csv)).unwrap();
    assert!(csv.contains("private-synthetic-release"));
    assert!(csv.contains("private-backed-up-shelf"));
    assert!(!csv.contains("private-live-only-shelf"));
    assert!(
        !live.exists(),
        "recovery must not recreate the original collection"
    );
}

#[tokio::test]
async fn invalid_restore_modes_exit_two_without_touching_files() {
    let dir = private_root();
    let root = dir.path();
    empty_backup(root).await;
    let before = snapshot(root);
    let reject = |flags: &[&str]| {
        let mut args = vec!["restore", ARCHIVE];
        args.extend_from_slice(flags);
        let stderr = failure(root, run(root, SOURCE, &args), 2);
        assert!(snapshot(root) == before, "files changed after {flags:?}");
        stderr
    };
    // A valid backup ensures that missing confirmation or a conflicting preview
    // can't accidentally reach validation and appear to fail for the right reason.
    assert_eq!(
        reject(&["--to-new", TEXT_DEST]),
        reject(&["--to-new", JSON_DEST])
    );
    for flags in [
        &[][..],
        &["--yes"],
        &["--json"],
        &["--to-new", JSON_DEST, "--json"],
        &["--preview", "--yes"],
        &["--preview", "--json", "--json"],
        &["--preview", "--to-new", TEXT_DEST],
        &["--preview", "--to-new", TEXT_DEST, "--yes"],
        &["--preview", "--to-new", JSON_DEST, "--yes", "--json"],
        &["--yes", "--to-new"],
        &["--to-new", TEXT_DEST, "--yes", "private-extra-value"],
    ] {
        reject(flags);
    }
}

#[tokio::test]
async fn failed_restore_is_redacted_and_leaves_live_archive_and_destinations_intact() {
    let dir = private_root();
    let root = dir.path();
    empty_backup(root).await;
    let mut damaged = fs::read(root.join(ARCHIVE)).unwrap();
    damaged.truncate(damaged.len() / 2);
    let bad_text = "private-truncated-text.zip";
    let bad_json = "private-truncated-json.zip";
    fs::write(root.join(bad_text), &damaged).unwrap();
    fs::write(root.join(bad_json), &damaged).unwrap();
    let before = snapshot(root);

    let attempt = |file: &str, destination: &str, json: bool, code: i32| {
        let mut args = vec!["restore", file, "--to-new", destination, "--yes"];
        if json {
            args.push("--json");
        }
        let stderr = failure(root, run(root, SOURCE, &args), code);
        assert!(
            snapshot(root) == before,
            "failed restore changed or left files"
        );
        stderr
    };
    assert_eq!(
        attempt(bad_text, TEXT_DEST, false, 2),
        attempt(bad_json, JSON_DEST, true, 2)
    );
    assert_eq!(
        attempt("private-missing-text.zip", TEXT_DEST, false, 1),
        attempt("private-missing-json.zip", JSON_DEST, true, 1),
    );
    // A complete, valid ZIP still cannot replace even the configured live directory.
    attempt(ARCHIVE, SOURCE, false, 1);
}
