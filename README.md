# Caskhead

![Copper line art of a barrel head, a whiskey bottle and a tasting glass on a dark ledger.](docs/screenshots/caskhead-header.svg)

[![License: MIT](docs/screenshots/license-mit.svg)](LICENSE)

**A private, local-first whiskey cellar.** Track each physical bottle separately, even when several share a release. See what’s sealed, what’s open, how much is left, and where to find it. Keep tasting notes, a wishlist, and a dashboard of your collection.

[Quickstart](#quickstart) · [Illustrated demo](docs/user/DEMO.md#start-from-a-linux-checkout) · [Visual tour](#visual-tour) · [User guide](docs/user/USER_GUIDE.md) · [Backup and restore](docs/user/BACKUP_RESTORE.md)

**Status: Linux desktop alpha.** Start with fictional bottles, not your only collection record. macOS is a qualification preview; physical phone, cross-platform recovery, and human accessibility checks are still open. See the [roadmap](docs/ROADMAP.md) and [acceptance evidence](docs/ACCEPTANCE.md).

## Quickstart

Use a trusted graphical Linux session and a recent Nix with `nix-command` and `flakes` enabled. The first build needs internet access; the app runs offline once built and available locally. Native `.deb` and `.pkg` installers are not available in Alpha. [Graphical installer checks](docs/development/RELEASE_PROCESS.md#before-tagging) must pass before a release tag.

### Recommended: declarative installation

[Declare Caskhead in NixOS or Home Manager](docs/user/INSTALLATION.md#declarative-installation), apply your configuration, then open **Caskhead** from your applications menu.

### Try without installing

```sh
nix run github:sandmhan/caskhead/develop#desktop
```

From a source checkout, use `nix run .#desktop` instead. Neither command changes your Nix profile; collection data persists between runs.

### Optional: imperative user profile installation

Use this only if you want a persistent install outside your declarative configuration:

```sh
nix profile install github:sandmhan/caskhead/develop#desktop
```

[Manage or remove the profile entry](docs/user/INSTALLATION.md#optional-imperative-user-profile-installation). Removing the package does not delete your collection.

### Your first bottle

Choose **Add bottle**, enter a name and capacity, then choose **Review bottle** → **Save bottle**. Back in **Collection**, search by name or brand and choose **Apply filters**. Use **More actions** → **Edit contents** to estimate a percentage or enter exact mL. Choose **Add tasting** on the card to record notes and flavor tags. [Optional local label reading](docs/user/USER_GUIDE.md#scan-a-label-on-linux-desktop) needs Tesseract and an English model; you can review suggestions and opt into saving a thumbnail.

The desktop opens without a separate server or sign-in. It uses the same data directory as the CLI; if you already have one, [check the migration guidance](docs/user/INSTALLATION.md#linux-desktop) before opening the app. Close the window when you’re done, or lock your screen if you leave it open.

### Try a photo in a separate demo collection

For a ready-made tour, [generate and open the illustrated demo](docs/user/DEMO.md#start-from-a-linux-checkout) from a Linux checkout with Python 3. It has 14 fictional bottles with distinct images, eight tasting notes and four wishes. Each run creates a fresh copy.

Or start empty on Linux with a private temporary data directory instead of opening your real cellar:

```sh
demo_dir=$(mktemp -d /tmp/caskhead-demo.XXXXXXXX) &&
  nix run github:sandmhan/caskhead/develop#desktop -- --data-dir "$demo_dir"
```

1. Add and save a fictional bottle, then open **More actions** → **Bottle photo** on its card.
2. Choose a locally made, nonpersonal still PNG (for example, a drawing of a bottle), then choose **Save photo**. Follow the [photo guide](docs/user/USER_GUIDE.md#bottle-photos) to check the saved image.
3. To reopen the demo, run just the `nix run` line again in the same shell. When finished, close Caskhead and remove only the temporary folder named by `$demo_dir`.

## Visual tour

These Linux desktop views use synthetic data. Select a screenshot to open it at full size.

### Browse the collection

[![Starlit Rye search results show two illustrated purchases: one opened at 56% and one sealed at 100%.](docs/screenshots/alpha-collection.png)](docs/screenshots/alpha-collection.png)

Each card is a separate purchase. Search, sort, or [filter by status, location or tag](docs/user/USER_GUIDE.md#finding-bottles).

### View a saved bottle photo

[![Bottle photo dialog showing the navy and gold Starlit Rye illustration on the opened purchase.](docs/screenshots/alpha-bottle-photo.png)](docs/screenshots/alpha-bottle-photo.png)

Use **More actions** → **Bottle photo** to [check or replace the image](docs/user/USER_GUIDE.md#bottle-photos) for that purchase.

### Review before saving

[![Add bottle review in dark mode showing Winter Rye, 750 mL, and confirmation that the previewed thumbnail will be attached.](docs/screenshots/alpha-bottle-review.png)](docs/screenshots/alpha-bottle-review.png)

Check a new bottle’s details before it enters the collection. [Add another of the same release](docs/user/USER_GUIDE.md#add-a-sealed-bottle) without overwriting the original purchase.

### Check the dashboard

[![Collection dashboard with sealed, opened and finished counts, acquisition costs grouped by currency, and a US proof summary.](docs/screenshots/alpha-dashboard.png)](docs/screenshots/alpha-dashboard.png)

The [dashboard](docs/user/USER_GUIDE.md#view-the-collection-dashboard) covers all nonarchived bottles, regardless of the current Collection filters. Costs are not converted between currencies.

## Keep your data

Caskhead is built in Rust and stores your collection in SQLite and photos on disk. There’s no cloud account, telemetry, or online bottle lookup. Keep the data directory private and outside version control.

Before upgrading, [make a full ZIP backup](docs/user/BACKUP_RESTORE.md#download-a-full-backup-native-desktop) from **Cellar menu** → **Desktop settings** or the CLI. It includes archived bottles and photo history and is **not encrypted**. Keep it on protected storage, [verify the ZIP](docs/user/BACKUP_RESTORE.md#verify-a-backup), and [practice recovery to a new directory](docs/user/BACKUP_RESTORE.md#recover-to-a-new-directory). Close Caskhead before changing versions. Neither a CSV export nor an automatic upgrade snapshot includes photos.

## Other ways to run

- The separate [browser owner preview](docs/user/USER_GUIDE.md#desktop-sign-in-native-only) uses `serve --owner` and a local sign-in file. The desktop does not enable phone access. The [opt-in phone preview](docs/user/USER_GUIDE.md#pair-a-phone-native-preview) uses plaintext HTTP on trusted private Wi-Fi only. Never forward ports or expose Caskhead to the internet.
- See the [CLI reference](docs/user/CLI_REFERENCE.md) for command-line inventory, exports and recovery.

### Try the health check

From a source checkout, run `nix run . -- serve` or, with stable Rust, Cargo and a C compiler, `cargo run --locked -- serve`. Open [the loopback health endpoint](http://127.0.0.1:8080/healthz) and expect `ok`, not the owner UI. Stop with Ctrl+C. [Docker Compose](docs/user/INSTALLATION.md#docker-compose) also runs the health service only.

## Contributing

Start with the [contribution guide](CONTRIBUTING.md), [system design](docs/architecture/SYSTEM_DESIGN.md), or [issue tracker](https://github.com/sandmhan/caskhead/issues). Use synthetic data in examples and bug reports. Report vulnerabilities privately as described in the [security policy](SECURITY.md).

[Installation](docs/user/INSTALLATION.md) · [Changelog](CHANGELOG.md) · [MIT License](LICENSE)
