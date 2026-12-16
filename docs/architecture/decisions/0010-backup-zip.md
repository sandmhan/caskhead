# ADR 0010: Stored ZIP with a hashed file inventory

Accepted for #8 and #16 (F16, N03, N07): writer, desktop download, scratch verification, recovery to a new directory and stopped-collection replacement in the library and local CLI.

## Format 1

Use a ZIP with stored entries, not a compressed stream. PNGs are already compressed. This costs more space for SQLite but simplifies bounding reads and avoids runtime codec dependencies. No encryption or authentication: SHA-256 detects damage, not a maliciously replaced manifest. Protect backups like live data.

- First `caskhead.sqlite3` (up to 2 GiB), then every referenced `photos/<32 lowercase hex digits>.png` in ID order, including historical attachments. At most 50,000 photos, each up to 10 MiB. Database and photos together at most 64 GiB. ZIP64 offsets may be needed. These initial implementation limits bound file metadata and restore work; fail rather than omit data.
- Last `manifest.json` (up to 10 MiB): UTF-8 JSON object with integer `format_version` (1), integer `schema_version` (checked migration count), string `app_version` (Cargo package version) and `files` array in payload order. Each element has `path` (exact relative ZIP name), `size` (integer bytes), `sha256` (64 lowercase hex digits). The manifest does not hash itself.
- No directory entries, links, sidecars, logs or unrelated files. Sessions must stay out of the collection database. Do not add persistent secrets without revisiting the snapshot design.

## Publication and recovery

Use the [checked temporary copy](0008-bottle-photos.md), enumerate its photo rows again and verify digests while streaming staged files into a private temporary ZIP beside the destination. Finish and sync before publishing without replacement; sync the directory afterwards. Cancellation while blocking I/O runs may still publish a complete file. On failure preserve earlier backups; see [recovery guidance](../../user/BACKUP_RESTORE.md).

## Desktop download

Only the [native owner](0011-desktop-owner.md) can request a backup. Use a same-origin POST with CSRF and explicit confirmation of the unencrypted contents. No URLs containing credentials, server paths from the browser or retained archives in the live folder. Stage in the private data directory using the same checked writer, unlink the temporary ZIP and recheck the session before sending headers or returning a staging error. The shared CSV/ZIP slot stays with the ZIP task even if the five-second request deadline expires, then with the response stream until completion or drop. An interrupted process can leave private staging files. Logout cannot recall a response already authorized for streaming.

The desktop uses a Blob so it can send the required Origin from WebKit. Each attempt consumes one confirmation. Before offering a download, check the received byte count and basic single-disk ZIP framing (local header signature, central directory bounds and leading signature, end record). This does not check the manifest or file contents; use scratch verification before relying on the archive. Limit the finished ZIP to 64 MiB, like desktop CSV. This is not a scratch disk quota: SQLite first writes the compact database, then the remaining payload budget limits photo staging; ZIP framing and manifest are checked against the final limit. Reject the whole download on overflow. The library writer retains its larger format limits and separate destination rules.

## Scratch verification

Stream into new private temporary storage. Use the locked `zip::unstable::stream` visitor (exact pin required) rather than building an index from unchecked entry counts. Require matching local and central headers, regular files, stored bytes, strict names, private exclusive creation and the ordered manifest. Charge up to 16 MiB for ZIP framing in addition to the payload and manifest limits. Do not interpret archive permissions as instructions. The scratch guard owns all files even on rejection. Only open SQLite after ZIP validation succeeds.

Accept manifest schema versions from 5 (the photo migration) through the current migration count (12). Tasting notes, flavor tags, wishes, manual references, conversion links and private flight assignments are stored in the database, not in separate ZIP members. Open the frozen copy read-only and immutable with trusted schema disabled, so verification does not create SQLite sidecars even if the backed-up database uses WAL mode. First compare DDL with a replay of exactly the migration prefix specified by the validated manifest. Then check the application ID, require the SQLite `user_version` to match the manifest, and check integrity and foreign keys. Scratch verification does not migrate the database. A later call to `storage::open` on the verified copy is a separate operation that can upgrade it in place.

Both snapshot staging and scratch restore check the frozen database for a real, unarchived bottle revision at each photo attachment, even if the bottle was archived later. This prevents publishing a ZIP that would fail this same check on restore. A foreign key only identifies the bottle; restoring a database does not rerun its insert triggers. Compare every photo row to the ordered inventory, then decode each PNG under the upload limits and require the same dimensions and hash after re-encoding. This intentionally rejects noncanonical bytes. Revisit encoder reproducibility and recheck supported historical schemas before changing codecs or migrations. See [scratch restore coverage](../../TRACEABILITY.md#scratch-restore); [stopped-collection replacement](#stopped-collection-replacement) reuses the verifier but has a separate publication step.

## Retained recovery

Use the same bounded verifier for temporary previews and [recovery to a new directory](../../user/BACKUP_RESTORE.md#recover-to-a-new-directory-in-the-library). Keep the original schema so upgrade and rollback remain separate. The owner supplies an existing stable, private parent. Stage inside that parent, sync every payload on its original write handle, finish verification and close SQLite, then sync the photo and staging directories. Only then publish the directory with `rustix` exclusive rename (`RENAME_NOREPLACE` on Linux, `RENAME_EXCL` on macOS). Do not fall back to check-then-rename: a competing process could create an empty directory between those operations. Do not copy directly into the destination: readers could see incomplete files.

Sync the parent after rename. A failed final sync means the complete directory may be visible but its durability is uncertain. Preserve it rather than risk deleting a directory already opened by another process. Interruption before publication can leave a private staging directory. Recovery to a new name neither takes exclusive access to nor switches a live collection. Exclusive rename support and recovery after interruption require separate qualification on each supported filesystem.

## Coordinating collection access

SQLite locks protect transactions, not the mapping between a directory name and the database, WAL and photos inside it. For #16, take a shared advisory lock on the existing data directory itself before inspecting database files, including before startup recovery and migrations. This avoids creating a lock file in a read-only collection. Ordinary concurrent commands can still share the directory. Refuse access if locking fails; never fall back to an unlocked open.

Check the directory identity immediately after locking. The [pool options](../../../src/storage.rs) own the lock through a hook that rechecks identity before admitting each new SQLite connection to the pool. The hook runs after SQLite opens the connection, so it does not make a rename by a non-cooperating process safe. For a confirmed write, retain the shared directory lock across both the read-only preflight and the subsequent SQLite writer open. Close and drop all pool handles before attempting exclusive access.

These advisory locks cannot fence older versions, detached connections or external tools. Keep paths stable and stop other processes. Recovery to a new name still does not open the configured collection.

## Stopped-collection replacement

[`restore_replace`](../../../src/storage/backup/restore/replace.rs) exclusively locks the original directory and the private incoming directory. It refuses a nonempty WAL or rollback journal rather than recovering or checkpointing the original, and validates the original database read-only and immutable. The incoming copy goes through the same bounded verification and sync sequence as retained recovery. Its archived schema is unchanged.

Recheck the locked identities, publish the verified incoming folder under the unused sibling name without clobbering it, and sync the parent. Disarm automatic cleanup once that name is published. Recheck the two identities, then atomically exchange the directory entries (`RENAME_EXCHANGE` on Linux, `RENAME_SWAP` on macOS) and sync the same parent. Both inode locks remain held across the exchange and sync. The switch never falls back to sequential renames. It changes whole directory entries, so the original is retained without rebuilding it from the ZIP.

If the post-exchange sync fails, reverse the exchange and sync the parent again. If either rollback step fails, report uncertainty and preserve both names. Publication may already have left the incoming copy at the sibling name on error; interruption or cancellation does not imply the exchange did not happen. Follow the [recovery guidance](../../user/BACKUP_RESTORE.md#replace-a-stopped-collection). See [Linux process interruption drills](../../TRACEABILITY.md#stopped-collection-replacement). Cross-platform qualification is separate.

The [CLI](../../user/CLI_REFERENCE.md#replace-a-stopped-collection) requires two explicit directory paths and `--yes`. It never infers the target from configuration, opens a serving pool or performs a separate rename. A lost confirmation cannot reverse a successful switch.

`zip` 9.9.0 (MIT, defaults disabled), `serde` and `serde_json` (MIT option). New transitive packages offer MIT or MIT-0; preserve notices. The existing dev-only `chrono` warning remains.
