//! Fixed, lossless SQL projections for the version 1 logical JSON export.

/// Encode integers that could exceed the exact range of browser JSON parsers as strings.
pub(crate) fn decimal_string(table: &str, name: &str) -> bool {
    matches!(
        name,
        "revision" | "cost_minor" | "target_minor" | "integer_value"
    ) || (table == "infinity_entry" && name == "position")
}

pub(crate) const TABLES: &[(&str, &str)] = &[
    (
        "barcode",
        "SELECT gtin14, release_id, package_ml FROM main.barcode ORDER BY gtin14, release_id, package_ml",
    ),
    (
        "bottle",
        "SELECT id, release_id, purchase_date, cost_minor, currency, capacity_ml, remaining_ml, status, location, archive_at, created_at, updated_at, revision FROM main.bottle ORDER BY id",
    ),
    (
        "bottle_field",
        "SELECT bottle_id, revision, name, text_value, integer_value, flag_value FROM main.bottle_field ORDER BY bottle_id, revision, name",
    ),
    (
        "bottle_history",
        "SELECT bottle_id, revision, release_id, purchase_date, cost_minor, currency, capacity_ml, remaining_ml, status, location, archive_at, updated_at FROM main.bottle_history ORDER BY bottle_id, revision",
    ),
    (
        "bottle_metadata",
        "SELECT bottle_id, revision FROM main.bottle_metadata ORDER BY bottle_id, revision",
    ),
    (
        "bottle_tag",
        "SELECT bottle_id, revision, tag FROM main.bottle_tag ORDER BY bottle_id, revision, tag",
    ),
    (
        "collectible_set",
        "SELECT id, name, slot_count, revision, created_at FROM main.collectible_set ORDER BY id",
    ),
    (
        "distillery",
        "SELECT id, name, created_at, updated_at, revision, country, region FROM main.distillery ORDER BY id",
    ),
    (
        "flight",
        "SELECT id, slot_count, revealed, revision, created_at FROM main.flight ORDER BY id",
    ),
    (
        "flight_item",
        "SELECT flight_id, slot, bottle_id, rating FROM main.flight_item ORDER BY flight_id, slot",
    ),
    (
        "infinity",
        "SELECT id, name, capacity_ml, revision, created_at FROM main.infinity ORDER BY id",
    ),
    (
        "infinity_entry",
        "SELECT infinity_id, position, volume_ml, bottle_id, source_name, abv_bp, created_at FROM main.infinity_entry ORDER BY infinity_id, position",
    ),
    (
        "release",
        "SELECT id, distillery_id, name, brand, type, age_years, abv_bp, batch, release_year, mash_bill, cask, notes, archive_at, created_at, updated_at, revision FROM main.release ORDER BY id",
    ),
    (
        "slot",
        "SELECT set_id, position, label, bottle_id FROM main.slot ORDER BY set_id, position",
    ),
    (
        "tasting",
        "SELECT id, bottle_id, date, rating, nose, palate, finish, notes, created_at, updated_at, revision FROM main.tasting ORDER BY id",
    ),
    (
        "tasting_tag",
        "SELECT tasting_id, tag FROM main.tasting_tag ORDER BY tasting_id, tag",
    ),
    (
        "wishlist",
        "SELECT id, release_id, draft_name, priority, target_minor, currency, rarity, date, notes, created_at, updated_at, revision FROM main.wishlist ORDER BY id",
    ),
    (
        "wishlist_conversion",
        "SELECT wish_id, bottle_id FROM main.wishlist_conversion ORDER BY wish_id",
    ),
    (
        "wishlist_link",
        "SELECT wish_id, position, link FROM main.wishlist_link ORDER BY wish_id, position",
    ),
];

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use sqlx::{Column, Executor, Row, SqlSafeStr, Statement};

    use super::TABLES;

    #[tokio::test]
    async fn projections_cover_schema_and_select_native_columns_in_primary_key_order() {
        let root = tempfile::tempdir().unwrap();
        let pool = crate::storage::open(root.path()).await.unwrap();
        let mut db = pool.acquire().await.unwrap();

        let schema_tables: BTreeSet<String> = sqlx::query_scalar(
            "SELECT name FROM main.sqlite_schema WHERE type = 'table' \
             AND name NOT GLOB 'sqlite_*' AND name <> 'photo'",
        )
        .fetch_all(&mut *db)
        .await
        .unwrap()
        .into_iter()
        .collect();
        let projected_tables: BTreeSet<String> =
            TABLES.iter().map(|(name, _)| (*name).to_owned()).collect();
        assert_eq!(TABLES.len(), 19);
        assert_eq!(projected_tables.len(), TABLES.len(), "duplicate table");
        assert_eq!(projected_tables, schema_tables);

        for &(table, projection) in TABLES {
            let columns =
                sqlx::query("SELECT name, pk FROM pragma_table_info(?, 'main') ORDER BY cid")
                    .bind(table)
                    .fetch_all(&mut *db)
                    .await
                    .unwrap();
            let names: Vec<String> = columns.iter().map(|row| row.get("name")).collect();
            let mut key: Vec<(i64, String)> = columns
                .iter()
                .filter_map(|row| {
                    let position: i64 = row.get("pk");
                    (position > 0).then(|| (position, row.get("name")))
                })
                .collect();
            key.sort();
            assert!(!key.is_empty(), "{table} has no primary key");
            let keys: Vec<&str> = key.iter().map(|(_, name)| name.as_str()).collect();
            assert_eq!(
                projection,
                format!(
                    "SELECT {} FROM main.{table} ORDER BY {}",
                    names.join(", "),
                    keys.join(", ")
                ),
                "projection must use unconverted native columns and primary-key order for {table}"
            );
            let description = db.prepare(projection.into_sql_str()).await.unwrap();
            let actual: Vec<&str> = description.columns().iter().map(|col| col.name()).collect();
            assert_eq!(actual, names.iter().map(String::as_str).collect::<Vec<_>>());
        }
    }
}
