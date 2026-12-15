//! #13 (F11/F16): schema 9 → 10, flight constraints, rollback and ZIP recovery.

use std::{fs, path::Path};

use caskhead::storage;
use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use tempfile::tempdir;

const DATABASE: &str = "caskhead.sqlite3";

async fn version(pool: &SqlitePool) -> i64 {
    sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn create_v9(dir: &Path) -> SqlitePool {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(dir.join(DATABASE))
                .create_if_missing(true)
                .foreign_keys(true)
                .journal_mode(SqliteJournalMode::Wal),
        )
        .await
        .unwrap();
    let mut tx = pool.begin().await.unwrap();
    for migration in [
        include_str!("../migrations/001_distillery.sql"),
        include_str!("../migrations/002_origin.sql"),
        include_str!("../migrations/003_inventory.sql"),
        include_str!("../migrations/004_metadata.sql"),
        include_str!("../migrations/005_photo.sql"),
        include_str!("../migrations/006_barcode.sql"),
        include_str!("../migrations/007_tasting.sql"),
        include_str!("../migrations/008_wishlist.sql"),
        include_str!("../migrations/009_wishlist_conversion.sql"),
    ] {
        sqlx::raw_sql(migration).execute(&mut *tx).await.unwrap();
    }
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES (x'01010101010101010101010101010101','Synthetic release');
         INSERT INTO bottle(id,release_id,purchase_date,cost_minor,currency,capacity_ml,remaining_ml,status) VALUES
         (x'02020202020202020202020202020202',x'01010101010101010101010101010101','2024-02-29',12345,'USD',750,500,'opened'),
         (x'03030303030303030303030303030303',x'01010101010101010101010101010101',NULL,NULL,NULL,700,350,'opened');
         INSERT INTO tasting(id,bottle_id,date,rating,notes)
         VALUES (x'04040404040404040404040404040404',x'02020202020202020202020202020202','2024-02-29',80,'Synthetic note');
         INSERT INTO wishlist(id,release_id,priority) VALUES (x'05050505050505050505050505050505',x'01010101010101010101010101010101','normal');
         INSERT INTO wishlist_link(wish_id,position,link) VALUES (x'05050505050505050505050505050505',0,'https://example.invalid/');
         INSERT INTO wishlist_conversion(wish_id,bottle_id) VALUES (x'05050505050505050505050505050505',x'02020202020202020202020202020202');",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    pool
}

async fn assert_existing_data(pool: &SqlitePool) {
    let row: (String, String, i64, String, i64, i64, String, String, String) = sqlx::query_as(
        "SELECT r.name,b.purchase_date,b.cost_minor,b.currency,b.remaining_ml,t.rating,t.notes,w.priority,l.link
         FROM wishlist_conversion c JOIN wishlist w ON w.id=c.wish_id
         JOIN wishlist_link l ON l.wish_id=w.id JOIN bottle b ON b.id=c.bottle_id
         JOIN release r ON r.id=b.release_id JOIN tasting t ON t.bottle_id=b.id",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        row,
        (
            "Synthetic release".into(),
            "2024-02-29".into(),
            12345,
            "USD".into(),
            500,
            80,
            "Synthetic note".into(),
            "normal".into(),
            "https://example.invalid/".into()
        )
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM bottle")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(count, 2);
}

#[tokio::test]
async fn schema_nine_upgrade_reopen_snapshot_and_zip_preserve_data() {
    let live = tempdir().unwrap();
    let old = create_v9(live.path()).await;
    assert_eq!(version(&old).await, 9);
    assert_existing_data(&old).await;
    old.close().await;

    let upgraded = storage::open(live.path()).await.unwrap();
    assert_eq!(version(&upgraded).await, 12);
    assert_existing_data(&upgraded).await;
    sqlx::raw_sql(
        "INSERT INTO flight(id,slot_count) VALUES (x'06060606060606060606060606060606',2);
         INSERT INTO flight_item(flight_id,slot,bottle_id,rating) VALUES
         (x'06060606060606060606060606060606',1,x'02020202020202020202020202020202',0),
         (x'06060606060606060606060606060606',2,x'03030303030303030303030303030303',100);",
    )
    .execute(&upgraded)
    .await
    .unwrap();
    upgraded.close().await;

    let snapshots: Vec<_> = fs::read_dir(live.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("pre-upgrade-")
        })
        .collect();
    assert_eq!(snapshots.len(), 1);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for path in [&snapshots[0], &snapshots[0].join("snapshot.sqlite3")] {
            assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
        }
    }
    let recovery = tempdir().unwrap();
    fs::copy(
        snapshots[0].join("snapshot.sqlite3"),
        recovery.path().join(DATABASE),
    )
    .unwrap();
    let restored = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(recovery.path().join(DATABASE))
                .read_only(true),
        )
        .await
        .unwrap();
    assert_eq!(version(&restored).await, 9);
    assert_existing_data(&restored).await;
    let tables: i64 = sqlx::query_scalar("SELECT count(*) FROM sqlite_schema WHERE type='table' AND name IN ('flight','flight_item')")
        .fetch_one(&restored).await.unwrap();
    assert_eq!(tables, 0);
    restored.close().await;

    let reopened = storage::open(live.path()).await.unwrap();
    assert_current_data(&reopened).await;

    let backups = tempdir().unwrap();
    let zip = backups.path().join("flight.zip");
    storage::backup_zip(&reopened, &zip).await.unwrap();
    reopened.close().await;
    drop(live);

    let copy = storage::restore_scratch(&zip, backups.path())
        .await
        .unwrap();
    let recovered = storage::open_current_read_only(copy.path()).await.unwrap();
    assert_current_data(&recovered).await;
    recovered.close().await;
}

async fn assert_current_data(pool: &SqlitePool) {
    assert_eq!(version(pool).await, 12);
    assert_existing_data(pool).await;
    let flight: (i64, i64, i64, String) = sqlx::query_as("SELECT slot_count,revealed,revision,created_at FROM flight WHERE id=x'06060606060606060606060606060606'")
        .fetch_one(pool).await.unwrap();
    assert_eq!((flight.0, flight.1, flight.2), (2, 0, 1));
    let valid_timestamp: i64 = sqlx::query_scalar("SELECT julianday(?) IS NOT NULL")
        .bind(&flight.3)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(valid_timestamp, 1);
    let items: Vec<(i64, Vec<u8>, Option<i64>)> =
        sqlx::query_as("SELECT slot,bottle_id,rating FROM flight_item ORDER BY slot")
            .fetch_all(pool)
            .await
            .unwrap();
    assert_eq!(
        items,
        vec![(1, vec![2; 16], Some(0)), (2, vec![3; 16], Some(100))]
    );
}

#[tokio::test]
async fn upgraded_flight_schema_enforces_strict_constraints_and_foreign_keys() {
    let dir = tempdir().unwrap();
    create_v9(dir.path()).await.close().await;
    let pool = storage::open(dir.path()).await.unwrap();
    assert_eq!(version(&pool).await, 12);
    let fk: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(fk, 1);
    let strict: i64 = sqlx::query_scalar("SELECT count(*) FROM pragma_table_list WHERE name IN ('flight','flight_item') AND strict=1")
        .fetch_one(&pool).await.unwrap();
    assert_eq!(strict, 2);
    sqlx::raw_sql("INSERT INTO flight(id,slot_count) VALUES (x'06060606060606060606060606060606',2), (x'07070707070707070707070707070707',24);
        INSERT INTO flight_item(flight_id,slot,bottle_id,rating) VALUES (x'06060606060606060606060606060606',1,x'02020202020202020202020202020202',NULL), (x'07070707070707070707070707070707',24,x'02020202020202020202020202020202',100);")
        .execute(&pool).await.unwrap();
    for statement in [
        "INSERT INTO flight(id,slot_count) VALUES (x'01',2)",
        "INSERT INTO flight(id,slot_count) VALUES ('not a blob',2)",
        "INSERT INTO flight(id,slot_count) VALUES (x'08080808080808080808080808080808',1)",
        "INSERT INTO flight(id,slot_count) VALUES (x'08080808080808080808080808080808',25)",
        "INSERT INTO flight(id,slot_count) VALUES (x'08080808080808080808080808080808','invalid')",
        "INSERT INTO flight(id,slot_count,revealed) VALUES (x'08080808080808080808080808080808',2,-1)",
        "INSERT INTO flight(id,slot_count,revealed) VALUES (x'08080808080808080808080808080808',2,2)",
        "INSERT INTO flight(id,slot_count,revision) VALUES (x'08080808080808080808080808080808',2,0)",
        "INSERT INTO flight(id,slot_count) VALUES (x'06060606060606060606060606060606',2)",
        "INSERT INTO flight_item(flight_id,slot,bottle_id) VALUES (x'ffffffffffffffffffffffffffffffff',1,x'02020202020202020202020202020202')",
        "INSERT INTO flight_item(flight_id,slot,bottle_id) VALUES (x'06060606060606060606060606060606',2,x'ffffffffffffffffffffffffffffffff')",
        "INSERT INTO flight_item(flight_id,slot,bottle_id) VALUES (x'06060606060606060606060606060606',0,x'03030303030303030303030303030303')",
        "INSERT INTO flight_item(flight_id,slot,bottle_id) VALUES (x'06060606060606060606060606060606',25,x'03030303030303030303030303030303')",
        "INSERT INTO flight_item(flight_id,slot,bottle_id,rating) VALUES (x'06060606060606060606060606060606',2,x'03030303030303030303030303030303',-1)",
        "INSERT INTO flight_item(flight_id,slot,bottle_id,rating) VALUES (x'06060606060606060606060606060606',2,x'03030303030303030303030303030303',101)",
        "INSERT INTO flight_item(flight_id,slot,bottle_id,rating) VALUES (x'06060606060606060606060606060606',2,x'03030303030303030303030303030303','invalid')",
        "INSERT INTO flight_item(flight_id,slot,bottle_id) VALUES (x'06060606060606060606060606060606',1,x'03030303030303030303030303030303')",
        "INSERT INTO flight_item(flight_id,slot,bottle_id) VALUES (x'06060606060606060606060606060606',2,x'02020202020202020202020202020202')",
    ] {
        assert!(
            sqlx::query(statement).execute(&pool).await.is_err(),
            "accepted {statement}"
        );
    }
    let violations: Vec<(String, i64, String, i64)> = sqlx::query_as("PRAGMA foreign_key_check")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert!(violations.is_empty());
    pool.close().await;
}
