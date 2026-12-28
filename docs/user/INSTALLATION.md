# Installation (development build)

Choose one path. Use [Docker Compose or rootless Podman](CONTAINERS.md) for a local browser cellar, [Nix desktop](#linux-desktop) for a private Linux window, or [Nix `serve --owner`](#local-browser-collection) for a separate local browser service without containers. [Try the synthetic demo](#try-the-synthetic-demo) instead if you just want to look around. Use a different private folder for each practice collection and stop the old app before reopening its data elsewhere.

## Nix

**Before any local flake command**, use a clean source folder without `data/`, backups, launch files or other private content. Nix can copy the whole extracted directory into the world-readable Nix store. `--data-dir` only controls the running app. If you have used the Docker or Podman launcher, keep that folder intact and extract a separate clean copy for Nix, or use the GitHub flake URL below.

For the Linux Alpha app, use a graphical session and a recent Nix with `nix-command` and `flakes` enabled. Nix is the only app tool prerequisite: you don't need Git, Docker, Rust, Python or Tesseract to open and use the collection. The first run needs internet access. Run as your normal user. Commands using `.` or `.#` assume a Caskhead checkout; the GitHub flake URL does not. No native release installers have been published.

### Linux desktop

Use a trusted graphical session. From the extracted source folder, run `nix run .#desktop` (see [try without installing](#try-without-installing) for the URL form). This opens the private WebKitGTK window directly to [Collection](OWNER_UI.md#navigate-the-owner-interface); it needs no browser, sign-in file or background service. Close the window and wait for exit before starting another instance on the same collection.

**Switching from the browser preview?** Back up first and stop the old service. For a container collection, prefer a [verified full ZIP restored to a new private directory](CONTAINERS.md#back-up-verify-and-recover) rather than sharing the container bind mount. From the **separate clean source folder**, point `nix run .#desktop -- --data-dir /absolute/private/path` at the restored directory outside both source folders. To launch the same path from the menu, set `CASKHEAD_DATA_DIR` in your graphical session. A different folder opens a different collection. Never copy a launch file. The desktop uses the [same data directory settings](CLI_REFERENCE.md#available-now); there is no desktop-specific data conversion.

Windows, Docker and plain Cargo builds do not include a private window. [Native `serve --owner`](#local-browser-collection) opens a separate browser session and does not inherit desktop authorization.

### Optional local label reading

The Linux desktop package supports optional local label OCR. This is not required to add bottles, attach a PNG photo or use the rest of the app. Provide a trusted local Tesseract executable and English model separately, then launch with both absolute paths:

```sh
caskhead-desktop --tesseract /absolute/path/to/tesseract --tessdata /absolute/path/to/tessdata
```

From a source checkout you can instead run `nix run .#desktop -- --data-dir /absolute/private/test-cellar --tesseract /absolute/path/to/tesseract --tessdata /absolute/path/to/tessdata`. Replace all three example paths. Test with a synthetic PNG containing `Name: Winter Rye`, `Brand: Frost Valley` and `750 mL` on separate lines. **Add bottle** should offer **Scan a label**. If the engine or English model is unavailable, use manual entry.

The model directory must contain `eng.traineddata`. Use the executable itself, not a wrapper. The menu launch without flags stays manual, and desktop OCR does not enable a LAN listener. See [scanning a label on desktop](USER_GUIDE.md#scan-a-label-on-linux-desktop).

### Declarative installation

**Recommended for regular use.** Add this input to your configuration flake, not to Caskhead itself:

```nix
inputs.caskhead.url = "github:sandmhan/caskhead/develop";
```

Include `caskhead` in your `outputs` arguments. Add **one** of these inline modules to the appropriate `modules` list inside `outputs`, where `caskhead` is in scope.

**NixOS** (system-wide) or **nix-darwin** ([macOS qualification only](#macos-desktop-preview)):

```nix
({ pkgs, ... }: {
  environment.systemPackages = [
    caskhead.packages.${pkgs.stdenv.hostPlatform.system}.desktop
  ];
})
```

**Home Manager** (one user):

```nix
({ pkgs, ... }: {
  home.packages = [
    caskhead.packages.${pkgs.stdenv.hostPlatform.system}.desktop
  ];
})
```

Apply your configuration as usual. Keep `flake.lock` to pin the selected revision until you update the input. On Linux, open **Caskhead** from the applications menu. If Nix applications are missing, check that the profile’s `share` directory is in `XDG_DATA_DIRS` and sign back in.

### Try without installing

```sh
nix run github:sandmhan/caskhead/develop#desktop
```

This runs the development branch. From a checkout, use `nix run .#desktop` for that revision. Neither changes your profile or system configuration. Nix may cache the build, and Caskhead saves your local collection. For reliable offline use, keep an installed profile entry or run `nix build .#desktop` from a checkout while online and keep its `result` link. Launch `./result/bin/caskhead-desktop` from that checkout later. An uninstalled, unrooted build can disappear from the store.

### Try the synthetic demo

From the source folder in a graphical Linux session, run `nix run .#demo` with no arguments. Each launch opens a fresh fictional collection and prints **Synthetic demo directory**. To keep edits, close the window and run `nix run .#desktop -- --data-dir '/path/to/printed-demo-directory/collection'` with the actual path. This is a Linux-only demo; it never opens your regular collection. See the [demo guide](DEMO.md) for what to try.

### Optional: imperative user profile installation

If you installed Nix just for Caskhead or don’t maintain a Nix configuration, you can keep the app available offline this way. **This command persistently changes your user profile** outside your declarative configuration:

```sh
nix profile install github:sandmhan/caskhead/develop#desktop
```

From a checkout, the equivalent is `nix profile install .#desktop`. This installs the launcher, not a `caskhead` command on `PATH`; use `nix run github:sandmhan/caskhead/develop -- COMMAND` or run the CLI from the matching checkout. Use `nix profile list` to identify the entry and `nix profile remove <name>` to remove it. Removing the package does not delete your collection. Before changing revisions, read [Upgrade Caskhead](UPGRADES.md).

### Native installer candidates

The [Debian/Ubuntu](DEBIAN.md) and [Arch Linux](ARCH.md) recipes are for development qualification, not the Alpha quickstart. There is no published `.deb`, macOS `.pkg` or Arch/AUR release. See the [installer release gate](../development/RELEASE_PROCESS.md#before-tagging).

### macOS desktop preview

**Use synthetic data only on macOS 14 or newer.** The `test_listener` and interrupted owner request fixes (#293 and #303) are in this source, but package and graphical launch qualification remains pending. If an earlier build failed in `caskhead-window`, keep the original practice folder. From the source folder, set `CELLAR_HOME` to the absolute private practice folder printed earlier, or use the terminal where it is already set. Don't disable checks:

```sh
test -d "${CELLAR_HOME:?Set CELLAR_HOME to the existing practice folder}" &&
  nix --extra-experimental-features 'nix-command flakes' build .#desktop \
    --out-link "$CELLAR_HOME/desktop" &&
  "$CELLAR_HOME/desktop/bin/caskhead-desktop" --data-dir "$CELLAR_HOME/collection"
```

**Browser workaround:** With the desktop closed, the separate default Mac CLI skips the viewer build. In the same folder and terminal:

```sh
test -d "${CELLAR_HOME:?Set CELLAR_HOME to the existing practice folder}" &&
  nix --extra-experimental-features 'nix-command flakes' run . -- \
    serve --owner --data-dir "$CELLAR_HOME/collection"
```

Follow [browser sign-in](#local-browser-collection) using only the printed `127.0.0.1` URL. Keep the code private. Press Ctrl+C to stop the server before retrying the desktop.

Before the #303 fix, starting a separate browser via locked Cargo with `LIBSQLITE3_SYS_USE_PKG_CONFIG` unset was reported to work while the desktop build failed. That workaround did not validate the native package. Try the separate Nix CLI above first; report the exact revision and sanitized diagnostic if the current desktop build fails. Do not bypass checks.

To check Finder launch in a separate synthetic-data test account, run `nix build .#desktop` from the source folder and open **Caskhead** under `result/Applications`. The Finder launch uses that account's default data path unless `CASKHEAD_DATA_DIR` is set in the graphical environment. Keep the build link for offline use. The default Mac CLI package does not include the viewer.

The preview targets direct access to the local collection without a browser, launch file or code. If the private window cannot establish its isolated connection, stop there. Do not change system proxy settings or try to visit the private window's address. The preview does not support picking files or saving downloads. Use the [CLI](CLI_REFERENCE.md#create-a-backup) for backups after closing the window. See the [desktop checks](../../desktop/README.md) before testing.

### Local browser collection

Use a trusted local browser profile and a private folder outside the source tree. From the extracted source folder, start with a fresh fictional collection:

```sh
cellar=$(mktemp -d "$HOME/caskhead-practice.XXXXXXXX") &&
  printf 'Private practice folder: %s\n' "$cellar" &&
  nix run . -- serve --owner --port 0 --data-dir "$cellar"
```

Open the printed `http://127.0.0.1:PORT/owner/login`, not `localhost` or `/healthz`. Use **Choose your sign-in file** to select the newest `owner-PORT-*.txt` from the printed folder, then **Sign in** within five minutes. Keep the one-time file private. Stop with Ctrl+C. To reopen, run just `nix run . -- serve --owner --port 0 --data-dir "$cellar"` with the same folder path and sign in with the new file. `--port 0` chooses a free local port; it can change on restart. Don't run another service against the same data or use phone/LAN flags for this path.

For an offline relaunch, build while online with `nix build . --out-link result-cli`, keep the link, and use `./result-cli/bin/caskhead serve --owner --port 0 --data-dir "$cellar"` in place of `nix run`. Keep and record the absolute data path separately from the build link.

### Local health service

To test just the service:

```sh
nix run . -- serve
```

Open http://127.0.0.1:8080/healthz or run `curl --fail http://127.0.0.1:8080/healthz`. Expect `ok`, not a collection UI. For a busy port, append `--port 0` and use the printed URL. The server listens only on this computer. Stop with Ctrl+C. The separate [phone preview](USER_GUIDE.md#pair-a-phone-native-preview) requires explicit opt-in on trusted private Wi-Fi. Never forward either port to the internet.

The [OS data directory](CLI_REFERENCE.md) persists independently of the package. To choose your own, append `--data-dir /absolute/private/path` on **every** launch. Keep this directory outside the checkout and the Nix store. [Back up before upgrading](BACKUP_RESTORE.md).

For repeat offline use, run `nix build .` while online, keep the resulting `result` symlink and run `./result/bin/caskhead serve` without network access. `nix run --offline . -- serve` also works with an unchanged checkout and all inputs and build outputs still cached. Garbage collection can remove unrooted store paths; rebuild online if needed. Neither command downloads assets at runtime.

Linux x86_64 has been exercised locally. The flake also defines Linux ARM64 and macOS ARM64 and Intel outputs. Evaluation alone is not a platform test. Intel Mac uses the last supported Nixpkgs series (26.05); security maintenance is due to end in 2026. Platform qualification remains open.

### Optional Nix OCR build

The default package still builds without OCR support and needs no OCR engine. To build the optional native OCR-enabled package, start in the checkout while online:

```sh
nix build .#ocr --out-link result-ocr
```

Use an unused out-link name if `result-ocr` already exists. The separate `result-ocr` symlink preserves the default `result` link and keeps this output rooted for offline use. Install a trusted Tesseract executable and English model separately before going offline; neither is bundled or downloaded at runtime. With both available locally, launch directly without internet access:

```sh
./result-ocr/bin/caskhead serve --owner --lan 192.168.1.10:8081 --accept-plaintext \
  --tesseract /absolute/path/to/tesseract --tessdata /absolute/path/to/tessdata
```

Replace the example address with your computer's own private IPv4 address. Provide trusted absolute paths to the executable itself (not a wrapper) and to a directory containing `eng.traineddata`. This explicitly enables a separate plaintext HTTP listener: use only trusted private Wi-Fi and never forward the port to the internet. See the [CLI reference](CLI_REFERENCE.md#enable-the-optional-paired-ocr-api) for opt-in and failure behavior and the [label reader guide](USER_GUIDE.md#read-a-label-optional) for review. Use the same private data directory on every launch; add `--data-dir /absolute/private/path` if overriding the default.

## Install the browser app

This optional web app opens the owner site in its own window where supported. It is not the native desktop app. Browser and OS support varies. Chromium-based browsers can treat HTTP on `127.0.0.1` as a secure context. That exception does not extend to a [phone on private Wi-Fi](USER_GUIDE.md#pair-a-phone-native-preview).

1. Start **one** owner server on a fixed port. The [container launchers](CONTAINERS.md) use 8080. For the [Nix example](#local-browser-collection), replace `--port 0` with `--port 8080` if free, or another fixed port. Keep the same data directory and origin (scheme, host and port) each time. A different port leaves the icon pointing at the old address.
2. Open the printed `http://127.0.0.1:PORT/owner/login` on that computer. From sign-in or the default Collection page, use the address-bar install icon. On Linux, Chrome also offers **Cast, save, and share → Install page as app**; in Edge, look under **Apps**. On macOS you can use a supported Chromium browser or Safari’s **File → Add to Dock** where offered. Menu names vary. If unavailable, use the normal tab. Never disable browser security to install.
3. **Reopen:** start the server first, then select the icon. It opens sign-in; a valid session goes straight to Collection. After a restart use the new sign-in file. No service worker or offline copy of the collection is installed.
4. **Stop:** sign out, close the window and stop the server with Ctrl+C or the [container stop command](CONTAINERS.md#stop-and-reopen). Closing the window alone does neither.
5. **Update:** back up first. Stop the old server, update the executable or [change container versions](CONTAINERS.md#change-versions), then restart at the same origin and reopen. The browser icon does not update the server.
6. **Uninstall:** sign out and remove Caskhead from the browser’s app menu or OS app settings. Removing the icon does not stop the server or delete the collection directory.

## Development

From the checkout with Git and Nix installed, enter `nix develop --no-update-lock-file`. The locked shell supplies Rust, Cargo, a C compiler, rustfmt, Clippy, SQLite CLI, curl, nixfmt, Bash, Git, jq, Node.js 24 (build-time UI verification), Python, ShellCheck and the Docker client with Compose and Buildx. Linux also gets the namespace and network tools for the isolated smoke tests. The shell does not install a Docker daemon or grant access to one. Graphical testing still needs a desktop session; use the [desktop package](#linux-desktop) for the native window, not a plain Cargo build.

```sh
cargo fmt --all -- --check
cargo test --locked
node --test tests/*.test.cjs
docker compose -f compose.yaml config
```

The first Cargo build needs access to the locked crates. The last command checks the Compose configuration without starting a container. See [CI checks](../development/CI_CD.md) and the [Cargo alternative](../../README.md#try-the-health-check).

<a id="docker-compose"></a>

## Docker Compose and rootless Podman

Start with the [native Linux quick start](CONTAINERS.md#native-linux-quick-start) for Docker Compose or rootless Podman. Neither needs a VM on Linux. For Mac, follow the [Docker Desktop](CONTAINERS.md#macbook-quick-start--docker-desktop-first) or [local rootless Podman Machine](CONTAINERS.md#use-a-local-rootless-podman-machine) instructions. Both launch the authenticated browser collection, not the native window or phone listener. Use the source ZIP to build, or pair a matching source ZIP with the separate Docker or Podman Linux CI image archive to skip the build. Nix and Git are not required. Recipient macOS, Docker Desktop and Windows qualification remain pending.
