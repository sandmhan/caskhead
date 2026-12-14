# User guide (planned)
Add a release and bottle from Collection; reuse release for duplicates. Use scan from paired phone to identify existing catalog entry; unknown barcode requires manual confirmation. Edit remaining volume/status and record tastings. Wishlist converts to owned bottle. Flights select opened bottles and reveal after scoring. Infinity ledger tracks estimated blend under perfect mixing. Sets track slots. Filter collection and export CSV or print; full backup includes photos. Settings controls units, currency, theme and LAN access. No online metadata or automatic prices. See installation and backup guide.

## Bottle contents

Inventory entry is not available yet. Startup now upgrades the local database to schema 3 and keeps a [rollback snapshot](BACKUP_RESTORE.md) for existing databases. Bottle history retains previous prices and locations, including after archiving. Keep the data directory private.

The library tracks volume in whole milliliters. Opening a sealed 750 mL bottle leaves 750 mL. Pouring 30 mL leaves 720 mL. Pouring the last 720 mL marks the bottle finished. A zero or oversized pour is rejected without changing the bottle. To fix a recording mistake, correct the status and remaining amount together.
