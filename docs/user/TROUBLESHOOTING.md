# Troubleshooting

**Linux desktop window closes during startup:** If the initial collection response cannot be opened, Caskhead exits rather than retrying or opening a browser. Check the [Linux desktop installation](INSTALLATION.md#linux-desktop) and your graphical session, then reopen Caskhead. If the window instead shows a collection error, choose **Try the first page** to retry the read.

**Phone cannot connect:** Check the [native phone preview instructions](USER_GUIDE.md#pair-a-phone-native-preview). If the server did not print a phone URL, check the launch flags and whether the computer still has the requested private address. Compose does not provide phone access. Use only trusted private Wi-Fi, not a public network. Check guest isolation and firewall rules without disabling the firewall or forwarding the port.

**Pairing declined:** Reload the phone page and request a fresh PIN on the desktop. If a save was interrupted, check the desktop collection before entering it again.

**JPEG scan unavailable or no barcode found:** Choose a JPEG (not HEIC) within the size limits, with the whole barcode in focus and without glare. If processing is busy, wait and choose the file again before scanning, or [type the code](USER_GUIDE.md#check-a-barcode). Manual bottle entry works without a scan.

**Label reader missing or unavailable:** It appears only in a paired manual draft with [local OCR enabled](CLI_REFERENCE.md#enable-the-optional-paired-ocr-api). If the phone cannot prepare a JPEG, try a [supported PNG](USER_GUIDE.md#read-a-label-optional). If a valid PNG cannot be read, check that the local engine is executable and the English model is available. You can continue manual entry without a scan or label read.

Database locked: stop duplicate processes and retry; do not delete WAL. Permission denied: check data mount ownership. Port occupied: choose another port. Restore failure: retain original and inspect validation message. Report OS, version, command and redacted logs; never attach private database by default.
