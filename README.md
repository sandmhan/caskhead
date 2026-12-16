# Caskhead

Caskhead is a local-first whiskey cellar manager for one collector. Keep one catalog entry for a release and a separate record for each bottle you own. Two bottles can share a name and brand without sharing a purchase price, shelf location, or record of how much is left.

Caskhead is written in Rust and stores your collection in SQLite with photos on disk. There’s no cloud account, telemetry, or online bottle lookup. **This is a development preview:** try it with sample bottles rather than relying on it as your only collection record.

## Quickstart

Run these commands from a source checkout. The first build needs internet access.

### Linux: open your collection

On a trusted graphical desktop, use a recent Nix with `nix-command` and `flakes` enabled. Install once as your normal user:

```sh
nix profile install .#desktop
```

Open **Caskhead** from your applications menu. You’ll go straight to **Collection**. Choose **Add bottle** to get started. Close the window when you finish; open the app again to return. No sign-in or server command is needed.

Already using a custom data folder? See [installation and migration](docs/user/INSTALLATION.md#linux-desktop) before opening the app. The Linux desktop build uses your OS account and the same local data as the CLI. Other platforms are still pending.

### Separate browser preview

To use the explicit browser service instead, run as your normal user with a private data directory outside the checkout:

```sh
mkdir -p -m 700 "$HOME/caskhead-preview"
nix run . -- serve --owner --data-dir "$HOME/caskhead-preview"
```

1. Open the printed `127.0.0.1` sign-in URL in a browser with JavaScript and cookies enabled. Don’t substitute `localhost`.
2. Use **Choose your sign-in file** to select the newest `owner-PORT-*.txt` in the data directory matching the port shown on the sign-in page. Then choose **Sign in** within five minutes of launch. You can paste the code instead. Keep it out of URLs, messages, and backups.
3. Sign-in opens **Collection**. Choose **Add bottle** to get started. When finished, choose **Cellar menu** → **Owner session** → **Sign out** and close the collection tabs. To sign in again after sign-out or expiry, stop the server with Ctrl+C and relaunch for a fresh code.

If port 8080 is busy, append `--port 0` and use the new printed URL. See the [installation guide](docs/user/INSTALLATION.md) for offline restarts and platform limits.

### Try the health check

The supplied **Docker Compose** setup runs the loopback health endpoint, not the owner UI. On Linux with Docker Engine 28+ and Compose v2, run as a regular user with Docker access:

```sh
mkdir -p -m 700 data
export CASKHEAD_UID="$(id -u)" CASKHEAD_GID="$(id -g)"
docker compose up --build
```

Open [http://127.0.0.1:8080/healthz](http://127.0.0.1:8080/healthz) or run `curl --fail http://127.0.0.1:8080/healthz` in another terminal. Expect `ok`. Stop with Ctrl+C or `docker compose down`; the database stays in `./data`.

For the same health check without Docker, run `nix run . -- serve` or, with current stable Rust, Cargo, and a C compiler, `cargo run --locked -- serve`. Native `serve` only enables collection access when you add `--owner`.

## What works today

- **Browse and find bottles:** search by release name or brand. Open **Advanced filters** to combine type, location, status and tag, or sort by name, newest purchase or least volume remaining.
- **Manage purchases:** add a sealed bottle under a new or existing release, correct capacity and remaining volume, edit purchase date, price, currency, and location, or archive and restore individual bottles. Shared release edits show how many purchases they affect before you save.
- **Add your own details:** open **More actions** on a bottle to edit tags and custom fields or view, attach or replace a still PNG photo.
- **Browse saved wishes:** open **Cellar menu** → [View wishlist](docs/user/USER_GUIDE.md#view-wishlist) to check wish IDs or [convert a wish to a sealed bottle](docs/user/USER_GUIDE.md#convert-a-wish-to-a-sealed-bottle).
- **Save a private wish:** [review and save](docs/user/USER_GUIDE.md#add-a-wish) a draft name or a wish for an active release on native desktop. This does not add an owned bottle.
- **Host a blind flight:** [draw opened bottles](docs/user/USER_GUIDE.md#set-up-a-blind-flight) on native desktop, pour privately, show an anonymous score sheet and confirm scores before revealing the names.
- **See collection totals:** open **Cellar menu** → [**Dashboard**](docs/user/USER_GUIDE.md#view-the-collection-dashboard) for inventory, costs by currency, proof, catalog breakdowns and tasting summaries.
- **Export a selection:** apply filters, then choose **Print and export** → **Download CSV** to save all matching bottles across pages. Or [export spreadsheet-safe CSV from the command line](docs/user/CLI_REFERENCE.md#export-bottles-as-csv), with an optional tag filter. The file can include private costs, locations and release notes. Keep it private and never open the desktop’s optional raw CSV in a spreadsheet.
- **Check a raw CSV:** [preview it from the command line](docs/user/CLI_REFERENCE.md#preview-a-csv-import) to find invalid rows or conflicting IDs. Preview does not import any data.
- **Collectible sets:** [define slots and link owned bottles](docs/user/USER_GUIDE.md#manage-collectible-sets) on native desktop to track completion.
- **Manage infinity bottles:** [review pours and withdrawals](docs/user/USER_GUIDE.md#manage-infinity-bottles) on native desktop and check the saved blend’s strength, composition and history.
- **Print a catalog:** open **Print and export** → **Print catalog** to [print all matching bottles](docs/user/USER_GUIDE.md#print-a-catalog) from the native desktop collection, with release labels only and no costs or notes.
- **Back up the whole collection:** on the **Owner session** page, confirm **I will keep this backup private**, then choose **Download full backup**. Save the unencrypted ZIP in a private folder. It includes archived bottles and photo history regardless of collection filters. [Verify the downloaded ZIP](docs/user/BACKUP_RESTORE.md#verify-a-backup) with `caskhead restore caskhead.zip --preview`. This checks a temporary copy without replacing your collection.

## Owner access and data safety

Use the desktop preview on a trusted computer. By default, access stays on this computer. The optional [native phone preview](docs/user/USER_GUIDE.md#pair-a-phone-native-preview) adds a sealed bottle on trusted private Wi-Fi only, with [experimental JPEG barcode scanning](docs/user/USER_GUIDE.md#scan-a-jpeg), typed entry, or [optional local label OCR](docs/user/USER_GUIDE.md#read-a-label-optional) with a separately configured native build. It uses unencrypted HTTP. Don’t forward the port, expose the service to the internet, or use host networking with Compose.

Keep the entire data directory private and out of version control. Use the same directory on each launch and don’t run two instances against it. If you use Compose, preserve `./data` before replacing or deleting the checkout.

Before upgrading, stop Caskhead and keep a protected copy of the entire data directory elsewhere, including `photos/` if present. Don’t copy just the live SQLite file. Automatic pre-upgrade snapshots include the database only, not photos. CSV is not a backup. See [backup and restore](docs/user/BACKUP_RESTORE.md) for rollback instructions and the current limits.

## Documentation

- [Installation](docs/user/INSTALLATION.md) · [Desktop user guide](docs/user/USER_GUIDE.md#open-the-linux-app) · [CLI reference](docs/user/CLI_REFERENCE.md) · [Backup and restore](docs/user/BACKUP_RESTORE.md)
- [Changelog](CHANGELOG.md) · [System design](docs/architecture/SYSTEM_DESIGN.md) · [Architecture decisions](docs/architecture/decisions/) · [Requirement and test evidence](docs/TRACEABILITY.md)

## Roadmap

Real phone capture qualification is pending. Import, full JSON export, and replacing a live collection from backup are also planned. Docker Desktop, broader browser and accessibility checks, and full platform qualification remain open. See the [phased roadmap](docs/ROADMAP.md) for scope and release gates.

## Contributing and license

Start with the [contribution guide](CONTRIBUTING.md) and [issue tracker](https://github.com/sandmhan/caskhead/issues). Use synthetic data in examples and bug reports; report vulnerabilities privately as described in the [security policy](SECURITY.md).

Caskhead is [MIT-licensed](LICENSE). You’re free to use, modify, and fork it under those terms.
