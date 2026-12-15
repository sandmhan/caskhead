//! Atomic raw CSV import against temporary SQLite collections (F14, #15).
use caskhead::{
    application::{
        BottleChange, CsvDuplicatePolicy, CsvImport, CsvImportError, CsvMode, CsvPreviewIssueKind,
        bottle, bottle_metadata, change_bottle, create_bottle, create_release, export_csv,
        import_csv, release,
    },
    domain::{
        Acquisition, BottleContents, BottleId, BottleMetadata, BottleStatus, CollectionQuery,
        Price, ReleaseDetails, ReleaseId,
    },
    storage,
};
use sqlx::SqlitePool;
use std::collections::BTreeMap;

const SHARED: ReleaseId = ReleaseId(0x4d16a803_f80e_46b1_8b70_f45356a22100_u128.to_be_bytes());
const OTHER: ReleaseId = ReleaseId(0x4d16a803_f80e_46b1_8b70_f45356a22101_u128.to_be_bytes());
const FIRST: BottleId = BottleId(0x3d16a803_f80e_46b1_8b70_f45356a22101_u128.to_be_bytes());
const SECOND: BottleId = BottleId(0x3d16a803_f80e_46b1_8b70_f45356a22102_u128.to_be_bytes());
const THIRD: BottleId = BottleId(0x3d16a803_f80e_46b1_8b70_f45356a22103_u128.to_be_bytes());
const NOTES: &str = " =A1,\"café\"\r\nsecond line";

async fn store() -> (tempfile::TempDir, SqlitePool) {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    (dir, pool)
}

async fn raw_csv(pool: &SqlitePool) -> Vec<u8> {
    let query = CollectionQuery {
        include_archived: true,
        ..Default::default()
    };
    let mut bytes = Vec::new();
    export_csv(pool, &query, CsvMode::Raw, &mut bytes)
        .await
        .unwrap();
    bytes
}

async fn synthetic_export() -> Vec<u8> {
    let (_dir, pool) = store().await;
    // No public distillery creation use case; seed only this lookup via SQL.
    let distillery = 0x8d16a803_f80e_46b1_8b70_f45356a22101_u128.to_be_bytes();
    sqlx::query("INSERT INTO distillery(id, name, country, region) VALUES (?, ?, ?, ?)")
        .bind(distillery)
        .bind("@Test Distillery")
        .bind("Test Country")
        .bind("North, Test Region")
        .execute(&pool)
        .await
        .unwrap();
    for (id, details) in [
        (
            SHARED,
            ReleaseDetails {
                name: "=Test Release".into(),
                brand: Some("+Test Brand".into()),
                kind: Some("-Test Type".into()),
                distillery_id: Some(distillery),
                age_years: Some(0),
                abv_bp: Some(4005),
                batch: Some("001".into()),
                notes: Some(NOTES.into()),
                ..Default::default()
            },
        ),
        (
            OTHER,
            ReleaseDetails {
                name: "Sparse Release".into(),
                ..Default::default()
            },
        ),
    ] {
        create_release(&pool, id, &details).await.unwrap();
    }
    for (id, product, ml, status, acquisition, tags) in [
        (
            FIRST,
            SHARED,
            321,
            BottleStatus::Opened,
            Acquisition {
                purchase_date: Some("2024-02-29".into()),
                cost: Some(Price {
                    minor: i64::MAX,
                    currency: "USD".into(),
                }),
                location: Some("@shelf\nlower row".into()),
            },
            vec!["A,\"B\"".into(), "line one\nline two".into()],
        ),
        (
            SECOND,
            SHARED,
            750,
            BottleStatus::Sealed,
            Acquisition::default(),
            vec!["@fault-marker".into()],
        ),
        (
            THIRD,
            OTHER,
            0,
            BottleStatus::Finished,
            Acquisition::default(),
            vec![],
        ),
    ] {
        let contents = BottleContents::new(750, ml, status).unwrap();
        let saved = create_bottle(&pool, id, product, contents, acquisition)
            .await
            .unwrap();
        if !tags.is_empty() {
            let metadata = BottleMetadata::new(tags, vec![]).unwrap();
            change_bottle(&pool, id, saved.revision, BottleChange::Metadata(metadata))
                .await
                .unwrap();
        }
    }
    let bytes = raw_csv(&pool).await;
    pool.close().await;
    bytes
}

fn rows_by_id(bytes: &[u8]) -> BTreeMap<String, csv::StringRecord> {
    let mut rows = BTreeMap::new();
    for row in csv::Reader::from_reader(bytes).records() {
        let row = row.unwrap();
        assert!(
            rows.insert(row[0].to_owned(), row).is_none(),
            "duplicate bottle ID"
        );
    }
    rows
}

#[tokio::test]
async fn raw_round_trip_preserves_ids_fields_and_shared_release_and_handles_replay() {
    let bytes = synthetic_export().await;
    let expected = rows_by_id(&bytes);
    assert_eq!(expected.len(), 3);
    let (dir, pool) = store().await;
    assert_eq!(
        import_csv(&pool, &bytes, CsvDuplicatePolicy::Reject)
            .await
            .unwrap(),
        CsvImport {
            inserted: 3,
            skipped: 0,
        }
    );
    pool.close().await;

    let pool = storage::open(dir.path()).await.unwrap();
    // Compare all represented columns, not the original row order or unrepresented revisions.
    assert_eq!(rows_by_id(&raw_csv(&pool).await), expected);
    for (id, product, tags) in [
        (FIRST, SHARED, &["a,\"b\"", "line one\nline two"][..]),
        (SECOND, SHARED, &["@fault-marker"][..]),
        (THIRD, OTHER, &[][..]),
    ] {
        let saved = bottle(&pool, id).await.unwrap();
        assert_eq!(saved.release_id, product);
        assert_eq!(saved.revision, 1);
        assert!(!saved.archived);
        let metadata = bottle_metadata(&pool, id, saved.revision).await.unwrap();
        assert_eq!(metadata.tags().collect::<Vec<_>>(), tags);
    }
    let shared = release(&pool, SHARED).await.unwrap();
    assert_eq!(shared.details.name, "=Test Release");
    assert_eq!(shared.details.notes.as_deref(), Some(NOTES));
    let Err(CsvImportError::Rejected(report)) =
        import_csv(&pool, &bytes, CsvDuplicatePolicy::Reject).await
    else {
        panic!("replay must be rejected because the bottle IDs exist");
    };
    assert_eq!(report.data_records, 3);
    assert_eq!(report.issues.len(), 3);
    for (record, issue) in (2..=4).zip(report.issues) {
        assert_eq!(issue.record, record);
        assert_eq!(issue.kind, CsvPreviewIssueKind::ExistingBottle);
    }
    assert_eq!(rows_by_id(&raw_csv(&pool).await), expected);

    // Skip must not overwrite a local edit, even when the original CSV is valid.
    let saved = bottle(&pool, FIRST).await.unwrap();
    let edited = change_bottle(
        &pool,
        FIRST,
        saved.revision,
        BottleChange::Acquisition(Acquisition {
            location: Some("Moved after import".into()),
            ..saved.acquisition
        }),
    )
    .await
    .unwrap();
    let before = rows_by_id(&raw_csv(&pool).await);
    assert_eq!(
        import_csv(&pool, &bytes, CsvDuplicatePolicy::Skip)
            .await
            .unwrap(),
        CsvImport {
            inserted: 0,
            skipped: 3,
        }
    );
    pool.close().await;

    let pool = storage::open(dir.path()).await.unwrap();
    assert_eq!(rows_by_id(&raw_csv(&pool).await), before);
    assert_eq!(bottle(&pool, FIRST).await.unwrap(), edited);
    assert_eq!(release(&pool, SHARED).await.unwrap(), shared);
    pool.close().await;
}

fn invalidate_last_row(bytes: &[u8]) -> Vec<u8> {
    let mut reader = csv::Reader::from_reader(bytes);
    let header = reader.headers().unwrap().clone();
    let remaining = header
        .iter()
        .position(|field| field == "remaining_ml")
        .unwrap();
    let mut rows = reader.records().collect::<Result<Vec<_>, _>>().unwrap();
    assert!(rows.len() > 1);
    let last = rows.pop().unwrap();
    let mut invalid: Vec<_> = last.iter().collect();
    invalid[remaining] = "4294967295"; // Parses as u32 but is above the fixture's capacity.
    let mut writer = csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer(Vec::new());
    writer.write_record(&header).unwrap();
    for row in rows {
        writer.write_record(&row).unwrap();
    }
    writer.write_record(invalid).unwrap();
    writer.into_inner().unwrap()
}

async fn assert_no_imported_rows(pool: &SqlitePool) {
    // Export alone would miss orphaned releases, distilleries or metadata markers.
    let counts: (i64, i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM distillery), (SELECT count(*) FROM release),
                (SELECT count(*) FROM bottle), (SELECT count(*) FROM bottle_history),
                (SELECT count(*) FROM bottle_metadata), (SELECT count(*) FROM bottle_tag)",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(counts, (0, 0, 0, 0, 0, 0));
}

#[tokio::test]
async fn invalid_later_row_leaves_no_imported_rows_after_reopen() {
    let bytes = invalidate_last_row(&synthetic_export().await);
    let (dir, pool) = store().await;
    assert!(
        import_csv(&pool, &bytes, CsvDuplicatePolicy::Reject)
            .await
            .is_err()
    );
    pool.close().await;

    let pool = storage::open(dir.path()).await.unwrap();
    assert_no_imported_rows(&pool).await;
    pool.close().await;
}

#[tokio::test]
async fn injected_sql_failure_rolls_back_import_after_reopen() {
    let bytes = synthetic_export().await;
    let (dir, pool) = store().await;
    // Fail at a tag write, after its bottle, release and metadata parent exist.
    sqlx::query(
        "CREATE TRIGGER fail_csv_tag AFTER INSERT ON bottle_tag
         WHEN NEW.tag = '@fault-marker'
         BEGIN
             SELECT RAISE(ABORT, 'injected CSV tag failure');
         END",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(matches!(
        import_csv(&pool, &bytes, CsvDuplicatePolicy::Reject).await,
        Err(CsvImportError::Storage)
    ));
    assert_no_imported_rows(&pool).await;
    // Restore the exact expected schema before the normal reopen checks it.
    sqlx::query("DROP TRIGGER fail_csv_tag")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;

    let pool = storage::open(dir.path()).await.unwrap();
    assert_no_imported_rows(&pool).await;
    // Identical bytes succeed without the fault, so the error was not CSV validation.
    assert!(
        import_csv(&pool, &bytes, CsvDuplicatePolicy::Reject)
            .await
            .is_ok()
    );
    assert_eq!(rows_by_id(&raw_csv(&pool).await), rows_by_id(&bytes));
    pool.close().await;
}
