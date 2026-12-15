//! #14 (F13/F16): schema 11 → 12, set constraints and recovery.

use std::{fs, path::Path};

use caskhead::{
    application::{BottleChange, InventoryError, change_bottle, sets},
    domain::{BottleId, collectible_set::SetId},
    storage,
};
use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use tempfile::tempdir;

const DATABASE: &str = "caskhead.sqlite3";
const SET: SetId = SetId([5; 16]);
const FIRST: BottleId = BottleId([2; 16]);
const SECOND: BottleId = BottleId([3; 16]);

async fn version(pool: &SqlitePool) -> i64 {
    sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn create_v11(dir: &Path) -> SqlitePool {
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
        include_str!("../migrations/011_infinity.sql"),
    ] {
        sqlx::raw_sql(migration).execute(&mut *tx).await.unwrap();
    }
    sqlx::raw_sql(
        "INSERT INTO release(id,name,abv_bp) VALUES (x'01010101010101010101010101010101','Source',4000);
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status) VALUES
           (x'02020202020202020202020202020202',x'01010101010101010101010101010101',750,500,'opened'),
           (x'03030303030303030303030303030303',x'01010101010101010101010101010101',700,350,'opened');
         INSERT INTO infinity(id,name,capacity_ml,revision) VALUES (x'04040404040404040404040404040404','Blend',1000,2);
         INSERT INTO infinity_entry(infinity_id,position,volume_ml,bottle_id,source_name,abv_bp)
           VALUES (x'04040404040404040404040404040404',1,100,x'02020202020202020202020202020202','Original',4000);",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    pool
}

async fn assert_prior_data(pool: &SqlitePool) {
    let bottle: (String, i64, i64) = sqlx::query_as(
        "SELECT r.name,b.capacity_ml,b.remaining_ml FROM bottle b JOIN release r ON r.id=b.release_id WHERE b.id=x'02020202020202020202020202020202'",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(bottle, ("Source".into(), 750, 500));
    let ledger: (String, i64, i64, String, i64) = sqlx::query_as(
        "SELECT i.name,i.revision,e.volume_ml,e.source_name,e.abv_bp FROM infinity i JOIN infinity_entry e ON e.infinity_id=i.id WHERE e.position=1",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(ledger, ("Blend".into(), 2, 100, "Original".into(), 4000));
}

async fn assert_slots(pool: &SqlitePool) {
    let header: (String, i64, i64, bool) = sqlx::query_as(
        "SELECT name,slot_count,revision,julianday(created_at) IS NOT NULL FROM collectible_set WHERE id=x'05050505050505050505050505050505'",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(header, ("Series".into(), 3, 2, true));
    let saved = sets::load(pool, SET).await.unwrap();
    assert_eq!(saved.active_count, 0);
    assert_eq!(saved.slots[0].bottle_id, Some(FIRST));
    assert!(saved.slots[0].archived);
    let archived: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM slot JOIN bottle ON bottle.id=slot.bottle_id WHERE bottle.archive_at IS NOT NULL",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(archived, 1);
    let slots: Vec<(i64, String, Option<Vec<u8>>)> = sqlx::query_as(
        "SELECT position,label,bottle_id FROM slot WHERE set_id=x'05050505050505050505050505050505' ORDER BY position",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(
        slots,
        vec![
            (1, "Repeated".into(), Some(vec![2; 16])),
            (2, "Repeated".into(), None),
            (3, "Empty".into(), None)
        ]
    );
}

#[tokio::test]
async fn schema_eleven_startup_snapshot_reopen_and_backup_preserve_data() {
    let live = tempdir().unwrap();
    let old = create_v11(live.path()).await;
    assert_eq!(version(&old).await, 11);
    assert_prior_data(&old).await;
    old.close().await;

    let pool = storage::open(live.path()).await.unwrap();
    assert_eq!(version(&pool).await, 12);
    assert_prior_data(&pool).await;
    let empty = sets::create(&pool, SET, "Series", &["Repeated", "Repeated", "Empty"])
        .await
        .unwrap();
    assert_eq!((empty.revision, empty.active_count), (1, 0));
    let linked = sets::change_link(&pool, SET, empty.revision, 1, Some((FIRST, 1)))
        .await
        .unwrap();
    assert_eq!((linked.revision, linked.active_count), (2, 1));
    change_bottle(&pool, FIRST, 1, BottleChange::Archive)
        .await
        .unwrap();
    assert_slots(&pool).await;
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
    assert_eq!(version(&restored).await, 11);
    assert_prior_data(&restored).await;
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM sqlite_schema WHERE type='table' AND name IN ('collectible_set','slot')")
        .fetch_one(&restored).await.unwrap();
    assert_eq!(count, 0);
    restored.close().await;
    let forward = storage::open(recovery.path()).await.unwrap();
    assert_eq!(version(&forward).await, 12);
    assert_prior_data(&forward).await;
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM collectible_set")
        .fetch_one(&forward)
        .await
        .unwrap();
    assert_eq!(count, 0);
    forward.close().await;

    let reopened = storage::open(live.path()).await.unwrap();
    assert_prior_data(&reopened).await;
    assert_slots(&reopened).await;
    let backups = tempdir().unwrap();
    let zip = backups.path().join("sets.zip");
    storage::backup_zip(&reopened, &zip).await.unwrap();
    reopened.close().await;
    live.close().unwrap();
    let copy = storage::restore_scratch(&zip, backups.path())
        .await
        .unwrap();
    let recovered = storage::open_current_read_only(copy.path()).await.unwrap();
    assert_eq!(version(&recovered).await, 12);
    assert_prior_data(&recovered).await;
    assert_slots(&recovered).await;
    recovered.close().await;
}

#[tokio::test]
async fn competing_links_only_commit_once_and_archive_restore_recomputes_completion() {
    let dir = tempdir().unwrap();
    create_v11(dir.path()).await.close().await;
    let pool = storage::open(dir.path()).await.unwrap();
    sets::create(&pool, SET, "Series", &["First", "Second"])
        .await
        .unwrap();
    assert!(matches!(
        sets::create(&pool, SET, "Do not replace", &["Different"]).await,
        Err(InventoryError::Conflict)
    ));
    let (first, second) = tokio::join!(
        sets::change_link(&pool, SET, 1, 1, Some((FIRST, 1))),
        sets::change_link(&pool, SET, 1, 2, Some((SECOND, 1))),
    );
    let (position, bottle, saved) = match (first, second) {
        (Ok(saved), Err(InventoryError::Conflict)) => (1, FIRST, saved),
        (Err(InventoryError::Conflict), Ok(saved)) => (2, SECOND, saved),
        outcome => panic!("expected one saved link and one conflict, got {outcome:?}"),
    };
    assert_eq!((saved.revision, saved.active_count), (2, 1));
    assert_eq!(saved.slots[position - 1].bottle_id, Some(bottle));
    assert!(matches!(
        sets::change_link(&pool, SET, 2, 3 - position, Some((bottle, 1))).await,
        Err(InventoryError::Conflict)
    ));
    let archived_bottle = change_bottle(&pool, bottle, 1, BottleChange::Archive)
        .await
        .unwrap();
    let archived = sets::load(&pool, SET).await.unwrap();
    assert_eq!((archived.revision, archived.active_count), (2, 0));
    assert_eq!(archived.slots[position - 1].bottle_id, Some(bottle));
    assert!(archived.slots[position - 1].archived);
    change_bottle(
        &pool,
        bottle,
        archived_bottle.revision,
        BottleChange::Restore,
    )
    .await
    .unwrap();
    assert_eq!(sets::load(&pool, SET).await.unwrap(), saved);

    let cleared = sets::change_link(&pool, SET, 2, position, None)
        .await
        .unwrap();
    assert_eq!((cleared.revision, cleared.active_count), (3, 0));
    assert!(cleared.slots.iter().all(|slot| slot.bottle_id.is_none()));
    pool.close().await;
}

#[tokio::test]
async fn failed_replacement_rolls_back_and_same_release_bottles_can_complete_a_set() {
    let dir = tempdir().unwrap();
    create_v11(dir.path()).await.close().await;
    let pool = storage::open(dir.path()).await.unwrap();
    sets::create(&pool, SET, "Series", &["Same", "Same"])
        .await
        .unwrap();
    let saved = sets::change_link(&pool, SET, 1, 1, Some((FIRST, 1)))
        .await
        .unwrap();
    sqlx::raw_sql("CREATE TRIGGER fail_revision BEFORE UPDATE ON collectible_set BEGIN SELECT RAISE(ABORT,'synthetic revision failure'); END")
        .execute(&pool).await.unwrap();
    assert!(matches!(
        sets::change_link(&pool, SET, 2, 1, Some((SECOND, 1))).await,
        Err(InventoryError::Storage(_))
    ));
    sqlx::query("DROP TRIGGER fail_revision")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;
    let pool = storage::open(dir.path()).await.unwrap();
    assert_eq!(sets::load(&pool, SET).await.unwrap(), saved);
    let full = sets::change_link(&pool, SET, 2, 2, Some((SECOND, 1)))
        .await
        .unwrap();
    assert_eq!(
        (full.revision, full.active_count, full.slot_count),
        (3, 2, 2)
    );
    assert_eq!(full.slots[0].bottle_id, Some(FIRST));
    assert_eq!(full.slots[1].bottle_id, Some(SECOND));
    assert_prior_data(&pool).await;
    pool.close().await;
}

#[tokio::test]
async fn interrupted_set_upgrade_preserves_schema_eleven_and_can_retry() {
    let dir = tempdir().unwrap();
    let pool = create_v11(dir.path()).await;
    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(include_str!("../migrations/012_collectible_set.sql"))
        .execute(&mut *tx)
        .await
        .unwrap();
    // Simulate a failure before the migration transaction commits.
    let error = sqlx::query(
        "INSERT INTO collectible_set(id,name,slot_count) VALUES (zeroblob(16),'Series',0)",
    )
    .execute(&mut *tx)
    .await
    .unwrap_err();
    assert!(
        error
            .as_database_error()
            .is_some_and(|e| e.is_check_violation())
    );
    tx.rollback().await.unwrap();
    assert_eq!(version(&pool).await, 11);
    assert_prior_data(&pool).await;
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sqlite_schema WHERE name IN ('collectible_set','set_creation','slot','slot_bottle')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 0);
    pool.close().await;
    let retried = storage::open(dir.path()).await.unwrap();
    assert_eq!(version(&retried).await, 12);
    assert_prior_data(&retried).await;
    retried.close().await;
}

#[tokio::test]
async fn set_tables_enforce_shape_bounds_uniqueness_and_foreign_keys() {
    let dir = tempdir().unwrap();
    create_v11(dir.path()).await.close().await;
    let pool = storage::open(dir.path()).await.unwrap();
    assert_eq!(version(&pool).await, 12);
    let fk: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(fk, 1);
    let strict: i64 = sqlx::query_scalar("SELECT count(*) FROM pragma_table_list WHERE name IN ('collectible_set','slot') AND strict=1").fetch_one(&pool).await.unwrap();
    assert_eq!(strict, 2);
    sqlx::raw_sql(
        "INSERT INTO collectible_set(id,name,slot_count) VALUES
           (x'05050505050505050505050505050505','Series',128),
           (x'06060606060606060606060606060606',replace(hex(zeroblob(128)),'0','é'),1);
         INSERT INTO slot(set_id,position,label,bottle_id) VALUES
           (x'05050505050505050505050505050505',1,'Same',x'02020202020202020202020202020202'),
           (x'05050505050505050505050505050505',2,'Same',NULL),
           (x'05050505050505050505050505050505',128,replace(hex(zeroblob(128)),'0','é'),NULL),
           (x'06060606060606060606060606060606',1,'Other set',x'02020202020202020202020202020202');",
    ).execute(&pool).await.unwrap();
    for statement in [
        "INSERT INTO collectible_set(id,name,slot_count) VALUES (x'01','Name',1)",
        "INSERT INTO collectible_set(id,name,slot_count) VALUES ('bad','Name',1)",
        "INSERT INTO collectible_set(id,name,slot_count) VALUES (x'07070707070707070707070707070707',' ',1)",
        "INSERT INTO collectible_set(id,name,slot_count) VALUES (x'07070707070707070707070707070707','x'||char(0),1)",
        "INSERT INTO collectible_set(id,name,slot_count) VALUES (x'07070707070707070707070707070707',replace(hex(zeroblob(129)),'0','é'),1)",
        "INSERT INTO collectible_set(id,name,slot_count) VALUES (x'07070707070707070707070707070707','Name',0)",
        "INSERT INTO collectible_set(id,name,slot_count) VALUES (x'07070707070707070707070707070707','Name',129)",
        "INSERT INTO collectible_set(id,name,slot_count,revision) VALUES (x'07070707070707070707070707070707','Name',1,0)",
        "INSERT INTO slot(set_id,position,label) VALUES (x'ffffffffffffffffffffffffffffffff',1,'Missing set')",
        "INSERT INTO slot(set_id,position,label) VALUES (x'01',1,'Bad set ID')",
        "INSERT INTO slot(set_id,position,label) VALUES (x'05050505050505050505050505050505',0,'Low')",
        "INSERT INTO slot(set_id,position,label) VALUES (x'05050505050505050505050505050505',129,'High')",
        "INSERT INTO slot(set_id,position,label) VALUES (x'05050505050505050505050505050505',1,'Duplicate position')",
        "INSERT INTO slot(set_id,position,label,bottle_id) VALUES (x'05050505050505050505050505050505',3,'Duplicate bottle',x'02020202020202020202020202020202')",
        "INSERT INTO slot(set_id,position,label,bottle_id) VALUES (x'05050505050505050505050505050505',3,'Missing bottle',x'ffffffffffffffffffffffffffffffff')",
        "INSERT INTO slot(set_id,position,label,bottle_id) VALUES (x'05050505050505050505050505050505',3,'Bad bottle ID',x'01')",
        "INSERT INTO slot(set_id,position,label) VALUES (x'05050505050505050505050505050505',3,' ')",
        "INSERT INTO slot(set_id,position,label) VALUES (x'05050505050505050505050505050505',3,'x'||char(0))",
        "INSERT INTO slot(set_id,position,label) VALUES (x'05050505050505050505050505050505',3,replace(hex(zeroblob(129)),'0','é'))",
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
