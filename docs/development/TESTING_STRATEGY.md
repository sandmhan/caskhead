# Testing strategy
Unit: domain invariants, GTIN normalization, money/volume, infinity math, filtering, validation. Integration: temporary real SQLite, migrations from prior fixtures, transactions, concurrency, CRUD, CSV/JSON, backup/restore. HTTP: Axum router tests for auth, CSRF, errors, upload limits and HTMX. Contract: decoder/OCR fixtures, CLI exit codes/JSON, export schemas. E2E: Playwright desktop/mobile viewport, add/edit/search/export, pair/scan, import/restore, flight reveal; no external network. Accessibility: axe plus manual keyboard/screen reader. Packaging: Nix build/run, Compose build/start/health/persist/restart; offline runtime with network denied (loopback allowed). Security: malformed input, traversal, archive bomb, Host/Origin, replay, privilege. Performance: seeded 10k records and timed p95; report machine. Use synthetic fixtures and temp directories; no personal data. Target >=80% domain line coverage as signal, not substitute for behavior; critical invariants require boundary tests. Regression test every bug. CI failures block merge; skipped platform checks documented and manually verified before release.

## F02/N06 collection scale measurement

The [F02 traceability](../TRACEABILITY.md) records deterministic pagination, combined filters, empty results and clearing in collection and owner tests, plus synthetic desktop smoke. Its [10,000-purchase CLI drill](../TRACEABILITY.md#command-line-collection-browsing) checked selected pages and a filtered search, but was not timed. Neither establishes native owner HTTP latency, supported-platform coverage or human accessibility. See the [acceptance dashboard](../ACCEPTANCE.md) for remaining qualification work.

From the repository root on documented hardware, without other benchmark or build workloads, run:

```sh
CASKHEAD_MEASURE_COLLECTION=1 cargo test --locked --test owner scale_timing:: -- --nocapture --test-threads=1
```

Confirm the output includes both `list n=100` and `search n=100`. Without the environment variable the test checks results once without assessing latency. The temporary store contains 10,000 sealed purchases, one per release. Every tenth release has brand Cedar (1,000 matches). The test checks the applied search and 25 ordered names after each request sequence.

The native owner HTTP test measures two operations over authenticated loopback: an unfiltered first-page `GET /owner/collection`, and a `Cedar` search from `POST /owner/filters` through the complete first-page GET response. Both include connection setup and response checks by the HTTP helper, not browser rendering. Seeding, login, clearing filters and checking page contents are outside the timers. After five warmup pairs, the test measures 100 pairs and reports nearest-rank p95 (95th sorted duration for each operation). Both p95s must be strictly below 500 ms. Record failures and invalid runs without discarding slow samples.

Record the revision, exact command, date, OS/version, architecture, CPU, memory, storage/filesystem, Rust/Cargo versions, build profile, isolation and relevant machine load, together with fixture details, sample counts, each p95 and pass/fail. Retain output without credentials or personal data and link the result to the tested revision in traceability. Repeat on the final candidate where applicable. A debug-build observation or a single environment does not establish broader platform qualification. Barcode decode's separate five-second N06 bound, human accessibility, remaining end-to-end and platform checks, and earlier phase gates remain outstanding until separately evidenced.

## Phone qualification

For F05, F06, F07 and N03 physical Android/iOS evidence, use the [phone capture qualification runbook](PHONE_CAPTURE.md). Keep camera, file-selection and simulation results separate; synthetic or emulated tests do not qualify physical capture. Record Pass, Fail or Not run per platform and retain the Phase 02 gate until the required evidence and other security checks are verified.
