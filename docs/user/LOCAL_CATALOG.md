# Search a local spirits catalog

This optional feature adds **Browse local catalog** to the redesigned owner's **Add bottle** and **Wishlist → Add wish by name** forms. Search does not contact a provider, even for an unknown barcode. Manual entry needs no file, Python, account or additional server. The paired phone and legacy renderer are unchanged.

## Try the sample

From a clean source checkout with a current build on your PATH, use the fictional example and a disposable data directory outside the checkout:

```sh
cellar=$(mktemp -d)
CASKHEAD_CATALOG="$PWD/tests/owner/synthetic-catalog.json" \
  caskhead serve --owner --port 0 --data-dir "$cellar"
```

Sign in locally as described in [Installation](INSTALLATION.md). Open **Add bottle → Browse local catalog**. Enter `00000000000116` or `amber 7` and press **Search catalog**. Check the source, package and batch, then **Review match → Use selected details**. Check the editable name, brand, type and 750 mL capacity. Nothing has been purchased or saved. Edit or discard the draft, or review and save it in the normal way.

In **Wishlist → Add wish by name**, search again. You can copy the name and optionally include catalog details and source credit in notes. Enter your own target price. Notes are text, not a live reference. On conversion check all purchase and edition details. Never substitute a supplier for a distillery, a vintage for a release year or a retail quote for a purchase price.

## Use your own snapshot

Use a trusted, permission-cleared `spirits-registry/v1` snapshot and keep its license, credit, version and change record. No commercial catalog ships with this example. Check the expected SHA-256 from an independent trusted channel. Do not use a URL, symlink, device, data directory, whole collection export or database as the catalog. Use a regular file, preferably read-only and outside your source and data directories. The process reads the file once; restart after updates. A failed lookup does not prevent manual entry.

- **Native or Nix:** replace the sample path above with the absolute path of the verified file. For Nix replace `caskhead` with `nix run . --` from a separate clean checkout. Never run a flake from a folder containing personal files, backups or container data.
- **Containers:** the variable must refer to a path **in the container**. The default launchers do not add a mount. For a custom Docker Compose service, add a read-only file bind and the variable to the existing service, retaining its original volume, port and security restrictions. For rootless Podman, add `--volume "$catalog:/catalog.json:ro" --env CASKHEAD_CATALOG=/catalog.json` before the image argument of your existing container invocation, with `catalog` an absolute path readable by that service. Do not mount the parent directory or relax permissions on private data. These are custom configurations, not tested launcher options.

```yaml
# Merge into the existing service; retain all existing settings and volumes.
environment:
  CASKHEAD_CATALOG: /catalog.json
volumes:
  - /absolute/path/to/verified.json:/catalog.json:ro
```

Rollback: stop the app, point the setting back to the prior verified regular file or unset it, and restart. Recreate a container if its bind mount changes; preserve the collection volume. Previously saved text stays as you entered it. A catalog update neither edits nor restores your collection; maintain [backups](BACKUP_RESTORE.md) separately.

## What a match means

A GTIN identifies a package candidate, not necessarily an edition. Compare all matches with the label; templates are not verified releases. Search is paginated and blank search browses. An empty result does not establish rarity. The application does not import photographs, verify claims, create barcode mappings, or automatically save rich release fields. Record other facts separately after checking the bottle. For local similarity reports and selected wish exports, see [Offline catalog discovery](CATALOG_DISCOVERY.md).
