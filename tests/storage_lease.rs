//! F16 prerequisite: ordinary SQLite opens share the restore directory lease.

use std::{
    fs::{self, File, TryLockError},
    os::unix::fs::symlink,
    path::Path,
    time::Duration,
};

use caskhead::storage::{self, Error};
use sqlx::{Connection, SqliteConnection, SqlitePool, sqlite::SqliteConnectOptions};
use tokio::time::{sleep, timeout};

fn assert_exclusive_is_busy(dir: &File) {
    assert!(matches!(dir.try_lock(), Err(TryLockError::WouldBlock)));
}

async fn acquire_exclusive_after_shutdown(dir: &File) {
    // SQLx can still be releasing its background pool state. The lock probe,
    // not an elapsed sleep, tells us when it is safe to proceed.
    timeout(Duration::from_secs(5), async {
        loop {
            match dir.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) => sleep(Duration::from_millis(10)).await,
                Err(error) => panic!("directory lock probe failed: {error}"),
            }
        }
    })
    .await
    .expect("exclusive lease still held after closing and dropping all pools");
}

async fn close_and_drop(pool: SqlitePool) {
    pool.close().await;
    drop(pool);
}

async fn seed_old_database(path: &Path) {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true);
    let mut db = SqliteConnection::connect_with(&options).await.unwrap();
    sqlx::raw_sql(include_str!("../fixtures/storage-v1.sql"))
        .execute(&mut db)
        .await
        .unwrap();
    db.close().await.unwrap();
}

#[tokio::test]
async fn exclusive_lease_prevents_initialization_and_upgrade() {
    let root = tempfile::tempdir().unwrap();
    let empty = root.path().join("empty");
    fs::create_dir(&empty).unwrap();
    let exclusive = File::open(&empty).unwrap();
    exclusive.try_lock().unwrap();
    assert!(matches!(storage::open(&empty).await, Err(Error::Busy)));
    assert!(fs::read_dir(&empty).unwrap().next().is_none());
    drop(exclusive);

    let old = root.path().join("old");
    fs::create_dir(&old).unwrap();
    let db = old.join("caskhead.sqlite3");
    seed_old_database(&db).await;
    let before = fs::read(&db).unwrap();
    let exclusive = File::open(&old).unwrap();
    exclusive.try_lock().unwrap();
    assert!(matches!(storage::open(&old).await, Err(Error::Busy)));
    assert!(fs::read(&db).unwrap() == before, "database was changed");
    assert_eq!(fs::read_dir(&old).unwrap().count(), 1);
}

#[tokio::test]
async fn exclusive_lease_blocks_current_collection_through_a_directory_alias() {
    let root = tempfile::tempdir().unwrap();
    let live = root.path().join("live");
    let alias = root.path().join("alias");
    close_and_drop(storage::open(&live).await.unwrap()).await;
    symlink(&live, &alias).unwrap();
    assert_eq!(alias.canonicalize().unwrap(), live.canonicalize().unwrap());

    let exclusive = File::open(&live).unwrap();
    acquire_exclusive_after_shutdown(&exclusive).await;
    assert!(matches!(storage::open(&alias).await, Err(Error::Busy)));
    assert!(matches!(
        storage::open_current_read_only(&alias).await,
        Err(Error::Busy)
    ));
    drop(exclusive);

    close_and_drop(storage::open_current_read_only(&alias).await.unwrap()).await;
}

#[tokio::test]
async fn shared_leases_coexist_and_survive_pool_clones() {
    let root = tempfile::tempdir().unwrap();
    let live = root.path();
    let exclusive = File::open(live).unwrap();

    let writer = storage::open(live).await.unwrap();
    let writer_clone = writer.clone();
    drop(writer);
    // The writer clone must block the exclusive lock before any reader opens.
    assert_exclusive_is_busy(&exclusive);
    let reader = storage::open_current_read_only(live).await.unwrap();
    assert_exclusive_is_busy(&exclusive);
    close_and_drop(writer_clone).await;
    assert_exclusive_is_busy(&exclusive);
    close_and_drop(reader).await;
    acquire_exclusive_after_shutdown(&exclusive).await;
    exclusive.unlock().unwrap();

    // Reacquiring exclusive above ensures no writer can mask a missing reader
    // lease. The reader's clone must hold the lease on its own.
    let reader = storage::open_current_read_only(live).await.unwrap();
    let reader_clone = reader.clone();
    drop(reader);
    assert_exclusive_is_busy(&exclusive);
    close_and_drop(reader_clone).await;
    acquire_exclusive_after_shutdown(&exclusive).await;
}
