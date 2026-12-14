# ADR 0005: Keep previous bottle revisions alongside current inventory

Status: accepted under the reversible migration scope (#6, F01, F04, N05).

## Decision

A release describes the product. A bottle has its own UUID, purchase, contents, location and archive state, even when another bottle shares its release. Keep the current row in `bottle` for filtering and export. On update a SQLite trigger copies the previous values to `bottle_history` under `(bottle_id, revision)` in the same transaction. Creation time belongs to the stable bottle. History references the release by ID; it does not freeze a copy of the catalog. Archiving is an update, not a delete.

This avoids replaying an event log for every list or requiring each writer to remember a second insert. It costs a row per change, including private prices and locations. Treat history like live data in backups and future logical exports. Do not expose it by default in print or CSV. No automatic purge or cascade. Future changes to bottle fields must review the history projection and its tests.

## Write contract

Use a normal `INSERT` for each new bottle, never `REPLACE`. An edit must check the submitted revision, advance it by one and set the UTC update time. For example:

```sql
UPDATE bottle SET location = ?, updated_at = CURRENT_TIMESTAMP, revision = revision + 1
WHERE id = ? AND revision = ?;
```

Zero affected rows means missing or stale, never success. The revision triggers reject ID changes and skipped increments but cannot substitute for the caller's predicate. Validate transitions in the domain; the database enforces the resulting state, not intent. The database checks the shape of currency codes; the application must check actual ISO codes, text limits and dates before accepting input. See [acquisition rules](../DATA_MODEL.md). UI and CLI adapters are pending.

The [catalog application](../../../src/application.rs) accepts a caller-supplied UUID for creation. Reuse it on retry: a conflict requires reloading, not overwriting. Edits replace the full metadata draft, including clearing omitted fields. Short fields are limited to 512 UTF-8 bytes each, notes to 16 KiB. Reject blank strings and embedded NULs. Edits, archive and restore check the expected revision under a SQLite writer lock. Archive hides a product from new use without modifying existing bottles; restore before editing.

[Bottle operations](../../../src/application/bottles.rs) use the same UUID retry and revision rules. A duplicate is another purchase, not a snapshot: require an active bottle at the submitted revision and an active release, reuse only release and capacity, and start sealed with a new UUID and independent acquisition. Existing bottles remain editable if their product is retired. Keep corrections explicit and separate from ordinary pours; a correction may replace capacity as well as volume and status. There is no hard delete.

## Verification and rollback

[Schema 3](../../../migrations/003_inventory.sql) adds tables, indexes and triggers without rewriting existing distilleries. [Storage tests](../../../tests/storage.rs) upgrade a synthetic v2 database and recover its pre-upgrade snapshot. The [failure injection](../../../src/storage.rs) runs after the new DDL. [Inventory tests](../../../tests/inventory.rs) exercise conflicting writes, history isolation, rollback, archive and restore across restart. Follow [ADR 0002](0002-sqlite-upgrades.md) and the [snapshot instructions](../../user/BACKUP_RESTORE.md) to roll back. A v2 snapshot cannot contain subsequent inventory edits.
