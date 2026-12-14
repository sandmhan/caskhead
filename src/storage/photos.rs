//! Immutable bottle photos. Paths are derived from IDs, never read from uploads.
use crate::{
    domain::Bottle,
    media::{MAX_PHOTO_BYTES, Photo},
};
use rustix::fs::{self, AtFlags, Mode, OFlags};
use sha2::{Digest, Sha256};
use sqlx::{SqliteConnection, SqlitePool};
use std::{
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

pub(crate) struct Image {
    id: [u8; 16],
    hash: [u8; 32],
}

impl Image {
    fn filename(&self) -> String {
        format!("{:032x}.png", u128::from_be_bytes(self.id))
    }
}

pub(crate) async fn prepare(photo: Photo) -> io::Result<(Image, Photo)> {
    tokio::task::spawn_blocking(move || {
        let mut id = [0; 16];
        getrandom::fill(&mut id).map_err(|_| io::ErrorKind::Other)?;
        // UUID v4 and RFC 9562 variant bits.
        id[6] = (id[6] & 0x0f) | 0x40;
        id[8] = (id[8] & 0x3f) | 0x80;
        let hash = Sha256::digest(photo.png()).into();
        Ok((Image { id, hash }, photo))
    })
    .await?
}

pub(crate) async fn append(
    db: &mut SqliteConnection,
    bottle: &Bottle,
    image: &Image,
    dimensions: (u32, u32),
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO photo (id, bottle_id, revision, sha256, width, height) VALUES (?,?,?,?,?,?)",
    )
    .bind(image.id)
    .bind(bottle.id.0)
    .bind(bottle.revision)
    .bind(image.hash)
    .bind(dimensions.0)
    .bind(dimensions.1)
    .execute(db)
    .await?;
    Ok(())
}

pub(crate) async fn get(db: &mut SqliteConnection, bottle: &Bottle) -> sqlx::Result<Option<Image>> {
    let row = sqlx::query_as(
        "SELECT id, sha256 FROM photo WHERE bottle_id=? AND revision<=?
         ORDER BY revision DESC LIMIT 1",
    )
    .bind(bottle.id.0)
    .bind(bottle.revision)
    .fetch_optional(db)
    .await?;
    Ok(row.map(|(id, hash)| Image { id, hash }))
}

fn root(pool: &SqlitePool) -> io::Result<PathBuf> {
    let options = pool.connect_options();
    let db = options.get_filename();
    if !db.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    db.parent()
        .map(Path::to_owned)
        .ok_or(io::ErrorKind::InvalidInput.into())
}

// Resolve both levels relative to pinned directories. Even a symlink to a
// regular file with the correct digest is not a valid collection photo.
fn directory(root: &Path, create: bool) -> io::Result<File> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let base = File::from(fs::open(root, flags, Mode::empty())?);
    if create {
        match fs::mkdirat(&base, "photos", Mode::RWXU) {
            Ok(()) => (),
            Err(rustix::io::Errno::EXIST) => (),
            Err(e) => return Err(e.into()),
        }
        base.sync_all()?;
    }
    Ok(fs::openat(&base, "photos", flags, Mode::empty())?.into())
}

pub(crate) async fn write(pool: &SqlitePool, image: Image, photo: Photo) -> io::Result<()> {
    let root = root(pool)?;
    tokio::task::spawn_blocking(move || {
        let dir = directory(&root, true)?;
        let name = image.filename();
        let flags =
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let mut file = File::from(fs::openat(
            &dir,
            name.as_str(),
            flags,
            Mode::RUSR | Mode::WUSR,
        )?);
        let result = file
            .write_all(photo.png())
            .and_then(|_| file.sync_all())
            .and_then(|_| dir.sync_all());
        if result.is_err() {
            // Only our exclusive creation, and no commit yet attempted.
            let _ = fs::unlinkat(&dir, name.as_str(), AtFlags::empty());
        }
        result
    })
    .await?
}

pub(crate) async fn read(pool: &SqlitePool, image: Image) -> io::Result<Vec<u8>> {
    let root = root(pool)?;
    tokio::task::spawn_blocking(move || {
        let dir = directory(&root, false)?;
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
        let file = File::from(fs::openat(&dir, image.filename(), flags, Mode::empty())?);
        let metadata = file.metadata()?;
        if !metadata.is_file() || metadata.len() > MAX_PHOTO_BYTES as u64 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut bytes = Vec::new();
        file.take(MAX_PHOTO_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > MAX_PHOTO_BYTES || Sha256::digest(&bytes)[..] != image.hash {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(bytes)
    })
    .await?
}
