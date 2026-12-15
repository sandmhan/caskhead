//! #16 (F16): replacement must refuse unsafe inputs before publication.
use caskhead::storage::{self, restore_replace};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};
use tempfile::tempdir;

#[path = "support/archive.rs"]
mod fixture;
use fixture::{DB, archive};

#[derive(Debug, PartialEq, Eq)]
enum Entry {
    Directory,
    File(Vec<u8>),
    Symlink(PathBuf),
}

// Capture names and contents, including hidden staging files and dangling links.
fn tree(root: &Path) -> BTreeMap<PathBuf, Entry> {
    fn visit(root: &Path, dir: &Path, result: &mut BTreeMap<PathBuf, Entry>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.strip_prefix(root).unwrap().to_owned();
            let kind = fs::symlink_metadata(&path).unwrap().file_type();
            let value = if kind.is_symlink() {
                Entry::Symlink(fs::read_link(&path).unwrap())
            } else if kind.is_dir() {
                visit(root, &path, result);
                Entry::Directory
            } else {
                assert!(kind.is_file());
                Entry::File(fs::read(&path).unwrap())
            };
            result.insert(name, value);
        }
    }
    let mut result = BTreeMap::new();
    visit(root, root, &mut result);
    result
}

async fn collection(dir: &Path, name: &str) -> Vec<u8> {
    let pool = storage::open(dir).await.unwrap();
    sqlx::query("INSERT INTO release(id, name) VALUES(zeroblob(16), ?)")
        .bind(name)
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;
    fs::read(dir.join(DB)).unwrap()
}

async fn setup(root: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let source = tempdir().unwrap();
    let db = collection(source.path(), "Archived sample").await;
    let zip = root.join("archive.zip");
    fs::write(&zip, archive(&db, None, |_| {})).unwrap();
    let live = root.join("live");
    let old = collection(&live, "Current sample").await;
    assert_ne!(old, db);
    fs::write(live.join("keep.txt"), b"existing private file").unwrap();
    (zip, live, root.join("previous"))
}

async fn refuse(root: &Path, zip: &Path, live: &Path, previous: &Path) -> storage::Error {
    let before = tree(root);
    let error = restore_replace(zip, live, previous).await.unwrap_err();
    assert_eq!(
        tree(root),
        before,
        "refusal changed files or left staging debris"
    );
    error
}

#[tokio::test]
async fn synthetic_archive_is_a_valid_recovery_input() {
    let root = tempdir().unwrap();
    let (zip, live, _) = setup(root.path()).await;
    let before = tree(root.path());
    let staged = storage::restore_scratch(&zip, root.path()).await.unwrap();
    assert_ne!(
        fs::read(staged.path().join(DB)).unwrap(),
        fs::read(live.join(DB)).unwrap()
    );
    drop(staged);
    assert_eq!(tree(root.path()), before);
}

#[tokio::test]
async fn corrupt_zip_does_not_publish_or_leave_a_stage() {
    let root = tempdir().unwrap();
    let (zip, live, previous) = setup(root.path()).await;
    let mut bytes = fs::read(&zip).unwrap();
    bytes.truncate(bytes.len() - 1);
    fs::write(&zip, bytes).unwrap();
    refuse(root.path(), &zip, &live, &previous).await;
    assert!(!previous.exists());
}

#[tokio::test]
async fn pending_recovery_files_are_not_checkpointed_or_discarded() {
    let root = tempdir().unwrap();
    let (zip, live, previous) = setup(root.path()).await;
    // Simulate an interrupted process by retaining the main file and the
    // committed WAL from an isolated synthetic writer, but not its handles.
    let source = tempdir().unwrap();
    let pool = storage::open(source.path()).await.unwrap();
    sqlx::query("INSERT INTO release(id, name) VALUES(zeroblob(16), 'Pending sample')")
        .execute(&pool)
        .await
        .unwrap();
    let wal = "caskhead.sqlite3-wal";
    fs::copy(source.path().join(DB), live.join(DB)).unwrap();
    assert!(fs::copy(source.path().join(wal), live.join(wal)).unwrap() > 0);
    pool.close().await;
    refuse(root.path(), &zip, &live, &previous).await;

    let pool = storage::open(&live).await.unwrap();
    let name: String = sqlx::query_scalar("SELECT name FROM release")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(name, "Pending sample");
    pool.close().await;
}

#[tokio::test]
async fn archive_under_an_alias_of_the_live_directory_is_refused() {
    let root = tempdir().unwrap();
    let (zip, live, previous) = setup(root.path()).await;
    let nested = live.join("private");
    fs::create_dir(&nested).unwrap();
    let inside = nested.join("backup.zip");
    fs::rename(zip, &inside).unwrap();
    let alias = root.path().join("outside");
    std::os::unix::fs::symlink(&nested, &alias).unwrap();
    refuse(root.path(), &alias.join("backup.zip"), &live, &previous).await;
}

#[tokio::test]
async fn open_live_pool_prevents_replacement() {
    let root = tempdir().unwrap();
    let (zip, live, previous) = setup(root.path()).await;
    let pool = storage::open(&live).await.unwrap();
    // Keep the pool open even without a transaction: a later write must not be
    // redirected into a directory already moved away from the live pathname.
    assert!(matches!(
        refuse(root.path(), &zip, &live, &previous).await,
        storage::Error::Busy
    ));
    assert!(!previous.exists());
    let name: String = sqlx::query_scalar("SELECT name FROM release")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(name, "Current sample");
    pool.close().await;
}

#[tokio::test]
async fn occupied_previous_file_or_directory_is_never_replaced() {
    for directory in [false, true] {
        let root = tempdir().unwrap();
        let (zip, live, previous) = setup(root.path()).await;
        if directory {
            fs::create_dir(&previous).unwrap();
            fs::write(previous.join("keep.txt"), b"old recovery").unwrap();
        } else {
            fs::write(&previous, b"old recovery").unwrap();
        }
        refuse(root.path(), &zip, &live, &previous).await;
    }
}

#[cfg(unix)]
#[tokio::test]
async fn dangling_or_existing_previous_symlink_is_occupied() {
    use std::os::unix::fs::symlink;
    for target in ["missing-target", "live"] {
        let root = tempdir().unwrap();
        let (zip, live, previous) = setup(root.path()).await;
        symlink(target, &previous).unwrap();
        // The name must be refused before Caskhead reads the ZIP.
        fs::write(&zip, b"not a valid ZIP").unwrap();
        assert!(matches!(
            refuse(root.path(), &zip, &live, &previous).await,
            storage::Error::Filesystem(error) if error.kind() == io::ErrorKind::AlreadyExists
        ));
    }
}

#[tokio::test]
async fn nonempty_recovery_sidecar_is_left_for_sqlite() {
    for name in ["caskhead.sqlite3-wal", "caskhead.sqlite3-journal"] {
        let root = tempdir().unwrap();
        let (zip, live, previous) = setup(root.path()).await;
        // A nonempty sidecar, even a malformed one, must not be ignored or cleaned up.
        fs::write(live.join(name), b"synthetic recovery data").unwrap();
        assert!(matches!(
            refuse(root.path(), &zip, &live, &previous).await,
            storage::Error::Invalid
        ));
        assert!(!previous.exists());
    }
}

#[tokio::test]
async fn archive_inside_original_directory_is_refused() {
    let root = tempdir().unwrap();
    let (zip, live, previous) = setup(root.path()).await;
    let nested = live.join("backups");
    fs::create_dir(&nested).unwrap();
    let archive = nested.join("archive.zip");
    fs::rename(zip, &archive).unwrap();
    refuse(root.path(), &archive, &live, &previous).await;
    assert!(!previous.exists());
}

#[tokio::test]
async fn previous_must_be_a_sibling_of_live() {
    let root = tempdir().unwrap();
    let (zip, live, _) = setup(root.path()).await;
    let other = root.path().join("other");
    fs::create_dir(&other).unwrap();
    let previous = other.join("previous");
    refuse(root.path(), &zip, &live, &previous).await;
    assert!(!previous.exists());
}

#[cfg(unix)]
#[tokio::test]
async fn live_symlink_is_not_followed() {
    use std::os::unix::fs::symlink;
    let root = tempdir().unwrap();
    let (zip, live, previous) = setup(root.path()).await;
    let real = root.path().join("real-live");
    fs::rename(&live, &real).unwrap();
    symlink("real-live", &live).unwrap();
    refuse(root.path(), &zip, &live, &previous).await;
    assert!(!previous.exists());
}

#[tokio::test]
async fn missing_or_noncollection_live_is_not_created_or_moved() {
    for case in 0..3 {
        let root = tempdir().unwrap();
        let (zip, live, previous) = setup(root.path()).await;
        fs::remove_dir_all(&live).unwrap();
        match case {
            0 => {} // Missing.
            1 => fs::write(&live, b"not a collection").unwrap(),
            2 => {
                fs::create_dir(&live).unwrap();
                fs::write(live.join("keep.txt"), b"not a database").unwrap();
            }
            _ => unreachable!(),
        }
        refuse(root.path(), &zip, &live, &previous).await;
        assert!(!previous.exists());
    }
}
