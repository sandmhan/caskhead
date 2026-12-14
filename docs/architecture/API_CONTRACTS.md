# Interface contracts
Server-rendered HTML with HTMX partials; versioned JSON only where needed. GET is read-only. POST create/update/archive actions use CSRF, revision and validation; redirect 303 after normal form submission; HTMX returns fragment with accessible status. 400 malformed, 401 unauthenticated, 403 forbidden, 404 missing, 409 revision conflict, 413 oversized, 422 validation, 429 throttled. Never expose internal errors. Route names below are target contracts; document actual fields and examples in phase implementation.

| Route | Scope |
|---|---|
| GET /, /collection, /bottles/:id | owner; limited mobile collection view |
| GET /bottles/new; POST /bottles; POST /bottles/:id/edit, /archive | owner or paired entry scope as appropriate |
| GET /catalog; POST /catalog/releases | owner; paired creation during entry |
| POST /pair/challenge; POST /pair/redeem; POST /pair/revoke | owner, anonymous redeem, owner respectively |
| GET /mobile; POST /scan; POST /ocr | paired or owner |
| GET/POST /tastings, /wishlist, /flights, /infinity, /sets | owner |
| GET /export.csv, /export.json, /print | owner |
| POST /import/preview, /import/commit, /backup, /restore | owner only |
| GET /owner/login, /owner/form.js | Native `serve --owner` only. Public login page and local form script. |
| POST /owner/login | One `token` field (64 lowercase hex digits from private launch file). Success sets HttpOnly cookie, 303 `/owner`. |
| GET /owner | Current owner session only. Collection link and sign-out form with private CSRF value. Unauthenticated account and collection GETs return 401 with static sign-in instructions, never the form. |
| GET /owner/collection, /owner/collection/:page | Native owner session only, otherwise 401. HTML, 25 bottles per page using current session filters (default: unarchived by release name, then bottle ID). Page defaults to 1; use a positive decimal u32 without leading zeroes, e.g. `/owner/collection/2`. Invalid numbers return 400. A valid page beyond the results returns 200 with an empty list. A failed collection read returns 500; exceeding the five-second handler deadline returns 408. All three error pages link back without reflecting the path or storage error. Sign-out during a read invalidates the result (401). Public static assets: `/owner/collection.css`, `/owner/history.js`, `/owner/photo.js`. The [photo dialog](../user/USER_GUIDE.md#bottle-photos) uses the selected card’s bottle ID and revision, not the release identifiers. |
| GET /owner/new | Native owner only. New sealed bottle form with CSRF and two fresh UUIDv4 identifiers. Public static script `/owner/new.js`. |
| POST /owner/new | Native owner only. Confirm a sealed bottle for a new or existing release. JSON as below. Success: 303 `/owner/collection`; existing ID: 409 without replacement. |
| GET /owner/acquisition | Native owner only. Load purchase details as JSON for the selected active bottle revision. Public static script `/owner/acquisition.js`. |
| POST /owner/acquisition | Native owner only. Confirm replacement of purchase details for one active bottle. Success: 303 `/owner/collection`. |
| POST /owner/archive | Native owner only. Confirm archiving or restoring one bottle. Success: 303 `/owner/collection`. Public static script `/owner/archive.js`. |
| POST /owner/contents | Native owner only. Confirm a correction to one active bottle. Success: 303 `/owner/collection`. Public static script `/owner/contents.js`. |
| POST /owner/photo | Native owner only. Attach or replace the selected bottle’s photo with a raw `image/png` body. Success: 303 `/owner/collection`. |
| GET /owner/photo | Native owner only. Current verified `image/png` (200) or no photo (204). Both include `X-Caskhead-Revision`. |
| POST /owner/filters | Native owner only, private form submitted by `/owner/filters.js` as `application/json`, at most 12 KiB. Replace session filters or clear; 303 `/owner/collection` starts at page one. No inventory writes. |
| POST /owner/logout | Current owner cookie and one `csrf` field (64 lowercase hex digits); invalidate session, clear cookie, 303 `/owner/login`. |
| GET /healthz | Implemented loopback liveness probe; no session or data required. HTTP 200, `text/plain`, `ok` plus newline, `Cache-Control: no-store`. One Host header matching `127.0.0.1:<port>` or `localhost:<port>` with the actual listening port required (the default HTTP port 80 may be omitted). Not a storage readiness check. |

[Native owner routes](decisions/0011-desktop-owner.md) reject queries, noncanonical Hosts and missing or mismatched POST Origin. Login/logout POST exactly `application/x-www-form-urlencoded`, e.g. `token=<code>`, at most 128 bytes. Do not send secrets in URLs.

The entry form sends `application/json` up to 12 KiB. One object: `csrf` (current token), `draft` (64 hex digits from the form: release then bottle UUID without separators), `confirm: true`, `name`, `brand`, `location` (single-line strings up to 512 UTF-8 bytes each; only brand and location may be empty), `capacity_ml` (positive u32). Unexpected, missing, duplicate or mistyped fields return 400. Unconfirmed or invalid entries return 422. [Review and recovery](../user/USER_GUIDE.md#add-a-sealed-bottle). Never retry automatically.

For an existing release, the collection supplies a separate draft. Send the same common fields (`csrf`, `confirm`, `capacity_ml`, `location`), but `draft` is just the new bottle UUID (32 hex digits). Replace `name` and `brand` with `release` (32 hex digits from the card) and `revision` (positive decimal i64 string, no leading zeros). The two shapes cannot be mixed. Missing release: 404. Changed or archived release, or replayed bottle ID: 409. No release is created or edited.

To load [purchase details](../user/USER_GUIDE.md#purchase-details), GET with the same three headers as a photo upload below, including the selected revision. Success: 200 `application/json` with four strings: `purchase_date` (YYYY-MM-DD), `cost_minor` (nonnegative decimal i64 without leading zeros), `currency` (supported uppercase ISO 4217 code) and `location` (up to 512 UTF-8 bytes). Empty strings mean unknown. Cost and currency are either both empty or both present. `"0"` is a known cost.

To save, POST `application/json` up to 4096 bytes. Send all four strings plus `csrf`, `confirm: true`, `bottle` and `revision` as for contents below. An omitted field is not a deletion. Malformed shape: 400. Invalid values or unconfirmed edit: 422. Both requests return 404 for a missing bottle and 409 for a stale revision or archived bottle. After a lost response, reload the collection and check the purchase instead of automatically retrying.

To [archive or restore a bottle](../user/USER_GUIDE.md#archive-and-restore-bottles), send `application/json` up to 1024 bytes. One object with exactly `csrf` (current token), `confirm: true`, `bottle` (32 hex digits), `revision` (current positive decimal i64 string without leading zeros) and `action` (string `archive` or `restore`). Malformed shape or unknown action: 400. Missing bottle: 404. Stale revision or archiving an archived bottle: 409. False confirmation, invalid identifier or revision, or restoring an active bottle: 422. Check the current state after a timeout; never retry automatically.

For a [contents correction](../user/USER_GUIDE.md#bottle-contents), send `application/json` up to 1024 bytes. One object with exactly `csrf` (current token), `confirm: true`, `bottle` (32 hex digits), `revision` (current bottle revision as a positive decimal i64 string without leading zeros), `capacity_ml` and `remaining_ml` (u32), `status` (`sealed`, `opened` or `finished`). Malformed shape: 400. Unconfirmed or invalid values, including inconsistent volumes: 422. Missing bottle: 404. Archived bottle or stale revision: 409. A lost response or timeout does not establish rollback. Check the collection before making another change.

To check a photo, GET with one `X-Caskhead-Csrf` and one `X-Caskhead-Bottle` as below. No query string, filename or revision selector. The response revision is the bottle revision observed for this read, not necessarily when the photo was uploaded. A missing bottle returns 404; a missing or damaged referenced file returns 500, never 204 or an older photo. A read or upload competing with another photo transfer returns 429. Treat the returned revision as a decimal string, not a JavaScript number.

To upload a photo, send one each of `X-Caskhead-Csrf` (current form token), `X-Caskhead-Bottle` (32 hex digits, no separators) and `X-Caskhead-Revision` (current positive decimal i64, no leading zeros). Example target: bottle `4216a803f80e46b18b70f45356a22103`, revision `1`. No multipart, filename or Content-Encoding. Missing or repeated target headers: 400. Missing bottle: 404. Stale or archived: 409. [Raster limits](decisions/0007-photo-validation.md) or body over 10 MiB: 413. Wrong media type or encoding: 415. Invalid PNG, ID or revision: 422. Busy: 429. A timeout or lost response does not establish rollback; verify the current revision and photo before retrying.

The filter form sends one object with `csrf` (current token), `search`, `kind`, `location`, `tag`, `status` (empty, `sealed`, `opened`, `finished`), `sort` (`name`, `newest`, `remaining`) and boolean `archived` (include archived). Empty strings disable individual filters. Alternatively send only `csrf` and `clear: true`. Missing, duplicate or extra fields return 400. Invalid filters return 422 without replacing the selection. See [text limits and sort order](../user/USER_GUIDE.md#finding-bottles).

[Listener limits](decisions/0011-desktop-owner.md#listener-limits-7-follow-up) apply before routing. One HTTP/1 request per connection. Excess headers can return 431; saturation or timeouts can close a connection without a response. Check current state before retrying a write.

Use pagination and allowlisted sort keys; parameterized SQL. Import preview token bound to session and content hash, expires; commit atomic. CLI calls application directly, not HTTP. Exit 0 success, 2 usage/validation, 1 operational failure; JSON stdout, diagnostics stderr. Never print secrets.
