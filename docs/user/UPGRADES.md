# Upgrade Caskhead without losing your collection

**Docker Compose or rootless Podman:** follow [Change versions](CONTAINERS.md#change-versions) instead. Keep the old extracted folder and its `data`, the verified backup, and the matching source ZIP or engine-specific archive. Test the new build on a recovered copy, not the original. On Linux, keep the [optional catalog](CONTAINERS.md#try-a-local-catalog-on-linux) separately. To roll back, stop the new container and rebuild from the old source or reload the matching old archive before opening the untouched original. `--no-build` alone does not select the old version. Never open migrated data with an older image.

## Before updating

1. Note the exact app revision and [data directory](CLI_REFERENCE.md#available-now) in use. Keep the collection separate from the app, installer or source checkout. If you set `--data-dir` or `CASKHEAD_DATA_DIR`, use the same absolute path when opening the same collection. To test first without touching it, [recover the verified backup to a new directory](BACKUP_RESTORE.md#recover-to-a-new-directory) and explicitly point the new app there.
2. With the old version, make a [full ZIP backup](BACKUP_RESTORE.md) and [verify it](BACKUP_RESTORE.md#verify-a-backup). If you use the app to make the ZIP, wait for the file save to finish. Keep the verified ZIP in separate protected storage: it is not encrypted. Keep a copy of the old app or installer, then close every Caskhead window and stop any server using the collection before changing versions.
3. Make sure there is space in the data directory for the database, the upgrade snapshot and SQLite's temporary files. Replace the app, not the data directory.

## First launch and restart

Update the application only. For a configuration flake, update the `caskhead` input and apply the configuration. For a Nix user profile, update the existing entry rather than installing another copy. For a source build, keep the old source or Nix build link until you have checked the new build. Open the new version on your intended data directory with the same launcher and `--data-dir` if used. With a browser service, use its new sign-in file.

On first open, the app upgrades a supported older database and leaves a database-only `pre-upgrade-*/snapshot.sqlite3` in the data directory. Photos stay in `photos/`; the snapshot alone does not contain them. An ordinary restart of the current schema does not create another snapshot.

In **Collection**, choose **Clear** (**Clear filters** in the legacy view), then verify your bottle count, purchase details, history and an existing photo. Close and reopen with the same data path and check again. If the cellar looks empty, check the selected path first; do not import over it or delete either directory. [Switching to the original renderer](OWNER_UI.md#temporary-fallback) is not a database downgrade.

## If startup fails or you need to go back

Keep the data directory, database sidecar files, photos, snapshots and verified ZIP intact. If another instance held the datastore open, stop it before retrying. For other startup errors, check free space, permissions, the data path and the installed app version before trying again. If an older app reports that the schema is newer than it supports, do not attempt to downgrade that database in place.

To go back, stop the new app and use the matching old build on a **separate private copy**. Follow the [snapshot rollback instructions](BACKUP_RESTORE.md#upgrade-snapshots-available-now) to pair a completed pre-upgrade database with the retained photos, or [recover your verified ZIP to a new directory](BACKUP_RESTORE.md#recover-to-a-new-directory). Keep the upgraded directory unchanged. A rollback does not include purchases or edits made after the snapshot or backup.

## What the regression drill covers

From a developer checkout, run `cargo test --locked --test collection_upgrade`. It uses synthetic data in temporary directories. It exercises the app's storage startup against schema 5: preserving a catalog entry, bottle purchase and revision history, and a real PNG through upgrade, restart and a separate rollback copy. It also holds a SQLite writer reservation to check that a blocked startup leaves the old database and photo readable, and that startup succeeds after the writer releases it. This tests the blocked startup path, not an interruption during migration or an out-of-space condition.

This drill does **not** verify installer updates or graphical launch. On each supported platform, use the exact previous and candidate packages with a disposable account and synthetic data. Save a bottle with a price, a location and a photo in the previous app; verify a full backup. Close the old app, install the candidate over it, and launch from the applications menu or Finder. Verify the same collection and photo, then close and relaunch to check persistence. Record the OS, package versions, exact candidate revision and observed outcomes. See the [separate release installer checks](../development/RELEASE_PROCESS.md#before-tagging).
