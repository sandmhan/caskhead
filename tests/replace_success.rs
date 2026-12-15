//! #16 (F16, N07): replace a stopped collection and retain the whole original.
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

use caskhead::{
    application::{bottle, bottle_photo, create_release_with_bottle, set_bottle_photo},
    domain::{
        Acquisition, Bottle, BottleContents, BottleId, BottleStatus, ReleaseDetails, ReleaseId,
    },
    media::PhotoProcessor,
    storage::{self, restore_replace},
};
use sqlx::SqlitePool;

async fn seed(pool: &SqlitePool, sample: u8, name: &str) -> (Bottle, Vec<u8>) {
    let id = BottleId([sample; 16]);
    let initial = create_release_with_bottle(
        pool,
        ReleaseId([sample; 16]),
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
    writer.write_image_data(&[0, sample]).unwrap();
    writer.finish().unwrap();
    let photo = PhotoProcessor::default().prepare(input).await.unwrap();
    let png = photo.png().to_vec();
    let saved = set_bottle_photo(pool, id, initial.revision, photo)
        .await
        .unwrap();
    (saved, png)
}

// Include nested paths, even empty directories, and the exact bytes of every file.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    fn visit(root: &Path, dir: &Path, entries: &mut BTreeMap<PathBuf, Option<Vec<u8>>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let relative = path.strip_prefix(root).unwrap().to_owned();
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                entries.insert(relative, None);
                visit(root, &path, entries);
            } else {
                assert!(kind.is_file(), "unexpected entry type: {relative:?}");
                entries.insert(relative, Some(fs::read(path).unwrap()));
            }
        }
    }
    assert!(fs::symlink_metadata(root).unwrap().is_dir());
    let mut entries = BTreeMap::new();
    visit(root, root, &mut entries);
    entries
}

async fn assert_collection(dir: &Path, expected: &Bottle, png: &[u8]) {
    // Reopen without initializing or migrating either collection.
    let pool = storage::open_current_read_only(dir).await.unwrap();
    let integrity: Vec<String> = sqlx::query_scalar("PRAGMA integrity_check")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(integrity, ["ok"]);
    assert!(
        sqlx::query("PRAGMA foreign_key_check")
            .fetch_optional(&pool)
            .await
            .unwrap()
            .is_none()
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM bottle")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1, "replacement must not merge the collections");
    assert_eq!(&bottle(&pool, expected.id).await.unwrap(), expected);
    assert_eq!(
        bottle_photo(&pool, expected.id, expected.revision)
            .await
            .unwrap()
            .as_deref(),
        Some(png)
    );
    pool.close().await;
}

#[tokio::test]
async fn restore_replace_reopens_both_collections_and_retains_the_original_tree() {
    let parent = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let archive = parent.path().join("backup.zip");
    let live = parent.path().join("live");
    let previous = parent.path().join("previous");

    let source = tempfile::tempdir_in(parent.path()).unwrap();
    let pool = storage::open(source.path()).await.unwrap();
    let (archived, archived_png) = seed(&pool, 11, "Synthetic backup rye").await;
    storage::backup_zip(&pool, &archive).await.unwrap();
    pool.close().await;
    source.close().unwrap();
    let archive_bytes = fs::read(&archive).unwrap();

    let pool = storage::open(&live).await.unwrap();
    let (original, original_png) = seed(&pool, 22, "Synthetic original malt").await;
    pool.close().await;
    drop(pool); // The directory lease outlives close until the last handle drops.
    assert_ne!(archived_png, original_png);
    let sentinel = Path::new("local-notes/sentinel.txt");
    fs::create_dir(live.join(sentinel.parent().unwrap())).unwrap();
    fs::write(live.join(sentinel), b"extra local data, not in the ZIP\n").unwrap();
    let original_tree = snapshot(&live);
    assert_eq!(
        fs::symlink_metadata(&previous).unwrap_err().kind(),
        std::io::ErrorKind::NotFound
    );

    restore_replace(&archive, &live, &previous).await.unwrap();

    // Compare before reopening: SQLite can create coordination files on open.
    assert!(
        snapshot(&previous) == original_tree,
        "previous must retain every original path and file byte, including the sentinel"
    );
    assert!(fs::symlink_metadata(&live).unwrap().is_dir());
    assert_eq!(
        fs::symlink_metadata(live.join(sentinel))
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::NotFound
    );
    assert!(fs::read(&archive).unwrap() == archive_bytes, "ZIP changed");
    fs::remove_file(&archive).unwrap();

    assert_collection(&live, &archived, &archived_png).await;
    assert_collection(&previous, &original, &original_png).await;
}
