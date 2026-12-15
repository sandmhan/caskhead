use caskhead::{
    application::{
        BottleChange, CsvMode, CsvPreviewError, CsvPreviewIssue, CsvPreviewIssueKind,
        ReleaseChange, change_bottle, change_release, create_release, create_release_with_bottle,
        export_csv, preview_csv,
    },
    domain::{
        Acquisition, BottleContents, BottleId, BottleStatus, CollectionQuery, ReleaseDetails,
        ReleaseId,
    },
    storage,
};

const HEADER: &str = "bottle_id,release_id,brand,name,type,distillery,country,region,age_years,abv_percent,batch,capacity_ml,remaining_ml,status,purchase_date,cost_minor,currency,location,tags,notes";

fn row(bottle: u128, release: u128, name: &str) -> [String; 20] {
    let uuid = |id: u128| format!("00000000-0000-0000-0000-{id:012x}");
    [
        uuid(bottle),
        uuid(release),
        String::new(),
        name.into(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        "750".into(),
        "750".into(),
        "sealed".into(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        "[]".into(),
        String::new(),
    ]
}

fn csv(rows: impl IntoIterator<Item = [String; 20]>) -> Vec<u8> {
    let mut writer = csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer(Vec::new());
    writer.write_record(HEADER.split(',')).unwrap();
    for row in rows {
        writer.write_record(row).unwrap();
    }
    writer.into_inner().unwrap()
}

fn issue(record: usize, kind: CsvPreviewIssueKind) -> CsvPreviewIssue {
    CsvPreviewIssue { record, kind }
}

fn full() -> BottleContents {
    BottleContents::new(750, 750, BottleStatus::Sealed).unwrap()
}

#[tokio::test]
async fn raw_export_previews_without_writing_or_interpreting_formulas() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let origin_id = 99u128.to_be_bytes();
    sqlx::query("INSERT INTO distillery (id, name, country, region) VALUES (?, 'Sample Distillery', 'US', '')")
        .bind(origin_id)
        .execute(&pool)
        .await
        .unwrap();
    let details = ReleaseDetails {
        name: "=Rye, \"Reserve\"".into(),
        distillery_id: Some(origin_id),
        notes: Some("first\r\nprivate second line".into()),
        release_year: Some(2024), // Not a CSV column; don't compare it.
        ..Default::default()
    };
    let bottle_id = BottleId(1u128.to_be_bytes());
    let release_id = ReleaseId(2u128.to_be_bytes());
    create_release_with_bottle(
        &pool,
        release_id,
        &details,
        bottle_id,
        full(),
        Acquisition::default(),
    )
    .await
    .unwrap();
    let mut raw = Vec::new();
    export_csv(&pool, &CollectionQuery::default(), CsvMode::Raw, &mut raw)
        .await
        .unwrap();

    let file = dir.path().join("caskhead.sqlite3");
    let wal = file.with_extension("sqlite3-wal");
    let before = (std::fs::read(&file).unwrap(), std::fs::read(&wal).unwrap());
    let reader = storage::open_current_read_only(dir.path()).await.unwrap();
    let preview = preview_csv(&reader, &raw).await.unwrap();
    assert_eq!(preview.data_records, 1);
    assert_eq!(
        preview.issues,
        [issue(2, CsvPreviewIssueKind::ExistingBottle)]
    );

    // A different physical bottle can share the exact same release.
    let raw = String::from_utf8(raw)
        .unwrap()
        .replacen(&row(1, 2, "")[0], &row(3, 2, "")[0], 1);
    assert!(
        preview_csv(&reader, raw.as_bytes())
            .await
            .unwrap()
            .issues
            .is_empty()
    );
    let changed = raw.replacen(",Sample Distillery,US,,", ",Sample Distillery,CA,,", 1);
    let preview = preview_csv(&reader, changed.as_bytes()).await.unwrap();
    assert_eq!(
        preview.issues,
        [issue(2, CsvPreviewIssueKind::ChangedRelease)]
    );
    reader.close().await;
    assert_eq!(
        before,
        (std::fs::read(file).unwrap(), std::fs::read(wal).unwrap())
    );
}

#[tokio::test]
async fn identifies_all_conflicting_rows_in_order_without_echoing_values() {
    use CsvPreviewIssueKind::*;
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let bottle = BottleId(1u128.to_be_bytes());
    let release = ReleaseId(10u128.to_be_bytes());
    create_release_with_bottle(
        &pool,
        release,
        &ReleaseDetails {
            name: "Rye".into(),
            ..Default::default()
        },
        bottle,
        full(),
        Acquisition::default(),
    )
    .await
    .unwrap();
    change_bottle(&pool, bottle, 1, BottleChange::Archive)
        .await
        .unwrap();
    let retired = ReleaseId(11u128.to_be_bytes());
    create_release(
        &pool,
        retired,
        &ReleaseDetails {
            name: "Retired".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    change_release(&pool, retired, 1, ReleaseChange::Archive)
        .await
        .unwrap();

    let mut invalid = row(6, 50, "private\nvalue");
    invalid[18] = "private-tags".into();
    let input = csv([
        row(1, 12, "Rye"),
        row(2, 20, "Repeats"),
        row(2, 20, "Repeats"),
        row(3, 30, "Release A"),
        row(4, 30, "Release B"),
        invalid,
        row(7, 10, "Changed"),
        row(8, 11, "Retired"),
        row(9, 40, "New"),
    ]
    .into_iter()
    // Cross the lookup batch boundary without shifting record numbers.
    .chain((1000..1300).map(|id| row(id, 40, "New")))
    .chain([row(500, 10, "Changed")]));
    let preview = preview_csv(&pool, &input).await.unwrap();
    assert_eq!(preview.data_records, 310);
    assert_eq!(
        preview.issues,
        [
            issue(2, ExistingBottle),
            issue(3, RepeatedBottleId),
            issue(4, RepeatedBottleId),
            issue(5, ConflictingReleaseRows),
            issue(6, ConflictingReleaseRows),
            issue(7, InvalidField("tags")),
            issue(8, ChangedRelease),
            issue(9, RetiredRelease),
            issue(311, ChangedRelease),
        ]
    );
    assert!(!format!("{preview:?}").contains("private"));
}

#[tokio::test]
async fn preview_checks_the_last_batch_and_conflicts_across_all_batches() {
    use CsvPreviewIssueKind::*;
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    create_release_with_bottle(
        &pool,
        ReleaseId(9999u128.to_be_bytes()),
        &ReleaseDetails {
            name: "Saved".into(),
            ..Default::default()
        },
        BottleId(9999u128.to_be_bytes()),
        full(),
        Acquisition::default(),
    )
    .await
    .unwrap();
    let input = csv((1..=10_000).map(|n| match n {
        9998 => row(n, 1, "New"),
        9999 => row(n, n, "Saved"),
        10_000 => row(1, 1, "Changed"),
        _ => row(n, n, "New"),
    }));
    let preview = preview_csv(&pool, &input).await.unwrap();
    assert_eq!(preview.data_records, 10_000);
    assert_eq!(
        preview.issues,
        [
            issue(2, RepeatedBottleId),
            issue(9999, ConflictingReleaseRows),
            issue(10_000, ExistingBottle),
            issue(10_001, RepeatedBottleId),
        ]
    );
}

#[tokio::test]
async fn raw_origin_is_compared_verbatim_and_spreadsheet_protection_is_not_undone() {
    use CsvPreviewIssueKind::ChangedRelease;
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    sqlx::query("INSERT INTO distillery(id,name,country,region) VALUES(?, ?, ?, ?)")
        .bind([5_u8; 16])
        .bind("@mill")
        .bind("\tUS")
        .bind("\rNorth")
        .execute(&pool)
        .await
        .unwrap();
    let details = ReleaseDetails {
        name: "Rye".into(),
        distillery_id: Some([5; 16]),
        batch: Some("001".into()),
        abv_bp: Some(4005),
        age_years: Some(0),
        ..Default::default()
    };
    let bottle = BottleId(1u128.to_be_bytes());
    let acquisition = Acquisition {
        purchase_date: Some("2024-02-29".into()),
        cost: Some(caskhead::domain::Price {
            minor: i64::MAX,
            currency: "USD".into(),
        }),
        location: Some("Shelf, \"East\"".into()),
    };
    create_release_with_bottle(
        &pool,
        ReleaseId(2u128.to_be_bytes()),
        &details,
        bottle,
        full(),
        acquisition,
    )
    .await
    .unwrap();
    let tags =
        caskhead::domain::BottleMetadata::new(vec!["Rare".into(), "gift".into()], vec![]).unwrap();
    change_bottle(&pool, bottle, 1, BottleChange::Metadata(tags))
        .await
        .unwrap();
    for mode in [CsvMode::Raw, CsvMode::SpreadsheetSafe] {
        let mut output = Vec::new();
        export_csv(&pool, &CollectionQuery::default(), mode, &mut output)
            .await
            .unwrap();
        // A new bottle referencing an existing release, with all origin fields.
        let data =
            String::from_utf8(output)
                .unwrap()
                .replacen(&row(1, 2, "")[0], &row(3, 2, "")[0], 1);
        let report = preview_csv(&pool, data.as_bytes()).await.unwrap();
        if mode == CsvMode::Raw {
            assert!(report.issues.is_empty());
            for field in ["@mill", "\tUS", "\rNorth"] {
                let changed = data.replace(field, "different");
                assert_eq!(
                    preview_csv(&pool, changed.as_bytes()).await.unwrap().issues,
                    [issue(2, ChangedRelease)]
                );
            }
        } else {
            assert_eq!(report.issues, [issue(2, ChangedRelease)]);
        }
    }
}

#[tokio::test]
async fn malformed_input_fails_before_storage_and_empty_input_needs_no_lookup() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    pool.close().await;
    let mut input = csv([row(1, 10, "one\nlogical record")]);
    input.extend_from_slice(b"\"private\"suffix");
    let error = preview_csv(&pool, &input).await.unwrap_err();
    assert!(matches!(
        error,
        CsvPreviewError::InvalidCsv {
            record: 3,
            reason: "text after closing quote"
        }
    ));
    assert!(!format!("{error:?}").contains("private"));
    let preview = preview_csv(&pool, &csv([])).await.unwrap();
    assert_eq!(preview.data_records, 0);
    assert!(preview.issues.is_empty());
    assert!(matches!(
        preview_csv(&pool, &csv([row(1, 10, "Valid")])).await,
        Err(CsvPreviewError::Storage)
    ));
}
