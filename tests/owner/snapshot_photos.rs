//! F16 (#8): compare independently restored snapshot state and photo inventory.
use std::{collections::BTreeSet, fs, path::Path};

use caskhead::{
    application::{InventoryError, bottle, bottle_photo, bottle_revision},
    domain::{BottleContents, BottleId, BottleStatus},
};
use sqlx::SqlitePool;

/// Check one restored snapshot, including historical photos and unreferenced files.
pub(super) async fn check(pool: &SqlitePool, dir: &Path, old: &[u8], new: Option<&[u8]>) {
    let first = BottleId([1; 16]);
    let second = BottleId([2; 16]);
    let a = bottle(pool, first).await.unwrap();
    let b = bottle(pool, second).await.unwrap();
    let full = BottleContents::new(750, 750, BottleStatus::Sealed).unwrap();
    assert_eq!(a.id, first);
    assert_eq!(b.id, second);
    assert_eq!(a.release_id, b.release_id);
    assert_eq!(a.contents, full);
    assert_eq!(b.contents, full);
    assert!(!a.archived && !b.archived);
    assert_eq!(b.revision, 1);
    assert_eq!(b.acquisition.location.as_deref(), Some("South"));
    assert_eq!(bottle_photo(pool, second, 1).await.unwrap(), None);

    let at_two = bottle_revision(pool, first, 2).await.unwrap();
    assert_eq!(at_two.id, first);
    assert_eq!(at_two.release_id, a.release_id);
    assert_eq!(at_two.revision, 2);
    assert_eq!(at_two.contents, full);
    assert!(!at_two.archived);
    assert_eq!(at_two.acquisition.location.as_deref(), Some("North"));
    assert_eq!(
        bottle_photo(pool, first, 2).await.unwrap().as_deref(),
        Some(old)
    );
    assert_eq!(a.revision, if new.is_some() { 3 } else { 2 });
    assert_eq!(
        a.acquisition.location.as_deref(),
        Some(if new.is_some() { "South" } else { "North" })
    );
    assert_eq!(
        bottle_photo(pool, first, a.revision)
            .await
            .unwrap()
            .as_deref(),
        Some(new.unwrap_or(old))
    );
    assert!(matches!(
        bottle_revision(pool, first, a.revision + 1).await,
        Err(InventoryError::Missing)
    ));

    // The database inventory must match the directory exactly, including old versions.
    let rows: Vec<(Vec<u8>, i64, String)> =
        sqlx::query_as("SELECT bottle_id, revision, relative_path FROM photo ORDER BY revision")
            .fetch_all(pool)
            .await
            .unwrap();
    let expected: Vec<(i64, &[u8])> = match new {
        Some(bytes) => vec![(2, old), (3, bytes)],
        None => vec![(2, old)],
    };
    assert_eq!(rows.len(), expected.len());
    let mut paths = BTreeSet::new();
    for ((id, revision, path), (expected_revision, bytes)) in rows.iter().zip(expected) {
        assert_eq!(id, &first.0);
        assert_eq!(*revision, expected_revision);
        let filename = path.strip_prefix("photos/").unwrap();
        assert!(filename.len() == 36 && filename.ends_with(".png"));
        assert!(
            filename[..32]
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        );
        assert!(paths.insert(filename.to_owned()));
        let file = dir.join("photos").join(filename);
        assert!(fs::symlink_metadata(&file).unwrap().file_type().is_file());
        assert_eq!(fs::read(file).unwrap(), bytes);
    }
    let actual: BTreeSet<_> = fs::read_dir(dir.join("photos"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(actual, paths, "unexpected or missing snapshot photo files");
}
