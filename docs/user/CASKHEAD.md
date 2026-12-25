# caskhead(1) — Caskhead reference

[Synopsis](#synopsis) · [Commands](#commands) · [Desktop screens](#desktop-screens) · [Phone companion](#phone-companion) · [Configuration and files](#configuration-and-files) · [Examples](#examples) · [Exit status and recovery](#exit-status-and-recovery) · [Safety and platforms](#safety-and-platforms)

## Name

**caskhead** — manage a private local bottle collection, tasting notes, and cellar tools. A *release* is a shared catalog entry. A *bottle* is one physical purchase with its own contents, price, location, photo, and history.

## Synopsis

**Container alternative:** [Start, sign in, restart and recover](CONTAINERS.md) with Docker Compose or rootless Podman. Use the collection screens below in your browser; **Owner session** replaces **Desktop settings**.

```text
caskhead [--data-dir PATH] COMMAND [OPTIONS]
caskhead --help
caskhead --version
caskhead-desktop [DESKTOP OPTIONS]         Linux graphical launcher
```

From a graphical Linux session with Nix and flakes enabled, run `nix run github:sandmhan/caskhead/develop#desktop` for the app. For CLI commands without a profile install, use `nix run github:sandmhan/caskhead/develop -- COMMAND [OPTIONS]`. The corresponding checkout commands are `nix run .#desktop` and `nix run . -- COMMAND [OPTIONS]`. The `develop` URL follows a moving branch. For a repeatable candidate, use a known checkout or pin the flake to a verified revision. See [installation](INSTALLATION.md) and the [first-use tutorial](USER_GUIDE.md).

`--data-dir PATH` is global; see [precedence](#configuration-and-files). `-h` or `--help` prints help at the current command level; `help` also browses the command tree. `-V` or `--version` reports the application version at the root. Brackets below mark optional arguments; replace uppercase placeholders with your own values. Don't type the brackets or the `|` separators.

## Commands

Commands that read or write a collection generally require a valid, already initialized database on the current schema. `desktop` and `serve` initialize a new database or upgrade a supported older one. `restore` is independent of the global directory setting.

### `desktop` and `serve`

| Command and options | Behavior |
| --- | --- |
| `desktop` | Opens a private native window with a bundled viewer; no browser sign-in, separate service command or phone listener. No `--port`, `--owner`, or `--lan` here. The Linux `caskhead-desktop` launcher invokes this subcommand. |
| `desktop --tesseract PATH --tessdata DIR` | Enables label reading in **Add bottle** on an OCR-enabled Linux viewer build. Supply both absolute paths; the directory contains `eng.traineddata`. No engine runs at startup. |
| `serve [--port PORT]` | Starts loopback HTTP on `127.0.0.1`; default port `8080`, or `0` for a free port. The printed `/healthz` URL returns `ok`; there is no owner UI by default. Stop with Ctrl+C. |
| `serve --owner [--port PORT]` | Enables the separate browser owner preview, using a private one-time sign-in file and the exact printed loopback URL. |
| `serve --owner --lan IP:PORT --accept-plaintext [--port PORT]` | Adds a separate phone-only HTTP listener on the specified private IPv4 address. Use an address assigned to this computer (10/8, 172.16/12, 192.168/16); LAN port 1–65535 with no leading zeros. `--port` still controls loopback. All three opt-in flags are required for LAN. |
| `serve --owner --lan IP:PORT --accept-plaintext --tesseract PATH --tessdata DIR` | On the OCR-enabled service build, also enables paired-phone label reading. Supply both absolute paths. The default CLI builds without the OCR flags. |
| `container-serve [--owner]` | Internal to the image (Cargo feature `container`). Health only without the flag; both launchers request authenticated browser access. Listens on all container IPv4 interfaces at port 8080; the Compose host mapping remains loopback-only. Not a native launch command. |

For the OCR paths, use a trusted executable (not a wrapper) and local model. A missing engine or model prevents recognition, not manual entry. See [local label setup](INSTALLATION.md#optional-local-label-reading) and [paired OCR setup](INSTALLATION.md#optional-nix-ocr-build).

### `collection`

- `collection list [BROWSE OPTIONS]` lists one page. `collection search TERM [BROWSE OPTIONS]` matches a literal name or brand substring (`%` and `_` are literal). Text matching ignores ASCII case.
- Browse options: `--page N` (default 1), `--page-size N` (1–100; default 25), `--sort name|purchase-newest|remaining-least` (default `name`; unknown purchase dates last; Bottle ID breaks ties), `--status sealed|opened|finished`, `--type TYPE`, `--location LOCATION`, `--tag TAG`, `--include-archived`, and `--json`. Filters combine; type, location and tag match exactly apart from ASCII case. Archives are excluded by default. Search, type and location are limited to 512 UTF-8 bytes; tags to 64. No exact Bottle ID filter on the CLI. The JSON page gives `page`, `page_size`, `has_more` and `items`, with full hyphenated IDs and release revisions; neither output mode prints acquisition details or notes.
- `collection add --name NAME [--brand BRAND] --capacity-ml N --yes [PURCHASE OPTIONS] [--json]` makes a new release even if the name matches an existing one. Instead of `--name` and `--brand`, use `--release-id UUID --release-revision N` from a reviewed list/search result to use an active release. The bottle starts sealed and full. Capacity is positive whole mL. Purchase options: `--location TEXT`, `--purchase-date YYYY-MM-DD`, `--cost-minor N --currency CODE` (supply both or neither; use a supported uppercase code). Even USD uses whole minor units on this CLI: `4250` means $42.50. Zero differs from unknown. The result contains the two full IDs. No CLI option here to set Type, change an existing bottle, or attach a photo.
- `collection stats [--json]` reads global counts, costs by currency, proof totals/samples, category and distillery breakdowns, ratings and flavor-tag counts. Excludes archived purchases/notes, includes finished and retired-release purchases, and does not use GUI filters. No recent-entry list or GUI insights in this output. [Output fields and calculations](CLI_REFERENCE.md#collection-statistics).

### `wishlist` and `tasting`

- `wishlist list [--before UUID] [--json]` lists up to ten wishes, newest first. For the next page, use the previous JSON report's `next_before` if non-null. Reports status and release association, not actual conversion Bottle ID, target cost, notes or references. Creating and converting wishes are GUI actions.
- `tasting generate --count N [--search TERM] [--type TYPE] [--location LOCATION] [--tag TAG] [--json]` privately draws 2–24 distinct opened, nonarchived bottles with liquid left. Filters combine as for inventory browsing. Rejects a draw with too few matches or more than 10,000 eligible matches. Both output modes reveal the ordered Bottle IDs. This is an **unsaved draw**: no scoring, reveal, participant display, reservation or debit. For a saved draw use **Blind flights**, not a second CLI draw. There is no command to add or view tasting notes.

### `export`, `import`, `backup`, and `restore`

| Syntax | Format and constraints |
| --- | --- |
| `export --format csv --output FILE [--tag TAG] [--include-archived] [--json]` | Spreadsheet-safe CSV, all matching bottles, release-name order, 64 MiB maximum. Tag is the only optional text filter. Does not use GUI filters or offer raw mode. Omits photos, history, archive state and custom fields. |
| `export --format json --output FILE [--json]` | Full logical version 1 snapshot, including archived data, links, history and private blind assignments; no photos. Up to 64 MiB. CSV filters are rejected. JSON logical export/import is CLI-only. |
| `import FILE [--format csv] --preview [--json]` | Read-only preview of raw Caskhead CSV against the existing database, including conflicts with archived purchases. `csv` is the default; file extension is not consulted. |
| `import FILE [--format csv] --yes --duplicates reject\|skip [--json]` | Revalidates and imports atomically. `reject` refuses the entire file for any existing Bottle ID; `skip` leaves those rows untouched. Neither overwrites purchases. Bad fields, repeated IDs in the input and conflicting releases can still reject the batch. Limits: 64 MiB per file, 128 KiB per encoded record and 10,000 data records. |
| `import FILE --format json --yes [--json]` | Validates and imports into an initialized, **empty**, current-schema collection only. Regular file, not a symlink; up to 64 MiB. No preview, merge, overwrite or duplicate-policy option. |
| `backup --output FILE [--json]` | Full unencrypted ZIP with database, archived purchases and referenced photo history, independent of filters. No application download limit; [ZIP format limits](../architecture/decisions/0010-backup-zip.md#format-1) still apply. |
| `restore FILE --preview [--json]` | Verifies a format 1 ZIP (schemas 5–12) in a private scratch directory without upgrading or touching the live collection. |
| `restore FILE --to-new DIR --yes [--json]` | Verifies and saves to a **nonexistent** name in an existing private parent. Requires exclusive rename. Keeps original schema; opening with a newer compatible build can upgrade the copy. |
| `restore FILE --replace LIVE --keep-original PREVIOUS --yes [--json]` | Verifies, then exchanges a **stopped** collection with the restored database and photos. `PREVIOUS` must be an unused sibling name; retains the entire former directory. Requires exclusive rename and atomic directory exchange. Prefer `--to-new` where possible. |

All file exports and backups use a **new** filename outside the data directory in a stable private folder. `--json` selects a machine-readable report, not the data file format. JSON file transfer uses `--format json`. Restores never join collections or change the running app's data path. [Format details](../architecture/DATA_PORTABILITY.md) · [Backup and recovery procedures](BACKUP_RESTORE.md) · [CLI reports and exit codes](CLI_REFERENCE.md).

## Desktop screens

The private native window opens directly to **Collection**. The separate `serve --owner` browser preview opens it after sign-in and uses **Owner session** in place of **Desktop settings**. Desktop controls require JavaScript for interactive review. Phone access is separate, not a narrow layout of these screens.

### Collection, filters, photos, and bottle actions

| Find it | What it does |
| --- | --- |
| **Collection** → **Search name or brand**, **Apply filters**, **Clear filters** | Literal name/brand search; **Applied filters** shows the active scope. Up to 25 records per page; **Previous page** / **Next page** appear when available. Unsaved filter changes aren't applied. Native windows have independent filters; browser tabs in one owner session share them. |
| **Advanced filters** | Exact **Type**, **Location**, **Tag** or full **Bottle ID**; select status, **Include archived bottles**, or **Sort by** release name, newest purchase or least remaining. Apply to use the selection. An exact ID combines with other filters. |
| **Shelf view** next to **Results** | Puts saved photo previews at the top of cards without changing scope, page, or sort. A missing preview is not proof a photo is missing. Saves layout in session storage when available. |
| **Add bottle** | Creates a new release and sealed purchase. Name and whole mL capacity required; optional brand, Type (free text or editable choices under **Type suggestions**), purchase date, price/currency, location. **Review bottle** → **Save bottle**, or **Save and add next** for a blank new-release draft. |
| **Add bottle** → **Scan a label (optional)** | Conditional Linux OCR panel; reads JPEG or PNG locally. Apply individual suggestions to the editable form. Only **Attach this thumbnail when I save** plus confirmed save retains the metadata-free thumbnail. **Discard scan** keeps typed/applied values. Original scan is not retained. Not for an existing release. |
| Card → **More actions** → **Shared release** | **Add another of this release**, **Edit shared release**, **Save barcode**, and **Add wish for this release** on active releases. **Retire shared release** blocks new use without hiding owned purchases; **Restore shared release** reactivates it. Review the affected purchase count for shared changes. The desktop barcode form saves format/digits/package size against that release; native **Check saved mapping** checks the exact choice without writing. There is no mapping list or delete control. |
| Card → **More actions** → **This bottle** | **Edit contents** (sealed/full, opened/nonzero, finished/zero; exact mL or **Fill level (estimate)**), **Edit purchase** (date, price, location), **Edit tags and fields** (tags plus text/integer/flag values). Contents corrections don't record a pour. **Archive bottle** hides that purchase without deleting history. Find archived purchases with **Include archived bottles**, then **Restore bottle** to edit again. |
| Card → **More actions** → **Bottle photo** | View the saved image; on active bottles where file selection is available, **Save photo** / **Replace photo** accepts a still non-interlaced PNG up to 10 MiB, 20 million pixels and 131,072 px wide. Re-encoding strips metadata and must also fit 10 MiB. Replacements preserve earlier versions in the full ZIP. JPEG is accepted for label reading, not by this photo picker. |
| Card → **Add tasting**, **Tasting history** | Active bottles allow new dated notes, optional rating 0–10 (tenths), nose, palate, finish, notes and flavor tags. Enter adds a tag; select a chip to rename it or use × to remove it. History includes archived bottles, and shows the current purchase date in **Bottle timeline** alongside notes. Use **Show next page of tastings** for older notes. No CLI note editing or reading. |

Shared edits affect every linked purchase including archived ones. Prices in the GUI use dollars/cents for USD and whole minor units for other currencies. A free bottle has amount zero and a currency; unknown price has neither. Choose the currency **before** entering the price. If changing currencies, clear the amount first, then enter it again.

**Bottle ID** — On collection cards, applied filters, dashboard entries, private flight orders, set and blend choices, expand the short reference and choose **Copy full Bottle ID**. If clipboard access fails, follow the message: use your copy shortcut on the selected digits or select the full value manually. The default six-digit ending can gain digits to distinguish matches in the current results. It can change with the view. Reviews and recovery instructions may show the full value directly. The exact **Bottle ID** filter needs 32 lowercase hexadecimal characters without hyphens; CLI, CSV and JSON UUIDs are hyphenated. Never use the suffix or Release ID in place of a full Bottle ID.

**Edit shared release** can change the release name, brand, type, batch, mash bill, cask, age, year, ABV and release notes. It doesn't update a distillery link or move purchases. Bottle tags and custom fields are separate: up to 32 of each, with unique field names and typed values. A tasting can store up to 32 flavor tags; rating `0.0` is different from **Unrated**. [Detailed editing and recovery procedures](USER_GUIDE.md#navigate-desktop-editors).

### Dashboard, wishlist, and collector tools

| Find it | What it does |
| --- | --- |
| **Dashboard** | Read-only counts, costs by currency, US proof, recent entries, categories, distilleries, ratings and flavors; same scope regardless of filters. **Collection insights** adds taste profile, one highly rated opened bottle (at least 8.0) and open bottles running low (75 mL or less). Insights use only local records. |
| **View wishlist** | Lists private wishes with priority, target price and conversion status; expand **Wish details** for identifiers and references. **Show next page of wishes** reads older entries. Add a draft under **Cellar menu** → **Add wish by name**, or use an active release's card action. **Convert wish to a sealed bottle** records one actual purchase; it doesn't copy target price or wish date. Converted or retired-release wishes cannot convert again from this screen. |
| **Cellar menu** → **Blind flights** | Review filters and count before **Draw and save flight**. **Saved flights** reopens the same order. In the private host page, save or clear scores by numbered slot. **Show anonymous score sheet** hides identities; native uses the same window and **Back to private flight**, browser opens a separate tab. **Reveal flight** ends scoring; **Show revealed names and scores** is separate; the anonymous sheet stays anonymous. |
| **Cellar menu** → **Infinity bottles** | Review and create an empty blend with a capacity. On its details, view volume, weighted ABV, composition and ledger. Review an addition from an opened, unarchived bottle with known ABV; saving debits that source. Review a withdrawal to remove a proportional amount from the blend without crediting a source. Saved pours aren't editable. GUI only. |
| **Cellar menu** → **Collectible sets** | Review and save a set with 1–128 ordered slot labels. Open it to link, replace or clear a purchase in a slot. One purchase per slot and at most one slot per purchase in a set. Archived purchases stay linked but stop counting until restored. GUI only. |

A wish can be a draft name or an active catalog release, with low, normal or high priority, optional target price, rarity, date and notes. Add up to 16 manual HTTP(S) references; Caskhead stores but doesn't fetch them. The host can clear scores until reveal; drawing or scoring does not reserve or spend inventory. An empty blend has no ABV, not 0%. Adding to a blend records the source strength and name at addition time; subsequent catalog edits don't rewrite it.

### Print, transfers, settings, and navigation

| Find it | What it does |
| --- | --- |
| **Print and export** → **Print catalog** | Read-only, filtered print view across all pages, up to 10,000 matches. Private purchase fields and notes omitted, but text you put in release labels remains visible. Linux native: Ctrl+P after load. Browser preview: browser Print. macOS preview: view only. No CLI catalog print. |
| **Print and export** → **Download CSV** | Spreadsheet-safe CSV of all applied matches, not just this page (64 MiB maximum). **Raw text for machine import only** unlocks one **Download raw CSV** attempt; filters or another attempt clear consent. Don't open raw CSV in a spreadsheet. CSV is not a backup. |
| **Cellar menu** → **Import CSV** | Pick a raw Caskhead CSV, **Preview**, review issues and duplicate policy, then **Confirm import**. Confirm within five minutes of preview and don't change the file. This does not import JSON or restore a ZIP. |
| **Cellar menu** → **Desktop settings** / **Owner session** → **Full backup** | Acknowledge privacy and **Download full backup**. Full ZIP, never filtered. 64 MiB and five-second preparation limits; use CLI backup for a larger or slower collection. On Linux, **Backup prepared** or **CSV prepared** is not a save. Choose a new file in **Save private export**, then check it exists. Browser downloads use the browser's file handling. ZIP verification and restore are CLI-only. |
| **Desktop settings** → **Desktop access** → **Disconnect desktop** | Ends access for this window, not other windows; close and reopen to reconnect. No idle timer on the native window. Browser **Owner session** → **Sign out** ends the owner session, not a paired phone session. Generate a PIN or revoke pairing from **Owner session** only when LAN was enabled. |
| **Christmas mode** on **Collection** or **Add bottle** | Off by default; toggles decorative greenery and snow independently of the theme and draft. Reduced motion keeps snow still. The toggle persists for supported pages in the session when storage is available. |
| Native zoom | Linux Ctrl+= / Ctrl++ and Ctrl+−, Ctrl+0 (50%–250%); macOS preview Command equivalents or **View** menu (50%–200%). 25-point steps, per window, no form reload. Browser uses its own zoom. Use **Skip to results**, **Skip to page controls** or **Skip to content** where offered. |

## Phone companion

Only available via explicit `serve --owner --lan … --accept-plaintext`. On the computer, sign in to the browser owner preview, confirm the warning in **Owner session** and choose **Generate a one-time PIN**. Open the printed `/mobile` URL on the phone and choose **Pair phone** after entering all eight digits. A PIN lasts five minutes and is single-use; five wrong attempts lock it. Redeeming a fresh PIN replaces the previous phone. Generating a new PIN replaces an unused PIN, not an active phone session. **Revoke phone access** cancels both. Restart clears pairing. Sessions expire after 30 minutes idle or eight hours absolute.

- **Jump to bottle details** skips optional scanning. Manual entry makes a new release, not a match by name. Optional age (whole years) and ABV (percent, at most two decimal places) apply to a new release only. Either entry path can record optional date, price/currency and location.
- **Check barcode** accepts typed UPC-A, UPC-E, EAN-8 or EAN-13 digits (keep leading zeros). **Scan JPEG** can request camera capture or a file; converts a JPEG to a scaled PNG on the phone before upload. **Scan PNG** uploads a supported still PNG as-is, including its metadata. Source limits are 10 MiB and 20 million pixels; HEIC isn't accepted. Scans are not saved or attached. Validate the digits and pick the matching release and package size; for zero matches choose manual entry. An old match may remain after a failed scan.
- **Read label** appears in the manual draft only if the service OCR flags are enabled. PNG uploads include original metadata; JPEG conversion drops original metadata. Read the proposals and choose **Use** to copy individual fields. Optional thumbnail attachment is off by default. No reading action saves a bottle.
- **Review bottle** is local; **Save bottle** submits one purchase. The phone cannot browse the owner collection or access history, dashboard, files, wishlist, print or collector tools. Phone traffic is plaintext: don't send fields or images you don't want exposed on the network. [Phone pairing and capture procedure](USER_GUIDE.md#pair-a-phone-native-preview).

## Configuration and files

| Setting or path | Meaning |
| --- | --- |
| `--data-dir PATH`, then `CASKHEAD_DATA_DIR`, then OS default | First configured value wins. Prefer absolute paths; relative paths depend on the launch directory. A different folder opens a different collection. An empty override is an error. Restore modes ignore these settings. |
| Linux: `$XDG_DATA_HOME/caskhead` or `~/.local/share/caskhead`; macOS: `~/Library/Application Support/caskhead` | Default private collection locations. The desktop and CLI use the same rules. Installation and removal don't move your collection. |
| `caskhead.sqlite3` and `-wal`, `-shm`, `-journal` sidecars | Database and SQLite coordination or recovery files. Preserve the sidecars; do not copy a live SQLite file alone. Stop all instances before moving the folder or changing application versions. |
| `photos/`, `pre-upgrade-*/snapshot.sqlite3` | Private committed PNG versions and database-only upgrade snapshots. Snapshots don't include photos and are not independent backups. |
| `owner-PORT-*.txt` | Short-lived private browser sign-in file for `serve --owner`, not for native desktop. Use **Choose your sign-in file** or paste just the code; never share it or use it on the phone. Use it within five minutes. |
| `TMPDIR`, `caskhead-preview-*`, `restore-*` | Scratch storage for verification/staging; crashes may leave private files. Don't treat staging directories as completed collections. |
| Docker / Podman `./data` → `/data` | Private persistent bind mount for the database, photos and temporary sign-in file. Not a desktop installer or LAN mode. |

## Examples

Replace the paths below with private local paths. Use fictional data while learning. First open the practice directory in the desktop or run `caskhead --data-dir /private/practice serve --port 0` and stop once the health URL appears.

```sh
caskhead --data-dir /private/practice collection add --name 'Winter Rye' --capacity-ml 750 --yes
caskhead --data-dir /private/practice collection search Winter --json
caskhead --data-dir /private/practice backup --output /private/backups/practice.zip
caskhead restore /private/backups/practice.zip --preview &&
  caskhead restore /private/backups/practice.zip --to-new /private/recovered --yes &&
  caskhead desktop --data-dir /private/recovered
```

Use an existing private backup folder and a new recovery directory. In the restored window, check the records you intended to recover: bottle details, archive state, history and photos.

## Exit status and recovery

- **0**: the command succeeded, including empty list/search output. `serve` returns 0 after a normal Ctrl+C shutdown; restore preview returns 0 only after verification and scratch cleanup.
- **1**: runtime, storage, binding, filesystem or reporting failure as applicable. A write may already be committed or a file published before a report or final sync fails. Check the actual saved state or destination before retrying. Preserve existing data and backups.
- **2**: invalid usage or configuration, or a command-specific refusal (for example invalid restore input, CSV preview issues or insufficient flight candidates). See the [CLI reference](CLI_REFERENCE.md) for which validation failures each command reports. A preview with row issues can still emit a structured report.
- **Desktop disconnected**, **Save not confirmed** or a lost response: use the same collection and compare the exact ID and reviewed details in a fresh window, saved list or ledger. Leaving a review does not cancel a sent write; a missing result on the first read does not prove it failed. Don't resubmit blindly. **Stay here** keeps the locked review when offered. For a definite stale rejection, load the current record and review afresh.
- **Collection locked**: wait for the other operation or close the competing instance. Don't delete sidecars or bypass the lock. For an empty-looking collection, first check the selected folder and active filters. See [troubleshooting](TROUBLESHOOTING.md).

## Safety and platforms

- **Linux desktop Alpha:** Nix is the app tool prerequisite. The installed native window works offline once the build is local. Lock your screen or close all windows when away. The ordinary desktop does not enable a phone listener. Linux Debian/Ubuntu and Arch recipes are [candidates](INSTALLATION.md#native-installer-candidates), not release installers.
- **macOS 14+ preview:** not qualified; use synthetic data. It can show saved photos and the print catalog, but cannot pick/import files, save GUI downloads, or print. Use the appropriate CLI or separate browser workflow when needed. Windows has no native window here; Docker Desktop qualification is still pending.
- **Phone preview:** use trusted private Wi-Fi and a trusted phone only. Never forward ports, use host networking, or expose Caskhead to the internet. Physical Android and iOS testing remains open.
- **Files:** the ZIP, CSV and JSON exports are unencrypted. A ZIP includes archived data and photo history; ZIP and JSON expose unrevealed flight assignments. Linux native exports are only offered as new owner-only files; browser downloads follow browser policy. Keep verified copies on separate protected storage; don't rely on CSV, logical JSON or an upgrade snapshot as a full backup. [Security policy](../../SECURITY.md) · [Acceptance status](../ACCEPTANCE.md).
