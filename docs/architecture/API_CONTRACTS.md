# Interface contracts
Server-rendered HTML with HTMX partials; versioned JSON only where needed. GET is read-only. POST create/update/archive actions use CSRF, revision and validation; redirect 303 after normal form submission; HTMX returns fragment with accessible status. 400 malformed, 401 unauthenticated, 403 forbidden, 404 missing, 409 revision conflict, 413 oversized, 422 validation, 429 throttled. Never expose internal errors. Route names below are target contracts; document actual fields and examples in phase implementation.

| Route | Scope |
|---|---|
| GET /, /collection, /bottles/:id | owner; limited mobile collection view |
| GET /bottles/new; POST /bottles/:id/edit, /archive | owner (planned) |
| POST /bottles | Paired phone only on the opt-in entry router. New release with one sealed bottle. |
| POST /bottles/mapped | Paired phone only on the opt-in entry router. Confirm one sealed bottle for a reviewed barcode choice. |
| GET /catalog; POST /catalog/releases | owner; paired creation during entry |
| GET /owner/pair.js | Static script, opt-in native owner router only. No credentials in this asset. |
| POST /owner/pair/challenge; POST /owner/pair/revoke | Authenticated native owner, phone opt-in only. Issue an eight-digit PIN or revoke access. |
| POST /pair/redeem | Anonymous PIN submission on the separate phone router only. |
| GET /mobile; GET /mobile-pair.js | Public PIN page and script on the separate phone router. No collection data or write access. |
| GET /mobile-entry.js; GET /mobile-entry.css; GET /mobile-jpeg.js; GET /mobile-convert.js | Public static assets on `phone_router_with_entry` only. Same Host and target restrictions as the PIN page. |
| POST /scan | Paired phone only on the opt-in entry router. Check a typed retail barcode; no image decoding or catalog lookup. |
| POST /scan/choices | Paired phone only on the opt-in entry router. Check a typed or decoded code and read active local catalog choices for that exact GTIN-14. |
| POST /scan/png | Paired phone only on the opt-in entry router. Decode one raw PNG offline without catalog lookup or storage. |
| POST /ocr | [Paired phone only, explicitly configured native OCR build](#read-a-paired-label). Read-only PNG label suggestions. |
| GET/POST /sets | owner (planned) |
| GET /export.csv, /export.json | owner |
| GET /owner/import | Native loopback owner only. Private CSV file picker and review page. |
| POST /owner/import/preview, /owner/import/commit | [Native owner CSV import](#import-raw-csv). No phone or Compose access. |
| POST /backup, /restore | owner only |
| GET /owner/login, /owner/form.js | Native `serve --owner` only. Public login page and local form script. |
| POST /owner/login | One `token` field (64 lowercase hex digits from private launch file). Success sets HttpOnly cookie, 303 `/owner`. |
| GET /owner | Current owner session only. Collection link and sign-out form with private CSRF value. Unauthenticated account and collection GETs return 401 with static sign-in instructions, never the form. |
| GET /owner/collection, /owner/collection/:page | Native owner session only, otherwise 401. HTML, 25 bottles per page using current session filters (default: unarchived by release name, then bottle ID). Page defaults to 1; use a positive decimal u32 without leading zeroes, e.g. `/owner/collection/2`. Invalid numbers return 400. A valid page beyond the results returns 200 with an empty list. A failed collection read returns 500; exceeding the five-second handler deadline returns 408. All three error pages link back without reflecting the path or storage error. Sign-out during a read invalidates the result (401). Public static assets: `/owner/collection.css`, `/owner/history.js`, `/owner/photo.js`. The [photo dialog](../user/USER_GUIDE.md#bottle-photos) uses the selected card’s bottle ID and revision, not the release identifiers. |
| GET /owner/flights | Native loopback owner session only. HTML setup with fresh UUIDv4 draft and CSRF. Public static script `/owner/flights.js`. No query parameters. |
| POST /owner/flights | Native owner cookie, matching Origin and Host, `application/json`, 16 KiB. Named fields only: `csrf`, `confirm: true`, `draft` (32 lowercase hex UUIDv4), integer `count` (2–24), `search` (empty for any), optional nullable `kind`, `location`, `tag` as for collection filters. Draw once from eligible opened bottles. Empty 201, malformed JSON or fields 400, missing session 401, bad Origin/CSRF 403, duplicate on insert 409, invalid filters/count or insufficient/excess matches 422. Recheck the saved ID on uncertain outcome; never retry automatically. |
| GET /owner/flights/:id | Native owner only. Private HTML showing the saved order with current bottle labels and IDs in a single read snapshot. ID is a 32-hex flight key, not a credential. Before reveal, includes scoring controls, CSRF and revision; static module `/owner/flight-actions.js` is public. |
| POST /owner/flights/change | Same native owner checks as creation, JSON up to 4096 bytes. Require `csrf`, `confirm: true`, `flight` (32 lowercase hex), `revision` (canonical positive i64 decimal string) and `action`. `score` also requires integer `slot` (one-based) and decimal string `rating` (0–10, at most one decimal place). `clear` adds only `slot`. `reveal` takes no extra fields, permanently closing scoring. Empty 204 on success. Malformed shape 400, missing session 401, Origin/CSRF 403, missing draw 404, stale revision or already revealed 409, invalid value 422. Reload to resolve uncertainty; no automatic retries. |
| GET /owner/flights/:id/results | Native owner only. Returns 404 until reveal. Separate display with slot, current release name and score, no controls, IDs, tokens or locations. Reads labels and revealed state in one transaction; rechecks owner after I/O. |
| GET /owner/flights/:id/sheet | Same native owner access, separate host-operated display. Only anonymous numbered slots and optional scores. No bottle labels, IDs, controls or session tokens, even after reveal. Both reads reject queries and bad IDs (400), recheck session after I/O (401 on sign-out), and return 404 for missing draws or 500 on storage failure. No paired phone access. |
| GET /owner/sets, /owner/sets/page/:page | [Native owner only](#manage-collectible-sets). Private list and completion counts. |
| GET /owner/sets/:id, /owner/sets/:id/page/:page | [Native owner only](#manage-collectible-sets). Ordered slots, current labels and paged bottle choices. |
| POST /owner/sets | [Native owner only](#manage-collectible-sets). Create a set, link a purchase or clear a slot. |
| GET /owner/infinity, /owner/infinity/page/:page | [Native owner only](#browse-or-change-an-infinity-bottle). Private paged list of saved blends. |
| GET /owner/infinity/:id, /owner/infinity/:id/:composition/:ledger/:sources | [Native owner only](#browse-or-change-an-infinity-bottle). Private summary, composition, ledger and eligible sources from one snapshot. |
| POST /owner/infinity | [Native owner only](#browse-or-change-an-infinity-bottle). Create an empty blend, add from a reviewed bottle or withdraw from the blend. |
| GET /owner/dashboard | Native loopback owner session only. Read-only HTML from one collection-wide analytics snapshot, without session filters. Requires the owner cookie and matching Host; no query parameters or CSRF header for this navigation. Returns 401 on missing/expired session or sign-out during the read, 500 with a generic error if the snapshot fails, or 408 at the owner request deadline. No partial report. No-store and the owner CSP apply. No phone or Compose route. |
| GET /owner/new | Native owner only. New sealed bottle form with CSRF and two fresh UUIDv4 identifiers. Public static script `/owner/new.js`. |
| POST /owner/new | Native owner only. Confirm a sealed bottle for a new or existing release. JSON as below. Success: 303 `/owner/collection`; existing ID: 409 without replacement. |
| GET /owner/release | Native owner only. Read the selected active release and total purchase count. Static script `/owner/release.js`. |
| POST /owner/release | Native owner only. Confirm shared details for the reviewed revision and count. Success: 303 `/owner/collection`. |
| GET /owner/retirement | Native owner only. Read the selected release’s retirement state and purchase count. Static script `/owner/retirement.js`. |
| POST /owner/retirement | Native owner only. Confirm retirement or restoration of the selected release. Success: 303 `/owner/collection`. |
| GET /owner/metadata | Native owner only. Load tags and typed fields for the selected active purchase. Static script `/owner/metadata.js`. |
| POST /owner/metadata | Native owner only. Replace tags and fields together. Success: 303 `/owner/collection`. |
| GET /owner/acquisition | Native owner only. Load purchase details as JSON for the selected active bottle revision. Public static script `/owner/acquisition.js`. |
| POST /owner/acquisition | Native owner only. Confirm replacement of purchase details for one active bottle. Success: 303 `/owner/collection`. |
| POST /owner/archive | Native owner only. Confirm archiving or restoring one bottle. Success: 303 `/owner/collection`. Public static script `/owner/archive.js`. |
| POST /owner/contents | Native owner only. Confirm a correction to one active bottle. Success: 303 `/owner/collection`. Public static script `/owner/contents.js`. |
| POST /owner/barcode | Native owner only. Confirm a barcode mapping for the reviewed active release and package size. Success: 303 `/owner/collection`. Public static script `/owner/barcode.js`. |
| POST /owner/tastings | Native owner only. Confirm one dated note for the selected bottle. Success: 303 `/owner/collection`. Static script `/owner/tasting.js`. |
| POST /owner/wishlist | [Native owner only](#save-a-wish). Confirm one new private wish. Success: 303 `/owner/collection`. Static script `/owner/wish.js`. |
| POST /owner/wishlist/convert | [Native owner only](#convert-a-wish). Confirm one sealed purchase for a saved wish. Success: 303 `/owner/collection`. Static script `/owner/convert.js`. |
| POST /owner/photo | Native owner only. Attach or replace the selected bottle’s photo with a raw `image/png` body. Success: 303 `/owner/collection`. |
| GET /owner/photo | Native owner only. Current verified `image/png` (200) or no photo (204). Both include `X-Caskhead-Revision`. |
| GET /owner/tastings | [Native owner only](#read-tasting-history). Read one page of private notes for the selected active or archived bottle. Public static script `/owner/tasting-history.js`. |
| GET /owner/wishlist | [Native owner only](#read-wishlist). Read one page of private saved wishes. Public static script `/owner/wishlist.js`. |
| GET /owner/export.csv | Native owner only. Download all matches for the applied filters in collection order, not only the visible page. |
| GET /owner/print/:version | [Native owner only](#print-the-filtered-catalog). Release-only HTML for every match under the checked session filters. Public static stylesheet `/owner/print.css`. |
| POST /owner/filters | Native owner only, private form submitted by `/owner/filters.js` as `application/json`, at most 12 KiB. Replace session filters or clear; 303 `/owner/collection` starts at page one. No inventory writes. |
| POST /owner/backup.zip | Native owner only. Confirm a full unencrypted backup independent of filters. No server destination or restore option. |
| POST /owner/logout | Current owner cookie and one `csrf` field (64 lowercase hex digits); invalidate session, clear cookie, 303 `/owner/login`. |
| GET /healthz | Implemented loopback liveness probe; no session or data required. HTTP 200, `text/plain`, `ok` plus newline, `Cache-Control: no-store`. One Host header matching `127.0.0.1:<port>` or `localhost:<port>` with the actual listening port required (the default HTTP port 80 may be omitted). Not a storage readiness check. |

[Owner pairing controls](decisions/0012-pairing-gate.md) require `web::owner_router_with_pairing`. The native [phone preview](../user/CLI_REFERENCE.md) enables it; `serve --owner` alone does not. On the authenticated `/owner` page, confirm the plaintext risk to generate a PIN, or confirm disconnection to revoke. JavaScript is required. Sign-out clears the display but is not revocation. POST exactly `application/x-www-form-urlencoded`, at most 128 bytes. For challenge send `csrf=<owner csrf>&confirm=pair` and expect 200 with exactly eight ASCII digits as plain text. For revoke send `csrf=<owner csrf>&confirm=revoke` and expect 204 with no body. A successful revoke cancels both a pending PIN and a paired session. Missing or expired session: 401. Invalid Origin, CSRF or confirmation: 403. Timeout: 408. Oversized: 413. Wrong media type: 415. Never retry automatically or assume an interrupted request succeeded.

For the phone PIN page and script, send one matching Host (otherwise 403), no query and no absolute request target (otherwise 400). JavaScript is required. A successful exchange hides the form, but does not save a bottle. Leaving the page discards the CSRF value; ask the owner for a fresh PIN to resume. This is not server-side revocation.

[Phone redemption](decisions/0012-pairing-gate.md) is available only on the separate phone listener, never the owner or Compose listener. Send `POST /pair/redeem` with one matching Host and Origin, exactly one `Content-Type: text/plain`, no Content-Encoding and a body of eight ASCII PIN digits (keep leading zeros, no newline). Use an origin-form request target without a query. On 200 keep the `caskhead_phone` session cookie and use the 64 lowercase hexadecimal characters of the plain-text response as `X-Caskhead-Csrf` on entry writes. Never put either value or the PIN in a URL or log. No automatic retries. Invalid target: 400. Failed Host, Origin or missing peer check: 403. Unsupported media type or encoding: 415. Body exceeds eight bytes or cannot be read: 413. Rejected PIN, including replay and quota denial: 401. These errors return no credentials. Neither phone router exposes challenge, revoke or owner routes. `web::phone_router` has no inventory routes.

Only `web::phone_router_with_entry` adds a bottle form to `/mobile` and accepts `POST /bottles` and `POST /bottles/mapped`. After pairing, enter a new release or select a barcode match, then choose **Review bottle**. Editing does not send the draft. Only **Save bottle** submits the reviewed values. On denial, reload and pair with a fresh PIN. If the page closes or a response is lost during a save, check the desktop before entering the purchase again.

For manual `POST /bottles` entry, use the same target, Host, Origin and encoding rules as redemption, with the phone cookie, `X-Caskhead-Csrf` and exactly one `Content-Type: application/json`. Send one object up to 12 KiB, with each required field exactly once and each optional field at most once. No other fields:

- `draft`: two fresh UUIDv4s (release then bottle), concatenated as 64 lowercase hex digits without hyphens. Keep the same IDs for the same purchase.
- `confirm`: `true` after review. `capacity_ml`: integer 1–4294967295.
- `name`, `brand`, `location`: single-line nonblank strings, up to 512 UTF-8 bytes each, no NUL. Use the empty string for absent brand or location.
- Optional `age_years`: JSON integer from 0 to 65535. Optional `abv_bp`: JSON integer from 0 to 10000 in hundredths of an ABV percent (e.g. `4625` for 46.25% ABV). Omit either field or send `null` for unknown. Zero is stored as zero, not unknown. These values belong to the new release, not the bottle. Do not use quoted numbers, decimal points or exponent notation.
- Optional `purchase_date`: a real Gregorian calendar date as an exact `YYYY-MM-DD` string (years `0001`–`9999`), stored on the bottle, not the release. Omit it or send `null` for unknown. A non-string other than `null` or a duplicate field returns 400; an invalid string (including `""`) returns 422.
- Optional `cost_minor` and `currency`: the same [purchase price pair](#paired-purchase-price) as for a mapped bottle.

Empty responses: 201 created, 400 malformed object or target, 403 request or credentials denied, 409 ID conflict (including replay), 413 oversized or unreadable, 415 unsupported media type or encoding, 422 invalid field value or `confirm: false`. Missing required fields, duplicate fields and nonnumeric, non-null age or ABV values are malformed (400). Parsed age or ABV numbers outside their ranges or written with a decimal point or exponent return 422. If the outcome is uncertain, check the desktop collection before creating another draft. Do not retry automatically.

For `POST /bottles/mapped`, use the same target, peer, Host, Origin, phone cookie, `X-Caskhead-Csrf`, JSON media type and encoding rules as for `POST /bottles`. The router reads at most 12 KiB, then checks phone credentials and CSRF before parsing. Send one object with the following fields, each at most once. Only the purchase date and price fields may be omitted:

- `draft`: one fresh bottle UUIDv4 as 32 lowercase hex digits without hyphens. Keep it for the same purchase.
- `confirm`: `true` only after reviewing the selected release and package size.
- `release`: selected release ID as 32 lowercase hex digits without hyphens. `revision`: reviewed positive i64 revision as a decimal **string** without leading zeros.
- `format`: `UPC_A`, `UPC_E`, `EAN_8` or `EAN_13`. `digits`: original ASCII digits with leading zeros. `package_ml`: reviewed package size as a JSON integer from 1 to 4294967295.
- `location`: send `""` for unknown, otherwise a nonblank single-line string of at most 512 UTF-8 bytes with no NUL.
- Optional `purchase_date`: same format, unknown values and rejection rules as manual entry. The date is stored on the new bottle only.
- Optional `cost_minor` and `currency`: see [purchase price](#paired-purchase-price).

The server checks the exact `(GTIN-14, release, package size)` mapping and active release revision in the transaction that adds the full sealed bottle. It does not create or change a release or mapping, or return any catalog data. It does not accept `age_years` or `abv_bp`. Empty no-store responses: 201 created, 400 invalid target or malformed shape (including duplicate, missing, extra or mistyped fields), 403 denied, 409 missing mapping or release, changed or retired release, or reused bottle ID, 413 oversized or unreadable, 415 unsupported media type or encoding, 422 invalid fields or unconfirmed draft, 500 storage or internal failure. After an uncertain outcome, check desktop before entering the purchase again; never retry automatically.

### Paired purchase price

Both purchase endpoints accept two optional JSON strings, for example `"cost_minor":"1250","currency":"USD"` for USD 12.50. Use canonical ASCII decimal digits for `cost_minor`: `"0"` or a positive integer without leading zeros, up to `"9223372036854775807"`. Use a [supported uppercase ISO 4217 code](DATA_MODEL.md) for `currency`. A known price requires both strings. For unknown price, omit both or use `null` in place of omission; `"0"` with a currency is a known price. JSON numbers or other non-string, non-null types and duplicate fields return 400. An incomplete pair, empty strings, or invalid values return 422.

The price is stored on the new bottle without currency conversion. Neither endpoint returns price data. The phone sends the pair only on **Save bottle**, over unencrypted HTTP. Leave it unknown and use [desktop purchase details](../user/USER_GUIDE.md#purchase-details) to avoid sending the price over the LAN.

### Check a paired barcode

For `POST /scan`, use the same request-target, peer, Host, Origin, phone cookie, `X-Caskhead-Csrf`, JSON media type and encoding rules as for `POST /bottles`. Send one object up to 256 bytes with exactly two string fields, e.g. `{"format":"EAN_8","digits":"00000116"}`. Choose exactly `UPC_A`, `UPC_E`, `EAN_8` or `EAN_13`. Include all original ASCII digits, including any leading zeros. Success is 200, `text/plain; charset=utf-8`, exactly 14 digits with no newline (here `00000000000116`). This does not read or change the collection. Handler responses use `Cache-Control: no-store`.

Empty errors: 400 for an invalid target or malformed object (including missing, duplicate, extra or mistyped fields), 403 for denied request or credentials, 413 for an oversized or unreadable body, 415 for unsupported media type or encoding, 422 for an invalid format, digit string or checksum. Validation occurs after phone authorization. No automatic retry.

`POST /scan/choices` accepts the same request as `/scan`, with the same authorization and validation errors. A successful lookup returns `200 application/json`, with `Cache-Control: no-store`. For example:

```json
{"gtin14":"00000000000116","choices":[{"release":"00000000000000000000000000000001","revision":"1","name":"Sample Rye","brand":null,"package_ml":750}]}
```

The `gtin14` is a 14-digit string; no match is `choices: []`. Each item is one active release and package size, ordered by release ID bytes then ascending `package_ml` (positive u32). `release` is 32 lowercase hex digits and `revision` is a positive decimal i64 string, not a JSON number. `name` and `brand` are catalog text; `brand` is `null` if absent. The same snapshot supplies the choices, labels and revisions. An empty 409 means more than 256 active choices (no partial result); an empty 500 means a lookup or response failure. Neither is an unknown code. The route never selects a choice, writes inventory or saves a mapping. The phone form prefills a single match. When several choices exist, the user must select one or explicitly choose manual entry.

### Decode a paired PNG

`POST /scan/png` requires the same target, peer, Host, Origin, phone cookie and `X-Caskhead-Csrf` as `/scan`. Send exactly `Content-Type: image/png` with no Content-Encoding, filenames or multipart wrapper. Send a still, non-interlaced PNG up to 10 MiB, 20 million pixels and 131,072 pixels wide. The server counts streamed bytes even without Content-Length. The route checks pairing before reading the body, again before processing it and again before forming a decode response.

Success is `200 application/json`, for example `{"format":"UPC_E","digits":"01234505","gtin14":"00012000003455"}`. The format and digits are the decoded representation; retain leading zeros. The reader reports the bars shared by UPC-A and zero-prefixed EAN-13 as UPC-A. A valid raster without a consistent detected code returns empty 204. No image or catalog data is returned; nothing is saved or looked up. To look up a decoded code separately, send only its `format` and `digits` to `/scan/choices` and review before saving any purchase.

Empty protected responses: 400 invalid target, length or unreadable body; 403 denied; 408 body or processing deadline; 413 encoded or raster limit; 415 unsupported media type or encoding; 422 invalid or unsupported PNG; 429 busy; 500 internal failure. `Cache-Control: no-store` applies. Desktop photo transfers and phone scans share one slot in the native server. The native listener can close the socket at its overall deadline before sending a timeout response. Do not retry automatically.

File selection alone does not call this API. On **Scan PNG**, the phone checks the first eight bytes for the PNG signature. An unreadable, short or mismatched signature stops the upload. Otherwise the phone sends the original file, including any metadata, and the server still validates the full PNG. On **Scan JPEG**, the phone sends only the PNG from [local conversion](BARCODE_PIPELINE.md#paired-jpeg-preview); the API does not accept JPEG. On 200 the phone sends decoded format and digits separately to `/scan/choices`, accepting choices only if the GTIN-14 agrees. Neither request saves a bottle.

### Read a paired label

`POST /ocr` is available only on the configured phone router ([native CLI opt-in](../user/CLI_REFERENCE.md#enable-the-optional-paired-ocr-api)). It uses the same target, peer, Host, Origin, phone cookie, CSRF, media type and upload limits as [`POST /scan/png`](#decode-a-paired-png). The transfer shares admission with phone PNG scans and, in the native server, desktop photo transfers. The service checks pairing before reading the body and again after upload, PNG preparation and recognition before using or returning results, including errors. The submitted PNG crosses the trusted LAN over plaintext HTTP. Only the server's re-encoded PNG goes to the trusted local engine. Neither the image nor the result is saved.

Success is `200 application/json` with the exact UTF-8 engine `text` and four arrays of `{ "value": ..., "source": "..." }`: `names` (strings), `age_years` (whole years), `abv` (integer basis points, e.g. `4625` for 46.25%) and `volume_ml` (whole mL). `source` is the exact substring from `text`. Absent fields have empty arrays; repeated or conflicting candidates stay separate and in source order within each field. Treat all text as untrusted and all readings as tentative. The endpoint does not select a value, modify a draft or write to the collection.

The handler uses the same empty, protected errors as `/scan/png` and adds 503 for unavailable, failed or invalid engine output. A stopped or replaced pairing returns 403 if it wins before the last authorization check. The native listener can close the connection at its overall deadline. Do not retry automatically. Without OCR opt-in there is no route or reader control. Only the configured entry router marks the inert form template with `data-label-reader`. The paired page submits one PNG on **Read label**, never on file selection. For a selected PNG, the phone checks the eight-byte PNG signature first, then sends the original file including any metadata. An unreadable or mismatched signature stops the upload; this is not full image validation. For a selected JPEG, it sends only the PNG produced by the [same local conversion as barcode scanning](BARCODE_PIPELINE.md#paired-jpeg-preview), without the original JPEG or its filename. Failed or superseded conversions do not upload. The endpoint still rejects `image/jpeg` (415) and JPEG bytes submitted as `image/png` (422). See [editable review](../user/USER_GUIDE.md#read-a-label-optional).

[Native owner routes](decisions/0011-desktop-owner.md) reject queries, noncanonical Hosts and missing or mismatched POST Origin. Login/logout POST exactly `application/x-www-form-urlencoded`, e.g. `token=<code>`, at most 128 bytes. Do not send secrets in URLs.

[Full backup](decisions/0010-backup-zip.md#desktop-download): POST exactly `application/x-www-form-urlencoded` with `csrf=<64 lowercase hex digits>&confirm=full`, at most 128 bytes. Success: 200 `application/zip`, attachment `caskhead.zip` with Content-Length. Invalid session: 401. Invalid Origin, CSRF or confirmation: 403. Timeout: 408. Request too large or backup limit exceeded: 413. Wrong media type: 415. Concurrent CSV or ZIP: 429. Staging or verification failure: 500. Never use partial bytes.

[Filtered CSV](decisions/0009-filtered-csv.md): send `X-Caskhead-Csrf` and `X-Caskhead-Filters` (exact decimal `data-filter-version` from the collection’s export fieldset). Omit `X-Caskhead-Csv` for spreadsheet protection. Only after the raw warning and opt-in, send `X-Caskhead-Csv: raw-confirmed`. Success: 200 with `Content-Type: text/csv; charset=utf-8`, `Content-Length` in bytes and `Content-Disposition: attachment; filename="caskhead.csv"` (or `attachment; filename="caskhead-raw.csv"` for an explicitly raw request). The desktop client checks the exact type and mode-specific disposition before reading the body, then checks the blob length before saving. Missing or duplicate filter header or invalid mode: 400. Invalid session: 401. Invalid CSRF: 403. Changed filters: 409. Staging timeout: 408. Over 64 MiB: 413. Concurrent export: 429. Do not use partial downloads.

The entry form sends `application/json` up to 12 KiB. One object: `csrf` (current token), `draft` (64 hex digits from the form: release then bottle UUID without separators), `confirm: true`, `name`, `brand`, `location` (single-line strings up to 512 UTF-8 bytes each; only brand and location may be empty), `capacity_ml` (positive u32). Unexpected, missing, duplicate or mistyped fields return 400. Unconfirmed or invalid entries return 422. [Review and recovery](../user/USER_GUIDE.md#add-a-sealed-bottle). Never retry automatically.

For an existing release, the collection supplies a separate draft. Send the same common fields (`csrf`, `confirm`, `capacity_ml`, `location`), but `draft` is just the new bottle UUID (32 hex digits). Replace `name` and `brand` with `release` (32 hex digits from the card) and `revision` (positive decimal i64 string, no leading zeros). The two shapes cannot be mixed. Missing release: 404. Changed or archived release, or replayed bottle ID: 409. No release is created or edited.

Both `POST /owner/new` shapes accept optional fields for the new bottle only:

- `purchase_date`: a real Gregorian `YYYY-MM-DD` string, years `0001`–`9999`. Omit it or send `null` if unknown.
- `cost_minor` and `currency`: send both as strings or leave both unknown (omit or send `null` for each). The cost is a canonical nonnegative decimal i64 in minor units, with no sign or leading zeros. `"0"` is a known cost and still requires a supported uppercase [ISO 4217 currency](DATA_MODEL.md).

Duplicate fields or non-string, non-null values return 400. Invalid strings (including `""`) or a price with only one part return 422 without saving. The entry forms do not prefill purchase details from another bottle, and the save response does not return them.

For [retirement and restoration](../user/USER_GUIDE.md#retire-or-restore-a-release), GET with the same headers as shared edits. Success: 200 `application/json` with only `retired` (boolean) and `purchases` (decimal string including archived bottles). POST `application/json` up to 1 KiB, exactly `csrf`, `confirm: true`, `release` (32 hex digits), `revision` and `purchases` (positive decimal i64 strings without leading zeros) and `action` (`"retire"` or `"restore"`). Bad shape: 400. Invalid, unconfirmed or restoring an active release: 422. Missing: 404. Changed revision or count, or already retired on retire: 409. No automatic retry.

For [shared edits](../user/USER_GUIDE.md#edit-a-shared-release), GET with `X-Caskhead-Csrf`, `X-Caskhead-Release` (32 hex digits) and `X-Caskhead-Revision` (positive decimal i64). Success: 200 `application/json` object of strings: `purchases` (all bottles including archived), `name` (required), `brand`, `kind`, `batch`, `mash_bill`, `cask`, `notes`, `age_years` (0–65535), `release_year` (1–9999) and `abv_bp` (0–10000; `"4525"` means 45.25%). Optional values use `""` for unknown. Numbers use decimal digits without leading zeros. POST `application/json` up to 120 KiB with all those fields plus `csrf`, `confirm: true`, `release` and `revision` from the selection. No distillery field. Bad shape: 400. Invalid or unconfirmed: 422. Missing release: 404. Retired release, stale revision or changed total: 409. Check before retrying.

For [tags and fields](../user/USER_GUIDE.md#tags-and-custom-fields), GET with the three photo upload headers. Success: 200 `application/json`, e.g. `{"tags":["gift"],"fields":[["Batch","text","001"],["Signed","flag","false"]]}`. Each field is a triple of strings: name, type and value. Types are `text`, `integer` (canonical signed decimal i64 string) or `flag` (`"true"` or `"false"`). [Limits and normalization](../../src/domain/metadata.rs) apply. POST `application/json` up to 224 KiB with both arrays and exactly `csrf`, `confirm: true`, `bottle` and `revision` as for contents below. Empty arrays clear their respective lists. Missing or malformed fields: 400. Invalid values or unconfirmed edit: 422. Both requests return 404 for a missing bottle and 409 for a stale revision or archived bottle. Reload and check before any retry.

To load [purchase details](../user/USER_GUIDE.md#purchase-details), GET with the same three headers as a photo upload below, including the selected revision. Success: 200 `application/json` with four strings: `purchase_date` (YYYY-MM-DD), `cost_minor` (nonnegative decimal i64 without leading zeros), `currency` (supported uppercase ISO 4217 code) and `location` (up to 512 UTF-8 bytes). Empty strings mean unknown. Cost and currency are either both empty or both present. `"0"` is a known cost.

To save, POST `application/json` up to 4096 bytes. Send all four strings plus `csrf`, `confirm: true`, `bottle` and `revision` as for contents below. An omitted field is not a deletion. Malformed shape: 400. Invalid values or unconfirmed edit: 422. Both requests return 404 for a missing bottle and 409 for a stale revision or archived bottle. After a lost response, reload the collection and check the purchase instead of automatically retrying.

To [archive or restore a bottle](../user/USER_GUIDE.md#archive-and-restore-bottles), send `application/json` up to 1024 bytes. One object with exactly `csrf` (current token), `confirm: true`, `bottle` (32 hex digits), `revision` (current positive decimal i64 string without leading zeros) and `action` (string `archive` or `restore`). Malformed shape or unknown action: 400. Missing bottle: 404. Stale revision or archiving an archived bottle: 409. False confirmation, invalid identifier or revision, or restoring an active bottle: 422. Check the current state after a timeout; never retry automatically.

To [save a release barcode](../user/USER_GUIDE.md#save-a-barcode-for-a-release), send `application/json` up to 1024 bytes with the current owner cookie and matching Origin. Send one object with exactly `csrf` (current owner token), `confirm: true`, `release` (32 hex digits), `revision` (positive decimal i64 string without leading zeros), `format` (`UPC_A`, `UPC_E`, `EAN_8` or `EAN_13`), `digits` (the original ASCII digit string, including leading zeros) and `package_ml` (JSON integer, 1–4294967295). No query parameters or phone credentials. Wrong shape, including duplicate, missing, extra or mistyped fields: 400. Invalid session: 401. Wrong Origin or CSRF: 403. Missing, retired or stale release: 409. Oversized: 413. Wrong media type: 415. Unconfirmed, invalid barcode or other invalid field value: 422.

At the reviewed active revision, an already saved `(GTIN-14, release, package size)` returns the same 303 without adding another row. Different choices are not overwritten. This route neither edits release or bottle records nor performs a lookup. `Cache-Control: no-store` applies. An interrupted request may still commit; never retry automatically.

For a [contents correction](../user/USER_GUIDE.md#bottle-contents), send `application/json` up to 1024 bytes. One object with exactly `csrf` (current token), `confirm: true`, `bottle` (32 hex digits), `revision` (current bottle revision as a positive decimal i64 string without leading zeros), `capacity_ml` and `remaining_ml` (u32), `status` (`sealed`, `opened` or `finished`). Malformed shape: 400. Unconfirmed or invalid values, including inconsistent volumes: 422. Missing bottle: 404. Archived bottle or stale revision: 409. A lost response or timeout does not establish rollback. Check the collection before making another change.

To [add a tasting](../user/USER_GUIDE.md#add-a-tasting), POST `application/json` up to 400 KiB with the owner cookie and matching Origin. Send one object with `csrf`, `confirm: true`, `draft` (the card’s tasting UUIDv4 as 32 hex digits), `bottle` (the card’s bottle ID as 32 hex digits), `revision` (positive decimal i64 string without leading zeros), `date` (Gregorian `YYYY-MM-DD`, years `0001`–`9999`) and `tags` (array, up to 32 nonblank NUL-free strings of up to 64 UTF-8 bytes each; `[]` for none). Tags are trimmed, ASCII-lowercased and deduplicated independently of bottle tags. Optional `rating` is an unsigned decimal string from `0` to `10` with at most one fractional digit; zero is not unknown. Optional `nose`, `palate`, `finish` and `notes` are nonblank NUL-free strings of up to 16 KiB each. Omit optional fields or send `null` for unknown.

Malformed shape, including duplicate, extra or mistyped fields: 400. Missing owner session: 401. Wrong Origin or CSRF: 403. Missing bottle: 404. Stale revision, archived bottle or reused draft ID: 409. Oversized: 413. Wrong media type: 415. Invalid or unconfirmed: 422. A success writes only the tasting and its tags, not a bottle revision. Notes may share a bottle and date but must have different draft IDs. Responses do not return submitted observations. Save is not available to phone sessions. An interrupted save may still commit; never retry automatically.

To check a photo, GET with one `X-Caskhead-Csrf` and one `X-Caskhead-Bottle` as below. No query string, filename or revision selector. The response revision is the bottle revision observed for this read, not necessarily when the photo was uploaded. A missing bottle returns 404; a missing or damaged referenced file returns 500, never 204 or an older photo. A read or upload competing with another photo transfer returns 429. Treat the returned revision as a decimal string, not a JavaScript number.

To upload a photo, send one each of `X-Caskhead-Csrf` (current form token), `X-Caskhead-Bottle` (32 hex digits, no separators) and `X-Caskhead-Revision` (current positive decimal i64, no leading zeros). Example target: bottle `4216a803f80e46b18b70f45356a22103`, revision `1`. No multipart, filename or Content-Encoding. Missing or repeated target headers: 400. Missing bottle: 404. Stale or archived: 409. [Raster limits](decisions/0007-photo-validation.md) or body over 10 MiB: 413. Wrong media type or encoding: 415. Invalid PNG, ID or revision: 422. Busy: 429. A timeout or lost response does not establish rollback; verify the current revision and photo before retrying.

### Save a wish

`POST /owner/wishlist` accepts one `application/json` object up to 320 KiB with the native owner cookie and matching Host and Origin. No query, extra fields or duplicate fields. The collection page supplies the inert form and one UUIDv4 per action. Send:

- `csrf`: the current owner token; `confirm`: `true` after review; `draft`: the action’s UUIDv4 as 32 lowercase hex digits without hyphens; `priority`: `low`, `normal` or `high`.
- Exactly one target: `name` (nonblank NUL-free text up to 512 UTF-8 bytes), or `release` (32 lowercase hex digits) **and** `revision` (the card’s positive decimal i64 as a string without leading zeros). Leave the fields for the other target absent or `null`.
- `target_minor` and `currency`: both absent or `null` for unknown, or both strings as in the [purchase price contract](#paired-purchase-price). Zero is known; no currency conversion.
- Optional `rarity` and `notes`: nonblank NUL-free text up to 512 and 16,384 UTF-8 bytes respectively. Optional `date`: Gregorian `YYYY-MM-DD`, years `0001`–`9999`. Omit these fields or send `null` for unknown.
- `links`: required array of up to 16 inert text references, or `[]` for none. Each is at most 2048 UTF-8 bytes with a lowercase `http://` or `https://` prefix and a nonempty authority, no whitespace or control characters, and no `@` or backslash in the authority. No fetching, normalization, sorting or deduplication.

Success redirects to `/owner/collection` with 303, without returning the wish. A catalog target must still be active at the reviewed release revision in the same transaction that saves the wish. This write never creates or edits a release or bottle. Invalid request URI or JSON shape: 400. Missing or expired owner session: 401. Invalid Origin or CSRF: 403. Missing catalog release: 404. Stale or retired release, or a reused draft ID: 409. Oversized body: 413. Wrong media type: 415. Invalid values, ambiguous wish target or unconfirmed draft: 422. Responses are no-store. There is no phone route. If the response is lost, keep the draft ID and [check the wishlist](#read-wishlist). Do not resubmit.

### Convert a wish

`POST /owner/wishlist/convert` accepts one `application/json` object up to 8 KiB with the native owner cookie, matching Host and Origin, and no query. Send the current `csrf`, `confirm: true` only after review, and `wish` (32 lowercase hex digits). Supply exactly one target shape:

- Catalog wish: `release` (its saved release ID as 32 lowercase hex digits), `revision` (the reviewed positive decimal i64 **string** without leading zeros), and `draft` (one fresh bottle UUIDv4 as 32 lowercase hex digits, without hyphens).
- Draft-name wish: `release: null`, `revision: null`, and `draft` (two fresh UUIDv4s, release then bottle, concatenated as 64 lowercase hex digits, without hyphens). The server uses the saved name exactly as entered.

Send `capacity_ml` as a positive u32 JSON integer and `location` as `""` for unknown or nonblank single-line text up to 512 UTF-8 bytes without NUL. Optional `purchase_date`, `cost_minor` and `currency` follow the desktop purchase fields above. These are actual purchase details; the server does not copy any wish fields into the purchase. The bottle starts sealed and full. The bottle and its one-time conversion link commit together; the wish remains unchanged. No wish or purchase data is returned. Responses are no-store.

Malformed URI or JSON shape, including extra, repeated, missing required or mistyped fields: 400. Missing or expired owner session: 401. Invalid Origin or CSRF: 403. Unknown wish or missing release: 404. Wrong target, retired or changed release, reused ID or already converted wish: 409. Timeout: 408. Oversized: 413. Wrong media type: 415. Invalid values or false confirmation: 422. Internal failure: 500. No phone or Compose route. A timeout or lost response does not establish rollback; keep the wish ID and check the conversion link before trying again. Never retry automatically.

The collection supplies an inert conversion form and a static module. The editor opens on `caskhead:convert-wish` on `window`, with `detail` containing `id`, `name`, `brand`, `release`, `revision`, `retired` and `bottle` from a selected wishlist row. A draft name has null brand, release and revision; only rows with `retired: false` and `bottle: null` are eligible. The [wishlist](#read-wishlist) dispatches this event only when the owner selects **Convert wish to a sealed bottle**. The event does not include the wish’s target price, notes or references.

### Read tasting history

`GET /owner/tastings` requires the native owner cookie and one each of `X-Caskhead-Csrf`, `X-Caskhead-Bottle` and `X-Caskhead-Revision` as for photo upload. Omit `X-Caskhead-Before` for the newest page. For older notes, send it exactly once with the last displayed tasting ID (32 hex digits, no separators). No body or query is needed. The current bottle revision, cursor and notes are checked in one snapshot. Archived bottles are readable at their current revision.

Success is `200 application/json` with `Cache-Control: no-store`. Each page has up to ten `notes`, ordered by descending tasting date, then descending ID bytes. `more` is `true` only if an older note exists in that snapshot. The cursor is exclusive and must belong to the selected bottle. Each request reads a fresh snapshot; a newly added tasting may not appear during an older-page traversal. Start again from the first page to check for recent additions.

```json
{"notes":[{"id":"00000000000000000000000000000001","date":"2024-02-29","rating":"0.0","nose":"Oak","palate":null,"finish":null,"notes":null,"tags":["oak"]}],"more":false}
```

An unrated note has `rating: null`; ratings are strings with one decimal place. Absent observations are `null` and no tags is `[]`. A bottle with no matching notes returns `{"notes":[],"more":false}`. Missing or duplicate selector headers or an invalid request target: 400 (the cursor header is optional). Missing or expired owner session, including sign-out while the read is pending: 401. Missing or invalid CSRF: 403. Missing bottle or unknown/foreign cursor: 404. Stale bottle revision: 409. Invalid ID or revision spelling: 422. Timeout: 408. Storage failure: 500. Errors do not return notes or reflect selectors. No phone or Compose route.

### Read wishlist

`GET /owner/wishlist` requires the native owner cookie and one `X-Caskhead-Csrf` header. Send no body or query. Omit `X-Caskhead-Before` for the newest page. To continue, send it once with the last displayed wish ID (32 hex digits, no separators). The cursor is exclusive. Collection filters do not apply.

Success is `200 application/json` with `Cache-Control: no-store`. Each page contains up to ten `wishes` ordered by descending save timestamp, then descending ID bytes. `more` is true only if there is an older entry in that request’s snapshot. A known cursor with no older entries, or an empty wishlist, returns `{"wishes":[],"more":false}`. Each request reads a fresh snapshot; restart at the newest page to check for new saves.

```json
{"wishes":[{"id":"00000000000000000000000000000001","name":"Sample rye","release":null,"brand":null,"revision":null,"retired":false,"bottle":null,"priority":"high","target_minor":"0","currency":"JPY","rarity":null,"date":"2024-02-29","notes":null,"links":["https://example.test/sample"]}],"more":false}
```

A catalog wish returns the release ID and the current name, optional brand, positive `revision` as a decimal string, and `retired` state. A draft name has `release`, `brand` and `revision` set to `null` and `retired: false`. `bottle` is the converted bottle ID even if archived, or `null` if not converted. Returned IDs are lowercase hex. `priority` is `low`, `normal` or `high`. A known target price returns `target_minor` as a decimal string (including `"0"`) and a currency code. Unknown price has both fields `null`. Missing rarity, date and notes are `null`. `links` is an ordered array of inert references, preserving duplicates.

Invalid request target or duplicate/malformed cursor header: 400. Missing or expired owner session, including logout while the read is pending: 401. Missing, duplicate or invalid CSRF: 403. Unknown cursor: 404. Invalid cursor ID text: 422. Timeout: 408. Storage or stored data error: 500. Errors do not return wish details or reflect submitted headers. There is no phone or Compose route. [Conversion](#convert-a-wish) requires a separate confirmed POST.

### Import raw CSV

Both POSTs require the native owner session cookie, matching Host and Origin, exactly `Content-Type: text/csv` and a single `X-Caskhead-Csrf` from the page. No query, Content-Encoding, filename or multipart wrapper. Send the original [raw CSV bytes](DATA_PORTABILITY.md#read-only-preview), at most 64 MiB even when streamed. Import, CSV export and backup share one transfer slot. Responses are no-store.

- `/owner/import/preview`: no confirmation headers. Returns 200 JSON, e.g. `{"data_records":2,"issues":[{"record":2,"kind":"existing_bottle"}],"token":"…"}`. The [CLI preview](../user/CLI_REFERENCE.md#preview-a-csv-import) has the same diagnostics without the token. The token is null if there are no data records or issues other than `existing_bottle`. Otherwise it is 64 lowercase hex characters, private to this session, valid for five minutes and only for these bytes. A new completed preview replaces the previous one, including across tabs.
- `/owner/import/commit`: send the same bytes with exactly one each of `X-Caskhead-Preview` (token), `X-Caskhead-Duplicates` (`reject` or `skip`) and `X-Caskhead-Confirm: import`. Matching the session, token and content consumes the grant before attempting the [atomic import](DATA_PORTABILITY.md#atomic-raw-csv-import-library). The policy applies to IDs at write time. Success returns 200 JSON, e.g. `{"inserted":1,"skipped":1}`. No automatic retries. Check the collection after an interrupted request; a missing reply does not establish rollback.

Malformed target or missing/duplicate confirmation fields: 400. Missing or expired session: 401. Denied Origin or CSRF: 403. Timeout: 408. Stale, mismatched or consumed grant or rejected batch: 409. Oversize: 413. Wrong type or encoding: 415. Invalid CSV structure, policy or confirmation: 422. Busy transfer: 429. Internal error: 500. No CSV cells in diagnostics.

### Manage collectible sets

Native owner only. Lists show 20 sets per page, newest first by creation time then descending ID. Detail reads use one snapshot for all slots, occupied labels and 20 unarchived, not-yet-linked purchases per page ordered by release name (SQLite NOCASE) then physical ID. Both reads recheck the session after database access. Page numbers are canonical positive u32 decimal values, default 1. Set IDs use 32 lowercase hexadecimal digits. Missing sets and pages beyond the last return 404.

`POST /owner/sets` requires matching Origin, `application/json` and a body of at most 400 KiB. Send a single object with `csrf`, `confirm: true`, `set`, `action` and exactly the indicated fields:

- `create`: fresh v4 UUID in `set`, `name` and `labels` (1–128 strings, input order). Each name or label must be nonblank, NUL-free and at most 512 UTF-8 bytes. Returns 201.
- `link`: `revision`, `position`, `bottle` (physical ID), `bottle_revision`, `release_revision`. Checks the reviewed revisions under the writer lock. Replaces any old link and returns 204.
- `unlink`: `revision`, `position`. Clears an occupied slot and returns 204.

Revisions are canonical positive i64 decimal strings; `position` is a one-based integer. No successful write returns private data. Invalid shape returns 400, missing session 401, denied Origin or CSRF 403, missing set 404, conflict 409, oversized body 413, wrong media type 415 and invalid fields 422. On conflict or lost response reload the set before choosing another change; do not replay automatically.

### Browse or change an infinity bottle

The native loopback owner cookie and matching Host are required for all infinity routes. No query parameters, paired phone or Compose routes. GET returns private no-store HTML and checks the owner before and after storage access. The index shows up to 20 blends per page, newest creation first with ID descending as a tie-breaker. Detail shows current and maximum volume, weighted ABV, revision, up to 20 remaining contributions in addition order and up to 20 ledger entries newest first. The editor offers up to 20 eligible source bottles per page, with current labels, location, strength, volume and reviewed revisions. Replay, ledger and source selection share one database snapshot; the three detail page numbers advance independently. Page numbers are canonical positive decimal u32 values and default to 1; detail IDs are 32 lowercase hex digits. Bad selectors return 400, missing blends or pages past the end return 404, and storage failures return a generic 500. Each navigation reads a fresh snapshot; pagination can shift after writes.

`POST /owner/infinity` also requires matching Origin, exactly `application/json`, a body up to 8 KiB and the current `csrf` value. Send one object with `csrf`, `confirm: true`, `infinity` (32 lowercase hex digits) and exactly one action:

- `action: "create"`: `infinity` must be a fresh UUIDv4. Send `name` (nonblank, no NUL, up to 512 UTF-8 bytes) and `capacity_ml` (positive u32 integer). Returns empty 201; reusing an ID returns 409 without replacement.
- `action: "add"`: send `revision` (reviewed blend revision), `source` (reviewed physical bottle ID, 32 lowercase hex digits), `bottle_revision` and `release_revision` (reviewed source revisions), and `volume_ml` (positive u32 integer). An opened, unarchived source with known ABV is debited atomically with the addition. Returns empty 204.
- `action: "withdraw"`: send `revision` and `volume_ml` (positive u32 integer). No source bottle is credited. Returns empty 204.

All revisions are canonical positive i64 decimal **strings** without leading zeros. Bad JSON shape (including extra, missing, duplicated or mistyped fields) returns 400; no session 401; denied Origin or CSRF 403; missing blend or source 404; stale revisions or archived source 409; oversized body 413; wrong media type 415; invalid values (including insufficient volume, capacity exceeded or false confirmation) 422. An interrupted write may still commit: check the saved ledger and source before deciding what to do next. The desktop uses `/owner/infinity.js` for review, confirmation and a link to check saved state; it does not retry automatically.

### Apply collection filters

The filter form sends one object with `csrf` (current token), `search`, `kind`, `location`, `tag`, `status` (empty, `sealed`, `opened`, `finished`), `sort` (`name`, `newest`, `remaining`) and boolean `archived` (include archived). Empty strings disable individual filters. `search`, `kind` and `location` accept up to 512 UTF-8 bytes each, and `tag` up to 64. All four preserve LF (JSON `\n`), which counts toward the byte limit. CR (`\r`), including CRLF, is rejected. Tag matching uses the entire current tag after trimming outer whitespace and folding ASCII case; internal LF is significant. NUL and nonempty whitespace-only text are invalid in all four fields. Alternatively send only `csrf` and `clear: true`. Missing, duplicate or extra fields return 400. Invalid filters return 422 without replacing the selection or changing its CSV and print filter version. See [finding bottles](../user/USER_GUIDE.md#finding-bottles).

### Print the filtered catalog

Open the link from the collection. The only URL selector is the applied filter version (canonical decimal `u64`, starting at `0`); do not pass query parameters. It is not a credential. One matching Host and a native owner cookie are required; this GET does not need a CSRF header. The server checks the version and session before and after preparing the response. No phone or Compose route. No-store, no-referrer, `nosniff`, and the owner CSP apply.

A 200 response contains one entry per matching physical bottle from one read snapshot, in collection order, without pagination. Only escaped release name, brand, type and alcohol by volume are rendered, with missing values marked unknown. No matching bottles returns an empty-state page. Invalid target or version syntax: 400. Missing, expired or signed-out session: 401. Stale version: 409. More than 10,000 matches: 413, with no partial catalog. Timeout: 408. Storage or invalid stored label: 500 without storage details. No filter text, IDs, costs, notes or credentials are echoed in the print page or its errors.

[Listener limits](decisions/0011-desktop-owner.md#listener-limits-7-follow-up) apply before routing. One HTTP/1 request per connection. Excess headers can return 431; saturation or timeouts can close a connection without a response. Check current state before retrying a write.

Use pagination and allowlisted sort keys; parameterized SQL. Import preview token bound to session and content hash, expires; commit atomic. CLI calls application directly, not HTTP. Exit 0 success, 2 usage/validation, 1 operational failure; JSON stdout, diagnostics stderr. Never print secrets.
