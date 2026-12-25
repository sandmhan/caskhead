# Normative requirements
MUST implement every ID before v1 unless owner explicitly changes scope. SHOULD indicates preference, not release blocker. Every ID needs test evidence in TRACEABILITY.md.

| ID | Requirement | Acceptance |
|---|---|---|
| F01 | CRUD release catalog and individual bottles; duplicate, archive, restore | Two bottles share release but retain distinct prices and histories; archive reversible |
| F02 | Search, filter, sort, paginate | Combined filters stable; empty results and clear filters work |
| F03 | Bottle photos, tags, custom fields | Valid images persist; invalid files rejected; fields survive export |
| F04 | Track volume, acquisition, status, location | Bounds enforced; sealed/open/finished transitions consistent |
| F05 | Mobile pairing and entry | Phone on LAN can pair, add, revoke; unauthorized writes rejected |
| F06 | Offline UPC/EAN decode and local catalog | Known code prepopulates release; unknown offers manual entry; ambiguous asks user |
| F07 | Optional offline OCR | Suggestions editable; no OCR dependency for normal operation; no silent save |
| F08 | Tasting journal | Multiple dated notes per bottle; rating 0–10; tags, nose, palate, finish |
| F09 | Wishlist | Priority, target price, rarity, dates, notes, manual links; convert to owned |
| F10 | Analytics | Counts, acquisition cost, proof, categories, distilleries, flavor tags and ratings; missing values explicit |
| F11 | Flights | Filter eligible opened bottles; unique selections; blind reveal; no identity leakage in participant response |
| F12 | Infinity bottles | Add and withdraw volume; weighted ABV and composition; ledger replay matches totals |
| F13 | Collectible sets | User-defined slots, link owned bottles, completion count |
| F14 | CSV import/export | Preview, validation, explicit duplicate policy, filtered export, round-trip supported fields |
| F15 | JSON portability | Versioned full logical export/import preserves IDs and relationships |
| F16 | Backup/restore | Consistent database and photos; restore verified before replacement; failure leaves original intact |
| F17 | CLI | List/search/add/stats/wishlist/flight/export/import/backup/restore/serve; JSON output where applicable |
| F18 | Printable catalog | Print CSS; filtered collection; private cost/notes excluded by default |
| N01 | Offline runtime | Network-disabled smoke test; no CDN requests |
| N02 | Packaging: prebuilt OCI browser application first; Docker Compose is standard and rootless Podman is first-class. Retain reproducible Nix development/native delivery and additional native installers. | [Portable OCI acceptance](development/TESTING_STRATEGY.md#portable-oci-acceptance): a clean README-only start from a versioned prebuilt `linux/arm64` or `linux/amd64` image on each engine, including rootless Podman Machine on the recipient Mac, without source compilation, Nix or Rust. Verify authenticated loopback-only access, core collection actions, photos, tastings, persistence after recreation and upgrade, full backup and isolated restore. Record platform/engine-specific outcomes, independent review and green CI. Also verify Nix and Compose fresh install, restart and persistence, and, before tagging, graphical installation and launch without Nix or a terminal from the [native release installers](development/RELEASE_PROCESS.md#before-tagging). |
| N03 | Security | Localhost default; opt-in LAN; pairing, CSRF, upload limits, revocation tested |
| N04 | Accessibility | Keyboard, labels, focus, contrast, responsive layout; WCAG 2.2 AA target |
| N05 | Maintainability | Locked builds, documented interfaces, migrations, tests and ADRs |
| N06 | Performance | On documented reference hardware, 10k bottles: list/search p95 <500ms locally; barcode decode bounded to 5s; report actual results |
| N07 | Data ownership | No secrets or user data in git; explicit data directory; backup independent of app install |
