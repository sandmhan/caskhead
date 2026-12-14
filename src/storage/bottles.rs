use crate::domain::{
    Acquisition, Bottle, BottleContents, BottleId, BottleStatus, Price, ReleaseId,
};
use sqlx::{Row, SqliteConnection, sqlite::SqliteRow};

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
    let status = match bottle.contents.status() {
        BottleStatus::Sealed => "sealed",
        BottleStatus::Opened => "opened",
        BottleStatus::Finished => "finished",
    };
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
