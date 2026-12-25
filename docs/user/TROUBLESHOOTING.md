# Troubleshooting

## The app closes or looks empty

- **Linux window closes during startup:** Check that you're in a graphical session and using the [Linux desktop build](INSTALLATION.md#linux-desktop). The private window exits if it can't establish its connection; it doesn't open a browser instead. If the window stays open and reports a collection error, choose **Try the first page** to retry the read.
- **The collection looks empty:** Check the [data directory](CASKHEAD.md#configuration-and-files) first, especially if you used `--data-dir` before. Use **Clear filters** and, if needed, apply **Include archived bottles**. Don't delete either data folder or import over an existing collection to correct a path mistake.
- **Database locked or permission denied:** Wait for the competing operation or close other instances. Check the directory owner, permissions and available space. Keep SQLite sidecars; don't bypass the lock or run the app as root.
- **Port occupied:** In the separate `serve` command, use `--port 0` for a free loopback port. The private native window already uses a temporary port.

## A change or export has an uncertain result

**Save not confirmed** does not mean the write failed. Note the full IDs from the locked review where supplied. Reopen the same collection and [check the affected record](USER_GUIDE.md#if-the-desktop-disconnects) without resubmitting. **Backup prepared** and **CSV prepared** do not mean the file was saved. Check the completed file in the location you selected. If the ZIP download is too large or times out, [use the command-line backup](BACKUP_RESTORE.md#create-a-backup-from-the-command-line). If restore fails, keep the original, ZIP and any completed copy; [check the exit status and destination](BACKUP_RESTORE.md#recover-to-a-new-directory).

## The phone or scanner is unavailable

- **Phone cannot connect:** Check the [explicit LAN flags and printed URL](USER_GUIDE.md#pair-a-phone-native-preview). Compose doesn't provide phone access. Check the computer still has the requested private address, both devices are on trusted private Wi-Fi and the firewall allows just the chosen connection. Don't disable the firewall or forward ports.
- **Pairing declined:** Ask the owner for a fresh PIN. If a save was interrupted, check the desktop collection first instead of entering the purchase again.
- **Barcode unreadable:** Use a well-lit JPEG or supported PNG with the complete barcode in focus. If capture fails, [type the code](USER_GUIDE.md#check-a-barcode) or enter bottle details manually. HEIC isn't supported.
- **Label reader missing:** It appears only in an explicitly configured [Linux desktop](INSTALLATION.md#optional-local-label-reading) or [paired phone](CLI_REFERENCE.md#enable-the-optional-paired-ocr-api) manual draft. Check the local executable and English model, or continue with manual entry. Barcode reading doesn't need OCR.

For a bug report, provide the revision, OS, launch mode and steps using fictional records. Don't attach a database, photos, credentials, backups or unsanitized logs. Report vulnerabilities [privately](../../SECURITY.md).
