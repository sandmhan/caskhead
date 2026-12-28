# Backup and restore

Use a **full ZIP** for recovery. It includes the whole database and referenced photos, including older versions. CSV, logical JSON and database-only upgrade snapshots are not substitutes. ZIP downloads are available in the Linux app and browser owner workspace. Verification and restore use the command line; the owner workspace does not switch collections or restore ZIP files. If you launched through Nix without installing a CLI, replace `caskhead` in the terminal commands with `nix run github:sandmhan/caskhead/develop --` (or `nix run . --` from the matching checkout). For a first practice restore with fictional data, follow the [Linux tutorial](USER_GUIDE.md).

See [owner launch and sign-in](OWNER_UI.md) for Docker Compose, rootless Podman and Nix. In a container, follow the [container backup and recovery steps](CONTAINERS.md#back-up-verify-and-recover) to verify and restore without installing a host CLI.

<a id="download-a-full-backup-native-desktop"></a>

## Download a full backup

In the macOS native desktop preview, **Transfers** → **Backup availability** explains why ZIP downloads are unavailable. Close the app, then start `caskhead serve --owner --data-dir PATH` with the same data directory. [Sign in to the separate browser service](USER_GUIDE.md#desktop-sign-in-native-only), or use the [local backup command](#create-a-backup-from-the-command-line) instead.

1. Choose a private folder outside the data directory, not a shared or synced folder. In the browser preview, check where your browser saves files. Allow free space in the data directory for a temporary database copy, photo history and the ZIP.
2. In the redesigned workspace, choose **Transfers** → **Backup settings** to jump to **Full backup** on the settings page. From redesigned **Collection**, you can also use **Window settings** (native) or **Owner settings** (browser). From the original collection, use **Cellar menu** → **Desktop settings** or **Owner session**. The Linux settings page offers **Skip to full backup**. Read the warning under **Full backup**. Check **I will keep this backup private**, then select **Download full backup**. This includes archived bottles, private details and earlier photos regardless of collection filters. Even tags and custom fields you cleared remain in the backup’s bottle history. It is **not encrypted**.
3. In the Linux app, **Backup prepared** does not confirm a save. If **Save private export** opens, choose a new filename in your private folder and check that the completed ZIP appears there. The app saves new ZIPs with owner-only permissions (`0600`). Canceling or seeing no dialog means no new copy was saved. The browser service uses your browser’s downloads and does not provide this file protection. Keep earlier verified backups and a copy on separate protected storage. Signing out does not remove downloads or cancel transfers already sent to the browser. [Verify the completed ZIP](#verify-a-backup) before relying on it.

**Export not saved** in the Linux app means you must not rely on the selected path for a new backup. The app does not replace existing files or publish a new file if it cannot establish owner-only permissions. Check free space and permissions, then choose a new name in a private local folder on a filesystem that supports owner-only permissions and hard links. If your destination does not support them, save locally first, verify the ZIP, then copy it to protected storage.

Each attempt needs a fresh confirmation. Focus moves to **Preparing full backup…** while the backup controls are disabled. The message updates when preparation finishes without moving focus back if you’ve tabbed elsewhere. The browser checks the received byte count and basic ZIP structure before offering a download up to 64 MiB. This is not verification of the contents; use [restore preview](#verify-a-backup) for that.

A size error (413) can mean the full backup exceeds the 64 MiB download limit in **Desktop settings** or **Owner session**, or that another request or archive limit was reached. Filters cannot shrink a full backup. A timeout (408) means the five-second preparation deadline expired, but staging may still be running. A busy response (429) means a CSV import, CSV download or backup is still using the shared slot. After a timeout, busy response or unconfirmed backup, wait before trying again. Confirm each new download attempt. If access ended before Caskhead could offer the download, reopen the app or sign in again in the separate browser service before starting a new backup.

After a timeout, size error or unconfirmed backup in the Linux app, expand **Command-line backup** below the message for instructions. Opening it does not run a command or retry the download.

For a larger or persistently slow backup, use the [command-line backup and `--preview` workflow](#create-a-backup-from-the-command-line). Use the same data directory, close the app first if needed, and choose a new filename outside the data directory. The CLI and [library writer](#zip-backup-library) avoid the download limit and deadline, but the backup [format limits](../architecture/decisions/0010-backup-zip.md#format-1) still apply. Neither omits data to fit. Keep the data folder and previous verified copies, check free space and original photos, and never rely on an incomplete download. CSV is not a substitute for a full backup.

## Concurrent access

Use a private local data directory on a filesystem that supports advisory directory locks. The server and collection commands take shared locks, so normal reads and writes can continue together. If the directory is locked exclusively, Caskhead refuses to open the collection. Let the other operation finish and retry. Do not move the directory, remove files or bypass a lock to make a command run.

These locks do not stop older builds or other tools. Stop all instances before moving data or changing versions. Preview and recovery to a new directory do not need access to the configured collection.

## Upgrade snapshots (available now)

Stop other instances before changing versions. Use a private local directory with room for the database, snapshot and SQLite temporary files. Opening an older supported schema creates a new `pre-upgrade-*/snapshot.sqlite3` inside the data directory before updating the database. Each snapshot includes committed database changes, even those still in the write-ahead log (WAL). A new database or ordinary restart does not create a snapshot. A failed check or migration stops startup; don't delete the database, WAL or snapshots to fix it. Ignore incomplete `partial.sqlite3` files.

After a crash, leave `caskhead.sqlite3-journal` beside the database. Startup refuses a missing or zero-length database with nonempty `-wal`, `-journal` or `-shm` files. Keep these files together for recovery; use a different empty directory for a fresh start. Stop other instances and restart with the same directory. If SQLite needs to undo interrupted writes, Caskhead first checks recovery on a temporary copy of the database and rollback journal. Allow extra space for both. If recovery fails, preserve the entire directory including sidecar files.

For rollback, stop all instances and keep the entire original folder untouched. In a **new, empty private directory**, copy the desired completed snapshot as `caskhead.sqlite3`. Do not mix in old WAL or shared-memory files. If the collection had photos, also copy the retained `photos/` folder, including older PNGs, into that directory. Use private copies, not links. The snapshot contains photo references, **not** the images. If files are missing, recover them from a protected backup before continuing.

Start the matching old build with `serve --data-dir PATH` pointing at the copy, not at the upgraded folder. Check bottle details and photos and verify a new full backup of the copy, including photo history. Changes after the snapshot are not included. Starting the new build on this copy will upgrade it again.

Snapshots are retained until you remove them. They are not independent backups: keep a protected copy elsewhere and remember that photos and other files are not included. Never copy a live database file alone.

## Temporary collection copy (library only)

[`storage::stage_snapshot`](../../src/storage.rs) takes an open pool and a private, existing scratch directory. Allow space for the database, temporary files and **all** photo versions, including those of archived bottles. The result is a temporary folder with `caskhead.sqlite3` and `photos/`. You can open it separately with `storage::open` to check old and new revisions without the original directory. Close the scratch pool before dropping the temporary folder guard. Dropping it attempts to remove the copy; a crash can leave private data on disk.

This is not a retained backup. The copy excludes unreferenced files and upgrade snapshots. Missing or damaged referenced images and broken links to bottle history stop the copy before a ZIP can be published; preserve the source and check your protected copies.

## Create a backup from the command line

Use an existing collection and a private local backup folder **outside** its data directory. Do not use a separate mount of any collection subfolder as the backup folder. Allow room there for both the ZIP and a temporary copy of the database and photos. Substitute your own paths and choose a new filename each time:

```sh
caskhead backup --data-dir "/private/cellar" --output "/private/backups/cellar-01.zip"
caskhead restore "/private/backups/cellar-01.zip" --preview
```

For scripts, add `--json` to each command. Backup reports `{"created":true}` and preview reports `{"verified":true}`. Check each exit code. If backup confirmation fails (exit 1), a completed ZIP may still exist. Keep the file and run preview before deciding whether to make a new backup. If only the preview confirmation fails, rerun preview on the same ZIP with working stdout.

The ZIP is **not encrypted**. It includes private details, archived purchases and referenced photo history regardless of desktop filters. Keep verified copies on separate protected storage. The [backup command](CLI_REFERENCE.md#create-a-backup) reads the current database without migrating it. Committed changes in the write-ahead log (WAL) are included; uncommitted changes are not. SQLite may create or update coordination files (`-wal`, `-shm`) alongside the database even for a read-only backup. Leave these files in place. Keep the folder private and stable. Caskhead refuses database files and sidecars with symbolic links or multiple hard links on Unix. Do not use hard links to keep copies. If the database needs recovery or an upgrade, preserve the original and use the matching application version. Never substitute a new empty collection.

If a referenced photo is missing or damaged, even one used only by an earlier bottle revision, the command exits 1 without publishing a new ZIP. Keep the collection and earlier backups. You can [verify an earlier ZIP](#verify-a-backup) even if the original data directory is unavailable.

## ZIP backup (library)

[`storage::backup_zip`](../../src/storage/backup.rs) takes an open pool and a **new** filename outside the data directory. Use an existing, private local folder with room for a complete scratch copy and an uncompressed archive. Use a different filename each time, such as `cellar-01.zip`. A directory path ending in `/` or `/.` is rejected. The library never overwrites an existing backup. Keep multiple copies, including one on separate protected storage. Archives include private prices and historical photos and are **not encrypted**. Keep the destination stable until completion.

The [format limits](../architecture/decisions/0010-backup-zip.md) apply to the entire collection. On error or interruption, keep the original and previous backups. A crash can leave private temporary files, and an error syncing the destination can leave a new archive whose durability is uncertain. Retry with a new filename. Do not extract untrusted archives into a data folder.

## Verify a backup

Run `caskhead restore "/private/backups/caskhead.zip" --preview` with the path to your own completed ZIP, not a symlink. Use a trusted, stable local temporary folder outside the collection with space for a full copy. Set `TMPDIR` before starting if needed. The command checks the archive, database and photo history in a new private temporary folder. It removes the copy before reporting **Backup verified**. An interruption or cleanup failure can leave unencrypted files under `caskhead-preview-*` in temporary storage. Keep that folder private.

Preview accepts format 1 ZIPs with database schemas 5 through 12 and PNGs that match the current encoder. The manifest must match the database's schema and version header. Schema 6 added saved barcode mappings, schema 7 added private tasting notes and flavor tags, schema 8 added private wishes and manual references, and schema 9 added links from converted wishes to their owned bottles. Schema 10 adds private flight storage. Backups containing flight data include the bottle identities even before reveal; do not share them as participant sheets. Schema 11 adds private infinity ledgers, including snapshots of source names and strengths. Schema 12 adds private collectible sets, including their slot labels and bottle links. Use only your own protected backups: checksums detect damage but do not prove who created an archive.

Preview does not upgrade the temporary copy, open the configured live collection, start the server, compare your current inventory or replace any files. If verification fails, keep both the archive and the original collection. Check the [exit code](CLI_REFERENCE.md#verify-a-backup). If temporary storage filled up (exit 1), retry the same ZIP with enough space for the full copy. For an invalid archive, try another protected copy.

### Compare a temporary copy in the library

Use [`storage::restore_scratch`](../../src/storage/backup/restore.rs) with the ZIP file itself (not a symlink) and a separate, existing private folder. Allow space for a full copy. Verification returns the temporary copy at its original schema. If you then call `storage::open` to check counts, prices and tags, it upgrades an older supported copy and creates a pre-upgrade database snapshot **inside the temporary directory**. Neither step changes the ZIP or your live collection.

CSV and ZIP downloads are separate snapshots. A change saved between them can make both downloads correct but different. For a direct comparison, avoid edits during both downloads, then export from the copy using the same filters, sort order, archive setting and CSV mode. Check custom fields, photos, tasting notes, saved wishes, flights, infinity ledgers and collectible sets separately; collection CSV does not include them. Close the pool and drop the temporary folder guard when finished. A crash can leave a private `restore-*` folder; never use an incomplete folder for recovery. Preview never switches a collection.

## Recover to a new directory

Use your own trusted backup and choose a name that **does not exist**, even as an empty folder. The parent must already exist. Keep it private, outside any collection and on a local filesystem that supports exclusive rename. Allow space for the full database and all photo versions.

```sh
caskhead restore "/private/backups/cellar-01.zip" --to-new "/private/recovered" --yes
```

The [recovery command](CLI_REFERENCE.md#recover-to-a-new-directory) verifies the ZIP again before saving the copy. It ignores the configured data directory. It does not start the server or switch a running instance. Add `--json` for a machine-readable confirmation.

Keep the ZIP and the original collection. Close the original app or stop its service. Open `caskhead desktop --data-dir "/private/recovered"` on Linux, or use `serve --owner --data-dir "/private/recovered"` for the browser preview. An older restored database may be upgraded on first open. Check your counts, archived purchases and photos. To go back, close the recovered copy and open the original directory with the matching build. Changes made to the recovered copy do not transfer back.

If recovery fails, check the [exit code](CLI_REFERENCE.md#recover-to-a-new-directory) and the destination before retrying. A lost confirmation does not mean the copy failed. Never use an incomplete `restore-*` staging folder.

<a id="practice-desktop-zip-recovery"></a>

### Practice: compare CSV and ZIP recovery in the browser preview

This drill uses the redesigned workspace in the separate browser service. For a shorter native exercise, see the [first-use tutorial](USER_GUIDE.md). Use a separate, initially empty private directory for this synthetic collection, not your real cellar. Substitute your own private paths below. Keep the unencrypted CSV, ZIP and recovered data in private local folders. This is a manual comparison, not a substitute for preview or a guarantee against future data loss.

1. Start the synthetic collection with `caskhead serve --data-dir "/private/practice" --owner` and [sign in](USER_GUIDE.md#desktop-sign-in-native-only). [Add two purchases of the same release](USER_GUIDE.md#add-a-sealed-bottle), with different prices and locations. Give only the first a distinctive tag, a text field such as `Mark` = `001`, and a synthetic PNG [photo](USER_GUIDE.md#bottle-photos). Note both full Bottle IDs and their details privately, then [archive the second](USER_GUIDE.md#archive-and-restore-bottles).
2. In **Collection**, set **Filters & sort** → **Tag** to the first bottle’s tag and choose **Apply**, leaving archived bottles excluded. Check the **Applied** line, then choose **Export all matches · CSV** → **Download CSV**. It should contain the first purchase, not its archived sibling. Use the default spreadsheet-safe mode; [CSV](USER_GUIDE.md#exporting-a-collection) omits photos, custom fields and archive state. Without editing the collection between downloads, choose **Transfers** → **Backup settings** and [download the full ZIP](#download-a-full-backup). Keep both files and identify the completed ZIP by its actual download path.
3. Choose **Sign out** on the settings page, close the source tabs and stop the original server. Substitute the completed ZIP's path below. Choose a nonexistent recovery directory in an existing private parent outside the original collection. Preview first, then recover; stop and retain everything if either command fails. See [verification](#verify-a-backup) and [recovery](#recover-to-a-new-directory) for space and failure guidance.

   ```sh
   caskhead restore "/private/backups/practice.zip" --preview &&
     caskhead restore "/private/backups/practice.zip" --to-new "/private/practice-recovered" --yes
   ```

4. Start `caskhead serve --data-dir "/private/practice-recovered" --owner` and sign in with the new code. Apply the same tag filter and download a second spreadsheet-safe CSV. Compare the files as text: their contents should match. Ignore hyphens when comparing CSV Bottle IDs with the IDs in bottle details. Choose **Clear**, then **Filters & sort** → **Include archived** → **Apply**. Both purchases should have their original IDs and locations; the second should still offer **Restore bottle**. A filtered CSV is only a subset; the ZIP is the full collection.
5. **Only in the recovered copy**, check the first bottle's photo and open [**Tags & fields**](USER_GUIDE.md#tags-and-custom-fields) in its details. Check the tag and typed text value against the originals. Change only the tag, then choose **Review** → **Confirm save**. Check the saved values. Stop the server, restart it with the same recovered path and `--owner`, and sign in again. Check that the new tag, original text field and photo persisted, and that the second purchase is still archived when included. Keep the original collection and ZIP unchanged. To return to the original, stop the recovered server and start the matching build with the original path; changes to the copy do not transfer back.

For this drill in the original collection, use **Advanced filters**, **Apply filters** and **Clear filters**. Export from **Print and export** → **Download CSV**, and download the ZIP from **Cellar menu** → **Owner session** → **Full backup**. Use **Include archived bottles** and reopen **Open original collection** if you return via the default redesigned page.

### Recover to a new directory in the library

Use [`storage::restore_new`](../../src/storage/backup/restore.rs) with a trusted ZIP and a **new** directory name in an existing private local folder outside any collection. Keep the folder stable and allow space for the entire database and photo history. The library verifies the same contents as preview, then publishes the complete folder without replacing even an empty directory. The filesystem must support exclusive rename. No running instance changes its data directory.

The copy keeps its original schema. Before opening it with a newer version, keep the ZIP and allow space for an [upgrade snapshot](#upgrade-snapshots-available-now). Check counts, archived purchases and photos in the copy. Keep the original collection untouched.

If interrupted, keep the ZIP. A `restore-*` staging folder can be incomplete; do not use it as a collection. If the requested destination appeared despite an error, it may be complete but not durably saved. Do not delete or reuse it automatically. Check it separately and retry with another new name if necessary.

## Replace a stopped collection

Prefer [recovery to a new directory](#recover-to-a-new-directory) if you can start the server from a new location. To keep using the existing path, first make an independent backup of the current collection and [verify](#verify-a-backup) the trusted ZIP you want to restore. Keep both archives outside the data folder. Allow space for a complete copy.

1. Shut down Caskhead cleanly, close and drop every library pool handle, and stop any other tools that write to the folder. Replacement refuses a locked collection or one with a nonempty SQLite WAL or rollback journal. Do not delete sidecars to force it; recover the original first if it did not shut down cleanly.
2. Check the paths carefully. `live` must be the existing collection directory, not a symlink. Choose a `previous` name that does not exist in the same stable, private parent folder. The [restore command](CLI_REFERENCE.md#replace-a-stopped-collection) ignores the configured data directory. Substitute your own paths before confirming:

   ```sh
   caskhead restore "/private/backups/cellar-01.zip" --replace "/private/live" --keep-original "/private/previous" --yes
   ```

3. The command uses [`storage::restore_replace(zip, live, previous)`](../../src/storage/backup/restore/replace.rs) to verify the backup again before exchanging directories. On success, `live` contains the restored database at its archived schema and its photo history. `previous` contains the **entire original folder**, including files not in the ZIP. Keep both copies and the ZIP. Before starting the server, allow room for an upgrade snapshot if the restored schema is older. Verify counts, archived purchases and photos after reopening.
4. To return to the original after a confirmed switch, stop the server and point it at `previous` using the matching build. Changes made in the restored copy do not transfer back.

If replacement fails or is interrupted, preserve both directories and the ZIP. A folder at `previous` can contain either the retained original or the verified incoming copy, depending on when the operation stopped. A `restore-*` folder may be incomplete. Identify both complete copies before reopening, moving or retrying; do not infer success from directory names alone. If the filesystem does not support both exclusive rename and atomic directory exchange, [recover to a new directory](#recover-to-a-new-directory) on a private local filesystem that supports exclusive rename, and point the stopped server at the verified recovered copy instead.
