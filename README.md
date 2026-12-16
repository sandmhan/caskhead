# Caskhead

**A private, local-first whiskey cellar.** See what’s sealed, what’s open, and how much is left. Track each physical bottle separately, even when several share the same release.

![Collection results showing Alder Ferry Rye open with 360 of 750 mL left, and Bracken Quay Single Malt sealed at 700 mL, on different shelves.](docs/screenshots/collection.png)

*The desktop Collection with fictional bottles. Each purchase has its own shelf location and remaining volume.*

[Quickstart](#quickstart) · [Visual tour](#visual-tour) · [User guide](docs/user/USER_GUIDE.md) · [Backup and restore](docs/user/BACKUP_RESTORE.md)

**This is a development preview:** start with sample bottles, not your only collection record.

## Visual tour

### 1. Find a bottle

After signing in, choose **View collection**. Use **Search name or brand**, then **Apply filters**, to find *Alder Ferry Rye*. You can also [filter by status, location, type or tag](docs/user/USER_GUIDE.md#finding-bottles) and sort by **Least remaining**. Use **Edit contents** on a bottle’s card to update its status and volume.

### 2. Review and save a purchase

Choose **Add a sealed bottle** for a new release, like *Lantern Cut Bourbon*. Enter the name and capacity, plus any purchase details you want to keep. Choose **Review bottle**, check the draft, then choose **Save bottle**. If you already own the release, use [**Add another of this release**](docs/user/USER_GUIDE.md#add-a-sealed-bottle) on its card instead.

![Add a sealed bottle review for Lantern Cut Bourbon: 750 mL, on the middle shelf, with Edit and Save bottle actions.](docs/screenshots/review-bottle.png)

*The review hasn’t saved anything yet. The price is shown in minor units: 4900 USD means $49.00.*

### 3. See the whole cellar

Choose **Return to collection**. If the new bottle is hidden by your search, choose **Clear filters**. Then choose [**View dashboard**](docs/user/USER_GUIDE.md#view-the-collection-dashboard) to see all nonarchived bottles, regardless of filters. To keep notes on a pour, choose [**Add tasting**](docs/user/USER_GUIDE.md#add-a-tasting) from the bottle’s card.

![Collection dashboard after the save: two sealed bottles, one opened bottle, and separate GBP and USD acquisition totals.](docs/screenshots/dashboard.png)

*After saving Lantern Cut Bourbon, the cellar has three bottles. Costs are totaled separately for each currency, without conversion.*

## Quickstart

Run from a source checkout. The first build needs internet access.

### Nix: open the desktop collection

Use a recent Nix with `nix-command` and `flakes` enabled. Run as your normal user with a private data directory outside the checkout:

```sh
mkdir -p -m 700 "$HOME/caskhead-preview"
nix run . -- serve --owner --data-dir "$HOME/caskhead-preview"
```

1. Open the printed `127.0.0.1` sign-in URL with JavaScript and cookies enabled. Don’t substitute `localhost`.
2. In the data directory, open the newest `owner-PORT-*.txt` matching the printed port. Enter its one-time code within five minutes. Keep the code out of URLs, messages and backups.
3. Choose **View collection** and try the tour above. When finished, sign out and close the collection tabs. To sign in again after sign-out or expiry, stop the server with Ctrl+C and relaunch for a fresh code.

If port 8080 is busy, append `--port 0` and use the new printed URL. See [installation](docs/user/INSTALLATION.md) for offline restarts and platform limits.

### Try the health check

The supplied **Docker Compose** setup runs the loopback health endpoint, **not** the owner UI. On Linux with Docker Engine 28+ and Compose v2, run as a regular user with Docker access:

```sh
mkdir -p -m 700 data
export CASKHEAD_UID="$(id -u)" CASKHEAD_GID="$(id -g)"
docker compose up --build
```

Open [http://127.0.0.1:8080/healthz](http://127.0.0.1:8080/healthz) and expect `ok`. Stop with Ctrl+C or `docker compose down`; the database stays in `./data`.

For the same health check without Docker, run `nix run . -- serve` or, with current stable Rust, Cargo and a C compiler, `cargo run --locked -- serve`. Native `serve` only enables collection access when you add `--owner`.

## What else is in the preview?

- **Keep purchase details:** edit [tags and custom fields](docs/user/USER_GUIDE.md#tags-and-custom-fields), attach a still [PNG photo](docs/user/USER_GUIDE.md#bottle-photos), or [archive and restore](docs/user/USER_GUIDE.md#archive-and-restore-bottles) an individual bottle.
- **Plan the next pour or purchase:** keep a [wishlist](docs/user/USER_GUIDE.md#view-wishlist) and convert wishes into bottles, or [set up a blind flight](docs/user/USER_GUIDE.md#set-up-a-blind-flight) and confirm scores before revealing the names.
- **Organize the shelf:** track [collectible sets](docs/user/USER_GUIDE.md#manage-collectible-sets), keep an [infinity-bottle ledger](docs/user/USER_GUIDE.md#manage-infinity-bottles), or [print a filtered catalog](docs/user/USER_GUIDE.md#print-a-catalog) without costs or notes.

## Owner access and data safety

Caskhead is written in Rust. Your collection stays in SQLite with photos on disk. There’s no cloud account, telemetry, or online bottle lookup. Once installed, the desktop preview runs offline on a trusted computer, with access limited to loopback by default.

The opt-in [native phone preview](docs/user/USER_GUIDE.md#pair-a-phone-native-preview) can add sealed bottles with typed entry, experimental JPEG barcode scanning, or optional local OCR in a separately configured build. It uses **unencrypted HTTP** on trusted private Wi-Fi only. Don’t forward ports, expose Caskhead to the internet, or use host networking with Compose.

Use the same private data directory on each launch, keep it out of version control, and don’t run two instances against it. Before upgrading, stop Caskhead and protect a copy of the entire directory, including `photos/` if present. Keep Compose’s `./data` when replacing a checkout. Automatic pre-upgrade snapshots cover the database, not photos.

### Export, import and recovery

- **CSV for selected bottles.** **Download CSV** exports all matches across pages. Use the default spreadsheet-safe mode for spreadsheets. [Desktop](docs/user/USER_GUIDE.md#desktop-csv-import) and [CLI](docs/user/CLI_REFERENCE.md#confirm-a-csv-import) raw CSV import support preview and explicit duplicate handling. Never open raw CSV in a spreadsheet. CSV is not a backup.
- **JSON for a logical transfer.** Use the CLI to [export a versioned snapshot](docs/user/CLI_REFERENCE.md#export-the-collection-as-json) and [import it into an existing empty collection](docs/user/CLI_REFERENCE.md#import-a-json-collection). JSON keeps IDs, relationships and history, but not photos.
- **ZIP for a full backup.** On **Owner session**, confirm **I will keep this backup private** and choose **Download full backup**. It includes archived bottles and photo history regardless of filters. The CLI can [verify the ZIP](docs/user/BACKUP_RESTORE.md#verify-a-backup), [recover to a new directory](docs/user/BACKUP_RESTORE.md#recover-to-a-new-directory), or [replace a stopped collection](docs/user/BACKUP_RESTORE.md#replace-a-stopped-collection) on a supported filesystem while retaining the original.

Keep exports and backups private: they are unencrypted and can contain purchase details, locations, or notes.

## Roadmap

The preview includes the portability tools above, but cross-platform recovery and release qualification are not complete. Physical Android and iOS capture, Docker Desktop, broader browser coverage, and human keyboard and screen-reader checks remain open. See the [phased roadmap](docs/ROADMAP.md) and [acceptance dashboard](docs/ACCEPTANCE.md) for what’s been tested and what still needs evidence.

## Documentation and contributing

[Installation](docs/user/INSTALLATION.md) · [CLI reference](docs/user/CLI_REFERENCE.md) · [Changelog](CHANGELOG.md) · [System design](docs/architecture/SYSTEM_DESIGN.md) · [Requirement and test evidence](docs/TRACEABILITY.md)

Start with the [contribution guide](CONTRIBUTING.md) and [issue tracker](https://github.com/sandmhan/caskhead/issues). Use synthetic data in examples and bug reports; report vulnerabilities privately as described in the [security policy](SECURITY.md).

Caskhead is [MIT-licensed](LICENSE). You’re free to use, modify and fork it under those terms.
