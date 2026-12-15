//! F11/F17 (#17): private, read-only flight generation through the actual binary.
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

use caskhead::storage;
use serde::Deserialize;
use sqlx::SqlitePool;
use tempfile::TempDir;

const FIXTURE: &str = "
    WITH releases(n, name, brand, kind, retired) AS (VALUES
        (1, 'Private Label O''Brien 100%_ Cask', NULL, 'Rye', '2024-01-01'),
        (2, 'Private House Cask', 'Private Brand O''Brien 100%_', 'Rye', NULL),
        (3, 'Private Label O''Brien 100xy_ Cask', NULL, 'Rye', NULL),
        (4, 'Private Label O''Brien 100%x Cask', NULL, 'Rye', NULL),
        (5, 'Private Label O''Brien 100%_ Cask', NULL, 'Rye Blend', NULL))
    INSERT INTO release (id, name, brand, type, notes, archive_at)
    SELECT unhex(printf('%032x', n)), name, brand, kind, 'private-release-note', retired
    FROM releases;

    WITH purchases(n, release, ml, state, shelf) AS (VALUES
        (1,  1,   1, 'opened',   'private-shelf'),
        (2,  1, 210, 'opened',   'private-shelf'),
        (3,  2, 300, 'opened',   'private-shelf'),
        (4,  3, 300, 'opened',   'private-shelf'),
        (5,  4, 300, 'opened',   'private-shelf'),
        (6,  5, 300, 'opened',   'private-shelf'),
        (7,  1, 300, 'opened',   'private-shelf annex'),
        (8,  1, 300, 'opened',   'private-shelf'),
        (9,  1, 750, 'sealed',   'private-shelf'),
        (10, 1,   0, 'finished', 'private-shelf'),
        (11, 1, 300, 'opened',   'private-shelf'),
        (12, 1, 300, 'opened',   'private-shelf annex'))
    INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status, location,
                        cost_minor, currency)
    SELECT unhex(printf('1234abcde5674890acdef1234567%04x', n)), unhex(printf('%032x', release)),
           750, ml, state, shelf, 314159265, 'USD' FROM purchases;

    INSERT INTO bottle_metadata (bottle_id, revision) SELECT id, revision FROM bottle;
    INSERT INTO bottle_tag (bottle_id, revision, tag) SELECT id, revision, 'oak' FROM bottle;
    INSERT INTO bottle_tag (bottle_id, revision, tag) SELECT id, revision, 'smoke' FROM bottle;
    INSERT INTO bottle_tag (bottle_id, revision, tag)
        SELECT id, revision, 'other-shelf-only' FROM bottle WHERE location = 'private-shelf annex';
    UPDATE bottle SET revision = 2 WHERE id = x'1234abcde5674890acdef12345670008';
    INSERT INTO bottle_metadata (bottle_id, revision)
        VALUES (x'1234abcde5674890acdef12345670008', 2);
    INSERT INTO bottle_tag (bottle_id, revision, tag)
        VALUES (x'1234abcde5674890acdef12345670008', 2, 'toasted-oak');
    UPDATE bottle SET archive_at = '2024-01-02', revision = 2
        WHERE id = x'1234abcde5674890acdef1234567000b';
    INSERT INTO tasting (id, bottle_id, date, notes)
        VALUES (zeroblob(16), x'1234abcde5674890acdef12345670008', '2024-01-02',
                'private-tasting-note');
    INSERT INTO tasting_tag (tasting_id, tag) VALUES (zeroblob(16), 'oak');";

const FILTERS: &[&str] = &[
    "--search",
    "o'BRIEN 100%_",
    "--type",
    "rYE",
    "--location",
    "PRIVATE-SHELF",
];

async fn setup() -> (TempDir, SqlitePool) {
    let dir = tempfile::tempdir().unwrap();
    let writer = storage::open(dir.path()).await.unwrap();
    // Place all committed fixture rows in the WAL; leave the writer open.
    sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
        .execute(&writer)
        .await
        .unwrap();
    sqlx::raw_sql(FIXTURE).execute(&writer).await.unwrap();
    (dir, writer)
}

fn run(path: &Path, count: &str, filters: &[&str], json: bool) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_caskhead"));
    command
        .current_dir(path)
        .env_remove("CASKHEAD_DATA_DIR")
        .arg("--data-dir")
        .arg(path)
        .args(["tasting", "generate", "--count", count])
        .args(filters);
    if json {
        command.arg("--json");
    }
    command.output().unwrap()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    host_assignments: Vec<Assignment>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Assignment {
    slot: usize,
    bottle_id: String,
}

fn assert_success(output: &Output, json: bool, count: usize, eligible: &[u16]) {
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let mut ids: Vec<_> = if json {
        let report: Report = serde_json::from_slice(&output.stdout).unwrap();
        report
            .host_assignments
            .into_iter()
            .enumerate()
            .map(|(index, assignment)| {
                assert_eq!(assignment.slot, index + 1);
                assignment.bottle_id
            })
            .collect()
    } else {
        let text = std::str::from_utf8(&output.stdout).unwrap();
        let mut lines = text.lines();
        assert_eq!(lines.next(), Some("Private host assignments"));
        lines
            .enumerate()
            .map(|(index, line)| {
                line.strip_prefix(&format!("{}: ", index + 1))
                    .unwrap_or_else(|| panic!("unexpected assignment line: {line:?}"))
                    .to_owned()
            })
            .collect()
    };
    // Slot ordering is tested before sorting. Check the exact count, unique
    // IDs, and membership without assuming which bottle is drawn first.
    assert_eq!(ids.len(), count, "{ids:?}");
    ids.sort_unstable();
    assert!(ids.windows(2).all(|pair| pair[0] != pair[1]), "{ids:?}");
    let expected: Vec<_> = eligible
        .iter()
        .map(|n| format!("1234abcd-e567-4890-acde-f1234567{n:04x}"))
        .collect();
    // Exact ID spelling also rules out extra text on the assignment lines.
    for id in ids {
        assert!(expected.contains(&id), "unexpected ID {id:?}");
    }
}

#[tokio::test]
async fn generate_projects_only_private_host_assignments_without_writes() {
    let (dir, writer) = setup().await;
    let db = dir.path().join("caskhead.sqlite3");
    let wal = dir.path().join("caskhead.sqlite3-wal");
    let db_before = fs::read(&db).unwrap();
    let wal_before = fs::read(&wal).unwrap();
    assert!(!wal_before.is_empty());
    let filtered = [FILTERS, &["--tag", " OaK "]].concat();

    let unfiltered = &[1, 2, 3, 4, 5, 6, 7, 8, 12];
    // Exercise both a subset draw and a draw of the complete eligible pool.
    assert_success(&run(dir.path(), "2", &[], false), false, 2, unfiltered);
    assert_success(&run(dir.path(), "9", &[], true), true, 9, unfiltered);
    for json in [false, true] {
        assert_success(&run(dir.path(), "3", &filtered, json), json, 3, &[1, 2, 3]);
    }

    assert_eq!(fs::read(db).unwrap(), db_before);
    assert_eq!(fs::read(wal).unwrap(), wal_before);
    writer.close().await;
}

#[tokio::test]
async fn insufficient_and_disjoint_filters_exit_two_without_assignments() {
    let (dir, writer) = setup().await;
    // The decoys exercise sealed/finished/archived status, literal search,
    // exact type/location, and current (not historical or tasting) tags.
    // Asking for four fails only when all decoys are excluded.
    let insufficient = [FILTERS, &["--tag", " OaK "]].concat();
    // Two otherwise-eligible bottles have this tag, but neither is on the
    // requested shelf. It is the combination, not an unknown tag, that fails.
    let disjoint = [FILTERS, &["--tag", "other-shelf-only"]].concat();
    for json in [false, true] {
        for (count, filters) in [("4", &insufficient), ("2", &disjoint)] {
            let output = run(dir.path(), count, filters, json);
            assert_eq!(output.status.code(), Some(2), "{output:?}");
            assert!(output.stdout.is_empty(), "{output:?}");
            let stderr = String::from_utf8(output.stderr)
                .unwrap()
                .to_ascii_lowercase();
            assert!(!stderr.trim().is_empty(), "{stderr:?}");
            for private in [
                "private-shelf",
                "private-release-note",
                "private-tasting-note",
                "private label",
                "private brand",
                "o'brien",
                "other-shelf-only",
                "1234abcd",
                "314159265",
            ] {
                assert!(!stderr.contains(private), "{stderr:?}");
            }
        }
    }
    writer.close().await;
}
