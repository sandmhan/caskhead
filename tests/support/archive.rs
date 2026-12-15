//! Build a format-1 fixture independently, including checksums for damaged inputs.
use serde_json::json;
use sha2::{Digest, Sha256};
use std::io::{Cursor, Write};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

pub const DB: &str = "caskhead.sqlite3";

pub fn archive(
    db: &[u8],
    photo: Option<(&str, &[u8])>,
    edit: impl FnOnce(&mut serde_json::Value),
) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .unix_permissions(0o600);
    let mut files = vec![];
    for (name, bytes) in std::iter::once((DB, db)).chain(photo) {
        zip.start_file(name, options).unwrap();
        zip.write_all(bytes).unwrap();
        let hash = Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        files.push(json!({"path": name, "size": bytes.len(), "sha256": hash}));
    }
    let mut manifest =
        json!({"format_version": 1, "app_version": "0.1.0", "schema_version": 12, "files": files});
    edit(&mut manifest);
    zip.start_file("manifest.json", options).unwrap();
    serde_json::to_writer(&mut zip, &manifest).unwrap();
    zip.finish().unwrap().into_inner()
}
