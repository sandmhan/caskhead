# CLI reference: detailed output and error behavior

For a consolidated synopsis, option inventory and equivalent GUI controls where available, see [caskhead(1)](CASKHEAD.md). This page describes command output, format details and exit codes for scripts. The Linux desktop tutorial uses the [CLI through Nix](USER_GUIDE.md) without a separate profile install.

## Available now

From the extracted source folder with flakes enabled, use `nix run . -- COMMAND [ARGS]` wherever this reference uses `caskhead`. For example, `nix run . -- serve --help` shows the flags in that build. Installed Debian and Arch candidates provide `caskhead` directly.

`caskhead desktop [--data-dir PATH]` opens the collection in a private window when the binary includes a desktop helper. From the source folder, `nix run .#desktop -- --data-dir PATH` runs the launcher; an installed `caskhead-desktop` takes the same arguments without the `desktop` subcommand. On Linux the `#desktop` launcher uses the OCR-enabled build; pass both `--tesseract PATH` and `--tessdata PATH` with absolute paths to enable [local label reading](INSTALLATION.md#optional-local-label-reading). The default macOS CLI lacks the helper; its separate [desktop preview](INSTALLATION.md#macos-desktop-preview) is not qualified. The private window uses a temporary loopback port without a launch file or login URL. It rejects service flags such as `--owner`, `--port` and `--lan`. Close the window to quit. Builds without the helper fail instead of opening an external browser.

`caskhead serve [--data-dir PATH] [--port PORT] [--owner [--lan IP:PORT --accept-plaintext]]` opens or creates the SQLite database, then starts a loopback health service. Use `--owner` for the collection. The global `--data-dir` also works before the subcommand. Malformed `serve` options exit 2 before storage opens. The diagnostic suggests `serve --help` without repeating your input. Arguments may still appear in shell history and process listings.

The first available setting wins:

1. `--data-dir PATH` (relative to the working directory if not absolute).
2. `CASKHEAD_DATA_DIR`.
3. The OS local data folder plus `caskhead` (Linux: `$XDG_DATA_HOME/caskhead` or `~/.local/share/caskhead`; macOS: `~/Library/Application Support/caskhead`).

An empty override or missing default without an override is a usage error (exit 2). The server creates missing directories and `caskhead.sqlite3`. Use the same private, writable local directory on each launch. Changing the working directory can change where relative paths point. Keep data and snapshots outside version control; existing directory permissions are not changed. Leave SQLite's `-wal` and `-shm` files alone. Do not edit the schema manually: even extra tables or indexes can prevent startup. Before listening, the server checks the schema and database integrity and [backs up before upgrading](BACKUP_RESTORE.md). A storage error, including an unsupported newer schema, stops startup (exit 1); check the selected folder, permissions and disk space before retrying.

The server and commands that open a collection use a [shared directory lock](BACKUP_RESTORE.md#concurrent-access). If an exclusive lock is held, they exit 1 with a retry diagnostic on stderr. `restore --preview` and `restore --to-new` do not open the configured collection.

By default `serve` binds only `127.0.0.1` (port 8080). If the port is occupied (exit 1 on bind failure), use `--port 0` to select a free port automatically or choose one explicitly, e.g. `--port 18080`. The server prints its health URL to stderr. Stop with Ctrl+C (exit 0).

Optional native `--owner` enables the [browser collection](INSTALLATION.md#local-browser-collection). Open the printed `http://127.0.0.1:PORT/owner/login` and choose the newest `owner-PORT-*.txt` in the private data directory, then **Sign in** within five minutes. The file is single use; the URL contains no code. If the session ends, stop and restart with the same data path for a new file. Neither sign-in nor collection access is enabled by plain `serve`. [Renderer selection](OWNER_UI.md#temporary-fallback) is a restart environment setting, not a CLI flag or URL parameter.

For the [native phone preview](USER_GUIDE.md#pair-a-phone-native-preview), `--owner --lan IP:PORT --accept-plaintext` opens a separate, phone-only HTTP listener. Use a private IPv4 address assigned to this computer (10/8, 172.16/12 or 192.168/16) and a decimal port from 1 through 65535 without leading zeros. `--port` still controls loopback only. A failed bind stops startup; there is no fallback address. **Unencrypted: trusted private Wi-Fi only.** Read the precautions before opting in.

The [container image](CONTAINERS.md) also includes `container-serve` (Cargo feature `container` only). This internal command listens on all **container** IPv4 interfaces on port 8080. The Docker Compose and rootless Podman launchers pass `--owner`, bind `./data` to `/data` and publish only `127.0.0.1:8080` on the host. They do not accept native `--port` or `--lan` flags. Without `--owner`, `container-serve` serves only health. Never use it directly on the host or with host networking. To run `backup` or `restore` with the local image instead of a native CLI, follow the [off-network container commands](CONTAINERS.md#back-up-verify-and-recover).

### Enable the optional paired OCR API

Normal barcode scanning and manual entry do not require OCR. A native binary built with the off-by-default `ocr` Cargo feature can expose the [paired label OCR API](../architecture/API_CONTRACTS.md#read-a-paired-label). See the [optional Nix OCR build](INSTALLATION.md#optional-nix-ocr-build) for a separate output and offline launch. Add **both** flags to the full native LAN opt-in:

```sh
caskhead serve --owner --lan 192.168.1.10:8081 --accept-plaintext \
  --tesseract /absolute/path/to/tesseract --tessdata /absolute/path/to/tessdata
```

Use your computer’s own private IPv4 address. Supply trusted absolute paths to the Tesseract executable itself (not a wrapper) and a local directory containing `eng.traineddata`. Nothing is bundled, looked up on `PATH`, downloaded or run at startup. An unavailable engine or missing model produces an OCR error when called; barcode scanning and manual entry remain available. Omit both flags to leave the API off. Providing just one, providing a relative path, or missing the full LAN opt-in is a usage error (exit 2). The desktop and Compose listeners do not expose it. When enabled, paired phones offer [Read label](USER_GUIDE.md#read-a-label-optional) for manual drafts. **Scan PNG** and **Scan JPEG** still read barcodes only.

### List and search bottles

```sh
caskhead collection list --status opened --sort remaining-least
caskhead collection search 'single malt' --tag favorite --page-size 10 --json
```

Both commands read one page from an existing database with the current schema. They use the same data directory precedence as `serve` and never create or upgrade the collection. SQLite may still use WAL coordination files; leave them alone. Keep results private: arguments such as search terms or locations may also appear in shell history or process listings.

- `search TERM` matches a literal substring of a release name or brand. `%` and `_` are not wildcards. `list` has no search term.
- Combine exact `--tag`, `--type`, `--location` and `--status sealed|opened|finished` filters. Text matches ignore ASCII case. Search, type and location values must be nonblank and at most 512 UTF-8 bytes. A tag must be nonblank and at most 64 UTF-8 bytes before trimming. Archived bottles are hidden unless you add `--include-archived`.
- Choose `--sort name` (default), `purchase-newest` (unknown dates last) or `remaining-least`. Bottle UUID breaks ties. `--page` starts at 1 and `--page-size` defaults to 25 (1–100). Concurrent edits can shift later pages. Run `collection list` without options to reset.

Text shows bottle UUID, quoted name with control characters escaped, state, remaining and total mL, and any archive marker. `--json` prints one object with `page`, `page_size`, `has_more` and `items`. Each item has `bottle_id`, `release_id` (lowercase hyphenated UUIDs), `release_revision` (decimal string), `release_archived` (boolean), `name`, `brand` and `kind` (`null` when unknown), `status`, `capacity_ml`, `remaining_ml` and `archived`. Neither format prints acquisition details or notes.

Success, including an empty page, exits 0. Invalid arguments or data directory configuration exit 2. Storage or output failures exit 1; discard partial output. Errors go to stderr without echoing paths or filter values. Use `caskhead collection list --help` or `caskhead collection search --help` for syntax.

### Collection statistics

Run `caskhead collection stats` for a text summary or `caskhead collection stats --json` for one JSON object. Keep the output private: it includes costs and labels. Both use the dashboard’s [analytics snapshot](../architecture/DATA_MODEL.md#data-model) and report aggregates only, omitting recent entries, individual purchases and tasting observations. Finished bottles and bottles on retired releases count. Archived bottles and their notes do not. There are no page or filter options.

- `inventory` counts `sealed`, `opened` and `finished` bottles. Each `costs` entry has a `currency`, `known_purchases` and exact `total_minor`. No currency conversion is applied. `unknown_cost` is separate from free purchases. `total_proof_hundredths` sums US proof in hundredths across `known_abv` bottles. For mean proof, divide by 100 and by `known_abv` only when that count is positive. `unknown_abv` counts missing values. Both totals are decimal **strings**; counts are numbers.
- `catalog.categories` and `catalog.distilleries` each give the `top` ten groups at most, `remaining_bottles` in other known groups and `unknown_bottles`. Each group has `bottle_count` and either `category` or a distillery `name` and `id` (lowercase hyphenated UUID).
- `tastings` gives `note_count`, `unrated_count`, `untagged_count` and a 101-element `rating_histogram`. Index 0 counts known zero ratings; index 100 counts ratings of 10.0. `top_flavors` has up to ten `tag` and `note_count` pairs. One note can have multiple tags, so `remaining_flavor_occurrences` counts omitted tag uses, not notes.

The command uses the same data directory precedence as `serve`, but never creates or upgrades the database. SQLite may still use WAL coordination files. Success (including an empty collection) exits 0. Bad arguments or data directory configuration exit 2. Storage or output errors exit 1. Diagnostics go to stderr; discard partial output on failure. Use `caskhead collection stats --help` for syntax.

### List saved wishes

Run `caskhead wishlist list` to read up to ten wishes, newest first. It uses the [desktop wishlist](USER_GUIDE.md#view-wishlist) order, including converted wishes and retired releases. Names and identifiers are private. The command omits prices, dates, rarity, notes, links and bottle IDs. Text output escapes control characters in names.

```sh
caskhead wishlist list --json
caskhead wishlist list --before 01234567-89ab-4def-8123-456789abcdef --json
```

Replace the example UUID with the continuation ID from the preceding page. `--json` prints one object with `items` and `next_before`. The latter is the last wish ID if older wishes remain, otherwise `null`. Each page is a fresh snapshot. Omit `--before` to return to the newest wishes.

Each item includes `wish_id`, `name`, `priority` (`low`, `normal` or `high`), `converted` (boolean), `release_id` and `release_archived`. Catalog wishes show the current release name and retirement state. Draft wishes use the saved name and `null` for both release fields. IDs are lowercase hyphenated UUIDs.

Like `collection stats`, the command uses the same data directory precedence as `serve`, reads an existing, current database, and never initializes or upgrades it. SQLite may still use WAL coordination files. Success, including an empty page, exits 0. Invalid arguments, bad data directory configuration or a cursor that does not identify a saved wish exit 2. Storage or output failures exit 1. Errors go to stderr; discard partial output on failure. Use `caskhead wishlist list --help` for syntax.

### Generate a private flight

**Host only.** Both output formats reveal the bottle assigned to each glass. Keep the terminal, output and command history private. For a saved flight, scoring and an anonymous participant sheet, use the [desktop flight workflow](USER_GUIDE.md#set-up-a-blind-flight) instead.

```sh
caskhead tasting generate --count 3
caskhead tasting generate --count 2 --type Rye --location Shelf --json
```

Use `collection list --status opened --json` to match bottle IDs to names privately. The draw considers all matching unarchived opened bottles with liquid remaining, including bottles from retired releases. It selects 2–24 distinct physical bottles at random, so two bottles may have the same release. Each invocation makes a fresh draw. Keep the original order for pouring and reveal: the command does not save it, reserve liquid or change inventory.

Combine `--search TERM` (literal substring of name or brand), `--type TYPE`, `--location LOCATION` and `--tag TAG` as in [collection search](#list-and-search-bottles). There are no paging, status or archive options. Like `collection stats`, generation reads a current database without creating or upgrading it. SQLite may still use WAL coordination files.

- **0**: text lists `slot: bottle UUID` in pouring order. `--json` prints one object with `host_assignments`, an ordered array of objects containing only `slot` (starting at 1) and `bottle_id` (lowercase hyphenated UUID).
- **2**: invalid arguments or data directory configuration, fewer eligible bottles than requested, or more than 10,000 matches. Adjust the count or filters. Use `caskhead tasting generate --help` for syntax.
- **1**: storage, randomization or output failure. Errors go to stderr. Discard partial output.

### Add a bottle

Use an existing, current collection. The command uses the same data directory precedence as `serve` but never creates or upgrades a database. Check the data directory first. Arguments, including prices and locations, can appear in shell history and process listings. Run `caskhead collection add --help` for syntax.

```sh
caskhead collection add --name 'Example rye' --brand 'Example' --capacity-ml 750 --yes --json
caskhead collection search 'Example rye' --json
```

`--name` creates a **new** release and its first bottle together. It never matches by name. For another purchase of the same release, review a list or search result with `release_archived: false`. Copy its `release_id` and exact `release_revision` (not the bottle ID or bottle revision). Replace both example values below. Do not supply `--name` or `--brand` when reusing a release.

```sh
caskhead collection add --release-id 01234567-89ab-4def-8123-456789abcdef --release-revision 1 \
  --capacity-ml 700 --location 'Upper shelf' --purchase-date 2024-02-29 \
  --cost-minor 4250 --currency USD --yes
```

Each confirmed purchase starts sealed and full. Supply a positive whole number of milliliters. Name, optional brand and optional location must be nonblank and at most 512 UTF-8 bytes each. The purchase date is optional (`YYYY-MM-DD`). Give both a nonnegative cost and a supported uppercase currency code or neither; `4250` USD minor units means $42.50. Omitting a price records an unknown cost, not zero.

- **0**: committed. Text reports both IDs; `--json` prints one object containing only `bottle_id` and `release_id` as lowercase hyphenated UUIDs.
- **2**: missing `--yes`, invalid arguments or data directory configuration, or a missing, archived or changed release. Check the selection again.
- **1**: storage or reporting failure. If the error says **committed**, the purchase is already saved. If the response is lost, check the collection before retrying: each successful invocation creates a distinct bottle.

### Create a backup

`caskhead backup [--data-dir PATH] --output FILE [--json]` writes a [private, unencrypted ZIP](BACKUP_RESTORE.md#create-a-backup-from-the-command-line) outside the data directory. The data directory follows the same precedence as `serve`, but the database must already exist and use the current schema. The command never initializes or upgrades it. The output directory must exist and the filename must be new.

- **0**: created; stdout confirms in text or, with `--json`, `{"created":true}`. Verify the file separately with `restore FILE --preview`.
- **1**: operation or reporting failed. A lost confirmation can leave a complete ZIP. Preserve any output and previous backups; check the destination before retrying.
- **2**: invalid arguments or data directory configuration.

Errors go to stderr. Use `caskhead backup --help` for syntax.

### Export bottles as CSV

```sh
caskhead export --data-dir PATH --format csv --output FILE
```

Use `--tag TAG` to match one current tag exactly (ASCII case-insensitive, ignoring surrounding whitespace). If supplied, the tag must be nonblank and at most 64 UTF-8 bytes before trimming. Omit `--tag` to export all active bottles; add `--include-archived` to include archived bottles as well. All matching bottles are written in release-name order with ties broken by bottle ID, regardless of pagination. No matches produce the CSV header only.

The command uses the same data directory precedence as `serve`, but requires an existing, valid database with the current schema. It reads committed data and never initializes or upgrades the collection. SQLite may still use `-wal` and `-shm` coordination files; leave them alone.

Choose a new filename in an existing private, writable folder outside the data directory. Keep the folder stable. Do not use a separate mount of any collection subfolder as your destination. The complete CSV is staged there before publication (64 MiB maximum, including the header); existing files and symlinks are not overwritten. The CSV is **unencrypted** and can contain private costs, locations and release notes. Keep it private, and avoid putting sensitive tags in command arguments that may be visible in shell history or process listings.

The [CSV format](../architecture/decisions/0009-filtered-csv.md#representation) protects formula-like text by prefixing it with an apostrophe. There is no raw mode in this command. CSV does not preserve photos, custom fields or history and is not a backup.

If the CSV exceeds 64 MiB, retry with `--tag TAG` and an unused filename. Check the tag and archive option first: the file covers only that selection, regardless of your browser filters. If it still exceeds the limit, use [narrower browser filters](USER_GUIDE.md#exporting-a-collection). For recovery, make a [full backup](BACKUP_RESTORE.md) instead.

- **0**: created; stdout confirms in text or, with `--json`, `{"exported":true}`. CSV bytes go only to `FILE`.
- **1**: operation failed, for example an unsupported database, existing destination or size limit. A final directory sync failure can leave a complete file whose durability was not confirmed. If writing the confirmation fails, the complete file is already in place.
- **2**: invalid arguments, tag or data directory configuration.

Errors go to stderr without echoing paths or collection values. Use `caskhead export --help` for syntax.

### Export the collection as JSON

```sh
caskhead export --data-dir PATH --format json --output FILE
```

This is a **private, unencrypted** [version 1 snapshot](../architecture/DATA_PORTABILITY.md#logical-json-version-1). It preserves IDs, links, custom fields, archived purchases, historical values, costs, notes and even unrevealed blind flight assignments. Never share it with participants. It excludes photos and is not a backup. [Import the snapshot](#import-a-json-collection) only into a separate empty collection. The CSV options `--tag` and `--include-archived` are rejected rather than silently ignored.

Use an existing current collection and a new filename in a stable private folder outside the data directory, as for [CSV](#export-bottles-as-csv). The command stages up to 64 MiB, never replaces an existing file or symlink and never writes the snapshot to the terminal. For a larger collection or to keep photos, use a [backup](BACKUP_RESTORE.md).

If the process stops abruptly, a private temporary file can remain in the destination folder. It may contain sensitive data. Do not use it as a snapshot. Once the command has stopped, remove only temporary files you can identify as belonging to the interrupted export. Check whether `FILE` already exists before trying again.

- **0**: file created. `--format json` selects the file format. Add `--json` for `{"exported":true}` on stdout instead of text.
- **1**: read, write, size or confirmation failure. Check the destination before retrying: a complete file may exist if directory sync or stdout failed.
- **2**: invalid arguments (including CSV filters) or data directory configuration.

### Import a JSON collection

```sh
caskhead --data-dir PATH import FILE --format json --yes [--json]
```

Use a **new, private destination**, not your source collection. To initialize it, run `caskhead --data-dir PATH serve --port 0` once, wait for the health URL, then stop with Ctrl+C. Import never creates or upgrades a database. It requires the current schema and an empty collection; it cannot merge or overwrite records.

Choose a trusted [version 1 export](#export-the-collection-as-json) outside the destination. The file must be a regular file up to 64 MiB, not a symlink. Keep it stable while the command reads it. The snapshot is not authenticated and does not restore photos. Import validates the document and relationships before committing any changes.

`--format json` selects the input format. Without it, input defaults to CSV regardless of filename. `--json` changes only the success report. `--yes` is required; `--preview` and `--duplicates` are CSV-only.

- **0**: committed. Stdout prints `JSON collection imported.` or, with `--json`, `{"imported":true}`.
- **1**: file, database or reporting failure. If the command says the import committed, or the response was lost, check the destination before retrying.
- **2**: invalid arguments, oversized, invalid or unsupported input, or a nonempty destination. A refusal does not import any records.

Errors go to stderr without file paths or record values. Open the desktop with `--data-dir PATH` to inspect the destination, or use `serve --owner` for the separate browser preview.

### Preview a CSV import

```sh
caskhead --data-dir PATH import FILE --preview [--json]
```

Use the [raw Caskhead CSV format](../architecture/DATA_PORTABILITY.md#read-only-preview), for example by selecting **Raw text for machine import only** and then **Download raw CSV** in the native owner collection. **Never open raw CSV in a spreadsheet.** Keep the unencrypted file in a trusted local folder, keep it stable while preview runs, and pass a regular file, not a symlink. Limits are 64 MiB per file, 128 KiB per encoded record, and 10,000 data records.

Preview requires an existing, valid database on the current schema. It never creates or upgrades the database, imports rows, or changes the input. SQLite may still use `-wal` and `-shm` coordination files. Do not combine `--preview` with `--yes` or `--duplicates`.

- **0**: preview finished with no issues.
- **1**: operational failure, such as an unreadable file, unusable database or output error.
- **2**: preview found row issues, or input or arguments were invalid.

A completed preview (including one with row issues) writes its report to stdout. With `--json` it is one JSON object, for example `{"data_records":1,"issues":[{"record":2,"kind":"invalid_field","field":"remaining_ml"}]}`. Only `invalid_field` has a `field` key. Record numbers count the header as 1 and each multiline record once. Errors go to stderr. Invalid CSV structure or an unreadable collection produces no report. Neither stream echoes file paths, IDs or cell values.

### Confirm a CSV import

```sh
caskhead --data-dir PATH import FILE --yes --duplicates reject [--json]
```

Use the same raw CSV and existing, current collection as in preview. Review the preview first, then choose a policy explicitly. Confirmation reads and revalidates the supplied file and checks the current collection in the write transaction; it does not depend on a saved preview. It never initializes or upgrades a database or changes the input file.

- `reject` rejects the whole file if any bottle ID already exists, including archived bottles.
- `skip` ignores each existing bottle's whole row without updating it or adding its release or origin. Invalid fields, repeated IDs in the file and conflicting release rows still reject the whole file. A new bottle can reuse a matching active release; it cannot reuse a retired or changed one.

- **0**: committed; stdout reports inserted and skipped bottles, e.g. `{"inserted":1,"skipped":0}` with `--json`.
- **1**: operational or output failure. If the command says it committed but could not write the report, or if you lose the response, check the collection before retrying.
- **2**: invalid arguments or input, or the batch was rejected under the chosen policy. Use `--preview` to inspect validation errors and conflicts; preview also lists existing bottles that `skip` can ignore.

Confirmation errors go to stderr. A rejected batch produces no stdout report. CSV is not a backup: history, archive state, photos and custom fields are not restored. Use `caskhead import --help` for syntax.

### Verify a backup

`caskhead restore FILE --preview [--json]` checks a [format 1 backup ZIP](BACKUP_RESTORE.md#verify-a-backup) with database schemas 5 through 12 in private temporary storage, without upgrading it. It ignores `--data-dir` and `CASKHEAD_DATA_DIR`. Do not combine `--preview` with `--to-new`, `--replace`, `--keep-original` or `--yes`. Use `caskhead restore --help` for syntax.

- **0**: verified and cleaned up; stdout confirms in text or, with `--json`, `{"verified":true}`.
- **1**: operational or reporting failure, such as a missing file, a database error or a problem with temporary storage or stdout.
- **2**: invalid command arguments or a failed backup validation check.

Errors go to stderr. A failed check is not a usable restore.

### Recover to a new directory

`caskhead restore FILE --to-new DIR --yes [--json]` verifies a trusted ZIP and saves the database and photo history at the original schema. Use a **new** name in an existing, stable, private folder outside all collections. This command ignores `--data-dir` and `CASKHEAD_DATA_DIR`, never switches a running instance and refuses even an empty existing directory. The filesystem must support exclusive rename. See [recovery guidance](BACKUP_RESTORE.md#recover-to-a-new-directory).

- **0**: `Backup restored to a new directory.` or `{"restored":true}` on stdout.
- **1**: operational or reporting failure. The destination may already exist, including after a failed final sync or lost confirmation. Keep the ZIP and check the destination before retrying. Never automatically delete it.
- **2**: invalid arguments or failed backup validation. No new collection was published.

Errors go to stderr. Opening an older recovered collection with `serve --data-dir DIR` can upgrade it; keep the ZIP and allow space for a pre-upgrade snapshot.

### Replace a stopped collection

`caskhead restore FILE --replace LIVE --keep-original PREVIOUS --yes [--json]` verifies a trusted [format 1 backup ZIP](BACKUP_RESTORE.md#verify-a-backup) with a database at schema 5 through 12 and exchanges it with a **stopped** collection. The restored copy keeps the archived schema and photo history; opening it with a newer server may upgrade it later.

Specify both paths explicitly. `LIVE` must be the existing collection directory, not a link. `PREVIOUS` must be an unused sibling name. Neither `--data-dir` nor `CASKHEAD_DATA_DIR` selects the target. Do not combine with `--preview` or `--to-new`.

- **0**: `Backup restored; original collection retained.` or `{"replaced":true}` on stdout. The original folder is now at `PREVIOUS`.
- **1**: operational failure, including an unavailable path, busy collection, occupied sibling name, database error, unsupported exchange, uncertain rollback or lost confirmation. The switch may have completed. Check stderr and [inspect both directories](BACKUP_RESTORE.md#replace-a-stopped-collection) before retrying.
- **2**: invalid arguments or a backup or collection that fails validation, including a nonempty WAL or rollback journal. No switch was performed. Never delete those files to make the check pass.
