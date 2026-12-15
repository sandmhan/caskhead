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

#[tokio::test]
async fn commit_rechecks_releases_and_never_creates_catalog_rows_for_skips() {
    use caskhead::application::{CsvDuplicatePolicy::*, CsvImportError::Rejected, import_csv};
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let first = csv([row(1, 10, "Rye")]);
    let stale = csv([row(2, 20, "Malt"), row(3, 10, "Rye")]);
    let (a, b) = tokio::join!(
        import_csv(&pool, &first, Reject),
        import_csv(&pool, &first, Reject)
    );
    let (saved, conflict) = match (a, b) {
        (Ok(saved), Err(Rejected(report))) | (Err(Rejected(report)), Ok(saved)) => (saved, report),
        outcomes => panic!("expected one commit and one duplicate rejection: {outcomes:?}"),
    };
    assert_eq!((saved.inserted, saved.skipped), (1, 0));
    assert_eq!(conflict.data_records, 1);
    assert_eq!(
        conflict.issues,
        [issue(2, CsvPreviewIssueKind::ExistingBottle)]
    );
    assert!(preview_csv(&pool, &stale).await.unwrap().issues.is_empty());
    change_release(
        &pool,
        ReleaseId(10u128.to_be_bytes()),
        1,
        ReleaseChange::Archive,
    )
    .await
    .unwrap();
    assert!(import_csv(&pool, &stale, Skip).await.is_err());
    let mut skipped = row(1, 30, "Duplicate");
    skipped[5] = "No orphan origin".into();
    let mixed = csv([row(2, 20, "Malt"), skipped]);
    assert!(import_csv(&pool, &mixed, Reject).await.is_err());
    let result = import_csv(&pool, &mixed, Skip).await.unwrap();
    assert_eq!((result.inserted, result.skipped), (1, 1));
    let counts: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM bottle), (SELECT count(*) FROM release),
                (SELECT count(*) FROM distillery)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(counts, (2, 2, 0));
    let repeated = csv([row(4, 40, "Other"), row(4, 40, "Other")]);
    assert!(import_csv(&pool, &repeated, Skip).await.is_err());
}

#[tokio::test]
async fn import_reuses_matching_release_across_batches_without_overwriting_private_fields() {
    use caskhead::application::{CsvDuplicatePolicy::*, CsvImportError, import_csv, release};
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let id = ReleaseId(10u128.to_be_bytes());
    let original = create_release(
        &pool,
        id,
        &ReleaseDetails {
            name: "Rye".into(),
            mash_bill: Some("Private details outside CSV".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let file = csv((1..=301).map(|i| row(i, 10, "Rye")));
    assert_eq!(
        import_csv(&pool, &file, Reject).await.unwrap().inserted,
        301
    );
    let changed = csv([row(302, 10, "Different")]);
    let Err(CsvImportError::Rejected(report)) = import_csv(&pool, &changed, Skip).await else {
        panic!("an inconsistent purchase must be rejected");
    };
    assert_eq!(
        report.issues,
        [issue(2, CsvPreviewIssueKind::ChangedRelease)]
    );
    assert_eq!(release(&pool, id).await.unwrap(), original);
}

#[tokio::test]
async fn import_shares_fresh_origins_by_full_triple_without_linking_existing_namesakes() {
    use caskhead::application::{CsvDuplicatePolicy, import_csv, release};
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let namesake_id = [5_u8; 16];
    sqlx::query(
        "INSERT INTO distillery(id, name, country, region) VALUES (?, 'Mill', 'US', 'North')",
    )
    .bind(namesake_id)
    .execute(&pool)
    .await
    .unwrap();
    let input = csv([(1, 10, "North"), (2, 20, "North"), (3, 30, "South")].map(
        |(bottle, release, region)| {
            let mut cells = row(bottle, release, "Rye");
            [cells[5], cells[6], cells[7]] = ["Mill", "US", region].map(str::to_owned);
            cells
        },
    ));
    assert_eq!(
        import_csv(&pool, &input, CsvDuplicatePolicy::Reject)
            .await
            .unwrap()
            .inserted,
        3
    );
    let mut origins = Vec::new();
    for value in [10_u128, 20, 30] {
        let id = release(&pool, ReleaseId(value.to_be_bytes()))
            .await
            .unwrap()
            .details
            .distillery_id
            .unwrap();
        assert_ne!(id, namesake_id);
        origins.push(id);
    }
    assert_eq!(origins[0], origins[1]);
    assert_ne!(origins[0], origins[2]);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM distillery")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 3);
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

const LONG_NOTE_MARKER: &str = "synthetic private note";

fn long_notes() -> String {
    let mut notes = format!(" {LONG_NOTE_MARKER},\"café\"\r\n{}", "é".repeat(8_000));
    let suffix = ",\"雪\" 🥃 ";
    notes.extend(std::iter::repeat_n(
        'x',
        16_384 - notes.len() - suffix.len(),
    ));
    notes.push_str(suffix);
    notes
}

#[tokio::test]
async fn long_notes_survive_raw_preview_and_import_at_the_byte_limit() {
    use caskhead::application::{CsvDuplicatePolicy, CsvImport, import_csv, release};
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let notes = long_notes();
    assert_eq!(notes.len(), 16_384);
    let mut cells = row(1, 10, "Rye");
    cells[19] = notes.clone();
    let input = csv([cells]);

    // CSV quoting makes the encoded cell longer than the decoded notes limit.
    let preview = preview_csv(&pool, &input).await.unwrap();
    assert_eq!(preview.data_records, 1);
    assert!(preview.issues.is_empty());
    assert_eq!(
        import_csv(&pool, &input, CsvDuplicatePolicy::Reject)
            .await
            .unwrap(),
        CsvImport {
            inserted: 1,
            skipped: 0
        }
    );
    pool.close().await;

    let reader = storage::open_current_read_only(dir.path()).await.unwrap();
    let saved = release(&reader, ReleaseId(10u128.to_be_bytes()))
        .await
        .unwrap();
    assert_eq!(saved.details.notes.as_deref(), Some(notes.as_str()));
}

#[tokio::test]
async fn long_notes_with_late_syntax_errors_report_logical_record_without_leaks_or_writes() {
    use caskhead::application::{CsvDuplicatePolicy, CsvImportError, import_csv};
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let mut first = row(1, 10, "Rye");
    first[5] = "Synthetic distillery".into();
    first[18] = "[\"oak\"]".into();
    first[19] = long_notes();
    let mut last = row(2, 20, "Malt");
    last[19] = long_notes();
    let raw = csv([first, last]);
    let end = b"\"\r\n";
    assert!(raw.ends_with(end));

    for (byte, reason) in [(0, "NUL byte in CSV"), (b'"', "unterminated quoted field")] {
        let mut input = raw.clone();
        // Inject near the end of record 3, after embedded CRLFs in both records.
        // An extra quote here escapes the final quote instead of closing the cell.
        input.insert(raw.len() - end.len(), byte);
        let expected = format!("CSV record 3: {reason}");

        let preview = preview_csv(&pool, &input).await.unwrap_err();
        assert!(matches!(
            preview,
            CsvPreviewError::InvalidCsv { record: 3, reason: actual } if actual == reason
        ));
        assert_eq!(preview.to_string(), expected);
        assert!(!format!("{preview:?}").contains(LONG_NOTE_MARKER));

        let import = import_csv(&pool, &input, CsvDuplicatePolicy::Reject)
            .await
            .unwrap_err();
        assert!(matches!(
            import,
            CsvImportError::Preview(CsvPreviewError::InvalidCsv { record: 3, reason: actual })
                if actual == reason
        ));
        assert_eq!(import.to_string(), expected);
        assert!(!format!("{import:?}").contains(LONG_NOTE_MARKER));
    }

    let counts: (i64, i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM distillery), (SELECT count(*) FROM release),
                (SELECT count(*) FROM bottle), (SELECT count(*) FROM bottle_history),
                (SELECT count(*) FROM bottle_metadata), (SELECT count(*) FROM bottle_tag)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(counts, (0, 0, 0, 0, 0, 0));
}
