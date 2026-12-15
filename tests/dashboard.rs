//! F10: count current purchases, never wish prices or past revisions.
use caskhead::{
    application::{
        BottleChange, ConversionTarget, ReleaseChange, add_tasting, add_wish,
        analytics::analytics_snapshot as dashboard, change_bottle, change_release, convert_wish,
        create_bottle, create_release,
    },
    domain::{
        Acquisition, BottleContents, BottleId, BottleStatus, Price, ReleaseDetails, ReleaseId,
        TastingDraft, TastingId, WishId, WishPriority, WishTarget, WishlistDraft,
    },
    storage,
};

fn price(currency: &str, minor: i64) -> Price {
    Price {
        currency: currency.into(),
        minor,
    }
}

#[tokio::test]
async fn converted_purchase_counts_once_until_archived_and_returns_on_restore() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let empty = dashboard(&pool).await.unwrap();
    let rye = create_release(
        &pool,
        ReleaseId([1; 16]),
        &ReleaseDetails {
            name: "Synthetic rye".into(),
            kind: Some("Rye".into()),
            abv_bp: Some(4321),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let wish = WishId([2; 16]);
    add_wish(
        &pool,
        wish,
        WishlistDraft {
            target: WishTarget::Release(rye.id),
            priority: WishPriority::Normal,
            target_price: Some(price("GBP", 8800)),
            date: None,
            rarity: None,
            notes: None,
            links: vec![],
        },
    )
    .await
    .unwrap();
    assert_eq!(dashboard(&pool).await.unwrap(), empty);
    let purchase = convert_wish(
        &pool,
        wish,
        ConversionTarget::Existing {
            release_id: rye.id,
            revision: rye.revision,
        },
        BottleId([3; 16]),
        BottleContents::new(700, 700, BottleStatus::Sealed).unwrap(),
        Acquisition {
            cost: Some(price("USD", 0)),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    create_bottle(
        &pool,
        BottleId([4; 16]),
        rye.id,
        BottleContents::new(700, 0, BottleStatus::Finished).unwrap(),
        Acquisition {
            cost: Some(price("EUR", 1200)),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let other = create_release(
        &pool,
        ReleaseId([5; 16]),
        &ReleaseDetails {
            name: "Unclassified".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    create_bottle(
        &pool,
        BottleId([6; 16]),
        other.id,
        BottleContents::new(700, 350, BottleStatus::Opened).unwrap(),
        Acquisition::default(),
    )
    .await
    .unwrap();
    for (n, rating, tags) in [
        (7, None, vec![]),
        (
            8,
            Some("0".parse().unwrap()),
            vec!["Oak".into(), "oak".into()],
        ),
    ] {
        add_tasting(
            &pool,
            TastingId([n; 16]),
            TastingDraft {
                date: "2024-03-01".into(),
                rating,
                tags,
                ..Default::default()
            }
            .for_bottle(purchase.id)
            .unwrap(),
        )
        .await
        .unwrap();
    }
    change_release(&pool, rye.id, rye.revision, ReleaseChange::Archive)
        .await
        .unwrap();
    let full = dashboard(&pool).await.unwrap();
    let inventory = &full.inventory;
    assert_eq!(
        (inventory.sealed, inventory.opened, inventory.finished),
        (1, 1, 1)
    );
    assert_eq!((inventory.known_abv, inventory.unknown_abv), (2, 1));
    assert_eq!(inventory.total_proof_hundredths, 17_284);
    assert_eq!(inventory.unknown_cost, 1);
    assert_eq!(
        inventory
            .costs
            .iter()
            .map(|row| (row.currency.as_str(), row.known_purchases, row.total_minor))
            .collect::<Vec<_>>(),
        [("EUR", 1, 1200), ("USD", 1, 0)]
    );
    let groups = &full.catalog;
    assert_eq!(groups.categories.unknown_bottles, 1);
    assert_eq!(groups.categories.top[0].category, "Rye");
    assert_eq!(groups.categories.top[0].bottle_count, 2);
    assert_eq!(groups.distilleries.unknown_bottles, 3);
    assert_eq!(full.tastings.note_count, 2);
    assert_eq!(full.tastings.unrated_count, 1);
    assert_eq!(full.tastings.rating_histogram[0], 1);
    assert_eq!(full.tastings.untagged_count, 1);
    assert_eq!(full.tastings.top_flavors[0].tag, "oak");
    assert_eq!(full.tastings.top_flavors[0].note_count, 1);
    let archived = change_bottle(&pool, purchase.id, purchase.revision, BottleChange::Archive)
        .await
        .unwrap();
    let reduced = dashboard(&pool).await.unwrap();
    assert_eq!(reduced.tastings, empty.tastings);
    assert_eq!(reduced.inventory.costs, inventory.costs[..1]);
    assert_eq!(reduced.inventory.sealed, 0);
    assert_eq!(reduced.catalog.categories.top[0].bottle_count, 1);
    change_bottle(&pool, purchase.id, archived.revision, BottleChange::Restore)
        .await
        .unwrap();
    assert_eq!(dashboard(&pool).await.unwrap(), full);
}

#[tokio::test]
async fn recent_entries_follow_creation_not_purchase_or_edit_time() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release (id, name, archive_at) VALUES (zeroblob(16), 'Sample <rye>', '2024-01-01');
         WITH RECURSIVE ids(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM ids WHERE n<7)
         INSERT INTO bottle (id, release_id, created_at, capacity_ml, remaining_ml, status, archive_at)
         SELECT unhex(printf('%032x', n)), zeroblob(16),
            CASE WHEN n IN (1,7) THEN '2024-01-02 01:02:03' ELSE '2024-01-01 00:00:00' END,
            700, 0, 'finished', CASE WHEN n=7 THEN '2024-01-03' END FROM ids;
         UPDATE bottle SET purchase_date='2024-01-03', revision=2 WHERE id=unhex(printf('%032x', 2));",
    ).execute(&pool).await.unwrap();
    let recent = dashboard(&pool).await.unwrap().recent;
    assert_eq!(
        recent
            .iter()
            .map(|entry| entry.bottle_id)
            .collect::<Vec<_>>(),
        [1_u128, 6, 5, 4, 3].map(|id| BottleId(id.to_be_bytes()))
    );
    assert!(recent.iter().all(|entry| entry.name == "Sample <rye>"));
}

#[tokio::test]
async fn malformed_top_category_does_not_become_an_empty_or_truncated_label() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release (id, name, type) VALUES (zeroblob(16), 'Sample', '   ');
         INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status)
         VALUES (zeroblob(16), zeroblob(16), 750, 750, 'sealed');",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(dashboard(&pool).await.is_err());
    sqlx::query("UPDATE release SET type = ?, revision=2")
        .bind("Rye\0private text")
        .execute(&pool)
        .await
        .unwrap();
    let err = dashboard(&pool).await.unwrap_err();
    assert!(!format!("{err:?}").contains("private text"));
}
