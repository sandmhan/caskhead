//! #11 (F08/F16): upgrade a real schema 6 collection and retain its rollback point.

use std::{fs, path::Path};

use caskhead::storage;
use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use tempfile::tempdir;

const DATABASE: &str = "caskhead.sqlite3";
const INVENTORY: &str = "SELECT r.name, b.purchase_date, b.cost_minor, b.currency, b.location, \
    b.remaining_ml, h.remaining_ml, c.gtin14, c.package_ml \
    FROM release r JOIN bottle b ON b.release_id=r.id \
    JOIN bottle_history h ON h.bottle_id=b.id AND h.revision=1 \
    JOIN barcode c ON c.release_id=r.id";
type Inventory = (String, String, i64, String, String, i64, i64, String, i64);

async fn version(pool: &SqlitePool) -> i64 {
    sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn assert_inventory(pool: &SqlitePool) {
    let actual: Inventory = sqlx::query_as(INVENTORY).fetch_one(pool).await.unwrap();
    assert_eq!(
        actual,
        (
            "Synthetic release".into(),
            "2024-02-29".into(),
            12345,
            "USD".into(),
            "Cabinet".into(),
            500,
            750,
            "00012345678905".into(),
            750,
        )
    );
}

async fn create_v6(dir: &Path) -> SqlitePool {
    // Replay the real historical migrations, rather than relabelling a new DB.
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
    ] {
        sqlx::raw_sql(migration).execute(&mut *tx).await.unwrap();
    }
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES (x'01010101010101010101010101010101','Synthetic release');
         INSERT INTO bottle(id,release_id,purchase_date,cost_minor,currency,location,capacity_ml,remaining_ml,status)
         VALUES (x'02020202020202020202020202020202',x'01010101010101010101010101010101',
                 '2024-02-29',12345,'USD','Cabinet',750,750,'sealed');
         UPDATE bottle SET remaining_ml=500,status='opened',revision=2;
         INSERT INTO barcode(gtin14,release_id,package_ml)
         VALUES ('00012345678905',x'01010101010101010101010101010101',750);",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    pool
}

#[tokio::test]
async fn schema_six_upgrade_preserves_inventory_and_private_rollback_point() {
    let live = tempdir().unwrap();
    let old = create_v6(live.path()).await;
    assert_eq!(version(&old).await, 6);
    assert_inventory(&old).await;
    old.close().await;

    let upgraded = storage::open(live.path()).await.unwrap();
    assert_eq!(version(&upgraded).await, 10);
    assert_inventory(&upgraded).await;
    sqlx::query("INSERT INTO tasting(id,bottle_id,date,rating,nose) VALUES (x'03030303030303030303030303030303',x'02020202020202020202020202020202','2024-03-01',0,'Citrus')")
        .execute(&upgraded).await.unwrap();
    sqlx::query("INSERT INTO tasting_tag(tasting_id,tag) VALUES (x'03030303030303030303030303030303','oak')")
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
    let old = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(recovery.path().join(DATABASE))
                .read_only(true),
        )
        .await
        .unwrap();
    assert_eq!(version(&old).await, 6);
    assert_inventory(&old).await;
    let tasting_tables: i64 = sqlx::query_scalar("SELECT count(*) FROM sqlite_schema WHERE type='table' AND name IN ('tasting','tasting_tag')")
        .fetch_one(&old).await.unwrap();
    assert_eq!(tasting_tables, 0);
    old.close().await;

    // Recover and upgrade only the private copy, then restart both databases.
    let recovered = storage::open(recovery.path()).await.unwrap();
    assert_eq!(version(&recovered).await, 10);
    assert_inventory(&recovered).await;
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM tasting")
        .fetch_one(&recovered)
        .await
        .unwrap();
    assert_eq!(count, 0);
    recovered.close().await;
    let recovered = storage::open(recovery.path()).await.unwrap();
    assert_eq!(version(&recovered).await, 10);
    assert_inventory(&recovered).await;
    recovered.close().await;

    let restarted = storage::open(live.path()).await.unwrap();
    assert_eq!(version(&restarted).await, 10);
    assert_inventory(&restarted).await;
    let tasting: (i64, String, String) = sqlx::query_as(
        "SELECT rating,nose,tag FROM tasting JOIN tasting_tag ON tasting.id=tasting_tag.tasting_id",
    )
    .fetch_one(&restarted)
    .await
    .unwrap();
    assert_eq!(tasting, (0, "Citrus".into(), "oak".into()));
    restarted.close().await;
}

#[tokio::test]
async fn tasting_tables_enforce_relations_and_value_constraints() {
    let dir = tempdir().unwrap();
    let old = create_v6(dir.path()).await;
    old.close().await;
    let pool = storage::open(dir.path()).await.unwrap();
    assert_eq!(version(&pool).await, 10);
    let strict: i64 = sqlx::query_scalar("SELECT count(*) FROM pragma_table_list WHERE name IN ('tasting','tasting_tag') AND strict=1")
        .fetch_one(&pool).await.unwrap();
    assert_eq!(strict, 2);

    // Multiple entries on the same date, including unrated, zero and ten.
    for (id, rating) in [(3_u8, None), (4, Some(0_i64)), (5, Some(100))] {
        sqlx::query("INSERT INTO tasting(id,bottle_id,date,rating) VALUES (?,x'02020202020202020202020202020202','2024-02-29',?)")
            .bind(vec![id; 16]).bind(rating).execute(&pool).await.unwrap();
    }
    type TastingDefaults = (
        i64,
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    );
    let defaults: TastingDefaults = sqlx::query_as(
        "SELECT revision,created_at,updated_at,nose,palate,finish,notes FROM tasting WHERE id=x'03030303030303030303030303030303'",
    ).fetch_one(&pool).await.unwrap();
    assert_eq!(defaults.0, 1);
    assert!(!defaults.1.is_empty() && !defaults.2.is_empty());
    assert_eq!(
        (defaults.3, defaults.4, defaults.5, defaults.6),
        (None, None, None, None)
    );

    for statement in [
        "INSERT INTO tasting(id,bottle_id,date) VALUES (x'01',x'02020202020202020202020202020202','2024-01-01')",
        "INSERT INTO tasting(id,bottle_id,date) VALUES (x'06060606060606060606060606060606',x'ffffffffffffffffffffffffffffffff','2024-01-01')",
        "INSERT INTO tasting(id,bottle_id,date,rating) VALUES (x'06060606060606060606060606060606',x'02020202020202020202020202020202','2024-01-01',-1)",
        "INSERT INTO tasting(id,bottle_id,date,rating) VALUES (x'06060606060606060606060606060606',x'02020202020202020202020202020202','2024-01-01',101)",
        "INSERT INTO tasting(id,bottle_id,date) VALUES (x'06060606060606060606060606060606',x'02020202020202020202020202020202','2024-2-01')",
        "INSERT INTO tasting(id,bottle_id,date) VALUES (x'06060606060606060606060606060606',x'02020202020202020202020202020202','2023-02-29')",
        "INSERT INTO tasting(id,bottle_id,date) VALUES (x'06060606060606060606060606060606',x'02020202020202020202020202020202','0000-01-01')",
        "INSERT INTO tasting(id,bottle_id,date,nose) VALUES (x'06060606060606060606060606060606',x'02020202020202020202020202020202','2024-02-29','oak' || char(0))",
        "INSERT INTO tasting(id,bottle_id,date,palate) VALUES (x'06060606060606060606060606060606',x'02020202020202020202020202020202','2024-02-29',printf('%16385s','oak'))",
        "INSERT INTO tasting_tag(tasting_id,tag) VALUES (x'ffffffffffffffffffffffffffffffff','oak')",
        "INSERT INTO tasting_tag(tasting_id,tag) VALUES (x'03030303030303030303030303030303',' Oak ')",
    ] {
        assert!(
            sqlx::query(statement).execute(&pool).await.is_err(),
            "accepted {statement}"
        );
    }
    sqlx::query("INSERT INTO tasting_tag(tasting_id,tag) VALUES (x'03030303030303030303030303030303','oak')")
        .execute(&pool).await.unwrap();
    assert!(sqlx::query("INSERT INTO tasting_tag(tasting_id,tag) VALUES (x'03030303030303030303030303030303','oak')")
        .execute(&pool).await.is_err());
    // The tag belongs to a tasting, not globally to a bottle or tag name.
    sqlx::query("INSERT INTO tasting_tag(tasting_id,tag) VALUES (x'04040404040404040404040404040404','oak')")
        .execute(&pool).await.unwrap();
    pool.close().await;
}
