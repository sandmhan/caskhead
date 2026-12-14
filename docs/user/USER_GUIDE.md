# User guide (planned)

Scanning is not available in the server yet. The [offline decoder trial](../architecture/decisions/0004-retail-decoder.md) uses synthetic barcodes, not phone photos.

Add a release and bottle from Collection; reuse release for duplicates. Use scan from paired phone to identify existing catalog entry; unknown barcode requires manual confirmation. Edit remaining volume/status and record tastings. Wishlist converts to owned bottle. Flights select opened bottles and reveal after scoring. Infinity ledger tracks estimated blend under perfect mixing. Sets track slots. Filter collection and export CSV or print; full backup includes photos. Settings controls units, currency, theme and LAN access. No online metadata or automatic prices. See installation and backup guide.

## Bottle contents

Inventory entry is currently a library feature, not a web page or CLI command. Startup now upgrades the local database to schema 3 and keeps a [rollback snapshot](BACKUP_RESTORE.md) for existing databases. Bottle history retains previous prices and locations, including after archiving. Keep the data directory private.

Duplicate a bottle to reuse its release and size. The new bottle starts sealed and full, with a separate price, purchase date, location and history. Archiving a release prevents new purchases against it but does not hide or change bottles already owned. Restore an archived bottle before editing it. If an edit conflicts, reload and check the current values before reapplying it.

The library tracks volume in whole milliliters. Opening a sealed 750 mL bottle leaves 750 mL. Pouring 30 mL leaves 720 mL. Pouring the last 720 mL marks the bottle finished. A zero or oversized pour is rejected without changing the bottle. To fix a recording mistake, correct the status and remaining amount together.
