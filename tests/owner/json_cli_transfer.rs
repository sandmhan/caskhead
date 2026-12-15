//! F03/F15 (#7/#15): round-trip two owner-entered purchases through the real CLI.
use caskhead::storage;
use serde_json::Value;
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

/// Consume the stopped, disposable owner fixture and return the imported store.
pub(super) async fn transfer(source: TempDir) -> TempDir {
    // Import only accepts an existing, current, empty database.
    let destination = tempdir().unwrap();
    storage::open(destination.path())
        .await
        .unwrap()
        .close()
        .await;
    tokio::task::spawn_blocking(move || round_trip(source, destination))
        .await
        .unwrap()
}

fn round_trip(source: TempDir, destination: TempDir) -> TempDir {
    let files = tempdir().unwrap();
    let input = files.path().join("source.json");
    let reexport = files.path().join("imported.json");

    export(files.path(), source.path(), "source.json");
    let bytes = fs::read(&input).unwrap();
    let before = snapshot(&bytes);

    let source_path = source.path().to_owned();
    source.close().unwrap();
    assert!(
        !source_path.try_exists().unwrap(),
        "source must be gone before import"
    );

    run(
        files.path(),
        destination.path(),
        &[
            "import",
            "source.json",
            "--format",
            "json",
            "--yes",
            "--json",
        ],
        b"{\"imported\":true}\n",
    );
    let unchanged = fs::read(&input).unwrap();
    assert!(unchanged == bytes, "import changed the snapshot file");

    export(files.path(), destination.path(), "imported.json");
    let after = snapshot(&fs::read(reexport).unwrap());
    assert!(after == before, "re-export changed the logical snapshot");
    files.close().unwrap();
    destination
}

fn export(files: &Path, store: &Path, name: &str) {
    run(
        files,
        store,
        &["export", "--format", "json", "--output", name, "--json"],
        b"{\"exported\":true}\n",
    );
}

fn run(files: &Path, store: &Path, args: &[&str], report: &[u8]) {
    let operation = args[0];
    let output = Command::new(env!("CARGO_BIN_EXE_caskhead"))
        .current_dir(files)
        .arg("--data-dir")
        .arg(fs::canonicalize(store).unwrap())
        .args(args)
        .output()
        .expect("could not run caskhead");
    // Match both streams exactly without printing private values if the CLI leaks them.
    assert_eq!(output.status.code(), Some(0), "CLI {operation} failed");
    assert!(output.stderr.is_empty(), "CLI {operation} wrote to stderr");
    assert!(output.stdout == report, "unexpected CLI {operation} report");
}

fn snapshot(bytes: &[u8]) -> Value {
    let mut document: Value = serde_json::from_slice(bytes).expect("expected a JSON snapshot");
    let envelope = document.as_object_mut().expect("expected a JSON object");
    assert_eq!(envelope.len(), 3, "wrong version 1 envelope");
    let timestamp = envelope.remove("exported_at").expect("missing export time");
    let actual = timestamp
        .as_str()
        .expect("expected UTC timestamp")
        .as_bytes();
    let layout = b"0000-00-00T00:00:00Z";
    assert!(
        actual.len() == layout.len()
            && actual.iter().zip(layout).all(|(&byte, &marker)| {
                if marker == b'0' {
                    byte.is_ascii_digit()
                } else {
                    byte == marker
                }
            }),
        "expected version 1 UTC timestamp layout"
    );
    assert!(document["schema_version"].as_u64() == Some(1));
    let entities = document["entities"].as_object().expect("missing entities");
    assert_eq!(entities.len(), 19);
    assert!(entities.values().all(Value::is_array));
    assert_eq!(entities["bottle"].as_array().unwrap().len(), 2);
    // Everything except the export time must survive, including types and array order.
    document
}
