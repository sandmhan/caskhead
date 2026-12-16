# ADR 0015: Desktop authority belongs to one native window

Owner-approved direction for [#204](https://github.com/sandmhan/caskhead/issues/204), N01–N03. Linux first. This supersedes the desktop-browser requirement, [ADR 0011](0011-desktop-owner.md) launch file and 30-minute/8-hour deadlines **only for the native app**. `serve --owner` remains a separate, explicit browser mode with those protections. Health-only service, Compose and paired phones do not gain native access.

## Decision

The signed-in OS user opens a private window, not a URL. A fresh launch opens the same local data directory and creates a fresh session. No schema, export format or stored credentials change. Close the previous process before switching modes. A disconnected window cannot redeem a code or ask the server for another session.

- Rust owns the database and the IPv4 loopback listener on a system-assigned port. It generates independent random session and CSRF values. The native router starts authorized for that session, without a waiting state, login handler or launch file. Loopback reachability never grants authority.
- The Linux package fixes the helper path at build time. Rust passes the session only through an anonymous pipe to that child. An inherited listening descriptor tells the helper which exact origin to use and holds the port while its window exists. Neither descriptor is for WebKit descendants. No proof in the command line, environment, URL, logs, database or exports.
- The helper uses a sandboxed, ephemeral WebKitGTK context without a proxy. It puts a session-only, HttpOnly, SameSite=Strict cookie in the private jar before loading the collection. Cookies are **not port scoped**. Do not share the context, accept external pages or permit arbitrary loopback navigation. Retain the exact Host and mutation Origin checks, CSRF, CSP, no-store, history clearing and per-operation authorization checks of the owner surface.
- Use the window lifetime instead of inactivity expiry. Do not discard a draft because a clock advanced. Confirm window close; do not cache drafts or retry writes. Disconnect revokes the session; closing the window ends the lease and the server drains admitted requests. An already admitted write may commit. After an interruption inspect the collection before repeating an action. A new app process never adopts the old cookie.

## Tradeoffs and limits

A shared browser with a localhost auto-login would grant authority to unrelated clients. A manual file chooser preserves browser isolation but makes recovery depend on a person handling a secret. A dedicated helper costs a WebKitGTK and Python runtime, but leaves the Rust service and phone protocols independent. The installed app and the local account, its graphical session and data directory must be trusted. Lock the screen when away. This does not protect against malicious software running as the same user, an administrator, or a compromised display server.

Native mode does not open a LAN listener. Phone use still requires a separate explicit opt-in and [limited pairing](0012-pairing-gate.md). Do not substitute the browser fallback for macOS or Windows native qualification. If the helper is missing, fail closed rather than opening a browser or falling back to a grant via HTTP.
