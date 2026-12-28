# Open the redesigned collection

Use a fresh checkout of this revision in a private folder and fictional bottles. Pick **one** launch path. The collection, overview, tools and transfers use the new interface by default. Some actions still open a separate form. The owner sign-in and loopback restrictions have not changed. Do not start two writers on the same collection.

## Nix

From the source folder with flakes enabled, start a browser session on a free loopback port:

```sh
umask 077
cellar=$(mktemp -d)
printf 'Practice collection: %s\n' "$cellar"
nix run . -- serve --owner --port 0 --data-dir "$cellar"
```

Open `/owner/login` on the printed `http://127.0.0.1:PORT` and choose the corresponding private `owner-PORT-*.txt` in that directory. Keep the path to reopen this practice collection. Stop with Ctrl+C. On a graphical Linux desktop you can instead use `nix run .#desktop -- --data-dir "$cellar"` or `nix run .#demo` for a separate synthetic collection. A plain `serve` without `--owner` does not expose the owner interface.

## Docker Compose or rootless Podman

In a fresh source folder run **one** of the following. Build the new image first; a cached image from an older checkout will not gain the new UI by restarting.

```sh
bash bootstrap-docker.sh
# OR
bash bootstrap-podman.sh
```

Follow the [engine-specific prerequisites, stop and reopen instructions](CONTAINERS.md). Use `DOCKER_CONTEXT=desktop-linux` with Docker Desktop on Mac. Open [owner sign-in](http://127.0.0.1:8080/owner/login) and choose the newest `data/owner-8080-*.txt` within five minutes. Never share that file. Keep `./data` private. This is a source preview, not a prebuilt release or certification of a Mac installation.

## Temporary fallback

Check the outcome of any pending save before retrying. Finish or discard edits, back up the collection, then stop the app and wait for it to exit. Restart **the same build on the same directory** with `CASKHEAD_UI=legacy`. For example, use just the line matching your original launch:

```sh
CASKHEAD_UI=legacy nix run . -- serve --owner --port 0 --data-dir "$cellar"
CASKHEAD_UI=legacy bash bootstrap-docker.sh --no-build
CASKHEAD_UI=legacy bash bootstrap-podman.sh --no-build
```

Sign in again and check the same purchases. To return, stop and restart without the variable (unset it if exported). This changes the renderer, not the database. It does not undo edits, restore a backup or downgrade storage. Never use a URL parameter to try to select a renderer.

For contributors, normal Cargo builds use Node.js 24 at build time to verify and embed local assets. Nix and the container builders supply it; no running Node service or npm install is needed. `cargo build --locked --no-default-features` retains a Rust-only legacy build. The old `candidate` setting is no longer necessary. Removing the fallback is a separate future decision after parity, accessibility, platform and recovery checks.
