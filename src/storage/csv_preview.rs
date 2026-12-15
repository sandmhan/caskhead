use crate::domain::{BottleId, ReleaseDetails, ReleaseId};
use sqlx::{QueryBuilder, Row, Sqlite, SqliteConnection};

pub(crate) struct Current {
    pub(crate) bottle_exists: bool,
    pub(crate) release: Option<CurrentRelease>,
}

pub(crate) struct CurrentRelease {
    pub(crate) retired: bool,
    pub(crate) details: ReleaseDetails,
    pub(crate) origin: [Option<String>; 3],
}

// Nonempty bounded batch, in input order. Primary-key joins include archived
// records and give one result per pair, even when neither ID exists yet.
pub(crate) async fn current(
    db: &mut SqliteConnection,
    ids: impl Iterator<Item = (BottleId, ReleaseId)>,
) -> sqlx::Result<Vec<Current>> {
    let mut query = QueryBuilder::<Sqlite>::new("WITH input(position, bottle_id, release_id) AS (");
    query.push_values(
        ids.enumerate(),
        |mut values, (position, (bottle, release))| {
            values
                .push_bind(position as i64)
                .push_bind(bottle.0)
                .push_bind(release.0);
        },
    );
    // Export uses the same blank cell for an empty string and for NULL.
    query.push(
        ") SELECT b.id IS NOT NULL AS bottle_exists, r.id IS NOT NULL AS release_exists,
                  r.archive_at IS NOT NULL AS retired, r.name, NULLIF(r.brand, '') AS brand,
                  NULLIF(r.type, '') AS type, r.age_years, r.abv_bp, NULLIF(r.batch, '') AS batch,
                  NULLIF(r.notes, '') AS notes, d.name AS distillery,
                  NULLIF(d.country, '') AS country, NULLIF(d.region, '') AS region
           FROM input i LEFT JOIN bottle b ON b.id = i.bottle_id
                        LEFT JOIN release r ON r.id = i.release_id
                        LEFT JOIN distillery d ON d.id = r.distillery_id
           ORDER BY i.position",
    );
    query
        .build()
        .fetch_all(db)
        .await?
        .into_iter()
        .map(|row| {
            let release = if row.try_get("release_exists")? {
                Some(CurrentRelease {
                    retired: row.try_get("retired")?,
                    details: ReleaseDetails {
                        name: row.try_get("name")?,
                        brand: row.try_get("brand")?,
                        kind: row.try_get("type")?,
                        age_years: row.try_get("age_years")?,
                        abv_bp: row.try_get("abv_bp")?,
                        batch: row.try_get("batch")?,
                        notes: row.try_get("notes")?,
                        ..Default::default()
                    },
                    origin: [
                        row.try_get("distillery")?,
                        row.try_get("country")?,
                        row.try_get("region")?,
                    ],
                })
            } else {
                None
            };
            Ok(Current {
                bottle_exists: row.try_get("bottle_exists")?,
                release,
            })
        })
        .collect()
}
