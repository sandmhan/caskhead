# Portability

## CSV

CSV UTF-8 RFC4180, header row, stable documented columns: bottle_id,release_id,brand,name,type,distillery,country,region,age_years,abv_percent,batch,capacity_ml,remaining_ml,status,purchase_date,cost_minor,currency,location,tags,notes. ISO dates; blank means unknown; tags JSON array. Filtered exports match visible filters, exclude archived unless requested. Spreadsheet-safe export neutralizes formula-leading text (=,+,-,@, tab, CR); offer explicit raw lossless CSV for roundtrip and warn. CSV is not full backup.

### Read-only preview

[`application::preview_csv`](../../src/application/csv_preview.rs) takes raw Caskhead CSV bytes and a collection pool from a trusted owner caller. It accepts the exact, unique header names above in any order, UTF-8 without a BOM, and LF or CRLF record separators. Quoted cells can contain commas, doubled quotes and line breaks. Limits: 64 MiB per file, 128 KiB per encoded record (excluding its separator), and 10,000 data records. Empty optional cells mean unknown; tags use a JSON array of normalized strings (`[]` for none). Preview never strips spreadsheet-protection apostrophes or evaluates formulas.

Bad CSV structure stops preview. Otherwise the report contains a count and at most one fixed diagnostic per rejected data record, in file order. Record numbers count the header as 1 and each multiline record once. Diagnostics do not include submitted values. After field validation, all field-valid rows with a repeated bottle ID or inconsistent fields for the same release ID are flagged. Remaining rows are checked against one SQLite read snapshot: a stored bottle ID (including archived), a retired release ID, or differing CSV fields for a stored release is a conflict. Different bottles may share a matching active release. Fields not represented in CSV are not compared. For new releases, origin names are validated but not resolved to catalog IDs.

The [local CLI](../user/CLI_REFERENCE.md#preview-a-csv-import) uses the same preview. Preview does not save anything, make a duplicate-policy choice, or guarantee a later commit. There is no phone preview.

### Atomic raw CSV import (library)

A trusted owner adapter can pass the confirmed bytes to [`application::import_csv`](../../src/application/csv_import.rs). Use raw Caskhead CSV, not a spreadsheet-safe export: protection apostrophes would become part of the data. The same header, limits, field validation and in-file conflict checks apply as in preview. A policy is required; neither policy overwrites existing data or assigns a new bottle ID to a duplicate. Arbitrary field mapping and update or create-another behavior for duplicates are outside this slice.

- `CsvDuplicatePolicy::Reject` rejects the entire file if any bottle ID is already stored, including archived bottles.
- `CsvDuplicatePolicy::Skip` leaves each existing bottle untouched and ignores that row’s purchase and release, even if the stored purchase has changed. It never creates an orphan release or origin for a skipped row. Invalid fields, repeated bottle IDs within the file and conflicting release rows still reject the whole file.

Import checks stored IDs again inside one `BEGIN IMMEDIATE` transaction. New bottles may share an active release only when the represented release fields match. Existing releases and their private fields are never updated. Each new release keeps its CSV ID. CSV carries origin text but no distillery identity: use one fresh distillery per distinct nonempty (name, country, region) triple among new releases in this file. Never infer a link to a namesake in the database.

Bottles retain their IDs, start active at revision one and include current tags. CSV does not restore archive state, custom fields, photos or history. Validation or insert failure rolls back the batch. Success reports inserted and skipped bottle counts only after commit. If the response is lost, check the collection before retrying.

### Confirmed local CLI import

The [CLI](../user/CLI_REFERENCE.md#confirm-a-csv-import) requires `--yes` with either `--duplicates reject` or `--duplicates skip`. It reads the regular file once, applies the same validation and duplicate rules as the library, and does not use preview as authorization. It preflights the collection read-only before opening a writer with database creation disabled and no migration path. It rechecks the complete current schema under the same writer reservation used for the import. SQLite may still use WAL coordination files. If stdout fails after commit, the command returns exit 1 and reports that the import committed. There is no phone import.

### Desktop CSV import

The [native owner API](API_CONTRACTS.md#import-raw-csv) uses the same parser and transactional checks. Preview stores only a random single-use token, SHA-256 digest of the complete file and issue time in the current session. It does not stage a second copy on disk or reserve any IDs. Confirmation requires the same file and an explicit duplicate choice. A new preview, expiration after five minutes or sign-out invalidates the grant. Existing IDs may change between preview and confirmation. Recheck the collection after an uncertain response rather than replaying the request.

## Logical JSON version 1

[`application::export_json`](../../src/application/json_export.rs) streams a private snapshot for an authorized owner. Use a separate, private destination outside the live data directory: even unrevealed flight assignments and prior purchases are included. Publish only after success; discard partial output after an error or cancellation. [ADR 0014](decisions/0014-logical-json.md) explains the scope. The [local CLI](../user/CLI_REFERENCE.md#export-the-collection-as-json) stages the complete document (up to 64 MiB) before publishing a new file. [Confirmed CLI import](../user/CLI_REFERENCE.md#import-a-json-collection) reads the same bounded regular file once, opens an existing current database without creating or migrating it, and passes the bytes to the library. There is no browser JSON import or download.

The UTF-8 object contains integer `schema_version` (1), `exported_at` (UTC `YYYY-MM-DDTHH:MM:SSZ`) and `entities`. The latter has one array per [projection](../../src/storage/json_projections.rs): `distillery`, `release`, `barcode`, `bottle`, `bottle_history`, `bottle_metadata`, `bottle_tag`, `bottle_field`, `tasting`, `tasting_tag`, `wishlist`, `wishlist_link`, `wishlist_conversion`, `flight`, `flight_item`, `infinity`, `infinity_entry`, `collectible_set` and `slot`. No photos, files or derived totals. Arrays are in ascending primary-key order. Object member order is not significant.

Each record contains every named column of that entity in [schema 12](../../migrations/), with unknown values explicitly `null`. UUIDs are lowercase hyphenated strings. Text, including stored UTC timestamps, is preserved. `revision`, `cost_minor`, `target_minor`, `integer_value` and `infinity_entry.position` are decimal strings to avoid precision loss. Other integers are JSON numbers, including 0/1 flags. Retain the [stored units](DATA_MODEL.md). The envelope of an empty collection has this shape:

```json
{
  "schema_version": 1,
  "exported_at": "2024-02-29T12:34:56Z",
  "entities": {
    "distillery": [], "release": [], "barcode": [], "bottle": [],
    "bottle_history": [], "bottle_metadata": [], "bottle_tag": [], "bottle_field": [],
    "tasting": [], "tasting_tag": [], "wishlist": [], "wishlist_link": [],
    "wishlist_conversion": [], "flight": [], "flight_item": [], "infinity": [],
    "infinity_entry": [], "collectible_set": [], "slot": []
  }
}
```

An authorized owner adapter can pass the complete original bytes (up to 64 MiB) to [`application::import_json`](../../src/application/json_import.rs) with a fresh, migrated collection. The reader requires version 1, the exact object fields (no duplicate keys), the wire types above, valid UTC timestamps, canonical decimal strings and strictly increasing primary keys in each array. Do not resave the document through a spreadsheet or a parser that changes keys, types or array order.

The importer reserves the writer before checking the current schema and emptiness. It never replaces or merges purchases. Prior revisions pass through the normal bottle checks and history triggers. Each purchase keeps the same release ID across its history, and empty metadata markers still clear prior values. The importer validates the catalog and journal records, checks collector-tool relationships, and replays infinity ledgers before committing. Invalid records or relationships roll back the entire import. A successful return means the transaction committed. If interrupted during commit, inspect the destination before retrying. The file is not authenticated: use only trusted exports.

For each infinity addition, purchase history must contain a separate reduction by that exact volume from the linked opened bottle, without a capacity change or archive. Two additions of the same volume from the same bottle need two reductions, even in different blends. The ledger does not record a source revision or transfer ID. This checks consistency, not provenance: an ordinary pour of the same volume cannot be distinguished from a transfer, and other pours are allowed.

## Full backup

Use a consistent SQLite snapshot coordinated with photo writes, never a copy of a live database file alone. The ZIP manifest records schema and application versions, hashes and relative paths for the database and photos. Exclude session secrets. The owner controls destination and retention.

Restore into staging first. Check paths, hashes, supported schema, SQLite integrity and foreign keys, and the photo inventory. The [CLI](../user/CLI_REFERENCE.md#recover-to-a-new-directory) and [library](decisions/0010-backup-zip.md#retained-recovery) can recover to a new directory without replacing an existing collection.

[Replacement](decisions/0010-backup-zip.md#stopped-collection-replacement) via the [CLI](../user/CLI_REFERENCE.md#replace-a-stopped-collection) or library requires a stopped collection and an unused sibling name. Exclusive directory locks protect both copies during verification and atomic exchange. Retain the whole original and attempt rollback if the final sync fails. If exchange is unsupported, recover to a new directory on a supported filesystem and start the server there. Cross-platform qualification remains pending.
