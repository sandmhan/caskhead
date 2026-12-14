use crate::domain::{Bottle, BottleId, BottleMetadata, FieldValue};
use sqlx::{QueryBuilder, Sqlite, SqliteConnection};

// Called only in the transaction that just advanced the bottle revision.
pub(crate) async fn append(
    db: &mut SqliteConnection,
    bottle: &Bottle,
    metadata: &BottleMetadata,
) -> sqlx::Result<()> {
    let id = bottle.id.0;
    let revision = bottle.revision;
    sqlx::query("INSERT INTO bottle_metadata (bottle_id, revision) VALUES (?, ?)")
        .bind(id)
        .bind(revision)
        .execute(&mut *db)
        .await?;
    if metadata.tags().next().is_some() {
        let mut sql =
            QueryBuilder::<Sqlite>::new("INSERT INTO bottle_tag (bottle_id, revision, tag) ");
        sql.push_values(metadata.tags(), |mut row, tag| {
            row.push_bind(id).push_bind(revision).push_bind(tag);
        });
        sql.build().execute(&mut *db).await?;
    }
    if !metadata.fields().is_empty() {
        let mut sql = QueryBuilder::<Sqlite>::new(
            "INSERT INTO bottle_field (bottle_id, revision, name, text_value, integer_value, flag_value) ",
        );
        sql.push_values(metadata.fields(), |mut row, (name, value)| {
            let (text, integer, flag) = match value {
                FieldValue::Text(v) => (Some(v), None, None),
                FieldValue::Integer(v) => (None, Some(*v), None),
                FieldValue::Flag(v) => (None, None, Some(*v)),
            };
            row.push_bind(id)
                .push_bind(revision)
                .push_bind(name)
                .push_bind(text)
                .push_bind(integer)
                .push_bind(flag);
        });
        sql.build().execute(db).await?;
    }
    Ok(())
}

// Caller verifies that this exact bottle revision exists in the same read transaction.
pub(crate) async fn get(
    db: &mut SqliteConnection,
    id: BottleId,
    revision: i64,
) -> sqlx::Result<BottleMetadata> {
    let marker: Option<i64> = sqlx::query_scalar(
        "SELECT max(revision) FROM bottle_metadata WHERE bottle_id=? AND revision<=?",
    )
    .bind(id.0)
    .bind(revision)
    .fetch_one(&mut *db)
    .await?;
    let Some(marker) = marker else {
        return Ok(BottleMetadata::default());
    };
    // One extra entry detects invalid sets without loading unbounded rows.
    let tags =
        sqlx::query_scalar("SELECT tag FROM bottle_tag WHERE bottle_id=? AND revision=? LIMIT 33")
            .bind(id.0)
            .bind(marker)
            .fetch_all(&mut *db)
            .await?;
    type Field = (String, Option<String>, Option<i64>, Option<bool>);
    let rows = sqlx::query_as::<_, Field>(
        "SELECT name, text_value, integer_value, flag_value
        FROM bottle_field WHERE bottle_id=? AND revision=? LIMIT 33",
    )
    .bind(id.0)
    .bind(marker)
    .fetch_all(db)
    .await?;
    let mut fields = Vec::with_capacity(rows.len());
    for (name, text, integer, flag) in rows {
        let value = match (text, integer, flag) {
            (Some(v), None, None) => FieldValue::Text(v),
            (None, Some(v), None) => FieldValue::Integer(v),
            (None, None, Some(v)) => FieldValue::Flag(v),
            _ => return Err(sqlx::Error::Protocol("invalid stored custom field".into())),
        };
        fields.push((name, value));
    }
    BottleMetadata::new(tags, fields)
        .map_err(|_| sqlx::Error::Protocol("invalid stored bottle metadata".into()))
}
