//! F17: exit status, redacted diagnostics and filesystem state at the CLI boundary.

use std::{fs, os::unix::fs::PermissionsExt, process::Command};

const PRIVATE: &str = "private-fixture-";
const UNKNOWN_OPTION: &str = "--private-fixture-unknown=private-fixture-value";
const BLOCKER: &str = "private-fixture-not-a-directory";
const SENTINEL: &[u8] = b"synthetic file that must remain unchanged";

// Each row must be valid apart from the deliberately unavailable resources.
// Serve has no --json, and container-serve is not part of the native CLI.
const CASES: &[(&[&str], bool)] = &[
    (&["collection", "list"], true),
    (&["collection", "search", "private-fixture-search"], true),
    (
        &[
            "collection",
            "add",
            "--name",
            "private-fixture-release",
            "--capacity-ml",
            "750",
            "--yes",
        ],
        true,
    ),
    (&["collection", "stats"], true),
    (&["wishlist", "list"], true),
    (
        &[
            "tasting",
            "generate",
            "--count",
            "2",
            "--location",
            "private-fixture-shelf",
        ],
        true,
    ),
    (&["import", "private-fixture-input.csv", "--preview"], true),
    (
        &[
            "import",
            "private-fixture-input.csv",
            "--yes",
            "--duplicates=reject",
        ],
        true,
    ),
    (
        &[
            "import",
            "private-fixture-input.csv",
            "--yes",
            "--duplicates=skip",
        ],
        true,
    ),
    (
        &[
            "import",
            "private-fixture-input.json",
            "--format=json",
            "--yes",
        ],
        true,
    ),
    (
        &[
            "export",
            "--format=csv",
            "--tag",
            "private-fixture-tag",
            "--output",
            "private-fixture-export.csv",
        ],
        true,
    ),
    (
        &[
            "export",
            "--format=json",
            "--output",
            "private-fixture-export.json",
        ],
        true,
    ),
    (&["backup", "--output", "private-fixture-backup.zip"], true),
    (&["restore", "private-fixture-input.zip", "--preview"], true),
    (
        &[
            "restore",
            "private-fixture-input.zip",
            "--to-new",
            "private-fixture-recovered",
            "--yes",
        ],
        true,
    ),
    (
        &[
            "restore",
            "private-fixture-input.zip",
            "--replace",
            "private-fixture-missing-live",
            "--keep-original",
            "private-fixture-previous",
            "--yes",
        ],
        true,
    ),
    (&["serve", "--port", "0"], false),
];

#[test]
fn unknown_private_option_exits_two_without_stdout_or_changes() {
    check_failures(2, Some(UNKNOWN_OPTION));
}

#[test]
fn unusable_storage_or_missing_input_exits_one_without_stdout_or_changes() {
    check_failures(1, None);
}

fn check_failures(code: i32, extra: Option<&str>) {
    let temp = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let root = temp.path().canonicalize().unwrap();
    let blocker = root.join(BLOCKER);
    fs::write(&blocker, SENTINEL).unwrap();
    // Even if a usage error falls through to storage, serve cannot create
    // this directory under a regular file and must fail before binding.
    let data_dir = blocker.join("collection");

    for &(args, supports_json) in CASES {
        let report_modes: &[bool] = if supports_json {
            &[false, true]
        } else {
            &[false]
        };
        for &json in report_modes {
            let invocation = args
                .iter()
                .copied()
                .chain(json.then_some("--json"))
                .chain(extra);
            let output = Command::new(env!("CARGO_BIN_EXE_caskhead"))
                .current_dir(&root)
                .env("CASKHEAD_DATA_DIR", &data_dir)
                .env("TMPDIR", &root)
                .args(invocation)
                .output()
                .unwrap();
            let stderr = String::from_utf8_lossy(&output.stderr);
            let label = format!("{args:?} (json={json}, expected exit {code})");
            assert_eq!(output.status.code(), Some(code), "{label}: {stderr}");
            assert!(output.stdout.is_empty(), "{label}: unexpected stdout");
            assert!(!stderr.trim().is_empty(), "{label}: missing diagnostic");
            assert!(
                !stderr.contains(PRIVATE) && !stderr.contains(root.to_string_lossy().as_ref()),
                "{label}: leaked fixture data: {stderr}"
            );

            // The only initial entry was a regular file, so checking all root
            // entries also catches leftover hidden staging, sidecars or output.
            let entries = fs::read_dir(&root)
                .unwrap()
                .map(|entry| entry.unwrap().file_name())
                .collect::<Vec<_>>();
            assert_eq!(entries, [BLOCKER], "{label}: unexpected directory entries");
            assert!(blocker.symlink_metadata().unwrap().is_file(), "{label}");
            assert_eq!(fs::read(&blocker).unwrap(), SENTINEL, "{label}");
        }
    }
}
