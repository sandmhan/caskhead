//! #13 (F12/F16): schema 10 → 11, ledger constraints and recovery.

use std::{fs, path::Path};

use caskhead::{
    application::{
        bottle, bottle_revision,
        infinity::{self, Change},
    },
    domain::{BottleId, infinity::InfinityId},
    storage,
};
use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use tempfile::tempdir;

const DATABASE: &str = "caskhead.sqlite3";
const BLEND: InfinityId = InfinityId([5; 16]);
const SOURCE: BottleId = BottleId([2; 16]);

async fn version(pool: &SqlitePool) -> i64 {
    sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn create_v10(dir: &Path) -> SqlitePool {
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
        include_str!("../migrations/010_flight.sql"),
    ] {
        sqlx::raw_sql(migration).execute(&mut *tx).await.unwrap();
    }
    sqlx::raw_sql("INSERT INTO release(id,name,abv_bp) VALUES (x'01010101010101010101010101010101','Original source',4000);
        INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status) VALUES
        (x'02020202020202020202020202020202',x'01010101010101010101010101010101',750,500,'opened');
        INSERT INTO flight(id,slot_count) VALUES (x'03030303030303030303030303030303',2);
        INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status) VALUES
        (x'04040404040404040404040404040404',x'01010101010101010101010101010101',700,350,'opened');
        INSERT INTO flight_item(flight_id,slot,bottle_id,rating) VALUES
        (x'03030303030303030303030303030303',1,x'02020202020202020202020202020202',0),
        (x'03030303030303030303030303030303',2,x'04040404040404040404040404040404',100);")
        .execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
    pool
}

async fn assert_flight(pool: &SqlitePool) {
    let flight: (i64, i64, i64) = sqlx::query_as("SELECT slot_count,revealed,revision FROM flight WHERE id=x'03030303030303030303030303030303'")
        .fetch_one(pool).await.unwrap();
    assert_eq!(flight, (2, 0, 1));
    let items: Vec<(i64, Vec<u8>, Option<i64>)> =
        sqlx::query_as("SELECT slot,bottle_id,rating FROM flight_item ORDER BY slot")
            .fetch_all(pool)
            .await
            .unwrap();
    assert_eq!(
        items,
        vec![(1, vec![2; 16], Some(0)), (2, vec![4; 16], Some(100))]
    );
}

async fn assert_ledger(pool: &SqlitePool) {
    assert_eq!(version(pool).await, 11);
    assert_flight(pool).await;
    let container: (String, i64, i64) =
        sqlx::query_as("SELECT name,capacity_ml,revision FROM infinity")
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(container, ("House blend".into(), 1000, 3));
    let replay = infinity::load(pool, BLEND).await.unwrap();
    assert_eq!(replay.blend.remaining_ml(), 75);
    assert_eq!(replay.blend.abv_bp().unwrap().numerator_decimal(), "4000");
    let source = bottle(pool, SOURCE).await.unwrap();
    assert_eq!(source.revision, 2);
    assert_eq!(source.contents.remaining_ml(), 400);
    let original = bottle_revision(pool, SOURCE, 1).await.unwrap();
    assert_eq!(original.contents.remaining_ml(), 500);
    type Entry = (i64, i64, Option<Vec<u8>>, Option<String>, Option<i64>, bool);
    let entries: Vec<Entry> = sqlx::query_as(
        "SELECT position,volume_ml,bottle_id,source_name,abv_bp,julianday(created_at) IS NOT NULL
         FROM infinity_entry ORDER BY position",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(
        entries,
        vec![
            (
                1,
                100,
                Some(vec![2; 16]),
                Some("Original source".into()),
                Some(4000),
                true
            ),
            (2, 25, None, None, None, true),
        ]
    );
}

#[tokio::test]
async fn schema_ten_upgrade_snapshot_and_zip_preserve_flight_and_ledger() {
    let live = tempdir().unwrap();
    let old = create_v10(live.path()).await;
    assert_eq!(version(&old).await, 10);
    assert_flight(&old).await;
    old.close().await;

    let pool = storage::open(live.path()).await.unwrap();
    assert_eq!(version(&pool).await, 11);
    assert_flight(&pool).await;
    infinity::create(&pool, BLEND, "House blend", 1000)
        .await
        .unwrap();
    infinity::change(
        &pool,
        BLEND,
        1,
        Change::Add {
            source: SOURCE,
            bottle_revision: 1,
            release_revision: 1,
            volume_ml: 100,
        },
    )
    .await
    .unwrap();
    infinity::change(&pool, BLEND, 2, Change::Withdraw { volume_ml: 25 })
        .await
        .unwrap();
    sqlx::query("UPDATE release SET name='Renamed source', revision=revision+1 WHERE id=x'01010101010101010101010101010101'")
        .execute(&pool).await.unwrap();
    assert_ledger(&pool).await;
    pool.close().await;

    let snapshots: Vec<_> = fs::read_dir(live.path())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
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
    assert_eq!(version(&restored).await, 10);
    assert_flight(&restored).await;
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM sqlite_schema WHERE type='table' AND name IN ('infinity','infinity_entry')")
        .fetch_one(&restored).await.unwrap();
    assert_eq!(count, 0);
    restored.close().await;
    let rolled_forward = storage::open(recovery.path()).await.unwrap();
    assert_eq!(version(&rolled_forward).await, 11);
    assert_flight(&rolled_forward).await;
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM infinity")
        .fetch_one(&rolled_forward)
        .await
        .unwrap();
    assert_eq!(count, 0);
    rolled_forward.close().await;

    let reopened = storage::open(live.path()).await.unwrap();
    assert_ledger(&reopened).await;
    let backups = tempdir().unwrap();
    let zip = backups.path().join("infinity.zip");
    storage::backup_zip(&reopened, &zip).await.unwrap();
    reopened.close().await;
    drop(live);
    let copy = storage::restore_scratch(&zip, backups.path())
        .await
        .unwrap();
    let recovered = storage::open_current_read_only(copy.path()).await.unwrap();
    assert_ledger(&recovered).await;
    recovered.close().await;
}

#[tokio::test]
async fn failed_migration_transaction_rolls_back_schema_and_data() {
    let dir = tempdir().unwrap();
    let pool = create_v10(dir.path()).await;
    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(include_str!("../migrations/011_infinity.sql"))
        .execute(&mut *tx)
        .await
        .unwrap();
    assert!(
        sqlx::query("INSERT INTO table_that_does_not_exist VALUES (1)")
            .execute(&mut *tx)
            .await
            .is_err()
    );
    tx.rollback().await.unwrap();
    assert_eq!(version(&pool).await, 10);
    assert_flight(&pool).await;
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sqlite_schema WHERE name IN ('infinity','infinity_entry')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 0);
    pool.close().await;
    let upgraded = storage::open(dir.path()).await.unwrap();
    assert_eq!(version(&upgraded).await, 11);
    assert_flight(&upgraded).await;
    upgraded.close().await;
}

#[tokio::test]
async fn infinity_tables_enforce_value_shape_and_references() {
    let dir = tempdir().unwrap();
    create_v10(dir.path()).await.close().await;
    let pool = storage::open(dir.path()).await.unwrap();
    assert_eq!(version(&pool).await, 11);
    let fk: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(fk, 1);
    let strict: i64 = sqlx::query_scalar("SELECT count(*) FROM pragma_table_list WHERE name IN ('infinity','infinity_entry') AND strict=1").fetch_one(&pool).await.unwrap();
    assert_eq!(strict, 2);
    sqlx::raw_sql("INSERT INTO infinity(id,name,capacity_ml) VALUES (x'05050505050505050505050505050505','Blend',4294967295);
        INSERT INTO infinity_entry(infinity_id,position,volume_ml,bottle_id,source_name,abv_bp) VALUES
        (x'05050505050505050505050505050505',1,1,x'02020202020202020202020202020202','Source',0),
        (x'05050505050505050505050505050505',2,4294967295,x'04040404040404040404040404040404','Other',10000),
        (x'05050505050505050505050505050505',3,1,NULL,NULL,NULL);")
        .execute(&pool).await.unwrap();
    for statement in [
        "INSERT INTO infinity(id,name,capacity_ml) VALUES (x'01','Blend',1)",
        "INSERT INTO infinity(id,name,capacity_ml) VALUES ('bad','Blend',1)",
        "INSERT INTO infinity(id,name,capacity_ml) VALUES (x'06060606060606060606060606060606',' ',1)",
        "INSERT INTO infinity(id,name,capacity_ml) VALUES (x'06060606060606060606060606060606','x'||char(0),1)",
        "INSERT INTO infinity(id,name,capacity_ml) VALUES (x'06060606060606060606060606060606',replace(hex(zeroblob(129)),'0','é'),1)",
        "INSERT INTO infinity(id,name,capacity_ml) VALUES (x'06060606060606060606060606060606','Blend',0)",
        "INSERT INTO infinity(id,name,capacity_ml) VALUES (x'06060606060606060606060606060606','Blend',4294967296)",
        "INSERT INTO infinity(id,name,capacity_ml,revision) VALUES (x'06060606060606060606060606060606','Blend',1,0)",
        "INSERT INTO infinity_entry(infinity_id,position,volume_ml) VALUES (x'ffffffffffffffffffffffffffffffff',1,1)",
        "INSERT INTO infinity_entry(infinity_id,position,volume_ml) VALUES (x'05050505050505050505050505050505',0,1)",
        "INSERT INTO infinity_entry(infinity_id,position,volume_ml) VALUES (x'05050505050505050505050505050505',4,0)",
        "INSERT INTO infinity_entry(infinity_id,position,volume_ml) VALUES (x'05050505050505050505050505050505',4,4294967296)",
        "INSERT INTO infinity_entry(infinity_id,position,volume_ml) VALUES (x'05050505050505050505050505050505',1,1)",
        "INSERT INTO infinity_entry(infinity_id,position,volume_ml,bottle_id,source_name,abv_bp) VALUES (x'05050505050505050505050505050505',4,1,x'ffffffffffffffffffffffffffffffff','Source',1)",
        "INSERT INTO infinity_entry(infinity_id,position,volume_ml,bottle_id,source_name,abv_bp) VALUES (x'05050505050505050505050505050505',4,1,x'02020202020202020202020202020202',NULL,1)",
        "INSERT INTO infinity_entry(infinity_id,position,volume_ml,bottle_id,source_name,abv_bp) VALUES (x'05050505050505050505050505050505',4,1,NULL,'Source',1)",
        "INSERT INTO infinity_entry(infinity_id,position,volume_ml,bottle_id,source_name,abv_bp) VALUES (x'05050505050505050505050505050505',4,1,x'02020202020202020202020202020202','Source',NULL)",
        "INSERT INTO infinity_entry(infinity_id,position,volume_ml,bottle_id,source_name,abv_bp) VALUES (x'05050505050505050505050505050505',4,1,x'02020202020202020202020202020202',' ',1)",
        "INSERT INTO infinity_entry(infinity_id,position,volume_ml,bottle_id,source_name,abv_bp) VALUES (x'05050505050505050505050505050505',4,1,x'02020202020202020202020202020202','x'||char(0),1)",
        "INSERT INTO infinity_entry(infinity_id,position,volume_ml,bottle_id,source_name,abv_bp) VALUES (x'05050505050505050505050505050505',4,1,x'02020202020202020202020202020202',replace(hex(zeroblob(129)),'0','é'),1)",
        "INSERT INTO infinity_entry(infinity_id,position,volume_ml,bottle_id,source_name,abv_bp) VALUES (x'05050505050505050505050505050505',4,1,x'02020202020202020202020202020202','Source',-1)",
        "INSERT INTO infinity_entry(infinity_id,position,volume_ml,bottle_id,source_name,abv_bp) VALUES (x'05050505050505050505050505050505',4,1,x'02020202020202020202020202020202','Source',10001)",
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
