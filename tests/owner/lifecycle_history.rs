//! Partial #7 (F01, F03, F04): exact purchase histories after the owner lifecycle drill.
use caskhead::{
    application::{InventoryError, bottle, bottle_metadata, bottle_photo, bottle_revision},
    domain::{
        Acquisition, BottleContents, BottleId, BottleMetadata, BottleStatus, FieldValue, Price,
    },
};
use sqlx::SqlitePool;

fn bottle_id(hex: &str) -> BottleId {
    assert!(hex.len() == 32 && hex.bytes().all(|b| b.is_ascii_hexdigit()));
    BottleId(u128::from_str_radix(hex, 16).unwrap().to_be_bytes())
}

/// Verify the sealed (3), archived (6) or reactivated (7) purchase.
pub(super) async fn check(pool: &SqlitePool, first: &str, second: &str, png: &[u8], revision: i64) {
    assert!(matches!(revision, 3 | 6 | 7));
    let first = bottle_id(first);
    let second = bottle_id(second);
    assert_ne!(first, second);
    super::drill_restored::check(pool, second, revision).await;
    let a = bottle(pool, first).await.unwrap();
    let b = bottle(pool, second).await.unwrap();
    assert_eq!(a.release_id, b.release_id);
    let full = BottleContents::new(750, 750, BottleStatus::Sealed).unwrap();
    let first_acquisition = Acquisition {
        purchase_date: None,
        location: Some("Shelf A".into()),
        cost: Some(Price {
            minor: 3400,
            currency: "USD".into(),
        }),
    };
    let second_acquisition = Acquisition {
        cost: Some(Price {
            minor: 5100,
            currency: "USD".into(),
        }),
        ..first_acquisition.clone()
    };
    let empty = BottleMetadata::default();
    let labels = BottleMetadata::new(
        vec!["gift".into()],
        vec![("Mark".into(), FieldValue::Text("001".into()))],
    )
    .unwrap();

    assert_eq!(a.id, first);
    assert_eq!(a.revision, 1);
    assert_eq!(a.contents, full);
    assert_eq!(a.acquisition, first_acquisition);
    assert!(!a.archived);
    assert_eq!(bottle_revision(pool, first, 1).await.unwrap(), a);
    assert_eq!(bottle_metadata(pool, first, 1).await.unwrap(), empty);
    assert_eq!(bottle_photo(pool, first, 1).await.unwrap(), None);
    assert!(matches!(
        bottle_revision(pool, first, 2).await,
        Err(InventoryError::Missing)
    ));

    assert_eq!(b.id, second);
    assert_eq!(b.revision, revision);
    for r in 1..=revision {
        let old = bottle_revision(pool, second, r).await.unwrap();
        assert_eq!(old.id, second);
        assert_eq!(old.release_id, a.release_id);
        assert_eq!(old.revision, r);
        assert_eq!(old.acquisition, second_acquisition);
        assert_eq!(
            old.contents,
            match r {
                1..=3 => full,
                4 => BottleContents::new(750, 350, BottleStatus::Opened).unwrap(),
                _ => BottleContents::new(750, 0, BottleStatus::Finished).unwrap(),
            }
        );
        assert_eq!(old.archived, r == 6);
        assert_eq!(
            bottle_metadata(pool, second, r).await.unwrap(),
            if r >= 2 {
                labels.clone()
            } else {
                empty.clone()
            }
        );
        assert_eq!(
            bottle_photo(pool, second, r).await.unwrap().as_deref(),
            if r >= 3 { Some(png) } else { None }
        );
        if r == revision {
            assert_eq!(old, b);
        }
    }
    assert!(matches!(
        bottle_revision(pool, second, revision + 1).await,
        Err(InventoryError::Missing)
    ));
}
