//! Minimal storage projection for the owner's printable catalog.

use crate::domain::{CollectionQuery, valid_text};
use sqlx::{QueryBuilder, Row, Sqlite, SqliteConnection, sqlite::SqliteRow};

const MAX_LABELS: u16 = 10_000;

/// Release label fields for one physical bottle, without acquisition details or notes.
/// Text still needs escaping at the rendering boundary.
pub(crate) struct Label {
    pub name: String,
    pub brand: Option<String>,
    pub kind: Option<String>,
    /// ABV in hundredths of a percent, or `None` if unknown.
    pub abv_bp: Option<u16>,
}

fn label_query(query: &CollectionQuery) -> QueryBuilder<Sqlite> {
    // Keep oversized text out of the client result without dropping the row or
    // mistaking malformed optional fields for unknowns. The decoder rejects
    // these empty-text and negative-ABV sentinels.
    let mut sql = QueryBuilder::new(
        "SELECT CASE WHEN typeof(r.name) = 'text' AND octet_length(r.name) <= 512
                     THEN r.name ELSE '' END AS name,
                CASE WHEN r.brand IS NULL
                     OR (typeof(r.brand) = 'text' AND octet_length(r.brand) <= 512)
                     THEN r.brand ELSE '' END AS brand,
                CASE WHEN r.type IS NULL
                     OR (typeof(r.type) = 'text' AND octet_length(r.type) <= 512)
                     THEN r.type ELSE '' END AS kind,
                CASE WHEN r.abv_bp IS NULL OR typeof(r.abv_bp) = 'integer'
                     THEN r.abv_bp ELSE -1 END AS abv_bp
         FROM bottle b JOIN release r ON r.id = b.release_id",
    );
    super::bottles::filter_and_order(&mut sql, query);
    sql.push(" LIMIT ").push_bind(i64::from(MAX_LABELS) + 1);
    sql
}

/// Read all matching purchases in collection order from one SQLite snapshot.
/// Ignores pagination, preserves duplicates, and returns `None` above 10,000
/// matches instead of a truncated catalog. No matches yield `Some(vec![])`.
/// The caller must authorize the owner.
pub(crate) async fn select(
    db: &mut SqliteConnection,
    query: &CollectionQuery,
) -> sqlx::Result<Option<Vec<Label>>> {
    query
        .validate_filters()
        .map_err(|field| sqlx::Error::InvalidArgument(format!("invalid {field}")))?;
    let rows = label_query(query).build().fetch_all(db).await?;
    if rows.len() > usize::from(MAX_LABELS) {
        return Ok(None);
    }
    rows.into_iter()
        .map(|row| decode(&row))
        .collect::<sqlx::Result<_>>()
        .map(Some)
}

fn decode(row: &SqliteRow) -> sqlx::Result<Label> {
    let redact = |_| invalid_label();
    let label = Label {
        name: row.try_get("name").map_err(redact)?,
        brand: row.try_get("brand").map_err(redact)?,
        kind: row.try_get("kind").map_err(redact)?,
        abv_bp: row.try_get("abv_bp").map_err(redact)?,
    };
    if !valid_text(&label.name, 512)
        || label.brand.as_deref().is_some_and(|s| !valid_text(s, 512))
        || label.kind.as_deref().is_some_and(|s| !valid_text(s, 512))
        || label.abv_bp.is_some_and(|value| value > 10_000)
    {
        return Err(invalid_label());
    }
    Ok(label)
}

fn invalid_label() -> sqlx::Error {
    sqlx::Error::Protocol("invalid stored print label".into())
}

#[cfg(test)]
mod tests {
    use super::{Label, label_query, select};
    use crate::{
        domain::{BottleStatus, CollectionQuery, CollectionSort},
        storage::MIGRATIONS,
    };
    use sqlx::{Connection, Executor, SqliteConnection, Statement};

    async fn database() -> SqliteConnection {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        for &migration in MIGRATIONS {
            sqlx::raw_sql(migration).execute(&mut db).await.unwrap();
        }
        db
    }

    const FILTER_FIXTURE: &str = "
        WITH releases(n, name, brand, kind, abv, retired) AS (VALUES
            (1, 'Cask 100%_ Rye', NULL, 'Rye', 4625, '2024-01-01'),
            (2, 'House Rye', 'Brand 100%_', 'Rye', 0, NULL),
            (3, 'Cask 100XY Rye', NULL, 'Rye', NULL, NULL),
            (4, 'Cask 100%_ Malt', NULL, 'Malt', NULL, NULL))
        INSERT INTO release (id, name, brand, type, abv_bp, archive_at, notes)
        SELECT unhex(printf('%032x', n)), name, brand, kind, abv, retired, 'Private notes'
        FROM releases;

        WITH purchases(n, release, ml, state, shelf) AS (VALUES
            (1, 1, 100, 'opened', 'Shelf A'),
            (2, 2, 100, 'opened', 'shelf a'),
            (3, 1, 50, 'opened', 'Shelf A'),
            (4, 3, 10, 'opened', 'Shelf A'),
            (5, 4, 10, 'opened', 'Shelf A'),
            (6, 1, 10, 'opened', 'Shelf B'),
            (7, 1, 10, 'opened', 'Shelf A'),
            (8, 1, 700, 'sealed', 'Shelf A'),
            (9, 2, 10, 'opened', 'Shelf A'))
        INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status, location,
                            cost_minor, currency, purchase_date)
        SELECT unhex(printf('%032x', n)), unhex(printf('%032x', release)), 700, ml, state, shelf,
               1337, 'USD', '2024-02-01'
        FROM purchases;

        INSERT INTO bottle_metadata (bottle_id, revision) SELECT id, revision FROM bottle;
        INSERT INTO bottle_tag (bottle_id, revision, tag) SELECT id, revision, 'oak' FROM bottle;
        UPDATE bottle SET revision = 2 WHERE id = unhex(printf('%032x', 7));
        INSERT INTO bottle_metadata (bottle_id, revision) VALUES (unhex(printf('%032x', 7)), 2);
        UPDATE bottle SET archive_at = '2024-03-01', revision = 2
        WHERE id = unhex(printf('%032x', 9));";

    type Fields<'a> = (&'a str, Option<&'a str>, Option<&'a str>, Option<u16>);

    fn fields(label: &Label) -> Fields<'_> {
        // No other fields may leave storage, even if a renderer ignores them.
        let Label {
            name,
            brand,
            kind,
            abv_bp,
        } = label;
        (name, brand.as_deref(), kind.as_deref(), *abv_bp)
    }

    #[tokio::test]
    async fn selects_all_matching_purchases_in_collection_order() {
        let mut db = database().await;
        sqlx::raw_sql(FILTER_FIXTURE)
            .execute(&mut db)
            .await
            .unwrap();
        let mut query = CollectionQuery {
            search: "100%_".into(),
            kind: Some("rye".into()),
            location: Some("shelf a".into()),
            tag: Some(" OAK ".into()),
            status: Some(BottleStatus::Opened),
            sort: CollectionSort::RemainingLeast,
            page: 99,
            page_size: 1,
            ..CollectionQuery::default()
        };
        let cask = ("Cask 100%_ Rye", None, Some("Rye"), Some(4625));
        let house = ("House Rye", Some("Brand 100%_"), Some("Rye"), Some(0));
        let labels = select(&mut db, &query).await.unwrap().unwrap();
        // Retired release still visible; volume tie breaks by bottle ID.
        assert_eq!(
            labels.iter().map(fields).collect::<Vec<_>>(),
            [cask, cask, house]
        );

        query.include_archived = true;
        let labels = select(&mut db, &query).await.unwrap().unwrap();
        assert_eq!(
            labels.iter().map(fields).collect::<Vec<_>>(),
            [house, cask, cask, house]
        );
        query.search = "no match".into();
        assert!(select(&mut db, &query).await.unwrap().unwrap().is_empty());
    }

    #[tokio::test]
    async fn projects_only_four_release_fields_even_with_private_filters() {
        let mut db = database().await;
        sqlx::raw_sql(FILTER_FIXTURE)
            .execute(&mut db)
            .await
            .unwrap();
        let query = CollectionQuery {
            location: Some("Shelf A".into()),
            tag: Some("oak".into()),
            sort: CollectionSort::PurchaseNewest,
            ..CollectionQuery::default()
        };
        let sql = label_query(&query);
        let statement = db.prepare(sql.sql()).await.unwrap();
        assert_eq!(statement.columns().len(), 4);
        let labels = select(&mut db, &query).await.unwrap().unwrap();
        assert_eq!(
            fields(&labels[0]),
            ("Cask 100%_ Rye", None, Some("Rye"), Some(4625))
        );
    }

    #[tokio::test]
    async fn accepts_ten_thousand_matches_but_never_returns_a_partial_selection() {
        let mut db = database().await;
        sqlx::raw_sql(
            "INSERT INTO release (id, name) VALUES (zeroblob(16), 'Fixture');
             WITH RECURSIVE ids(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM ids WHERE n < 10001)
             INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status, archive_at)
             SELECT unhex(printf('%032x', n)), zeroblob(16), 700, 700, 'sealed',
                    CASE WHEN n = 10001 THEN '2024-01-01' END FROM ids;",
        )
        .execute(&mut db)
        .await
        .unwrap();
        let mut query = CollectionQuery::default();
        let labels = select(&mut db, &query).await.unwrap().unwrap();
        assert_eq!(labels.len(), 10_000);
        assert!(
            labels
                .iter()
                .all(|label| fields(label) == ("Fixture", None, None, None))
        );
        query.include_archived = true;
        assert!(select(&mut db, &query).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn rejects_invalid_filters_before_reading() {
        // No schema: an invalid filter must fail before the SELECT.
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        for query in [
            CollectionQuery {
                search: "é".repeat(257),
                ..CollectionQuery::default()
            },
            CollectionQuery {
                kind: Some("\t\n".into()),
                ..CollectionQuery::default()
            },
            CollectionQuery {
                location: Some("Private\0location".into()),
                ..CollectionQuery::default()
            },
            CollectionQuery {
                tag: Some("é".repeat(33)),
                ..CollectionQuery::default()
            },
        ] {
            assert!(matches!(
                select(&mut db, &query).await,
                Err(sqlx::Error::InvalidArgument(_))
            ));
        }
    }

    #[tokio::test]
    async fn validates_stored_label_bounds_without_returning_private_error_details() {
        let mut db = database().await;
        sqlx::raw_sql(
            "INSERT INTO release (id, name) VALUES (zeroblob(16), 'Fixture');
             INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status)
             VALUES (zeroblob(16), zeroblob(16), 700, 700, 'sealed');",
        )
        .execute(&mut db)
        .await
        .unwrap();
        let query = CollectionQuery::default();
        let exact = "é".repeat(256);
        sqlx::query(
            "UPDATE release SET name = ?1, brand = ?1, type = ?1, abv_bp = 10000, revision = 2",
        )
        .bind(&exact)
        .execute(&mut db)
        .await
        .unwrap();
        let labels = select(&mut db, &query).await.unwrap().unwrap();
        assert_eq!(
            fields(&labels[0]),
            (
                exact.as_str(),
                Some(exact.as_str()),
                Some(exact.as_str()),
                Some(10000)
            )
        );

        // Exercise each field and restore it before testing the next one.
        sqlx::raw_sql("PRAGMA ignore_check_constraints = ON")
            .execute(&mut db)
            .await
            .unwrap();
        let oversized = "é".repeat(257);
        for update in [
            "UPDATE release SET name = CAST(? AS TEXT), revision = revision + 1",
            "UPDATE release SET brand = CAST(? AS TEXT), revision = revision + 1",
            "UPDATE release SET type = CAST(? AS TEXT), revision = revision + 1",
        ] {
            for invalid in [
                b"\t\n",
                b"Private\0fixture".as_slice(),
                oversized.as_bytes(),
                b"\xff",
            ] {
                sqlx::query(update)
                    .bind(invalid)
                    .execute(&mut db)
                    .await
                    .unwrap();
                assert_invalid_label(&mut db, &query).await;
            }
            sqlx::query(update)
                .bind(&exact)
                .execute(&mut db)
                .await
                .unwrap();
        }
        for abv in [-1, 10_001, 65_536] {
            sqlx::query("UPDATE release SET abv_bp = ?, revision = revision + 1")
                .bind(abv)
                .execute(&mut db)
                .await
                .unwrap();
            assert_invalid_label(&mut db, &query).await;
        }
    }

    async fn assert_invalid_label(db: &mut SqliteConnection, query: &CollectionQuery) {
        assert!(
            matches!(select(db, query).await, Err(sqlx::Error::Protocol(message))
            if message == "invalid stored print label")
        );
    }
}
