# Open the redesigned collection

Use a fresh checkout of this revision in a private folder and fictional bottles. Pick **one** launch path. The collection, overview, tools and transfers use the new interface by default. Some actions still open a separate form. The owner sign-in and loopback restrictions have not changed. Do not start two writers on the same collection.

For optional offline search in Add bottle and Add wish by name, or to copy a verified package size in Convert to bottle, see [Search a local spirits catalog](LOCAL_CATALOG.md).

## Nix

Use [a clean source folder](INSTALLATION.md#nix) with flakes enabled. Do not use the folder containing your container’s `data/` or a backup: Nix can copy the whole folder into its world-readable store. Start a browser session on a free loopback port:

```sh
cellar=$(mktemp -d "$HOME/caskhead-practice.XXXXXXXX") &&
  printf 'Private practice folder: %s\n' "$cellar" &&
  nix run . -- serve --owner --port 0 --data-dir "$cellar"
```

Open the printed `http://127.0.0.1:PORT/owner/login` in a trusted local browser profile. Use **Choose your sign-in file** to select the corresponding `owner-PORT-*.txt` in that directory, then **Sign in** within five minutes. Keep the directory path, not the code. Stop with Ctrl+C and repeat only the `nix run` line to reopen the same collection; the port and sign-in file can change. A plain `serve` without `--owner` does not expose the collection.

In a graphical Linux session you can instead run `nix run .#desktop -- --data-dir "$cellar"` for a private window with no sign-in. Close it before switching launch modes. `nix run .#demo` takes no arguments and opens [a separate synthetic collection](INSTALLATION.md#try-the-synthetic-demo), not the one in `$cellar`.

## Docker Compose or rootless Podman

In a fresh source folder run **one** of the following. Build the new image first; a cached image from an older checkout will not gain the new UI by restarting.

```sh
bash bootstrap-docker.sh
# OR
bash bootstrap-podman.sh
```

Follow the [engine-specific prerequisites, stop and reopen instructions](CONTAINERS.md). On Mac, select the Desktop context for Docker or the local rootless machine for Podman as documented there. Open [owner sign-in](http://127.0.0.1:8080/owner/login), choose the newest `data/owner-8080-*.txt` and choose **Sign in** within five minutes. Never share that file. Keep `./data` private. This is a source preview, not a prebuilt release or certification of a Mac installation.

## Open from an app icon

For [browser installation](INSTALLATION.md#install-the-browser-app), use a fixed port instead of `--port 0`. Start the same server before opening **Caskhead**. Its launch address is `/owner/login`, never a one-time code. If another service has taken that port, do not give it your sign-in file. The private desktop window uses a separate launch path.

## Navigate the owner interface

| To… | In the redesigned interface |
|---|---|
| Find a purchase | In **Collection**, use **Search name or brand** and **Apply**. Expand **Filters & sort** for additional filters including **Bottle ID** and **Include archived**. Choose **Clear** to reset. Switch among **Shelf**, **Cards** and **Table**. Select the bottle's name to open its details. |
| Record a purchase or tasting | Choose **Add bottle**, enter the name and capacity, then choose **Review → Save bottle**. From an active bottle's details, choose **Add tasting → Review → Save tasting** after filling in the draft. Use **History** to check the saved note. Open **Wishlist** from **Collection**. |
| Read trends or manage collector records | Use **Overview** for cellar-wide totals and **Collector tools** for blind flights, infinity bottles and collectible sets. These views do not use the collection filters. |
| Move data or make a backup | In **Transfers**, use **Preview CSV** for import or **Backup settings** for the full ZIP. For a filtered export, apply filters in **Collection**, then expand **Export all matches · CSV**. Verify and restore ZIPs with the CLI, not the owner UI. The [Mac private window](INSTALLATION.md#macos-desktop-preview) does not support file selection or downloads. |
| Change settings or sign out | In **Collection**, open **Window settings** in the native app or **Owner settings** in the browser. The same destination is labeled **Settings**, **Desktop settings** or **Owner session** on other pages. Only the browser has **Sign out**; close the native window to quit. |

Some actions still open original forms. If the new collection page does not load, use **Open original collection** in its footer. **Overview** has **Open original dashboard**. These links open the original view for that task; they do not change the default renderer. Older walkthroughs may use the original labels.

## Temporary fallback

[Check the outcome of any pending save](TROUBLESHOOTING.md#a-change-or-export-has-an-uncertain-result) before retrying. Finish or discard the draft, back up the collection, then [stop the container](CONTAINERS.md#stop-and-reopen), close the native window or stop `serve` with Ctrl+C. Wait for exit. Restart **the same build on the same directory** with `CASKHEAD_UI=legacy`. Use just the line matching your original launch:

```sh
CASKHEAD_UI=legacy nix run .#desktop -- --data-dir "$cellar"
CASKHEAD_UI=legacy nix run . -- serve --owner --port 0 --data-dir "$cellar"
CASKHEAD_UI=legacy bash bootstrap-docker.sh --no-build
CASKHEAD_UI=legacy bash bootstrap-podman.sh --no-build
```

Set `$cellar` to the same private absolute data path for either Nix example. If using a built or installed desktop launcher, prefix the same command with `CASKHEAD_UI=legacy` instead. Keep the Docker context; on a named Mac Podman Machine, insert `--machine NAME` before `--no-build`. Browser users sign in with the new file; native windows still open directly. Check the same purchases. To return, stop and restart without the variable (unset it if exported). This changes the renderer, not the database. It does not undo edits, restore a backup or downgrade storage. Never use a URL parameter to try to select a renderer.

For contributors, normal Cargo builds use Node.js 24 at build time to verify and embed local assets. Nix and the container builders supply it; no running Node service or npm install is needed. `cargo build --locked --no-default-features` retains a Rust-only legacy build. The old `candidate` setting is no longer necessary. Removing the fallback is a separate future decision after parity, accessibility, platform and recovery checks.
