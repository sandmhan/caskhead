//! Owner collection queries against a restarted SQLite store.
use caskhead::{
    application::{
        BottleChange, CsvMode, InventoryError, ReleaseChange, change_bottle, change_release,
        collection, create_bottle, create_release, export_csv,
    },
    domain::{
        Acquisition, BottleContents, BottleId, BottleMetadata, BottleStatus, CollectionQuery,
        CollectionSort, ReleaseDetails, ReleaseId,
    },
    storage,
};
use sqlx::SqlitePool;

fn id(n: u8) -> BottleId {
    BottleId((0x8816a803_f80e_46b1_8b70_f45356a22100_u128 + u128::from(n)).to_be_bytes())
}

async fn setup() -> (tempfile::TempDir, SqlitePool) {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let oak = ReleaseId(id(10).0);
    let ash = ReleaseId(id(11).0);
    for (product, name, kind) in [(oak, "Oak 50%_", "Rye"), (ash, "ash 500", "Malt")] {
        create_release(
            &pool,
            product,
            &ReleaseDetails {
                name: name.into(),
                kind: Some(kind.into()),
                brand: Some("O'Brien".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    }
    for (n, product, shelf, ml, date) in [
        (4, oak, "A", 200, Some("2024-01-02")),
        (3, oak, "A", 500, None),
        (2, oak, "B", 100, None),
        (1, oak, "A", 750, Some("2024-01-01")),
        (5, ash, "A", 200, Some("2024-01-02")),
        (6, oak, "A", 100, None),
    ] {
        let status = if ml == 750 {
            BottleStatus::Sealed
        } else {
            BottleStatus::Opened
        };
        create_bottle(
            &pool,
            id(n),
            product,
            BottleContents::new(750, ml, status).unwrap(),
            Acquisition {
                location: Some(shelf.into()),
                purchase_date: date.map(String::from),
                cost: None,
            },
        )
        .await
        .unwrap();
    }
    change_bottle(&pool, id(6), 1, BottleChange::Archive)
        .await
        .unwrap();
    change_release(&pool, oak, 1, ReleaseChange::Archive)
        .await
        .unwrap();
    pool.close().await;
    let reopened = storage::open(dir.path()).await.unwrap();
    (dir, reopened)
}

async fn check(pool: &SqlitePool, query: &CollectionQuery, expected: &[u8], more: bool) {
    let page = collection(pool, query).await.unwrap();
    let ids: Vec<_> = page.items.iter().map(|row| row.bottle.id).collect();
    assert_eq!(ids, expected.iter().copied().map(id).collect::<Vec<_>>());
    assert_eq!(page.has_more, more);
}

#[tokio::test]
async fn combine_filters_clear_and_include_archived_after_restart() {
    let (_dir, pool) = setup().await;
    let mut query = CollectionQuery {
        search: "o'BRIEN".into(),
        kind: Some("rye".into()),
        location: Some("a".into()),
        status: Some(BottleStatus::Opened),
        ..Default::default()
    };
    check(&pool, &query, &[3, 4], false).await;
    query.page_size = 1;
    check(&pool, &query, &[3], true).await;
    query.page = 2;
    check(&pool, &query, &[4], false).await;
    query.page = 1;
    query.page_size = 100;
    query.include_archived = true;
    check(&pool, &query, &[3, 4, 6], false).await;
    let items = collection(&pool, &query).await.unwrap().items;
    assert_eq!(items[0].name, "Oak 50%_");
    assert_eq!(items[0].brand.as_deref(), Some("O'Brien"));
    assert_eq!(items[0].kind.as_deref(), Some("Rye"));
    assert_eq!(items[0].abv_bp, None);
    assert_eq!(items[0].bottle.contents.remaining_ml(), 500);
    assert!(items[2].bottle.archived);
    assert_eq!(items[2].bottle.revision, 2);
    query.search = "' OR 1=1 --".into();
    check(&pool, &query, &[], false).await;
    query = CollectionQuery::default();
    check(&pool, &query, &[5, 1, 2, 3, 4], false).await;
    query.search = "50%_".into();
    check(&pool, &query, &[1, 2, 3, 4], false).await;
    pool.close().await;
}

#[tokio::test]
async fn exact_bottle_id_readback_combines_filters() {
    let (_dir, pool) = setup().await;
    let labels = BottleMetadata::new(vec!["Gift".into()], vec![]).unwrap();
    for n in [3, 4] {
        change_bottle(&pool, id(n), 1, BottleChange::Metadata(labels.clone()))
            .await
            .unwrap();
    }
    let mut query = CollectionQuery {
        search: "50%_".into(),
        kind: Some("rye".into()),
        location: Some("a".into()),
        tag: Some(" GIFT ".into()),
        status: Some(BottleStatus::Opened),
        ..Default::default()
    };
    // The two purchases share a release and match every filter except the ID.
    check(&pool, &query, &[3, 4], false).await;
    query.bottle_id = Some(id(4));
    let page = collection(&pool, &query).await.unwrap();
    let [item] = page.items.as_slice() else {
        panic!("expected one purchase, got {:?}", page.items);
    };
    assert!(!page.has_more);
    assert_eq!(item.bottle.id, id(4));
    assert_eq!(
        item.bottle.acquisition.purchase_date.as_deref(),
        Some("2024-01-02")
    );
    assert_eq!(item.bottle.contents.remaining_ml(), 200);

    for mismatch in [
        CollectionQuery {
            search: "ash".into(),
            ..query.clone()
        },
        CollectionQuery {
            kind: Some("malt".into()),
            ..query.clone()
        },
        CollectionQuery {
            location: Some("b".into()),
            ..query.clone()
        },
        CollectionQuery {
            tag: Some("rare".into()),
            ..query.clone()
        },
        CollectionQuery {
            status: Some(BottleStatus::Sealed),
            ..query.clone()
        },
    ] {
        let page = collection(&pool, &mismatch).await.unwrap();
        assert!(page.items.is_empty() && !page.has_more, "{mismatch:?}");
    }
    pool.close().await;
}

#[tokio::test]
async fn exact_bottle_id_csv_preserves_scope_and_archive_opt_in() {
    let (_dir, pool) = setup().await;
    for (n, include_archived, location, expected) in [
        (4, false, "a", Some("8816a803-f80e-46b1-8b70-f45356a22104")),
        (4, false, "b", None),
        (6, false, "a", None),
        (6, true, "a", Some("8816a803-f80e-46b1-8b70-f45356a22106")),
        (99, true, "a", None),
    ] {
        let mut query = CollectionQuery {
            bottle_id: Some(id(n)),
            status: Some(BottleStatus::Opened),
            location: Some(location.into()),
            include_archived,
            page_size: 1,
            ..Default::default()
        };
        let expected_ids = [n];
        let expected_items = if expected.is_some() {
            &expected_ids[..]
        } else {
            &[]
        };
        check(&pool, &query, expected_items, false).await;
        query.page = 2;
        check(&pool, &query, &[], false).await;

        // CSV ignores the page but must use the same exact filter and archive flag.
        for mode in [CsvMode::default(), CsvMode::Raw] {
            let mut output = Vec::new();
            export_csv(&pool, &query, mode, &mut output).await.unwrap();
            let mut reader = csv::Reader::from_reader(output.as_slice());
            assert_eq!(reader.headers().unwrap().get(0), Some("bottle_id"));
            let rows = reader.records().collect::<Result<Vec<_>, _>>().unwrap();
            assert_eq!(
                rows.iter().map(|row| &row[0]).collect::<Vec<_>>(),
                expected.as_slice(),
                "{query:?}, {mode:?}"
            );
        }
    }
    pool.close().await;
}

#[tokio::test]
async fn tag_filter_uses_current_set_before_paging() {
    let (dir, pool) = setup().await;
    let labels = BottleMetadata::new(vec!["Gift".into(), "rare".into()], vec![]).unwrap();
    for n in 1..=5 {
        change_bottle(&pool, id(n), 1, BottleChange::Metadata(labels.clone()))
            .await
            .unwrap();
    }
    change_bottle(
        &pool,
        id(1),
        2,
        BottleChange::Metadata(BottleMetadata::default()),
    )
    .await
    .unwrap();
    change_bottle(&pool, id(3), 2, BottleChange::Pour(20))
        .await
        .unwrap();
    change_bottle(&pool, id(4), 2, BottleChange::Metadata(labels))
        .await
        .unwrap();
    pool.close().await;
    let pool = storage::open(dir.path()).await.unwrap();
    let mut query = CollectionQuery {
        tag: Some(" GIFT ".into()),
        location: Some("A".into()),
        kind: Some("rye".into()),
        page_size: 1,
        ..Default::default()
    };
    check(&pool, &query, &[3], true).await;
    query.page = 2;
    check(&pool, &query, &[4], false).await;
    query.page = 1;
    query.tag = Some("gif".into());
    check(&pool, &query, &[], false).await;
    pool.close().await;
}

#[tokio::test]
async fn deterministic_pages_and_missing_dates_last() {
    let (_dir, pool) = setup().await;
    let mut query = CollectionQuery {
        page_size: 2,
        ..Default::default()
    };
    for (page, ids, more) in [
        (1, &[5, 1][..], true),
        (2, &[2, 3], true),
        (3, &[4], false),
        (4, &[], false),
        (u32::MAX, &[], false),
    ] {
        query.page = page;
        check(&pool, &query, ids, more).await;
    }
    query.page = 1;
    query.page_size = 5;
    query.sort = CollectionSort::PurchaseNewest;
    check(&pool, &query, &[4, 5, 1, 2, 3], false).await;
    query.sort = CollectionSort::RemainingLeast;
    check(&pool, &query, &[2, 4, 5, 3, 1], false).await;
    pool.close().await;
}

#[tokio::test]
async fn csv_exports_all_matching_current_bottles_in_collection_order() {
    let (_dir, pool) = setup().await;
    for n in [2, 3, 4, 5] {
        let labels = BottleMetadata::new(vec!["Gift".into(), "A,\"B".into()], vec![]).unwrap();
        change_bottle(&pool, id(n), 1, BottleChange::Metadata(labels))
            .await
            .unwrap();
    }
    change_bottle(&pool, id(3), 2, BottleChange::Pour(20))
        .await
        .unwrap();
    change_bottle(&pool, id(2), 2, BottleChange::Metadata(Default::default()))
        .await
        .unwrap();
    let mut query = CollectionQuery {
        search: "50%_".into(),
        tag: Some(" GIFT ".into()),
        status: Some(BottleStatus::Opened),
        sort: CollectionSort::RemainingLeast,
        page_size: 1,
        page: 2,
        ..Default::default()
    };
    let mut output = Vec::new();
    export_csv(&pool, &query, CsvMode::default(), &mut output)
        .await
        .unwrap();
    const HEADER: &str = "bottle_id,release_id,brand,name,type,distillery,country,region,age_years,abv_percent,batch,capacity_ml,remaining_ml,status,purchase_date,cost_minor,currency,location,tags,notes\r\n";
    assert!(output.starts_with(HEADER.as_bytes()));
    let rows = csv::Reader::from_reader(&output[..])
        .records()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(&rows[0][0], "8816a803-f80e-46b1-8b70-f45356a22104");
    assert_eq!(&rows[0][1], "8816a803-f80e-46b1-8b70-f45356a2210a");
    assert_eq!(&rows[0][9], "");
    assert_eq!(&rows[0][14], "2024-01-02");
    assert_eq!(&rows[1][12], "480");
    assert_eq!(&rows[1][18], r#"["a,\"b","gift"]"#);
    query.tag = None;
    query.location = Some("a".into());
    for (include, count) in [(false, 2), (true, 3)] {
        output.clear();
        query.include_archived = include;
        export_csv(&pool, &query, CsvMode::default(), &mut output)
            .await
            .unwrap();
        assert_eq!(
            csv::Reader::from_reader(&output[..]).records().count(),
            count
        );
    }
    output.clear();
    query.search = "no matches".into();
    export_csv(&pool, &query, CsvMode::default(), &mut output)
        .await
        .unwrap();
    assert_eq!(output, HEADER.as_bytes());
    output.clear();
    query.page = 0;
    assert!(
        export_csv(&pool, &query, CsvMode::default(), &mut output)
            .await
            .is_err()
    );
    assert!(output.is_empty());
    pool.close().await;
}

#[tokio::test]
async fn filtered_csv_and_matching_bottle_survive_backup_without_source() {
    use caskhead::{
        application::{bottle_metadata, bottle_photo, set_bottle_photo},
        domain::FieldValue,
        media::PhotoProcessor,
    };

    let (live, pool) = setup().await;
    let parent = tempfile::tempdir().unwrap();
    let archive = parent.path().join("cellar.zip");
    let labels = BottleMetadata::new(
        vec!["Gift".into()],
        vec![("serial".into(), FieldValue::Text("001".into()))],
    )
    .unwrap();
    let tag_only = BottleMetadata::new(vec!["Gift".into()], vec![]).unwrap();
    // A tagged sealed bottle makes the status filter independent of the tag filter.
    for (n, metadata) in [
        (1, tag_only.clone()),
        (3, labels.clone()),
        (4, tag_only.clone()),
    ] {
        change_bottle(&pool, id(n), 1, BottleChange::Metadata(metadata))
            .await
            .unwrap();
    }
    change_bottle(&pool, id(6), 2, BottleChange::Restore)
        .await
        .unwrap();
    change_bottle(&pool, id(6), 3, BottleChange::Metadata(tag_only))
        .await
        .unwrap();
    change_bottle(&pool, id(6), 4, BottleChange::Archive)
        .await
        .unwrap();
    change_bottle(
        &pool,
        id(3),
        2,
        BottleChange::Acquisition(Acquisition {
            location: Some("=shelf".into()),
            purchase_date: None,
            cost: None,
        }),
    )
    .await
    .unwrap();
    let mut image = Vec::new();
    let mut writer = png::Encoder::new(&mut image, 2, 1).write_header().unwrap();
    writer.write_image_data(&[0, 7]).unwrap();
    writer.finish().unwrap();
    let photo = PhotoProcessor::default().prepare(image).await.unwrap();
    let expected_photo = photo.png().to_vec();
    let saved = set_bottle_photo(&pool, id(3), 3, photo).await.unwrap();

    let mut query = CollectionQuery {
        tag: Some(" GIFT ".into()),
        status: Some(BottleStatus::Opened),
        sort: CollectionSort::RemainingLeast,
        page: 2,
        page_size: 1,
        ..Default::default()
    };
    let mut before = Vec::new();
    for include_archived in [false, true] {
        query.include_archived = include_archived;
        for mode in [CsvMode::default(), CsvMode::Raw] {
            let mut bytes = Vec::new();
            export_csv(&pool, &query, mode, &mut bytes).await.unwrap();
            let rows = csv::Reader::from_reader(bytes.as_slice())
                .records()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            let expected_ids: &[&str] = if include_archived {
                &[
                    "8816a803-f80e-46b1-8b70-f45356a22106",
                    "8816a803-f80e-46b1-8b70-f45356a22104",
                    "8816a803-f80e-46b1-8b70-f45356a22103",
                ]
            } else {
                &[
                    "8816a803-f80e-46b1-8b70-f45356a22104",
                    "8816a803-f80e-46b1-8b70-f45356a22103",
                ]
            };
            assert_eq!(
                rows.iter().map(|row| &row[0]).collect::<Vec<_>>(),
                expected_ids
            );
            assert_eq!(
                &rows.last().unwrap()[17],
                if mode == CsvMode::Raw {
                    "=shelf"
                } else {
                    "'=shelf"
                }
            );
            before.push(bytes);
        }
    }
    storage::backup_zip(&pool, &archive).await.unwrap();
    pool.close().await;
    live.close().unwrap();
    let scratch = storage::restore_scratch(&archive, parent.path())
        .await
        .unwrap();
    let restored = storage::open(scratch.path()).await.unwrap();
    let mut expected = before.into_iter();
    for include_archived in [false, true] {
        query.include_archived = include_archived;
        for mode in [CsvMode::default(), CsvMode::Raw] {
            let mut bytes = Vec::new();
            export_csv(&restored, &query, mode, &mut bytes)
                .await
                .unwrap();
            assert_eq!(
                bytes,
                expected.next().unwrap(),
                "mode={mode:?}, include_archived={include_archived}"
            );
        }
    }
    assert_eq!(
        bottle_photo(&restored, saved.id, saved.revision)
            .await
            .unwrap(),
        Some(expected_photo)
    );
    assert_eq!(
        bottle_metadata(&restored, saved.id, saved.revision)
            .await
            .unwrap(),
        labels
    );
    restored.close().await;
}

#[tokio::test]
async fn csv_keeps_one_snapshot_during_concurrent_archive() {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
    let (_dir, pool) = setup().await;
    let mut tx = pool.begin().await.unwrap();
    for n in 20..=150 {
        sqlx::query(
            "INSERT INTO bottle (id,release_id,capacity_ml,remaining_ml,status)
                     VALUES (?, ?, 700, 700, 'sealed')",
        )
        .bind(id(n).0)
        .bind(id(10).0)
        .execute(&mut *tx)
        .await
        .unwrap();
    }
    tx.commit().await.unwrap();
    let (mut writer, reader) = tokio::io::duplex(1);
    let query = CollectionQuery::default();
    let stream = async {
        export_csv(&pool, &query, CsvMode::default(), &mut writer)
            .await
            .unwrap();
        drop(writer);
    };
    let consume = async {
        let mut reader = BufReader::new(reader);
        let mut output = String::new();
        // Pause after the header and first bottle, before the final page is read.
        for _ in 0..2 {
            assert!(reader.read_line(&mut output).await.unwrap() > 0);
        }
        change_bottle(&pool, id(150), 1, BottleChange::Archive)
            .await
            .unwrap();
        reader.read_to_string(&mut output).await.unwrap();
        let rows = csv::Reader::from_reader(output.as_bytes())
            .records()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(rows.len(), 136);
        assert_eq!(
            &rows.last().unwrap()[0],
            "8816a803-f80e-46b1-8b70-f45356a22196"
        );
    };
    tokio::join!(stream, consume);
    pool.close().await;
}

#[tokio::test]
async fn csv_raw_preserves_text_and_default_neutralizes_formulas() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    sqlx::query("INSERT INTO distillery(id,name,country,region) VALUES(?, ?, ?, ?)")
        .bind(id(8).0)
        .bind("@house")
        .bind("\tX")
        .bind("\rY")
        .execute(&pool)
        .await
        .unwrap();
    let release = ReleaseId(id(7).0);
    let notes = " =A1,\"café\"\r\nsecond line";
    create_release(
        &pool,
        release,
        &ReleaseDetails {
            name: "=1+1".into(),
            brand: Some("+label".into()),
            kind: Some("-type".into()),
            batch: Some("001".into()),
            notes: Some(notes.into()),
            age_years: Some(0),
            abv_bp: Some(4005),
            distillery_id: Some(id(8).0),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    create_bottle(
        &pool,
        id(1),
        release,
        BottleContents::new(700, 0, BottleStatus::Finished).unwrap(),
        Acquisition {
            cost: Some(caskhead::domain::Price {
                minor: i64::MAX,
                currency: "USD".into(),
            }),
            location: Some("@attic".into()),
            purchase_date: None,
        },
    )
    .await
    .unwrap();
    pool.close().await;
    let pool = storage::open(dir.path()).await.unwrap();
    let query = CollectionQuery::default();
    for (mode, prefix) in [(CsvMode::default(), "'"), (CsvMode::Raw, "")] {
        let mut output = Vec::new();
        export_csv(&pool, &query, mode, &mut output).await.unwrap();
        assert!(output.ends_with(b"\r\n"));
        let rows = csv::Reader::from_reader(&output[..])
            .records()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        for (n, text) in [
            (2, "+label"),
            (3, "=1+1"),
            (4, "-type"),
            (5, "@house"),
            (6, "\tX"),
            (7, "\rY"),
            (17, "@attic"),
            (19, notes),
        ] {
            assert_eq!(&row[n], format!("{prefix}{text}"));
        }
        assert_eq!(
            row.iter().skip(8).take(9).collect::<Vec<_>>(),
            [
                "0",
                "40.05",
                "001",
                "700",
                "0",
                "finished",
                "",
                "9223372036854775807",
                "USD"
            ]
        );
        assert_eq!(&row[18], "[]");
    }
    let (mut writer, reader) = tokio::io::duplex(8);
    drop(reader);
    assert!(
        export_csv(&pool, &query, CsvMode::default(), &mut writer)
            .await
            .is_err()
    );
    pool.close().await;
}

#[tokio::test]
async fn reject_unbounded_or_malformed_queries() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    check(&pool, &CollectionQuery::default(), &[], false).await;
    for query in [
        CollectionQuery {
            tag: Some("a".repeat(65)),
            ..Default::default()
        },
        CollectionQuery {
            page: 0,
            ..Default::default()
        },
        CollectionQuery {
            page_size: 0,
            ..Default::default()
        },
        CollectionQuery {
            page_size: 101,
            ..Default::default()
        },
        CollectionQuery {
            search: "é".repeat(257),
            ..Default::default()
        },
        CollectionQuery {
            search: "a\0b".into(),
            ..Default::default()
        },
        CollectionQuery {
            location: Some(" ".into()),
            ..Default::default()
        },
        CollectionQuery {
            kind: Some("a".repeat(513)),
            ..Default::default()
        },
    ] {
        assert!(matches!(
            collection(&pool, &query).await,
            Err(InventoryError::Invalid(_))
        ));
    }
    pool.close().await;
}
