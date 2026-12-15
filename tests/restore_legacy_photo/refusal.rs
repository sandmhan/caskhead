//! F16/F17 (#16, #17): a legacy photo hash mismatch must not replace a stopped collection.
use super::snapshot::tree as snapshot;
use super::*;

#[tokio::test]
async fn replace_refuses_legacy_photo_hash_mismatch_without_touching_original() {
    let legacy = legacy_photo().await;
    let parent = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let root = parent.path();
    let live = root.join("private-live");
    let previous = root.join("private-previous");
    let scratch = root.join("private-scratch");
    fs::create_dir(&scratch).unwrap();

    let pool = storage::open(&live).await.unwrap();
    let original = create_release_with_bottle(
        &pool,
        ReleaseId([3; 16]),
        &ReleaseDetails {
            name: "private-original-malt".into(),
            ..Default::default()
        },
        BottleId([4; 16]),
        BottleContents::new(750, 750, BottleStatus::Sealed).unwrap(),
        Acquisition::default(),
    )
    .await
    .unwrap();
    set_bottle_photo(&pool, original.id, original.revision, picture(42).await)
        .await
        .unwrap();
    close_original(pool, &live).await;
    fs::write(live.join("local-notes.txt"), b"private original notes").unwrap();

    let control = root.join("private-schema-5.zip");
    fs::write(&control, legacy.zip(&legacy.png)).unwrap();
    let input = root.join("private-mismatched-photo.zip");
    let replacement = picture(99).await;
    assert_ne!(replacement.png(), legacy.png.as_slice());
    // Same database, path and image dimensions. The fixture writer gives the
    // new canonical PNG the correct manifest digest and ZIP CRC, not a new DB hash.
    fs::write(&input, legacy.zip(replacement.png())).unwrap();
    let before = snapshot(root);
    let restore = |file: &Path| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_caskhead"));
        cmd.current_dir(root)
            .env("TMPDIR", &scratch)
            .env("CASKHEAD_DATA_DIR", &live)
            .arg("restore")
            .arg(file);
        cmd
    };

    let preview = restore(&control)
        .args(["--preview", "--json"])
        .output()
        .unwrap();
    assert!(preview.status.success(), "{preview:?}");
    assert!(preview.stderr.is_empty(), "{preview:?}");
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&preview.stdout).unwrap(),
        json!({"verified": true})
    );
    assert!(
        snapshot(root) == before,
        "preview changed files or left staging debris"
    );

    let refused = restore(&input)
        .arg("--replace")
        .arg(&live)
        .arg("--keep-original")
        .arg(&previous)
        .args(["--yes", "--json"])
        .output()
        .unwrap();
    assert_eq!(refused.status.code(), Some(2), "{refused:?}");
    assert!(refused.stdout.is_empty(), "{refused:?}");
    let diagnostic = String::from_utf8_lossy(&refused.stderr);
    // A usage error (also exit 2) must not pass this regression.
    assert!(
        diagnostic.contains("replacement refused") && diagnostic.contains("backup"),
        "{refused:?}"
    );
    for private in [
        root.to_str().unwrap(),
        "private-",
        "private original notes",
        "Synthetic legacy photo",
        legacy.photo_path.as_str(),
    ] {
        assert!(
            !diagnostic.contains(private),
            "private data disclosed: {refused:?}"
        );
    }
    assert!(
        snapshot(root) == before,
        "refusal changed the live collection or ZIPs, published the previous directory, or left staging debris"
    );
}
