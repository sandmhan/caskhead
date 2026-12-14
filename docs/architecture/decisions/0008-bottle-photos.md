# ADR 0008: Immutable private PNG versions

Accepted for #7 (F03, N03). Library only, no HTTP route.

## Decision

Store one current photo per bottle, retaining replacements in history. [Schema 5](../../../migrations/005_photo.sql) records the bottle revision at attachment. After checking that the requested bottle revision exists, read the most recent attachment at or before it. Creating a duplicate does not copy the photo. Archive and restore do not remove it.

Keep files separate from SQLite as required for [portable backups](../DATA_PORTABILITY.md). A BLOB would simplify atomicity but enlarge every database snapshot. Never overwrite a previous file. Only accept the [re-encoded raster](0007-photo-validation.md). Derive `photos/<32 lowercase hex digits>.png` from a fresh OS-random UUID v4, not an upload name. Open relative to directory handles with no symlink following, exclusive creation and private creation modes (0700 directory, 0600 file). The configured data directory and its ancestors must be owner-controlled and stable. Check the regular file, byte limit and SHA-256 on read. This detects file damage, not malicious changes to the database and file together. Restore must validate untrusted content separately.

## Failure and recovery

Hash before acquiring the SQLite writer. In one immediate transaction, check the active bottle revision, advance the bottle with history and insert the photo reference. Write and sync the new file and directory before committing. This holds the writer for a bounded amount of data, but slow disks can delay other edits. A SQL failure before file creation leaves no file. A write or sync error rolls back the transaction and attempts to unlink only our own new file. A crash, cancellation or ambiguous commit failure can leave an unreferenced private file. Do not delete files on uncertain commit: the transaction may have succeeded. No automatic purge.

Backup must enumerate **all** referenced versions from a consistent database snapshot and verify the files, never walk arbitrary files in the directory. Immutability permits copying after snapshot creation; any future purge must coordinate with backup. Keep the entire data directory private and allow space for history.

For #8 (F16 staging), use the same SQLite `VACUUM INTO` and schema, integrity and foreign-key checks as pre-upgrade snapshots. Verify the current schema, then page through the copy by photo ID. Read and verify one live file at a time and create a new private file in the temporary directory. Never hard-link the source into scratch space. No lock across photo copies is needed while versions are immutable. The [staging API](../../../src/storage.rs) is neither a durable archive nor an untrusted restore path.

Upgrade is additive and transactional. To roll back, retain the upgraded folder intact and use the [pre-upgrade snapshot](../../user/BACKUP_RESTORE.md) in a new directory with the v4 build. Schema 4 had no photo references; later edits and photos are not part of that snapshot. See [upgrade tests](../../../tests/storage.rs) and [photo tests](../../../tests/bottles.rs).

## Dependencies

Use existing locked `getrandom` 0.4.4, `sha2` 0.11.3 without optional defaults and `rustix` 1.1.6 filesystem operations on Linux and macOS, including Linux containers. All offer MIT; preserve notices. No new lockfile packages. The dev-only `chrono` advisory noted in ADR 0007 remains.
