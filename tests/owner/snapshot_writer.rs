//! #8 (F16): hold a bottle move and replacement photo across an owner download.
use std::{fs::OpenOptions, io::Write, path::Path};

use caskhead::{
    application::set_bottle_photo,
    domain::BottleId,
    media::{Photo, PhotoProcessor},
};
use sha2::{Digest, Sha256};
use sqlx::{Sqlite, SqlitePool, Transaction};

const FIRST: BottleId = BottleId([1; 16]);
const SECOND: BottleId = BottleId([2; 16]);
const RELEASE: [u8; 16] = [0; 16];
const REPLACEMENT: [u8; 16] = 0x0303_0303_0303_4303_8303_0303_0303_0303_u128.to_be_bytes();

#[tokio::test]
async fn fixture_exposes_the_move_and_replacement_only_after_commit() {
    use caskhead::{
        application::{bottle, bottle_photo, bottle_revision},
        storage,
    };

    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let (tx, old_png, new_png) = hold(&pool, dir.path()).await;

    let before = bottle(&pool, FIRST).await.unwrap();
    assert_eq!(before.revision, 2);
    assert_eq!(before.acquisition.location.as_deref(), Some("North"));
    assert_eq!(
        bottle_photo(&pool, FIRST, 2).await.unwrap().as_deref(),
        Some(old_png.as_slice())
    );

    tx.commit().await.unwrap();

    let after = bottle(&pool, FIRST).await.unwrap();
    assert_eq!(after.revision, 3);
    assert_eq!(after.acquisition.location.as_deref(), Some("South"));
    assert_eq!(bottle_revision(&pool, FIRST, 2).await.unwrap(), before);
    assert_eq!(bottle_photo(&pool, FIRST, 2).await.unwrap(), Some(old_png));
    assert_eq!(bottle_photo(&pool, FIRST, 3).await.unwrap(), Some(new_png));
    pool.close().await;
}

/// Seed an empty WAL collection and return the open writer plus old and new PNGs.
/// Commit the writer only after the first owner download finishes.
pub(super) async fn hold(
    pool: &SqlitePool,
    dir: &Path,
) -> (Transaction<'static, Sqlite>, Vec<u8>, Vec<u8>) {
    sqlx::query("INSERT INTO release (id, name) VALUES (?, 'Cedar')")
        .bind(RELEASE)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status, location)
         VALUES (?, ?, 750, 750, 'sealed', 'North'), (?, ?, 750, 750, 'sealed', 'South')",
    )
    .bind(FIRST.0)
    .bind(RELEASE)
    .bind(SECOND.0)
    .bind(RELEASE)
    .execute(pool)
    .await
    .unwrap();
    let original = picture(7).await;
    let old_png = original.png().to_vec();
    let saved = set_bottle_photo(pool, FIRST, 1, original).await.unwrap();
    assert_eq!(saved.revision, 2);

    let replacement = picture(99).await;
    let new_png = replacement.png().to_vec();
    assert_ne!(old_png, new_png);
    let hash: [u8; 32] = Sha256::digest(&new_png).into();
    let (width, height) = replacement.dimensions();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
    let moved = sqlx::query(
        "UPDATE bottle SET location='South', revision=revision+1, updated_at=CURRENT_TIMESTAMP
         WHERE id=? AND revision=?",
    )
    .bind(FIRST.0)
    .bind(saved.revision)
    .execute(&mut *tx)
    .await
    .unwrap();
    assert_eq!(moved.rows_affected(), 1);
    sqlx::query(
        "INSERT INTO photo (id, bottle_id, revision, sha256, width, height) VALUES (?, ?, 3, ?, ?, ?)",
    )
    .bind(REPLACEMENT)
    .bind(FIRST.0)
    .bind(hash)
    .bind(width)
    .bind(height)
    .execute(&mut *tx)
    .await
    .unwrap();

    let (revision, location, stored_hash, path): (i64, String, [u8; 32], String) = sqlx::query_as(
        "SELECT b.revision, b.location, p.sha256, p.relative_path
         FROM bottle b JOIN photo p ON p.bottle_id=b.id AND p.revision=b.revision
         WHERE b.id=? AND p.id=?",
    )
    .bind(FIRST.0)
    .bind(REPLACEMENT)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_eq!(
        (revision, location.as_str(), stored_hash),
        (3, "South", hash)
    );

    // The immutable replacement is already on disk during the first download;
    // only its database reference is hidden from the snapshot until commit.
    let mut file = OpenOptions::new();
    file.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        file.mode(0o600);
    }
    file.open(dir.join(path))
        .unwrap()
        .write_all(&new_png)
        .unwrap();
    (tx, old_png, new_png)
}

async fn picture(value: u8) -> Photo {
    let mut input = Vec::new();
    let mut encoder = png::Encoder::new(&mut input, 2, 1).write_header().unwrap();
    encoder.write_image_data(&[0, value]).unwrap();
    encoder.finish().unwrap();
    PhotoProcessor::default().prepare(input).await.unwrap()
}
