# Native desktop adapters

[Install the app](../docs/user/INSTALLATION.md#linux-desktop) to open the collection directly. The native window uses the same local data directory as the CLI. Close the previous process before switching modes. Nothing about the data format changes.

## Process and access boundaries

- The Linux Nix [desktop entry](../flake.nix) launches `caskhead desktop`. The default Linux binary has a build-time reference to the [packaged helper](helper.nix). It does not look up a viewer in the current directory, `PATH` or a runtime setting. Unsupported builds fail closed instead of starting an ordinary browser.
- [Rust](../src/desktop.rs) owns the collection, the loopback listener and the window's session. The helper receives the listening socket on FD 1 and a random capability through the anonymous pipe on FD 0, never through a URL or launch file. The socket reserves the port, including while the helper exits on pipe closure. Both descriptors are private to the launcher and helper. Neither is for WebKit descendants.
- The [GTK 3/WebKitGTK 4.1 viewer](linux.py) uses a sandboxed ephemeral context without a proxy. It installs a session-only HttpOnly SameSite=Strict cookie before loading the collection. Cookies are not port scoped: restrict navigation to the exact app origin and owner paths. Do not share the context, launch an external browser or grant permissions. Keep Host, Origin, CSRF, CSP, no-store and history checks. Private exports require a native save dialog.
- A live window does not inherit the browser service's idle deadline. Cancel closing to keep a draft. A crash cannot recover in-memory work. Neither the viewer nor the server replays interrupted submissions: check the collection before trying again. Disconnect or close revokes access; reopen for a fresh window.

The local account and its graphical session must be trusted. See [ADR 0015](../docs/architecture/decisions/0015-native-window.md) for assumptions and limits. Native mode has no LAN socket. The [separate service](../docs/user/USER_GUIDE.md#desktop-sign-in-native-only) retains its explicit owner launch and opt-in phone workflow. Compose and health-only mode get no desktop access.

## macOS 14 preview

For qualification with synthetic data only. Do not use this build for a real collection.

The [Mac desktop package](darwin.nix) builds its own Rust executable with a fixed [WKWebView helper](macos/README.md). The launcher is available both as `caskhead-desktop` and in `Applications/Caskhead.app`. The default Mac CLI and OCR packages do not depend on the viewer. See [installation and limitations](../docs/user/INSTALLATION.md#macos-desktop-preview).

The same descriptor lease and app origin apply. The helper must set up a private data store, owner-only content rules and an authenticated, single-destination loopback connection before installing any cookie. A credential-free request must first return 401 through that connection. This does not change system proxy settings. File selection and downloads are not supported in this preview.

## Verification

Run `python3 -B desktop/test_linux.py Policy` for the URI, flight-return and launch-record rules. For real WebKit tests, set `CASKHEAD_TEST_LINUX_HELPER` to the absolute executable referenced by the package and run `python3 -B desktop/test_linux.py` on a graphical display or Xvfb. The synthetic servers exercise cookie isolation, same-origin POST, direct and redirected navigation, and pipe closure. Do not disable the sandbox.

On macOS 14 or later, `nix build .#desktop` must compile the helper and run the C policy tests. In a logged-in graphical test account, run the following from the checkout:

```sh
viewer=$(nix eval --offline --raw .#desktop.helper.outPath)
CASKHEAD_TEST_MACOS_HELPER="$viewer/bin/caskhead-window" python3 -B desktop/macos/test_viewer.py
```

Do not count skipped cases. Check invalid descriptors, lease termination, an unrelated browser, cookie visibility, POST, direct navigation and redirects. Confirm an actual Finder launch, idle return, draft protection, disconnect and relaunch with synthetic data. Verify that unavailable file actions report failure rather than claiming a save. A failed proxy probe is a launch failure, not permission to disable isolation.

Run the [router tests](../src/desktop/owner_tests.rs) and [listener test](../src/desktop/window.rs) with `cargo test --locked --lib desktop`. Test the packaged entry on a fresh private synthetic directory: confirm a write, disconnect, close and relaunch. Check that a separate HTTP client receives no session. Exercise draft cancellation, **Back to private flight** and, on Linux, private exports. Record [observations and outstanding qualification](../docs/TRACEABILITY.md#private-linux-desktop-adapter) separately from physical device and human accessibility evidence.
