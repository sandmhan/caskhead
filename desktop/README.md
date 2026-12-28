# Native desktop adapters

[Start here](../START_HERE.md) for the Nix-only Linux setup, a private first collection, and a separate synthetic demo. See [installation options](../docs/user/INSTALLATION.md#linux-desktop) for a menu entry or for opening an existing collection. The native window uses the same local data directory as the CLI. Close the previous process before switching modes. The [redesigned owner UI](../docs/user/OWNER_UI.md) is the default in current builds; the fallback changes only the view, not the data format or window authorization.

## Process and access boundaries

- The Linux Nix [desktop entry](../flake.nix) launches `caskhead desktop`. The default Linux binary has a build-time reference to the [packaged helper](helper.nix). It does not look up a viewer in the current directory, `PATH` or a runtime setting. Unsupported builds fail closed instead of starting an ordinary browser.
- [Rust](../src/desktop.rs) owns the collection, the loopback listener and the window's session. The helper receives the listening socket on FD 1 and a random capability through the anonymous pipe on FD 0, never through a URL or launch file. The socket reserves the port, including while the helper exits on pipe closure. Both descriptors are private to the launcher and helper. Neither is for WebKit descendants.
- Before starting WebKit, Linux checks `/proc/self/fd/0` for a read-only anonymous pipe. The launcher writes the 64 lowercase hex digits and newline together. No input within three seconds, a short record, an oversized packet, a named FIFO, an unreadable descriptor link, queued extra data or a closed lease at validation stops launch. This deadline is separate from page loading and does not apply to an open collection.
- The [GTK 3/WebKitGTK 4.1 viewer](linux.py) uses a sandboxed ephemeral context without a proxy. It installs a session-only HttpOnly SameSite=Strict cookie before loading the collection. Cookies are not port scoped: restrict navigation to the exact app origin and owner paths. Do not share the context, launch an external browser or grant permissions. Keep Host, Origin, CSRF, CSP, no-store and history checks. Private exports require a native save dialog.
- Linux requires renderable HTML at the exact initial collection URL. The normal `200` page and HTML recovery pages (`408`, `409`, `500`) can open. A redirect, authentication challenge, attachment, unexpected response or failed initial navigation ends startup without retry. The 15-second launch deadline ends when WebKit commits the document, not when its last resource loads.
- A live window does not inherit the browser service's idle deadline. Cancel closing to keep a draft. A crash cannot recover in-memory work. Neither the viewer nor the server replays interrupted submissions: check the collection before trying again. Disconnect or close revokes access; reopen for a fresh window.

The local account and its graphical session must be trusted. See [ADR 0015](../docs/architecture/decisions/0015-native-window.md) for assumptions and limits. Native mode has no LAN socket. The [separate service](../docs/user/USER_GUIDE.md#desktop-sign-in-native-only) retains its explicit owner launch and opt-in phone workflow. [Docker Compose and rootless Podman](../docs/user/CONTAINERS.md) provide the owner interface in a signed-in browser, not a native window; plain `serve` remains health-only.

## macOS 14 preview

For qualification with synthetic data only. Do not use this build for a real collection.

The [Mac desktop package](darwin.nix) builds its own Rust executable with a fixed [WKWebView helper](macos/README.md). The launcher is available both as `caskhead-desktop` and in `Applications/Caskhead.app`. The default Mac CLI and OCR packages do not depend on the viewer. See [installation and limitations](../docs/user/INSTALLATION.md#macos-desktop-preview).

The same descriptor lease and app origin apply. The helper must set up a private data store, owner-only content rules and an authenticated, single-destination loopback connection before installing any cookie. A credential-free request must first return 401 through that connection. This does not change system proxy settings. File selection and downloads are not supported in this preview.

## Verification

From the source root, enter `nix develop` for Python and Cargo (use the flake flags from [setup](../START_HERE.md#1-get-nix-and-the-source) if needed). These adapter checks are for contributors; a normal desktop launch does not require entering the development shell.

Run `python3 -B desktop/test_linux.py Policy PageZoom CatalogPrint ExportChooser`, the same suite selected by the Linux offline flake check. It covers URI, initial collection response, flight-return, launch-record, zoom, catalog print and export chooser rules without opening a GTK dialog. The chooser uses WebKitGTK 2.40+ support for deferring the destination until a response.

For real WebKit tests, set `CASKHEAD_TEST_LINUX_HELPER` to the absolute executable referenced by the package and run `python3 -B desktop/test_linux.py -v WebKitSmoke` on an isolated graphical display or Xvfb with a fresh private home. A skipped test is not a pass. The relaunch test uses the same origin and home for both helper processes: the first writes and reads a harmless marker cookie with a one-hour lifetime on the collection path; the second must not see it. Each launch must send only its own owner cookie to the app and keep that cookie hidden from page scripts. The suite also covers same-origin POST, direct and redirected navigation, and pipe closure. `WebKitSmoke.test_stray_lease_byte_exits_without_renewal_or_replay` waits for one synthetic POST and its checkpoint, then sends a stray byte without closing the pipe. It expects a clean exit within five seconds and no reload or replay.

`WebKitSmoke.test_invalid_initial_collection_exits_with_live_lease` checks for one authenticated collection GET and exit status 1 while the lease is still open, with no retry or probe request, for a wrong media type, an attachment, unauthorized HTML, a Basic challenge and a self-redirect. `WebKitSmoke.test_missing_launch_record_fails_with_writer_still_open` keeps the writer open without sending a record and expects startup failure within six seconds. `WebKitSmoke.test_lease_eof_exits_during_stalled_initial_collection` closes the pipe after the authenticated GET reaches the fixture but before it sends any response headers. It requires status 0 within five seconds and checks for follow-up requests.

`WebKitSmoke.test_early_navigation_while_collection_image_is_pending` serves an HTTP 408 collection recovery document and holds an image request open. It requires a script from the next same-origin owner document to report rendering before the image is released.

`WebKitSmoke.test_lease_eof_does_not_replay_interrupted_save_on_relaunch` holds the response to one authenticated synthetic POST until both viewers have exited. Relaunch on the same origin with a fresh proof must render the new collection without another POST; the fixture checks for extra requests through listener shutdown. This checks transport, not whether the write committed.

`WebKitSmoke.test_concurrent_windows_keep_separate_proofs_and_leases` runs two helpers at once on distinct loopback ports. Each listener must see only its own proof. After both pages report ready, close the first lease and wait for clean exit. The surviving page must receive a new authenticated response before its own lease ends. Duplicate or unexpected requests fail the test, including during listener shutdown. See [concurrent window isolation](../docs/TRACEABILITY.md#concurrent-native-window-isolation) for the separate macOS and router checks.

These tests do not open an export chooser. Follow the [Linux private window regression](../docs/development/TESTING_STRATEGY.md#linux-private-window-regression) to exercise that case. Do not disable the sandbox.

On macOS 14 or later, `nix build .#desktop` must compile the helper and run the C policy tests. In a logged-in graphical test account, run the following from the checkout:

```sh
viewer=$(nix eval --offline --raw .#desktop.helper.outPath)
CASKHEAD_TEST_MACOS_HELPER="$viewer/bin/caskhead-window" python3 -B desktop/macos/test_viewer.py
```

Do not count skipped cases. Check invalid descriptors, lease termination, an unrelated browser, cookie visibility, POST, direct navigation and redirects. Confirm an actual Finder launch, idle return, draft protection, disconnect and relaunch with synthetic data. Verify that unavailable file actions report failure rather than claiming a save. A failed proxy probe is a launch failure, not permission to disable isolation.

Run the [router tests](../src/desktop/owner_tests.rs) and [launcher tests](../src/desktop/window.rs) with `cargo test --locked --lib desktop`. The launcher fixtures check that a failing synthetic helper reports a generic error, releases its listener and is not relaunched. `cargo test --locked --lib close_reaps_stalled_startup_and_releases_listener_before_drop` exercises the close deadline with a synthetic helper that stays alive after EOF. `Window::close` must return a generic error and the port must be reusable while the `Window` is still alive. A signal-zero probe must see the helper before close and find no process afterward, before the test checks the cached exit status. This uses no graphical helper or running app server.

`cargo test --locked --lib native_photo_lost_reply_requires_fresh_session_and_read_after_restart` exercises the native owner router without a viewer. It discards the response to a committed photo upload, revokes the old session, reopens the store and reads back the processed photo using fresh credentials. See [interrupted save traceability](../docs/TRACEABILITY.md#interrupted-native-save-across-leases) for the distinction between this and the graphical checks.

`cargo test --locked --lib simultaneous_desktop_sessions_disconnect_independently` uses two separate routers against one temporary collection. Each must reject the other session’s cookie and CSRF token. Disconnecting one must revoke it without revoking the other. This checks router authorization, not window teardown.

For a [packaged demo](../START_HERE.md#try-the-demo) smoke test on Linux, run `nix run .#demo` from the source root in a trusted graphical session. Check for 14 fictional bottles and both Starlit Rye photos. Make a synthetic edit, close the window and reopen the printed directory’s `collection` with `nix run .#desktop -- --data-dir PATH` (substitute the absolute path). The edit should persist. Run the demo again and check that it prints a different directory and opens an unedited collection. This does not test migration or qualify another platform.

Test the packaged entry on a fresh private synthetic directory: confirm a write, disconnect, close and relaunch. Check that a separate HTTP client receives no session. Exercise draft cancellation, **Back to private flight** and, on Linux, private exports. Record [observations and outstanding qualification](../docs/TRACEABILITY.md#private-linux-desktop-adapter) separately from physical device and human accessibility evidence.

### Native catalog print regression

**Graphical procedure, not a test result.** On packaged Linux, use a synthetic collection with more matches than one page, one excluded bottle, and recognizable private costs and notes. Follow [Print a catalog](../docs/user/USER_GUIDE.md#print-a-catalog).

1. With the collection or an editor focused, press **Ctrl+P**; no dialog should open. Open the catalog and wait for the complete page. Check that **Ctrl+P** opens only one native dialog, then cancel and verify that you can reopen it. A stale or failed catalog must not open a dialog.
2. If the system offers print-to-file, explicitly choose PDF output to a new private file. Check that all matching bottles appear and the excluded bottle, costs, notes, navigation and instructions do not. If a print failure is observed, check that the app reports a generic notice and does not retry. Record the exact candidate and WebKitGTK version separately from physical printer and human accessibility checks.
3. In the synthetic helper fixture, leave the dialog open without submitting, then close the launcher pipe. Confirm the dialog disappears and the helper exits without another keystroke or a new file.

### Native page zoom regression

**Graphical procedure, not a test result.** Follow the [zoom controls](../docs/user/USER_GUIDE.md#zoom-the-native-window) on the packaged Linux window and the macOS preview with a disposable synthetic collection. Do not use the browser service in place of a native window.

1. Enter an unsaved bottle draft and leave the caret in a populated field. Use both zoom-in shortcuts to reach 200% (four steps from 100%). Check that the page reflows, the same field retains focus, and the draft remains editable. At 200% and 320 CSS px effective width, check that Tab and Shift+Tab still work and the focused control and outline remain visible. Then zoom out and reset. On Linux, also try the keypad controls; on macOS, repeat via the **View** menu and check that the actions do not operate behind a close confirmation sheet.
2. Repeat on a reviewed but unsaved flight draw. Verify that zoom stays on the same review, does not reload the main document or send a save request, and keeps the draft when you return to editing. Check both bounds (50% and the platform maximum), reset to 100%, and verify a fresh window starts at 100%.
3. Record OS, exact candidate, WebKit version, keyboard layout, zoom level, effective viewport and actual focus/draft behavior. If using a synthetic request observer, retain only navigation and write counts, not URLs, headers or cookies. Record Orca or VoiceOver observations separately from automated policy checks; see [traceability](../docs/TRACEABILITY.md#native-window-page-zoom).
