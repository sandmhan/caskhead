//! F16 (#8): verify and recover the owner HTTP download at the CLI boundary.
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Output},
};

const ARCHIVE: &str = "owner.zip";
const TRUNCATED: &str = "owner-truncated.zip";

/// Return the private workspace guard and the recovered directory for Server::with_pool.
pub(super) fn recover(zip: &[u8]) -> (tempfile::TempDir, tempfile::TempDir) {
    let private = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let root = fs::canonicalize(private.path()).unwrap();
    // Keep the TempDir guard, but the CLI must publish to a nonexistent path.
    let recovered = tempfile::tempdir_in(&root).unwrap();
    let destination = recovered.path();
    fs::remove_dir(destination).unwrap();
    let name = destination.file_name().unwrap().to_str().unwrap();
    assert!(fs::read_dir(&root).unwrap().next().is_none());
    assert!(zip.len() > 1, "expected the complete owner ZIP");

    write_archive(&root.join(ARCHIVE), zip);
    write_archive(&root.join(TRUNCATED), &zip[..zip.len() / 2]);
    let inputs = snapshot(&root);
    let confirm = ["--to-new", name, "--yes"];

    let out = run(&root, TRUNCATED, &confirm);
    refused(&out, 2, b"caskhead: invalid or unsupported backup");
    assert!(
        snapshot(&root) == inputs,
        "truncated restore must leave inputs intact and publish nothing"
    );

    let out = run(&root, ARCHIVE, &["--preview"]);
    succeeded(&out, b"{\"verified\":true}\n");
    assert!(snapshot(&root) == inputs, "preview changed or left files");

    let out = run(&root, ARCHIVE, &confirm);
    succeeded(&out, b"{\"restored\":true}\n");
    let published = snapshot(&root);
    assert!(destination.join("caskhead.sqlite3").is_file());
    assert!(
        published
            .iter()
            .filter(|(path, _)| !path.starts_with(name))
            .eq(inputs.iter()),
        "restore changed inputs or left files outside the destination"
    );

    let out = run(&root, ARCHIVE, &confirm);
    refused(&out, 1, b"caskhead: recovery failed;");
    assert!(
        snapshot(&root) == published,
        "retry changed the recovered store or its inputs"
    );

    fs::remove_file(root.join(TRUNCATED)).unwrap();
    fs::remove_file(root.join(ARCHIVE)).unwrap();
    assert!(
        snapshot(&root)
            .iter()
            .eq(published.iter().filter(|(path, _)| path.starts_with(name))),
        "only the recovered store should remain before reopening"
    );
    (private, recovered)
}

fn write_archive(path: &Path, bytes: &[u8]) {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .unwrap()
        .write_all(bytes)
        .unwrap();
}

fn run(root: &Path, archive: &str, flags: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_caskhead"))
        .current_dir(root)
        .env("TMPDIR", root)
        .env("CASKHEAD_DATA_DIR", root.join("absent-collection"))
        .args(["restore", archive])
        .args(flags)
        .arg("--json")
        .output()
        .expect("could not run caskhead restore")
}

#[track_caller]
fn succeeded(out: &Output, json: &[u8]) {
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty(), "restore wrote to stderr");
    assert!(out.stdout == json, "unexpected restore JSON report");
}

#[track_caller]
fn refused(out: &Output, code: i32, diagnostic: &[u8]) {
    assert_eq!(out.status.code(), Some(code));
    assert!(out.stdout.is_empty(), "refused restore wrote to stdout");
    assert!(out.stderr.starts_with(diagnostic), "wrong restore error");
}

#[derive(PartialEq, Eq)]
enum Entry {
    Directory(u32),
    File(u32, Vec<u8>),
}

// Compare names, bytes and permissions, but not access times.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Entry> {
    fn visit(root: &Path, dir: &Path, entries: &mut BTreeMap<PathBuf, Entry>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let metadata = fs::symlink_metadata(&path).unwrap();
            let mode = metadata.permissions().mode() & 0o777;
            let name = path.strip_prefix(root).unwrap().to_owned();
            if metadata.is_dir() {
                entries.insert(name, Entry::Directory(mode));
                visit(root, &path, entries);
            } else {
                assert!(
                    metadata.is_file(),
                    "unexpected entry type in recovery fixture"
                );
                entries.insert(name, Entry::File(mode, fs::read(path).unwrap()));
            }
        }
    }

    let mut entries = BTreeMap::new();
    visit(root, root, &mut entries);
    entries
}
