use super::InventoryError;
use crate::storage::{catalog_groups, inventory_totals, tasting_totals};
use sqlx::{Sqlite, SqlitePool, Transaction};

pub(crate) mod insights;

pub use catalog_groups::{Breakdown, Category, Distillery, Summary as CatalogGroups};
pub use inventory_totals::{CurrencyTotal, RecentEntry, Summary as InventoryTotals};
pub use tasting_totals::{FlavorCount, Summary as TastingTotals};

/// Private collection and tasting aggregates read from the same database snapshot.
#[derive(Debug, PartialEq, Eq)]
pub struct AnalyticsSnapshot {
    /// Status, acquisition cost and proof totals counted per physical bottle.
    pub inventory: InventoryTotals,
    /// Up to five latest entries by creation time, then bottle ID, both descending.
    pub recent: Vec<RecentEntry>,
    /// Category and distillery counts by current release metadata.
    pub catalog: CatalogGroups,
    /// Rating and flavor counts across tasting notes for those bottles.
    pub tastings: TastingTotals,
}

/// Read collection-wide analytics in one deferred SQLite transaction without writing.
/// Archived bottles and their notes are excluded; finished bottles and purchases
/// on retired releases are included. Collection page filters do not apply.
/// The caller must authorize owner access before exposing the result; this
/// library operation does not authenticate sessions.
///
/// ```no_run
/// # async fn example(pool: &sqlx::SqlitePool) -> Result<(), caskhead::application::InventoryError> {
/// use caskhead::application::analytics::analytics_snapshot;
/// let report = analytics_snapshot(pool).await?;
/// let stock = report.inventory;
/// assert_eq!(stock.known_abv + stock.unknown_abv, stock.sealed + stock.opened + stock.finished);
/// # Ok(()) }
/// ```
///
/// # Errors
/// Returns [`InventoryError::Storage`] if any part of the snapshot cannot be read.
pub async fn analytics_snapshot(pool: &SqlitePool) -> Result<AnalyticsSnapshot, InventoryError> {
    let mut tx = pool.begin().await?;
    let snapshot = read_snapshot(&mut tx).await?;
    tx.commit().await?;
    Ok(snapshot)
}

/// Read the existing aggregates and the owner-dashboard-only insights in one snapshot.
pub(crate) async fn dashboard_snapshot(
    pool: &SqlitePool,
) -> Result<(AnalyticsSnapshot, insights::CollectionInsights), InventoryError> {
    let mut tx = pool.begin().await?;
    let snapshot = read_snapshot(&mut tx).await?;
    let insights = insights::read(&mut tx).await?;
    tx.commit().await?;
    Ok((snapshot, insights))
}

async fn read_snapshot(tx: &mut Transaction<'_, Sqlite>) -> Result<AnalyticsSnapshot, sqlx::Error> {
    Ok(AnalyticsSnapshot {
        inventory: inventory_totals::read(tx).await?,
        recent: inventory_totals::recent(tx).await?,
        catalog: catalog_groups::read(tx).await?,
        tastings: tasting_totals::read(tx).await?,
    })
}

#[cfg(test)]
mod tests {
    use super::{analytics_snapshot, read_snapshot};
    use crate::storage;

    const FIXTURE: &str = "
        INSERT INTO distillery (id, name) VALUES (zeroblob(16), 'Fixture distillery');
        INSERT INTO release (id, distillery_id, name, type, abv_bp, archive_at) VALUES
            (zeroblob(16), zeroblob(16), 'Retired fixture', 'Rye', 5000, '2024-01-01'),
            (unhex(printf('%032x', 1)), NULL, 'Unknown metadata', NULL, NULL, NULL);
        INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status, cost_minor, currency) VALUES
            (zeroblob(16), zeroblob(16), 700, 0, 'finished', 0, 'USD'),
            (unhex(printf('%032x', 1)), unhex(printf('%032x', 1)), 700, 700, 'sealed', NULL, NULL);
        INSERT INTO tasting (id, bottle_id, date, rating) VALUES
            (zeroblob(16), zeroblob(16), '2024-02-01', 0),
            (unhex(printf('%032x', 1)), unhex(printf('%032x', 1)), '2024-02-01', NULL);
        INSERT INTO tasting_tag (tasting_id, tag) VALUES (zeroblob(16), 'oak'), (zeroblob(16), 'rye');";

    const ARCHIVE: &str = "UPDATE bottle SET archive_at = '2024-02-02', revision = 2
        WHERE id = zeroblob(16)";

    #[tokio::test]
    async fn dashboard_insights_use_current_open_bottles_and_rated_notes() {
        let dir = tempfile::tempdir().unwrap();
        let writer = storage::open(dir.path()).await.unwrap();
        sqlx::raw_sql(
            "INSERT INTO release(id, name, archive_at) VALUES (zeroblob(16), 'Shared', '2024-01-01');
             WITH volumes(id, ml, status, archive_at) AS (VALUES
                 (1,75,'opened',NULL), (2,30,'opened',NULL), (3,30,'opened',NULL),
                 (4,50,'opened',NULL), (5,60,'opened',NULL), (6,70,'opened',NULL),
                 (7,76,'opened',NULL), (8,0,'finished',NULL), (9,75,'sealed',NULL),
                 (10,1,'opened','2024-02-02'))
             INSERT INTO bottle(id, release_id, capacity_ml, remaining_ml, status, archive_at)
             SELECT unhex(printf('%032x', id)), zeroblob(16), 75 + (id <> 9) * 675,
                    ml, status, archive_at FROM volumes;
             INSERT INTO tasting(id, bottle_id, date, rating)
             SELECT unhex(printf('%032x', id)), unhex(printf('%032x', bottle)), '2024-02-01', rating
             FROM (SELECT 1 AS id, 1 AS bottle, 80 AS rating UNION ALL
                   SELECT 2, 2, 92 UNION ALL SELECT 3, 2, 0 UNION ALL SELECT 4, 3, 92 UNION ALL
                   SELECT 5, 4, NULL UNION ALL SELECT 6, 5, 79 UNION ALL SELECT 7, 7, 0 UNION ALL
                   SELECT 8, 8, 100 UNION ALL SELECT 9, 9, 100 UNION ALL SELECT 10, 10, 100);",
        )
        .execute(&writer)
        .await
        .unwrap();
        let reader = storage::open_current_read_only(dir.path()).await.unwrap();
        let (_, insights) = super::dashboard_snapshot(&reader).await.unwrap();
        let key = |id: crate::domain::BottleId| u128::from_be_bytes(id.0);
        assert_eq!(insights.low_count, 6);
        assert_eq!(
            insights
                .low_bottles
                .iter()
                .map(|row| (key(row.bottle.bottle_id), row.remaining_ml))
                .collect::<Vec<_>>(),
            [(2, 30), (3, 30), (4, 50), (5, 60), (6, 70)]
        );
        let suggestion = insights.suggestion.unwrap();
        assert_eq!(
            (key(suggestion.bottle.bottle_id), suggestion.rating_tenths),
            (2, 92)
        );
        assert_eq!(suggestion.bottle.name, "Shared");

        sqlx::query(
            "UPDATE bottle SET archive_at = '2024-03-01', revision = revision + 1
                     WHERE id IN (unhex(printf('%032x', 2)), unhex(printf('%032x', 3)))",
        )
        .execute(&writer)
        .await
        .unwrap();
        let (_, insights) = super::dashboard_snapshot(&reader).await.unwrap();
        assert_eq!(insights.low_count, 4);
        let threshold = insights.low_bottles.last().unwrap();
        assert_eq!(
            (key(threshold.bottle.bottle_id), threshold.remaining_ml),
            (1, 75)
        );
        let suggestion = insights.suggestion.unwrap();
        assert_eq!(
            (key(suggestion.bottle.bottle_id), suggestion.rating_tenths),
            (1, 80)
        );

        sqlx::query(
            "UPDATE bottle SET status = 'finished', remaining_ml = 0, revision = revision + 1
                     WHERE status = 'opened' AND remaining_ml <= 75 AND archive_at IS NULL",
        )
        .execute(&writer)
        .await
        .unwrap();
        let (_, insights) = super::dashboard_snapshot(&reader).await.unwrap();
        assert_eq!(insights.low_count, 0);
        assert!(insights.low_bottles.is_empty() && insights.suggestion.is_none());
        reader.close().await;
        writer.close().await;
    }

    #[tokio::test]
    async fn analytics_uses_one_read_only_snapshot_across_a_committed_archive() {
        let dir = tempfile::tempdir().unwrap();
        let writer = storage::open(dir.path()).await.unwrap();
        sqlx::raw_sql(FIXTURE).execute(&writer).await.unwrap();
        let reader = storage::open_current_read_only(dir.path()).await.unwrap();

        let before = analytics_snapshot(&reader).await.unwrap();
        assert_eq!(before.inventory.sealed, 1);
        assert_eq!(before.inventory.finished, 1);
        assert_eq!(before.inventory.unknown_cost, 1);
        assert_eq!(before.inventory.costs[0].known_purchases, 1);
        assert_eq!(before.inventory.costs[0].total_minor, 0);
        assert_eq!(before.inventory.unknown_abv, 1);
        assert_eq!(before.inventory.total_proof_hundredths, 10_000);
        assert_eq!(before.catalog.categories.top[0].category, "Rye");
        assert_eq!(before.catalog.categories.unknown_bottles, 1);
        assert_eq!(before.catalog.distilleries.top[0].bottle_count, 1);
        assert_eq!(before.catalog.distilleries.unknown_bottles, 1);
        assert_eq!(before.tastings.note_count, 2);
        assert_eq!(before.tastings.rating_histogram[0], 1);
        assert_eq!(before.tastings.unrated_count, 1);
        assert_eq!(before.tastings.untagged_count, 1);
        assert_eq!(before.tastings.top_flavors.len(), 2);

        let mut tx = reader.begin().await.unwrap();
        // A real table read pins the deferred SQLite snapshot before the writer commits.
        let bottles: i64 = sqlx::query_scalar("SELECT count(*) FROM bottle")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(bottles, 2);
        assert_eq!(
            sqlx::query(ARCHIVE)
                .execute(&writer)
                .await
                .unwrap()
                .rows_affected(),
            1
        );
        assert_eq!(read_snapshot(&mut tx).await.unwrap(), before);
        tx.commit().await.unwrap();

        let after = analytics_snapshot(&reader).await.unwrap();
        assert_eq!(after.inventory.sealed, 1);
        assert_eq!(after.inventory.finished, 0);
        assert_eq!(after.inventory.known_abv, 0);
        assert!(after.inventory.costs.is_empty());
        assert!(after.catalog.categories.top.is_empty());
        assert!(after.catalog.distilleries.top.is_empty());
        assert_eq!(after.tastings.note_count, 1);
        assert_eq!(after.tastings.rating_histogram[0], 0);
        assert_eq!(after.tastings.unrated_count, 1);
        assert!(after.tastings.top_flavors.is_empty());

        reader.close().await;
        writer.close().await;
    }
}
