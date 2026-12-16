# Installation (development build)

## Nix

Use a Git checkout with a recent Nix and the `nix-command` and `flakes` features enabled. Start in the checkout directory. The first build needs internet access for pinned sources and tools. Run as your normal user:

```sh
nix run . -- serve
```

Open http://127.0.0.1:8080/healthz or run `curl --fail http://127.0.0.1:8080/healthz`. Expect `ok`, not a collection UI. For a busy port, append `--port 0` and use the printed URL. The server listens only on this computer. Stop with Ctrl+C. The separate [phone preview](USER_GUIDE.md#pair-a-phone-native-preview) requires explicit opt-in on trusted private Wi-Fi. Never forward either port to the internet.

The [OS data directory](CLI_REFERENCE.md) persists independently of the package. To choose your own, append `--data-dir /absolute/private/path` on **every** launch. Keep this directory outside the checkout and the Nix store. [Back up before upgrading](BACKUP_RESTORE.md).

For repeat offline use, run `nix build .` while online, keep the resulting `result` symlink and run `./result/bin/caskhead serve` without network access. `nix run --offline . -- serve` also works with an unchanged checkout and all inputs and build outputs still cached. Garbage collection can remove unrooted store paths; rebuild online if needed. Neither command downloads assets at runtime.

Linux x86_64 has been exercised locally. The flake also defines Linux ARM64 and macOS ARM64 and Intel outputs. Evaluation alone is not a platform test. Intel Mac uses the last supported Nixpkgs series (26.05); security maintenance is due to end in 2026. Platform qualification remains open.

### Private Linux desktop window (adapter preview)

The [desktop command](CLI_REFERENCE.md#open-the-private-linux-desktop-window-adapter-preview) needs a build with a bundled GTK 3/WebKitGTK helper. The helper and app launcher are not yet registered in the Nix package. For the collection UI in this development build, use the [browser-based owner preview](USER_GUIDE.md#desktop-sign-in-native-only). Compose remains health-only.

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

`nix develop` provides Cargo, Rust, a C compiler, rustfmt, Clippy, SQLite CLI, curl and nixfmt. See [CI checks](../development/CI_CD.md) and the [Cargo alternative](../../README.md#try-the-health-check).

## Docker Compose

Use a current Docker installation (Engine 28+ with standard bridge networking and Compose v2 or newer) and a fresh Git checkout. Use Linux containers on Docker Desktop. These development instructions target Linux; macOS and Windows Docker Desktop checks are still pending. Use synthetic data only.

From the checkout, as a regular Linux user with access to Docker:

```sh
mkdir -m 700 data
export CASKHEAD_UID="$(id -u)" CASKHEAD_GID="$(id -g)"
docker compose up --build
```

Create `data` only once. Compose requires that directory and mounts it at `/data`. On Linux with standard Docker, the exported IDs let the container write as the directory owner. Repeat the export in each new shell if your IDs differ from the defaults (`1000:1000`). Never set the user to root or grant everyone write access. For Docker Desktop, share the checkout with Docker, create a private `data` folder and use the defaults if the mount is writable. If startup reports a permissions error, check directory ownership, sharing settings and any daemon user mapping before retrying.

The first build needs internet access. Check `docker compose ps` for `healthy` and open http://127.0.0.1:8080/healthz for `ok`. If port 8080 is occupied, stop the conflicting development instance or use native `serve --port 0` instead. Do **not** change the mapping to a public address, use host networking or attach other containers to this network. There is no LAN mode.

Stop with Ctrl+C or `docker compose down`. To restart offline from the same directory with the built image still present, run `docker compose up --no-build --pull never`. The SQLite database stays in `./data` even when containers are removed. Keep that directory when replacing the checkout; deleting the checkout also deletes its data. Never run two instances against it. [Back up before upgrades](BACKUP_RESTORE.md).
