use crate::domain::Rating;
use sqlx::SqliteConnection;

pub(crate) enum Change {
    Score(usize, Option<Rating>),
    Reveal,
}

/// The caller has checked the complete flight and slot under BEGIN IMMEDIATE.
/// Roll back the revision bump too if writing the score fails.
pub(crate) async fn apply(
    db: &mut SqliteConnection,
    id: [u8; 16],
    revision: i64,
    change: Change,
) -> sqlx::Result<()> {
    let updated = sqlx::query(
        "UPDATE flight SET revision = revision + 1, revealed = ?
         WHERE id = ? AND revision = ? AND revealed = 0",
    )
    .bind(matches!(change, Change::Reveal))
    .bind(id)
    .bind(revision)
    .execute(&mut *db)
    .await?;
    if updated.rows_affected() != 1 {
        return Err(sqlx::Error::RowNotFound);
    }
    if let Change::Score(slot, rating) = change {
        let updated =
            sqlx::query("UPDATE flight_item SET rating = ? WHERE flight_id = ? AND slot = ?")
                .bind(rating.map(Rating::tenths))
                .bind(id)
                .bind(slot as i64)
                .execute(db)
                .await?;
        if updated.rows_affected() != 1 {
            return Err(sqlx::Error::RowNotFound);
        }
    }
    Ok(())
}
