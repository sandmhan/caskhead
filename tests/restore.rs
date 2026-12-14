//! Deliberately malformed copies of synthetic, closed databases. Rebuild both
//! CRC and manifest so tests reach the independent storage and media checks.
use caskhead::storage::{self, Error, restore_scratch};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Cursor, Write},
    path::Path,
};
use tempfile::tempdir;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

const DB: &str = "caskhead.sqlite3";
const PHOTO: &str = "photos/00000000000000000000000000000000.png";

fn archive(
    db: &[u8],
    photo: Option<(&str, &[u8])>,
    edit: impl FnOnce(&mut serde_json::Value),
) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .unix_permissions(0o600);
    let mut files = vec![];
    for (name, bytes) in std::iter::once((DB, db)).chain(photo) {
        zip.start_file(name, options).unwrap();
        zip.write_all(bytes).unwrap();
        let hash = Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        files.push(json!({"path": name, "size": bytes.len(), "sha256": hash}));
    }
    let mut manifest =
        json!({"format_version": 1, "app_version": "0.1.0", "schema_version": 5, "files": files});
    edit(&mut manifest);
    zip.start_file("manifest.json", options).unwrap();
    serde_json::to_writer(&mut zip, &manifest).unwrap();
    zip.finish().unwrap().into_inner()
}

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
        archive(&db, None, |m| m["schema_version"] = json!(4)),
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
        ("PRAGMA user_version=4", false),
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
    let text = b"not an image";
    sqlx::query(
        "INSERT INTO photo(id, bottle_id, revision, sha256, width, height)
        VALUES(zeroblob(16), zeroblob(16), 2, ?, 1, 1)",
    )
    .bind(Sha256::digest(text).to_vec())
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;
    let db = fs::read(live.path().join(DB)).unwrap();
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
