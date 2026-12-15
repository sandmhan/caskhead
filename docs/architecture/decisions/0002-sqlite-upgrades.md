# ADR 0002: SQLite startup and rollback

Status: accepted under the standing reversible migration scope (N05, N07).

## Decision

Use SQLx with bundled SQLite (locked `libsqlite3-sys` 0.40.0, SQLite 3.54.1, public domain). This adds a build-time C compiler but avoids depending on the host SQLite version. The service opens `caskhead.sqlite3` via a filesystem path, not a URL. Pool connections use WAL, a five-second busy timeout and foreign keys. Limit the pool to four connections for a single-owner workload. Use a local filesystem with SQLite locking support.

Use the SQLite header's `application_id` (`0x4341534b`, CASK) and `user_version` rather than a second migration ledger. Only initialize an empty unmarked database. Version 1 introduces the distillery table with 16-byte UUID keys, UTC timestamps and a revision; version 2 adds nullable country and region. No inventory operations yet. Append immutable, numbered [SQL scripts](../../../migrations/) to the list in [storage](../../../src/storage.rs), each setting its version. Keep all steps transactional: no transaction control, connection changes or external file edits in scripts. Add a prior-version fixture and test old rows, new defaults, constraints and rollback with every upgrade.

## Schema 6: barcode mappings

[Migration 006](../../../migrations/006_barcode.sql) adds an initially empty strict table without altering existing rows. Store the validated GTIN-14 as text to keep leading zeros, a foreign key to the release, and a positive whole-mL `u32` package volume. Use the three fields as the natural key: the same product can have multiple sizes, and the same barcode can refer to multiple releases. The library validates the checksum and checks release activity at save time. The database checks key shape, volume and the reference. Do not store the scan's original digits or guessed metadata in the mapping table. For [rollback](../../user/BACKUP_RESTORE.md#upgrade-snapshots-available-now), start the matching older build on a copy of the pre-upgrade snapshot **with the retained photo files**, not by undoing SQL on the active collection. The database snapshot alone cannot recover images.

## Schema 7: tasting notes

[Migration 007](../../../migrations/007_tasting.sql) adds two initially empty strict tables without changing inventory or barcode rows. `tasting` has a UUID primary key and a foreign key to a physical bottle; the date can repeat for that bottle. A missing score is NULL, not zero. `tasting_tag` keys normalized flavor tags by tasting ID, not by bottle or release. The library validates the date, optional observations and tag limits and saves the note and tags in one transaction after checking the bottle’s archive state. Private notes stay in full backups, not in collection CSV.

Rollback uses the [same private-copy procedure](../../user/BACKUP_RESTORE.md#upgrade-snapshots-available-now) with the schema 6 build and retained photos, if any. A pre-upgrade snapshot does not contain tastings added after the migration.

## Schema 8: wishlist

[Migration 008](../../../migrations/008_wishlist.sql) adds two initially empty strict tables without rewriting existing rows. A wish has a stable UUID and exactly one target: a foreign key to a release or a draft name. Unknown target price is NULL for both amount and currency; zero still needs a currency. Ordered references use a wish ID and position as their key, so repeated text is preserved. The database bounds positions and field sizes and checks dates and references. The library also checks currency membership, nonblank Unicode text, and the [manual reference rules](../DATA_MODEL.md), and rejects noncontiguous positions on read. No links are opened and no owned bottles are created.

Rollback uses a private copy of the pre-upgrade database with the schema 7 build and retained photos, if any. The snapshot preserves existing tasting notes and does not contain wishes added after the upgrade. Full format 1 backups from schema 8 include the wishlist; preview still accepts schemas 5–7 without migration.

## Schema 9: wishlist conversion

[Migration 009](../../../migrations/009_wishlist_conversion.sql) adds an empty strict table to the schema 8 wishlist. Foreign keys retain the original wish and physical bottle; a primary key on wish ID and a unique bottle ID make the link one-to-one. The migration does not rewrite wishes, release details or purchases. Format 1 ZIPs carry the new table inside the database, with no new members.

To roll back, use the schema 8 build on a [private copy of the pre-upgrade snapshot](../../user/BACKUP_RESTORE.md#upgrade-snapshots-available-now) with retained photos. The snapshot has wishes but no conversion links or purchases committed after the upgrade.

## Schema 10: private flight storage

[Migration 010](../../../migrations/010_flight.sql) adds two empty strict tables without rewriting inventory, tastings or wishlist data. A flight starts unrevealed at revision 1, with a UTC creation timestamp and space for 2–24 one-based slots. Each slot refers to one physical bottle, which can occur only once in that flight. An optional rating uses exact tenths from 0 to 100. The database bounds individual values and enforces both foreign keys. The private storage helpers write the whole assignment in a caller-owned transaction and reject incomplete or noncontiguous assignments on read. Saving an assignment does not change bottle volume or history.

The format 1 ZIP still stores all flight data inside the database. It is private even before reveal. To roll back, use the schema 9 build on a [private copy of the pre-upgrade snapshot](../../user/BACKUP_RESTORE.md#upgrade-snapshots-available-now) with any retained photos. The snapshot contains no flight data or other changes committed after the upgrade.

## Schema 11: infinity ledgers

[Migration 011](../../../migrations/011_infinity.sql) adds two empty strict tables without rewriting prior data. `infinity` stores a stable UUID, name, capacity, creation time and revision. `infinity_entry` keys rows by container and positive position and records whole milliliters and creation time. An addition requires a physical bottle reference, a label snapshot and known ABV (including zero); a withdrawal has none of these. SQLite enforces value shape and references; the library validates exact replay and applies the entry, revision advance and any source debit in one transaction. Derived totals are not stored.

Format 1 ZIPs carry the ledgers and source bottle history inside the database with no new members. For rollback, use the schema 10 build on a [private copy of the pre-upgrade snapshot](../../user/BACKUP_RESTORE.md#upgrade-snapshots-available-now) with retained photos. That copy keeps prior flights and inventory, not any ledger entries or linked debits committed after the upgrade.

## Schema 12: private collectible sets

[Migration 012](../../../migrations/012_collectible_set.sql) adds two empty strict tables without rewriting prior data. `collectible_set` holds a UUID, name, declared slot count (1–128), revision (initially 1) and UTC creation time. Each `slot` has a one-based position, exact label and optional physical bottle ID. Foreign keys keep both references valid. A bottle can occur only once per set, but can occur in several sets. Labels do not have to be unique. The library creates all slots atomically and rejects missing, extra or noncontiguous slots on read. It derives completion from unarchived links rather than storing a count; archiving a bottle does not remove the link or change the set revision.

Format 1 ZIPs include both tables inside the database with no new members. For rollback, use the schema 11 build on a [private copy of the pre-upgrade snapshot](../../user/BACKUP_RESTORE.md#upgrade-snapshots-available-now) with retained photos. That copy keeps the infinity ledger and earlier inventory, not the sets or any changes committed after upgrading.

## Failure model

Preflight existing databases in a read-only transaction: even closing a read-write connection can checkpoint outstanding WAL frames. SQLite may rebuild the disposable shared-memory index. If SQLite specifically reports `SQLITE_READONLY_ROLLBACK` (776), a crash left a hot rollback journal. With no WAL present, let SQLite recover a disposable private copy of the database and journal first. Validate the recovered schema there, never install the copy, and fail closed on any error. Only after a successful probe may SQLite recover the original under its own locks. Then `BEGIN IMMEDIATE` excludes competing writers while rechecking compatibility, saving a snapshot and applying all pending steps. Before upgrading existing data, use a separate reader and `VACUUM INTO` for a consistent snapshot including WAL changes. Raw file copies would miss committed changes. Do not rely on implicit rowids: vacuum can change them. Validate the source and copy, close and sync the snapshot, then retain it in its own directory. Verify integrity, foreign keys, header and schema before committing. For the source, snapshot and final database, compare application DDL in `sqlite_schema` to an in-memory replay through the declared version. This includes primary keys, defaults, checks and strict typing. Ignore internal `sqlite_` objects and normalize CRLF; even equivalent manual rewrites or extra objects are unsupported. This costs a small replay at startup; test any change to SQLite's DDL formatting against old fixtures before upgrading the dependency. A failed step rolls back the transaction. Refuse newer or unrecognized schemas rather than attempting a downgrade.

This trades startup time, temporary disk space and a writer lock for safe upgrades. Snapshots are local database recovery points, not F16 archives. See [manual rollback](../../user/BACKUP_RESTORE.md) and [fixture and restart tests](../../../tests/storage.rs). Platform qualification and independent backup remain separate gates.
