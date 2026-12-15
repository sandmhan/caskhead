# ADR 0014: Private logical JSON snapshot

Status: accepted for the initial export under #15 (F15, N05, N07). No database migration.

## Decision

Export one owner-only UTF-8 document from a checked SQLite read transaction. Use a logical version independent of `user_version`: version 1 names the non-photo records in [the data model](../DATA_MODEL.md) as of database schema 12. Each entity has its own array of records, including empty arrays. Keep keys and references rather than nesting copies of shared releases or converting relationships to labels. Use explicit projections, not schema enumeration or a dump of SQLite internals. Reading in primary-key order makes comparison independent of insertion order. Stream a row at a time; a slow destination retains a WAL snapshot. Discard incomplete output.

[CSV](../DATA_PORTABILITY.md#csv) cannot carry private history or identity for all relationships. A [backup](0010-backup-zip.md) preserves photo files as well as the database but couples recovery to the storage format. Logical JSON omits both the files and their photo rows so it never creates broken file references. It retains bottle revisions, even those created by photo updates. It includes private costs, notes, archived records, all metadata replacements and clears, and blind flight identities. It is neither a public catalog nor a participant response. No pairing, session or backup credentials belong in this format.

## Compatibility and verification

Treat the [version 1 fields](../DATA_PORTABILITY.md#logical-json-version-1) as a contract. A new migration must review each projection and either preserve that contract or introduce a new version. A future reader must reject unknown versions and invalid references before committing, retain exact IDs and replay [bottle history](0005-bottle-history.md) and [metadata markers](0006-bottle-metadata.md) at their original revisions. Do not disable triggers or replace existing purchases. Import is a separate implementation step.

[Snapshot tests](../../../tests/json_export.rs) exercise backpressure during a concurrent write, schema drift and destination failure. This export does not change the collection; rollback requires no data conversion.
