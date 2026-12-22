//! Read one page of the private timeline for the selected physical bottle.
use super::{Reply, Shared, entry, recheck, target, target_revision, unique};
use crate::{
    application::{InventoryError, bottle_revision, tasting_history},
    domain::{BottleId, TastingId},
};
use axum::{
    Extension,
    extract::State,
    http::{HeaderMap, HeaderName, StatusCode, header},
    response::IntoResponse,
};
use serde_json::{Value, json};
use sqlx::SqlitePool;

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("tasting-history.js"),
    )
}

pub(super) async fn page(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
) -> Reply {
    let bottle = target(&state, &headers)?;
    let revision = target_revision(&headers)?;
    let before = HeaderName::from_static("x-caskhead-before");
    let cursor = if headers.contains_key(&before) {
        let raw = unique(&headers, before).ok_or(StatusCode::BAD_REQUEST)?;
        Some(TastingId(entry::identifier(raw)?))
    } else {
        None
    };
    let result = read_page(&pool, bottle, revision, cursor).await;
    recheck(&state, &headers)?;
    let body = result.map_err(entry::save_error)?;
    Ok((
        [(header::CONTENT_TYPE, "application/json")],
        body.to_string(),
    )
        .into_response())
}

async fn read_page(
    pool: &SqlitePool,
    bottle: BottleId,
    revision: i64,
    cursor: Option<TastingId>,
) -> Result<Value, InventoryError> {
    let page = tasting_history(pool, bottle, revision, cursor).await?;
    let notes: Vec<_> = page
        .notes
        .iter()
        .map(|(id, note)| {
            let draft = note.details();
            json!({
                "id": format!("{:032x}", u128::from_be_bytes(id.0)),
                "date": draft.date,
                "rating": draft.rating.map(|rating| rating.to_string()),
                "nose": draft.nose,
                "palate": draft.palate,
                "finish": draft.finish,
                "notes": draft.notes,
                "tags": draft.tags,
            })
        })
        .collect();
    let mut body = json!({"notes": notes, "more": page.more});
    // History already verified this revision was current. Read that exact
    // version, not a newer purchase date if an edit committed in between.
    if cursor.is_none()
        && let Some(date) = bottle_revision(pool, bottle, revision)
            .await?
            .acquisition
            .purchase_date
    {
        body["purchase_date"] = json!(date);
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn timeline_uses_only_the_selected_current_purchase_date_on_open() {
        let dir = tempfile::tempdir().unwrap();
        let pool = crate::storage::open(dir.path()).await.unwrap();
        sqlx::raw_sql(
            "INSERT INTO release(id,name) VALUES(zeroblob(16),'Sample Rye');
             INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,purchase_date) VALUES
             (zeroblob(16),zeroblob(16),700,500,'opened','2024-03-01'),
             (x'ffffffffffffffffffffffffffffffff',zeroblob(16),700,700,'sealed',NULL);
             INSERT INTO tasting(id,bottle_id,date)
             VALUES(zeroblob(16),zeroblob(16),'2024-02-28');
             UPDATE bottle SET purchase_date='2024-02-29', archive_at=CURRENT_TIMESTAMP,
             revision=revision+1 WHERE id=zeroblob(16);",
        )
        .execute(&pool)
        .await
        .unwrap();
        let dated = BottleId([0; 16]);
        let undated = BottleId([255; 16]);
        let first = read_page(&pool, dated, 2, None).await.unwrap();
        assert_eq!(first["purchase_date"], "2024-02-29");
        assert_eq!(first["notes"][0]["date"], "2024-02-28");
        let empty = json!({"notes": [], "more": false});
        assert_eq!(read_page(&pool, undated, 1, None).await.unwrap(), empty);
        let cursor = Some(TastingId([0; 16]));
        assert_eq!(read_page(&pool, dated, 2, cursor).await.unwrap(), empty);
        assert!(matches!(
            read_page(&pool, undated, 1, cursor).await,
            Err(InventoryError::Missing)
        ));
        assert!(matches!(
            read_page(&pool, dated, 1, None).await,
            Err(InventoryError::Conflict)
        ));
        pool.close().await;
    }
}
