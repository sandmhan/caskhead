# Private macOS viewer for #204

The separate [desktop preview](../darwin.nix) wires this adapter into `caskhead desktop` for qualification with synthetic data only. The default macOS CLI does not include it. The synthetic harness can also supply both descriptors. The helper is not a standalone app or URL opener. It targets **macOS 14 or newer** and a logged-in AppKit session. No browser fallback. See [ADR 0015](../../docs/architecture/decisions/0015-native-window.md).

## Launcher and authority boundary

- Start the helper with no arguments. FD 0 is the read end of an anonymous pipe; write exactly 64 lowercase hex digits and LF, and keep the writer open. FD 1 is the already-listening IPv4 `127.0.0.1` TCP socket. Keep serving it from Rust. The helper neither accepts from it nor writes to it; it reserves the port until exit. It marks both FDs close-on-exec before initializing WebKit. End the lease by closing the writer. Anything after the record ends the lease, never renews it.
- The helper requires one nonpersistent WKWebsiteDataStore and installs a mandatory, authenticated local SOCKSv5 gate **instead of inheriting the system proxy**. The gate has no DNS, external destination, listen-on-LAN or failover path. It forwards only to the reserved socket's exact IP and port, and checks the first HTTP/1.1 request line for a GET or POST on a canonical `/owner` path. The Rust listener serves one request per connection; the gate depends on that invariant. WK content rules also block other requests and cookie use; navigation checks independently reject non-owner pages, other schemes and ports, subframes, and popups. App pages still rely on the Rust Host, Origin, CSRF, CSP, no-store and operation-level authorization checks.
- Before provisioning, the viewer makes a cookieless GET to `/owner/collection`, requires the expected 401 and actual traffic through the gate, and discards the response. A platform that bypasses the gate for loopback cannot get a credential. Only then does the helper install and verify a host-only, session-only, HttpOnly, SameSite=Strict cookie in the isolated store. No proof goes in launch arguments, environment, policy files, URLs, page JS, or logs. The authenticated collection must return successfully before the window opens.
- Close and Quit ask before discarding a draft; **Keep open** is the default. Lease EOF, unexpected pipe data or a web-process failure tears down the view without prompting. The viewer does not renew a session, reload an interrupted draft, or replay a save. An admitted write may already have committed; inspect the collection before repeating it. The only native Back control returns a flight sheet/results page to its matching private host page.

## Scope and qualification limits

File selection (CSV import and photo uploads), downloads (CSV/ZIP), printing, popups, external apps, and device grants are not supported by this preview. The collection does not offer CSV import; the import page explains the limitation if reached directly. **Bottle photo** can still display a saved photo but offers no upload controls. No file is automatically opened or written; use supported local CLI operations where available. This is not a sandbox against hostile code on the same OS account or an administrator. The gate protects the app's HTTP traffic; the page-script guard is not an arbitrary-code network sandbox. Do not substitute these tests for platform, accessibility, or package qualification.

## Build and focused tests

From the repository root on macOS with the Apple SDK (14.0+):

```sh
out=$(mktemp -d "${TMPDIR:-/tmp}/caskhead-macos.XXXXXX")
xcrun --sdk macosx clang -std=gnu11 -fobjc-arc -fblocks -mmacosx-version-min=14.0 \
  -Wall -Wextra -Wno-unused-parameter -Werror=unguarded-availability \
  desktop/macos/viewer.m desktop/macos/proxy.m desktop/macos/policy.c \
  -framework AppKit -framework Foundation -framework WebKit -framework Network \
  -o "$out/caskhead-macos-viewer"
xcrun --sdk macosx clang -std=gnu11 -mmacosx-version-min=14.0 -Wall -Wextra -Werror \
  desktop/macos/test_policy.c desktop/macos/policy.c -o "$out/test-policy"
"$out/test-policy"
CASKHEAD_TEST_MACOS_HELPER="$out/caskhead-macos-viewer" python3 -B desktop/macos/test_viewer.py -v
```

On other Unix development hosts, the portable groups can be run with `cc -std=c11 -D_POSIX_C_SOURCE=200809L -Wall -Wextra -Werror desktop/macos/test_policy.c desktop/macos/policy.c -o "$out/test-policy"` then `"$out/test-policy"`. The Darwin-specific anonymous-versus-named FIFO check and real WebKit tests still require macOS. The synthetic WebKit suite checks descriptor validation/reservation, an initial cookieless probe, rejection of an unexpected probe status without sending a cookie, same-origin POST and HttpOnly, direct and redirected cross-port and non-owner-path traffic, ordinary unauthenticated loopback, EOF and an invalid second record. The fixture closes after each HTTP/1.1 request, matching the Rust listener. It deliberately does not rely on fixture CSP for the transport checks.

Before enabling the helper in a shipped macOS build, run the suite on a logged-in macOS system with no proxy and repeat in a disposable session with a monitored system HTTP proxy (and no bypass for the fixture addresses). Prove that an ordinary client configured to use the system proxy hits the monitor, then verify the helper reaches its fixture and the monitor receives no helper traffic. Do not log synthetic headers on the monitor. Also test Close and Quit with a populated draft: Return/Keep open preserves the draft without submitting; explicit Close loses the draft without submitting; closing the launcher while confirmation is open removes the window without waiting for input. Record macOS build, WebKit version, CPU, and results in traceability. If a version bypasses the gate, relax neither the probe nor the routing policy; keep that viewer disabled pending a verified fix.

The preview fixes the helper's absolute path at Rust compile time. The [launcher](../../src/desktop/window.rs) strips `CFNETWORK_DIAGNOSTICS`, WebKit inspector variables and `DYLD_*` overrides. Never pass a cookie to the environment. After the helper checks, exercise the packaged launcher against a fresh private synthetic collection: open without sign-in, save one bottle, disconnect, close and relaunch, and confirm exactly one bottle persisted and a separate client receives no session. Exercise **Back to private flight** from both sheet and results. Record actual results in [traceability](../../docs/TRACEABILITY.md#private-macos-viewer-preparation) and update the N01–N03 [acceptance dashboard](../../docs/ACCEPTANCE.md); do not present a build or synthetic run as full platform acceptance.

For the [file selection controls](../../docs/TRACEABILITY.md#macos-preview-file-selection-limits), check that **Add bottle** remains available on an empty shelf with and without archived bottles included, while the shelf and **Cellar menu** do not offer CSV import. Exercise the import page in a controlled same-origin test: the unavailable message should appear under the heading, collection navigation should work, and no picker, preview or confirmation should be offered. Seed a saved PNG in the synthetic collection using the separate browser service, stop it, and reopen the preview. Check that **Bottle photo** shows the image for the correct purchase and **No photo saved** for another, with no upload controls. Check visible keyboard focus and return focus on **Close**; record actual screen-reader feedback separately. These are pending checks, not macOS observations.
