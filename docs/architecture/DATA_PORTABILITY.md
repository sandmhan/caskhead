# Portability

## CSV

CSV UTF-8 RFC4180, header row, stable documented columns: bottle_id,release_id,brand,name,type,distillery,country,region,age_years,abv_percent,batch,capacity_ml,remaining_ml,status,purchase_date,cost_minor,currency,location,tags,notes. ISO dates; blank means unknown; tags JSON array. Filtered exports match visible filters, exclude archived unless requested. Spreadsheet-safe export neutralizes formula-leading text (=,+,-,@, tab, CR); offer explicit raw lossless CSV for roundtrip and warn. CSV is not full backup.

### Read-only preview

[`application::preview_csv`](../../src/application/csv_preview.rs) takes raw Caskhead CSV bytes and a collection pool from a trusted owner caller. It accepts the exact, unique header names above in any order, UTF-8 without a BOM, and LF or CRLF record separators. Quoted cells can contain commas, doubled quotes and line breaks. Limits: 64 MiB per file, 128 KiB per encoded record (excluding its separator), and 10,000 data records. Empty optional cells mean unknown; tags use a JSON array of normalized strings (`[]` for none). Preview never strips spreadsheet-protection apostrophes or evaluates formulas.

Bad CSV structure stops preview. Otherwise the report contains a count and at most one fixed diagnostic per rejected data record, in file order. Record numbers count the header as 1 and each multiline record once. Diagnostics do not include submitted values. After field validation, all field-valid rows with a repeated bottle ID or inconsistent fields for the same release ID are flagged. Remaining rows are checked against one SQLite read snapshot: a stored bottle ID (including archived), a retired release ID, or differing CSV fields for a stored release is a conflict. Different bottles may share a matching active release. Fields not represented in CSV are not compared. For new releases, origin names are validated but not resolved to catalog IDs.

The [local CLI](../user/CLI_REFERENCE.md#preview-a-csv-import) uses the same preview. Preview does not save anything, make a duplicate-policy choice, or guarantee a later commit. Arbitrary column mapping, explicit skip/update/create choices, and separately confirmed atomic import remain pending. There is no desktop or phone preview.

## JSON and backup

JSON versioned envelope schema_version, exported_at, entities, stable IDs; validate relationships and reject unsupported versions. Photos included in full backup, not plain CSV/JSON.

Backup: SQLite online backup API or equivalent consistent snapshot (never copy live WAL DB blindly); coordinate photo writes with snapshot; ZIP manifest schema/app versions, hashes, relative paths, database and photos. Restore into staging, validate hashes, paths, integrity_check, foreign_key_check and supported schema; stop concurrent writers, preserve old directory, atomically switch where supported, rollback on failure. Document manual recovery if platform rename limitations. Test interrupted restore, corrupted archive, old schema, missing photo, concurrent write, cross-platform path handling. No backup/session secrets in exports. User controls backup destination and retention.
