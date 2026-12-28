# Offline catalog discovery

Use the optional `tools/catalog_discover.py` companion on your own computer with Python 3.10 or later. It reads a local `spirits-registry/v1` snapshot (up to 32 MiB) and a [Caskhead logical JSON v1 export](CLI_REFERENCE.md#export-the-collection-as-json) (up to 64 MiB). No packages, network, server, or database access are needed. Use trusted regular files, not symlinks. The collection export is private and unencrypted; keep it outside the live data directory and do not share it.

```sh
caskhead export --format json --output cellar.json
python3 tools/catalog_discover.py --catalog catalog.json --collection cellar.json
python3 tools/catalog_discover.py --catalog catalog.json --collection cellar.json \
  --source example --family example:amber --year 2024 --package-ml 750 \
  --kind Bourbon --query amber --sort year
```

The report is JSON on stdout. It shows the snapshot version and source credits, plus evidence derived from your private collection. Keep it private. Use `--source` with the exact, case-sensitive source ID to distinguish sources that share a family ID. `--year` matches the release year (1000–9999) and `--package-ml` matches the package volume (1–100000 mL). Use whole numbers without leading zeros. Missing years or sizes do not match a filter on that field; otherwise they do not exclude a row.

`--family` takes an exact family ID, including its source prefix; `--kind` matches the full type, ignoring case; `--query` matches words against public names, brands, batches, distilleries and IDs. Filters combine and do not change the evidence used for matching or scoring. Sort by `score` (default, high first), `name`, or `year` (newest first, unknown last); ties use normalized name and public ID.

## Read the gaps and recommendations

A family appears only where it has purchase evidence. Each group identifies the family by both `source` and `id`; if two sources use the same family ID, the filter can show both groups but their evidence stays separate. The `anchor` describes the strongest evidence found in the whole family, not how complete it is. Templates do not appear. Rows are distinct public snapshot entries, not deduplicated expressions: multiple sources and package sizes can describe the same release.

- **`barcode_backed`:** One exact stored GTIN mapping agrees with one registry row, including the normalized name, batch and year (if either side supplies a batch or year, both must agree), with no known conflicting age, strength or cask. Package sizes must agree when the registry lists one. Purchase evidence also requires a recorded bottle of the mapping's capacity. This is evidence for a snapshot row, not a verified bottle-level barcode or proof of edition identity.
- **`possible`:** Normalized name (ignoring case and whitespace), possibly with a matching batch, or a barcode without enough corroboration. The owner UI's batch-qualified prefill name (for example, `Sample Amber · Batch 007`) also counts as name evidence, not barcode confirmation. Known batch or year conflicts rule out a name match for a stored release. Draft wishes can only match by name; similar spellings and arbitrary suffixes are not resolved. Collisions and missing batch/year details do not count as barcode-backed. The report includes evidence labels for both purchase and wish matching.
- **`not_matched`:** No match found by these rules in this export. These are potential gaps in a family, not proof that a release is unowned, that a family is incomplete, or that all releases are represented. No match or an empty report can reflect missing, stale or differently named records. Finished and archived purchases and converted wishes are included; the tool doesn't measure what is currently on the shelf.

Recommendations exclude rows with barcode-backed **or possible** purchase or wish matches. Each matching attribute contributes once: family 5, distillery 4, brand 3, type 2, cask 2, mash bill 1. The `reasons` indicate which attributes came from a recorded purchase (`owned`) or a release with at least one tasting at or above `--min-rating` (`high_rated`, default 8.0/10). A high-rated match doubles that contribution. Family similarity counts only with a barcode-backed anchor. Attributes can match different purchases; a shared type alone is only a weak signal. Unknown fields add nothing. This is not a prediction of preference, availability, price or rarity.

## Export just the wishes you select

Use public entry IDs from the report to select unmatched gaps or recommendations. Repeat `--wish` for multiple selections; the same filters still apply. The script refuses the entire request if a selection is unknown, repeated, filtered out, already matched, or if its plain or prefill name conflicts with another non-template entry (even a filtered-out one), a purchased release, or an existing wish.

```sh
python3 tools/catalog_discover.py --catalog catalog.json --collection cellar.json \
  --wish example:amber-8 > wish-suggestions.json
```

This writes a **wishlist-only logical JSON v1 document** to stdout, not the report. Each selected public name becomes a draft with normal priority, a fresh ID and current UTC timestamps. There are no source collection IDs, prices, notes, tasting scores, links, or other private records. The selected names can still reveal your interests if you share the file. Caskhead's [JSON import](CLI_REFERENCE.md#import-a-json-collection) targets a **separate empty collection only**; it does not merge into your cellar. To add a wish to an existing cellar, review and enter it manually. Never redirect output to either input file. Invalid inputs or selections produce no JSON; discard output if the command fails.
