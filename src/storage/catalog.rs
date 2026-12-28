use crate::domain::{Release, ReleaseDetails, ReleaseId};
use sqlx::{Row, SqliteConnection};

pub(crate) async fn get(db: &mut SqliteConnection, id: ReleaseId) -> sqlx::Result<Option<Release>> {
    let row = sqlx::query("SELECT * FROM release WHERE id = ?")
        .bind(id.0)
        .fetch_optional(db)
        .await?;
    row.map(|row| {
        Ok(Release {
            id,
            revision: row.try_get("revision")?,
            archived: row.try_get::<Option<&str>, _>("archive_at")?.is_some(),
            details: ReleaseDetails {
                name: row.try_get("name")?,
                distillery_id: row.try_get("distillery_id")?,
                brand: row.try_get("brand")?,
                kind: row.try_get("type")?,
                age_years: row.try_get("age_years")?,
                abv_bp: row.try_get("abv_bp")?,
                batch: row.try_get("batch")?,
                release_year: row.try_get("release_year")?,
                mash_bill: row.try_get("mash_bill")?,
                cask: row.try_get("cask")?,
                notes: row.try_get("notes")?,
            },
        })
    })
    .transpose()
}

// Bound the input before filtering archived bottles or fulfilled wishes: a large
// inactive collection must not cause a scan. Only primary-key lookups follow.
#[cfg(feature = "owner-ui")]
pub(crate) struct ComparisonLabel {
    pub wish: bool,
    pub name: String,
    pub batch: Option<String>,
    pub year: Option<u16>,
}

#[cfg(feature = "owner-ui")]
pub(crate) async fn comparison_labels(pool: &sqlx::SqlitePool) -> Option<Vec<ComparisonLabel>> {
    const LIMIT: usize = 500;
    let rows = sqlx::query(
        "WITH candidates AS MATERIALIZED (
            SELECT NULL AS wish_id, release_id, NULL AS draft_name, archive_at IS NULL AS active FROM bottle
            UNION ALL
            SELECT id, release_id, draft_name, 1 FROM wishlist LIMIT ?
         )
         SELECT c.wish_id IS NOT NULL AS wish, c.active AND wc.wish_id IS NULL AS active,
            CASE WHEN c.draft_name IS NOT NULL THEN c.draft_name
                 WHEN octet_length(r.name) <= 512 THEN r.name END AS name,
            CASE WHEN r.batch IS NULL THEN '' WHEN octet_length(r.batch) <= 512 THEN r.batch END AS batch,
            r.release_year
         FROM candidates c LEFT JOIN wishlist_conversion wc ON c.wish_id=wc.wish_id
         LEFT JOIN release r ON c.active AND wc.wish_id IS NULL AND c.release_id=r.id",
    )
    .bind((LIMIT + 1) as i64)
    .fetch_all(pool).await.ok()?;
    if rows.len() > LIMIT {
        return None;
    }
    let mut labels = Vec::new();
    for row in rows {
        if !row.try_get::<bool, _>("active").ok()? {
            continue;
        }
        let batch = row.try_get::<Option<String>, _>("batch").ok()??;
        labels.push(ComparisonLabel {
            wish: row.try_get("wish").ok()?,
            name: row.try_get::<Option<String>, _>("name").ok()??,
            batch: (!batch.is_empty()).then_some(batch),
            year: row.try_get("release_year").ok()?,
        });
    }
    Some(labels)
}

// Archived bottles still display the current shared release.
pub(crate) async fn purchases(db: &mut SqliteConnection, id: ReleaseId) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT count(*) FROM bottle WHERE release_id = ?")
        .bind(id.0)
        .fetch_one(db)
        .await
}

// CSV carries names but not distillery identities. Never edit a namesake.
pub(crate) async fn insert_distillery(
    db: &mut SqliteConnection,
    id: [u8; 16],
    name: &str,
    country: Option<&str>,
    region: Option<&str>,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO distillery (id, name, country, region) VALUES (?, ?, ?, ?)")
        .bind(id)
        .bind(name)
        .bind(country)
        .bind(region)
        .execute(db)
        .await?;
    Ok(())
}

// A missing expected revision means insert only. Never replace an existing ID.
pub(crate) async fn save(
    db: &mut SqliteConnection,
    id: ReleaseId,
    details: &ReleaseDetails,
    expected: Option<i64>,
) -> sqlx::Result<bool> {
    let statement = match expected {
        None => sqlx::query("INSERT INTO release (name, distillery_id, brand, type, age_years, abv_bp,
            batch, release_year, mash_bill, cask, notes, id) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO NOTHING"),
        Some(_) => sqlx::query("UPDATE release SET name=?, distillery_id=?, brand=?, type=?, age_years=?,
            abv_bp=?, batch=?, release_year=?, mash_bill=?, cask=?, notes=?, updated_at=CURRENT_TIMESTAMP,
            revision=revision+1 WHERE id=? AND revision=? AND archive_at IS NULL"),
    };
    let mut query = statement
        .bind(&details.name)
        .bind(details.distillery_id)
        .bind(&details.brand)
        .bind(&details.kind)
        .bind(details.age_years)
        .bind(details.abv_bp)
        .bind(&details.batch)
        .bind(details.release_year)
        .bind(&details.mash_bill)
        .bind(&details.cask)
        .bind(&details.notes)
        .bind(id.0);
    if let Some(revision) = expected {
        query = query.bind(revision);
    }
    Ok(query.execute(db).await?.rows_affected() == 1)
}

pub(crate) async fn set_archived(
    db: &mut SqliteConnection,
    id: ReleaseId,
    revision: i64,
    archived: bool,
) -> sqlx::Result<bool> {
    let result = sqlx::query(
        "UPDATE release SET archive_at=CASE WHEN ? THEN CURRENT_TIMESTAMP END,
        updated_at=CURRENT_TIMESTAMP, revision=revision+1 WHERE id=? AND revision=?",
    )
    .bind(archived)
    .bind(id.0)
    .bind(revision)
    .execute(db)
    .await?;
    Ok(result.rows_affected() == 1)
}
