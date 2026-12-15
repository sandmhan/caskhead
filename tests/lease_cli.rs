//! F16: a live-store lease must guard the real CLI before any storage I/O.
#![cfg(unix)]

use std::{
    collections::BTreeMap,
    fs::{self, File, TryLockError},
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

const BIN: &str = env!("CARGO_BIN_EXE_caskhead");
const DEADLINE: Duration = Duration::from_secs(15);

struct Fixture(tempfile::TempDir);
impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let path = root.path();
        fs::DirBuilder::new()
            .mode(0o700)
            .create(path.join("private-live"))
            .unwrap();
        Self(root)
    }
    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(BIN);
        cmd.current_dir(self.0.path())
            .env("CASKHEAD_DATA_DIR", self.0.path().join("private-live"))
            .env("TMPDIR", self.0.path())
            .args(args);
        cmd
    }
    fn directory(&self) -> File {
        File::open(self.0.path().join("private-live")).unwrap()
    }
    fn lock(&self) -> File {
        let dir = self.directory();
        dir.try_lock().unwrap();
        dir
    }
}

// Reap even on panic or timeout, including a pre-fix server that keeps running.
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn run(fixture: &Fixture, args: &[&str]) -> Output {
    let mut child = fixture
        .command(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + DEADLINE;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return child.wait_with_output().unwrap(),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
            result => {
                drop(Process(child));
                panic!("command failed to exit: {args:?} {result:?}");
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Entry {
    Dir(u32),
    File(u32, Vec<u8>),
}
fn snapshot(fixture: &tempfile::TempDir) -> BTreeMap<PathBuf, Entry> {
    let root = fixture.path();
    fn walk(root: &Path, dir: &Path, entries: &mut BTreeMap<PathBuf, Entry>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let meta = fs::symlink_metadata(&path).unwrap();
            let mode = meta.permissions().mode() & 0o777;
            let relative = path.strip_prefix(root).unwrap().to_owned();
            if meta.is_dir() {
                entries.insert(relative, Entry::Dir(mode));
                walk(root, &path, entries);
            } else {
                assert!(meta.is_file());
                entries.insert(relative, Entry::File(mode, fs::read(path).unwrap()));
            }
        }
    }
    let mut entries = BTreeMap::new();
    walk(root, root, &mut entries);
    entries
}

fn refused(fixture: &Fixture, args: &[&str]) {
    let before = snapshot(&fixture.0);
    let out = run(fixture, args);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    let stderr = std::str::from_utf8(&out.stderr).unwrap();
    assert!(stderr.contains("data directory is locked"), "{out:?}");
    assert!(stderr.contains("retry"), "{out:?}");
    assert!(!stderr.contains("private-"), "{out:?}");
    assert!(
        !stderr.contains(fixture.0.path().to_str().unwrap()),
        "{out:?}"
    );
    assert_eq!(snapshot(&fixture.0), before, "refused command wrote files");
}

fn success(out: Output) {
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
}

fn start_initialized(fixture: &Fixture) -> Process {
    let mut server = Process(
        fixture
            .command(&["serve", "--port", "0"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + DEADLINE;
    loop {
        assert!(
            server.0.try_wait().unwrap().is_none(),
            "server exited during startup"
        );
        // Once list succeeds, migrations completed and the server is usable.
        if run(fixture, &["collection", "list"]).status.success() {
            return server;
        }
        assert!(Instant::now() < deadline, "server failed to initialize");
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn exclusive_directory_lease_stops_serve_before_initialization_and_allows_retry() {
    let fixture = Fixture::new();
    let lock = fixture.lock();
    refused(&fixture, &["serve", "--port", "0"]);
    assert!(
        !fixture
            .0
            .path()
            .join("private-live/caskhead.sqlite3")
            .exists()
    );
    drop(lock);
    let server = start_initialized(&fixture);
    assert!(matches!(
        fixture.directory().try_lock(),
        Err(TryLockError::WouldBlock)
    ));
    drop(server);
    drop(fixture.lock());
    success(run(&fixture, &["collection", "list"]));
}

#[test]
fn exclusive_directory_lease_refuses_live_commands_but_not_restore() {
    let fixture = Fixture::new();
    drop(start_initialized(&fixture));
    success(run(
        &fixture,
        &["backup", "--output", "private-existing.zip"],
    ));
    success(run(
        &fixture,
        &["export", "--format=csv", "--output=private-input.csv"],
    ));
    let lock = fixture.lock();
    for args in [
        &["collection", "list"][..],
        &["collection", "stats", "--json"],
        &["wishlist", "list"],
        &["tasting", "generate", "--count=2"],
        &["backup", "--output=private-refused.zip", "--json"],
        &[
            "export",
            "--format=json",
            "--output=private-refused.json",
            "--json",
        ],
        &["import", "private-input.csv", "--format=csv", "--preview"],
        &[
            "import",
            "private-input.csv",
            "--format=csv",
            "--duplicates=reject",
            "--yes",
        ],
        &[
            "collection",
            "add",
            "--name",
            "private-synthetic",
            "--capacity-ml",
            "750",
            "--yes",
        ],
    ] {
        refused(&fixture, args);
    }
    let before = snapshot(&fixture.0);
    let preview = run(&fixture, &["restore", "private-existing.zip", "--preview"]);
    assert_eq!(
        preview.stdout,
        b"Backup verified; no live data was changed.\n"
    );
    success(preview);
    assert_eq!(snapshot(&fixture.0), before, "preview changed files");

    let recovery = run(
        &fixture,
        &[
            "restore",
            "private-existing.zip",
            "--to-new=private-recovered",
            "--yes",
            "--json",
        ],
    );
    assert_eq!(recovery.stdout, b"{\"restored\":true}\n");
    success(recovery);
    success(run(
        &fixture,
        &["--data-dir=private-recovered", "collection", "list"],
    ));
    let mut after = snapshot(&fixture.0);
    after.retain(|path, _| !path.starts_with("private-recovered"));
    assert_eq!(
        after, before,
        "recovery changed files outside the new directory"
    );
    drop(lock);
    success(run(&fixture, &["collection", "list"]));
    success(run(
        &fixture,
        &["backup", "--output", "private-refused.zip"],
    ));
    success(run(
        &fixture,
        &[
            "collection",
            "add",
            "--name",
            "private-synthetic",
            "--capacity-ml",
            "750",
            "--yes",
        ],
    ));
    let listing = run(&fixture, &["collection", "list"]);
    assert!(String::from_utf8_lossy(&listing.stdout).contains("private-synthetic"));
    success(listing);
}
