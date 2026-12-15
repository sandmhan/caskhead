//! Local SQLite storage. Migrations are embedded, never loaded from the data directory.

mod backup;
pub(crate) use backup::backup_download;
pub use backup::{backup_zip, restore_new, restore_replace, restore_scratch};
pub mod barcodes;
pub(crate) mod bottles;
pub(crate) mod catalog;
pub(crate) mod catalog_groups;
pub(crate) mod conversions;
pub(crate) mod csv_preview;
mod exchange;
pub(crate) mod flight_eligibility;
pub(crate) mod flight_insert;
pub(crate) mod flight_labels;
pub(crate) mod flight_read;
pub(crate) mod flight_update;
pub(crate) mod infinity_pages;
pub(crate) mod infinity_read;
pub(crate) mod infinity_sources;
pub(crate) mod infinity_write;
pub(crate) mod inventory_totals;
pub(crate) mod json_catalog_check;
pub(crate) mod json_journal_check;
pub(crate) mod json_projections;
pub(crate) mod json_tools_check;
mod lease;
pub(crate) mod metadata;
pub(crate) mod photos;
pub(crate) mod print_selection;
pub(crate) mod set_bottles;
pub(crate) mod set_pages;
pub(crate) mod set_read;
pub(crate) mod set_write;
pub(crate) mod tasting_totals;
pub(crate) mod tastings;
pub(crate) mod wishlist;

use std::{io, path::Path, time::Duration};

use sqlx::{
    Connection, Sqlite, SqliteConnection, SqlitePool, Transaction,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use tokio::fs;

const APP_ID: i64 = 0x4341534b;
const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/001_distillery.sql"),
    include_str!("../migrations/002_origin.sql"),
    include_str!("../migrations/003_inventory.sql"),
    include_str!("../migrations/004_metadata.sql"),
    include_str!("../migrations/005_photo.sql"),
    include_str!("../migrations/006_barcode.sql"),
    include_str!("../migrations/007_tasting.sql"),
    include_str!("../migrations/008_wishlist.sql"),
    include_str!("../migrations/009_wishlist_conversion.sql"),
    include_str!("../migrations/010_flight.sql"),
    include_str!("../migrations/011_infinity.sql"),
    include_str!("../migrations/012_collectible_set.sql"),
];

/// Distinguish a rejected logical record from a failed validation query.
#[derive(Debug, thiserror::Error)]
pub(crate) enum JsonCheckError {
    #[error("{0}")]
    Invalid(String),
    #[error("could not check the imported collection")]
    Storage(#[from] sqlx::Error),
}

type JsonCheck<T> = Result<T, JsonCheckError>;

/// Startup failures. Display messages deliberately omit paths and SQL details.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The data directory or snapshot could not be used.
    #[error("check data directory permissions, path and available space")]
    Filesystem(#[from] io::Error),
    /// Another operation holds an incompatible lock on the collection directory.
    #[error("data directory is locked; wait for the other operation to finish and retry")]
    Busy,
    /// The switch may have completed. Neither directory should be discarded.
    #[error("replacement status uncertain; keep both directories and inspect before retrying")]
    ReplacementUncertain,
    /// SQLite could not open, back up or migrate the database.
    #[error("database operation failed; check disk space and stop other instances")]
    Database(#[from] sqlx::Error),
    /// The complete collection does not fit in the supported archive format.
    #[error("collection exceeds backup format limits; no archive created")]
    BackupLimit,
    /// Archive structure, inventory or image validation failed.
    #[error("invalid or unsupported backup; keep the original and try a different copy")]
    InvalidBackup,
    /// Not a supported Caskhead database.
    #[error("unrecognized database or failed integrity check; check --data-dir")]
    Invalid,
    /// At least one stored reference has no matching parent.
    #[error("database contains invalid references; check your backup")]
    ForeignKey,
    /// Opening would require a downgrade.
    #[error("database schema {0} is newer than supported; use a newer Caskhead")]
    Newer(i64),
}

fn lock_error(error: io::Error) -> Error {
    match error.kind() {
        io::ErrorKind::WouldBlock => Error::Busy,
        _ => Error::Filesystem(error),
    }
}

// Acquire before inspecting any database or sidecar. The pool owns its hooks,
// so clones and reconnects retain the same lease even between transactions.
fn collection_pool(dir: &Path) -> Result<SqlitePoolOptions, Error> {
    let lease = lease::Lease::shared(dir).map_err(lock_error)?;
    Ok(SqlitePoolOptions::new().after_connect(move |_, _| {
        let result = lease.check().map_err(sqlx::Error::Io);
        Box::pin(std::future::ready(result))
    }))
}

/// Open the owner's database before serving requests. Upgrades require a verified
/// snapshot and run in one transaction. Close the pool on graceful shutdown.
/// Keep the local directory stable. A shared advisory directory lock is held
/// until the pool and all clones are dropped, not just until `close` returns.
///
/// ```no_run
/// # async fn example() -> Result<(), caskhead::storage::Error> {
/// let pool = caskhead::storage::open(std::path::Path::new("./data")).await?;
/// pool.close().await;
/// # Ok(()) }
/// ```
pub async fn open(dir: &Path) -> Result<SqlitePool, Error> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    builder.mode(0o700);
    builder.recursive(true).create(dir).await?;
    let dir = fs::canonicalize(dir).await?;
    let pool = collection_pool(&dir)?;
    let file = dir.join("caskhead.sqlite3");
    let size = database_size(&dir).await?;
    if size.is_none() {
        let mut create = fs::OpenOptions::new();
        #[cfg(unix)]
        create.mode(0o600);
        create.write(true).create_new(true).open(&file).await?;
    }
    let options = SqliteConnectOptions::new()
        .filename(file)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5));
    // Even an unused read-write connection can checkpoint a WAL on close.
    // Read a consistent snapshot first; recheck under the writer lock below.
    if size.is_some() {
        preflight(&dir, &options).await?;
    }
    let mut db = SqliteConnection::connect_with(&options).await?;
    let result = migrate(&mut db, &dir, &options, MIGRATIONS).await;
    // Wait for SQLx's worker to finish rollback and close even on rejection.
    db.close().await?;
    result?;
    Ok(pool
        .max_connections(4)
        .connect_with(options.journal_mode(SqliteJournalMode::Wal))
        .await?)
}

/// Open only an existing, current collection for read-only operations such as
/// [`backup_zip`]. Never create the database, run migrations or recover a hot
/// journal. SQLite may still create coordination files beside a WAL-mode database.
/// Like [`open`], requires a shared advisory lock on the data directory.
///
/// ```no_run
/// # async fn example(dir: &std::path::Path) -> Result<(), caskhead::storage::Error> {
/// let pool = caskhead::storage::open_current_read_only(dir).await?;
/// pool.close().await;
/// # Ok(()) }
/// ```
pub async fn open_current_read_only(dir: &Path) -> Result<SqlitePool, Error> {
    let dir = fs::canonicalize(dir).await?;
    let pool = collection_pool(&dir)?;
    if database_size(&dir).await?.unwrap_or(0) == 0 {
        return Err(Error::Invalid);
    }
    let options = SqliteConnectOptions::new()
        .filename(dir.join("caskhead.sqlite3"))
        .read_only(true)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5));
    let pool = pool.max_connections(1).connect_with(options).await?;
    let mut tx = pool.begin().await?;
    check(&mut tx, MIGRATIONS).await?;
    tx.commit().await?;
    Ok(pool)
}

/// Preflight and open an existing current collection for a confirmed local write.
/// Never initialize or migrate. Use `begin_current_write` before changing data.
pub(crate) async fn open_current_writer(dir: &Path) -> Result<SqlitePool, Error> {
    let dir = fs::canonicalize(dir).await?;
    // Cover the gap between closing the preflight pool and opening the writer.
    let pool = collection_pool(&dir)?;
    // Opening a writer can checkpoint WAL data even if no rows are changed.
    // Require the complete current schema before granting SQLite write access.
    open_current_read_only(&dir).await?.close().await;
    let options = SqliteConnectOptions::new()
        .filename(dir.join("caskhead.sqlite3"))
        .create_if_missing(false)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5));
    Ok(pool.max_connections(1).connect_with(options).await?)
}

/// Validate the exact schema and references inside the export's read snapshot.
pub(crate) async fn current_snapshot(
    pool: &SqlitePool,
) -> Result<Transaction<'static, Sqlite>, Error> {
    let mut tx = pool.begin().await?;
    check(&mut tx, MIGRATIONS).await?;
    Ok(tx)
}

/// Hold the same writer reservation from the schema check through the operation.
pub(crate) async fn begin_current_write(
    pool: &SqlitePool,
) -> Result<Transaction<'static, Sqlite>, Error> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    check(&mut tx, MIGRATIONS).await?;
    Ok(tx)
}

// SQLite can discard orphaned recovery data even on the first open.
// Inspect the set before creating a missing file or calling SQLite.
async fn database_size(dir: &Path) -> Result<Option<u64>, Error> {
    let size = regular_file_size(&dir.join("caskhead.sqlite3")).await?;
    for name in [
        "caskhead.sqlite3-wal",
        "caskhead.sqlite3-journal",
        "caskhead.sqlite3-shm",
    ] {
        let sidecar = regular_file_size(&dir.join(name)).await?;
        if size.unwrap_or(0) == 0 && sidecar.unwrap_or(0) > 0 {
            return Err(Error::Invalid);
        }
    }
    Ok(size)
}

/// Check a canonical destination parent before staging a retained file. The
/// owner must keep both directory trees stable until publication. A bind mount
/// of the live directory has a different canonical path but the same identity.
pub(crate) fn check_output_parent(parent: &Path, live: &Path) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;

    let live = std::fs::metadata(live)?;
    for ancestor in parent.ancestors() {
        let dir = std::fs::metadata(ancestor)?;
        if (dir.dev(), dir.ino()) == (live.dev(), live.ino()) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
    }
    Ok(())
}

async fn regular_file_size(path: &Path) -> Result<Option<u64>, Error> {
    match fs::symlink_metadata(path).await {
        Ok(meta) if meta.is_file() => {
            // Even a read-only SQLite connection can truncate and rewrite
            // -shm. The database and its sidecars must not alias other files.
            #[cfg(unix)]
            if std::os::unix::fs::MetadataExt::nlink(&meta) != 1 {
                return Err(Error::Invalid);
            }
            Ok(Some(meta.len()))
        }
        Ok(_) => Err(Error::Invalid),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

async fn probe(options: &SqliteConnectOptions) -> Result<(), Error> {
    let mut db = SqliteConnection::connect_with(options).await?;
    let result = {
        let mut tx = db.begin().await?;
        inspect(&mut tx, MIGRATIONS).await
    };
    db.close().await?;
    result?;
    Ok(())
}

async fn preflight(dir: &Path, options: &SqliteConnectOptions) -> Result<(), Error> {
    // SQLITE_READONLY_ROLLBACK: the committed header may exist only in a
    // hot rollback journal. Don't give SQLite write access to the original
    // until it has recovered a supported schema in a disposable directory.
    match probe(&options.clone().read_only(true)).await {
        Err(Error::Database(sqlx::Error::Database(e))) if e.code().as_deref() == Some("776") => (),
        result => return result,
    }
    let wal = dir.join("caskhead.sqlite3-wal");
    if fs::try_exists(&wal).await? {
        return Err(Error::Invalid);
    }
    let staging = private_directory(dir, "recovery-")?;
    for name in ["caskhead.sqlite3", "caskhead.sqlite3-journal"] {
        let source = dir.join(name);
        if !fs::symlink_metadata(&source).await?.is_file() {
            return Err(Error::Invalid);
        }
        fs::copy(source, staging.path().join(name)).await?;
    }
    // The probe is never installed. Only SQLite recovers the original under
    // its own locks, and migrate() checks the resulting database again.
    probe(
        &options
            .clone()
            .filename(staging.path().join("caskhead.sqlite3")),
    )
    .await?;
    if fs::try_exists(wal).await? {
        return Err(Error::Invalid);
    }
    Ok(())
}

async fn migrate(
    db: &mut SqliteConnection,
    dir: &Path,
    options: &SqliteConnectOptions,
    migrations: &[&'static str],
) -> Result<(), Error> {
    // Reserve the writer before inspecting the version. No committed changes
    // can slip between the snapshot on a second connection and the upgrade.
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let current = inspect(&mut tx, migrations).await?;
    let (applied, pending) = migrations.split_at(current);
    if !pending.is_empty() {
        if !applied.is_empty() {
            snapshot(dir, options, applied).await?;
        }
        for &sql in pending {
            sqlx::raw_sql(sql).execute(&mut *tx).await?;
        }
        check(&mut tx, migrations).await?;
    }
    tx.commit().await?;
    Ok(())
}

async fn inspect(db: &mut SqliteConnection, migrations: &[&'static str]) -> Result<usize, Error> {
    let version: i64 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(&mut *db)
        .await?;
    let app: i64 = sqlx::query_scalar("PRAGMA application_id")
        .fetch_one(&mut *db)
        .await?;
    if version == 0 {
        let empty: bool = sqlx::query_scalar("SELECT NOT EXISTS(SELECT 1 FROM sqlite_schema)")
            .fetch_one(&mut *db)
            .await?;
        if app != 0 || !empty {
            return Err(Error::Invalid);
        }
        return Ok(0);
    }
    if app != APP_ID || version < 0 {
        return Err(Error::Invalid);
    }
    if version > migrations.len() as i64 {
        return Err(Error::Newer(version));
    }
    check(db, &migrations[..version as usize]).await?;
    Ok(version as usize)
}

async fn check(db: &mut SqliteConnection, applied: &[&'static str]) -> Result<(), Error> {
    check_integrity(db, applied).await?;
    check_schema(db, applied).await
}

async fn check_integrity(db: &mut SqliteConnection, applied: &[&'static str]) -> Result<(), Error> {
    let version: i64 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(&mut *db)
        .await?;
    let app: i64 = sqlx::query_scalar("PRAGMA application_id")
        .fetch_one(&mut *db)
        .await?;
    if version != applied.len() as i64 || app != APP_ID {
        return Err(Error::Invalid);
    }
    let integrity: String = sqlx::query_scalar("PRAGMA integrity_check")
        .fetch_one(&mut *db)
        .await?;
    if integrity != "ok" {
        return Err(Error::Invalid);
    }
    if sqlx::query("PRAGMA foreign_key_check")
        .fetch_optional(&mut *db)
        .await?
        .is_some()
    {
        return Err(Error::ForeignKey);
    }
    Ok(())
}

async fn check_schema(db: &mut SqliteConnection, applied: &[&'static str]) -> Result<(), Error> {
    // Column names and integrity_check alone cannot prove that CHECK, key,
    // default and STRICT constraints match the claimed version. Compare all
    // application DDL with a fresh replay, independent of the on-disk header.
    let mut reference = SqliteConnection::connect("sqlite::memory:").await?;
    for &sql in applied {
        sqlx::raw_sql(sql).execute(&mut reference).await?;
    }
    const SCHEMA: &str = "SELECT type, name, tbl_name, replace(sql, char(13,10), char(10))
        FROM sqlite_schema WHERE name NOT GLOB 'sqlite_*' ORDER BY type, name LIMIT ?";
    type Definition = (String, String, String, String);
    let expected = sqlx::query_as::<_, Definition>(SCHEMA)
        .bind(-1)
        .fetch_all(&mut reference)
        .await?;
    let actual = sqlx::query_as::<_, Definition>(SCHEMA)
        .bind(expected.len() as i64 + 1)
        .fetch_all(db)
        .await?;
    if actual != expected {
        return Err(Error::Invalid);
    }
    Ok(())
}

fn private_directory(dir: &Path, prefix: &str) -> io::Result<tempfile::TempDir> {
    let mut builder = tempfile::Builder::new();
    builder.prefix(prefix);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    builder.tempdir_in(dir)
}

/// Stage an owner-only copy of the current database and every referenced PNG
/// under an existing, stable, private directory. Use a pool from [`open`].
/// The copy includes committed WAL changes as of one SQLite read snapshot;
/// later edits cannot replace a referenced file. The source is opened read-only.
///
/// This is temporary working space, not a durable backup or an archive reader.
/// Drop the returned guard after use to remove the directory.
///
/// ```no_run
/// # async fn example(pool: &sqlx::SqlitePool, scratch: &std::path::Path) -> Result<(), caskhead::storage::Error> {
/// let stage = caskhead::storage::stage_snapshot(pool, scratch).await?;
/// let copy = caskhead::storage::open(stage.path()).await?;
/// copy.close().await;
/// # Ok(()) }
/// ```
pub async fn stage_snapshot(pool: &SqlitePool, parent: &Path) -> Result<tempfile::TempDir, Error> {
    limited_snapshot(pool, parent, u64::MAX).await
}

async fn limited_snapshot(
    pool: &SqlitePool,
    parent: &Path,
    limit: u64,
) -> Result<tempfile::TempDir, Error> {
    let staging = private_directory(&fs::canonicalize(parent).await?, "snapshot-")?;
    let path = staging.path().join("caskhead.sqlite3");
    // Don't carry the live pool's WAL configuration over to the standalone copy.
    let options = SqliteConnectOptions::new().filename(pool.connect_options().get_filename());
    let mut copy = verified_copy(&path, &options, MIGRATIONS).await?;
    // Charge the actual compacted database, not the size of a live WAL file.
    let remaining = limit
        .checked_sub(fs::metadata(&path).await?.len())
        .ok_or(Error::BackupLimit)?;
    let result = photos::stage_versions(pool, &mut copy, staging.path(), remaining).await;
    copy.close().await?;
    result?;
    Ok(staging)
}

async fn verified_copy(
    path: &Path,
    options: &SqliteConnectOptions,
    applied: &[&'static str],
) -> Result<SqliteConnection, Error> {
    let mut create = fs::OpenOptions::new();
    #[cfg(unix)]
    create.mode(0o600);
    create.write(true).create_new(true).open(path).await?;
    // This is a separate open, potentially long after pool creation.
    database_size(options.get_filename().parent().ok_or(Error::Invalid)?).await?;
    let mut reader = SqliteConnection::connect_with(&options.clone().read_only(true)).await?;
    sqlx::query("VACUUM INTO ?")
        .bind(path.to_str().ok_or(Error::Invalid)?)
        .execute(&mut reader)
        .await?;
    reader.close().await?;
    let mut copy =
        SqliteConnection::connect_with(&options.clone().filename(path).read_only(true)).await?;
    check(&mut copy, applied).await?;
    Ok(copy)
}

async fn snapshot(
    dir: &Path,
    options: &SqliteConnectOptions,
    applied: &[&'static str],
) -> Result<(), Error> {
    let staging = private_directory(dir, "pre-upgrade-")?;
    let path = staging.path().join("partial.sqlite3");
    verified_copy(&path, options, applied)
        .await?
        .close()
        .await?;
    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .await?
        .sync_all()
        .await?;
    fs::rename(path, staging.path().join("snapshot.sqlite3")).await?;
    #[cfg(unix)]
    for directory in [staging.path(), dir] {
        fs::File::open(directory).await?.sync_all().await?;
    }
    let _ = staging.keep();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn confirmed_writer_retains_directory_lock_after_preflight() {
        use std::fs::{File, TryLockError};

        let live = tempfile::tempdir().unwrap();
        open(live.path()).await.unwrap().close().await;
        let directory = File::open(live.path()).unwrap();
        directory.try_lock().unwrap();
        assert!(matches!(
            open_current_writer(live.path()).await,
            Err(Error::Busy)
        ));
        directory.unlock().unwrap();

        let writer = open_current_writer(live.path()).await.unwrap();
        assert!(matches!(
            directory.try_lock(),
            Err(TryLockError::WouldBlock)
        ));
        writer.close().await;
        assert!(matches!(
            directory.try_lock(),
            Err(TryLockError::WouldBlock)
        ));
        drop(writer);
    }

    #[tokio::test]
    async fn import_writer_neither_initializes_nor_upgrades_a_collection() {
        let root = tempfile::tempdir().unwrap();
        let live = root.path().join("collection");
        assert!(open_current_writer(&live).await.is_err());
        assert!(!live.exists());
        fs::create_dir(&live).await.unwrap();
        let file = live.join("caskhead.sqlite3");
        assert!(open_current_writer(&live).await.is_err());
        assert!(!file.exists());
        fs::write(&file, []).await.unwrap();
        assert!(open_current_writer(&live).await.is_err());
        assert_eq!(fs::metadata(&file).await.unwrap().len(), 0);

        let options = SqliteConnectOptions::new().filename(&file);
        let mut db = SqliteConnection::connect_with(&options).await.unwrap();
        sqlx::raw_sql(include_str!("../fixtures/storage-v1.sql"))
            .execute(&mut db)
            .await
            .unwrap();
        db.close().await.unwrap();
        let before = fs::read(&file).await.unwrap();
        assert!(open_current_writer(&live).await.is_err());
        assert_eq!(fs::read(&file).await.unwrap(), before);
        assert_eq!(std::fs::read_dir(&live).unwrap().count(), 1);

        open(&live).await.unwrap().close().await;
        let pool = open_current_writer(&live).await.unwrap();
        let mut tx = begin_current_write(&pool).await.unwrap();
        sqlx::query("INSERT INTO release (id, name) VALUES (zeroblob(16), 'Test')")
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        pool.close().await;
        let pool = open_current_read_only(&live).await.unwrap();
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM release")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 1);
        pool.close().await;
    }

    #[test]
    fn output_checks_directory_identity_not_just_path_prefixes() {
        let root = tempfile::tempdir().unwrap();
        let root_path = root.path().canonicalize().unwrap();
        let live = root_path.join("live");
        let nested = live.join("nested");
        std::fs::create_dir_all(&nested).unwrap();
        // A second name for the same directory, without requiring mount access.
        let alias = root_path.join("alias");
        std::os::unix::fs::symlink(&live, &alias).unwrap();
        for parent in [&live, &nested] {
            assert_eq!(
                check_output_parent(parent, &alias).unwrap_err().kind(),
                io::ErrorKind::InvalidInput
            );
        }
        check_output_parent(&root_path, &alias).unwrap();
    }

    #[tokio::test]
    async fn foreign_key_check_rejects_orphans_in_matching_schema() {
        let scripts = [
            MIGRATIONS[0],
            "CREATE TABLE child (parent BLOB REFERENCES distillery(id)); PRAGMA user_version=2",
        ];
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        for script in scripts {
            sqlx::raw_sql(script).execute(&mut db).await.unwrap();
        }
        check(&mut db, &scripts).await.unwrap();
        sqlx::raw_sql("PRAGMA foreign_keys=OFF; INSERT INTO child VALUES (zeroblob(16)); PRAGMA foreign_keys=ON")
            .execute(&mut db).await.unwrap();
        assert!(matches!(
            check(&mut db, &scripts).await,
            Err(Error::ForeignKey)
        ));
        sqlx::query("DELETE FROM child")
            .execute(&mut db)
            .await
            .unwrap();
        check(&mut db, &scripts).await.unwrap();
    }

    #[tokio::test]
    async fn conversion_upgrade_leaves_schema_eight_wishes_in_the_rollback_snapshot() {
        let live = tempfile::tempdir().unwrap();
        let options = SqliteConnectOptions::new().filename(live.path().join("caskhead.sqlite3"));
        let mut db = SqliteConnection::connect_with(&options.clone().create_if_missing(true))
            .await
            .unwrap();
        let v8 = &MIGRATIONS[..8];
        migrate(&mut db, live.path(), &options, v8).await.unwrap();
        sqlx::query("INSERT INTO wishlist (id, draft_name, priority) VALUES (zeroblob(16), 'Synthetic wish', 'normal')")
            .execute(&mut db)
            .await
            .unwrap();
        db.close().await.unwrap();

        let pool = open(live.path()).await.unwrap();
        let id = crate::domain::WishId([0; 16]);
        let wish = crate::application::wish(&pool, id).await.unwrap();
        assert_eq!(
            wish.target,
            crate::domain::WishTarget::DraftName("Synthetic wish".into())
        );
        assert_eq!(
            crate::application::converted_bottle(&pool, id)
                .await
                .unwrap(),
            None
        );
        pool.close().await;

        let snapshot = std::fs::read_dir(live.path())
            .unwrap()
            .map(|entry| entry.unwrap().path().join("snapshot.sqlite3"))
            .find(|path| path.is_file())
            .unwrap();
        let mut copy = SqliteConnection::connect_with(&options.filename(snapshot).read_only(true))
            .await
            .unwrap();
        // Exact v8 DDL excludes the conversion table and has its original header.
        check(&mut copy, v8).await.unwrap();
        let name: String = sqlx::query_scalar("SELECT draft_name FROM wishlist")
            .fetch_one(&mut copy)
            .await
            .unwrap();
        assert_eq!(name, "Synthetic wish");
        copy.close().await.unwrap();
    }

    #[tokio::test]
    async fn migration_failure_rolls_back_all_ddl() {
        let dir = tempfile::tempdir().unwrap();
        let options = SqliteConnectOptions::new().filename(dir.path().join("caskhead.sqlite3"));
        let mut db = SqliteConnection::connect_with(&options.clone().create_if_missing(true))
            .await
            .unwrap();
        sqlx::raw_sql(include_str!("../fixtures/storage-v1.sql"))
            .execute(&mut db)
            .await
            .unwrap();
        // Start with a valid v1, then inject a failure after real migration DDL.
        let mut broken = MIGRATIONS.to_vec();
        broken.push("ALTER TABLE distillery ADD COLUMN region TEXT");
        let Err(Error::Database(error)) = migrate(&mut db, dir.path(), &options, &broken).await
        else {
            panic!("expected DDL conflict");
        };
        assert!(error.to_string().contains("duplicate column name: region"));
        db.close().await.unwrap();
        let mut reopened = SqliteConnection::connect_with(&options).await.unwrap();
        check(&mut reopened, &MIGRATIONS[..1]).await.unwrap();
        let row: (String, i64) = sqlx::query_as("SELECT name, revision FROM distillery")
            .fetch_one(&mut reopened)
            .await
            .unwrap();
        assert_eq!(row, ("Fixture".into(), 6));
    }
}
