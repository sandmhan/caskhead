# ADR 0009: Filtered owner CSV

Accepted for #8 (F14), library only. No migration, new network surface or change to the [portability columns](../DATA_PORTABILITY.md).

## Selection

Use a single SQLite statement rather than calling the list operation page by page. Reuse its filter and ordering builder, but omit pagination. A concurrent archive cannot shift a later page. Join the optional distillery and aggregate only current tags, ordered by normalized tag, as a JSON array. A cleared set and an absent set both export as `[]`. An archived release does not hide its active bottles. Exporting archived bottles is opt-in; archive state itself is not one of the columns.

SQLx streams rows to the [application](../../../src/application/export.rs), which encodes a record at a time and awaits the destination. Avoid buffering the entire export in Rust. SQLite may still need temporary storage for sorting. Slow readers can prolong a WAL snapshot; use a private local destination and discard partial output on failure or cancellation. No phone access. Future adapters must authorize the owner, bound resource use and warn before raw export.

## Representation

UTF-8 without BOM, commas, CRLF records, header even with no results, CSV quoting and doubled quotes. UUIDs are lowercase and hyphenated. Use two decimal places for percent ABV, integer minor units for money, ISO purchase dates and empty cells for missing data. `notes` means release notes. Custom fields, photos, prior revisions and release attributes outside the stable header require other formats. This is not backup or import.

CSV quoting alone does not prevent spreadsheet formulas. By default prefix text starting with tab, CR or LF, or with `=`, `+`, `-` or `@` after leading whitespace, with a single apostrophe. This is intentionally not reversible. Explicit raw mode preserves the original supported values and must not be opened as a spreadsheet. See [tests](../../../tests/collection.rs).

Use `csv` 1.4.0 and `csv-core` 0.1.13 (MIT option), `ryu` 1.0.23 (Apache-2.0 option) and already locked `tokio-stream` 0.1.19 (MIT). Retain notices. The existing dev-only chrono advisory remains; no new audit warning.
