//! Offline replacement, never a switch under a running server.
use super::{DATABASE, Error, MIGRATIONS, Retention, publish_new_directory, verify_stage};
use crate::storage::{
    check_output_parent, database_size, exchange, inspect, lease::Lease, lock_error,
    private_directory, regular_file_size,
};
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
use std::{
    io,
    path::{Path, PathBuf},
};
use tokio::{fs, task::spawn_blocking};

/// Replace a stopped collection with a verified, trusted format 1 backup.
/// `live` must be an existing collection, `previous` an unused sibling name.
/// Use a stable private parent and keep the ZIP outside the collection. Stop
/// all instances and drop every pool handle first. Locks are advisory only.
/// Requires exclusive rename and atomic directory exchange on the filesystem.
///
/// On success `previous` holds the entire original directory. The restored
/// database keeps its archived schema. An interruption or error can leave a
/// complete directory at `previous` even before the exchange. If interrupted
/// or rollback is uncertain, keep both directories and inspect before retrying.
///
/// ```no_run
/// # async fn example(zip: &std::path::Path) -> Result<(), caskhead::storage::Error> {
/// let root = std::path::Path::new("/private");
/// caskhead::storage::restore_replace(zip, &root.join("live"), &root.join("previous")).await?;
/// # Ok(()) }
/// ```
pub async fn restore_replace(archive: &Path, live: &Path, previous: &Path) -> Result<(), Error> {
    let live = destination(live).await?;
    let previous = destination(previous).await?;
    let parent = live.parent().ok_or(Error::Invalid)?;
    if previous.parent() != Some(parent) {
        return Err(Error::Invalid);
    }
    match fs::symlink_metadata(&previous).await {
        Ok(_) => return Err(io::Error::from(io::ErrorKind::AlreadyExists).into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let archive_parent = canonical_parent(archive).await?;
    check_output_parent(&archive_parent, &live)?;
    let original = Lease::exclusive(&live).map_err(lock_error)?;
    check_stopped(&live).await?;

    // Hold the incoming inode exclusively from before extraction through the
    // final sync. No cooperative opener can change the verified contents.
    let parent = parent.to_owned();
    let stage = private_directory(&parent, "restore-")?;
    let incoming = Lease::exclusive(stage.path()).map_err(lock_error)?;
    let stage = verify_stage(archive, stage, Retention::Permanent).await?;
    spawn_blocking(move || {
        original.check()?;
        incoming.check()?;
        // NOREPLACE is authoritative even for dangling links and racing
        // creations. This also disarms TempDir *before* its new name can
        // refer to the original. Neither name is ever cleaned up on error.
        publish_new_directory(stage, &parent, &previous)?;
        incoming.check_at(&previous)?;
        original.check()?;
        exchange::switch(&live, &previous).map_err(|error| {
            if error
                .get_ref()
                .is_some_and(|e| e.is::<exchange::RollbackUncertain>())
            {
                Error::ReplacementUncertain
            } else {
                Error::Filesystem(error)
            }
        })
    })
    .await
    .map_err(|_| Error::ReplacementUncertain)?
}

async fn canonical_parent(path: &Path) -> io::Result<PathBuf> {
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::canonicalize(if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    })
    .await
}

// Resolve only the parent: never silently turn a final symlink into the
// collection it points at. Lease acquisition opens the final name NOFOLLOW.
async fn destination(path: &Path) -> Result<PathBuf, Error> {
    let name = path.file_name().ok_or(Error::Invalid)?;
    Ok(canonical_parent(path).await?.join(name))
}

async fn check_stopped(live: &Path) -> Result<(), Error> {
    if database_size(live).await?.unwrap_or(0) == 0 {
        return Err(Error::Invalid);
    }
    // Never let SQLite recover or checkpoint the original during a restore.
    // Require a clean shutdown rather than ignoring committed WAL pages.
    for name in ["caskhead.sqlite3-journal", "caskhead.sqlite3-wal"] {
        if regular_file_size(&live.join(name)).await?.unwrap_or(0) != 0 {
            return Err(Error::Invalid);
        }
    }
    let options = SqliteConnectOptions::new()
        .filename(live.join(DATABASE))
        .read_only(true)
        .immutable(true)
        .pragma("trusted_schema", "OFF");
    let mut db = SqliteConnection::connect_with(&options).await?;
    let result = inspect(&mut db, MIGRATIONS).await;
    db.close().await?;
    if result? == 0 {
        return Err(Error::Invalid);
    }
    Ok(())
}
