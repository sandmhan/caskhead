# ADR 0014: Private logical JSON snapshot

Status: accepted for logical export and library import under #15 (F15, N05, N07). No database migration.

## Decision

Export one owner-only UTF-8 document from a checked SQLite read transaction. Use a logical version independent of `user_version`: version 1 names the non-photo records in [the data model](../DATA_MODEL.md) as of database schema 12. Each entity has its own array of records, including empty arrays. Keep keys and references rather than nesting copies of shared releases or converting relationships to labels. Use explicit projections, not schema enumeration or a dump of SQLite internals. Reading in primary-key order makes comparison independent of insertion order. Stream a row at a time; a slow destination retains a WAL snapshot. Discard incomplete output.

[CSV](../DATA_PORTABILITY.md#csv) cannot carry private history or identity for all relationships. A [backup](0010-backup-zip.md) preserves photo files as well as the database but couples recovery to the storage format. Logical JSON omits both the files and their photo rows so it never creates broken file references. It retains bottle revisions, even those created by photo updates. It includes private costs, notes, archived records, all metadata replacements and clears, and blind flight identities. It is neither a public catalog nor a participant response. No pairing, session or backup credentials belong in this format.

## Compatibility and verification

Treat the [version 1 fields](../DATA_PORTABILITY.md#logical-json-version-1) as a contract. A new migration must review each projection and either preserve that contract or introduce a new version. The reader rejects unknown versions and invalid references before committing, retains exact IDs and replays [bottle history](0005-bottle-history.md) and [metadata markers](0006-bottle-metadata.md) at their original revisions. It never disables triggers or replaces existing purchases.

Use `serde_json` borrowed raw values to decode one record at a time from the bounded input. Keeping arrays in key order lets the importer combine the live, historical and marker streams without sorting or buffering the full collection. Bind records in column order from the verified schema, using only application-defined table names. Reserve the SQLite writer through validation and commit so two imports cannot both populate the same empty collection. To discard a successful test import, discard only the separate scratch collection; no migration is involved.

[Snapshot tests](../../../tests/json_export.rs) exercise backpressure during a concurrent write, schema drift and destination failure. This export does not change the collection; rollback requires no data conversion.
