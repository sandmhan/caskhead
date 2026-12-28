# Offline spirits registry: architecture and qualification plan

Extends the design research in #302 without retargeting that draft. The intended boundary is an interchange **file**, not a shared application database. An independent curator verifies data rights and builds versioned snapshots. Each consumer validates the complete file before lookup; neither needs another app, a network, Python, or catalog credentials to manage purchases. The optional Python report works separately on an explicit export. [Operator guide](../user/LOCAL_CATALOG.md) · [report guide](../user/CATALOG_DISCOVERY.md).

## Decisions and invariants

- A producer or distillery, product family, expression, package and private purchase are different identities. A reference entry describes a candidate expression with optional package. Several rows may have the same GTIN, expression name or family. A shared barcode does not justify merging releases, including when bottle size agrees. A family ID groups rows within one source; it is not a global identity. A snapshot change can also change an entry's ID.
- `CASKHEAD_CATALOG` is operator configuration, not user-controlled HTTP input. Load once off the async request path; validate before exposing any rows. Search only through the existing owner UI route group. `POST /owner/ui/catalog` keeps terms out of URLs; require owner access, origin and CSRF, bound work and recheck the session. Request `{"q":"amber 7","page":1}` uses one-based pages, 128 UTF-8 bytes of text, ten rows per page. Return `version`, `sources`, `entries`, `page`, `total`. Unavailable catalog: 503, not an empty successful search. Never proxy arbitrary URLs or log query data. Source references are inert text.
- The editor displays a preview. Apply only checked fields to the current draft, check for intervening edits, and use the normal review and save path. A search cannot record purchases, map barcodes or convert wishes. No collection migration, new persistence layer, automatic update, remote photo, or synchronization. An installed catalog is not a backup; existing logical export retains accepted text, not the reference database.

## Interchange v1

[Minimal synthetic example](../../tests/owner/synthetic-catalog.json). UTF-8 JSON (32 MiB maximum); no duplicate or unknown fields. Root: `format` = `spirits-registry/v1`, `version`, 1–16 `sources` and 1–40,000 `entries`. IDs and version: 1–128 ASCII letters, digits or `._:-`. Source and entry IDs unique within their respective arrays. Nonblank text without controls, maximum 512 UTF-8 bytes except `url` and `changes` (2048). Sources require `id`, `title`, HTTPS `url`, `license` and `changes`. Each entry requires `source` referencing a source ID, `id` and `family` prefixed with that source and a colon, and `name`.

Optional nullable entry fields: `brand`, `kind`, `distillery`, `batch`, `mash_bill`, `cask`, checksum-valid 14-digit string `gtin14`, integer `age_years` 0–255, `abv_bp` 0–10000, release `year` 1000–9999 and `package_ml` 1–100000. Optional boolean `template` defaults to false. No prices or private records. Reject unrecognized versions rather than interpreting new fields silently. Check generator and both consumers on the same golden file, rejected variants, code collisions, template and missing fields before evolving v1.

## Ten delivery phases and exit checks

| Phase | Deliverable and completion test | Boundary of this candidate |
|---|---|---|
| 1. Audit and contract | Check source software, data and image terms independently; validate sample in both apps. | Contract and synthetic sample. Rights to distribute each real extract need separate confirmation. |
| 2. Generation | Independent offline producer writes deterministic snapshot, attribution and SHA-256; regenerate twice and compare. | External producer, not an app build dependency. |
| 3. Inputs | Import Iowa package rows and GSI expression CSV independently. Reconcile counts, ambiguous keys and omissions against pinned originals. | No data bundled; full Iowa extract qualification remains open. |
| 4. Identity | Keep collisions, distinct batches, templates and missing metadata; never confuse vendor with distillery. | Validate rows, not external truth. Cross-source entity joins need explicit evidence. |
| 5. Ingestion | Test omitted, invalid, oversized and valid files, pagination, auth, revocation and legacy fallback. | Local optional path; no catalog required on startup. |
| 6. Entry | Find by text or retail digits, compare package and batch, choose fields, edit, discard or review normally. | Copy name, brand, type and capacity where present. For non-templates, opt into age, ABV, batch, release year, mash bill and cask individually. New releases only; no distillery link, listing or mapping. |
| 7. Wishlist | Search without owning a bottle, preview edition, opt into provenance notes, set own price and review. | Name-based wishes; no automatic edition binding or new conversion writes. |
| 8. Discovery | Explain possible gaps and similarity from private export; distinguish uncertain evidence, exclude possible owned/wished recommendations. | Local companion report, not an in-app recommendation feed. |
| 9. Updates and exchange | Check trusted digest before replacing a file, restart, revert and verify unchanged private data. Preview exchange, report unsupported fields and duplicates, and test both directions before enabling a collection bridge. | Manual snapshot replacement and selected wish export only. No online updater or bidirectional private import. |
| 10. Regional data | Keep separately licensed, timestamped market observations apart from purchase price. Reject stale or unverified offers; show source and region. | Optional local reference experiments only. No live polling, vendor connections, user tracking or automated purchases. |

## Review gates

Run the locked Rust suite, Clippy and Chromium owner keyboard flow on hosted Linux, JS contract tests and `python3 -B tests/catalog_discover.py` on synthetic records. Confirm no external lookup, no raw uploads, unchanged manual entry and an explicit save boundary. Review mobile-width and desktop screenshots in both themes on the final UI tree and obtain fresh owner approval. Test packaged paths and screen readers separately; green source checks do not qualify distributions. Roll back the feature by unsetting the optional file and restarting; removing the entire code change requires no schema rollback. Publication, background network features, data redistribution and removal of legacy are separate decisions.
