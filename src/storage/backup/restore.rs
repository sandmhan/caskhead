//! Format 1 recovery. No archive-selected target or live pool.
mod replace;
use super::{
    DATABASE, Entry, Error, MAX_DATABASE, MAX_MANIFEST, MAX_PAYLOAD, MAX_PHOTOS, MIGRATIONS,
    Manifest, hex,
};
use crate::{
    media::{MAX_PHOTO_BYTES, PhotoProcessor},
    storage::{check_integrity, check_schema, photos, private_directory},
};
pub use replace::restore_replace;
use rustix::fs::{Mode, OFlags, open};
use sha2::{Digest, Sha256};
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
use std::{
    cell::Cell,
    fs::{DirBuilder, File},
    io::{self, BufReader, Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::Path,
};
use zip::{
    CompressionMethod,
    read::{ZipFile, ZipFileEntry},
    result::{ZipError, ZipResult},
    unstable::stream::{ZipStreamReader, ZipStreamVisitor},
};

/// Verify an owner's unencrypted format 1 [`super::backup_zip`] in a fresh
/// temporary directory inside an existing, private, stable scratch parent.
/// Accepts schema 5 through the current schema and requires canonical PNGs.
/// The manifest version must match both the SQLite schema and header. Hashes do
/// not authenticate origin. Verification never upgrades the copy or replaces
/// live files. Close any scratch pool before dropping the guard.
///
/// ```no_run
/// # async fn example(zip: &std::path::Path, parent: &std::path::Path) -> Result<(), caskhead::storage::Error> {
/// let copy = caskhead::storage::restore_scratch(zip, parent).await?;
/// assert!(copy.path().join("caskhead.sqlite3").is_file());
/// drop(copy);
/// # Ok(()) }
/// ```
pub async fn restore_scratch(archive: &Path, parent: &Path) -> Result<tempfile::TempDir, Error> {
    stage_archive(archive, parent, Retention::Temporary).await
}

/// Verify a trusted backup as in [`restore_scratch`] and retain the complete
/// collection at its original schema in a **new** directory. Choose a stable,
/// private, existing parent outside all live collections. Never replaces even
/// an empty directory. Requires filesystem support for exclusive rename.
///
/// Cancellation or failure to sync the parent after rename may leave the new
/// directory in place. Keep the ZIP and check the destination before retrying.
/// This does not switch a running instance or migrate the recovered database.
///
/// ```no_run
/// # async fn example(zip: &std::path::Path) -> Result<(), caskhead::storage::Error> {
/// caskhead::storage::restore_new(zip, std::path::Path::new("/private/recovered")).await?;
/// # Ok(()) }
/// ```
pub async fn restore_new(archive: &Path, destination: &Path) -> Result<(), Error> {
    let invalid = || io::Error::from(io::ErrorKind::InvalidInput);
    let name = destination.file_name().ok_or_else(invalid)?;
    let parent = destination.parent().ok_or_else(invalid)?;
    let parent = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    let parent = tokio::fs::canonicalize(parent).await?;
    let target = parent.join(name);
    require_unused_path(&target).await?;
    let stage = stage_archive(archive, &parent, Retention::Permanent).await?;
    tokio::task::spawn_blocking(move || publish_new_directory(stage, &parent, &target))
        .await
        .map_err(io::Error::from)??;
    Ok(())
}

async fn require_unused_path(path: &Path) -> io::Result<()> {
    // Avoid unpacking for an occupied name, even a dangling symlink. Only
    // the exclusive rename can decide a race after this preflight.
    match tokio::fs::symlink_metadata(path).await {
        Ok(_) => Err(io::ErrorKind::AlreadyExists.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn publish_new_directory(stage: tempfile::TempDir, parent: &Path, target: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};

    // Payloads were synced on their original write handles. Persist the
    // directory entries bottom up, then publish in one no-clobber step.
    File::open(stage.path().join("photos"))?.sync_all()?;
    File::open(stage.path())?.sync_all()?;
    let directory = File::open(parent)?;
    renameat_with(CWD, stage.path(), CWD, target, RenameFlags::NOREPLACE)
        .map_err(io::Error::from)?;
    // The old random name is free now. Never clean up its next occupant.
    let _ = stage.keep();
    directory.sync_all()
}

#[derive(Clone, Copy)]
enum Retention {
    Temporary,
    Permanent,
}

async fn stage_archive(
    archive: &Path,
    parent: &Path,
    retention: Retention,
) -> Result<tempfile::TempDir, Error> {
    let parent = tokio::fs::canonicalize(parent).await?;
    let stage = tokio::task::spawn_blocking(move || private_directory(&parent, "restore-"))
        .await
        .map_err(io::Error::from)??;
    verify_stage(archive, stage, retention).await
}

async fn verify_stage(
    archive: &Path,
    stage: tempfile::TempDir,
    retention: Retention,
) -> Result<tempfile::TempDir, Error> {
    let archive = archive.to_owned();
    let (stage, (schema_version, files)) = tokio::task::spawn_blocking(move || {
        let inventory = unpack(&archive, stage.path(), retention)?;
        Ok::<_, Error>((stage, inventory))
    })
    .await
    .map_err(io::Error::from)??;

    // The private staged database is frozen and the ZIP cannot supply
    // sidecars. Even a WAL-mode header must not create -wal or -shm files
    // that would be published along with the verified payload.
    let options = SqliteConnectOptions::new()
        .filename(stage.path().join(DATABASE))
        .read_only(true)
        .immutable(true)
        .pragma("trusted_schema", "OFF");
    let mut db = SqliteConnection::connect_with(&options).await?;
    // Use the validated manifest, not the unverified database header. Reject
    // foreign DDL before reading the header or running integrity and FK checks.
    let applied = &MIGRATIONS[..schema_version];
    check_schema(&mut db, applied)
        .await
        .map_err(|error| match error {
            // Older manifests were previously rejected as invalid backups.
            // Preserve that diagnostic for older claims with mismatched DDL.
            Error::Invalid if schema_version < MIGRATIONS.len() => Error::InvalidBackup,
            error => error,
        })?;
    check_integrity(&mut db, applied).await?;
    photos::check_revisions(&mut db).await?;
    let photos = sqlx::query_as::<_, ([u8; 16], [u8; 32], u32, u32)>(
        "SELECT id, sha256, width, height FROM photo ORDER BY id LIMIT ?",
    )
    .bind(MAX_PHOTOS as i64 + 1)
    .fetch_all(&mut db)
    .await?;
    db.close().await?;
    if files.len() != photos.len() + 1 {
        return Err(Error::InvalidBackup);
    }
    let processor = PhotoProcessor::default();
    for (file, (id, hash, width, height)) in files.iter().skip(1).zip(photos) {
        let path = format!("photos/{:032x}.png", u128::from_be_bytes(id));
        if file.path != path || file.sha256 != hex(hash)? {
            return Err(Error::InvalidBackup);
        }
        let bytes = tokio::fs::read(stage.path().join(path)).await?;
        let image = processor
            .prepare(bytes)
            .await
            .map_err(|_| Error::InvalidBackup)?;
        // Do not promote a different encoding (e.g. with hidden metadata) even
        // when an attacker has rewritten both the database and manifest hashes.
        if image.dimensions() != (width, height) || Sha256::digest(image.png())[..] != hash {
            return Err(Error::InvalidBackup);
        }
    }
    Ok(stage)
}

// Charge every byte against the headers budget until a local entry has passed
// its own size and name checks. Bounds even metadata retained before the footer.
const HEADERS: u64 = 16 << 20;
struct Budget<'a> {
    reader: BufReader<File>,
    left: &'a Cell<u64>,
}
impl Read for Budget<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let cap = self.left.get().min(buf.len() as u64) as usize;
        if cap == 0 && !buf.is_empty() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let n = self.reader.read(&mut buf[..cap])?;
        self.left.set(self.left.get() - n as u64);
        Ok(n)
    }
}

// Schema 5 introduced photos and the revision checks shared by this preview.
const MIN_SCHEMA: usize = 5;

struct Restore<'a> {
    stage: &'a Path,
    retention: Retention,
    left: &'a Cell<u64>,
    remaining: u64,
    files: Vec<Entry>,
    schema_version: Option<usize>,
    central: usize,
}

fn unpack(
    archive: &Path,
    stage: &Path,
    retention: Retention,
) -> Result<(usize, Vec<Entry>), Error> {
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
    let input = File::from(open(archive, flags, Mode::empty()).map_err(io::Error::from)?);
    let meta = input.metadata()?;
    if !meta.is_file() || meta.len() > MAX_PAYLOAD + MAX_MANIFEST as u64 + HEADERS {
        return Err(Error::InvalidBackup);
    }
    DirBuilder::new().mode(0o700).create(stage.join("photos"))?;
    let left = Cell::new(HEADERS);
    let mut restore = Restore {
        stage,
        retention,
        left: &left,
        remaining: MAX_PAYLOAD,
        files: Vec::new(),
        schema_version: None,
        central: 0,
    };
    ZipStreamReader::new(Budget {
        reader: BufReader::new(input),
        left: &left,
    })
    .enforce_header_consistency(true)
    .visit(&mut restore)
    .map_err(extraction_error)?;
    let schema_version = restore.schema_version.ok_or(Error::InvalidBackup)?;
    if restore.central != restore.files.len() + 1 {
        return Err(Error::InvalidBackup);
    }
    Ok((schema_version, restore.files))
}

fn extraction_error(error: ZipError) -> Error {
    // The visitor carries staging writes and syncs through the ZIP reader.
    // An OS failure is not evidence of a bad backup. Exclusive creation can
    // also fail on duplicate member names, which are invalid archive data.
    match error {
        ZipError::Io(e)
            if e.raw_os_error().is_some() && e.kind() != io::ErrorKind::AlreadyExists =>
        {
            Error::Filesystem(e)
        }
        _ => Error::InvalidBackup,
    }
}

fn require(condition: bool) -> io::Result<()> {
    if condition {
        Ok(())
    } else {
        Err(io::ErrorKind::InvalidData.into())
    }
}

fn photo_path(path: &str) -> bool {
    path.strip_prefix("photos/")
        .and_then(|s| s.strip_suffix(".png"))
        .is_some_and(|id| {
            id.len() == 32
                && id
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        })
}

impl ZipStreamVisitor for Restore<'_> {
    fn visit_file<R: Read>(&mut self, file: &mut ZipFile<'_, R>) -> ZipResult<()> {
        let size = file.size();
        require(
            self.schema_version.is_none()
                && !file.encrypted()
                && file.compression() == CompressionMethod::Stored
                && size != 0
                && size == file.compressed_size()
                && file.extra_data_fields().next().is_none(),
        )?;
        let path = std::str::from_utf8(file.name_raw())
            .map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?
            .to_owned();
        if path == "manifest.json" {
            require(!self.files.is_empty() && size <= MAX_MANIFEST as u64)?;
            self.left.set(self.left.get() + size);
            let mut bytes = Vec::with_capacity(size as usize);
            file.take(size + 1).read_to_end(&mut bytes)?;
            require(bytes.len() as u64 == size)?;
            let manifest: Manifest = serde_json::from_slice(&bytes).map_err(io::Error::from)?;
            require(
                manifest.format_version == 1
                    && (MIN_SCHEMA..=MIGRATIONS.len()).contains(&manifest.schema_version)
                    && !manifest.app_version.is_empty()
                    && manifest.files == self.files,
            )?;
            self.schema_version = Some(manifest.schema_version);
            return Ok(());
        }
        if self.files.is_empty() {
            require(path == DATABASE && size <= MAX_DATABASE)?;
        } else {
            require(
                self.files.len() <= MAX_PHOTOS
                    && photo_path(&path)
                    && size <= MAX_PHOTO_BYTES as u64,
            )?;
        }
        require(size <= self.remaining)?;
        self.remaining -= size;
        self.left.set(self.left.get() + size);
        let mut out = File::options()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(self.stage.join(&path))?;
        let mut digest = Sha256::new();
        let mut copied = 0;
        let mut buffer = [0; 64 * 1024];
        loop {
            let n = file.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            copied += n as u64;
            require(copied <= size)?;
            digest.update(&buffer[..n]);
            out.write_all(&buffer[..n])?;
        }
        require(copied == size)?;
        if matches!(self.retention, Retention::Permanent) {
            out.sync_all()?;
        }
        self.files.push(Entry {
            path,
            size,
            sha256: hex(digest.finalize().into())?,
        });
        Ok(())
    }

    fn visit_additional_metadata(&mut self, entry: &ZipFileEntry<'_>) -> ZipResult<()> {
        require(self.central <= self.files.len())?;
        let expected = self
            .files
            .get(self.central)
            .map_or("manifest.json", |e| &e.path);
        require(
            entry.name_raw() == expected.as_bytes()
                && entry.is_file()
                && entry
                    .unix_mode()
                    .is_some_and(|mode| mode & 0o170000 == 0o100000),
        )?;
        self.central += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::backup::stored;

    fn format_one(db: &[u8], schema_version: usize) -> tempfile::NamedTempFile {
        let mut archive = tempfile::NamedTempFile::new().unwrap();
        let mut zip = zip::ZipWriter::new(archive.as_file_mut());
        zip.start_file(DATABASE, stored()).unwrap();
        zip.write_all(db).unwrap();
        zip.start_file("manifest.json", stored()).unwrap();
        serde_json::to_writer(
            &mut zip,
            &Manifest {
                format_version: 1,
                schema_version,
                app_version: "0.1.0".into(),
                files: vec![Entry {
                    path: DATABASE.into(),
                    size: db.len() as u64,
                    sha256: hex(Sha256::digest(db).into()).unwrap(),
                }],
            },
        )
        .unwrap();
        zip.finish().unwrap();
        archive
    }

    #[test]
    fn publication_refuses_an_empty_directory_created_after_staging() {
        let parent = tempfile::tempdir().unwrap();
        let target = parent.path().join("recovered");
        let stage = private_directory(parent.path(), "restore-").unwrap();
        std::fs::create_dir(stage.path().join("photos")).unwrap();
        let staged_path = stage.path().to_owned();
        assert!(!target.exists());
        // Model another process taking the name after preflight. Ordinary
        // rename could replace this empty directory despite the earlier check.
        std::fs::create_dir(&target).unwrap();

        let error = publish_new_directory(stage, parent.path(), &target).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(target.read_dir().unwrap().count(), 0);
        assert!(!staged_path.exists());
    }

    #[test]
    fn staging_disk_full_is_not_archive_corruption() {
        let full = ZipError::Io(rustix::io::Errno::NOSPC.into());
        assert!(matches!(
            extraction_error(full),
            Error::Filesystem(e) if e.kind() == io::ErrorKind::StorageFull
        ));
        for invalid in [
            io::Error::from(rustix::io::Errno::EXIST),
            io::ErrorKind::InvalidData.into(),
            io::ErrorKind::UnexpectedEof.into(),
        ] {
            assert!(matches!(
                extraction_error(ZipError::Io(invalid)),
                Error::InvalidBackup
            ));
        }
    }

    #[test]
    fn unpack_accepts_only_supported_schema_versions() {
        let current = MIGRATIONS.len();
        for version in [0, 4, current + 1, usize::MAX] {
            let archive = format_one(b"payload", version);
            let stage = tempfile::tempdir().unwrap();
            assert!(matches!(
                unpack(archive.path(), stage.path(), Retention::Temporary),
                Err(Error::InvalidBackup)
            ));
        }
        for version in 5..=current {
            let archive = format_one(b"payload", version);
            let stage = tempfile::tempdir().unwrap();
            let (accepted, _) = unpack(archive.path(), stage.path(), Retention::Temporary).unwrap();
            assert_eq!(accepted, version);
        }
    }

    #[tokio::test]
    async fn scratch_verifies_schema_five_without_upgrading_or_trusting_its_header() {
        let source = tempfile::tempdir().unwrap();
        let file = source.path().join(DATABASE);
        let mut db = SqliteConnection::connect_with(
            &SqliteConnectOptions::new()
                .filename(&file)
                .create_if_missing(true),
        )
        .await
        .unwrap();
        for &sql in &MIGRATIONS[..5] {
            sqlx::raw_sql(sql).execute(&mut db).await.unwrap();
        }
        let v5 = std::fs::read(&file).unwrap();
        // Give v6 DDL a v5 header and a dangling reference. With a v5
        // manifest, the DDL mismatch must be reached before the FK violation.
        sqlx::raw_sql(MIGRATIONS[5]).execute(&mut db).await.unwrap();
        sqlx::raw_sql(
            "PRAGMA user_version=5; PRAGMA foreign_keys=OFF;
             INSERT INTO barcode VALUES('00000000000000', zeroblob(16), 750)",
        )
        .execute(&mut db)
        .await
        .unwrap();
        db.close().await.unwrap();
        let v6_with_v5_header = std::fs::read(&file).unwrap();

        let parent = tempfile::tempdir().unwrap();
        let archive = format_one(&v5, 5);
        let verified = restore_scratch(archive.path(), parent.path())
            .await
            .unwrap();
        assert_eq!(std::fs::read(verified.path().join(DATABASE)).unwrap(), v5);
        drop(verified);

        for (version, error) in [(5, Error::InvalidBackup), (6, Error::Invalid)] {
            let archive = format_one(&v6_with_v5_header, version);
            let result = restore_scratch(archive.path(), parent.path()).await;
            assert!(matches!(
                (result, error),
                (Err(Error::InvalidBackup), Error::InvalidBackup)
                    | (Err(Error::Invalid), Error::Invalid)
            ));
            assert_eq!(parent.path().read_dir().unwrap().count(), 0);
        }
    }
}
