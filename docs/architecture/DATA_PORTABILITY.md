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

## JSON and backup

JSON versioned envelope schema_version, exported_at, entities, stable IDs; validate relationships and reject unsupported versions. Photos included in full backup, not plain CSV/JSON.

Backup: SQLite online backup API or equivalent consistent snapshot (never copy live WAL DB blindly); coordinate photo writes with snapshot; ZIP manifest schema/app versions, hashes, relative paths, database and photos. Restore into staging, validate hashes, paths, integrity_check, foreign_key_check and supported schema; stop concurrent writers, preserve old directory, atomically switch where supported, rollback on failure. Document manual recovery if platform rename limitations. Test interrupted restore, corrupted archive, old schema, missing photo, concurrent write, cross-platform path handling. No backup/session secrets in exports. User controls backup destination and retention.
