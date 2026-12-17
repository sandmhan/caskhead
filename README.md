# Caskhead

**A private, local-first whiskey cellar.** See what’s sealed, what’s open, and how much is left. Track each physical bottle separately, even when several share the same release.

![Collection results showing Alder Ferry Rye open with 360 of 750 mL left, and Bracken Quay Single Malt sealed at 700 mL, on different shelves.](docs/screenshots/collection.png)

*The desktop Collection with fictional bottles. Each purchase has its own shelf location and remaining volume.*

[Quickstart](#quickstart) · [Visual tour](#visual-tour) · [User guide](docs/user/USER_GUIDE.md) · [Backup and restore](docs/user/BACKUP_RESTORE.md)

**This is a development preview:** start with sample bottles, not your only collection record.

## Visual tour

### 1. Find a bottle

Open **Caskhead** on Linux to go straight to **Collection**. Type `Alder` in **Search name or brand** and choose **Apply filters**. In the example above, the rye is on the upper shelf with 360 mL left. Choose **More actions** → **Edit contents** on its card to update the volume after a pour.

Open **Advanced filters** to [filter by status, location, type or tag](docs/user/USER_GUIDE.md#finding-bottles) or sort by **Least remaining**.

### 2. Review and save a purchase

Choose **Add bottle** for a new release like *Lantern Cut Bourbon*. Enter the name and capacity, plus any purchase details you want to keep. For a $49 purchase, enter `49` or `49.00` and choose **USD**. For other currencies, enter whole minor units. Choose **Review bottle**, check the draft, then choose **Save bottle**. If you already own the release, use **More actions** → [**Add another of this release**](docs/user/USER_GUIDE.md#add-a-sealed-bottle) on its card instead.

![Add a sealed bottle review for Lantern Cut Bourbon: 750 mL, $49.00, on the middle shelf, with Edit and Save bottle actions.](docs/screenshots/review-bottle.png)

*The review shows $49.00. You can still choose Edit without saving anything.*

### 3. See the whole cellar

Choose **Return to collection**, then **Cellar menu** → [**Dashboard**](docs/user/USER_GUIDE.md#view-the-collection-dashboard). Even if you’re still searching for `Alder`, the dashboard counts every nonarchived bottle. To keep notes on a pour, go back to the collection and choose [**Add tasting**](docs/user/USER_GUIDE.md#add-a-tasting) on the bottle’s card.

![Collection dashboard after the save: two sealed bottles, one opened bottle, and separate GBP and USD acquisition totals.](docs/screenshots/dashboard.png)

*After saving Lantern Cut Bourbon, the cellar has three bottles. The two USD purchases total $91.00. The GBP purchase stays separate, without conversion.*

## Quickstart

Run from a source checkout. The first build needs internet access.

### Linux: open your collection

On a trusted graphical desktop, use a recent Nix with `nix-command` and `flakes` enabled. Install once as your normal user:

```sh
nix profile install .#desktop
```

Open **Caskhead** from your applications menu. Choose **Add bottle** to record your first purchase. Close the window when you finish; open the app again to return. No sign-in or server command is needed. The app stays open when idle, so lock your screen when you step away.

The private window uses your OS account and the same local data as the CLI. Already using a custom data folder? See [installation and migration](docs/user/INSTALLATION.md#linux-desktop) before opening the app. The macOS desktop build is for qualification only.

### Separate browser preview

For the explicit browser service instead, run as your normal user with a private data directory outside the checkout:

```sh
mkdir -p -m 700 "$HOME/caskhead-preview"
nix run . -- serve --owner --data-dir "$HOME/caskhead-preview"
```

1. Open the printed `127.0.0.1` sign-in URL with JavaScript and cookies enabled. Don’t substitute `localhost`.
2. Use **Choose your sign-in file** to select the newest `owner-PORT-*.txt` in the data directory matching the port shown on the sign-in page. Choose **Sign in** within five minutes of launch. You can paste the code instead. Keep it out of URLs, messages and backups.
3. Sign-in opens **Collection**. When finished, choose **Cellar menu** → **Owner session** → **Sign out** and close the collection tabs. To sign in again after sign-out or expiry, stop the server with Ctrl+C and relaunch for a fresh code.

If port 8080 is busy, append `--port 0` and use the new printed URL. See [installation](docs/user/INSTALLATION.md) for offline restarts and platform limits.

### Try the health check

The supplied **Docker Compose** setup runs the loopback health endpoint, **not** the owner UI. On Linux with Docker Engine 28+ and Compose v2, run as a regular user with Docker access:

```sh
./bootstrap-docker.sh
```

The script needs Bash, GNU coreutils and curl. It builds the image, starts the service in the background and checks [http://127.0.0.1:8080/healthz](http://127.0.0.1:8080/healthz) for `ok`. It creates `./data` for your account or requires an existing private directory (mode `700`, not a symlink). Stop with `docker compose -f compose.yaml down`; the database stays in `./data`. Run `./bootstrap-docker.sh --no-build` to restart from the same local image without building or pulling.

For the same health check without Docker, run `nix run . -- serve` or, with current stable Rust, Cargo and a C compiler, `cargo run --locked -- serve`. Native `serve` only enables collection access when you add `--owner`.

## What else is in the preview?

- **Keep purchase details:** edit [tags and custom fields](docs/user/USER_GUIDE.md#tags-and-custom-fields), attach a still [PNG photo](docs/user/USER_GUIDE.md#bottle-photos), or [archive and restore](docs/user/USER_GUIDE.md#archive-and-restore-bottles) an individual bottle.
- **Plan the next pour or purchase:** keep a [wishlist](docs/user/USER_GUIDE.md#view-wishlist) and convert wishes into bottles, or [set up a blind flight](docs/user/USER_GUIDE.md#set-up-a-blind-flight) and confirm scores before revealing the names.
- **Organize the shelf:** track [collectible sets](docs/user/USER_GUIDE.md#manage-collectible-sets), keep an [infinity-bottle ledger](docs/user/USER_GUIDE.md#manage-infinity-bottles), or [print a filtered catalog](docs/user/USER_GUIDE.md#print-a-catalog) without costs or notes.

## Owner access and data safety

Caskhead is written in Rust. Your collection stays in SQLite with photos on disk. There’s no cloud account, telemetry, or online bottle lookup. Once installed, the desktop preview runs offline on a trusted computer, with access limited to loopback by default.

The private desktop window does not enable phone access. The separate, opt-in [native phone preview](docs/user/USER_GUIDE.md#pair-a-phone-native-preview) can add sealed bottles with typed entry, experimental JPEG barcode scanning, or optional local OCR in a separately configured build. It uses **unencrypted HTTP** on trusted private Wi-Fi only. Don’t forward ports, expose Caskhead to the internet, or use host networking with Compose.

Use the same private data directory on each launch, keep it out of version control, and don’t run two instances against it. Before upgrading, stop Caskhead and protect a copy of the entire directory, including `photos/` if present. Keep Compose’s `./data` when replacing a checkout. Automatic pre-upgrade snapshots cover the database, not photos.

### Export, import and recovery

- **CSV for selected bottles.** **Print and export** → **Download CSV** exports all matches across pages. Use the default spreadsheet-safe mode for spreadsheets. [Desktop](docs/user/USER_GUIDE.md#desktop-csv-import) and [CLI](docs/user/CLI_REFERENCE.md#confirm-a-csv-import) raw CSV import support preview and explicit duplicate handling. Never open raw CSV in a spreadsheet. CSV is not a backup.
- **JSON for a logical transfer.** Use the CLI to [export a versioned snapshot](docs/user/CLI_REFERENCE.md#export-the-collection-as-json) and [import it into an existing empty collection](docs/user/CLI_REFERENCE.md#import-a-json-collection). JSON keeps IDs, relationships and history, but not photos.
- **ZIP for a full backup.** Open **Cellar menu** → **Desktop settings** (**Owner session** in the browser service), confirm **I will keep this backup private** and choose **Download full backup**. It includes archived bottles and photo history regardless of filters. The CLI can [verify the ZIP](docs/user/BACKUP_RESTORE.md#verify-a-backup), [recover to a new directory](docs/user/BACKUP_RESTORE.md#recover-to-a-new-directory), or [replace a stopped collection](docs/user/BACKUP_RESTORE.md#replace-a-stopped-collection) on a supported filesystem while retaining the original.

Keep exports and backups private: they are unencrypted and can contain purchase details, locations, or notes.

## Roadmap

The preview includes the portability tools above, but cross-platform recovery and release qualification are not complete. Physical Android and iOS capture, Docker Desktop, broader browser coverage, and human keyboard and screen-reader checks remain open. See the [phased roadmap](docs/ROADMAP.md) and [acceptance dashboard](docs/ACCEPTANCE.md) for what’s been tested and what still needs evidence.

## Documentation and contributing

[Installation](docs/user/INSTALLATION.md) · [CLI reference](docs/user/CLI_REFERENCE.md) · [Changelog](CHANGELOG.md) · [System design](docs/architecture/SYSTEM_DESIGN.md) · [Architecture decisions](docs/architecture/decisions/) · [Requirement and test evidence](docs/TRACEABILITY.md)

Start with the [contribution guide](CONTRIBUTING.md) and [issue tracker](https://github.com/sandmhan/caskhead/issues). Use synthetic data in examples and bug reports; report vulnerabilities privately as described in the [security policy](SECURITY.md).

Caskhead is [MIT-licensed](LICENSE). You’re free to use, modify and fork it under those terms.
