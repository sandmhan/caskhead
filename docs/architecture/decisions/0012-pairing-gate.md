# ADR 0012: One in-memory phone pairing gate

Status: accepted for the library only. No LAN listener or phone access is enabled.

## Context

A short PIN must be usable once and only for a limited time. Per-challenge lockout alone would allow a new budget after every replacement. A map keyed by every peer could grow without bound. This is separate from [desktop sign-in](0011-desktop-owner.md).

## Decision

Share one [PhonePairing](../../../src/application/pairing.rs) behind a single lock for the server lifetime. Sample monotonic time inside that lock. Only the authenticated desktop owner may request a new challenge. Issuance invalidates the old challenge even if the OS random generator fails. Rejection sampling from `getrandom` gives each eight-digit string equal probability. Show it to the owner only; no PIN in logs, URLs, QR codes, files or exports.

Charge every admitted submission, even malformed attempts, successes and attempts between challenges. In a sliding 60 seconds allow five per transport peer IP and twenty in total. Keep at most twenty timestamp/address records; treat IPv4-mapped IPv6 as IPv4. Never use client-supplied forwarding headers. Denied requests do not extend the window or test a PIN. Neither replacing nor cancelling the challenge resets either limit.

Compare fixed-length PINs with `constant_time_eq`. Five failures across peers lock the challenge. At five minutes it expires. Redemption consumes it before returning session timers. All refusals return `None`. Idle and absolute limits are 30 minutes and eight hours respectively, with no refresh on checks alone. Revocation is terminal. Drop all state on restart.

## One phone, separate credentials

[PhoneSessions](../../../src/application/phone_credentials.rs) owns the pairing gate. Its `redeem` method consumes the policy and issues credentials in one operation, so no caller can store a redeemed policy and use it after revocation. Issuing a PIN or submitting an incorrect one leaves the active phone connected. Successful redemption drops the previous session even if the new policy is stale or either random draw fails. Issue a 32-byte bearer token and an independent 32-byte CSRF secret from the OS. Return the raw pair once, never in logs or URLs. Keep only SHA-256 digests alongside the original deadlines. Check the exact length before hashing and compare fixed-width digests in constant time. Only an admitted operation refreshes idle time. Owner revocation drops this slot and cancels any outstanding PIN under the same lock. Repeat revocation is harmless.

[LanAddress](../../../src/web/lan_address.rs) accepts a single explicit RFC1918 IPv4 literal and nonzero port for direct HTTP. Reject other hosts, duplicate headers and mismatched origins. Port 80 may be omitted. Do not trust forwarded headers. `authorize_entry_write` requires the matching Host and Origin, a current phone token and its CSRF secret. The caller must first enforce phone-only scope. Instead of accepting separately supplied secrets, the check now takes the complete request header map. [Phone header parsing](../../../src/web/phone_headers.rs) requires one `Cookie` field with one `caskhead_phone` value and one `X-Caskhead-Csrf` field. Both credentials must be exactly 64 lowercase hexadecimal digits, without quotes or escapes. Reject malformed cookie pairs, repeated fields and joined values. Other well-formed cookies, including the owner cookie, do not grant phone access. Serialize final admission and the write with revocation. Neither this check nor an address in a private range proves the network is trusted.

## Native owner controls (library only)

`owner_router_with_pairing` takes the same session lock as the phone router. Mount [challenge and revoke](../../../src/web/owner/pair.rs) under `/owner/pair/` so the existing loopback-only owner cookie stays scoped to `/owner`. Neither the default owner router nor the phone router exposes those endpoints. Retain native Host, Origin, content type, no-store and timeout checks. Bound the form body before waiting for the phone lock. Then acquire the owner lock, recheck the current session and compare the exact CSRF and action confirmation before changing state. Never wait for a phone lock while holding an owner lock. A successful challenge returns only the PIN, not a phone credential. Signing out of the desktop is not phone revocation; explicitly revoke before signing out or stop the server.

Only the opt-in authenticated account includes the [pairing controls](../../../src/web/owner/pair.html). Its [script](../../../src/web/owner/pair.js) requires a fresh confirmation for each action, warns about plaintext, and never retries on uncertain outcomes. It clears the PIN on replacement, revocation, sign-out attempt or page exit. Count display time from the start of the challenge request, not receipt of the response. Check again when the tab becomes visible. Server-side expiry and revocation remain authoritative.

## Direct HTTP redemption (library only)

The [phone router](../../../src/web/phone.rs) serves `POST /pair/redeem` and two public assets, `GET /mobile` and `GET /mobile-pair.js`. The assets require a single matching Host, no query or absolute target and contain no credentials. Only the page allows same-origin scripts and fetches. Its CSP forbids native form submission. The [PIN form](../../../src/web/mobile-pair.html) stays inert until the [script](../../../src/web/mobile-pair.js) registers the submit handler. Clear the field on submission, keep the CSRF value in page memory and discard both on pagehide, including late responses. Do not retry automatically or store the CSRF in the DOM.

The phone router shares one session lock with the caller, not a session per connection. [The listener](../../../src/web/listener.rs) attaches the accepted TCP peer as `ConnectInfo<SocketAddr>`. Reject a missing peer, ambiguous Host or Origin, absolute target, query, or unsupported media type before admitting a PIN submission. Read at most eight bytes outside the lock. Charge unreadable and oversized bodies as mismatches, never testing a truncated prefix. Use one empty 401 for all gate denials including rate limits so they do not identify a live challenge. The gate still enforces its limits.

[Success](../../../src/web/phone_response.rs) sets one host-only, session-only `caskhead_phone` cookie (`Path=/; HttpOnly; SameSite=Strict`) and sends the independent CSRF secret as plain text. Use a dedicated host: cookies are **not** port scoped. The reply and handler errors prohibit storage, referrers, framing and script execution. No CORS. This plaintext adapter is not for a TLS proxy; that would need a trusted transport configuration and `Secure` cookies. See [wire contract](../API_CONTRACTS.md).

## Consequences and verification

Peers sharing an address share a quota. Repeated traffic can delay pairing. Suspend time may not count on every platform. This policy cannot protect plaintext HTTP from interception. Timers are not credentials. Before enabling LAN, implement and test the remaining [network controls](../NETWORK_SECURITY.md), including explicit opt-in, phone-only inventory entry, owner guidance for reaching the phone page, and end-to-end scope checks. Do not expose owner routes on the phone listener.

`cargo test --locked --lib pairing` checks timing boundaries, replay, replacement, cancellation, lockout, quota rotation, bounded state and revocation. `cargo test --locked --lib phone_credentials` covers issuance, replacement, entropy failures, expiry, revocation and denied requests. `cargo test --locked --lib phone_headers` checks raw credential syntax and ambiguity. `cargo test --locked --lib lan_address` checks address boundaries and phone write admission with an HTTP header map, not a live listener. `cargo test --locked --test pairing` uses an isolated loopback listener to check raw HTTP redemption, replay, peer quotas, header rejection and absence of owner endpoints. It uses the returned cookie and CSRF in an entry admission check before and after revocation, not a database write. No schema or dependency change; removal requires no data migration.
