# Troubleshooting

## The app closes or looks empty

- **Linux window closes during startup:** Check that you're in a graphical session and using the [Linux desktop build](INSTALLATION.md#linux-desktop). The private window exits if it can't establish its connection; it doesn't open a browser instead. If the window stays open and offers **Try the first page**, use it to retry the read. If the redesigned page stays on **Loading page…**, use **Open original collection** at the foot of the page or [restart with the temporary legacy renderer](OWNER_UI.md#temporary-fallback).
- **The collection looks empty:** Check the [data directory](CASKHEAD.md#configuration-and-files) first, especially if you used `--data-dir` or switched source folders. In the redesigned **Collection**, choose **Clear** and, if needed, **Filters & sort → Include archived → Apply**. In the legacy view, use **Clear filters** and **Include archived bottles**. Don't delete either data folder or import over an existing collection to correct a path mistake.
- **Database locked or permission denied:** Wait for the competing operation or close other instances. Check the directory owner, permissions and available space. Keep SQLite sidecars; don't bypass the lock or run the app as root.
- **Port occupied:** For native `serve`, use `--port 0` and open the new printed URL. The private native window already chooses a temporary port. The container launchers use host port 8080; stop the other listener you control before starting Caskhead. Don't change the publish address to work around this.

## The local browser will not sign in

- **Only `ok` appears:** `/healthz` is a health check. With native Nix, use [`serve --owner`](INSTALLATION.md#local-browser-collection), not plain `serve`. With containers use the [launcher for your engine](CONTAINERS.md#first-start). Open the exact `127.0.0.1` sign-in URL it prints, not `localhost`.
- **File missing, expired or already used:** Check the selected collection directory, and select the newest file matching the session's printed port. Files are single-use within five minutes of startup and normally disappear after sign-in. Stop and start the same service for a fresh file if the session ended. Don't print, paste into a URL, back up or share the file.
- **Container launch failed:** Before retrying, check the engine and [stop the failed instance](CONTAINERS.md#stop-and-reopen) if it is still running. On Mac Podman, [check the direct rootless socket](CONTAINERS.md#mac-podman-machine-does-not-connect) and [private data-directory metadata](CONTAINERS.md#podman-rejects-data). Don't use `sudo`, a nonlocal socket or looser permissions. For Docker Desktop use its local `desktop-linux` context.

## A change or export has an uncertain result

An unconfirmed save does not mean the write failed. Note the full IDs from the locked review where supplied. Reopen the same collection and [check the affected record](USER_GUIDE.md#if-the-desktop-disconnects) without resubmitting. **Backup prepared** and **CSV prepared** do not mean the file was saved. Check the completed file in the location you selected. If the ZIP download is too large or repeatedly times out, use the [native CLI](BACKUP_RESTORE.md#create-a-backup-from-the-command-line) or the [container image's CLI](CONTAINERS.md#back-up-verify-and-recover). If restore fails, keep the original, ZIP and any destination that appeared; [check the exit status and destination](BACKUP_RESTORE.md#recover-to-a-new-directory).

## The phone or scanner is unavailable

- **Phone cannot connect:** Check the [explicit LAN flags and printed URL](USER_GUIDE.md#pair-a-phone-native-preview). Neither container launcher nor the private desktop window provides phone access. Check the computer still has the requested private address, both devices are on trusted private Wi-Fi and the firewall allows just the chosen connection. Don't disable the firewall or forward ports.
- **Pairing declined:** Ask the owner for a fresh PIN. If a save was interrupted, check the desktop collection first instead of entering the purchase again.
- **Barcode unreadable:** Use a well-lit JPEG or supported PNG with the complete barcode in focus. If capture fails, [type the code](USER_GUIDE.md#check-a-barcode) or enter bottle details manually. HEIC isn't supported.
- **Label reader missing:** It appears only in an explicitly configured [Linux desktop](INSTALLATION.md#optional-local-label-reading) or [paired phone](CLI_REFERENCE.md#enable-the-optional-paired-ocr-api) manual draft. Check the local executable and English model, or continue with manual entry. Barcode reading doesn't need OCR.

For a bug report, provide the revision, OS, launch mode and steps using fictional records. Don't attach a database, photos, credentials, backups or unsanitized logs. Report vulnerabilities [privately](../../SECURITY.md).
