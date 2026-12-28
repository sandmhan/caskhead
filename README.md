# Caskhead

![Copper line art of a barrel head, a whiskey bottle and a tasting glass on a dark ledger.](docs/screenshots/caskhead-header.svg)

[![License: MIT](docs/screenshots/license-mit.svg)](LICENSE)

**A private, local-first whiskey cellar.** Track individual bottles, not just releases: what’s sealed, what’s open, how much is left, and where it’s stored. Keep tasting notes and a wishlist; plan blind flights, track infinity blends, and fill out collectible sets. Your collection stays on your computer. There’s no cloud account, telemetry, or online bottle lookup.

[Start here](START_HERE.md) · [Visual tour](#visual-tour) · [Caskhead manual](docs/user/CASKHEAD.md) · [Troubleshooting](docs/user/TROUBLESHOOTING.md)

**Linux desktop Alpha.** Start with fictional bottles, not your only collection record. macOS is a synthetic-data qualification preview. Physical phone, cross-platform recovery and human accessibility checks are still open. See the [roadmap](docs/ROADMAP.md) and [acceptance evidence](docs/ACCEPTANCE.md).

## Quickstart

**The redesigned owner UI is now the default in source builds.** [Try the new collection or temporarily switch back](docs/user/OWNER_UI.md) with Nix, Docker Compose or rootless Podman. Earlier images and some screenshots below still show the previous interface. Use the source from the revision you want to test.

**Portable browser distribution is the priority, not yet qualified.** The target is a versioned prebuilt OCI image for `linux/arm64` and `linux/amd64`, with Docker Compose as standard and rootless Podman first-class. For a no-build trial on Linux, follow the [prebuilt Podman instructions](docs/user/CONTAINERS.md#optional-prebuilt-image-rootless-podman-on-linux) for amd64 or arm64, or the [prebuilt Docker Compose instructions](docs/user/CONTAINERS.md#optional-prebuilt-image-docker-compose-on-linux-x86-64) for amd64. Verify the matching CI artifact, load it and sign in. These are short-lived previews, not a versioned release or Mac qualification. See [what still needs verification](docs/ACCEPTANCE.md#portable-oci-qualification).

**MacBook or Linux, source-build preview without Nix:** extract the [source ZIP](https://github.com/sandmhan/caskhead/archive/refs/heads/develop.zip) into a private folder under Home. On Mac start Docker Desktop and open Terminal in the extracted folder. Run `DOCKER_CONTEXT=desktop-linux bash bootstrap-docker.sh`. On Linux use `bash bootstrap-docker.sh` (Docker Engine 28+ with Compose and Buildx). Or run `bash bootstrap-podman.sh` with [rootless Podman or a local Podman Machine](docs/user/CONTAINERS.md). Mac engine qualification is pending. After startup open [Owner sign-in](http://127.0.0.1:8080/owner/login) and choose the newest `data/owner-8080-*.txt` within five minutes. Never share this file. **Keep the folder:** `data` holds your collection. See [stop, reopen, back up and upgrade](docs/user/CONTAINERS.md).

**New to Caskhead? [Follow the first-run walkthrough](START_HERE.md).** It starts with the official Nix installer and a source ZIP (no Git needed), then takes you through opening your own private practice cellar, adding, editing and finding a bottle, recording a tasting, reopening the app, and verifying a backup in a separate restored copy.

On a trusted graphical Linux desktop, **Nix is the only project tool you need to install** to build and run Caskhead. The first build needs internet access; the app runs offline once built and available locally. Native `.deb` and `.pkg` installers are not available in Alpha. The [graphical installer release checks](docs/development/RELEASE_PROCESS.md#before-tagging) remain required before tagging a release.

| I want to… | Start here |
| --- | --- |
| Create an empty, private cellar | [Build and open a private collection](START_HERE.md#2-open-a-new-private-collection) after completing the [Nix and source setup](START_HERE.md#1-get-nix-and-the-source). |
| Look around without opening my own cellar | [Run the separate illustrated demo](START_HERE.md#try-the-demo) after setup. It starts fresh each time with 14 fictional bottles. |
| Keep the app in my applications menu | [Declarative NixOS or Home Manager installation](docs/user/INSTALLATION.md#declarative-installation), or [optional Nix profile installation](docs/user/INSTALLATION.md#optional-imperative-user-profile-installation). |

## Visual tour

These Linux desktop captures use synthetic data. Select an image to open it at full size.

### Browse the collection

[![Starlit Rye search results show two illustrated purchases: one opened at 56% and one sealed at 100%.](docs/screenshots/alpha-collection.png)](docs/screenshots/alpha-collection.png)

Each card is a separate purchase. Expand **Bottle ID** and choose **Copy full Bottle ID** for an [exact search](docs/user/USER_GUIDE.md#find-an-exact-bottle-id). The short endings distinguish these two bottles; they aren’t search keys.

### Browse by photo

[![Christmas mode on the photo shelf, with four illustrated bottles and their remaining volumes.](docs/screenshots/alpha-shelf.png)](docs/screenshots/alpha-shelf.png)

Select [Shelf view](docs/user/SHELF.md) to put photos first. Turn on [Christmas mode](docs/user/USER_GUIDE.md#christmas-decorations) for a festive touch. Neither changes your records.

### View a saved bottle photo

[![Bottle photo dialog showing the navy and gold Starlit Rye illustration on the opened purchase.](docs/screenshots/alpha-bottle-photo.png)](docs/screenshots/alpha-bottle-photo.png)

Use **More actions** → **Bottle photo** to [check or replace the image](docs/user/USER_GUIDE.md#bottle-photos) for that purchase.

### Review before saving

[![Dark-mode review of Winter Rye, 750 mL, $42.50, stored on North shelf.](docs/screenshots/alpha-bottle-review.png)](docs/screenshots/alpha-bottle-review.png)

Check a new bottle’s details before saving. [Add another of the same release](docs/user/USER_GUIDE.md#add-a-sealed-bottle) without overwriting the first purchase. [Local label reading](docs/user/USER_GUIDE.md#scan-a-label-on-linux-desktop) is optional and needs a separate Tesseract engine and English model.

### Check the dashboard

[![Collection dashboard with sealed, opened and finished counts, acquisition costs grouped by currency, and a US proof summary.](docs/screenshots/alpha-dashboard.png)](docs/screenshots/alpha-dashboard.png)

The [dashboard](docs/user/USER_GUIDE.md#view-the-collection-dashboard) covers all nonarchived bottles regardless of the current collection filters. Costs stay in their original currencies.

## Documentation

- **Learn by doing:** [First-run walkthrough](START_HERE.md) or [illustrated demo](START_HERE.md#try-the-demo).
- **Do a task:** [User guide](docs/user/USER_GUIDE.md) for steps such as adding photos or setting up a blind flight; [backup and restore](docs/user/BACKUP_RESTORE.md) and [troubleshooting](docs/user/TROUBLESHOOTING.md) for recovery.
- **Look something up:** [Caskhead manual](docs/user/CASKHEAD.md) for a searchable GUI and CLI overview; [CLI reference](docs/user/CLI_REFERENCE.md) for command options and exit behavior.
- **Understand the design:** [System design](docs/architecture/SYSTEM_DESIGN.md) and [data portability](docs/architecture/DATA_PORTABILITY.md).

## Keep your data

Caskhead stores your collection in SQLite and photos on disk. The desktop and CLI share the same data directory; if you already have a cellar, [check the migration guidance](docs/user/INSTALLATION.md#linux-desktop) before opening it. Keep data outside the source tree and version control.

Close Caskhead before changing versions. [Make a full ZIP backup](docs/user/BACKUP_RESTORE.md#download-a-full-backup-native-desktop) before upgrades, keep it on protected storage, and [verify it](docs/user/BACKUP_RESTORE.md#verify-a-backup). Backups are **not encrypted**. The ZIP includes archived bottles and photo history. CSV exports and automatic upgrade snapshots are not full backups. [Practice recovering to a new directory](START_HERE.md#5-verify-a-backup-and-open-a-separate-restored-copy).

## Other ways to run

The separate [browser owner preview](docs/user/USER_GUIDE.md#desktop-sign-in-native-only) requires `serve --owner` and a local sign-in file. The desktop does not enable phone access. The [opt-in phone preview](docs/user/USER_GUIDE.md#pair-a-phone-native-preview) uses plaintext HTTP on trusted private Wi-Fi only. Never forward ports or expose Caskhead to the internet.

### Try the health check

From the source folder, run `nix --extra-experimental-features 'nix-command flakes' run . -- serve`. Open [the loopback health endpoint](http://127.0.0.1:8080/healthz) and expect `ok`, not the owner UI. Stop with Ctrl+C. The [container launchers](docs/user/CONTAINERS.md) start the authenticated browser UI instead. For contributors with Rust and build-time Node.js 24, `cargo run --locked -- serve` is the CLI-only alternative; it does not provide the private desktop window.

## Contributing

See the [contribution guide](CONTRIBUTING.md) and [issue tracker](https://github.com/sandmhan/caskhead/issues). Use synthetic data in examples and bug reports. Report vulnerabilities privately as described in the [security policy](SECURITY.md).

[Installation](docs/user/INSTALLATION.md) · [Changelog](CHANGELOG.md) · [MIT License](LICENSE)
