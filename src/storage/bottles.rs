use crate::domain::{
    Acquisition, Bottle, BottleContents, BottleId, BottleStatus, CollectionItem, CollectionPage,
    CollectionQuery, CollectionSort, Price, ReleaseId,
};
use sqlx::{QueryBuilder, Row, Sqlite, SqliteConnection, SqlitePool, sqlite::SqliteRow};

fn status_text(status: BottleStatus) -> &'static str {
    match status {
        BottleStatus::Sealed => "sealed",
        BottleStatus::Opened => "opened",
        BottleStatus::Finished => "finished",
    }
}

// The paged list, CSV, flights and print use the same filter and order rules.
pub(super) fn filter_and_order(sql: &mut QueryBuilder<Sqlite>, query: &CollectionQuery) {
    sql.push(" WHERE 1=1");
    if !query.include_archived {
        sql.push(" AND b.archive_at IS NULL");
    }
    if let Some(id) = query.bottle_id {
        sql.push(" AND b.id = ").push_bind(id.0);
    }
    if let Some(status) = query.status {
        sql.push(" AND b.status = ").push_bind(status_text(status));
    }
    if let Some(kind) = &query.kind {
        sql.push(" AND r.type COLLATE NOCASE = ").push_bind(kind);
    }
    if let Some(location) = &query.location {
        sql.push(" AND b.location COLLATE NOCASE = ")
            .push_bind(location);
    }
    if let Some(tag) = &query.tag {
        // Match only the latest set, including an explicit clear. Never
        // multiply rows before LIMIT or page through historical matches.
        sql.push(
            " AND EXISTS (SELECT 1 FROM bottle_tag t WHERE t.bottle_id=b.id
                  AND t.revision=(SELECT max(m.revision) FROM bottle_metadata m
                                  WHERE m.bottle_id=b.id AND m.revision<=b.revision)
                  AND t.tag=",
        )
        .push_bind(tag.trim().to_ascii_lowercase())
        .push(")");
    }
    if !query.search.is_empty() {
        // instr, not LIKE: percent and underscore are literal label characters.
        sql.push(" AND (instr(lower(r.name), lower(")
            .push_bind(&query.search)
            .push(")) > 0 OR instr(lower(r.brand), lower(")
            .push_bind(&query.search)
            .push(")) > 0)");
    }
    sql.push(" ORDER BY ").push(match query.sort {
        CollectionSort::Name => "r.name COLLATE NOCASE",
        CollectionSort::PurchaseNewest => "b.purchase_date DESC NULLS LAST",
        CollectionSort::RemainingLeast => "b.remaining_ml",
    });
    sql.push(", b.id");
}

pub(crate) fn export_query(query: &CollectionQuery) -> QueryBuilder<Sqlite> {
    // One statement preserves a consistent snapshot even during concurrent edits.
    // The indexed aggregate includes the latest set only, including explicit clears.
    let mut sql = QueryBuilder::new(
        "SELECT b.id, b.release_id, r.brand, r.name, r.type, d.name AS distillery,
                d.country, d.region, r.age_years, r.abv_bp, r.batch, b.capacity_ml,
                b.remaining_ml, b.status, b.purchase_date, b.cost_minor, b.currency,
                b.location, (SELECT json_group_array(t.tag ORDER BY t.tag)
                 FROM bottle_tag t WHERE t.bottle_id=b.id
                 AND t.revision=(SELECT max(m.revision) FROM bottle_metadata m
                                 WHERE m.bottle_id=b.id AND m.revision<=b.revision)) AS tags,
                r.notes
         FROM bottle b JOIN release r ON r.id = b.release_id
         LEFT JOIN distillery d ON d.id = r.distillery_id",
    );
    filter_and_order(&mut sql, query);
    sql
}

pub(crate) async fn collection(
    pool: &SqlitePool,
    query: &CollectionQuery,
) -> sqlx::Result<CollectionPage> {
    let mut sql = QueryBuilder::<Sqlite>::new(
        "SELECT b.*, r.name, r.brand, r.type, r.abv_bp, r.revision AS release_revision,
                r.archive_at IS NOT NULL AS release_archived,
                EXISTS(SELECT 1 FROM photo p WHERE p.bottle_id = b.id) AS has_photo
         FROM bottle b JOIN release r ON r.id = b.release_id",
    );
    filter_and_order(&mut sql, query);
    // Read one extra row rather than counting all matches in a second snapshot.
    let size = i64::from(query.page_size);
    sql.push(" LIMIT ")
        .push_bind(size + 1)
        .push(" OFFSET ")
        .push_bind((i64::from(query.page) - 1) * size);
    let mut rows = sql.build().fetch_all(pool).await?;
    let has_more = rows.len() > usize::from(query.page_size);
    rows.truncate(usize::from(query.page_size));
    let items = rows
        .into_iter()
        .map(|row| {
            Ok(CollectionItem {
                release_revision: row.try_get("release_revision")?,
                release_archived: row.try_get("release_archived")?,
                has_photo: row.try_get("has_photo")?,
                name: row.try_get("name")?,
                brand: row.try_get("brand")?,
                kind: row.try_get("type")?,
                abv_bp: row.try_get("abv_bp")?,
                bottle: decode(BottleId(row.try_get("id")?), row)?,
            })
        })
        .collect::<sqlx::Result<_>>()?;
    Ok(CollectionPage { items, has_more })
}

pub(crate) async fn get(db: &mut SqliteConnection, id: BottleId) -> sqlx::Result<Option<Bottle>> {
    sqlx::query("SELECT * FROM bottle WHERE id=?")
        .bind(id.0)
        .fetch_optional(db)
        .await?
        .map(|row| decode(id, row))
        .transpose()
}

pub(crate) async fn revision(
    db: &mut SqliteConnection,
    id: BottleId,
    revision: i64,
) -> sqlx::Result<Option<Bottle>> {
    // A concurrent edit moves the revision into history. Read both sources
    // in the same SQLite snapshot so the lookup cannot miss that move.
    sqlx::query(
        "SELECT release_id, revision, capacity_ml, remaining_ml, status, purchase_date,
                cost_minor, currency, location, archive_at
         FROM bottle WHERE id = ?1 AND revision = ?2
         UNION ALL
         SELECT release_id, revision, capacity_ml, remaining_ml, status, purchase_date,
                cost_minor, currency, location, archive_at
         FROM bottle_history WHERE bottle_id = ?1 AND revision = ?2",
    )
    .bind(id.0)
    .bind(revision)
    .fetch_optional(db)
    .await?
    .map(|row| decode(id, row))
    .transpose()
}

fn decode(id: BottleId, row: SqliteRow) -> sqlx::Result<Bottle> {
    let status = match row.try_get::<&str, _>("status")? {
        "sealed" => BottleStatus::Sealed,
        "opened" => BottleStatus::Opened,
        "finished" => BottleStatus::Finished,
        _ => return Err(sqlx::Error::Protocol("invalid stored bottle status".into())),
    };
    let contents = BottleContents::new(
        row.try_get("capacity_ml")?,
        row.try_get("remaining_ml")?,
        status,
    )
    .map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
    let cost = match row.try_get("cost_minor")? {
        Some(minor) => Some(Price {
            minor,
            currency: row.try_get("currency")?,
        }),
        None => None,
    };
    Ok(Bottle {
        id,
        release_id: ReleaseId(row.try_get("release_id")?),
        contents,
        acquisition: Acquisition {
            cost,
            purchase_date: row.try_get("purchase_date")?,
            location: row.try_get("location")?,
        },
        revision: row.try_get("revision")?,
        archived: row.try_get::<Option<&str>, _>("archive_at")?.is_some(),
    })
}

// Creation and editing share all the mutable fields. Never change the release
// or ID on edit. The history trigger records the superseded revision.
pub(crate) async fn save(
    db: &mut SqliteConnection,
    bottle: &Bottle,
    expected: Option<i64>,
) -> sqlx::Result<bool> {
    let statement = match expected {
        None => sqlx::query(
            "INSERT INTO bottle (capacity_ml, remaining_ml, status, purchase_date,
            cost_minor, currency, location, id, release_id) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO NOTHING",
        ),
        Some(_) => sqlx::query(
            "UPDATE bottle SET capacity_ml=?, remaining_ml=?, status=?, purchase_date=?,
            cost_minor=?, currency=?, location=?, archive_at=CASE WHEN ? THEN CURRENT_TIMESTAMP END,
            updated_at=CURRENT_TIMESTAMP, revision=revision+1 WHERE id=? AND revision=?",
        ),
    };
    let status = status_text(bottle.contents.status());
    let acquisition = &bottle.acquisition;
    let price = acquisition.cost.as_ref();
    let query = statement
        .bind(bottle.contents.capacity_ml())
        .bind(bottle.contents.remaining_ml())
        .bind(status)
        .bind(&acquisition.purchase_date)
        .bind(price.map(|p| p.minor))
        .bind(price.map(|p| p.currency.as_str()))
        .bind(&acquisition.location);
    let query = match expected {
        None => query.bind(bottle.id.0).bind(bottle.release_id.0),
        Some(revision) => query.bind(bottle.archived).bind(bottle.id.0).bind(revision),
    };
    Ok(query.execute(db).await?.rows_affected() == 1)
}
