//! #11 (F09/F16): schema 7 wishlist upgrade and its private rollback point.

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

async fn create_v7(dir: &Path) -> SqlitePool {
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
    ] {
        sqlx::raw_sql(migration).execute(&mut *tx).await.unwrap();
    }
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES (x'01010101010101010101010101010101','Synthetic release');
         INSERT INTO bottle(id,release_id,purchase_date,cost_minor,currency,capacity_ml,remaining_ml,status)
         VALUES (x'02020202020202020202020202020202',x'01010101010101010101010101010101',
                 '2024-02-29',12345,'USD',750,750,'sealed');
         INSERT INTO tasting(id,bottle_id,date,rating,nose,notes)
         VALUES (x'03030303030303030303030303030303',x'02020202020202020202020202020202',
                 '2024-02-29',0,'Citrus','Synthetic note');
         INSERT INTO tasting_tag(tasting_id,tag) VALUES
         (x'03030303030303030303030303030303','oak'),
         (x'03030303030303030303030303030303','vanilla');",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    pool
}

async fn assert_existing_data(pool: &SqlitePool) {
    let row: (String, String, i64, String, i64, String, i64, String, String) = sqlx::query_as(
        "SELECT r.name,b.purchase_date,b.cost_minor,b.currency,b.remaining_ml,t.date,t.rating,t.nose,t.notes
         FROM tasting t JOIN bottle b ON t.bottle_id=b.id JOIN release r ON b.release_id=r.id",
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
            750,
            "2024-02-29".into(),
            0,
            "Citrus".into(),
            "Synthetic note".into()
        )
    );
    let tags: Vec<String> = sqlx::query_scalar("SELECT tag FROM tasting_tag ORDER BY tag")
        .fetch_all(pool)
        .await
        .unwrap();
    assert_eq!(tags, ["oak", "vanilla"]);
}

#[tokio::test]
async fn schema_seven_upgrade_snapshot_rollback_and_reopen_preserve_data() {
    let live = tempdir().unwrap();
    let old = create_v7(live.path()).await;
    assert_eq!(version(&old).await, 7);
    assert_existing_data(&old).await;
    old.close().await;

    let upgraded = storage::open(live.path()).await.unwrap();
    assert_eq!(version(&upgraded).await, 11);
    assert_existing_data(&upgraded).await;
    sqlx::query("INSERT INTO wishlist(id,draft_name,priority) VALUES (x'04040404040404040404040404040404','Synthetic wish','normal')")
        .execute(&upgraded).await.unwrap();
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
    assert_eq!(version(&restored).await, 7);
    assert_existing_data(&restored).await;
    let tables: i64 = sqlx::query_scalar("SELECT count(*) FROM sqlite_schema WHERE type='table' AND name IN ('wishlist','wishlist_link')")
        .fetch_one(&restored).await.unwrap();
    assert_eq!(tables, 0);
    restored.close().await;

    for _ in 0..2 {
        let recovered = storage::open(recovery.path()).await.unwrap();
        assert_eq!(version(&recovered).await, 11);
        assert_existing_data(&recovered).await;
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM wishlist")
            .fetch_one(&recovered)
            .await
            .unwrap();
        assert_eq!(count, 0);
        recovered.close().await;
    }
    let restarted = storage::open(live.path()).await.unwrap();
    assert_eq!(version(&restarted).await, 11);
    assert_existing_data(&restarted).await;
    let name: String = sqlx::query_scalar("SELECT draft_name FROM wishlist")
        .fetch_one(&restarted)
        .await
        .unwrap();
    assert_eq!(name, "Synthetic wish");
    restarted.close().await;
}

#[tokio::test]
async fn upgraded_schema_enforces_wishlist_constraints_and_ordered_links() {
    let dir = tempdir().unwrap();
    create_v7(dir.path()).await.close().await;
    let pool = storage::open(dir.path()).await.unwrap();
    assert_eq!(version(&pool).await, 11);
    let fk: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(fk, 1);

    sqlx::query("INSERT INTO wishlist(id,release_id,priority,target_minor,currency,date,rarity,notes) VALUES (x'04040404040404040404040404040404',x'01010101010101010101010101010101','high',0,'USD','2024-02-29','Rare','Synthetic notes')")
        .execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO wishlist(id,draft_name,priority) VALUES (x'05050505050505050505050505050505','Draft','low')")
        .execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO wishlist(id,draft_name,priority,target_minor,currency) VALUES (x'06060606060606060606060606060606','Other','normal',12345,'EUR')")
        .execute(&pool).await.unwrap();
    for (position, link) in [
        (15_i64, "https://example.invalid/last"),
        (0, "https://example.invalid/first"),
        (1, "http://example.invalid/second"),
    ] {
        sqlx::query("INSERT INTO wishlist_link(wish_id,position,link) VALUES (x'04040404040404040404040404040404',?,?)")
            .bind(position).bind(link).execute(&pool).await.unwrap();
    }
    let links: Vec<(i64, String)> = sqlx::query_as("SELECT position,link FROM wishlist_link WHERE wish_id=x'04040404040404040404040404040404' ORDER BY position")
        .fetch_all(&pool).await.unwrap();
    assert_eq!(
        links,
        vec![
            (0, "https://example.invalid/first".into()),
            (1, "http://example.invalid/second".into()),
            (15, "https://example.invalid/last".into())
        ]
    );

    for statement in [
        "INSERT INTO wishlist(id,priority) VALUES (x'07070707070707070707070707070707','normal')",
        "INSERT INTO wishlist(id,release_id,draft_name,priority) VALUES (x'07070707070707070707070707070707',x'01010101010101010101010101010101','Both','normal')",
        "INSERT INTO wishlist(id,release_id,priority) VALUES (x'07070707070707070707070707070707',x'ffffffffffffffffffffffffffffffff','normal')",
        "INSERT INTO wishlist(id,draft_name,priority) VALUES (x'01','Draft','normal')",
        "INSERT INTO wishlist(id,draft_name,priority) VALUES (x'07070707070707070707070707070707','Draft','urgent')",
        "INSERT INTO wishlist(id,draft_name,priority,target_minor) VALUES (x'07070707070707070707070707070707','Draft','normal',0)",
        "INSERT INTO wishlist(id,draft_name,priority,currency) VALUES (x'07070707070707070707070707070707','Draft','normal','USD')",
        "INSERT INTO wishlist(id,draft_name,priority,target_minor,currency) VALUES (x'07070707070707070707070707070707','Draft','normal',-1,'USD')",
        "INSERT INTO wishlist(id,draft_name,priority,target_minor,currency) VALUES (x'07070707070707070707070707070707','Draft','normal',0,'usd')",
        "INSERT INTO wishlist(id,draft_name,priority) VALUES (x'07070707070707070707070707070707',replace(hex(zeroblob(129)),'0','é'),'normal')",
        "INSERT INTO wishlist(id,draft_name,priority,notes) VALUES (x'07070707070707070707070707070707','Draft','normal','Note' || char(0))",
        "INSERT INTO wishlist(id,draft_name,priority,date) VALUES (x'07070707070707070707070707070707','Draft','normal','2023-02-29')",
        "INSERT INTO wishlist(id,draft_name,priority,date) VALUES (x'07070707070707070707070707070707','Draft','normal','0000-01-01')",
        "INSERT INTO wishlist(id,draft_name,priority,date) VALUES (x'07070707070707070707070707070707','Draft','normal','2024-2-01')",
        "INSERT INTO wishlist_link(wish_id,position,link) VALUES (x'ffffffffffffffffffffffffffffffff',0,'https://example.invalid/')",
        "INSERT INTO wishlist_link(wish_id,position,link) VALUES (x'04040404040404040404040404040404',-1,'https://example.invalid/')",
        "INSERT INTO wishlist_link(wish_id,position,link) VALUES (x'04040404040404040404040404040404',16,'https://example.invalid/')",
        "INSERT INTO wishlist_link(wish_id,position,link) VALUES (x'04040404040404040404040404040404',2,'https://example.invalid/' || hex(zeroblob(1024)))",
        "INSERT INTO wishlist_link(wish_id,position,link) VALUES (x'04040404040404040404040404040404',0,'https://example.invalid/duplicate')",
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
