//! Domain checks for logical JSON records after replay into the checked import transaction.

use super::{JsonCheck, JsonCheckError};
use crate::domain::{
    Acquisition, Barcode, BottleMetadata, FieldValue, Price, ReleaseDetails, Symbology, valid_text,
};
use sqlx::{Row, SqliteConnection, sqlite::SqliteRow};
use tokio_stream::StreamExt;

/// Validate the restored catalog, all purchase snapshots, and all metadata sets.
/// The caller owns the transaction and must not commit on error. Schema,
/// references, and bottle revision replay are checked by the caller.
pub(crate) async fn validate(db: &mut SqliteConnection) -> JsonCheck<()> {
    distilleries(db).await?;
    releases(db).await?;
    barcodes(db).await?;
    acquisitions(db).await?;
    metadata(db).await
}

// Only static entity and field names go into diagnostics.
fn invalid(entity: &'static str, field: &'static str) -> JsonCheckError {
    JsonCheckError::Invalid(format!("invalid imported {entity}: {field}"))
}

async fn distilleries(db: &mut SqliteConnection) -> JsonCheck<()> {
    let mut rows = sqlx::query("SELECT name, country, region FROM main.distillery").fetch(db);
    while let Some(row) = rows.try_next().await? {
        // Match CSV origin validation: only the name has its own byte limit.
        for (field, max) in [
            ("name", 16384),
            ("country", usize::MAX),
            ("region", usize::MAX),
        ] {
            if row
                .try_get::<Option<&str>, _>(field)?
                .is_some_and(|value| !valid_text(value, max))
            {
                return Err(invalid("distillery", field));
            }
        }
    }
    Ok(())
}

fn release_number(row: &SqliteRow, field: &'static str) -> JsonCheck<Option<u16>> {
    row.try_get::<Option<i64>, _>(field)?
        .map(|number| u16::try_from(number).map_err(|_| invalid("release", field)))
        .transpose()
}

async fn releases(db: &mut SqliteConnection) -> JsonCheck<()> {
    let mut rows = sqlx::query(
        "SELECT name, distillery_id, brand, type, age_years, abv_bp, batch,
                release_year, mash_bill, cask, notes FROM main.release",
    )
    .fetch(db);
    while let Some(row) = rows.try_next().await? {
        let details = ReleaseDetails {
            name: row.try_get("name")?,
            distillery_id: row.try_get("distillery_id")?,
            brand: row.try_get("brand")?,
            kind: row.try_get("type")?,
            age_years: release_number(&row, "age_years")?,
            abv_bp: release_number(&row, "abv_bp")?,
            batch: row.try_get("batch")?,
            release_year: release_number(&row, "release_year")?,
            mash_bill: row.try_get("mash_bill")?,
            cask: row.try_get("cask")?,
            notes: row.try_get("notes")?,
        };
        details
            .validate()
            .map_err(|field| invalid("release", field))?;
    }
    Ok(())
}

async fn barcodes(db: &mut SqliteConnection) -> JsonCheck<()> {
    let mut rows = sqlx::query("SELECT gtin14, package_ml FROM main.barcode").fetch(db);
    while let Some(row) = rows.try_next().await? {
        let key: &str = row.try_get("gtin14")?;
        // All supported scans produce zero-padded keys. The remaining 13
        // digits share EAN-13's checksum, including expanded UPC-E keys.
        if !key
            .strip_prefix('0')
            .is_some_and(|digits| Barcode::new(Symbology::Ean13, digits).is_ok())
        {
            return Err(invalid("barcode", "gtin14"));
        }
        let volume: i64 = row.try_get("package_ml")?;
        if !(1..=i64::from(u32::MAX)).contains(&volume) {
            return Err(invalid("barcode", "package_ml"));
        }
    }
    Ok(())
}

async fn acquisitions(db: &mut SqliteConnection) -> JsonCheck<()> {
    for (entity, query) in [
        (
            "bottle",
            "SELECT purchase_date, cost_minor, currency, location FROM main.bottle",
        ),
        (
            "bottle_history",
            "SELECT purchase_date, cost_minor, currency, location FROM main.bottle_history",
        ),
    ] {
        let mut rows = sqlx::query(query).fetch(&mut *db);
        while let Some(row) = rows.try_next().await? {
            let cost = match (row.try_get("cost_minor")?, row.try_get("currency")?) {
                (None, None) => None,
                (Some(minor), Some(currency)) => Some(Price { minor, currency }),
                _ => return Err(invalid(entity, "cost_minor/currency")),
            };
            let acquisition = Acquisition {
                purchase_date: row.try_get("purchase_date")?,
                cost,
                location: row.try_get("location")?,
            };
            acquisition
                .validate()
                .map_err(|field| invalid(entity, field))?;
        }
    }
    Ok(())
}

// Stream both child tables in primary-key order. Only one replacement set
// is buffered; an empty marker has no fields or tags to validate.
async fn metadata(db: &mut SqliteConnection) -> JsonCheck<()> {
    let mut rows = sqlx::query(
        "SELECT bottle_id, revision, name, 0 AS is_tag, text_value, integer_value, flag_value
         FROM main.bottle_field
         UNION ALL
         SELECT bottle_id, revision, tag, 1, NULL, NULL, NULL FROM main.bottle_tag
         ORDER BY bottle_id, revision, name",
    )
    .fetch(db);
    let mut previous: Option<([u8; 16], i64)> = None;
    let mut set = MetadataSet::default();
    while let Some(row) = rows.try_next().await? {
        let key = (row.try_get("bottle_id")?, row.try_get("revision")?);
        if previous
            .replace(key)
            .is_some_and(|previous| previous != key)
        {
            std::mem::take(&mut set).validate()?;
        }
        set.push(&row)?;
    }
    set.validate()
}

#[derive(Default)]
struct MetadataSet {
    tags: Vec<String>,
    fields: Vec<(String, FieldValue)>,
}

impl MetadataSet {
    fn push(&mut self, row: &SqliteRow) -> JsonCheck<()> {
        // Cap each buffer before the final domain validation of the set.
        const MAX_PER_KIND: usize = 32;
        // BottleMetadata normalizes drafts. An import must already be
        // canonical or we would accept keys different from the read model.
        let name: String = row.try_get("name")?;
        if row.try_get("is_tag")? {
            if self.tags.len() == MAX_PER_KIND
                || name.trim() != name
                || name.bytes().any(|b| b.is_ascii_uppercase())
            {
                return Err(invalid("bottle_metadata", "tags"));
            }
            self.tags.push(name);
        } else {
            if self.fields.len() == MAX_PER_KIND || name.trim() != name {
                return Err(invalid("bottle_metadata", "fields"));
            }
            let field = match (
                row.try_get("text_value")?,
                row.try_get("integer_value")?,
                row.try_get::<Option<i64>, _>("flag_value")?,
            ) {
                (Some(text), None, None) => FieldValue::Text(text),
                (None, Some(integer), None) => FieldValue::Integer(integer),
                (None, None, Some(flag @ (0 | 1))) => FieldValue::Flag(flag == 1),
                _ => return Err(invalid("bottle_metadata", "fields")),
            };
            self.fields.push((name, field));
        }
        Ok(())
    }

    fn validate(self) -> JsonCheck<()> {
        BottleMetadata::new(self.tags, self.fields)
            .map(|_| ())
            .map_err(|field| invalid("bottle_metadata", field))
    }
}

#[cfg(test)]
mod tests {
    use sqlx::{Connection, SqliteConnection};

    use super::validate;

    const FIXTURE: &str = "
        INSERT INTO distillery (id, name, country) VALUES (zeroblob(16), 'Example origin', 'US');
        INSERT INTO release (id, distillery_id, name, age_years, abv_bp, archive_at)
        VALUES (zeroblob(16), zeroblob(16), 'Example rye', 65535, 10000, CURRENT_TIMESTAMP);
        INSERT INTO barcode VALUES ('00012000003455', zeroblob(16), 4294967295);
        INSERT INTO bottle (id, release_id, purchase_date, cost_minor, currency,
                            capacity_ml, remaining_ml, status)
        VALUES (zeroblob(16), zeroblob(16), '2000-02-29', 0, 'USD', 750, 750, 'sealed');
        INSERT INTO bottle_metadata VALUES (zeroblob(16), 1);
        INSERT INTO bottle_tag VALUES (zeroblob(16), 1, 'gift');
        INSERT INTO bottle_field VALUES (zeroblob(16), 1, 'Label', '001', NULL, NULL),
                                        (zeroblob(16), 1, 'gift', NULL, -9223372036854775808, NULL),
                                        (zeroblob(16), 1, 'Signed', NULL, NULL, 0);
        UPDATE bottle SET revision = 2, purchase_date = '2024-02-29',
                          cost_minor = 9223372036854775807, currency = 'JPY';
        INSERT INTO bottle_metadata VALUES (zeroblob(16), 2);
    ";

    async fn fixture() -> SqliteConnection {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql("PRAGMA foreign_keys = ON;")
            .execute(&mut db)
            .await
            .unwrap();
        for &migration in &super::super::MIGRATIONS[..6] {
            sqlx::raw_sql(migration).execute(&mut db).await.unwrap();
        }
        sqlx::raw_sql(FIXTURE).execute(&mut db).await.unwrap();
        db
    }

    async fn rejects(db: &mut SqliteConnection, cases: &[(&'static str, &str)]) {
        for &(statement, expected) in cases {
            let mut tx = db.begin().await.unwrap();
            sqlx::raw_sql(statement).execute(&mut *tx).await.unwrap();
            let error = validate(&mut tx).await.unwrap_err();
            assert!(
                matches!(&error, super::JsonCheckError::Invalid(message) if message == expected),
                "{statement}: {error}"
            );
            tx.rollback().await.unwrap();
        }
    }

    #[tokio::test]
    async fn accepts_retired_mappings_historical_metadata_and_explicit_clear() {
        let mut db = fixture().await;
        let mut tx = db.begin().await.unwrap();
        validate(&mut tx).await.unwrap();
        tx.commit().await.unwrap();
    }

    #[tokio::test]
    async fn rejects_catalog_values_sqlite_can_store() {
        rejects(
            &mut fixture().await,
            &[
                ("UPDATE distillery SET name = char(9)", "invalid imported distillery: name"),
                ("UPDATE distillery SET region = char(160)", "invalid imported distillery: region"),
                ("UPDATE release SET revision = revision + 1, name = replace(hex(zeroblob(129)), '0', 'é')",
                 "invalid imported release: name"),
                ("UPDATE release SET revision = revision + 1, age_years = 4294967296",
                 "invalid imported release: age_years"),
                ("UPDATE barcode SET gtin14 = '00012000003456'", "invalid imported barcode: gtin14"),
                ("UPDATE barcode SET gtin14 = '10012000003452'", "invalid imported barcode: gtin14"),
            ],
        )
        .await;
    }

    #[tokio::test]
    async fn rejects_invalid_acquisition_in_live_or_historical_rows() {
        rejects(
            &mut fixture().await,
            &[
                (
                    "UPDATE bottle SET revision = revision + 1, currency = 'XXX'",
                    "invalid imported bottle: currency",
                ),
                (
                    "UPDATE bottle SET revision = revision + 1, location = char(9)",
                    "invalid imported bottle: location",
                ),
                (
                    "UPDATE bottle_history SET purchase_date = '1900-02-29'",
                    "invalid imported bottle_history: purchase_date",
                ),
                (
                    "UPDATE bottle_history SET cost_minor = NULL",
                    "invalid imported bottle_history: cost_minor/currency",
                ),
                (
                    "UPDATE bottle_history SET cost_minor = -1",
                    "invalid imported bottle_history: cost_minor",
                ),
            ],
        )
        .await;
    }

    #[tokio::test]
    async fn rejects_noncanonical_tags_and_fields_without_rewriting_them() {
        rejects(
            &mut fixture().await,
            &[
                (
                    "UPDATE bottle_tag SET tag = char(160) || tag",
                    "invalid imported bottle_metadata: tags",
                ),
                (
                    "UPDATE bottle_field SET name = name || char(9)",
                    "invalid imported bottle_metadata: fields",
                ),
                (
                    "UPDATE bottle_field SET text_value = char(9) WHERE name = 'Label'",
                    "invalid imported bottle_metadata: fields",
                ),
            ],
        )
        .await;
    }

    #[tokio::test]
    async fn applies_tag_and_field_limits_independently_per_bottle_revision() {
        let mut db = fixture().await;
        sqlx::raw_sql(
            "INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status)
             VALUES (x'01000000000000000000000000000000', zeroblob(16), 750, 750, 'sealed');
             UPDATE bottle SET revision = 2 WHERE id = x'01000000000000000000000000000000';
             INSERT INTO bottle_metadata VALUES (x'01000000000000000000000000000000', 2);
             DELETE FROM bottle_tag;
             DELETE FROM bottle_field;
             WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i + 1 FROM n WHERE i < 32)
             INSERT INTO bottle_tag
             SELECT bottle_id, revision, printf('item%02d', i) FROM bottle_metadata CROSS JOIN n;
             WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i + 1 FROM n WHERE i < 32)
             INSERT INTO bottle_field
             SELECT bottle_id, revision, printf('Item%02d', i), NULL, NULL, 0
             FROM bottle_metadata CROSS JOIN n;",
        )
        .execute(&mut db)
        .await
        .unwrap();
        let mut tx = db.begin().await.unwrap();
        validate(&mut tx).await.unwrap();
        tx.commit().await.unwrap();
        rejects(
            &mut db,
            &[
                (
                    "INSERT INTO bottle_tag VALUES (zeroblob(16), 1, 'extra')",
                    "invalid imported bottle_metadata: tags",
                ),
                (
                    "INSERT INTO bottle_field VALUES (zeroblob(16), 2, 'Extra', NULL, -1, NULL)",
                    "invalid imported bottle_metadata: fields",
                ),
            ],
        )
        .await;
    }
}
