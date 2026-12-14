//! Exercise inventory constraints on the real startup schema, without a web adapter.
use caskhead::storage;
use sqlx::SqlitePool;

async fn catalog(pool: &SqlitePool) {
    sqlx::query("INSERT INTO release(id, name, abv_bp) VALUES (zeroblob(16), 'Fixture', 4250)")
        .execute(pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn separate_bottles_retain_history_and_price_across_restart() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    catalog(&pool).await;
    for (id, price) in [(1u8, 3200), (2, 4100)] {
        sqlx::query("INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,cost_minor,currency,purchase_date)
                     VALUES (?,zeroblob(16),750,750,'sealed',?,'USD','2024-02-29')")
            .bind(vec![id; 16]).bind(price).execute(&pool).await.unwrap();
    }
    let first = vec![1u8; 16];
    let change = "UPDATE bottle SET status='opened', remaining_ml=?, revision=revision+1 WHERE id=? AND revision=1";
    // Two independent connections submit edits based on the same revision.
    let edit = |ml: i32| sqlx::query(change).bind(ml).bind(&first).execute(&pool);
    let (a, b) = tokio::join!(edit(700), edit(500));
    let remaining = match (a.unwrap().rows_affected(), b.unwrap().rows_affected()) {
        (1, 0) => 700,
        (0, 1) => 500,
        counts => panic!("expected one accepted edit, got {counts:?}"),
    };
    for archived in [Some("2026-01-02 00:00:00"), None] {
        sqlx::query("UPDATE bottle SET archive_at=?, revision=revision+1 WHERE id=?")
            .bind(archived)
            .bind(&first)
            .execute(&pool)
            .await
            .unwrap();
    }
    let error = sqlx::query("DELETE FROM release")
        .execute(&pool)
        .await
        .unwrap_err();
    assert!(
        error
            .as_database_error()
            .unwrap()
            .is_foreign_key_violation()
    );
    pool.close().await;

    let pool = storage::open(dir.path()).await.unwrap();
    let rows: Vec<(i64, i64, i64, bool)> = sqlx::query_as(
        "SELECT cost_minor, remaining_ml, revision, archive_at IS NOT NULL FROM bottle ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(rows, [(3200, remaining, 4, false), (4100, 750, 1, false)]);
    let history: Vec<(Vec<u8>, i64, i64, bool)> = sqlx::query_as(
        "SELECT bottle_id, revision, remaining_ml, archive_at IS NOT NULL FROM bottle_history ORDER BY revision")
        .fetch_all(&pool).await.unwrap();
    assert_eq!(
        history,
        [
            (first.clone(), 1, 750, false),
            (first.clone(), 2, remaining, false),
            (first, 3, remaining, true)
        ]
    );
    pool.close().await;
}

#[tokio::test]
async fn invalid_edits_leave_no_history() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    catalog(&pool).await;
    sqlx::query("INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status) VALUES (zeroblob(16),zeroblob(16),50,50,'sealed')")
        .execute(&pool).await.unwrap();
    for sql in [
        "UPDATE release SET name='Changed'",
        "UPDATE release SET id=randomblob(16), revision=2",
        "UPDATE release SET abv_bp=10001, revision=2",
        "UPDATE release SET name=' ', revision=2",
        "UPDATE bottle SET remaining_ml=49, revision=2",
        "UPDATE bottle SET status='finished', revision=2",
        "UPDATE bottle SET status='opened', remaining_ml=0, revision=2",
        "UPDATE bottle SET status='opened', remaining_ml=51, revision=2",
        "UPDATE bottle SET remaining_ml=0, capacity_ml=0, revision=2",
        "UPDATE bottle SET status='unknown', revision=2",
        "UPDATE bottle SET cost_minor=0, revision=2",
        "UPDATE bottle SET currency='USD', revision=2",
        "UPDATE bottle SET cost_minor=-1, currency='USD', revision=2",
        "UPDATE bottle SET cost_minor=100, currency='usd', revision=2",
        "UPDATE bottle SET purchase_date='2025-02-29', revision=2",
        "UPDATE bottle SET purchase_date='invalid', revision=2",
        "UPDATE bottle SET id=randomblob(16), revision=2",
        "UPDATE bottle SET location='shelf'",
        "UPDATE bottle SET revision=3",
    ] {
        let err = sqlx::query(sql).execute(&pool).await.unwrap_err();
        // SQLITE_CONSTRAINT_CHECK or SQLITE_CONSTRAINT_TRIGGER, not SQL errors.
        let code = err.as_database_error().unwrap().code();
        assert!(
            matches!(code.as_deref(), Some("275" | "1811")),
            "{sql}: {err}"
        );
    }
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("UPDATE bottle SET location='shelf', revision=2")
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    let revision: i64 = sqlx::query_scalar("SELECT revision FROM bottle")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(revision, 1);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM bottle_history")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
    pool.close().await;
}
