# Troubleshooting

**Phone cannot connect:** Check the [native phone preview instructions](USER_GUIDE.md#pair-a-phone-native-preview). If the server did not print a phone URL, check the launch flags and whether the computer still has the requested private address. Compose does not provide phone access. Use only trusted private Wi-Fi, not a public network. Check guest isolation and firewall rules without disabling the firewall or forwarding the port.

**Pairing declined:** Reload the phone page and request a fresh PIN on the desktop. If a save was interrupted, check the desktop collection before entering it again. If the [barcode check](USER_GUIDE.md#check-a-saved-png) does not return a usable match, type the bottle details manually. The app does not read printed label text.

Database locked: stop duplicate processes and retry; do not delete WAL. Permission denied: check data mount ownership. Port occupied: choose another port. Restore failure: retain original and inspect validation message. Report OS, version, command and redacted logs; never attach private database by default.
