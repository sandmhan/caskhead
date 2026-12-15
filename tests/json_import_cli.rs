//! #15 (F15/F17): confirmed logical JSON import through the real CLI.

use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

use caskhead::{
    application::{
        BottleChange, add_tasting, change_bottle, create_bottle, create_release, export_json,
    },
    domain::{
        Acquisition, BottleContents, BottleId, BottleStatus, Price, Rating, ReleaseDetails,
        ReleaseId, TastingDraft, TastingId,
    },
    storage,
};
use serde_json::{Value, json};
use tempfile::tempdir;

const INPUT: &str = "private collection export.json";
const BAD_INPUT: &str = "private invalid import.json";
const RELEASE: ReleaseId = ReleaseId([0x11; 16]);
const FIRST: BottleId = BottleId([0x22; 16]);
const SECOND: BottleId = BottleId([0x33; 16]);
const TASTING: TastingId = TastingId([0x44; 16]);
const OTHER_RELEASE: ReleaseId = ReleaseId([0x55; 16]);
const MISSING_BOTTLE_ID: &str = "66666666-6666-6666-6666-666666666666";
const INVALID: &[u8] = b"caskhead: invalid or unsupported logical JSON collection\n";
const NOT_EMPTY: &[u8] = b"caskhead: JSON import requires an empty collection\n";
const USAGE: &[u8] = b"caskhead: invalid import arguments; use import --help\n";

fn run(root: &Path, live: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_caskhead"))
        .current_dir(root)
        .env("CASKHEAD_DATA_DIR", live)
        .env("TMPDIR", root)
        .args(args)
        .output()
        .unwrap()
}

fn import(root: &Path, live: &Path, input: &str, json: bool) -> Output {
    let path = root.join(input);
    let before = fs::read(&path).unwrap();
    let mut args = vec!["import", input, "--format", "json", "--yes"];
    if json {
        args.push("--json");
    }
    let output = run(root, live, &args);
    assert_eq!(fs::read(&path).unwrap(), before, "input file changed");
    output
}

fn assert_rejected(output: Output, diagnostic: &[u8]) {
    // Exact streams protect against disclosure of paths, arguments and document values.
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert_eq!(output.stderr, diagnostic, "{output:?}");
}

async fn export_fixture(root: &Path) -> Vec<u8> {
    let source = root.join("private-source");
    let pool = storage::open(&source).await.unwrap();
    create_release(
        &pool,
        RELEASE,
        &ReleaseDetails {
            name: "private sample release".into(),
            notes: Some("private café note\nsecond line".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    for (id, remaining, status, acquisition) in [
        (
            FIRST,
            500,
            BottleStatus::Opened,
            Acquisition {
                location: Some("private shelf".into()),
                cost: Some(Price {
                    minor: 9_007_199_254_740_993,
                    currency: "USD".into(),
                }),
                ..Default::default()
            },
        ),
        (SECOND, 750, BottleStatus::Sealed, Acquisition::default()),
    ] {
        create_bottle(
            &pool,
            id,
            RELEASE,
            BottleContents::new(750, remaining, status).unwrap(),
            acquisition,
        )
        .await
        .unwrap();
    }
    let tasting = TastingDraft {
        date: "2024-02-29".into(),
        rating: Some(Rating::from_tenths(0).unwrap()),
        notes: Some("private tasting note".into()),
        tags: vec!["Oak".into()],
        ..Default::default()
    };
    add_tasting(&pool, TASTING, tasting.for_bottle(FIRST).unwrap())
        .await
        .unwrap();
    change_bottle(&pool, FIRST, 1, BottleChange::Archive)
        .await
        .unwrap();
    pool.close().await;

    let output = run(
        root,
        &source,
        &["export", "--format", "json", "--output", INPUT],
    );
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    fs::read(root.join(INPUT)).unwrap()
}

async fn reopen_entities(live: &Path) -> Value {
    // A new read-only connection cannot turn a missing database into an empty one.
    let pool = storage::open_current_read_only(live).await.unwrap();
    let mut bytes = Vec::new();
    export_json(&pool, &mut bytes).await.unwrap();
    pool.close().await;
    // Only the envelope's export timestamp can differ.
    serde_json::from_slice::<Value>(&bytes).unwrap()["entities"].take()
}

#[tokio::test]
async fn cli_import_round_trips_linked_entities_in_both_output_modes() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let document: Value = serde_json::from_slice(&export_fixture(root).await).unwrap();
    assert_eq!(document["schema_version"], 1);
    let entities = &document["entities"];
    let release = "11111111-1111-1111-1111-111111111111";
    let first = "22222222-2222-2222-2222-222222222222";
    let second = "33333333-3333-3333-3333-333333333333";
    let tasting = "44444444-4444-4444-4444-444444444444";
    assert_eq!(entities["release"][0]["id"], release);
    assert_eq!(entities["bottle"].as_array().unwrap().len(), 2);
    for (index, id) in [first, second].into_iter().enumerate() {
        assert_eq!(entities["bottle"][index]["id"], id);
        assert_eq!(entities["bottle"][index]["release_id"], release);
    }
    assert_eq!(entities["bottle"][0]["cost_minor"], "9007199254740993");
    assert!(entities["bottle"][0]["archive_at"].is_string());
    assert_eq!(entities["bottle_history"][0]["bottle_id"], first);
    assert_eq!(entities["bottle_history"][0]["revision"], "1");
    assert_eq!(entities["tasting"][0]["id"], tasting);
    assert_eq!(entities["tasting"][0]["bottle_id"], first);
    assert_eq!(entities["tasting"][0]["rating"], 0);
    assert_eq!(
        entities["tasting_tag"],
        json!([{"tasting_id":tasting,"tag":"oak"}])
    );

    for (dir, json, stdout) in [
        (
            "private-text-destination",
            false,
            &b"JSON collection imported.\n"[..],
        ),
        (
            "private-json-destination",
            true,
            &b"{\"imported\":true}\n"[..],
        ),
    ] {
        let live = root.join(dir);
        storage::open(&live).await.unwrap().close().await;
        let output = import(root, &live, INPUT, json);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert_eq!(output.stdout, stdout, "{output:?}");
        assert!(output.stderr.is_empty(), "{output:?}");
        assert_eq!(&reopen_entities(&live).await, entities);
    }
}

#[tokio::test]
async fn cli_import_rejects_nonempty_and_invalid_documents_without_persisting_changes() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let bytes = export_fixture(root).await;

    // A release with no bottles still makes a collection nonempty.
    let nonempty = root.join("private-nonempty");
    let pool = storage::open(&nonempty).await.unwrap();
    create_release(
        &pool,
        OTHER_RELEASE,
        &ReleaseDetails {
            name: "private existing release".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    pool.close().await;
    let before = reopen_entities(&nonempty).await;
    assert_rejected(import(root, &nonempty, INPUT, true), NOT_EMPTY);
    assert_eq!(reopen_entities(&nonempty).await, before);

    let empty = root.join("private-empty");
    storage::open(&empty).await.unwrap().close().await;
    let before = reopen_entities(&empty).await;
    // Keep the release, bottles and history valid; the missing tasting link
    // is processed after inventory writes and must roll all of them back.
    let mut invalid: Value = serde_json::from_slice(&bytes).unwrap();
    invalid["entities"]["tasting"][0]["bottle_id"] = json!(MISSING_BOTTLE_ID);
    let broken_link = serde_json::to_vec(&invalid).unwrap();
    for bad in [&b"{\"private malformed record\": "[..], &broken_link[..]] {
        fs::write(root.join(BAD_INPUT), bad).unwrap();
        assert_rejected(import(root, &empty, BAD_INPUT, true), INVALID);
        assert_eq!(reopen_entities(&empty).await, before);
    }
}

#[test]
fn import_help_distinguishes_input_format_from_report_format() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let live = root.join("private-destination");
    let help = run(root, &live, &["import", "--help"]);
    assert!(help.status.success());
    assert!(help.stderr.is_empty());
    let text = String::from_utf8(help.stdout).unwrap();
    for option in ["--format", "csv", "json", "--yes", "--json", "empty"] {
        assert!(text.contains(option), "missing {option}: {text}");
    }
    assert!(!live.exists());
}

#[tokio::test]
async fn cli_import_usage_errors_are_fixed_and_do_not_import() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let before_input = export_fixture(root).await;
    let live = root.join("private-destination");
    storage::open(&live).await.unwrap().close().await;
    let before = reopen_entities(&live).await;

    for flags in [
        &["--format", "json", "--json"][..],
        &["--format", "json", "--preview"],
        &["--format", "json", "--preview", "--yes"],
        &["--format", "json", "--yes", "--duplicates", "reject"],
        &["--format", "json", "--yes", "--duplicates", "skip"],
        &["--format", "private-unknown-format", "--yes"],
        &["--format", "json", "--yes", "--private-unknown-flag"],
        &["--format", "json", "--yes", "private extra path.json"],
    ] {
        let mut args = vec!["import", INPUT];
        args.extend_from_slice(flags);
        assert_rejected(run(root, &live, &args), USAGE);
        assert_eq!(reopen_entities(&live).await, before, "{flags:?}");
    }
    assert_eq!(fs::read(root.join(INPUT)).unwrap(), before_input);
}
