use crate::domain::{BottleId, valid_text};
use sqlx::{QueryBuilder, Sqlite, SqliteConnection};

/// Private display fields for the host's pouring order, not for a blind sheet.
pub(crate) struct Label {
    pub(crate) name: String,
    pub(crate) location: Option<String>,
    pub(crate) archived: bool,
}

/// Read current host labels in exact slot order, without rechecking draw eligibility.
/// `archived` describes the physical bottle, not its release. Missing bottles or
/// malformed stored data fail the whole read. The caller must authorize the host.
pub(crate) async fn read(
    db: &mut SqliteConnection,
    order: &[BottleId],
) -> sqlx::Result<Vec<Label>> {
    if !(2..=24).contains(&order.len()) {
        return Err(sqlx::Error::InvalidArgument(
            "flight must contain 2 to 24 bottles".into(),
        ));
    }
    if order
        .iter()
        .enumerate()
        .any(|(index, id)| order[..index].contains(id))
    {
        return Err(sqlx::Error::InvalidArgument(
            "flight bottles must be distinct".into(),
        ));
    }

    let mut sql = QueryBuilder::<Sqlite>::new("WITH requested(position, id) AS (");
    sql.push_values(order.iter().enumerate(), |mut row, (index, id)| {
        row.push_bind(index as i64).push_bind(id.0);
    });
    // Exact BLOB equality to the bound BottleId checks the bottle key. The
    // release key is stored, so check its shape too. Use invalid empty text
    // sentinels so oversized values never reach the Rust decoder as strings.
    sql.push(
        ") SELECT requested.position,
             CASE WHEN typeof(r.name) = 'text' AND octet_length(r.name) <= 512
                  THEN r.name ELSE '' END,
             CASE WHEN b.location IS NULL
                       OR (typeof(b.location) = 'text' AND octet_length(b.location) <= 512)
                  THEN b.location ELSE '' END,
             b.archive_at IS NOT NULL
         FROM requested
         JOIN bottle AS b ON b.id = requested.id
         JOIN release AS r ON r.id = b.release_id
                           AND typeof(r.id) = 'blob' AND octet_length(r.id) = 16
         ORDER BY requested.position LIMIT ",
    )
    .push_bind(order.len() as i64 + 1);
    let rows = sql
        .build_query_as::<(i64, String, Option<String>, bool)>()
        .fetch_all(db)
        .await
        .map_err(|_| invalid_stored())?;
    if rows.len() != order.len() {
        return Err(invalid_stored());
    }
    rows.into_iter()
        .enumerate()
        .map(|(index, (position, name, location, archived))| {
            if position != index as i64
                || !valid_text(&name, 512)
                || location.as_deref().is_some_and(|s| !valid_text(s, 512))
            {
                return Err(invalid_stored());
            }
            Ok(Label {
                name,
                location,
                archived,
            })
        })
        .collect()
}

fn invalid_stored() -> sqlx::Error {
    sqlx::Error::Protocol("invalid stored flight label".into())
}

#[cfg(test)]
mod tests {
    use super::{Label, read};
    use crate::domain::BottleId;
    use sqlx::{Connection, SqliteConnection};

    fn bottle(n: u8) -> BottleId {
        BottleId(u128::from(n).to_be_bytes())
    }

    async fn database() -> SqliteConnection {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        for migration in [
            include_str!("../../migrations/001_distillery.sql"),
            include_str!("../../migrations/002_origin.sql"),
            include_str!("../../migrations/003_inventory.sql"),
        ] {
            sqlx::raw_sql(migration).execute(&mut db).await.unwrap();
        }
        sqlx::raw_sql(
            "INSERT INTO release (id, name, archive_at) VALUES
                 (unhex(printf('%032x', 1)), 'House', NULL),
                 (unhex(printf('%032x', 2)), 'Retired', '2024-02-01');
             WITH RECURSIVE ids(n) AS (VALUES (1) UNION ALL SELECT n+1 FROM ids WHERE n < 25)
             INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status, location, archive_at)
             SELECT unhex(printf('%032x', n)), unhex(printf('%032x', CASE WHEN n = 3 THEN 2 ELSE 1 END)),
                    700, CASE WHEN n = 2 THEN 0 ELSE 200 END,
                    CASE WHEN n = 2 THEN 'finished' ELSE 'opened' END,
                    CASE WHEN n = 3 THEN NULL ELSE printf('Shelf %d', n) END,
                    CASE WHEN n = 2 THEN '2024-03-01' ELSE NULL END
             FROM ids;",
        )
        .execute(&mut db)
        .await
        .unwrap();
        db
    }

    fn assert_invalid_stored(result: sqlx::Result<Vec<Label>>) {
        assert!(matches!(result, Err(sqlx::Error::Protocol(message))
            if message == "invalid stored flight label"));
    }

    #[tokio::test]
    async fn keeps_pouring_order_across_same_release_purchases_and_archives() {
        let mut db = database().await;
        let labels = read(&mut db, &[bottle(3), bottle(2), bottle(1)])
            .await
            .unwrap();
        let actual: Vec<_> = labels
            .iter()
            .map(|label| {
                (
                    label.name.as_str(),
                    label.location.as_deref(),
                    label.archived,
                )
            })
            .collect();
        assert_eq!(
            actual,
            [
                ("Retired", None, false),
                ("House", Some("Shelf 2"), true),
                ("House", Some("Shelf 1"), false),
            ]
        );
    }

    #[tokio::test]
    async fn rejects_a_gap_in_the_order_without_returning_partial_labels() {
        let mut db = database().await;
        assert_invalid_stored(read(&mut db, &[bottle(1), bottle(99), bottle(2)]).await);
    }

    #[tokio::test]
    async fn rejects_a_malformed_release_identifier_even_if_it_joins() {
        let mut db = database().await;
        sqlx::raw_sql(
            "PRAGMA ignore_check_constraints = ON;
             INSERT INTO release (id, name) VALUES (zeroblob(15), 'Private fixture');
             UPDATE bottle SET release_id = zeroblob(15), revision = 2
             WHERE id = unhex(printf('%032x', 1));",
        )
        .execute(&mut db)
        .await
        .unwrap();
        assert_invalid_stored(read(&mut db, &[bottle(1), bottle(2)]).await);
    }

    #[tokio::test]
    async fn accepts_two_and_twenty_four_distinct_bottles() {
        let mut db = database().await;
        assert_eq!(
            read(&mut db, &[bottle(25), bottle(24)])
                .await
                .unwrap()
                .len(),
            2
        );
        let order: Vec<_> = (2..=25).rev().map(bottle).collect();
        let labels = read(&mut db, &order).await.unwrap();
        assert_eq!(labels.len(), 24);
        for (label, n) in labels.iter().zip((2..=25).rev()) {
            let shelf = format!("Shelf {n}");
            assert_eq!(
                label.location.as_deref(),
                (n != 3).then_some(shelf.as_str())
            );
        }
    }

    #[tokio::test]
    async fn rejects_invalid_counts_and_duplicates_before_querying() {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        for count in [0, 1, 25] {
            let order: Vec<_> = (1..=count).map(bottle).collect();
            assert!(matches!(
                read(&mut db, &order).await,
                Err(sqlx::Error::InvalidArgument(_))
            ));
        }
        let duplicate = [bottle(1), bottle(2), bottle(1)];
        assert!(matches!(
            read(&mut db, &duplicate).await,
            Err(sqlx::Error::InvalidArgument(_))
        ));
    }

    #[tokio::test]
    async fn validates_name_and_location_without_exposing_rejected_text() {
        let mut db = database().await;
        let order = [bottle(1), bottle(3)];
        let exact = "é".repeat(256);
        let multiline = "Shelf <A>\nLeft";
        sqlx::query("UPDATE release SET name = ?, revision = revision + 1 WHERE id = ?")
            .bind(&exact)
            .bind(bottle(1).0)
            .execute(&mut db)
            .await
            .unwrap();
        sqlx::query("UPDATE bottle SET location = ?, revision = revision + 1 WHERE id = ?")
            .bind(multiline)
            .bind(bottle(1).0)
            .execute(&mut db)
            .await
            .unwrap();
        let labels = read(&mut db, &order).await.unwrap();
        assert_eq!(labels[0].name, exact);
        assert_eq!(labels[0].location.as_deref(), Some(multiline));

        for invalid in ["\t\n".into(), "Private\0fixture".into(), "é".repeat(257)] {
            sqlx::query("UPDATE bottle SET location = ?, revision = revision + 1 WHERE id = ?")
                .bind(invalid)
                .bind(bottle(1).0)
                .execute(&mut db)
                .await
                .unwrap();
            assert_invalid_stored(read(&mut db, &order).await);
        }
        sqlx::query("UPDATE bottle SET location = NULL, revision = revision + 1 WHERE id = ?")
            .bind(bottle(1).0)
            .execute(&mut db)
            .await
            .unwrap();
        for invalid in ["\t\n".into(), "Private\0fixture".into(), "é".repeat(257)] {
            sqlx::query("UPDATE release SET name = ?, revision = revision + 1 WHERE id = ?")
                .bind(invalid)
                .bind(bottle(1).0)
                .execute(&mut db)
                .await
                .unwrap();
            assert_invalid_stored(read(&mut db, &order).await);
        }
    }

    #[tokio::test]
    async fn rejects_invalid_utf8_in_each_label_field() {
        let mut db = database().await;
        let order = [bottle(1), bottle(3)];
        sqlx::query("UPDATE bottle SET location = CAST(X'FF' AS TEXT), revision = 2 WHERE id = ?")
            .bind(bottle(1).0)
            .execute(&mut db)
            .await
            .unwrap();
        assert_invalid_stored(read(&mut db, &order).await);
        sqlx::query("UPDATE bottle SET location = NULL, revision = 3 WHERE id = ?")
            .bind(bottle(1).0)
            .execute(&mut db)
            .await
            .unwrap();
        sqlx::query("UPDATE release SET name = CAST(X'FF' AS TEXT), revision = 2 WHERE id = ?")
            .bind(bottle(1).0)
            .execute(&mut db)
            .await
            .unwrap();
        assert_invalid_stored(read(&mut db, &order).await);
    }
}
