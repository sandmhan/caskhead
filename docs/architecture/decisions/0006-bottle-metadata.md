# ADR 0006: Version tags and custom fields with the bottle

Status: accepted under the reversible migration scope (#7, F02, F03, N05).

## Decision

Treat tags and custom fields as one private, replaceable set. [Schema 4](../../../migrations/004_metadata.sql) adds a marker keyed by bottle UUID and revision. Its children use the normalized tag or trimmed field name as the natural key within that set. A tag has no independent properties or lifecycle; equal tags on different bottles do not require global edits. A field stores exactly one of text, integer or flag, so `001`, `1` and `true` need not be coerced into one type.

[Change the bottle](../../../src/application/bottles.rs) at the expected active revision, recording the old state per [ADR 0005](0005-bottle-history.md). Insert the new marker and bounded batches of child rows in the same transaction. An empty marker clears the set. A duplicate starts with no marker. Never mutate a historical set. The trigger permits a new marker only at the current active revision. Future logical imports must replay metadata at the corresponding revisions, not attach old markers after restoring the final state.

[Read metadata](../../../src/storage/metadata.rs) only for an existing bottle revision, using its latest marker at or before that revision in the same snapshot. Without a marker, the set is empty. This avoids copying every field on every pour and keeps collection rows small. Exact tag filtering uses that same marker rule before pagination. The tradeoff is an extra indexed lookup and retention of private historical values. Keep all sets in full backups and future logical exports. Do not expand the fixed CSV format with private field values; only current tags belong in its tags column. [Desktop backup verification](../../TRACEABILITY.md#desktop-backup) covers historical sets and clears. [Logical JSON export](0014-logical-json.md) retains markers, including clears, and their associated tags and fields.

## Verification and rollback

[Tests](../../../tests/bottles.rs) cover type preservation, stale edits, duplicate isolation, clears, restart and rollback after an injected field write failure. [Storage tests](../../../tests/storage.rs) upgrade a synthetic v3 database, compare live and prior volumes, recover the v3 snapshot into scratch storage and reopen it. [Migration failure injection](../../../src/storage.rs) runs after all DDL. Follow the [snapshot instructions](../../user/BACKUP_RESTORE.md) for rollback; a v3 snapshot lacks subsequent changes, including tags and fields.
