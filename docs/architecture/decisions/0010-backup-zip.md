# ADR 0010: Stored ZIP with a hashed file inventory

Accepted for #8 (F16, N07), writer only.

## Format 1

Use a ZIP with stored entries, not a compressed stream. PNGs are already compressed. This costs more space for SQLite but simplifies bounding reads and avoids runtime codec dependencies. No encryption or authentication: SHA-256 detects damage, not a maliciously replaced manifest. Protect backups like live data.

- First `caskhead.sqlite3` (up to 2 GiB), then every referenced `photos/<32 lowercase hex digits>.png` in ID order, including historical attachments. At most 50,000 photos, each up to 10 MiB. Database and photos together at most 64 GiB. ZIP64 offsets may be needed. These initial implementation limits bound file metadata and restore work; fail rather than omit data.
- Last `manifest.json` (up to 10 MiB): UTF-8 JSON object with integer `format_version` (1), integer `schema_version` (checked migration count), string `app_version` (Cargo package version) and `files` array in payload order. Each element has `path` (exact relative ZIP name), `size` (integer bytes), `sha256` (64 lowercase hex digits). The manifest does not hash itself.
- No directory entries, links, sidecars, logs or unrelated files. Sessions must stay out of the collection database. Do not add persistent secrets without revisiting the snapshot design.

## Publication and recovery

Use the [checked temporary copy](0008-bottle-photos.md), enumerate its photo rows again and verify digests while streaming staged files into a private temporary ZIP beside the destination. Finish and sync before publishing without replacement; sync the directory afterwards. Cancellation while blocking I/O runs may still publish a complete file. On failure preserve earlier backups; see [recovery guidance](../../user/BACKUP_RESTORE.md).

The [tests](../../../tests/bottles.rs) reopen known writer output only. A future restore must independently enforce [archive safety](../NETWORK_SECURITY.md), validate the exact file set, paths, sizes, hashes, database and images in private staging and follow [replacement rules](../DATA_PORTABILITY.md). Never trust an arbitrary ZIP because it has a manifest.

`zip` 9.9.0 (MIT, defaults disabled), `serde` and `serde_json` (MIT option). New transitive packages offer MIT or MIT-0; preserve notices. The existing dev-only `chrono` warning remains.
