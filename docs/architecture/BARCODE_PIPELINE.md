# Barcode and OCR

The Phase 00 [dev-only decoder comparison](decisions/0004-retail-decoder.md) uses [synthetic fixtures](../../fixtures/README.md) only. See the [paired JPEG preview](#paired-jpeg-preview) for the phone form.

The library validates a reported symbology and its original ASCII digits with `Barcode::new`. It checks the length and check digit, expands UPC-E, and keeps the original representation alongside the GTIN-14 key. Eight digits alone do not identify a symbology: `00000116` is valid as both UPC-E and EAN-8, with different keys. A manual caller must ask which format it is, not guess. The offline decoder experiment uses this same validator. The validation-only [`POST /scan`](API_CONTRACTS.md) accepts a typed code and returns its GTIN-14. The phone form uses the separate catalog lookup below.

## Offline grayscale reader (library only)

[`caskhead::retail::decode_luma`](../../src/retail.rs) reads UPC-A, UPC-E, EAN-8 and EAN-13 from already-decoded 8-bit grayscale pixels. The slice must be tightly packed in row-major order and exactly match nonzero dimensions, up to 20 million pixels. The reader samples up to 17 rows and 17 columns in both directions for axis-aligned dark bars on a light background. It looks for light margins of at least seven module widths on either side, fits the runs to a common pitch and checks the guards, digit encodings, parity and `Barcode::new` checksum.

The result retains the decoded symbology and digits, including leading zeros, alongside the GTIN-14 key. Identical bars for UPC-A and zero-prefixed EAN-13 are reported as UPC-A. Malformed input, no valid symbol or different decoded representations among the sampled lines yield `None`, even if the conflicting codes share one lookup key. Agreement does not rule out symbols on unsampled lines. Keep manual entry available.

The reader itself adds no dependencies and does not open image files, accept uploads, enforce a wall-clock deadline, query the catalog or save an entry. [Synthetic tests](../TRACEABILITY.md#offline-grayscale-barcode-reader) do not qualify arbitrary angles, real photos, Android or iOS capture, or the five-second decode requirement.

## Paired PNG decoding API

Only the opt-in phone entry router exposes [`POST /scan/png`](API_CONTRACTS.md#decode-a-paired-png). The native desktop photo and paired PNG routes share one transfer slot and blocking processor. The handler reserves the transfer slot before reading authorized bytes, without holding the session lock during upload or decode. The upload has a 15-second read budget; the native listener independently caps the entire connection at 15 seconds. A blocking worker has its own five-second processing deadline, including waiting to start, PNG validation and the barcode read. A timeout or disconnect does not forcibly stop synchronous work; the worker retains its permit until it exits. Revocation or replacement before the final check discards the result; it cannot recall a response already authorized.

[PNG validation](decisions/0007-photo-validation.md) supplies the encoded size, dimensions, CRC, still-image and complete-file checks. Normalize rows to 8-bit samples, composite alpha over white and collect only a bounded grayscale plane. No re-encoding, file retention, catalog lookup or writes. See [API coverage](../TRACEABILITY.md#paired-png-decoding).

## Paired JPEG preview

The [phone form](../user/USER_GUIDE.md#scan-a-jpeg) uses `capture="environment"` as a browser hint, not a live camera stream. Selection alone sends nothing. **Scan JPEG** requires `image/jpeg` and at most 10 MiB. [Preflight](../../src/web/mobile-jpeg.js) checks single-image framing, 8-bit baseline or progressive coding, at most four components, 64 scans and 20 million pixels. This is not a pixel decoder. [Local conversion](../../src/web/mobile-convert.js) admits one conversion at a time, uses `createImageBitmap` on those same bytes, checks dimensions (allowing an orientation swap) and draws onto a canvas with longest side at most 2048 pixels. Only the resulting PNG of at most 10 MiB goes to the paired decoder, not the original JPEG or its filename. The server still validates the PNG independently.

The page discards stale conversions before upload. An upload already started may reach the server even after cancellation. Both pickers use the same scan and automatic lookup flow, with no automatic save. Unsupported files or browser APIs leave manual entry available. See [preview coverage](../TRACEABILITY.md#paired-jpeg-preview).

## Catalog lookup

[`match_catalog`](../../src/domain/catalog_matches.rs) compares a validated scan with caller-supplied mappings by GTIN-14. It keeps the original scan even if there is no match. Each distinct release ID and positive package volume in mL is one choice. An equivalent code for the same pair adds no choice; two sizes of the same release require a decision. Results are ordered by release ID bytes, then ascending volume. The caller must supply all relevant mappings, not just one page of results. The function neither loads nor writes the catalog.

The [SQLite mapping API](../../src/storage/barcodes.rs) stores a validated barcode only on an explicit save after confirmation. `save_mapping` requires an existing, active release at save time. For an earlier selection, use `save_mapping_at_revision` with the release revision shown to the user. It checks the revision and active status in the same write transaction as the insert, even when the mapping already exists. Repeating the same GTIN-14, release and package size is a no-op; different sizes or releases add choices, not replacements. No release or bottle data changes. Retiring a release hides its mappings without deleting them; restoring it makes them available again.

`lookup` reads only active choices for the scan's key. It returns the original scan alongside `Unknown`, `Single` or `Ambiguous` in the same order as `match_catalog`. `entry_choices` reads the same choices with each release's current name, brand and revision from one query; an empty list means no match. Both return `TooManyChoices` above 256 active choices, never a partial list or a guessed match. Treat that error separately from an unknown code and keep manual entry available. Neither lookup writes data or makes a network request.

The paired entry router exposes `entry_choices` through [POST /scan/choices](API_CONTRACTS.md). The [paired phone form](../user/USER_GUIDE.md#check-a-barcode) prefills one match, requires a decision for multiple choices and keeps manual entry available even if lookup fails. Changing the code discards the selection and restores the manual release fields. The lookup returns no notes or purchase details and cannot change a release, bottle or mapping.

A barcode is an identifier, not product metadata. There is no remote lookup. The paired phone client sends an existing PNG only on **Scan PNG**, or a converted image on **Scan JPEG**. The [bounded decoder](#paired-png-decoding-api) runs on the Caskhead server. The client sends only the decoded format and digits for lookup and checks for the same GTIN-14. Qualify the decoder against real captures before advertising camera support. Known mappings fill the release and package size; multiple matches prompt a choice. Unknown codes keep manual entry available without creating or overwriting catalog data. Multiple physical bottles may share a code.

## Desktop barcode confirmation

The [native owner form](../user/USER_GUIDE.md#save-a-barcode-for-a-release) sends the confirmed format, original digits, package size and selected release revision to [`POST /owner/barcode`](API_CONTRACTS.md). The handler validates the code and uses the schema 6 storage adapter's `save_mapping_at_revision` to check the current active release in the same write transaction as the insert. The stored choice contains the normalized key, release and size, not the original representation.

The private desktop can [check one reviewed mapping](API_CONTRACTS.md#check-a-saved-barcode-mapping) before saving or after an unconfirmed save. `mapping_exists` uses a single read of the exact GTIN-14, release ID and size, including retired releases. A match reports stored state, not the outcome of a particular save. The phone lookup remains active-only. Listing and removal are not part of the desktop flow.

## Confirm a mapped purchase

[`POST /bottles/mapped`](API_CONTRACTS.md) accepts an explicit confirmation for a choice already reviewed by the caller. [`create_mapped_bottle`](../../src/application/bottles.rs) checks the exact normalized key, release and package size plus the active release revision in the same SQLite write transaction as the bottle insert. Equivalent codes can use the same mapping; sharing only the digits, release or package size is not sufficient. An invalidated choice or reused bottle ID does not create a purchase. No release or mapping is created or edited. The phone shows the code, release ID and package size before confirmation. Only **Save bottle** submits the reviewed choice. It never retries a failed purchase as manual entry.

## Offline PNG scan (library only)

[`PhotoProcessor::scan_png`](../../src/media/scan.rs) takes an in-memory still, non-interlaced PNG. It shares the [photo validator's limits](decisions/0007-photo-validation.md), including 10 MiB encoded, 20 million pixels and a width of at most 131,072. It validates the whole PNG before passing an 8-bit grayscale raster to the retail reader. It composites transparency over white for scanning only; photo re-encoding still preserves alpha.

A match contains the format, original digits and GTIN-14. A valid PNG with no readable code or conflicting codes on sampled lines returns `Ok(None)`; invalid or oversized PNGs and busy or timed-out workers return errors instead. The scan shares one worker slot with photo processing on the same processor and its clones. The five-second deadline includes blocking-executor queue time. A synchronous call can outlive cancellation or timeout; it retains the slot until it exits.

The library neither stores the scan image nor looks up or writes catalog data. The [paired PNG route](#paired-png-decoding-api) uses this library for scans from the [phone form](../user/USER_GUIDE.md#check-a-saved-png). Keep typed entry available. See [synthetic coverage and remaining checks](../TRACEABILITY.md#offline-png-scan).

## Label text review

The library's [`suggest_label`](../../src/domain/label_suggestions.rs) takes optional UTF-8 text, not an image. Missing text yields no suggestions; more than 16 KiB returns an error rather than a partial result. Lines starting with `Name:` or `Brand:` supply only that field (up to 512 bytes). Without either marker, the first two plausible text lines are tentative brand and name suggestions; a single line is a name only. Other lines may supply whole years (`12 years`, `8-year-old`), percentages in basis points or package sizes in whole mL (`ml`, `cl`, `l`). Units are ASCII case-insensitive. Use a decimal point, not a comma. Inexact conversions are ignored.

Each proposal includes a byte range in the original text. Keep the original unchanged for review and render it as untrusted text. Show repetitions and conflicts, even if values agree after conversion. A percentage could be a grain proportion rather than ABV. No proposal is a confirmed fact, and the parser never changes a draft or saves a bottle. Manual entry must remain available even on failure.

## Local label OCR (library only)

The opt-in `ocr` Cargo feature exposes [`media::ocr::Tesseract`](../../src/media/ocr.rs). It bundles no OCR engine or models. A library caller must supply trusted absolute paths to the local Tesseract executable and a directory with `eng.traineddata`. Configuration does not probe those paths or download data. A missing executable is reported as unavailable; a nonzero engine exit (including missing language data) fails without showing engine diagnostics.

Pass the `Photo` from `PhotoProcessor::prepare`, not the original upload. The adapter passes only the freshly re-encoded PNG to the executable on stdin, reads stdout concurrently and discards stderr. It launches the executable directly with literal arguments and clears the inherited environment, setting `OMP_THREAD_LIMIT=1`. The exchange has a five-second budget and accepts at most 16 KiB of strict UTF-8 output, never a truncated result. On failure or timeout it kills and reaps the direct child before returning; this is not a sandbox or a process-tree limit. Configure the trusted engine itself, not a wrapper.

Share one adapter by cloning it. While its worker is active, another call returns `Busy` without queuing. Dropping a call leaves the worker and its slot active through cleanup. The result preserves exact text and source-linked proposals; nothing is selected, saved or applied to a draft. See [synthetic checks and open evidence](../TRACEABILITY.md#local-label-ocr-library-only).

## Paired label OCR API

With [explicit native configuration](../user/CLI_REFERENCE.md#enable-the-optional-paired-ocr-api), [`POST /ocr`](API_CONTRACTS.md#read-a-paired-label) prepares the PNG in memory, then passes only the re-encoded image to the local adapter. It holds the shared media transfer slot during upload, preparation and recognition without holding the session lock across those stages. If the caller disconnects, the adapter keeps its own worker slot through subprocess cleanup. The response preserves exact text and all sourced proposals; nothing is saved. See [integration checks](../TRACEABILITY.md#paired-label-ocr).

The paired [manual draft](../user/USER_GUIDE.md#read-a-label-optional) renders text and source excerpts as plain text. Only **Use** copies a proposed name, brand, capacity, age or ABV to the corresponding editable field. ABV proposals are displayed and copied as percentages with two decimal places. Confirmed manual entry converts the decimal digits to integer basis points. A mapped purchase never changes the release. Choosing or reading a file does not look up a barcode, select a release or save. A read never replaces bottle review and confirmation. See [phone checks](../TRACEABILITY.md#phone-label-review).

The Linux desktop also offers local label review in the new-release draft, without a LAN listener. Both flows preview a small, re-encoded PNG from the validated raster and attach it only on explicit opt-in and bottle confirmation. See the [confirmation contract](API_CONTRACTS.md#desktop-label-review-and-thumbnail-confirmation).

## Capture requirements

Never infer missing fields as facts. Barcode/OCR failures leave manual entry available. Strip EXIF from retained images, discard temporary captures unless the user elects to save. The scan API accepts PNG only. For the optional JPEG preview, HEIC sources must be replaced with JPEG or typed digits. Test rotated, blurry, glare, invalid checksum, unknown, ambiguous, oversized and malformed inputs with synthetic/licensed fixtures. Phase 02 must demonstrate real Android and iOS capture or record an explicit blocker.
