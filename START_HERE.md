# Start here: your first Caskhead cellar

Source builds now open the [redesigned collection](docs/user/OWNER_UI.md). Some older labels and screenshots in this walkthrough refer to the temporary legacy view.

**Already use Docker or Podman?** Follow [Start a browser cellar from the ZIP](docs/user/CONTAINERS.md) instead. You can skip Nix and use your local browser for the collection, tasting journal and backups.

This walkthrough is for the **Linux desktop Alpha** in a trusted graphical session. Use a fictional bottle for the whole exercise. Caskhead opens in its own window: no account, separate server, or phone pairing is needed. [macOS 14+ is a synthetic-data preview only](docs/user/INSTALLATION.md#macos-desktop-preview), not an alternative for a real collection.

## 1. Get Nix and the source

1. If you don’t have Nix, follow the [official Nix download and installation instructions](https://nixos.org/download/#nix-install-linux). You’re installing the **Nix package manager**, not replacing your Linux distribution with NixOS. Open a new terminal after installation and run `nix --version`. Run the Caskhead commands as your normal user, not with `sudo`.
2. [Download the Caskhead `develop` source ZIP](https://github.com/sandmhan/caskhead/archive/refs/heads/develop.zip) and extract it into your home folder using your file manager. Keep this copy for reproducible relaunches; the development branch can move. No Git, Rust, Cargo, Python, or Docker installation is needed. If you already have a checkout, use that folder instead.
3. In the terminal, enter the extracted folder. If you extracted it elsewhere, use that path instead. `ls` should show `flake.nix` and `flake.lock`.

   ```sh
   cd "$HOME/caskhead-develop"
   ls flake.nix flake.lock
   ```

The commands below enable the Nix CLI and flakes with `--extra-experimental-features 'nix-command flakes'`; no permanent Nix configuration change is needed. The first run or build needs internet access and can take a while. Nix supplies the build and runtime dependencies. It does not enable optional label OCR or require an OCR engine.

## 2. Open a new private collection

From the source folder, run this block **once**. It creates a private practice folder outside the source tree, builds the desktop, and opens a new collection. Keep the terminal open for the rest of the exercise. Save the path it prints so you can use it in a new terminal later.

```sh
CELLAR_HOME=$(mktemp -d "$HOME/caskhead-first-run.XXXXXXXX") &&
  printf 'Your private practice folder: %s\n' "$CELLAR_HOME" &&
  nix --extra-experimental-features 'nix-command flakes' build .#desktop \
    --out-link "$CELLAR_HOME/desktop" &&
  "$CELLAR_HOME/desktop/bin/caskhead-desktop" --data-dir "$CELLAR_HOME/collection"
```

**Check:** the Caskhead window opens to an empty **Collection**, with no browser or sign-in prompt. For a populated fictional cellar instead, see [Try the demo](#try-the-demo) below. Do not use the demo for personal records.

## 3. Add, find and update a bottle

1. Choose **Add bottle**. Enter `Winter Rye` and capacity `750` mL. Choose **Review bottle**, then **Save bottle**. Wait for **Bottle saved**, then return to **Collection**.
2. Enter `Winter` in **Search name or brand** and choose **Apply filters**. On its card, open **More actions** → **Edit contents**. Set status to **Opened** and remaining volume to `375` mL. Choose **Review changes** → **Save changes**.
3. Back in **Collection**, choose **Add tasting** on that card. Enter a complete **Tasting date** in the order shown on your screen (use Tab between month, day and year in a segmented field). Type `Orange peel` in **Notes** and choose **Review tasting**. Check the year, month and day on the review card. Choose **Edit tasting** if needed, then review again and choose **Save tasting**. After confirmation, return to the card and open **Tasting history**.

**Check:** the result shows one opened `Winter Rye` at 375 of 750 mL, and its tasting history shows your note. If a save is unconfirmed, don’t submit it again; [check the collection by Bottle ID](docs/user/USER_GUIDE.md#find-an-exact-bottle-id) or follow the [tasting recovery steps](docs/user/USER_GUIDE.md#if-a-tasting-save-is-not-confirmed).

## 4. Close, reopen and check persistence

Close the window and choose **Close** in the confirmation dialog. Wait for the terminal prompt to return. In the same terminal, run:

```sh
"$CELLAR_HOME/desktop/bin/caskhead-desktop" --data-dir "$CELLAR_HOME/collection"
```

In a new terminal, set `CELLAR_HOME` to the absolute practice folder printed earlier; don’t make a new one. Keep the `desktop` build link for offline relaunch. **Check:** the same bottle, volume and tasting survive a restart. The search filter resets; apply it again if needed.

## 5. Verify a backup and open a separate restored copy

Close Caskhead and return to the source folder with `CELLAR_HOME` still set. The first command links the same Linux CLI variant used by the desktop (`ocr` is the package name; no label-reader setup is needed). Keep the ZIP private: it is **not encrypted**. The ZIP and restored directory must not already exist; on a repeat exercise use new names. The chain stops if a step fails.

```sh
nix --extra-experimental-features 'nix-command flakes' build .#ocr \
  --out-link "$CELLAR_HOME/cli" &&
  "$CELLAR_HOME/cli/bin/caskhead" backup --data-dir "$CELLAR_HOME/collection" \
    --output "$CELLAR_HOME/practice.zip" &&
  "$CELLAR_HOME/cli/bin/caskhead" restore "$CELLAR_HOME/practice.zip" --preview &&
  "$CELLAR_HOME/cli/bin/caskhead" restore "$CELLAR_HOME/practice.zip" \
    --to-new "$CELLAR_HOME/recovered" --yes &&
  "$CELLAR_HOME/desktop/bin/caskhead-desktop" --data-dir "$CELLAR_HOME/recovered"
```

**Check:** preview reports **Backup verified**. The recovered window shows the same bottle, volume and tasting. To check isolation, change the recovered bottle’s volume, close the window, then reopen `"$CELLAR_HOME/collection"` with the command in step 4. The original should still show 375 mL. The ZIP and original collection were not replaced. See [GUI backup and recovery details](docs/user/BACKUP_RESTORE.md), including how to keep verified backups on separate protected storage.

## Try the demo

From the source folder, run this in a graphical Linux session:

```sh
nix --extra-experimental-features 'nix-command flakes' run .#demo
```

Each invocation generates a fresh temporary copy with 14 fictional bottles, illustrations, tastings and wishes, and prints its path as **Synthetic demo directory**. It never opens your private collection. Search for `Starlit Rye`: you should see two purchases, one opened and one sealed. Compare the **Bottle ID** endings `…0000c9` and `…0000ca`. Expand each and choose **Copy full Bottle ID** to get the 32 digits for [an exact search](docs/user/USER_GUIDE.md#find-an-exact-bottle-id). Use **More actions** → **Bottle photo** to see their distinct illustrations. To keep playing with the same copy, close the window and run `nix --extra-experimental-features 'nix-command flakes' run .#desktop -- --data-dir '/path/to/printed-demo-directory/collection'` with the actual demo path. To reset, repeat the `nix run` command for `.#demo`. When done, you can remove just that temporary demo directory after closing its window. [More things to try in the demo](docs/user/DEMO.md#what-to-try).

## Next steps and troubleshooting

- **`nix` not found or flakes disabled?** Open a new terminal after installing Nix and check `nix --version`. Copy the full command including the two experimental features. On NixOS, use the existing Nix installation.
- **`flake.nix` not found?** Check that the terminal is in the extracted source folder. **Build failed?** Check the internet connection, free disk space and the first Nix error. Don’t bypass sandboxing or run Caskhead as root.
- **Empty collection after reopening?** Check the exact `--data-dir` and choose **Clear filters**. Don’t move or delete database files. **Window won’t open, or backup or restore failed?** Keep your original files and see [Troubleshooting](docs/user/TROUBLESHOOTING.md) or the [backup guide](docs/user/BACKUP_RESTORE.md).
- For day-to-day use, [choose an installation method](docs/user/INSTALLATION.md). To run once without a build link or profile installation, use `nix --extra-experimental-features 'nix-command flakes' run .#desktop -- --data-dir "$CELLAR_HOME/collection"` from the source folder with `CELLAR_HOME` set as above.
- For more tasks, see the [User guide](docs/user/USER_GUIDE.md); for terminal syntax and exit behavior, see the [CLI reference](docs/user/CLI_REFERENCE.md).
