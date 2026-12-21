# Installation (development build)

## Nix

Use a Git checkout with a recent Nix and the `nix-command` and `flakes` features enabled. Start in the checkout directory. The first build needs internet access for pinned sources and tools. Run as your normal user.

### Linux desktop

In a trusted graphical session, install the app into your user profile once:

```sh
nix profile install .#desktop
```

Open **Caskhead** from the applications menu. If the menu does not include Nix applications, check that the profile's `share` directory is in your desktop session's `XDG_DATA_DIRS` and sign back in to the desktop. You can also run `nix run .#desktop` from the checkout to try the app without installing. The profile keeps the installed build available offline. The package includes a private WebKitGTK viewer; a running service and a separate browser are not needed.

**Switching from the browser preview?** Back up first and stop the old service. The app uses the [same data directory settings](CLI_REFERENCE.md). If you previously passed `--data-dir`, set `CASKHEAD_DATA_DIR` to that absolute path in your graphical session before launching from the menu, or use `nix run .#desktop -- --data-dir /absolute/private/path`. A different folder opens a different collection. Never copy a launch file. There is no desktop-specific data conversion.

Windows, Docker and plain Cargo builds do not include a private window. The [separate browser service](USER_GUIDE.md#desktop-sign-in-native-only) still requires explicit owner access; no browser receives a desktop session.

The Linux desktop package supports optional local label OCR. Install a trusted Tesseract executable and English model separately, then launch from the installed profile with both absolute paths:

```sh
caskhead-desktop --tesseract /absolute/path/to/tesseract --tessdata /absolute/path/to/tessdata
```

From a source checkout you can instead run `nix run .#desktop -- --data-dir /absolute/private/test-cellar --tesseract /absolute/path/to/tesseract --tessdata /absolute/path/to/tessdata`. Replace all three example paths. Test with a synthetic PNG containing `Name: Winter Rye`, `Brand: Frost Valley` and `750 mL` on separate lines. **Add bottle** should offer **Scan a label**. If the engine or English model is unavailable, use manual entry.

The model directory must contain `eng.traineddata`. Use the executable itself, not a wrapper. The menu launch without flags stays manual, and desktop OCR does not enable a LAN listener. See [scanning a label on desktop](USER_GUIDE.md#scan-a-label-on-linux-desktop).

### macOS desktop preview

For qualification on macOS 14 or newer, use a separate test account and synthetic data only. The Mac build and graphical launch have not been verified. From the checkout, run `nix build .#desktop`. In Finder, open **Caskhead** under `result/Applications`. Keep the build link in place for offline use. The default Mac CLI package does not include the viewer.

The preview targets direct access to the local collection without a browser, launch file or code. If the private window cannot establish its isolated connection, stop there. Do not change system proxy settings or try to visit the local address. The preview does not support picking files or saving downloads. Use the [CLI](CLI_REFERENCE.md) for backups after closing the window. See the [desktop checks](../../desktop/README.md) before testing.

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

## Development

From the checkout with Git and Nix installed, enter `nix develop --no-update-lock-file`. The locked shell supplies Rust, Cargo, a C compiler, rustfmt, Clippy, SQLite CLI, curl, nixfmt, Bash, Git, jq, Node.js, Python, ShellCheck and the Docker client with Compose and Buildx. Linux also gets the namespace and network tools for the isolated smoke tests. The shell does not install a Docker daemon or grant access to one. Graphical testing still needs a desktop session; use the [desktop package](#linux-desktop) for the native window, not a plain Cargo build.

```sh
cargo fmt --all -- --check
cargo test --locked
node --test tests/*.test.cjs
docker compose -f compose.yaml config
```

The first Cargo build needs access to the locked crates. The last command checks the Compose configuration without starting a container. See [CI checks](../development/CI_CD.md) and the [Cargo alternative](../../README.md#try-the-health-check).

## Docker Compose

Use a current Docker installation (Engine 28+ with standard bridge networking and Compose v2 or newer) and a fresh Git checkout. Use Linux containers on Docker Desktop. These development instructions target Linux; macOS and Windows Docker Desktop checks are still pending. Use synthetic data only.

This starts a **health service only**, not the native app, owner UI or phone pairing. Use a trusted checkout as a regular Linux user with access to a local Docker Engine, Buildx and Compose with `up --wait`. The script needs Bash, GNU coreutils and curl. The development shell supplies the client tools if you use Nix; Nix is not required for Docker.

```sh
./bootstrap-docker.sh
docker compose -f compose.yaml ps
```

The launcher creates `./data` if absent and checks that it is private (mode `700`), writable, owned by you and not a symlink. It passes your user and group IDs to Compose for the `/data` bind mount. It builds and starts in the background, waits for health and prints `ok` after checking the loopback response. If startup fails, check `docker compose -f compose.yaml ps`, ownership, sharing settings and daemon user mapping. Never set the user to root or grant everyone write access. For a manual Docker Desktop trial, share the checkout, create a private `data` folder and use `docker compose -f compose.yaml up --build` with the defaults (`1000:1000`) if the mount is writable; the Linux script does not check Desktop file permissions.

The first build needs internet access. Check `docker compose ps` for `healthy` and open http://127.0.0.1:8080/healthz for `ok`. If port 8080 is occupied, stop the conflicting development instance or use native `serve --port 0` instead. Do **not** change the mapping to a public address, use host networking or attach other containers to this network. There is no LAN mode.

Stop with `docker compose -f compose.yaml down`. To restart offline from the same directory with the built image still present, run `./bootstrap-docker.sh --no-build` on Linux or `docker compose -f compose.yaml up --no-build --pull never` manually. The SQLite database stays in `./data` even when containers are removed. Keep that directory when replacing the checkout; deleting the checkout also deletes its data. Never run two instances against it. [Back up before upgrades](BACKUP_RESTORE.md).
