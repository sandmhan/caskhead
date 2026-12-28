# Offline spirits registry: architecture and qualification plan

Extends the design research in #302 without retargeting that draft. The intended boundary is an interchange **file**, not a shared application database. An independent curator verifies data rights and builds versioned snapshots. Each consumer validates the complete file before lookup; neither needs another app, a network, Python, or catalog credentials to manage purchases. The optional Python report works separately on an explicit export. [Operator guide](../user/LOCAL_CATALOG.md) · [report guide](../user/CATALOG_DISCOVERY.md).

## Decisions and invariants

- A producer or distillery, product family, expression, package and private purchase are different identities. A reference entry describes a candidate expression with optional package. Several rows may have the same GTIN, expression name or family. A shared barcode does not justify merging releases, including when bottle size agrees. A family ID groups rows within one source; it is not a global identity. A snapshot change can also change an entry's ID.
- `CASKHEAD_CATALOG` is operator configuration, not user-controlled HTTP input. Load once off the async request path; validate before exposing any rows. Search only through the existing owner UI route group. `POST /owner/ui/catalog` keeps terms out of URLs; require owner access, origin and CSRF, bound work and recheck the session. Request `{"q":"amber 7","page":1}` uses one-based pages, 128 UTF-8 bytes of text, ten rows per page. Return `version`, `sources`, `entries`, `page`, `total`. Unavailable catalog: 503, not an empty successful search. Never proxy arbitrary URLs or log query data. Source references are inert text.
- Optional owner comparison: send one `X-Caskhead-Compare: 1` on that same POST (duplicate or invalid value: 400). The query, order, total, pagination and entry schema are unchanged. Only when requested and available, `comparison` is an array aligned with `entries`, each element exactly three Booleans: `shelf`, `wish`, `conflict`. No private labels, IDs or counts are returned. Missing comparison means unavailable, not a negative match. Plain requests skip the private read.
- One SQLite statement caps bottles plus wishes at 501 **before** filtering. The extra row, invalid projection, read error or one-second timeout disables comparison. Primary-key joins check fulfillment and release labels; only unarchived bottles and unconverted wishes contribute. Compare lowercased, whitespace-collapsed names and explicit batch suffixes, preserving leading zeros. On matching names, incompatible known batches or years flag a conflict instead of a possible match for that pair. Matches accumulate independently, including on ambiguous pages. No GTIN, family, scoring or cross-source inference. Recheck the session before the private read and before returning the result.
- The editor displays a preview. Apply only checked fields to the current draft, check for intervening edits, and use the normal review and save path. A search cannot record purchases, map barcodes or convert wishes. No collection migration, new persistence layer, automatic update, remote photo, or synchronization. An installed catalog is not a backup; existing logical export retains accepted text, not the reference database.

## Interchange v1

[Minimal synthetic example](../../tests/owner/synthetic-catalog.json). UTF-8 JSON (32 MiB maximum); no duplicate or unknown fields. Root: `format` = `spirits-registry/v1`, `version`, 1–16 `sources` and 1–40,000 `entries`. IDs and version: 1–128 ASCII letters, digits or `._:-`. Source and entry IDs unique within their respective arrays. Nonblank text without controls, maximum 512 UTF-8 bytes except `url` and `changes` (2048). Sources require `id`, `title`, HTTPS `url`, `license` and `changes`. Each entry requires `source` referencing a source ID, `id` and `family` prefixed with that source and a colon, and `name`.

Optional nullable entry fields: `brand`, `kind`, `distillery`, `batch`, `mash_bill`, `cask`, checksum-valid 14-digit string `gtin14`, integer `age_years` 0–255, `abv_bp` 0–10000, release `year` 1000–9999 and `package_ml` 1–100000. Optional boolean `template` defaults to false. No prices or private records. Reject unrecognized versions rather than interpreting new fields silently. Check generator and both consumers on the same golden file, rejected variants, code collisions, template and missing fields before evolving v1.

## Evidence for phases 1 through 4

The offline qualification used two complete public extracts. It tested the input bytes, generation and file readers, not the accuracy of individual listings or the owner application. No owner or collection data was used.

- **[Iowa Liquor Products](https://data.iowa.gov/catalog/dataset/1029)** — State of Iowa, Department of Revenue, Alcohol & Tax Operations Division, Alcohol Operations Bureau. The 2026-12-01 report contained **14,124 rows**. The [official download](https://idh-be.iowa.gov/api/v1/datasets/1029/rows.json) returned a ZIP despite the URL suffix. Two downloads had different archive hashes but identical uncompressed JSON. The member digest below pins the report; the monthly URL does not.
- **[Global Spirits Inventory v2026.10](https://github.com/the-remade-agency/global-spirits-inventory/releases/tag/v2026.10)** — Pace, E., The Remade Agency, released 2026-10-04. The [CSV](https://github.com/the-remade-agency/global-spirits-inventory/blob/daa47b79b510ad5b7bb5049379c092e95eb9fc11/data/spirits_inventory.csv) matched the [manifest](https://github.com/the-remade-agency/global-spirits-inventory/blob/daa47b79b510ad5b7bb5049379c092e95eb9fc11/data/manifest.json) at the release commit: **12,889 rows**, 21 columns in the declared order and the expected CSV digest.

| Verified bytes | SHA-256 |
|---|---|
| Iowa uncompressed report | `215f41bb17d355cb70e4d2eeefcfa9d35ec043712ce8578777f6e2b47c1346d8` |
| GSI manifest | `513a66e91f5e217dc897cf3298bbc785c2b198942e376d3bdc623f05b84c41a3` |
| GSI CSV | `8711e4b3c0b4b8762ed4cf9c7afa8f02f09e8004b4412ff12c56c502f8385836` |
| Combined v1 snapshot `2026.12.1-qa` | `2b3cb209ad928507674520fd6a91fee157996432ae3fbace171828d3cf055b94` |

Two runs produced byte-identical snapshots, attribution files and checksums. The snapshot contained **27,013 entries** in **7,228,549 bytes**. Two independent readers loaded all entries and preserved the same 12 distinct IDs for one shared barcode. This confirms collision preservation, not product equivalence or packaged application behavior.

Both reviewed sources identify [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). This is not universal rights clearance for linked images, third-party text or trademarks. Redistribution requires separate review of the exact extracts, credits, license and disclaimer notices, and changes. No snapshot was published or bundled with the application.

## Ten delivery phases and exit checks

| Phase | Deliverable and completion test | Boundary of this candidate |
|---|---|---|
| 1. Audit and contract | Check source software, data and image terms independently; validate sample in both apps. | Contract and synthetic sample. Rights to distribute each real extract need separate confirmation. |
| 2. Generation | Independent offline producer writes deterministic snapshot, attribution and SHA-256; regenerate twice and compare. | External producer, not an app build dependency. |
| 3. Inputs | Import Iowa package rows and GSI expression CSV independently. Reconcile counts, ambiguous keys and omissions against pinned originals. | Both complete pinned extracts passed the [offline checks](#evidence-for-phases-1-through-4). No data bundled. |
| 4. Identity | Keep collisions, distinct batches, templates and missing metadata; never confuse vendor with distillery. | Validate rows, not external truth. Cross-source entity joins need explicit evidence. |
| 5. Ingestion | Test omitted, invalid, oversized and valid files, pagination, auth, revocation and legacy fallback. | Local optional path; no catalog required on startup. |
| 6. Entry | Find by text or retail digits, compare package and batch, choose fields, edit, discard or review normally. | Copy name, brand, type and capacity where present. For non-templates, opt into age, ABV, batch, release year, mash bill and cask individually. New releases only; no distillery link, listing or mapping. |
| 7. Wishlist | Search without owning a bottle, preview edition, opt into provenance notes, set own price and review. | Name-based wishes can include reviewed notes. Conversion of a named or linked wish offers explicit capacity-only copying from non-template packages. The existing conversion confirmation retains the wish target; no automatic edition binding or new write endpoint. |
| 8. Discovery | Explain possible gaps and similarity from private export; distinguish uncertain evidence, exclude possible owned/wished recommendations. | Owner page filter excludes possible matches, conflicts and templates. The companion report remains separate; no in-app ranking or completeness inference. |
| 9. Updates and exchange | Check trusted digest before replacing a file, restart, revert and verify unchanged private data. Preview exchange, report unsupported fields and duplicates, and test both directions before enabling a collection bridge. | Manual snapshot replacement and selected wish export only. No online updater or bidirectional private import. |
| 10. Regional data | Keep separately licensed, timestamped market observations apart from purchase price. Reject stale or unverified offers; show source and region. | Optional local reference experiments only. No live polling, vendor connections, user tracking or automated purchases. |

## Review gates

Run the locked Rust suite, Clippy and Chromium owner keyboard flow on hosted Linux, JS contract tests and `python3 -B tests/catalog_discover.py` on synthetic records. Confirm no external lookup, no raw uploads, unchanged manual entry and an explicit save boundary. Review mobile-width and desktop screenshots in both themes on the final UI tree. Follow [development PR review](AGENT_WORKFLOW.md#development-pr-review) for independent review, owner feedback and protected checks. Test packaged paths and screen readers separately; green source checks do not qualify distributions. Roll back the feature by unsetting the optional file and restarting; removing the entire code change requires no schema rollback. Publication, background network features, data redistribution and removal of legacy are separate decisions.
