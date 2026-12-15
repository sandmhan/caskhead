//! F14–F17 (#17): one end-to-end CLI portability journey with synthetic data.
use std::{fs, path::Path, process::Command};

use caskhead::{
    application::{bottle, export_json},
    domain::{Acquisition, BottleContents, BottleId, BottleStatus, Price},
    storage,
};
use serde_json::{Value, json};
use tempfile::tempdir;

const HEADER: &str = "bottle_id,release_id,brand,name,type,distillery,country,region,age_years,abv_percent,batch,capacity_ml,remaining_ml,status,purchase_date,cost_minor,currency,location,tags,notes";
const IDS: [BottleId; 2] = [BottleId([1; 16]), BottleId([2; 16])];

fn run(root: &Path, store: &Path, args: &[&str], expected: Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_caskhead"))
        .current_dir(root)
        .env("CASKHEAD_DATA_DIR", store)
        .env("TMPDIR", root)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{args:?}: {output:?}");
    assert!(output.stderr.is_empty(), "{args:?}: {output:?}");
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        expected
    );
}

async fn readback(store: &Path) -> (Vec<caskhead::domain::Bottle>, Value) {
    let pool = storage::open_current_read_only(store).await.unwrap();
    let mut bottles = Vec::new();
    for id in IDS {
        bottles.push(bottle(&pool, id).await.unwrap());
    }
    let mut bytes = Vec::new();
    export_json(&pool, &mut bytes).await.unwrap();
    pool.close().await;
    let mut document: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(document["entities"]["bottle"].as_array().unwrap().len(), 2);
    (bottles, document["entities"].take())
}

#[tokio::test]
async fn csv_to_logical_json_and_backup_preserves_filtered_purchases() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let source = root.join("source");
    let imported = root.join("imported");
    let restored = root.join("restored");
    for dir in [&source, &imported] {
        storage::open(dir).await.unwrap().close().await;
    }
    let mut writer = csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer(Vec::new());
    writer.write_record(HEADER.split(',')).unwrap();
    for (id, remaining, cost, tag, location) in [
        (
            "01010101-0101-0101-0101-010101010101",
            "325",
            "5100",
            r#"["keep"]"#,
            "Shelf A",
        ),
        (
            "02020202-0202-0202-0202-020202020202",
            "575",
            "6200",
            r#"["other"]"#,
            "Shelf B",
        ),
    ] {
        writer
            .write_record([
                id,
                "03030303-0303-0303-0303-030303030303",
                "Synthetic",
                "Journey",
                "Rye",
                "",
                "",
                "",
                "",
                "",
                "",
                "750",
                remaining,
                "opened",
                "2024-02-29",
                cost,
                "USD",
                location,
                tag,
                "Synthetic note",
            ])
            .unwrap();
    }
    let input = writer.into_inner().unwrap();
    fs::write(root.join("input.csv"), &input).unwrap();

    run(
        root,
        &source,
        &["import", "input.csv", "--preview", "--json"],
        json!({"data_records": 2, "issues": []}),
    );
    run(
        root,
        &source,
        &[
            "import",
            "input.csv",
            "--yes",
            "--duplicates",
            "reject",
            "--json",
        ],
        json!({"inserted": 2, "skipped": 0}),
    );
    assert_eq!(fs::read(root.join("input.csv")).unwrap(), input);
    let expected = readback(&source).await;
    assert_eq!(
        expected.0[0].contents,
        BottleContents::new(750, 325, BottleStatus::Opened).unwrap()
    );
    assert_eq!(
        expected.0[1].contents,
        BottleContents::new(750, 575, BottleStatus::Opened).unwrap()
    );
    for (index, cost, location) in [(0, 5100, "Shelf A"), (1, 6200, "Shelf B")] {
        assert_eq!(
            expected.0[index].acquisition,
            Acquisition {
                purchase_date: Some("2024-02-29".into()),
                cost: Some(Price {
                    minor: cost,
                    currency: "USD".into()
                }),
                location: Some(location.into()),
            }
        );
    }
    assert_eq!(expected.0[0].release_id, expected.0[1].release_id);

    run(
        root,
        &source,
        &[
            "export",
            "--format",
            "json",
            "--output",
            "snapshot.json",
            "--json",
        ],
        json!({"exported": true}),
    );
    run(
        root,
        &imported,
        &[
            "import",
            "snapshot.json",
            "--format",
            "json",
            "--yes",
            "--json",
        ],
        json!({"imported": true}),
    );
    run(
        root,
        &source,
        &["backup", "--output", "backup.zip", "--json"],
        json!({"created": true}),
    );
    run(
        root,
        &source,
        &[
            "restore",
            "backup.zip",
            "--to-new",
            "restored",
            "--yes",
            "--json",
        ],
        json!({"restored": true}),
    );

    for (store, file) in [
        (&source, "source.csv"),
        (&imported, "imported.csv"),
        (&restored, "restored.csv"),
    ] {
        assert_eq!(readback(store).await, expected);
        run(
            root,
            store,
            &[
                "export", "--format", "csv", "--output", file, "--tag", "keep", "--json",
            ],
            json!({"exported": true}),
        );
    }
    let filtered = fs::read(root.join("source.csv")).unwrap();
    for file in ["imported.csv", "restored.csv"] {
        assert_eq!(fs::read(root.join(file)).unwrap(), filtered);
    }
    let rows = csv::Reader::from_reader(filtered.as_slice())
        .records()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(&rows[0][0], "01010101-0101-0101-0101-010101010101");
    assert_eq!(&rows[0][12], "325");
    assert_eq!(&rows[0][15], "5100");
}
