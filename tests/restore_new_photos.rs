//! #16 and #8 (F16, N07): recover private bottle history from a real ZIP
//! into a new collection directory, independently of the source and archive.
use std::fs;

use caskhead::{
    application::{
        BottleChange, CsvMode, bottle, bottle_metadata, bottle_photo, bottle_revision,
        change_bottle, create_release_with_bottle, duplicate_bottle, export_csv, set_bottle_photo,
    },
    domain::{
        Acquisition, BottleContents, BottleId, BottleMetadata, BottleStatus, CollectionQuery,
        FieldValue, Price, ReleaseDetails, ReleaseId,
    },
    media::{Photo, PhotoProcessor},
    storage,
};

async fn picture(value: u8) -> Photo {
    let mut input = Vec::new();
    let mut writer = png::Encoder::new(&mut input, 2, 1).write_header().unwrap();
    writer.write_image_data(&[0, value]).unwrap();
    writer.finish().unwrap();
    PhotoProcessor::default().prepare(input).await.unwrap()
}

#[tokio::test]
async fn restore_new_preserves_filtered_csv_metadata_and_both_photo_versions_after_restart() {
    let parent = tempfile::tempdir().unwrap();
    let source = tempfile::tempdir_in(parent.path()).unwrap();
    let archive = parent.path().join("cellar.zip");
    let destination = parent.path().join("recovered");
    let pool = storage::open(source.path()).await.unwrap();

    let id = BottleId([2; 16]);
    let initial = create_release_with_bottle(
        &pool,
        ReleaseId([1; 16]),
        &ReleaseDetails {
            name: "Synthetic rye".into(),
            ..Default::default()
        },
        id,
        BottleContents::new(750, 750, BottleStatus::Sealed).unwrap(),
        Acquisition {
            cost: Some(Price {
                minor: 3400,
                currency: "USD".into(),
            }),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let mut revision = initial.revision;
    let mut versions = Vec::new();
    for (tag, pixel, field) in [
        ("Earlier", 7, FieldValue::Integer(0)),
        ("Gift", 99, FieldValue::Text("001".into())),
    ] {
        let metadata = BottleMetadata::new(vec![tag.into()], vec![("Mark".into(), field)]).unwrap();
        let tagged = change_bottle(
            &pool,
            id,
            revision,
            BottleChange::Metadata(metadata.clone()),
        )
        .await
        .unwrap();
        let photo = picture(pixel).await;
        let expected_png = photo.png().to_vec();
        let saved = set_bottle_photo(&pool, id, tagged.revision, photo)
            .await
            .unwrap();
        revision = saved.revision;
        versions.push((saved, metadata, expected_png));
    }
    let [(earlier, _, earlier_png), (current, _, current_png)] = versions.as_slice() else {
        panic!("expected historical and current photos");
    };
    assert!(earlier.revision < current.revision);
    assert_ne!(earlier_png, current_png);
    let other = duplicate_bottle(
        &pool,
        id,
        current.revision,
        BottleId([3; 16]),
        Acquisition {
            location: Some("Archive shelf".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let archived = change_bottle(&pool, other.id, other.revision, BottleChange::Archive)
        .await
        .unwrap();
    assert!(archived.archived);

    // Make the untagged archived purchase eligible except for the tag filter.
    let query = CollectionQuery {
        tag: Some(" GIFT ".into()),
        include_archived: true,
        ..Default::default()
    };
    let mut before = Vec::new();
    export_csv(&pool, &query, CsvMode::Raw, &mut before)
        .await
        .unwrap();
    let mut reader = csv::Reader::from_reader(before.as_slice());
    let mut rows = reader.records();
    let row = rows.next().unwrap().unwrap();
    assert_eq!(&row[0], "02020202-0202-0202-0202-020202020202");
    assert_eq!(&row[15], "3400");
    assert!(rows.next().is_none());

    storage::backup_zip(&pool, &archive).await.unwrap();
    pool.close().await;
    source.close().unwrap();
    assert_eq!(
        destination.symlink_metadata().unwrap_err().kind(),
        std::io::ErrorKind::NotFound
    );
    storage::restore_new(&archive, &destination).await.unwrap();
    fs::remove_file(&archive).unwrap();

    let restored = storage::open(&destination).await.unwrap();
    assert_eq!(&bottle(&restored, id).await.unwrap(), current);
    restored.close().await;

    // Reopen the restored directory after closing every database connection.
    let restored = storage::open(&destination).await.unwrap();
    let mut after = Vec::new();
    export_csv(&restored, &query, CsvMode::Raw, &mut after)
        .await
        .unwrap();
    assert_eq!(after, before);
    assert_eq!(bottle(&restored, archived.id).await.unwrap(), archived);
    for (saved, metadata, png) in versions {
        let revision = saved.revision;
        assert_eq!(
            bottle_revision(&restored, id, revision).await.unwrap(),
            saved
        );
        assert_eq!(
            bottle_metadata(&restored, id, revision).await.unwrap(),
            metadata
        );
        assert_eq!(
            bottle_photo(&restored, id, revision)
                .await
                .unwrap()
                .as_deref(),
            Some(png.as_slice()),
            "photo at bottle revision {revision}"
        );
    }
    restored.close().await;
}
