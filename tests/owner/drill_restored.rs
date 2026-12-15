//! Partial #7 (F01, F03, F04): verify the independently restored drill state.
use caskhead::{
    application::{InventoryError, bottle, bottle_metadata, bottle_photo, bottle_revision},
    domain::{BottleContents, BottleId, BottleMetadata, BottleStatus, FieldValue, Price},
};
use sqlx::SqlitePool;

fn bottle_id(hex: &str) -> BottleId {
    assert!(hex.len() == 32 && hex.bytes().all(|b| b.is_ascii_hexdigit()));
    BottleId(u128::from_str_radix(hex, 16).unwrap().to_be_bytes())
}

/// Check the restored copy after the drill's rejected edits, without writing to it.
pub(super) async fn check(pool: &SqlitePool, first: &str, second: &str, png: &[u8]) {
    let first = bottle_id(first);
    let second = bottle_id(second);
    assert_ne!(first, second);
    let a = bottle(pool, first).await.unwrap();
    let b = bottle(pool, second).await.unwrap();
    assert_eq!(a.release_id, b.release_id);
    let full = BottleContents::new(750, 750, BottleStatus::Sealed).unwrap();
    for (saved, id, revision, minor) in [(&a, first, 1, 3400), (&b, second, 3, 5100)] {
        assert_eq!(saved.id, id);
        assert_eq!(saved.revision, revision);
        assert!(!saved.archived);
        assert_eq!(saved.contents, full);
        assert_eq!(saved.acquisition.location.as_deref(), Some("Shelf A"));
        assert_eq!(
            saved.acquisition.cost,
            Some(Price {
                minor,
                currency: "USD".into()
            })
        );
    }

    let empty = BottleMetadata::default();
    let labels = BottleMetadata::new(
        vec!["gift".into()],
        vec![("Mark".into(), FieldValue::Text("001".into()))],
    )
    .unwrap();
    assert_eq!(bottle_metadata(pool, first, 1).await.unwrap(), empty);
    assert_eq!(bottle_photo(pool, first, 1).await.unwrap(), None);
    assert_eq!(bottle_metadata(pool, second, 3).await.unwrap(), labels);
    assert_eq!(
        bottle_photo(pool, second, 3).await.unwrap().as_deref(),
        Some(png)
    );

    // Only the second purchase changed. Rejected edits must leave no extra rows.
    for (query, expected) in [
        (
            "SELECT bottle_id, revision FROM bottle_history ORDER BY revision",
            vec![1_i64, 2],
        ),
        ("SELECT bottle_id, revision FROM bottle_metadata", vec![2]),
        ("SELECT bottle_id, revision FROM photo", vec![3]),
    ] {
        let rows: Vec<(Vec<u8>, i64)> = sqlx::query_as(query).fetch_all(pool).await.unwrap();
        assert_eq!(
            rows,
            expected
                .into_iter()
                .map(|r| (second.0.to_vec(), r))
                .collect::<Vec<_>>()
        );
    }

    assert_eq!(bottle_revision(pool, first, 1).await.unwrap(), a);
    assert!(matches!(
        bottle_revision(pool, first, 2).await,
        Err(InventoryError::Missing)
    ));
    for revision in 1..=3 {
        let old = bottle_revision(pool, second, revision).await.unwrap();
        assert_eq!(old.id, second);
        assert_eq!(old.release_id, a.release_id);
        assert_eq!(old.revision, revision);
        assert_eq!(old.contents, full);
        assert_eq!(old.acquisition, b.acquisition);
        assert!(!old.archived);
        assert_eq!(
            bottle_metadata(pool, second, revision).await.unwrap(),
            if revision >= 2 {
                labels.clone()
            } else {
                empty.clone()
            }
        );
        assert_eq!(
            bottle_photo(pool, second, revision)
                .await
                .unwrap()
                .as_deref(),
            if revision == 3 { Some(png) } else { None }
        );
    }
    assert!(matches!(
        bottle_revision(pool, second, 4).await,
        Err(InventoryError::Missing)
    ));
}
