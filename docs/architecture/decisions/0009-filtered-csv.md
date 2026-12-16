# ADR 0009: Filtered owner CSV

Accepted for #8 (F14), library and native owner download, with a command-line adapter (F17). No migration or change to the [portability columns](../DATA_PORTABILITY.md).

## Selection

Use a single SQLite statement rather than calling the list operation page by page. Reuse its filter and ordering builder, but omit pagination. A concurrent archive cannot shift a later page. Join the optional distillery and aggregate only current tags, ordered by normalized tag, as a JSON array. A cleared set and an absent set both export as `[]`. An archived release does not hide its active bottles. Exporting archived bottles is opt-in; archive state itself is not one of the columns.

SQLx streams rows to the [application](../../../src/application/export.rs), which encodes a record at a time and awaits the destination. Avoid buffering the entire export in Rust. SQLite may still need temporary storage for sorting. Slow readers can prolong a WAL snapshot; use a private local destination and discard partial output on failure or cancellation. No phone access. Future adapters must authorize the owner, bound resource use and warn before raw export.

## Native download

The [native owner](0011-desktop-owner.md) sends the cookie, CSRF header and the version of the applied filters captured together with the page query. Each successful apply or reset advances the version. Reject unapplied changes in the browser and stale tabs on the server. Recheck the session and version after staging completes, even on failure, before returning bytes or a staging error. A revoked or expired session takes precedence over a changed version and over the staging result. This chooses the current rows at export time, not a frozen copy of the page.

A single transfer slot per router covers staging and the open response stream. Write at most 64 MiB to an anonymous temporary file in the private data directory. This trades local scratch space for bounded server memory, avoids keeping SQLite open during download and lets storage errors or the five-second handler deadline fail before any CSV headers. Closing the file on cancellation or completion discards the snapshot. Use a fixed filename, explicit content length and no-store. The browser checks the complete blob length before requesting a save and releases the object URL after 30 seconds, on replacement or on page exit. A filter edit, an Apply or Clear attempt, or any download attempt (even if blocked before a request) clears the raw opt-in. Downloads are outside app control: logout cannot recall a response already released or remove a saved file.

## Command-line export

The [local command](../../user/CLI_REFERENCE.md#export-bottles-as-csv) relies on OS access to the collection. It opens the current database read-only, uses the shared collection query with the optional current tag and archive flag, and always chooses spreadsheet-safe mode. It starts no server and does not write CSV bytes to stdout.

Stage up to 64 MiB in a private temporary file beside the destination in an existing, trusted folder. As for ZIP backups, resolve the destination folder and check each ancestor against the live directory by device and inode before staging. This detects a second mount of the live directory even when the paths differ. The owner must keep the paths stable and not separately mount a subtree of the collection as an output folder; its visible ancestors need not include the live directory. Sync the complete file, publish without replacing an existing entry, then sync the parent directory. A directory sync error may leave a complete file; unsuccessful staging does not publish partial output. Diagnostics omit paths and collection text.

## Representation

UTF-8 without BOM, commas, CRLF records, header even with no results, CSV quoting and doubled quotes. UUIDs are lowercase and hyphenated. Use two decimal places for percent ABV, integer minor units for money, ISO purchase dates and empty cells for missing data. `notes` means release notes. Custom fields, photos, prior revisions and release attributes outside the stable header require other formats. This is not backup or import.

CSV quoting alone does not prevent spreadsheet formulas. By default prefix text starting with tab, CR or LF, or with `=`, `+`, `-` or `@` after leading whitespace, with a single apostrophe. This is intentionally not reversible. Explicit raw mode preserves the original supported values and must not be opened as a spreadsheet. See [tests](../../../tests/collection.rs).

Use `csv` 1.4.0 and `csv-core` 0.1.13 (MIT option), `ryu` 1.0.23 (Apache-2.0 option) and already locked `tokio-stream` 0.1.19 (MIT). Retain notices. The existing dev-only chrono advisory remains; no new audit warning.
