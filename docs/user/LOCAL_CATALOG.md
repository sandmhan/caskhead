# Search a local spirits catalog

This optional feature adds **Browse local catalog** to the redesigned owner's **Add bottle**, **Wishlist → Add wish by name** and **Wishlist → Convert to bottle** forms. Search does not contact a provider, even for an unknown barcode. Manual entry needs no file, Python, account or additional server. The paired phone and legacy renderer are unchanged.

## Try the sample

From a clean source checkout with a current build on your PATH, use the fictional example and a disposable data directory outside the checkout:

```sh
cellar=$(mktemp -d)
CASKHEAD_CATALOG="$PWD/tests/owner/synthetic-catalog.json" \
  caskhead serve --owner --port 0 --data-dir "$cellar"
```

Sign in locally as described in [Installation](INSTALLATION.md). Open **Add bottle → Browse local catalog**. Enter `00000000000116` or `amber 7` and press **Search catalog**. Choose **Review match**. Check the source, package and batch against the label. Blank name, brand, type and capacity can be preselected. The suggested name may include the batch. For a non-template entry, **separately check** any verified age, ABV, batch, release year, mash bill or cask you want to copy. The example offers 8 years, 4500 basis points (45% ABV), batch 7 and release year 2024. Existing values stay unless you choose to replace them.

Choose **Use selected details**. Check the editable draft, including the 750 mL capacity. Leave unknown values blank; zero age or ABV means a known zero. Nothing is saved until **Review → Save bottle**. You can edit, go back or discard instead. These fields belong to the new release. **Add another purchase** uses an existing release without changing it.

In **Wishlist → Add wish by name**, search again. You can copy the name and optionally include catalog details and source credit in notes. Enter your own target price. Notes are text, not a live reference. Never substitute a supplier for a distillery, a vintage for a release year or a retail quote for a purchase price.

In **Wishlist → Convert to bottle**, the catalog can supply **only the capacity**. Choose **Browse local catalog**, search for the package and choose **Review match**. Check the size against your bottle. Select the capacity checkbox yourself, then **Use selected details**. Templates and results without a package size cannot supply one. If you change the draft capacity while comparing, review it again before replacing it. You can always enter the size manually.

The wish name or linked release stays the same. Enter your actual purchase terms, check the wish and capacity under **Review**, then choose **Confirm conversion** to record the bottle. Copying the size alone does not convert the wish.

## Filter the local catalog

In any of the three forms, open **Catalog filters**. Enter **Release year** (1000–9999, not the vintage), **Package size (mL)** (1–100000), or both. Use digits `0`–`9` only, without signs or leading zeros. Leave either field blank to ignore it. For the sample, try `2024` and `750`.

Choose **Search catalog** to apply the filters to the whole catalog, even with a blank search or an exact barcode. Each result must match the search and every year or size you entered. A missing year or size rules out an entry only when you filter on that field. Even a single result is not proof of identity. Check the label and use **Review match** or enter the details manually.

Pages show the applied filters. After editing, search again. **Clear filters** removes both filters and searches from page 1 using the current text. Reopening the catalog starts an unfiltered browse. Filtering by source is available only in the [offline report](CATALOG_DISCOVERY.md).

## Explore other names

In any catalog search, **Possible shelf match** means a similar name on a nonarchived bottle, including finished bottles. **Possible wish match** checks unconverted wishes, including wishes by name. A similar name with a different recorded batch or release year gets a separate warning. Multiple results can be flagged. These hints are not identity checks: spelling, punctuation, missing fields and repeated names can all mislead. Compare the actual label before saving.

**Explore other names on this page** temporarily hides those three kinds of flags and templates. **Show all on this page**, a new search or a page change restores the page of results for the applied search and filters. Neither view establishes that you lack an edition. Search again after changing your collection; the comparison is not live.

If the comparison is unavailable, ordinary search and manual entry still work. The comparison checks up to 500 bottle and wish records combined, counting archived and fulfilled records toward the limit. Above the limit or on a read failure the app skips the comparison rather than guessing from a sample. It does not inspect private notes, tasting scores or history.

## Use your own snapshot

Use a trusted, permission-cleared `spirits-registry/v1` snapshot and keep its license, credit, version and change record. No commercial catalog ships with this example. Check the expected SHA-256 from an independent trusted channel. Do not use a URL, symlink, device, data directory, whole collection export or database as the catalog. Use a regular file, preferably read-only and outside your source and data directories. The process reads the file once; restart after updates. A failed lookup does not prevent manual entry.

- **Native or Nix:** replace the sample path above with the absolute path of the verified file. For Nix replace `caskhead` with `nix run . --` from a separate clean checkout. Never run a flake from a folder containing personal files, backups or container data.
- **Linux Docker Compose or rootless Podman:** from the trusted source directory, stop any running container and choose **one** command below. The launcher accepts an absolute host file path outside `./data` (no hard links, colon or control characters) and adds a single read-only bind at `/catalog.json`. It does not copy the snapshot into the image or collection volume. Docker uses `compose.catalog.yaml` alongside `compose.yaml`. Neither launcher relabels the external file. On systems with mandatory access controls use an approved readable file location; do not disable protections. Inspect the file and its parent directories first and keep them stable while starting. Do not select a second bind mount of a file in `./data`: path and link-count checks cannot detect all mount aliases. Do not supply credentials or personal backups as catalogs.

```sh
CASKHEAD_CATALOG="$PWD/tests/owner/synthetic-catalog.json" bash bootstrap-docker.sh
# OR
CASKHEAD_CATALOG="$PWD/tests/owner/synthetic-catalog.json" bash bootstrap-podman.sh
```

The example sets the variable only for one invocation. Repeat it whenever starting with a catalog. Use `--no-build` only with a matching catalog-capable image. Follow [container instructions](CONTAINERS.md) for sign-in and stopping. For Mac Docker Desktop and Podman Machine leave the variable unset: mapping host files into their VMs is not supported by this option.

Rollback: stop the app, point the setting back to the prior verified regular file or unset it, and restart. Recreate a container if its bind mount changes; preserve the collection volume. Previously saved text stays as you entered it. A catalog update neither edits nor restores your collection; maintain [backups](BACKUP_RESTORE.md) separately.

## What a match means

A GTIN identifies a package candidate, not necessarily an edition. Compare all matches with the label; templates are not verified releases. Search is paginated and blank search browses. An empty result does not establish rarity. The catalog cannot verify claims. Templates do not offer the six edition fields for copying. Distillery and GTIN remain reference information: adding a bottle this way creates no distillery link, listing or barcode mapping and imports no photos. For local similarity reports and selected wish exports, see [Offline catalog discovery](CATALOG_DISCOVERY.md).
