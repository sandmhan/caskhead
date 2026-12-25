# Upgrade Caskhead without losing your collection

**Docker Compose or Podman:** follow [Change versions](CONTAINERS.md#change-versions) instead. Keep the extracted folder: its `data` subdirectory is the collection.

## Before updating

1. Note the [data directory](CLI_REFERENCE.md#available-now) your current app uses. Keep it separate from the app, installer or source checkout. If you chose a custom path, use that same path on the first launch of the new version.
2. With the old version, make a [full ZIP backup](BACKUP_RESTORE.md) and [verify it](BACKUP_RESTORE.md#verify-a-backup). If you use the app to make the ZIP, wait for the file save to finish. Keep the verified ZIP in separate protected storage: it is not encrypted. Keep a copy of the old app or installer, then close every Caskhead window and stop any server using the collection before changing versions.
3. Make sure there is space in the data directory for the database, the upgrade snapshot and SQLite's temporary files. Replace the app, not the data directory.

## First launch and restart

Start the new version using the same data directory. If you installed through a configuration flake, update its `caskhead` input and apply that configuration. If you installed through a Nix user profile, update that entry rather than installing another copy. Keep the previous revision or profile generation until you have checked your data. The app upgrades a supported older database on first open and leaves a database-only `pre-upgrade-*/snapshot.sqlite3` in the data directory. Photo files stay in `photos/`; the snapshot alone does not contain them. An ordinary restart of the current schema does not create another snapshot.

Verify your bottle count, some purchase details and history, and an existing photo. Clear any filters before comparing counts. Close and reopen the app and check again. If the cellar looks empty, check the selected data directory first; do not import a backup over it or delete either directory.

## If startup fails or you need to go back

Keep the data directory, database sidecar files, photos, snapshots and verified ZIP intact. If another instance held the datastore open, stop it before retrying. For other startup errors, check free space, permissions, the data path and the installed app version before trying again. If an older app reports that the schema is newer than it supports, do not attempt to downgrade that database in place.

To go back, stop the new app and use the matching old build on a **separate private copy**. Follow the [snapshot rollback instructions](BACKUP_RESTORE.md#upgrade-snapshots-available-now) to pair a completed pre-upgrade database with the retained photos, or [recover your verified ZIP to a new directory](BACKUP_RESTORE.md#recover-to-a-new-directory). Keep the upgraded directory unchanged. A rollback does not include purchases or edits made after the snapshot or backup.

## What the regression drill covers

From a developer checkout, run `cargo test --locked --test collection_upgrade`. It uses synthetic data in temporary directories. It exercises the app's storage startup against schema 5: preserving a catalog entry, bottle purchase and revision history, and a real PNG through upgrade, restart and a separate rollback copy. It also holds a SQLite writer reservation to check that a blocked startup leaves the old database and photo readable, and that startup succeeds after the writer releases it. This tests the blocked startup path, not an interruption during migration or an out-of-space condition.

This drill does **not** verify installer updates or graphical launch. On each supported platform, use the exact previous and candidate packages with a disposable account and synthetic data. Save a bottle with a price, a location and a photo in the previous app; verify a full backup. Close the old app, install the candidate over it, and launch from the applications menu or Finder. Verify the same collection and photo, then close and relaunch to check persistence. Record the OS, package versions, exact candidate revision and observed outcomes. See the [separate release installer checks](../development/RELEASE_PROCESS.md#before-tagging).
