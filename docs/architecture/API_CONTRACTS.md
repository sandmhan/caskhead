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
| GET /healthz | Implemented loopback liveness probe; no session or data required. HTTP 200, `text/plain`, `ok` plus newline, `Cache-Control: no-store`. One Host header matching `127.0.0.1:<port>` or `localhost:<port>` with the actual listening port required. Not a storage readiness check. |

Use pagination and allowlisted sort keys; parameterized SQL. Import preview token bound to session and content hash, expires; commit atomic. CLI calls application directly, not HTTP. Exit 0 success, 2 usage/validation, 1 operational failure; JSON stdout, diagnostics stderr. Never print secrets.
