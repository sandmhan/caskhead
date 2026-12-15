//! Deliberately malformed copies of synthetic, closed databases. Rebuild both
//! CRC and manifest so tests reach the independent storage and media checks.
use caskhead::storage::{self, Error, restore_scratch};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, path::Path};
use tempfile::tempdir;

#[path = "support/archive.rs"]
mod fixture;
use fixture::{DB, archive};

const PHOTO: &str = "photos/00000000000000000000000000000000.png";

async fn rejected(dir: &Path, bytes: &[u8]) -> Error {
    let input = dir.join("copy.zip");
    fs::write(&input, bytes).unwrap();
    let error = restore_scratch(&input, dir).await.unwrap_err();
    assert_eq!(fs::read(&input).unwrap(), bytes);
    assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
    error
}

#[tokio::test]
async fn rejects_invalid_inventory_paths_headers_and_links() {
    let live = tempdir().unwrap();
    let parent = tempdir().unwrap();
    let root = parent.path();
    let pool = storage::open(live.path()).await.unwrap();
    let snapshot = storage::stage_snapshot(&pool, root).await.unwrap();
    let db = fs::read(snapshot.path().join(DB)).unwrap();
    drop(snapshot);
    let good = archive(&db, None, |_| {});
    let input = root.join("copy.zip");
    fs::write(&input, &good).unwrap();
    drop(restore_scratch(&input, root).await.unwrap());
    for bytes in [
        archive(&db, None, |m| m["format_version"] = json!(2)),
        archive(&db, None, |m| m["schema_version"] = json!(5)),
        archive(&db, None, |m| m["schema_version"] = json!(6)),
        archive(&db, None, |m| m["schema_version"] = json!(7)),
        archive(&db, None, |m| m["schema_version"] = json!(8)),
        archive(&db, None, |m| m["schema_version"] = json!(9)),
        archive(&db, None, |m| m["schema_version"] = json!(10)),
        archive(&db, None, |m| m["schema_version"] = json!(11)),
        archive(&db, None, |m| m["files"][0]["size"] = json!(1)),
        archive(&db, None, |m| {
            m["files"][0]["sha256"] = json!("0".repeat(64))
        }),
        archive(&db, None, |m| m["files"][0]["path"] = json!("../copy.zip")),
        archive(&db, None, |m| m["files"] = json!([])),
        archive(&db, Some(("../escape", b"x")), |_| {}),
        archive(&db, Some(("photos/..\\escape", b"x")), |_| {}),
        archive(&db, Some(("C:\\escape", b"x")), |_| {}),
        archive(&db, Some((PHOTO, b"orphan")), |_| {}),
        good[..good.len() - 1].to_vec(),
        good[..good.len() / 2].to_vec(),
    ] {
        assert!(matches!(rejected(root, &bytes).await, Error::InvalidBackup));
    }
    let central = good.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    // Change the central name only, set symlink mode, corrupt payload CRC,
    // claim compression, and declare a stored database larger than 2 GiB.
    for (offset, patch) in [
        (central + 46, &b"/"[..]),
        (central + 40, &0o120777u16.to_le_bytes()),
        (30 + DB.len(), b"X"),
        (8, &8u16.to_le_bytes()),
        (18, &[1, 0, 0, 128, 1, 0, 0, 128]),
    ] {
        let mut bad = good.clone();
        bad[offset..offset + patch.len()].copy_from_slice(patch);
        assert!(matches!(rejected(root, &bad).await, Error::InvalidBackup));
    }
    let alias = root.join("alias");
    fs::write(&input, &good).unwrap();
    std::os::unix::fs::symlink(&input, &alias).unwrap();
    assert!(restore_scratch(&alias, root).await.is_err());
    assert_eq!(fs::read_dir(root).unwrap().count(), 2);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM bottle")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    pool.close().await;
}

#[tokio::test]
async fn matching_manifest_does_not_excuse_bad_schema_references_or_media() {
    let parent = tempdir().unwrap();
    let root = parent.path();
    for (statement, expected_fk) in [
        ("PRAGMA user_version=5", false),
        ("PRAGMA user_version=6", false),
        ("PRAGMA user_version=7", false),
        ("PRAGMA user_version=8", false),
        ("PRAGMA user_version=9", false),
        ("PRAGMA user_version=10", false),
        ("PRAGMA user_version=11", false),
        ("CREATE TABLE unexpected(id INTEGER)", false),
        // Reject unfamiliar schema before evaluating integrity or relations from it.
        (
            "PRAGMA foreign_keys=OFF; CREATE TABLE unexpected(id BLOB REFERENCES bottle(id)); INSERT INTO unexpected VALUES(zeroblob(16))",
            false,
        ),
        (
            "PRAGMA foreign_keys=OFF; INSERT INTO release(id, name, distillery_id) VALUES(zeroblob(16),'synthetic',zeroblob(16))",
            true,
        ),
    ] {
        let live = tempdir().unwrap();
        let pool = storage::open(live.path()).await.unwrap();
        sqlx::raw_sql(statement).execute(&pool).await.unwrap();
        pool.close().await;
        let db = fs::read(live.path().join(DB)).unwrap();
        let error = rejected(root, &archive(&db, None, |_| {})).await;
        assert!(matches!(
            (expected_fk, error),
            (true, Error::ForeignKey) | (false, Error::Invalid)
        ));
    }
    let text = b"not an image";
    let db = photo_database(text, 1, 1).await;
    for photo in [
        None,
        Some((PHOTO, &text[..])),
        Some((PHOTO, &b"different"[..])),
    ] {
        assert!(matches!(
            rejected(root, &archive(&db, photo, |_| {})).await,
            Error::InvalidBackup
        ));
    }
}

async fn photo_database(bytes: &[u8], width: i64, height: i64) -> Vec<u8> {
    let live = tempdir().unwrap();
    let pool = storage::open(live.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id, name) VALUES(zeroblob(16),'synthetic');
        INSERT INTO bottle(id, release_id, capacity_ml, remaining_ml, status, revision)
        VALUES(zeroblob(16), zeroblob(16), 750, 750, 'sealed', 2)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO photo(id, bottle_id, revision, sha256, width, height)
        VALUES(zeroblob(16), zeroblob(16), 2, ?, ?, ?)",
    )
    .bind(Sha256::digest(bytes).to_vec())
    .bind(width)
    .bind(height)
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;
    fs::read(live.path().join(DB)).unwrap()
}

#[tokio::test]
async fn rejects_decodable_png_with_metadata_or_wrong_dimensions_despite_matching_hashes() {
    let mut tagged = Vec::new();
    let mut encoder = png::Encoder::new(&mut tagged, 2, 1);
    encoder
        .add_text_chunk("Comment".into(), "synthetic".into())
        .unwrap();
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[12, 34]).unwrap();
    writer.finish().unwrap();
    let clean = caskhead::media::PhotoProcessor::default()
        .prepare(tagged.clone())
        .await
        .unwrap();
    assert_eq!(clean.dimensions(), (2, 1));
    assert_ne!(clean.png(), tagged);

    // Control: the same pixels in canonical form with accurate dimensions restore.
    let parent = tempdir().unwrap();
    let root = parent.path();
    let input = root.join("copy.zip");
    let db = photo_database(clean.png(), 2, 1).await;
    fs::write(&input, archive(&db, Some((PHOTO, clean.png())), |_| {})).unwrap();
    let copy = restore_scratch(&input, root).await.unwrap();
    assert_eq!(fs::read(copy.path().join(PHOTO)).unwrap(), clean.png());
    drop(copy);

    for (bytes, width, height) in [
        (tagged.as_slice(), 2, 1),
        (clean.png(), 1, 1),
        (clean.png(), 2, 2),
    ] {
        let db = photo_database(bytes, width, height).await;
        let zip = archive(&db, Some((PHOTO, bytes)), |_| {});
        assert!(matches!(rejected(root, &zip).await, Error::InvalidBackup));
    }
}
