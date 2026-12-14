//! Shared catalog use cases against the real SQLite schema.
use caskhead::{
    application::{InventoryError, ReleaseChange, change_release, create_release, release},
    domain::{ReleaseDetails, ReleaseId},
    storage,
};

const ID: ReleaseId = ReleaseId(0x4216a803_f80e_46b1_8b70_f45356a22103_u128.to_be_bytes());

fn details() -> ReleaseDetails {
    ReleaseDetails {
        name: "Sample 'A'".into(),
        brand: Some("Fixture".into()),
        kind: Some("Rye".into()),
        age_years: Some(0),
        abv_bp: Some(4250),
        batch: Some("001".into()),
        release_year: Some(2024),
        mash_bill: Some("Test grain".into()),
        cask: Some("Oak".into()),
        notes: Some("Line 1\nLine 2".into()),
        distillery_id: None,
    }
}

#[tokio::test]
async fn catalog_survives_edits_archive_and_restart() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    assert!(matches!(
        release(&pool, ID).await,
        Err(InventoryError::Missing)
    ));
    let first = create_release(&pool, ID, &details()).await.unwrap();
    assert_eq!(first.details, details());
    assert_eq!(first.id, ID);
    assert_eq!(first.revision, 1);
    assert!(!first.archived);
    assert!(matches!(
        change_release(&pool, ID, 1, ReleaseChange::Restore).await,
        Err(InventoryError::Invalid("restore"))
    ));
    sqlx::query("INSERT INTO distillery(id, name) VALUES (?, 'Fixture')")
        .bind([7_u8; 16])
        .execute(&pool)
        .await
        .unwrap();
    let replacement = ReleaseDetails {
        name: "Revised".into(),
        distillery_id: Some([7; 16]),
        ..Default::default()
    };
    assert!(matches!(
        create_release(&pool, ID, &replacement).await,
        Err(InventoryError::Conflict)
    ));
    assert_eq!(release(&pool, ID).await.unwrap(), first);

    let edit = ReleaseChange::Edit(&replacement);
    let revised = change_release(&pool, ID, 1, edit).await.unwrap();
    assert_eq!(revised.details, replacement);
    assert_eq!(revised.revision, 2);
    let archived = change_release(&pool, ID, 2, ReleaseChange::Archive)
        .await
        .unwrap();
    assert!(archived.archived);
    assert!(matches!(
        change_release(&pool, ID, 3, ReleaseChange::Edit(&details())).await,
        Err(InventoryError::Archived)
    ));
    pool.close().await;

    let pool = storage::open(dir.path()).await.unwrap();
    assert_eq!(release(&pool, ID).await.unwrap(), archived);
    let restored = change_release(&pool, ID, 3, ReleaseChange::Restore)
        .await
        .unwrap();
    assert_eq!(restored.revision, 4);
    assert_eq!(restored.details, replacement);
    assert!(!restored.archived);
    pool.close().await;
}

#[tokio::test]
async fn competing_catalog_changes_never_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    create_release(&pool, ID, &details()).await.unwrap();
    let mut replacement = details();
    replacement.abv_bp = Some(10000);
    let (a, b) = tokio::join!(
        change_release(&pool, ID, 1, ReleaseChange::Edit(&replacement)),
        change_release(&pool, ID, 1, ReleaseChange::Archive),
    );
    let saved = match (a, b) {
        (Ok(saved), Err(InventoryError::Conflict)) | (Err(InventoryError::Conflict), Ok(saved)) => {
            saved
        }
        other => panic!("expected one accepted change: {other:?}"),
    };
    assert_eq!(saved.revision, 2);
    assert_eq!(
        saved.details,
        if saved.archived {
            details()
        } else {
            replacement
        }
    );
    assert_eq!(release(&pool, ID).await.unwrap(), saved);
    pool.close().await;
}

#[tokio::test]
async fn rejects_invalid_metadata_without_changing_revision() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let first = create_release(&pool, ID, &details()).await.unwrap();
    for invalid in [
        ReleaseDetails {
            name: "\u{2003}\t".into(),
            ..details()
        },
        ReleaseDetails {
            name: "a\0b".into(),
            ..details()
        },
        ReleaseDetails {
            brand: Some(" ".into()),
            ..details()
        },
        ReleaseDetails {
            abv_bp: Some(10001),
            ..details()
        },
        ReleaseDetails {
            release_year: Some(0),
            ..details()
        },
        ReleaseDetails {
            notes: Some("x".repeat(16385)),
            ..details()
        },
        ReleaseDetails {
            distillery_id: Some([8; 16]),
            ..details()
        },
    ] {
        assert!(matches!(
            change_release(&pool, ID, 1, ReleaseChange::Edit(&invalid)).await,
            Err(InventoryError::Invalid(_))
        ));
    }
    assert_eq!(release(&pool, ID).await.unwrap(), first);
    pool.close().await;
}
