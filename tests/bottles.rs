//! Bottle use cases with real transactions, history triggers and a cold reopen.
use caskhead::{
    application::{
        BottleChange, InventoryError, ReleaseChange, bottle, bottle_metadata, bottle_revision,
        change_bottle, change_release, create_bottle, create_release, create_release_with_bottle,
        duplicate_bottle, release,
    },
    domain::{
        Acquisition, BottleContents, BottleId, BottleMetadata, BottleStatus, ContentsError,
        FieldValue, Price, ReleaseDetails, ReleaseId,
    },
    storage,
};

#[path = "support/archive.rs"]
mod fixture;

const PRODUCT: ReleaseId = ReleaseId(0x4216a803_f80e_46b1_8b70_f45356a22103_u128.to_be_bytes());
const FIRST: BottleId = BottleId(0x3216a803_f80e_46b1_8b70_f45356a22101_u128.to_be_bytes());
const SECOND: BottleId = BottleId(0x3216a803_f80e_46b1_8b70_f45356a22102_u128.to_be_bytes());

fn purchase(minor: i64) -> Acquisition {
    Acquisition {
        purchase_date: Some("2024-02-29".into()),
        cost: Some(Price {
            minor,
            currency: "USD".into(),
        }),
        location: Some("Shelf A".into()),
    }
}

async fn setup() -> (tempfile::TempDir, sqlx::SqlitePool) {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let release = ReleaseDetails {
        name: "Sample".into(),
        ..Default::default()
    };
    create_release(&pool, PRODUCT, &release).await.unwrap();
    let contents = BottleContents::new(750, 750, BottleStatus::Sealed).unwrap();
    let saved = create_bottle(&pool, FIRST, PRODUCT, contents, purchase(3400))
        .await
        .unwrap();
    assert_eq!(saved.revision, 1);
    assert_eq!(saved.acquisition, purchase(3400));
    assert_eq!(saved.contents, contents);
    (dir, pool)
}

#[tokio::test]
async fn add_to_selected_release_requires_current_active_revision() {
    use caskhead::application::{collection, create_bottle_at_revision};
    let (_dir, pool) = setup().await;
    let page = collection(&pool, &Default::default()).await.unwrap();
    let selected = &page.items[0];
    assert_eq!(selected.release_revision, 1);
    assert!(!selected.release_archived);
    let sealed = BottleContents::new(700, 700, BottleStatus::Sealed).unwrap();
    let add = |revision| {
        create_bottle_at_revision(
            &pool,
            SECOND,
            selected.bottle.release_id,
            revision,
            sealed,
            purchase(4200),
        )
    };
    change_release(&pool, PRODUCT, 1, ReleaseChange::Archive)
        .await
        .unwrap();
    let retired = collection(&pool, &Default::default()).await.unwrap();
    assert!(retired.items[0].release_archived);
    assert_eq!(retired.items[0].release_revision, 2);
    assert!(matches!(add(2).await, Err(InventoryError::Archived)));
    change_release(&pool, PRODUCT, 2, ReleaseChange::Restore)
        .await
        .unwrap();
    assert!(matches!(
        add(selected.release_revision).await,
        Err(InventoryError::Conflict)
    ));
    assert!(matches!(
        bottle(&pool, SECOND).await,
        Err(InventoryError::Missing)
    ));
    let saved = add(3).await.unwrap();
    assert_eq!(saved.release_id, PRODUCT);
    assert_eq!(saved.contents, sealed);
    assert_eq!(saved.acquisition, purchase(4200));
    assert!(matches!(add(3).await, Err(InventoryError::Conflict)));
    assert_eq!(release(&pool, PRODUCT).await.unwrap().revision, 3);
    assert_eq!(
        bottle(&pool, FIRST).await.unwrap().acquisition,
        purchase(3400)
    );
    pool.close().await;
}

#[tokio::test]
async fn manual_entry_saves_both_or_neither_across_restart() {
    let (dir, pool) = setup().await;
    let new_id = ReleaseId(0x4216a803_f80e_46b1_8b70_f45356a22104_u128.to_be_bytes());
    let details = ReleaseDetails {
        name: "Another sample".into(),
        abv_bp: Some(4300),
        ..Default::default()
    };
    let contents = BottleContents::new(700, 500, BottleStatus::Opened).unwrap();
    let enter = |release_id, bottle_id, minor| {
        create_release_with_bottle(
            &pool,
            release_id,
            &details,
            bottle_id,
            contents,
            purchase(minor),
        )
    };
    assert!(matches!(
        enter(new_id, SECOND, -1).await,
        Err(InventoryError::Invalid("cost_minor"))
    ));
    assert!(matches!(
        release(&pool, new_id).await,
        Err(InventoryError::Missing)
    ));
    // The second INSERT fails after the new release passed validation.
    assert!(matches!(
        enter(new_id, FIRST, 200).await,
        Err(InventoryError::Conflict)
    ));
    assert!(matches!(
        release(&pool, new_id).await,
        Err(InventoryError::Missing)
    ));
    assert!(matches!(
        enter(PRODUCT, SECOND, 200).await,
        Err(InventoryError::Conflict)
    ));
    assert!(matches!(
        bottle(&pool, SECOND).await,
        Err(InventoryError::Missing)
    ));

    let (a, b) = tokio::join!(enter(new_id, SECOND, 200), enter(new_id, SECOND, 200));
    let saved = match (a, b) {
        (Ok(saved), Err(InventoryError::Conflict)) | (Err(InventoryError::Conflict), Ok(saved)) => {
            saved
        }
        _ => panic!("expected one save and one replay conflict"),
    };
    assert_eq!(saved.revision, 1);
    assert_eq!(saved.release_id, new_id);
    assert_eq!(saved.contents, contents);
    assert_eq!(saved.acquisition, purchase(200));
    pool.close().await;

    let pool = storage::open(dir.path()).await.unwrap();
    assert_eq!(release(&pool, new_id).await.unwrap().details, details);
    assert_eq!(bottle(&pool, SECOND).await.unwrap(), saved);
    assert_eq!(
        release(&pool, PRODUCT).await.unwrap().details.name,
        "Sample"
    );
    assert_eq!(
        bottle(&pool, FIRST).await.unwrap().acquisition,
        purchase(3400)
    );
    pool.close().await;
}

async fn picture(value: u8) -> caskhead::media::Photo {
    let mut input = Vec::new();
    let mut writer = png::Encoder::new(&mut input, 2, 1).write_header().unwrap();
    writer.write_image_data(&[0, value]).unwrap();
    writer.finish().unwrap();
    caskhead::media::PhotoProcessor::default()
        .prepare(input)
        .await
        .unwrap()
}

#[tokio::test]
async fn private_photos_follow_revisions_across_restart() {
    use caskhead::application::{bottle_photo, set_bottle_photo};
    let (dir, pool) = setup().await;
    let first = picture(7).await;
    let expected = first.png().to_vec();
    let saved = set_bottle_photo(&pool, FIRST, 1, first).await.unwrap();
    assert_eq!(saved.revision, 2);
    assert!(matches!(
        set_bottle_photo(&pool, FIRST, 1, picture(2).await).await,
        Err(InventoryError::Conflict)
    ));
    duplicate_bottle(&pool, FIRST, 2, SECOND, purchase(500))
        .await
        .unwrap();
    let replacement = picture(99).await;
    let latest = replacement.png().to_vec();
    set_bottle_photo(&pool, FIRST, 2, replacement)
        .await
        .unwrap();
    change_bottle(&pool, FIRST, 3, BottleChange::Archive)
        .await
        .unwrap();
    assert!(matches!(
        set_bottle_photo(&pool, FIRST, 4, picture(3).await).await,
        Err(InventoryError::Archived)
    ));
    pool.close().await;

    let pool = storage::open(dir.path()).await.unwrap();
    assert_eq!(bottle_photo(&pool, FIRST, 1).await.unwrap(), None);
    assert_eq!(bottle_photo(&pool, SECOND, 1).await.unwrap(), None);
    assert_eq!(
        bottle_photo(&pool, FIRST, 2).await.unwrap(),
        Some(expected.clone())
    );
    assert_eq!(bottle_photo(&pool, FIRST, 4).await.unwrap(), Some(latest));
    assert!(matches!(
        bottle_photo(&pool, FIRST, 5).await,
        Err(InventoryError::Missing)
    ));
    let path: String = sqlx::query_scalar("SELECT relative_path FROM photo WHERE revision=2 AND width=2 AND height=1 AND mime='image/png' AND length(sha256)=32").fetch_one(&pool).await.unwrap();
    assert!(path.starts_with("photos/") && path.ends_with(".png"));
    let file = dir.path().join(path);
    assert_eq!(std::fs::read(&file).unwrap(), expected);
    assert_eq!(
        std::fs::read_dir(file.parent().unwrap()).unwrap().count(),
        2
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::{PermissionsExt, symlink};
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o077, 0);
        assert_eq!(
            file.parent()
                .unwrap()
                .metadata()
                .unwrap()
                .permissions()
                .mode()
                & 0o077,
            0
        );
        let copy = dir.path().join("other");
        std::fs::rename(&file, &copy).unwrap();
        symlink(copy, &file).unwrap();
        assert!(matches!(
            bottle_photo(&pool, FIRST, 2).await,
            Err(InventoryError::PhotoStorage)
        ));
        std::fs::remove_file(&file).unwrap();
    }
    std::fs::write(&file, vec![0; expected.len()]).unwrap();
    assert!(matches!(
        bottle_photo(&pool, FIRST, 2).await,
        Err(InventoryError::PhotoStorage)
    ));
    std::fs::remove_file(file).unwrap();
    assert!(matches!(
        bottle_photo(&pool, FIRST, 2).await,
        Err(InventoryError::PhotoStorage)
    ));
    pool.close().await;
}

#[tokio::test]
async fn scratch_restore_requires_a_real_unarchived_revision_for_each_photo() {
    use caskhead::application::set_bottle_photo;

    for damage in [
        "UPDATE photo SET revision=4",
        "UPDATE photo SET revision=3",
        "DELETE FROM bottle_history WHERE revision=2",
        "UPDATE bottle_history SET archive_at=CURRENT_TIMESTAMP WHERE revision=2",
    ] {
        let (live, pool) = setup().await;
        set_bottle_photo(&pool, FIRST, 1, picture(42).await)
            .await
            .unwrap();
        change_bottle(&pool, FIRST, 2, BottleChange::Archive)
            .await
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let valid = dir.path().join("valid.zip");
        storage::backup_zip(&pool, &valid).await.unwrap();
        drop(storage::restore_scratch(&valid, dir.path()).await.unwrap());

        // Keep a valid FK, image and matching hashes, but break the link to
        // the revision at which this image could actually have been attached.
        sqlx::query(damage).execute(&pool).await.unwrap();
        let damaged = dir.path().join("damaged.zip");
        assert!(
            matches!(
                storage::backup_zip(&pool, &damaged).await,
                Err(storage::Error::InvalidBackup)
            ),
            "published invalid revision: {damage}"
        );
        assert!(!damaged.exists());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        drop(storage::restore_scratch(&valid, dir.path()).await.unwrap());
        let path: String = sqlx::query_scalar("SELECT relative_path FROM photo")
            .fetch_one(&pool)
            .await
            .unwrap();
        pool.close().await;
        let bytes = std::fs::read(live.path().join(fixture::DB)).unwrap();
        let png = std::fs::read(live.path().join(&path)).unwrap();
        // Build the damaged archive independently of the production writer.
        std::fs::write(
            &damaged,
            fixture::archive(&bytes, Some((&path, &png)), |_| {}),
        )
        .unwrap();
        assert!(
            matches!(
                storage::restore_scratch(&damaged, dir.path()).await,
                Err(storage::Error::InvalidBackup)
            ),
            "accepted invalid revision: {damage}"
        );
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }
}

#[tokio::test]
async fn backup_zip_rejects_directory_syntax_without_creating_a_file() {
    let (_live, pool) = setup().await;
    let destination = tempfile::tempdir().unwrap();
    for directory in ["missing/", "another/."] {
        let result = storage::backup_zip(&pool, &destination.path().join(directory)).await;
        assert!(
            matches!(result, Err(storage::Error::Filesystem(e)) if e.kind() == std::io::ErrorKind::InvalidInput)
        );
    }
    assert_eq!(std::fs::read_dir(destination.path()).unwrap().count(), 0);
    pool.close().await;
}

#[tokio::test]
async fn backup_zip_reopens_a_completely_empty_collection() {
    use caskhead::{application::collection, domain::CollectionQuery};
    let live = tempfile::tempdir().unwrap();
    let pool = storage::open(live.path()).await.unwrap();
    let destination = tempfile::tempdir().unwrap();
    let path = destination.path().join("empty.zip");
    storage::backup_zip(&pool, &path).await.unwrap();
    pool.close().await;
    live.close().unwrap();

    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    assert_eq!(zip.len(), 2);
    let manifest: serde_json::Value =
        serde_json::from_reader(zip.by_name("manifest.json").unwrap()).unwrap();
    assert_eq!(manifest["files"].as_array().unwrap().len(), 1);
    assert_eq!(manifest["files"][0]["path"], "caskhead.sqlite3");
    let scratch = tempfile::tempdir().unwrap();
    let mut db = std::fs::File::create(scratch.path().join("caskhead.sqlite3")).unwrap();
    let size = std::io::copy(&mut zip.by_name("caskhead.sqlite3").unwrap(), &mut db).unwrap();
    assert!(size > 0);
    assert_eq!(manifest["files"][0]["size"], size);
    drop(db);
    let copy = storage::open(scratch.path()).await.unwrap();
    let page = collection(&copy, &CollectionQuery::default())
        .await
        .unwrap();
    assert!(page.items.is_empty());
    copy.close().await;
}

#[tokio::test]
async fn backup_zip_isolates_uncommitted_wal_purchase_changes() {
    use caskhead::{
        application::{bottle_photo, set_bottle_photo},
        domain::Bottle,
    };
    use sqlx::{Connection, SqliteConnection};

    let (live, pool) = setup().await;
    let image = picture(42).await;
    let png = image.png().to_vec();
    let before = set_bottle_photo(&pool, FIRST, 1, image).await.unwrap();
    assert_eq!(before.revision, 2);
    assert_eq!(before.acquisition, purchase(3400));
    let after = Bottle {
        acquisition: Acquisition {
            purchase_date: Some("2025-03-01".into()),
            cost: Some(Price {
                minor: 4200,
                currency: "CAD".into(),
            }),
            location: Some("Shelf B".into()),
        },
        revision: before.revision + 1,
        ..before.clone()
    };
    let destination = tempfile::tempdir().unwrap();
    let during_write = destination.path().join("during-write.zip");
    let after_commit = destination.path().join("after-commit.zip");

    let mut writer = SqliteConnection::connect_with(&pool.connect_options())
        .await
        .unwrap();
    let mode: String = sqlx::query_scalar("PRAGMA journal_mode")
        .fetch_one(&mut writer)
        .await
        .unwrap();
    assert_eq!(mode, "wal");
    // Leave the committed edit in the WAL for the second backup.
    sqlx::query("PRAGMA wal_autocheckpoint=0")
        .execute(&mut writer)
        .await
        .unwrap();
    let mut tx = writer.begin_with("BEGIN IMMEDIATE").await.unwrap();
    let price = after.acquisition.cost.as_ref().unwrap();
    let update = sqlx::query(
        "UPDATE bottle SET purchase_date=?, cost_minor=?, currency=?, location=?,
         updated_at=CURRENT_TIMESTAMP, revision=revision+1 WHERE id=? AND revision=?",
    )
    .bind(after.acquisition.purchase_date.as_deref())
    .bind(price.minor)
    .bind(price.currency.as_str())
    .bind(after.acquisition.location.as_deref())
    .bind(FIRST.0)
    .bind(before.revision)
    .execute(&mut *tx)
    .await
    .unwrap();
    assert_eq!(update.rows_affected(), 1);

    // Keep the write and its trigger-generated history uncommitted until the ZIP is complete.
    storage::backup_zip(&pool, &during_write).await.unwrap();
    tx.commit().await.unwrap();
    storage::backup_zip(&pool, &after_commit).await.unwrap();
    writer.close().await.unwrap();
    pool.close().await;
    live.close().unwrap();

    for (archive, expected) in [(&during_write, &before), (&after_commit, &after)] {
        let scratch = storage::restore_scratch(archive, destination.path())
            .await
            .unwrap();
        let copy = storage::open(scratch.path()).await.unwrap();
        assert_eq!(&bottle(&copy, FIRST).await.unwrap(), expected);
        let history: Vec<i64> = sqlx::query_scalar(
            "SELECT revision FROM bottle_history WHERE bottle_id=? ORDER BY revision",
        )
        .bind(FIRST.0)
        .fetch_all(&copy)
        .await
        .unwrap();
        assert_eq!(history, (1..expected.revision).collect::<Vec<_>>());
        assert_eq!(
            bottle_revision(&copy, FIRST, before.revision)
                .await
                .unwrap(),
            before
        );
        for revision in before.revision..=expected.revision {
            let restored_png = bottle_photo(&copy, FIRST, revision).await.unwrap();
            assert_eq!(restored_png.as_deref(), Some(png.as_slice()));
        }
        copy.close().await;
    }
}

#[tokio::test]
async fn backup_zip_contains_only_hashed_snapshot_files() {
    use caskhead::application::{bottle_photo, set_bottle_photo};
    use sha2::{Digest, Sha256};
    use std::{fs, io::Read, os::unix::fs::PermissionsExt};

    let (live, pool) = setup().await;
    let mut photos = Vec::new();
    for revision in 1..=2 {
        let image = picture(revision as u8).await;
        photos.push(image.png().to_vec());
        set_bottle_photo(&pool, FIRST, revision, image)
            .await
            .unwrap();
    }
    fs::write(live.path().join("photos/orphan.png"), b"private").unwrap();
    let destination = tempfile::tempdir().unwrap();
    let path = destination.path().join("collection.zip");
    storage::backup_zip(&pool, &path).await.unwrap();
    pool.close().await;
    live.close().unwrap();
    assert_eq!(fs::read_dir(destination.path()).unwrap().count(), 1);
    assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
    let mut zip = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    assert_eq!(zip.len(), 4);
    let manifest: serde_json::Value =
        serde_json::from_reader(zip.by_name("manifest.json").unwrap()).unwrap();
    assert_eq!(manifest["format_version"], 1);
    assert_eq!(manifest["schema_version"], 11);
    assert_eq!(manifest["app_version"], env!("CARGO_PKG_VERSION"));
    let files = manifest["files"].as_array().unwrap();
    assert_eq!(files.len(), 3);
    let scratch = tempfile::tempdir().unwrap();
    fs::create_dir(scratch.path().join("photos")).unwrap();
    for entry in files {
        let name = entry["path"].as_str().unwrap();
        let target = if name == "caskhead.sqlite3" {
            scratch.path().join(name)
        } else {
            let id = name
                .strip_prefix("photos/")
                .unwrap()
                .strip_suffix(".png")
                .unwrap();
            assert!(
                id.len() == 32
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            );
            scratch.path().join("photos").join(format!("{id}.png"))
        };
        let mut input = zip.by_name(name).unwrap();
        assert_eq!(input.compression(), zip::CompressionMethod::Stored);
        let mut bytes = Vec::new();
        input.read_to_end(&mut bytes).unwrap();
        assert_eq!(entry["size"], bytes.len());
        let hash = entry["sha256"].as_str().unwrap();
        assert_eq!(hash.len(), 64);
        for (pair, byte) in hash
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .zip(Sha256::digest(&bytes))
        {
            assert_eq!(pair, format!("{byte:02x}").as_bytes());
        }
        fs::write(target, bytes).unwrap();
    }
    let copy = storage::open(scratch.path()).await.unwrap();
    assert_eq!(
        bottle(&copy, FIRST).await.unwrap().acquisition,
        purchase(3400)
    );
    for (offset, expected) in photos.into_iter().enumerate() {
        assert_eq!(
            bottle_photo(&copy, FIRST, offset as i64 + 2).await.unwrap(),
            Some(expected)
        );
    }
    copy.close().await;
}

#[tokio::test]
async fn scratch_restore_validates_history_without_the_original() {
    use caskhead::{
        application::{CsvMode, bottle_photo, export_csv, set_bottle_photo},
        domain::CollectionQuery,
    };
    use std::{fs, os::unix::fs::PermissionsExt};
    let (live, pool) = setup().await;
    let parent = tempfile::tempdir().unwrap();
    let archive = parent.path().join("cellar.zip");
    change_bottle(&pool, FIRST, 1, BottleChange::Metadata(labels()))
        .await
        .unwrap();
    for i in 2..=3 {
        set_bottle_photo(&pool, FIRST, i, picture(i as u8).await)
            .await
            .unwrap();
    }
    let second = duplicate_bottle(&pool, FIRST, 4, SECOND, purchase(7200))
        .await
        .unwrap();
    let query = CollectionQuery {
        tag: Some("gift".into()),
        ..Default::default()
    };
    let mut before = Vec::new();
    export_csv(&pool, &query, CsvMode::default(), &mut before)
        .await
        .unwrap();
    let mut csv = csv::Reader::from_reader(before.as_slice());
    let mut rows = csv.records();
    let row = rows.next().unwrap().unwrap();
    assert_eq!(&row[0], "3216a803-f80e-46b1-8b70-f45356a22101");
    assert_eq!(&row[15], "3400");
    assert!(rows.next().is_none());
    storage::backup_zip(&pool, &archive).await.unwrap();
    pool.close().await;
    live.close().unwrap();
    let copy = storage::restore_scratch(&archive, parent.path())
        .await
        .unwrap();
    let photos = copy.path().join("photos");
    let mut paths = vec![
        copy.path().to_owned(),
        copy.path().join("caskhead.sqlite3"),
        photos.clone(),
    ];
    paths.extend(fs::read_dir(photos).unwrap().map(|e| e.unwrap().path()));
    assert_eq!(paths.len(), 5);
    for path in paths {
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
    }
    let restored = storage::open(copy.path()).await.unwrap();
    let mut after = Vec::new();
    export_csv(&restored, &query, CsvMode::default(), &mut after)
        .await
        .unwrap();
    assert_eq!(after, before);
    assert_eq!(bottle(&restored, SECOND).await.unwrap(), second);
    assert_eq!(
        bottle(&restored, FIRST).await.unwrap().acquisition,
        purchase(3400)
    );
    assert_eq!(
        bottle_metadata(&restored, FIRST, 4).await.unwrap(),
        labels()
    );
    for i in 2..=3 {
        assert_eq!(
            bottle_photo(&restored, FIRST, i + 1)
                .await
                .unwrap()
                .unwrap(),
            picture(i as u8).await.png()
        );
    }
    restored.close().await;
    drop(copy);
    assert_eq!(fs::read_dir(parent.path()).unwrap().count(), 1);
}

#[tokio::test]
async fn backup_zip_never_overwrites_or_publishes_a_partial_copy() {
    use caskhead::application::set_bottle_photo;
    let (live, pool) = setup().await;
    let destination = tempfile::tempdir().unwrap();
    let path = destination.path().join("backup.zip");
    std::fs::write(&path, b"keep").unwrap();
    assert!(storage::backup_zip(&pool, &path).await.is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"keep");
    std::fs::remove_file(&path).unwrap();
    let alias = destination.path().join("alias");
    std::os::unix::fs::symlink(live.path(), &alias).unwrap();
    assert!(
        storage::backup_zip(&pool, &alias.join("backup.zip"))
            .await
            .is_err()
    );
    assert!(!live.path().join("backup.zip").exists());
    std::fs::remove_file(alias).unwrap();
    set_bottle_photo(&pool, FIRST, 1, picture(99).await)
        .await
        .unwrap();
    std::fs::remove_dir_all(live.path().join("photos")).unwrap();
    assert!(storage::backup_zip(&pool, &path).await.is_err());
    assert_eq!(std::fs::read_dir(destination.path()).unwrap().count(), 0);
    pool.close().await;
}

#[tokio::test]
async fn staged_snapshot_reopens_without_live_wal_or_photo_directory() {
    use caskhead::application::{bottle_photo, set_bottle_photo};
    let (live, pool) = setup().await;
    let parent = tempfile::tempdir().unwrap();
    change_bottle(&pool, FIRST, 1, BottleChange::Metadata(labels()))
        .await
        .unwrap();
    let mut images = Vec::new();
    for value in [7, 8] {
        let photo = picture(value).await;
        images.push(photo.png().to_vec());
        set_bottle_photo(&pool, FIRST, 1 + images.len() as i64, photo)
            .await
            .unwrap();
    }
    std::fs::write(live.path().join("photos/orphan.png"), b"not referenced").unwrap();
    let last = picture(9).await;
    images.push(last.png().to_vec());
    let (stage, edit) = tokio::join!(
        storage::stage_snapshot(&pool, parent.path()),
        set_bottle_photo(&pool, FIRST, 4, last)
    );
    assert_eq!(edit.unwrap().revision, 5);
    let stage = stage.unwrap();
    pool.close().await;
    live.close().unwrap();
    assert_eq!(
        stage.path().parent().unwrap(),
        parent.path().canonicalize().unwrap()
    );
    assert_eq!(std::fs::read_dir(stage.path()).unwrap().count(), 2);
    let scratch = storage::open(stage.path()).await.unwrap();
    let saved = bottle(&scratch, FIRST).await.unwrap();
    assert!(matches!(saved.revision, 4 | 5));
    assert_eq!(saved.acquisition, purchase(3400));
    assert_eq!(
        bottle_metadata(&scratch, FIRST, saved.revision)
            .await
            .unwrap(),
        labels()
    );
    let versions = (saved.revision - 2) as usize;
    assert_eq!(
        std::fs::read_dir(stage.path().join("photos"))
            .unwrap()
            .count(),
        versions
    );
    for (i, expected) in images.into_iter().take(versions).enumerate() {
        assert_eq!(
            bottle_photo(&scratch, FIRST, i as i64 + 3).await.unwrap(),
            Some(expected)
        );
    }
    scratch.close().await;
    drop(stage);
    assert_eq!(std::fs::read_dir(parent.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn staged_snapshot_handles_empty_and_multiple_photo_batches() {
    use caskhead::application::{bottle_photo, set_bottle_photo};
    use std::os::unix::fs::PermissionsExt;
    let (_live, pool) = setup().await;
    let parent = tempfile::tempdir().unwrap();
    let empty = storage::stage_snapshot(&pool, parent.path()).await.unwrap();
    assert_eq!(
        std::fs::read_dir(empty.path().join("photos"))
            .unwrap()
            .count(),
        0
    );
    drop(empty);
    for i in 1..=129 {
        set_bottle_photo(&pool, FIRST, i, picture(i as u8).await)
            .await
            .unwrap();
    }
    change_bottle(&pool, FIRST, 130, BottleChange::Archive)
        .await
        .unwrap();
    let stage = storage::stage_snapshot(&pool, parent.path()).await.unwrap();
    pool.close().await;
    let photos = stage.path().join("photos");
    let mut paths = vec![
        stage.path().to_owned(),
        stage.path().join("caskhead.sqlite3"),
        photos.clone(),
    ];
    paths.extend(
        std::fs::read_dir(photos)
            .unwrap()
            .map(|entry| entry.unwrap().path()),
    );
    assert_eq!(paths.len(), 3 + 129);
    for path in paths {
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
    }
    let scratch = storage::open(stage.path()).await.unwrap();
    assert!(bottle(&scratch, FIRST).await.unwrap().archived);
    for i in 1..=129 {
        assert_eq!(
            bottle_photo(&scratch, FIRST, i + 1).await.unwrap().unwrap(),
            picture(i as u8).await.png()
        );
    }
    scratch.close().await;
}

#[tokio::test]
async fn staged_snapshot_refuses_damaged_history_and_cleans_up() {
    use caskhead::application::{bottle_photo, set_bottle_photo};
    let (live, pool) = setup().await;
    let parent = tempfile::tempdir().unwrap();
    set_bottle_photo(&pool, FIRST, 1, picture(7).await)
        .await
        .unwrap();
    let replacement = picture(8).await;
    let expected = replacement.png().to_vec();
    set_bottle_photo(&pool, FIRST, 2, replacement)
        .await
        .unwrap();
    let name: String = sqlx::query_scalar("SELECT relative_path FROM photo WHERE revision=2")
        .fetch_one(&pool)
        .await
        .unwrap();
    let old = live.path().join(name);
    std::fs::write(&old, &expected).unwrap();
    assert!(storage::stage_snapshot(&pool, parent.path()).await.is_err());
    std::fs::remove_file(old).unwrap();
    assert!(storage::stage_snapshot(&pool, parent.path()).await.is_err());
    assert_eq!(std::fs::read_dir(parent.path()).unwrap().count(), 0);
    assert_eq!(bottle_photo(&pool, FIRST, 3).await.unwrap(), Some(expected));
    pool.close().await;
}

#[tokio::test]
async fn competing_photos_publish_only_the_winning_file() {
    use caskhead::application::{bottle_photo, set_bottle_photo};
    let (dir, pool) = setup().await;
    let left = picture(1).await;
    let right = picture(2).await;
    let expected = [left.png().to_vec(), right.png().to_vec()];
    let results = tokio::join!(
        set_bottle_photo(&pool, FIRST, 1, left),
        set_bottle_photo(&pool, FIRST, 1, right)
    );
    let winner = match results {
        (Ok(_), Err(InventoryError::Conflict)) => 0,
        (Err(InventoryError::Conflict), Ok(_)) => 1,
        _ => panic!("expected exactly one conflict"),
    };
    assert_eq!(
        bottle_photo(&pool, FIRST, 2).await.unwrap().unwrap(),
        expected[winner]
    );
    assert_eq!(
        std::fs::read_dir(dir.path().join("photos"))
            .unwrap()
            .count(),
        1
    );
    pool.close().await;
}

#[cfg(unix)]
#[tokio::test]
async fn photo_failure_leaves_no_history_or_files() {
    use caskhead::application::set_bottle_photo;
    let (dir, pool) = setup().await;
    let outside = tempfile::tempdir().unwrap();
    let photos = dir.path().join("photos");
    std::os::unix::fs::symlink(outside.path(), &photos).unwrap();
    assert!(matches!(
        set_bottle_photo(&pool, FIRST, 1, picture(1).await).await,
        Err(InventoryError::PhotoStorage)
    ));
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
    std::fs::remove_file(&photos).unwrap();
    sqlx::raw_sql(
        "CREATE TRIGGER fail BEFORE INSERT ON photo BEGIN SELECT RAISE(ABORT, 'fixture'); END;",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(matches!(
        set_bottle_photo(&pool, FIRST, 1, picture(2).await).await,
        Err(InventoryError::Storage(_))
    ));
    assert!(!photos.exists() || std::fs::read_dir(photos).unwrap().count() == 0);
    assert_eq!(bottle(&pool, FIRST).await.unwrap().revision, 1);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT (SELECT count(*) FROM photo)+(SELECT count(*) FROM bottle_history)"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        0
    );
    pool.close().await;
}

#[tokio::test]
async fn duplicate_is_a_new_sealed_bottle_not_a_copy_of_history() {
    let (dir, pool) = setup().await;
    change_bottle(&pool, FIRST, 1, BottleChange::Open)
        .await
        .unwrap();
    let partial = change_bottle(&pool, FIRST, 2, BottleChange::Pour(200))
        .await
        .unwrap();
    assert_eq!(partial.contents.remaining_ml(), 550);
    assert!(matches!(
        duplicate_bottle(&pool, FIRST, 2, SECOND, purchase(4600)).await,
        Err(InventoryError::Conflict)
    ));
    let second = duplicate_bottle(&pool, FIRST, 3, SECOND, purchase(4600))
        .await
        .unwrap();
    assert_eq!(second.release_id, partial.release_id);
    assert_eq!(second.id, SECOND);
    assert_eq!(
        second.contents,
        BottleContents::new(750, 750, BottleStatus::Sealed).unwrap()
    );
    assert_eq!(second.acquisition, purchase(4600));
    assert_eq!(second.revision, 1);
    assert!(matches!(
        duplicate_bottle(&pool, FIRST, 3, SECOND, purchase(0)).await,
        Err(InventoryError::Conflict)
    ));
    let empty = change_bottle(&pool, FIRST, 3, BottleChange::Pour(550))
        .await
        .unwrap();
    assert_eq!(empty.contents.status(), BottleStatus::Finished);
    let archived = change_bottle(&pool, FIRST, 4, BottleChange::Archive)
        .await
        .unwrap();
    assert!(archived.archived);
    assert!(matches!(
        change_bottle(&pool, FIRST, 5, BottleChange::Acquisition(purchase(1))).await,
        Err(InventoryError::Archived)
    ));
    pool.close().await;

    let pool = storage::open(dir.path()).await.unwrap();
    assert_eq!(bottle(&pool, SECOND).await.unwrap(), second);
    assert_eq!(bottle(&pool, FIRST).await.unwrap(), archived);
    let restored = change_bottle(&pool, FIRST, 5, BottleChange::Restore)
        .await
        .unwrap();
    assert!(!restored.archived);
    assert_eq!(restored.acquisition, purchase(3400));
    assert_eq!(restored.contents, empty.contents);
    let history: Vec<([u8;16], i64, i64, i64)> = sqlx::query_as(
        "SELECT bottle_id, revision, remaining_ml, cost_minor FROM bottle_history ORDER BY revision")
        .fetch_all(&pool).await.unwrap();
    assert_eq!(
        history,
        [
            (FIRST.0, 1, 750, 3400),
            (FIRST.0, 2, 750, 3400),
            (FIRST.0, 3, 550, 3400),
            (FIRST.0, 4, 0, 3400),
            (FIRST.0, 5, 0, 3400)
        ]
    );
    pool.close().await;
}

#[tokio::test]
async fn revision_lookup_isolates_purchases_across_restart() {
    let (dir, pool) = setup().await;
    let first = bottle(&pool, FIRST).await.unwrap();
    let second = duplicate_bottle(&pool, FIRST, 1, SECOND, purchase(7200))
        .await
        .unwrap();
    let moved = change_bottle(
        &pool,
        FIRST,
        1,
        BottleChange::Acquisition(Acquisition::default()),
    )
    .await
    .unwrap();
    let archived = change_bottle(&pool, SECOND, 1, BottleChange::Archive)
        .await
        .unwrap();
    let restored = change_bottle(&pool, SECOND, 2, BottleChange::Restore)
        .await
        .unwrap();
    pool.close().await;

    let pool = storage::open(dir.path()).await.unwrap();
    for snapshot in [first, second, moved, archived, restored] {
        assert_eq!(
            bottle_revision(&pool, snapshot.id, snapshot.revision)
                .await
                .unwrap(),
            snapshot
        );
    }
    for rev in [0, 3] {
        assert!(matches!(
            bottle_revision(&pool, FIRST, rev).await,
            Err(InventoryError::Missing)
        ));
    }
    assert!(matches!(
        change_bottle(&pool, SECOND, 1, BottleChange::Open).await,
        Err(InventoryError::Conflict)
    ));
    pool.close().await;
}

#[tokio::test]
async fn rejected_changes_leave_bottle_untouched() {
    let (_dir, pool) = setup().await;
    let first = bottle(&pool, FIRST).await.unwrap();
    assert!(matches!(
        change_bottle(&pool, FIRST, 1, BottleChange::Pour(1)).await,
        Err(InventoryError::Contents(ContentsError::NotOpened))
    ));
    assert!(matches!(
        change_bottle(&pool, FIRST, 1, BottleChange::Acquisition(purchase(-5))).await,
        Err(InventoryError::Invalid("cost_minor"))
    ));
    assert!(matches!(
        create_bottle(&pool, SECOND, PRODUCT, first.contents, purchase(-1)).await,
        Err(InventoryError::Invalid("cost_minor"))
    ));
    change_release(&pool, PRODUCT, 1, ReleaseChange::Archive)
        .await
        .unwrap();
    assert!(matches!(
        create_bottle(&pool, SECOND, PRODUCT, first.contents, purchase(1)).await,
        Err(InventoryError::Archived)
    ));
    assert!(matches!(
        duplicate_bottle(&pool, FIRST, 1, SECOND, purchase(1)).await,
        Err(InventoryError::Archived)
    ));
    assert!(matches!(
        bottle(&pool, SECOND).await,
        Err(InventoryError::Missing)
    ));
    assert_eq!(bottle(&pool, FIRST).await.unwrap(), first);
    let correction = BottleContents::new(700, 1, BottleStatus::Opened).unwrap();
    let fixed = change_bottle(&pool, FIRST, 1, BottleChange::Correct(correction))
        .await
        .unwrap();
    assert_eq!(fixed.contents, correction);
    assert!(matches!(
        change_bottle(&pool, FIRST, 2, BottleChange::Pour(2)).await,
        Err(InventoryError::Contents(ContentsError::InvalidPour))
    ));
    let cleared = change_bottle(
        &pool,
        FIRST,
        2,
        BottleChange::Acquisition(Acquisition::default()),
    )
    .await
    .unwrap();
    assert_eq!(cleared.acquisition, Acquisition::default());
    assert_eq!(bottle(&pool, FIRST).await.unwrap(), cleared);
    assert_eq!(cleared.revision, 3);
    pool.close().await;
}

#[test]
fn reject_invalid_metadata_without_truncation() {
    let flag = FieldValue::Flag(true);
    for bad in [" ".into(), "a\0b".into(), "é".repeat(33)] {
        assert!(BottleMetadata::new(vec![bad.clone()], vec![]).is_err());
        assert!(BottleMetadata::new(vec![], vec![(bad, flag.clone())]).is_err());
    }
    for bad in ["\t".into(), "a\0b".into(), "é".repeat(513)] {
        assert!(BottleMetadata::new(vec![], vec![("key".into(), FieldValue::Text(bad))]).is_err());
    }
    assert!(BottleMetadata::new(vec!["tag".into(); 33], vec![]).is_err());
    let many = (0..33).map(|n| (n.to_string(), flag.clone())).collect();
    assert!(BottleMetadata::new(vec![], many).is_err());
    assert!(
        BottleMetadata::new(
            vec![],
            vec![("k".into(), flag.clone()), (" k".into(), flag)]
        )
        .is_err()
    );
    assert!(
        BottleMetadata::new(
            vec!["é".repeat(32)],
            vec![("é".repeat(32), FieldValue::Text("é".repeat(512)))]
        )
        .is_ok()
    );
}

fn labels() -> BottleMetadata {
    BottleMetadata::new(
        vec![" Gift ".into(), "café".into(), "GIFT".into()],
        vec![
            ("Batch".into(), FieldValue::Text("001".into())),
            ("signed".into(), FieldValue::Flag(false)),
            ("offset".into(), FieldValue::Integer(i64::MIN)),
        ],
    )
    .unwrap()
}

#[tokio::test]
async fn metadata_stays_with_its_bottle_and_revision() {
    let (dir, pool) = setup().await;
    let original = labels();
    assert_eq!(original.tags().collect::<Vec<_>>(), ["café", "gift"]);
    assert_eq!(original.fields()["Batch"], FieldValue::Text("001".into()));
    let update = || BottleChange::Metadata(original.clone());
    let saved = change_bottle(&pool, FIRST, 1, update()).await.unwrap();
    assert_eq!(saved.revision, 2);
    assert!(matches!(
        change_bottle(&pool, FIRST, 1, update()).await,
        Err(InventoryError::Conflict)
    ));
    duplicate_bottle(&pool, FIRST, 2, SECOND, purchase(1))
        .await
        .unwrap();
    change_bottle(&pool, FIRST, 2, BottleChange::Archive)
        .await
        .unwrap();
    assert!(matches!(
        change_bottle(&pool, FIRST, 3, update()).await,
        Err(InventoryError::Archived)
    ));
    change_bottle(&pool, FIRST, 3, BottleChange::Restore)
        .await
        .unwrap();
    change_bottle(
        &pool,
        FIRST,
        4,
        BottleChange::Metadata(BottleMetadata::default()),
    )
    .await
    .unwrap();
    pool.close().await;

    let pool = storage::open(dir.path()).await.unwrap();
    for revision in 2..=4 {
        assert_eq!(
            bottle_metadata(&pool, FIRST, revision).await.unwrap(),
            original
        );
    }
    for (id, revision) in [(FIRST, 1), (FIRST, 5), (SECOND, 1)] {
        assert_eq!(
            bottle_metadata(&pool, id, revision).await.unwrap(),
            BottleMetadata::default()
        );
    }
    for (id, revision) in [(FIRST, 0), (FIRST, 6), (SECOND, 2)] {
        assert!(matches!(
            bottle_metadata(&pool, id, revision).await,
            Err(InventoryError::Missing)
        ));
    }
    pool.close().await;
}

#[tokio::test]
async fn metadata_failure_rolls_back_bottle_and_history() {
    let (_dir, pool) = setup().await;
    sqlx::query("CREATE TRIGGER fail_field BEFORE INSERT ON bottle_field BEGIN SELECT RAISE(ABORT, 'field failure'); END")
        .execute(&pool).await.unwrap();
    assert!(matches!(
        change_bottle(&pool, FIRST, 1, BottleChange::Metadata(labels())).await,
        Err(InventoryError::Storage(_))
    ));
    assert_eq!(bottle(&pool, FIRST).await.unwrap().revision, 1);
    let counts: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM bottle_history), (SELECT count(*) FROM bottle_metadata),
                (SELECT count(*) FROM bottle_tag), (SELECT count(*) FROM bottle_field)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(counts, (0, 0, 0, 0));
    pool.close().await;
}

#[tokio::test]
async fn concurrent_pours_only_debit_once() {
    let (_dir, pool) = setup().await;
    change_bottle(&pool, FIRST, 1, BottleChange::Open)
        .await
        .unwrap();
    let pour = || change_bottle(&pool, FIRST, 2, BottleChange::Pour(500));
    let results = tokio::join!(pour(), pour());
    assert!(matches!(
        results,
        (Ok(_), Err(InventoryError::Conflict)) | (Err(InventoryError::Conflict), Ok(_))
    ));
    let current = bottle(&pool, FIRST).await.unwrap();
    assert_eq!(current.contents.remaining_ml(), 250);
    assert_eq!(current.revision, 3);
    pool.close().await;
}
