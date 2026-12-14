//! Format 1 preview. No archive-selected target, live pool or replacement step.
use super::{
    DATABASE, Entry, Error, MAX_DATABASE, MAX_MANIFEST, MAX_PAYLOAD, MAX_PHOTOS, MIGRATIONS,
    Manifest, hex,
};
use crate::{
    media::{MAX_PHOTO_BYTES, PhotoProcessor},
    storage::{check_integrity, check_schema, private_directory},
};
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
    result::ZipResult,
    unstable::stream::{ZipStreamReader, ZipStreamVisitor},
};

/// Verify an owner's unencrypted [`super::backup_zip`] in a fresh temporary
/// directory inside an existing, private, stable scratch parent. Requires the
/// current schema and canonical PNG encoding. Hashes do not authenticate origin.
/// Close any scratch pool before dropping the guard. Never replaces live files.
///
/// ```no_run
/// # async fn example(zip: &std::path::Path, parent: &std::path::Path) -> Result<(), caskhead::storage::Error> {
/// let copy = caskhead::storage::restore_scratch(zip, parent).await?;
/// let pool = caskhead::storage::open(copy.path()).await?;
/// pool.close().await;
/// # Ok(()) }
/// ```
pub async fn restore_scratch(archive: &Path, parent: &Path) -> Result<tempfile::TempDir, Error> {
    let archive = archive.to_owned();
    let parent = tokio::fs::canonicalize(parent).await?;
    let (stage, files) = tokio::task::spawn_blocking(move || {
        let stage = private_directory(&parent, "restore-")?;
        let files = unpack(&archive, stage.path())?;
        Ok::<_, Error>((stage, files))
    })
    .await
    .map_err(io::Error::from)??;

    let options = SqliteConnectOptions::new()
        .filename(stage.path().join(DATABASE))
        .read_only(true)
        .pragma("trusted_schema", "OFF");
    let mut db = SqliteConnection::connect_with(&options).await?;
    // Unlike a live upgrade, reject foreign DDL before integrity_check can
    // evaluate expressions or foreign_key_check can follow its references.
    check_schema(&mut db, MIGRATIONS).await?;
    check_integrity(&mut db, MIGRATIONS).await?;
    // The FK only proves the bottle exists. The insert trigger doesn't run
    // on restore, so verify the attachment revision, not today's archive flag.
    let photos = sqlx::query_as::<_, ([u8; 16], [u8; 32], u32, u32, bool)>(
        "SELECT p.id, p.sha256, p.width, p.height,
            CASE WHEN p.revision = b.revision THEN b.archive_at IS NULL
                 WHEN p.revision < b.revision THEN EXISTS (
                     SELECT 1 FROM bottle_history h
                     WHERE h.bottle_id = p.bottle_id AND h.revision = p.revision
                       AND h.archive_at IS NULL)
                 ELSE 0 END
         FROM photo p JOIN bottle b ON b.id = p.bottle_id ORDER BY p.id LIMIT ?",
    )
    .bind(MAX_PHOTOS as i64 + 1)
    .fetch_all(&mut db)
    .await?;
    db.close().await?;
    if files.len() != photos.len() + 1 {
        return Err(Error::InvalidBackup);
    }
    let processor = PhotoProcessor::default();
    for (file, (id, hash, width, height, valid_revision)) in files.iter().skip(1).zip(photos) {
        let path = format!("photos/{:032x}.png", u128::from_be_bytes(id));
        if !valid_revision || file.path != path || file.sha256 != hex(hash)? {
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

struct Restore<'a> {
    stage: &'a Path,
    left: &'a Cell<u64>,
    remaining: u64,
    files: Vec<Entry>,
    manifest: bool,
    central: usize,
}

fn unpack(archive: &Path, stage: &Path) -> Result<Vec<Entry>, Error> {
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
        left: &left,
        remaining: MAX_PAYLOAD,
        files: Vec::new(),
        manifest: false,
        central: 0,
    };
    ZipStreamReader::new(Budget {
        reader: BufReader::new(input),
        left: &left,
    })
    .enforce_header_consistency(true)
    .visit(&mut restore)
    .map_err(|_| Error::InvalidBackup)?;
    if !restore.manifest || restore.central != restore.files.len() + 1 {
        return Err(Error::InvalidBackup);
    }
    Ok(restore.files)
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
            !self.manifest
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
                    && manifest.schema_version == MIGRATIONS.len()
                    && !manifest.app_version.is_empty()
                    && manifest.files == self.files,
            )?;
            self.manifest = true;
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
