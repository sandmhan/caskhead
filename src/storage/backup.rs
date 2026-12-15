//! Owner-only, uncompressed ZIP of a private, checked snapshot.
use super::{Error, MIGRATIONS, limited_snapshot};
use crate::media::MAX_PHOTO_BYTES;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{Connection, SqliteConnection, SqlitePool, sqlite::SqliteConnectOptions};
use std::{
    fmt::Write as _,
    fs::File,
    io::{self, Read, Write},
    path::Path,
};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

mod restore;
pub use restore::{restore_new, restore_replace, restore_scratch};

const MAX_PHOTOS: usize = 50_000;
const MAX_DATABASE: u64 = 2 << 30;
const MAX_PAYLOAD: u64 = 64 << 30;
const MAX_MANIFEST: usize = 10 << 20;
const DATABASE: &str = "caskhead.sqlite3";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format_version: u32,
    schema_version: usize,
    app_version: String,
    files: Vec<Entry>,
}

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Entry {
    path: String,
    size: u64,
    sha256: String,
}

/// Write a private, unencrypted backup to a **new** file outside the data
/// directory. Use a pool from [`super::open`] or [`super::open_current_read_only`]
/// and a stable, owner-controlled destination with space for both a complete
/// scratch copy and the archive.
/// A sync failure after publication can leave a complete but non-durable file.
/// Never delete earlier backups on error. There is no automatic retention.
///
/// ```no_run
/// # async fn example(pool: &sqlx::SqlitePool) -> Result<(), caskhead::storage::Error> {
/// caskhead::storage::backup_zip(pool, std::path::Path::new("/private/backups/cellar.zip")).await?;
/// # Ok(()) }
/// ```
pub async fn backup_zip(pool: &SqlitePool, destination: &Path) -> Result<(), Error> {
    let invalid = || io::Error::from(io::ErrorKind::InvalidInput);
    // Path::file_name strips trailing separators and `/.`. Rebuilding the
    // path below must not turn a directory request into a new regular file.
    let raw = destination.as_os_str().as_encoded_bytes();
    if raw.ends_with(b"/") || raw.ends_with(b"/.") {
        return Err(invalid().into());
    }
    let name = destination.file_name().ok_or_else(invalid)?;
    let parent = destination.parent().ok_or_else(invalid)?;
    let parent = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    let parent = tokio::fs::canonicalize(parent).await?;
    let options = pool.connect_options();
    let live = options.get_filename().parent().ok_or_else(invalid)?;
    super::check_output_parent(&parent, live)?;
    let target = parent.join(name);
    let temp = archive(pool, &parent, MAX_PAYLOAD).await?;
    tokio::task::spawn_blocking(move || {
        temp.persist_noclobber(target).map_err(|e| e.error)?;
        File::open(parent)?.sync_all()
    })
    .await
    .map_err(io::Error::from)??;
    Ok(())
}

// Staging only: never publish a retained backup in the live directory. Unlink
// the private file before returning it, even for an interrupted download.
pub(crate) async fn backup_download(pool: &SqlitePool, limit: u64) -> Result<(File, u64), Error> {
    let options = pool.connect_options();
    let dir = options.get_filename().parent().ok_or(Error::Invalid)?;
    let temp = archive(pool, dir, limit.min(MAX_PAYLOAD)).await?;
    let (file, path) = temp.into_parts();
    path.close()?;
    let length = file.metadata()?.len();
    // Include framing and manifest in the browser budget as well.
    if length > limit {
        return Err(Error::BackupLimit);
    }
    Ok((file, length))
}

async fn archive(
    pool: &SqlitePool,
    parent: &Path,
    limit: u64,
) -> Result<tempfile::NamedTempFile, Error> {
    let stage = limited_snapshot(pool, parent, limit).await?;
    let parent = parent.to_owned();
    // Enumerate only rows of the frozen database, not directory entries or
    // a second view of the live collection. Check each digest again at write.
    let options = SqliteConnectOptions::new()
        .filename(stage.path().join(DATABASE))
        .read_only(true);
    let mut db = SqliteConnection::connect_with(&options).await?;
    let photos = sqlx::query_as::<_, ([u8; 16], [u8; 32])>(
        "SELECT id, sha256 FROM photo ORDER BY id LIMIT ?",
    )
    .bind(MAX_PHOTOS as i64 + 1)
    .fetch_all(&mut db)
    .await?;
    db.close().await?;
    if photos.len() > MAX_PHOTOS {
        return Err(Error::BackupLimit);
    }
    tokio::task::spawn_blocking(move || {
        let mut temp = tempfile::NamedTempFile::new_in(&parent)?;
        let mut zip = ZipWriter::new(temp.as_file_mut());
        let mut remaining = MAX_PAYLOAD;
        let mut files = Vec::with_capacity(photos.len() + 1);
        files.push(add(
            &mut zip,
            stage.path(),
            DATABASE.into(),
            &mut remaining,
            None,
        )?);
        for (id, hash) in photos {
            let path = format!("photos/{:032x}.png", u128::from_be_bytes(id));
            files.push(add(
                &mut zip,
                stage.path(),
                path,
                &mut remaining,
                Some(hash),
            )?);
        }
        let manifest = serde_json::to_vec(&Manifest {
            format_version: 1,
            schema_version: MIGRATIONS.len(),
            app_version: env!("CARGO_PKG_VERSION").into(),
            files,
        })
        .map_err(io::Error::from)?;
        if manifest.len() > MAX_MANIFEST {
            return Err(Error::BackupLimit);
        }
        zip.start_file("manifest.json", stored())
            .map_err(io::Error::from)?;
        zip.write_all(&manifest)?;
        zip.finish().map_err(io::Error::from)?.sync_all()?;
        Ok(temp)
    })
    .await
    .map_err(io::Error::from)?
}

fn stored() -> SimpleFileOptions {
    SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .unix_permissions(0o600)
}

fn add(
    zip: &mut ZipWriter<&mut File>,
    stage: &Path,
    path: String,
    remaining: &mut u64,
    expected: Option<[u8; 32]>,
) -> Result<Entry, Error> {
    let mut input = File::open(stage.join(&path))?;
    let cap = if expected.is_some() {
        MAX_PHOTO_BYTES as u64
    } else {
        MAX_DATABASE
    };
    let size = input.metadata()?.len();
    if size > cap || size > *remaining {
        return Err(Error::BackupLimit);
    }
    *remaining -= size;
    zip.start_file(&path, stored()).map_err(io::Error::from)?;
    let mut digest = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    let mut copied = 0;
    loop {
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        copied += n as u64;
        if copied > size {
            return Err(Error::Invalid);
        }
        digest.update(&buffer[..n]);
        zip.write_all(&buffer[..n])?;
    }
    let hash: [u8; 32] = digest.finalize().into();
    if copied != size || expected.is_some_and(|h| h != hash) {
        return Err(Error::Invalid);
    }
    Ok(Entry {
        path,
        size,
        sha256: hex(hash)?,
    })
}

fn hex(hash: [u8; 32]) -> io::Result<String> {
    let mut sha256 = String::with_capacity(64);
    for byte in hash {
        write!(sha256, "{byte:02x}").map_err(io::Error::other)?;
    }
    Ok(sha256)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn backup_download_budget_includes_manifest_and_framing() {
        let dir = tempfile::tempdir().unwrap();
        let pool = crate::storage::open(dir.path()).await.unwrap();
        let (file, size) = backup_download(&pool, 1 << 20).await.unwrap();
        assert_eq!(file.metadata().unwrap().len(), size);
        for limit in [1, size - 1] {
            assert!(matches!(
                backup_download(&pool, limit).await,
                Err(Error::BackupLimit)
            ));
        }
        assert!(backup_download(&pool, size).await.is_ok());
        for entry in dir.path().read_dir().unwrap() {
            assert!(
                entry
                    .unwrap()
                    .file_name()
                    .to_str()
                    .unwrap()
                    .starts_with(DATABASE)
            );
        }
        pool.close().await;
    }

    #[tokio::test]
    async fn backup_zip_recovers_purchase_after_download_budget_rejection() {
        use crate::{
            application::{bottle, bottle_photo, create_release_with_bottle, set_bottle_photo},
            domain::{
                Acquisition, BottleContents, BottleId, BottleStatus, Price, ReleaseDetails,
                ReleaseId,
            },
            media::PhotoProcessor,
            storage,
        };
        #[cfg(unix)]
        use std::os::unix::fs::PermissionsExt;

        let root = tempfile::tempdir().unwrap();
        let live = storage::private_directory(root.path(), "live-").unwrap();
        let backups = storage::private_directory(root.path(), "backups-").unwrap();
        let pool = storage::open(live.path()).await.unwrap();
        let id = BottleId(0x3216a803_f80e_46b1_8b70_f45356a22101_u128.to_be_bytes());
        let purchase = create_release_with_bottle(
            &pool,
            ReleaseId(0x4216a803_f80e_46b1_8b70_f45356a22103_u128.to_be_bytes()),
            &ReleaseDetails {
                name: "Sample rye".into(),
                ..Default::default()
            },
            id,
            BottleContents::new(750, 625, BottleStatus::Opened).unwrap(),
            Acquisition {
                purchase_date: Some("2024-02-29".into()),
                cost: Some(Price {
                    minor: 3400,
                    currency: "USD".into(),
                }),
                location: Some("Shelf A".into()),
            },
        )
        .await
        .unwrap();
        let mut input = Vec::new();
        let mut writer = png::Encoder::new(&mut input, 2, 1).write_header().unwrap();
        writer.write_image_data(&[0, 42]).unwrap();
        writer.finish().unwrap();
        let photo = PhotoProcessor::default().prepare(input).await.unwrap();
        let png = photo.png().to_vec();
        let saved = set_bottle_photo(&pool, id, purchase.revision, photo)
            .await
            .unwrap();

        // Use a budget that fits the compact database but not its referenced PNG.
        let snapshot = storage::stage_snapshot(&pool, backups.path())
            .await
            .unwrap();
        let limit = snapshot.path().join(DATABASE).metadata().unwrap().len();
        snapshot.close().unwrap();
        assert!(matches!(
            backup_download(&pool, limit).await,
            Err(Error::BackupLimit)
        ));

        let archive = backups.path().join("cellar.zip");
        backup_zip(&pool, &archive).await.unwrap();
        #[cfg(unix)]
        assert_eq!(archive.metadata().unwrap().permissions().mode() & 0o077, 0);
        pool.close().await;
        live.close().unwrap();

        let copy = restore_scratch(&archive, backups.path()).await.unwrap();
        let restored = storage::open(copy.path()).await.unwrap();
        assert_eq!(bottle(&restored, id).await.unwrap(), saved);
        assert_eq!(
            bottle_photo(&restored, id, saved.revision).await.unwrap(),
            Some(png)
        );
        restored.close().await;
    }

    #[test]
    fn rejects_size_overruns_and_changed_staging_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let mut out = tempfile::tempfile().unwrap();
        let mut zip = ZipWriter::new(&mut out);
        let file = File::create(dir.path().join(DATABASE)).unwrap();
        file.set_len(MAX_DATABASE + 1).unwrap();
        let mut budget = MAX_PAYLOAD;
        assert!(matches!(
            add(&mut zip, dir.path(), DATABASE.into(), &mut budget, None),
            Err(Error::BackupLimit)
        ));
        file.set_len(9).unwrap();
        budget = 8;
        assert!(matches!(
            add(&mut zip, dir.path(), DATABASE.into(), &mut budget, None),
            Err(Error::BackupLimit)
        ));
        budget = 9;
        assert!(matches!(
            add(
                &mut zip,
                dir.path(),
                DATABASE.into(),
                &mut budget,
                Some([0; 32])
            ),
            Err(Error::Invalid)
        ));
    }
}
