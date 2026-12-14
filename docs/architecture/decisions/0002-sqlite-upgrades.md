# ADR 0002: SQLite startup and rollback

Status: accepted under the standing reversible migration scope (N05, N07).

## Decision

Use SQLx with bundled SQLite (locked `libsqlite3-sys` 0.40.0, SQLite 3.54.1, public domain). This adds a build-time C compiler but avoids depending on the host SQLite version. The service opens `caskhead.sqlite3` via a filesystem path, not a URL. Pool connections use WAL, a five-second busy timeout and foreign keys. Limit the pool to four connections for a single-owner workload. Use a local filesystem with SQLite locking support.

Use the SQLite header's `application_id` (`0x4341534b`, CASK) and `user_version` rather than a second migration ledger. Only initialize an empty unmarked database. Version 1 introduces the distillery table with 16-byte UUID keys, UTC timestamps and a revision; version 2 adds nullable country and region. No inventory operations yet. Append immutable, numbered [SQL scripts](../../../migrations/) to the list in [storage](../../../src/storage.rs), each setting its version. Keep all steps transactional: no transaction control, connection changes or external file edits in scripts. Add a prior-version fixture and test old rows, new defaults, constraints and rollback with every upgrade.

## Failure model

Preflight existing databases in a read-only transaction: even closing a read-write connection can checkpoint outstanding WAL frames. SQLite may rebuild the disposable shared-memory index. Then `BEGIN IMMEDIATE` excludes competing writers while rechecking compatibility, saving a snapshot and applying all pending steps. Before upgrading existing data, use a separate reader and `VACUUM INTO` for a consistent snapshot including WAL changes. Raw file copies would miss committed changes. Do not rely on implicit rowids: vacuum can change them. Validate the source and copy, close and sync the snapshot, then retain it in its own directory. Verify integrity, foreign keys, header and schema before committing. For the source, snapshot and final database, compare application DDL in `sqlite_schema` to an in-memory replay through the declared version. This includes primary keys, defaults, checks and strict typing. Ignore internal `sqlite_` objects and normalize CRLF; even equivalent manual rewrites or extra objects are unsupported. This costs a small replay at startup; test any change to SQLite's DDL formatting against old fixtures before upgrading the dependency. A failed step rolls back the transaction. Refuse newer or unrecognized schemas rather than attempting a downgrade.

This trades startup time, temporary disk space and a writer lock for safe upgrades. Snapshots are local database recovery points, not F16 archives. See [manual rollback](../../user/BACKUP_RESTORE.md) and [fixture and restart tests](../../../tests/storage.rs). Platform qualification and independent backup remain separate gates.
