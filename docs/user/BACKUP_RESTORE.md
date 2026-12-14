# Backup and restore

## Upgrade snapshots (available now)

Stop other instances before changing versions. Use a private local directory with room for the database, snapshot and SQLite temporary files. Opening an older supported schema creates a new `pre-upgrade-*/snapshot.sqlite3` inside the data directory before updating the database. Each snapshot includes committed database changes, even those still in the write-ahead log (WAL). A new database or ordinary restart does not create a snapshot. A failed check or migration stops startup; don't delete the database, WAL or snapshots to fix it. Ignore incomplete `partial.sqlite3` files.

After a crash, leave `caskhead.sqlite3-journal` beside the database. Startup refuses a missing or zero-length database with nonempty `-wal`, `-journal` or `-shm` files. Keep these files together for recovery; use a different empty directory for a fresh start. Stop other instances and restart with the same directory. If SQLite needs to undo interrupted writes, Caskhead first checks recovery on a temporary copy of the database and rollback journal. Allow extra space for both. If recovery fails, preserve the entire directory including sidecar files.

For database rollback, stop all instances and keep the entire original folder untouched. In a **new, empty private directory**, copy the desired completed snapshot as `caskhead.sqlite3`. Start the matching old build with `serve --data-dir PATH` pointing there, not at the upgraded folder. Do not mix in old WAL or shared-memory files. Changes after the snapshot are not included. Starting the new build on this copy will upgrade it again.

Snapshots are retained until you remove them. They are not independent backups: keep a protected copy elsewhere and remember that photos and other files are not included. Never copy a live database file alone.

## Temporary collection copy (library only)

[`storage::stage_snapshot`](../../src/storage.rs) takes an open pool and a private, existing scratch directory. Allow space for the database, temporary files and **all** photo versions, including those of archived bottles. The result is a temporary folder with `caskhead.sqlite3` and `photos/`. You can open it separately with `storage::open` to check old and new revisions without the original directory. Close the scratch pool before dropping the temporary folder guard. Dropping it attempts to remove the copy; a crash can leave private data on disk.

This is not a retained backup. The copy excludes unreferenced files and upgrade snapshots. Missing or damaged referenced images stop the operation; preserve the source and check your protected copies. There is no archive, restore command or automatic replacement yet.

## Full backup and restore (planned)
Use application backup, not live database file copy. Save archive outside data directory; keep multiple copies. Restore preview validates archive and schema, preserves old data before replacement. Stop other instances during restore. Verify counts and photos after restoration. CSV is for sharing, not full recovery. Before upgrade create backup; rollback requires matching old application and pre-upgrade backup. Never share backup publicly unless intended.
