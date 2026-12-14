# ADR 0011: Native owner sign-in

Accepted for the N03 prerequisite of #7. The default listener and Compose still expose only health. Native collection access is read-only. No phone pairing.

## Decision

`serve --owner` adds a single in-memory session on the native IPv4 loopback listener. Loopback alone does not prove ownership. Instead of a token in a URL, log or command argument, put a one-time code in a fresh, private `owner-PORT-*.txt` temporary file in the owner's data directory. It is **not** part of the SQLite database, photos or exports. Never back it up. Possession grants access: protect the directory and clipboard. Unix file mode 0600, unpredictable name, no overwrites. Drop the file on successful redemption, observed expiration or normal shutdown. Removal is best effort; leftover codes do not work on restart.

The code expires after five minutes. Under one lock, consume it once and issue independent session and CSRF values. All three are 32 bytes from the OS CSPRNG encoded in lowercase hex. Use `constant_time_eq` 0.6.2 (MIT-0 option) for fixed-format comparisons. No PIN or low-entropy secret. No persistent access, additional sessions or recovery endpoint: restart to sign in again. Check idle (30 minutes) and absolute (8 hours) deadlines on use with the monotonic clock. Suspend time may not count on some platforms; sign out before leaving the machine.

## Boundaries

- Require a single canonical `127.0.0.1` Host with the listener port (omit default port 80). Reject absolute targets and queries. POST requires exact Origin and a single form content type. No CORS. The single-use code protects login itself; sign-out needs both the cookie and an independent session-bound CSRF field. Only an authenticated session read refreshes idle time.
- Host-only, HttpOnly, SameSite=Strict cookie scoped to `/owner`. HTTP loopback only. Browser cookies are not isolated by port: use a trusted machine, avoid other loopback services and sign out before stopping. Do not reuse this configuration on a bridge, LAN or proxy. TLS requires Secure cookies and its own origin policy.
- No-store, no-referrer, nosniff, no framing, only local scripts, styles and requests. Use generated hex for the sign-out field. The [collection](../../../src/web/owner/collection.rs) puts escaped database text only in HTML text nodes, not attributes, scripts or URLs. Authenticate before each database read and recheck the session before rendering. Derive the launch directory from the open pool so it cannot point to a different collection. A small local script submits the forms with strict same-origin fetch and only the public root as referrer, not a page path. An empty fetch referrer caused WebKit to fail the Origin check; never accept a null Origin instead.
- `no-store` alone did not stop WebKit from restoring private content on Back after sign-out. Load [history.js](../../../src/web/history.js) before the body on account and collection pages. Clear that body on `pagehide` and reload a persisted history entry on `pageshow` so the server checks the session again. This requires JavaScript and does not erase browser screenshots, other open tabs or copies already saved by a client.
- Form extraction limited to 128 bytes and route handling to five seconds, independent of the listener limits below. No session secrets in URLs, logs, database or API errors. Never include the code file in diagnostic reports.

## Listener limits (#7 follow-up)

Use the existing Hyper 1.13.1 HTTP/1 server and hyper-util 0.1.22 Tokio and Tower adapters (both MIT) directly with Axum routing. A route timeout alone cannot limit incomplete headers or idle sockets. Apply the same [listener](../../../src/web/listener.rs) to health, native owner and container modes. No additional bind addresses or privileges.

Allow 32 active connection tasks, dropping excess sockets without parsing. Limit headers to 64 fields and 16 KiB including the request line, with a 16 KiB HTTP/1 buffer and five seconds to receive headers. Serve one request per socket with a 15-second overall deadline, including response writes. This trades reuse for predictable bounds in a single-owner preview. On shutdown stop accepting and drain admitted clients within the same deadlines. Do not log raw client errors. This does not provide source rate limiting, enforce upload sizes or bound blocking work; future routes must keep separate limits and account for disconnects during writes.

Closing TCP with unread input can reset the connection even after writing a 431. After HTTP processing ends, discard up to 8 KiB of already queued input in one nonblocking read. Never route that input or wait for the peer. This is best effort: large or late sends can still cause a reset. The [loopback test](../../../tests/serve.rs) waits for server shutdown with a 17,000-byte header value, checks for a pending socket error and requires the 431 response through EOF.

## Verification

[Real loopback tests](../../../tests/owner.rs) and [deadline boundaries](../../../src/web/owner.rs). Browser regression: on isolated Linux, run `caskhead serve --owner --port 0 --data-dir <private-empty-directory>`, open the printed login URL, paste the file contents into the password input, click Sign in, verify `/owner`, no readable `document.cookie` and no remaining launch file; click Sign out and verify `/owner/login`. No network beyond loopback required. This does not qualify mobile, accessibility or packaged platforms.

History regression: with the synthetic rows from `collection_is_private_escaped_and_paged`, open **View collection**, **Next page**, then **Previous page**. Back and Forward must still show the corresponding bottles while signed in. Choose **Owner session**, then **Sign out**. Go Back through all three collection entries and the original account page. Check that no sample bottle text or CSRF field returns. A direct collection request must still be unauthorized.
