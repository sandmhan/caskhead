# Start here: your first Caskhead cellar

Add a fictional bottle, record a tasting and check that both survive a restart. Choose **one** route to the same [Collection screen](docs/user/OWNER_UI.md#navigate-the-owner-interface). Don’t run two copies against the same data directory.

| Where to run | Start here |
| --- | --- |
| Docker Compose or rootless Podman | [Build the container](#open-in-your-browser-with-docker-or-podman) and sign in. No Nix required. |
| Nix and a browser | [Start with `serve --owner`](docs/user/OWNER_UI.md#nix), sign in, then go to [step 3](#3-add-find-and-update-a-bottle). |
| Nix and a graphical Linux desktop | Follow steps 1 and 2 below. The private window opens without sign-in. Or [explore a populated demo](#try-the-demo). |

Use a trusted computer and a private, non-synced folder. Mac paths are [synthetic-data previews](docs/user/INSTALLATION.md#macos-desktop-preview). Phone pairing is not needed.

## Open in your browser with Docker or Podman

[Download the source ZIP](https://github.com/sandmhan/caskhead/archive/refs/heads/develop.zip) and extract it under Home. In a terminal, enter the folder containing `compose.yaml`. Use your own account. Keep port 8080 free. The first build needs internet access. On native Linux, [check your local engine](docs/user/CONTAINERS.md#native-linux-quick-start) and use one command below. On a Mac, follow the [Docker Desktop or Podman Machine setup](docs/user/CONTAINERS.md#macbook-quick-start--docker-desktop-first) instead of the Linux commands.

- **Linux with Docker Engine 28+, Compose and Buildx:** run `bash bootstrap-docker.sh`.
- **Linux with rootless Podman:** run `bash bootstrap-podman.sh`. You don’t need Docker or a Compose provider.

These commands build from source. Use `--no-build` only to reuse a matching local image, including a [verified CI archive](docs/user/CONTAINERS.md) loaded for your engine. You can [try a fictional local catalog on Linux](docs/user/CONTAINERS.md#try-a-local-catalog-on-linux) when reopening; manual entry needs no catalog.

After `ok`, open [Owner sign-in](http://127.0.0.1:8080/owner/login). Under **Choose your sign-in file**, select the newest `owner-8080-*.txt` in the extracted folder’s `data` directory, then **Sign in** within five minutes. Never share that file. Keep `data` even after you stop the container: it holds the collection. Go to [step 3](#3-add-find-and-update-a-bottle).

## 1. Get Nix and the source

**Use a clean extraction for Nix.** If you tried a container first, leave its `data/` alone and extract a second copy elsewhere. Nix can copy a local source folder into the world-readable Nix store, even when you select a different `--data-dir`.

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

1. In **Collection**, choose **Add bottle**. Enter `Winter Rye` for **Name** and `750` for **Capacity · mL**. Choose **Review** → **Save bottle** once. Check the saved details and choose **Return to collection**.
2. Enter `Winter` in **Search name or brand** and choose **Apply**. Select **Winter Rye**. Under **This purchase**, choose **Correct contents**. Set **Status** to `opened` and **Remaining · mL** to `375`. Choose **Review** → **Confirm save**. Check the saved volume, then **Return to collection**.
3. Select **Winter Rye** again. Choose **Add tasting**, enter a complete date and type `Orange peel` in **Notes**. Choose **Review**, check the date and choose **Save tasting** once. Check the saved note in **Tasting history**. To find it again, open the bottle and choose **History**.

**Check:** the result shows one opened `Winter Rye` at 375 of 750 mL, and its tasting history shows your note. If a save is unconfirmed, don’t submit it again; [check the collection by Bottle ID](docs/user/USER_GUIDE.md#find-an-exact-bottle-id) or follow the [tasting recovery steps](docs/user/USER_GUIDE.md#if-a-tasting-save-is-not-confirmed).

## 4. Close, reopen and check persistence

**Browser:** choose **Owner settings → Sign out** and close the tabs. That does not stop the app. Wait for your stop command to finish before reopening. Use the same folder and engine. On a Mac, keep the same [context or machine options](docs/user/CONTAINERS.md#stop-and-reopen).

| Route | Stop | Reopen |
| --- | --- | --- |
| Docker | `docker compose -f compose.yaml down` | `bash bootstrap-docker.sh --no-build` |
| Podman | `bash bootstrap-podman.sh --stop` | `bash bootstrap-podman.sh --no-build` |
| Nix browser | Ctrl+C in the server terminal | Repeat the `nix run` line with the **same** `$cellar` directory. |

Sign in with the new file on the current port. Search for `Winter` again and verify 375 mL and the `Orange peel` note. Continue to step 5.

**Nix desktop:** close the window and choose **Close** in the confirmation dialog. Wait for the terminal prompt to return. In the same terminal, run:

```sh
"$CELLAR_HOME/desktop/bin/caskhead-desktop" --data-dir "$CELLAR_HOME/collection"
```

In a new terminal, set `CELLAR_HOME` to the absolute practice folder printed earlier; don’t make a new one. Keep the `desktop` build link for offline relaunch. **Check:** the same bottle, volume and tasting survive a restart. The search filter resets; apply it again if needed.

## 5. Verify a backup and open a separate restored copy

**Browser:** choose **Transfers → Backup settings**. Under **Full backup**, confirm **I will keep this backup private** and choose **Download full backup**. Keep the unencrypted ZIP outside the collection folder. Follow [container verification and recovery](docs/user/CONTAINERS.md#back-up-verify-and-recover) or [native CLI backup verification](docs/user/BACKUP_RESTORE.md#verify-a-backup) for the Nix browser. Restore to a new directory, not over your original. The commands below use only the setup from step 2.

**Nix desktop:** close Caskhead and return to the source folder with `CELLAR_HOME` still set. The first command links the same Linux CLI variant used by the desktop (`ocr` is the package name; no label-reader setup is needed). Keep the ZIP private: it is **not encrypted**. The ZIP and restored directory must not already exist; on a repeat exercise use new names. The chain stops if a step fails.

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

Use a clean source folder without container data, private files or backups, as in [step 1](#1-get-nix-and-the-source). Run this in a graphical Linux session:

```sh
nix --extra-experimental-features 'nix-command flakes' run .#demo
```

Each invocation generates a fresh temporary copy with 14 fictional bottles, illustrations, tastings and wishes, and prints its path as **Synthetic demo directory**. It never opens your private collection. Search for `Starlit Rye`: you should see two purchases, one opened and one sealed. Open each by name and compare the **Bottle ID** endings `…0000c9` and `…0000ca`. Choose **Copy Bottle ID** for [an exact search](docs/user/USER_GUIDE.md#find-an-exact-bottle-id). Use **This purchase** → **Bottle photo** to see their distinct illustrations. To keep playing with the same copy, close the window and run `nix --extra-experimental-features 'nix-command flakes' run .#desktop -- --data-dir '/path/to/printed-demo-directory/collection'` with the actual demo path. To reset, repeat the `nix run` command for `.#demo`. When done, you can remove just that temporary demo directory after closing its window. [More things to try in the demo](docs/user/DEMO.md#what-to-try).

## Next steps and troubleshooting

- **`nix` not found or flakes disabled?** Open a new terminal after installing Nix and check `nix --version`. Copy the full command including the two experimental features. On NixOS, use the existing Nix installation.
- **`flake.nix` not found?** Check that the terminal is in the extracted source folder. **Build failed?** Check the internet connection, free disk space and the first Nix error. Don’t bypass sandboxing or run Caskhead as root.
- **Empty collection after reopening?** Check the exact `--data-dir` and choose **Clear** in Collection. Don’t move or delete database files. **Window won’t open, or backup or restore failed?** Keep your original files and see [Troubleshooting](docs/user/TROUBLESHOOTING.md) or the [backup guide](docs/user/BACKUP_RESTORE.md).
- For day-to-day use, [choose an installation method](docs/user/INSTALLATION.md). To run once without a build link or profile installation, use `nix --extra-experimental-features 'nix-command flakes' run .#desktop -- --data-dir "$CELLAR_HOME/collection"` from the source folder with `CELLAR_HOME` set as above.
- For more tasks, see the [User guide](docs/user/USER_GUIDE.md); for terminal syntax and exit behavior, see the [CLI reference](docs/user/CLI_REFERENCE.md).
