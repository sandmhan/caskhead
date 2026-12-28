# Caskhead

![Copper line art of a barrel head, a whiskey bottle and a tasting glass on a dark ledger.](docs/screenshots/caskhead-header.svg)

[![License: MIT](docs/screenshots/license-mit.svg)](LICENSE)

**A private, local-first whiskey cellar.** Track individual bottles, including what’s open, how much is left and where it’s stored. Record tastings, maintain a wishlist, plan blind flights, track infinity blends and complete sets. Your collection stays on your computer. No cloud account, telemetry or online bottle lookup.

[First bottle walkthrough](START_HERE.md) · [Visual tour](#visual-tour) · [User guide](docs/user/USER_GUIDE.md) · [Troubleshooting](docs/user/TROUBLESHOOTING.md)

## Quickstart

**Docker Compose, rootless Podman and Nix open the same redesigned collection by default.** Choose a browser or a private desktop window. This is an Alpha: start with fictional bottles, not your only copy of a collection.

[Download the develop source ZIP](https://github.com/sandmhan/caskhead/archive/refs/heads/develop.zip), extract it into a private, non-synced folder under your home directory and open a terminal there. The folder should contain `compose.yaml` and `flake.nix`. Use your regular account. The first build needs internet access; you don’t need to install Rust or Node yourself.

### Browser with Docker or Podman

On native Linux, [check your local engine](docs/user/CONTAINERS.md#native-linux-quick-start) and keep port 8080 free. Use **one** engine. Both launchers build the app from the same Dockerfile, start it on `127.0.0.1:8080` and keep the database and photos in `./data` on your computer. No Nix or separate database server is needed.

| On Linux | First start | Stop | Reopen the same image offline |
| --- | --- | --- | --- |
| Docker Engine 28+ with Compose and Buildx | `bash bootstrap-docker.sh` | `docker compose -f compose.yaml down` | `bash bootstrap-docker.sh --no-build` |
| Rootless Podman, no Compose provider needed | `bash bootstrap-podman.sh` | `bash bootstrap-podman.sh --stop` | `bash bootstrap-podman.sh --no-build` |

**Optional on Linux:** [try the fictional catalog](docs/user/CONTAINERS.md#try-a-local-catalog-on-linux) with either launcher after your first build. Repeat the catalog setting whenever you reopen with that file.

**On a Mac**, follow the [Docker Desktop](docs/user/CONTAINERS.md#macbook-quick-start--docker-desktop-first) or [local rootless Podman Machine](docs/user/CONTAINERS.md#use-a-local-rootless-podman-machine) setup first. Use the same context or machine for every command. Both Mac paths are previews.

1. After `ok`, open [Owner sign-in](http://127.0.0.1:8080/owner/login) on the same computer. Use `127.0.0.1`, not `localhost`.
2. Select **Choose your sign-in file**, pick the newest `data/owner-8080-*.txt` and choose **Sign in** within five minutes. Never share the file. If it expires, stop and reopen for a fresh one.
3. In **Collection**, choose **Add bottle**. [Try a purchase and tasting](START_HERE.md#3-add-find-and-update-a-bottle). To finish, use **Owner settings → Sign out**, then stop the container. Closing the tab alone does not stop it.

**Keep the folder.** Reopen from that same folder. `--no-build` reuses an existing image; it does not upgrade an old one. See [container setup and recovery](docs/user/CONTAINERS.md) for prerequisites, verified matching CI archives when available, backups and upgrades. There is no versioned public image to pull yet.

Prefer a separate browser window? On supported browsers, [install Caskhead from the browser menu](docs/user/INSTALLATION.md#install-the-browser-app). The icon opens the local owner site; it does not start the server or replace sign-in.

### Private window or browser with Nix

**Use a separate, clean source folder for Nix.** Never run a local flake from the folder where Docker or Podman created `data/`. Nix can copy an extracted source directory, including private files, into the world-readable Nix store. Extract the ZIP again elsewhere and keep collections and backups outside that copy.

With [Nix and flakes enabled](docs/user/INSTALLATION.md), use one of these commands from the source folder. For instructions that don’t require changing your Nix configuration, follow [Start here](START_HERE.md#1-get-nix-and-the-source).

| I want to… | Command | What opens |
| --- | --- | --- |
| Explore 14 fictional bottles | `nix run .#demo` | A fresh illustrated demo on a graphical Linux desktop. It resets on each run. |
| Keep a private practice cellar | `nix run .#desktop -- --data-dir "$HOME/caskhead-practice"` | A private Linux window without browser sign-in. Choose an unused path for your first trial; reuse it to reopen. |
| Use the browser without containers | `nix run . -- serve --owner --port 0 --data-dir "$HOME/caskhead-practice"` | Open the printed sign-in URL. Choose the matching `owner-PORT-*.txt` in the practice directory. Stop with Ctrl+C. |

Close one instance before opening another on the same directory. Native `--data-dir` is **not** the container’s `./data`. See [desktop installation](docs/user/INSTALLATION.md) for application menus, offline build links and the macOS preview.

## Visual tour

These are captures of the redesigned UI with fictional data. Select a screenshot for the full-size view.

### Browse the collection

[![Paper theme: the Shelf shows illustrated purchases, search and filters, with Beacon Mini in focus.](docs/screenshots/owner-shelf.png)](docs/screenshots/owner-shelf.png)

Choose **Shelf**, **Cards** or **Table**. Enter a name or brand and choose **Apply**. Open **Filters & sort** to narrow the results. Select a bottle’s name to work with that purchase. Use **Copy Bottle ID** for an [exact search](docs/user/USER_GUIDE.md#find-an-exact-bottle-id), not the short ending shown on the shelf.

### Inspect a bottle and record a tasting

| Purchase details | Tasting history |
| --- | --- |
| [![Narrow purchase detail for Starlit Rye with an illustrated bottle and a Back to results control.](docs/screenshots/owner-detail.png)](docs/screenshots/owner-detail.png) | [![Verified tasting history for Starlit Rye with nose, palate, finish and notes.](docs/screenshots/owner-history.png)](docs/screenshots/owner-history.png) |

Use **Add tasting** to review and save a note. Choose **History** to read it later. Each purchase has its own [photo](docs/user/USER_GUIDE.md#bottle-photos), contents and [timeline](docs/user/TIMELINE.md).

### See the whole cellar

[![Night theme: Overview shows 14 bottles, recent purchases and a list of open bottles running low.](docs/screenshots/owner-overview.png)](docs/screenshots/owner-overview.png)

**Overview** covers all nonarchived bottles, regardless of the filters in Collection. **Collector tools** opens flights, infinity bottles and collectible sets. **Transfers** leads to CSV import and full backups. For a filtered CSV, use **Export all matches · CSV** in Collection.

If you need the earlier interface, see [temporary legacy fallback](docs/user/OWNER_UI.md#temporary-fallback). Switching views does not undo a save or restore data.

## Keep your data

Caskhead stores records in SQLite and photos on disk. Before changing builds, [make a full ZIP backup](docs/user/BACKUP_RESTORE.md), keep it on separate protected storage and [verify it](docs/user/BACKUP_RESTORE.md#verify-a-backup). ZIPs are **not encrypted**. CSV exports and automatic upgrade snapshots are not full backups. [Practice recovery in a new directory](START_HERE.md#5-verify-a-backup-and-open-a-separate-restored-copy) before relying on a backup.

Keep browser access local; never forward these ports. Container launchers don’t enable phone access. The separate [native phone preview](docs/user/USER_GUIDE.md#pair-a-phone-native-preview) uses plaintext HTTP on trusted private Wi-Fi only.

## Documentation

- **Learn:** [First-run walkthrough](START_HERE.md) · [Illustrated demo](docs/user/DEMO.md) · [Owner navigation](docs/user/OWNER_UI.md#navigate-the-owner-interface)
- **Run:** [Docker Compose and Podman](docs/user/CONTAINERS.md) · [Nix installation](docs/user/INSTALLATION.md) · [Upgrades](docs/user/UPGRADES.md)
- **Look up:** [Caskhead manual](docs/user/CASKHEAD.md) · [CLI reference](docs/user/CLI_REFERENCE.md) · [Data portability](docs/architecture/DATA_PORTABILITY.md)
- **Check support:** [Acceptance evidence](docs/ACCEPTANCE.md) · [Roadmap](docs/ROADMAP.md). Linux CI covers both engines on amd64 and arm64. Physical phones, human accessibility, recipient Mac and cross-platform recovery still need qualification.

### Try the health check

From a [clean source folder](docs/user/INSTALLATION.md#nix), `nix run . -- serve` starts a loopback health endpoint at [127.0.0.1:8080/healthz](http://127.0.0.1:8080/healthz). Expect `ok`, **not** the collection. Stop with Ctrl+C. Use `serve --owner` for the browser interface. Contributors with Rust and build-time Node.js 24 can use `cargo run --locked -- serve` for the health check.

## Contributing

See the [contribution guide](CONTRIBUTING.md) and [issue tracker](https://github.com/sandmhan/caskhead/issues). Use synthetic data in examples and bug reports. Report vulnerabilities privately as described in the [security policy](SECURITY.md).

[Changelog](CHANGELOG.md) · [MIT License](LICENSE)
