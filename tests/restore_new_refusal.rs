//! #16 (F16, N07): publication refuses existing paths and leaves inputs intact.
use caskhead::storage::{self, Error, restore_new};
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
use tempfile::tempdir;
use tokio::sync::Barrier;

#[path = "support/archive.rs"]
mod fixture;
use fixture::{DB, archive};

struct Backup {
    path: PathBuf,
    bytes: Vec<u8>,
    db: Vec<u8>,
}

impl Backup {
    async fn new(path: PathBuf, release: &str) -> Self {
        let source = tempdir().unwrap();
        let (db, schema) = populate(source.path(), release).await;
        // Build the fixture independently of the production ZIP writer.
        let bytes = archive(&db, None, |manifest| {
            manifest["schema_version"] = schema.into();
        });
        fs::write(&path, &bytes).unwrap();
        Self { path, bytes, db }
    }

    fn assert_unchanged(&self) {
        assert_eq!(fs::read(&self.path).unwrap(), self.bytes);
    }
}

async fn populate(dir: &Path, release: &str) -> (Vec<u8>, i64) {
    let pool = storage::open(dir).await.unwrap();
    sqlx::query("INSERT INTO release(id, name) VALUES(zeroblob(16), ?)")
        .bind(release)
        .execute(&pool)
        .await
        .unwrap();
    let schema = sqlx::query_scalar::<_, i64>("PRAGMA user_version")
        .fetch_one(&pool)
        .await
        .unwrap();
    pool.close().await;
    (fs::read(dir.join(DB)).unwrap(), schema)
}

fn entries(dir: &Path) -> Vec<OsString> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    names.sort_unstable();
    names
}

fn assert_redacted(error: Error, paths: &[&Path]) {
    let message = error.to_string();
    assert!(!message.trim().is_empty());
    for path in paths {
        let name = path.file_name().unwrap().to_string_lossy();
        assert!(
            !message.contains(name.as_ref()),
            "unredacted Display: {message}"
        );
    }
}

async fn refuse(backup: &Backup, destination: &Path, extra_private_paths: &[&Path]) {
    let root = backup.path.parent().unwrap();
    let before = entries(root);
    let error = restore_new(&backup.path, destination).await.unwrap_err();
    let mut private = vec![root, backup.path.as_path(), destination];
    private.extend_from_slice(extra_private_paths);
    assert_redacted(error, &private);
    backup.assert_unchanged();
    assert_eq!(
        entries(root),
        before,
        "restore left debris or replaced an entry"
    );
}

#[tokio::test]
async fn only_creates_a_new_folder_under_an_existing_parent() {
    let root = tempdir().unwrap();
    let backup = Backup::new(root.path().join("private-source.zip"), "Archived sample").await;
    let parent = root.path().join("private-parent");
    let destination = parent.join("private-restored");
    refuse(&backup, &destination, &[&parent]).await;

    let original = b"a parent path is not necessarily a directory\n";
    fs::write(&parent, original).unwrap();
    refuse(&backup, &destination, &[&parent]).await;
    assert_eq!(fs::read(&parent).unwrap(), original);
    fs::remove_file(&parent).unwrap();

    // Same ZIP and destination now succeed once the caller creates the parent.
    fs::create_dir(&parent).unwrap();
    let before = entries(root.path());
    restore_new(&backup.path, &destination).await.unwrap();
    assert_eq!(entries(root.path()), before);
    assert_eq!(entries(&parent), [destination.file_name().unwrap()]);
    assert!(fs::symlink_metadata(&destination).unwrap().is_dir());
    assert_eq!(fs::read(destination.join(DB)).unwrap(), backup.db);
    backup.assert_unchanged();
}

#[tokio::test]
async fn refuses_even_an_empty_destination_directory() {
    let root = tempdir().unwrap();
    let backup = Backup::new(root.path().join("private-source.zip"), "Archived sample").await;
    let destination = root.path().join("private-empty");
    fs::create_dir(&destination).unwrap();
    // Keep the old inode live so a remove-and-recreate cannot look unchanged.
    #[cfg(unix)]
    let original = fs::File::open(&destination).unwrap();
    refuse(&backup, &destination, &[]).await;
    assert!(fs::symlink_metadata(&destination).unwrap().is_dir());
    assert!(entries(&destination).is_empty());
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        assert_eq!(
            fs::metadata(&destination).unwrap().ino(),
            original.metadata().unwrap().ino()
        );
    }
}

#[tokio::test]
async fn refuses_an_existing_destination_file_without_overwriting_it() {
    let root = tempdir().unwrap();
    let backup = Backup::new(root.path().join("private-source.zip"), "Archived sample").await;
    let destination = root.path().join("private-file");
    let original = b"original destination file\n";
    fs::write(&destination, original).unwrap();
    refuse(&backup, &destination, &[]).await;
    assert!(fs::symlink_metadata(&destination).unwrap().is_file());
    assert_eq!(fs::read(&destination).unwrap(), original);
}

#[cfg(unix)]
#[tokio::test]
async fn refuses_a_dangling_destination_symlink_without_following_it() {
    let root = tempdir().unwrap();
    let backup = Backup::new(root.path().join("private-source.zip"), "Archived sample").await;
    let destination = root.path().join("private-alias");
    let target = Path::new("private-missing-target");
    std::os::unix::fs::symlink(target, &destination).unwrap();
    refuse(&backup, &destination, &[target]).await;
    assert_eq!(fs::read_link(&destination).unwrap(), target);
    assert_eq!(
        fs::symlink_metadata(root.path().join(target))
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::NotFound
    );
}

#[tokio::test]
async fn refuses_a_populated_current_collection_without_changing_bytes() {
    let root = tempdir().unwrap();
    let backup = Backup::new(root.path().join("private-source.zip"), "Archived sample").await;
    let destination = root.path().join("private-current-collection");
    let (original, _) = populate(&destination, "Current sample").await;
    assert_ne!(original, backup.db);
    let before = entries(&destination);
    refuse(&backup, &destination, &[]).await;
    assert_eq!(entries(&destination), before);
    assert_eq!(fs::read(destination.join(DB)).unwrap(), original);
}

#[tokio::test]
async fn corrupt_zip_leaves_no_destination_or_staging_debris() {
    let root = tempdir().unwrap();
    let mut backup = Backup::new(root.path().join("private-damaged.zip"), "Archived sample").await;
    // Truncate ZIP framing after the valid database payload, exercising cleanup
    // after extraction has been able to write data.
    backup.bytes.truncate(backup.bytes.len() - 1);
    fs::write(&backup.path, &backup.bytes).unwrap();
    let destination = root.path().join("private-unpublished");
    refuse(&backup, &destination, &[]).await;
    assert_eq!(entries(root.path()), [backup.path.file_name().unwrap()]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn competing_restores_publish_only_the_winning_archives_bytes() {
    let root = tempdir().unwrap();
    let first = Backup::new(root.path().join("private-first.zip"), "First sample").await;
    let second = Backup::new(root.path().join("private-second.zip"), "Second sample").await;
    assert_ne!(first.db, second.db);
    let destination = root.path().join("private-winner");

    let start = Arc::new(Barrier::new(2));
    let race = |backup: &Backup| {
        let (start, path, destination) = (start.clone(), backup.path.clone(), destination.clone());
        tokio::spawn(async move {
            start.wait().await;
            restore_new(&path, &destination).await
        })
    };
    let (left, right) = tokio::join!(race(&first), race(&second));
    let (winner, error) = match (left.unwrap(), right.unwrap()) {
        (Ok(()), Err(error)) => (&first, error),
        (Err(error), Ok(())) => (&second, error),
        outcomes => panic!("expected exactly one successful restore, got {outcomes:?}"),
    };
    assert!(fs::symlink_metadata(&destination).unwrap().is_dir());
    assert_eq!(fs::read(destination.join(DB)).unwrap(), winner.db);
    assert_redacted(
        error,
        &[root.path(), &first.path, &second.path, &destination],
    );
    first.assert_unchanged();
    second.assert_unchanged();
    assert_eq!(
        entries(root.path()),
        ["private-first.zip", "private-second.zip", "private-winner"]
    );
}
