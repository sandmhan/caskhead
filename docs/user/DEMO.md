# Try the synthetic Alpha cellar

The demo has 14 bottles across 13 fictional releases: 7 sealed, 6 opened and 1 finished. It includes eight sizes from 50 to 1,000 mL, multiple locations, prices in USD, GBP, CAD and JPY, a gift with a zero price and one bottle with an unknown price. There are 8 tasting notes with flavor tags (one unrated) and 4 wishlist entries. Every physical bottle has its own original illustrated PNG, including distinct opened and sealed Starlit Rye bottles. All records and artwork are synthetic; there are no real collection data, third-party images, barcodes, saved flights, blends or sets. The procedures below open a separate native Linux collection. For launching the redesigned owner workspace with Docker Compose, rootless Podman or Nix, see [owner launch and sign-in](OWNER_UI.md). Do not restore a demo into your real collection.

<a id="start-from-a-linux-checkout"></a>

## Open a fresh demo on Linux

**From a [clean source folder](INSTALLATION.md#nix) with no private data or backups**, use the [one-command demo](../../START_HERE.md#try-the-demo). It builds the desktop, generates a new synthetic ZIP and opens a private temporary copy. For a copy with a directory you choose, or if you don't have the source, follow the longer procedure below.

Use a graphical Linux session and [Nix with flakes enabled](INSTALLATION.md#linux-desktop). Nix supplies the source, CLI and Python with SQLite; you don't need Git, a system Python or a profile install. Run while online for the first setup. If you already have a demo ZIP, skip generation and [open that ZIP](#open-a-demo-zip-in-a-separate-desktop-collection).

```sh
umask 077
DEMO_RUN=$(mktemp -d "${TMPDIR:-/tmp}/caskhead-demo.XXXXXXXX") &&
  printf 'Demo folder: %s\n' "$DEMO_RUN" &&
  nix flake prefetch --out-link "$DEMO_RUN/source" github:sandmhan/caskhead/develop &&
  (
    cd "$DEMO_RUN/source" &&
      nix build --no-update-lock-file --out-link "$DEMO_RUN/app" .#default &&
      CLI="$DEMO_RUN/app/bin/caskhead" &&
      nix shell --inputs-from . nixpkgs#python3 --command \
        python3 -B fixtures/demo/generate.py "$CLI" "$DEMO_RUN/demo.zip" &&
      "$CLI" restore "$DEMO_RUN/demo.zip" --to-new "$DEMO_RUN/collection" --yes &&
      "$CLI" desktop --data-dir "$DEMO_RUN/collection"
  )
```

From an existing checkout root, you can use its revision instead: replace the `nix flake prefetch` line with `ln -s "$PWD" "$DEMO_RUN/source" &&`. To reopen the same demo, use `"$DEMO_RUN/app/bin/caskhead" desktop --data-dir "$DEMO_RUN/collection"` in the same terminal. A fresh run creates a separate demo. After closing Caskhead, you can discard the printed temporary folder; this does not remove the Nix store or touch another collection.

## Open a demo ZIP in a separate desktop collection

Use the packaged Linux Alpha CLI with its native desktop helper installed. Substitute the absolute paths below. You do not need to start a separate server, sign in or enable phone pairing. Run from a graphical desktop session.

```sh
CLI=/absolute/path/to/caskhead
DEMO_ZIP=/absolute/path/to/demo.zip

umask 077
DEMO_RUN=$(mktemp -d "${TMPDIR:-/tmp}/caskhead-demo.XXXXXXXX") &&
  "$CLI" restore "$DEMO_ZIP" --preview &&
  "$CLI" restore "$DEMO_ZIP" --to-new "$DEMO_RUN/collection" --yes &&
  "$CLI" desktop --data-dir "$DEMO_RUN/collection"
```

Keep this explicit `--data-dir`; never use your real cellar or `restore --replace` for the demo. Restore creates `collection`; do not create it first. The app edits only this copy, not the ZIP. Run the block again for a clean demo, or reopen with the same `--data-dir` to keep your edits. Close the window before discarding the temporary demo directory.

### What to try

1. Enter `foxglint` in **Search name or brand** and choose **Apply**: three bottles match by brand. Search `Starlit Rye` for two purchases of one release. In **Cards** or **Table**, compare their locations and volumes. The opened bottle in Tasting Shelf has 420/750 mL; the sealed one in Reserve Cabinet has 750/750 mL and a different price.
2. Select each **Starlit Rye** by name, check its location and full Bottle ID, then choose **This purchase** → **Bottle photo**. The opened bottle has a gold-on-navy label and lower fill; the sealed bottle has a mint-on-teal label and full fill. Choose **Cancel** to close the photo without edits and **Back to results** to check the other purchase. Search `NoSuchDemoBottle` for an empty result, then choose **Clear**. Try **Beacon Mini** or **Paper Crane Reserve** for different bottle shapes and labels.
3. On the opened **Starlit Rye**, choose **History** for two dated notes rated 8.6 and 8.2. Close the history, then open **Overview** for totals and recorded flavors regardless of collection filters. Back in **Collection**, choose **Wishlist** for four wishes.
4. Make a synthetic edit, close the window and reopen the same `--data-dir` to check that it persists. Restore the original ZIP to another fresh directory to see the unedited demo again.

To compare the **original collection**, choose **Open original collection** at the foot of the redesigned page. There, use **Apply filters** and **Clear filters**, **More actions** → **Bottle photo**, and **Tasting history** directly on the card. **Dashboard** and **View wishlist** are the original navigation labels.

## Generate or verify your own copy

From the checkout root, use the same packaged CLI and Nix-provided Python. No third-party Python packages are required. Set `CLI` to the absolute path of the built `caskhead` binary (for the fresh demo above: `CLI="$DEMO_RUN/app/bin/caskhead"`). Pick a new ZIP filename in an existing private local folder outside the checkout and any real collection. For example:

```sh
umask 077
DEMO_OUT=$(mktemp -d "${TMPDIR:-/tmp}/caskhead-demo-zip.XXXXXXXX") &&
  nix shell --inputs-from . nixpkgs#python3 --command \
    python3 -B fixtures/demo/generate.py "$CLI" "$DEMO_OUT/demo.zip" &&
  nix shell --inputs-from . nixpkgs#python3 --command \
    python3 -B fixtures/demo/test_demo.py "$CLI" --archive "$DEMO_OUT/demo.zip"
```

Use `$DEMO_OUT/demo.zip` as `DEMO_ZIP` above. The [generator](../../fixtures/demo/generate.py) initializes a private scratch collection using a short-lived loopback-only health listener and imports the fictional records through the CLI. Logical JSON lacks photos, so it seeds the checked-in [original PNGs](../../fixtures/demo/artwork/README.md) and photo rows directly into that stopped scratch collection only. The CLI writes and verifies the regular unencrypted [Caskhead backup](BACKUP_RESTORE.md) before the generator publishes it without replacing any file. No existing collection or default data directory is opened. Record IDs and contents are repeatable; ZIP bytes need not be identical across runs. Don't add generated ZIPs, snapshots or databases to version control.

Run the `test_demo.py` command without `--archive` to test generation, no-overwrite behavior and recovery in temporary storage. Both modes check a fresh restore via CLI list, search, stats, wishlist and logical export, and read back the exact PNG attached to each bottle. The automated check does not launch a graphical window; use **Bottle photo** as above to check native display. This is a Linux Alpha demo, not cross-platform qualification.
