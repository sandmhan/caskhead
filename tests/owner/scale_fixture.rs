//! Deterministic 10,000-bottle collection for F02/#7 and N06/#19.
use caskhead::storage;

pub(super) const BOTTLES: u32 = 10_000;

// Share the deterministic sequence on one connection. Insert in ID order,
// opposite to name order, so the page checks detect a missing name sort.
const SEED: &str = r"
    CREATE TEMP VIEW scale_rows AS
    WITH RECURSIVE ranks(n) AS (VALUES (1) UNION ALL SELECT n + 1 FROM ranks WHERE n < 10000)
    SELECT unhex(printf('%032x', 10001 - n)) AS id,
           printf('Sample %05d', n) AS name,
           CASE WHEN n % 10 = 0 THEN 'Cedar' ELSE 'Elm' END AS brand,
           CASE WHEN n % 2 = 0 THEN 'North' ELSE 'South' END AS location,
           CASE WHEN n % 4 = 0 THEN 'oak' ELSE 'rye' END AS tag
    FROM ranks;
    INSERT INTO release (id, name, brand)
    SELECT id, name, brand FROM scale_rows ORDER BY id;
    INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status, location)
    SELECT id, id, 750, 750, 'sealed', location FROM scale_rows ORDER BY id;
    INSERT INTO bottle_metadata (bottle_id, revision)
    SELECT id, revision FROM bottle;
    INSERT INTO bottle_tag (bottle_id, revision, tag)
    SELECT m.bottle_id, m.revision, s.tag FROM scale_rows s
    JOIN bottle_metadata m ON m.bottle_id = s.id;
    DROP VIEW temp.scale_rows;
";

pub(super) fn id_for_name_rank(rank: u32) -> u128 {
    u128::from(BOTTLES + 1 - rank)
}

/// Start the real owner server with a fresh collection. Seed before timing requests.
pub(super) async fn seeded() -> super::Server {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(SEED).execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();

    let counts: (i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT count(*), count(DISTINCT release_id),
                (SELECT count(*) FROM release),
                (SELECT count(*) FROM bottle_metadata),
                (SELECT count(*) FROM bottle_tag)
         FROM bottle",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let n = i64::from(BOTTLES);
    assert_eq!(counts, (n, n, n, n, n));
    let broken_link = sqlx::query("PRAGMA foreign_key_check")
        .fetch_optional(&pool)
        .await
        .unwrap();
    assert!(broken_link.is_none(), "invalid scale fixture foreign key");
    let integrity: Vec<String> = sqlx::query_scalar("PRAGMA integrity_check")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(integrity, ["ok"]);

    super::Server::with_pool(dir, pool).await
}

#[tokio::test]
async fn scale_fixture_exposes_the_expected_active_collection() {
    super::legacy_ui!(scale_fixture_exposes_the_expected_active_collection);
    let server = seeded().await;
    let pool = storage::open_current_read_only(server.dir.path())
        .await
        .unwrap();
    let rows = sqlx::query_as::<_, (Vec<u8>, String, String, String, String)>(
        "SELECT b.id, r.name, r.brand, b.location, t.tag
         FROM bottle b
         JOIN release r ON r.id = b.release_id
         JOIN bottle_tag t ON t.bottle_id = b.id AND t.revision = b.revision
         WHERE b.archive_at IS NULL AND r.archive_at IS NULL
           AND b.status = 'sealed' AND b.capacity_ml = 750 AND b.remaining_ml = 750
         ORDER BY r.name",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), BOTTLES as usize);
    for (n, (id, name, brand, location, tag)) in (1..=BOTTLES).zip(rows) {
        assert_eq!(id, id_for_name_rank(n).to_be_bytes());
        assert_eq!(name, format!("Sample {n:05}"));
        assert_eq!(brand, if n % 10 == 0 { "Cedar" } else { "Elm" }, "{n}");
        assert_eq!(location, if n % 2 == 0 { "North" } else { "South" }, "{n}");
        assert_eq!(tag, if n % 4 == 0 { "oak" } else { "rye" }, "{n}");
    }
    pool.close().await;

    let cookie = server.login().await;
    let first = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(first.contains("Sample 00001"));
}
