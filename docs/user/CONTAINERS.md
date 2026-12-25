# Start a browser cellar from the ZIP

Use **one** local Linux engine and a trusted browser on the same computer. This Alpha uses the collection in your browser, not a desktop window. Try fictional records first. No Nix, Git, Rust, phone, account or cloud service is required. Docker Desktop and non-Linux hosts are not qualified.

## First start

1. [Download the source ZIP](https://github.com/sandmhan/caskhead/archive/refs/heads/develop.zip) and extract it into a new private, local folder, not a synced or shared folder. Keep the ZIP: `develop` can change. Open a terminal **in the folder containing `compose.yaml`**. Use your normal account, Bash, GNU coreutils and curl. Leave local port 8080 free. Building downloads images and locked dependencies and can take several minutes.
2. Run **one** command:

   | Local engine | Start and build |
   |---|---|
   | Docker Engine 28+ with standard bridge NAT, Buildx and Compose v2 or newer with `up --wait` | `bash bootstrap-docker.sh` |
   | Rootless Podman with subordinate UID/GID mappings and bridge networking (no Compose provider needed) | `bash bootstrap-podman.sh` |

3. After `ok`, open [Owner sign-in](http://127.0.0.1:8080/owner/login) in a private browser profile. Use **127.0.0.1**, not `localhost`. Choose **Choose your sign-in file**, select the newest `owner-8080-*.txt` in the extracted folder’s **data** directory and choose **Sign in** within five minutes of startup. Never print, upload, share, back up or paste the code into a URL. The file normally disappears after sign-in. `/healthz` showing `ok` is not the collection.
4. [Add, find and update a practice bottle and save a tasting](../../START_HERE.md#3-add-find-and-update-a-bottle). Return here for the container-specific stop and backup steps.

**Keep the extracted folder.** The launcher creates `./data` (private mode `700`, owned by you) and mounts it as `/data`. The database and photos live there, not in the image. Don't run two copies against it. Use only a trusted local engine; Docker daemon access can grant host control. Never enable host networking, direct routing, remote forwarding, a public port or other services on this bridge. No phone pairing or LAN listener. HTTP is not encrypted. Avoid other local web services: browser cookies are shared across ports on the same host.

## Stop and reopen

Choose **Cellar menu → Owner session → Sign out** and close the tabs. Closing a tab alone leaves the server running. In the same folder:

| Engine | Stop and remove the container | Reopen with the locally built image, even offline |
|---|---|---|
| Docker | `docker compose -f compose.yaml down` | `bash bootstrap-docker.sh --no-build` |
| Podman | `podman --remote=false stop caskhead-owner` | `bash bootstrap-podman.sh --no-build` |

Sign in with the **new** file and search for your bottle and tasting. Do the same stop/reopen if the code expires or you sign out. Sessions end on restart, after 30 minutes idle or after eight hours. If the image is gone, build again from the same source. Podman uses a fixed container, bridge and local image name; reserve `caskhead-owner` for this app. Don't repurpose an existing network.

If nothing opens, check `docker compose -f compose.yaml ps` or `podman --remote=false ps`, free disk space, the port and ownership. Stop a failed instance before retrying. Use a real local directory, not a symlink. On SELinux hosts the launchers request `:Z` for private labeling; use only a dedicated app directory. If the engine or policy denies access, check UID mapping and private bind labels with your administrator. Never disable enforcement, run as root or make the directory world-writable.

## Back up, verify and recover

In **Cellar menu → Owner session → Full backup**, check **I will keep this backup private**, then **Download full backup**. Choose a private destination outside the app folder. This ZIP contains sensitive data including older photos and is **not encrypted**. Keep a verified copy on separate protected storage. CSV is not a full backup. See [limits and recovery precautions](BACKUP_RESTORE.md).

**Docker only:** before stopping, in Bash in the app folder run `image=$(docker compose -f compose.yaml images -q caskhead)` and check `test -n "$image" && echo 'Image selected'`. If the selection is empty, don't continue. This selects the running service's image without guessing the Compose project name.

Stop the container. In the same terminal, create a **new** workspace and put a copy of the completed download in it named `owner.zip`:

```bash
recovery=$(mktemp -d "$HOME/caskhead-recovery.XXXXXXXX") && printf '%s\n' "$recovery"
```

In the same terminal define **one** command array for your engine.

```bash
# Docker (with image set as above)
recover=(docker run --rm --network none --pull never --read-only --cap-drop ALL --security-opt no-new-privileges --user "$(id -u):$(id -g)" -e TMPDIR=/recover -v "$recovery:/recover:Z" "$image" restore /recover/owner.zip)
```

```bash
# Rootless Podman
recover=(podman --remote=false run --rm --network none --pull never --read-only --read-only-tmpfs=false --cap-drop ALL --security-opt no-new-privileges --userns keep-id --user "$(id -u):$(id -g)" -e TMPDIR=/recover -v "$recovery:/recover:Z" localhost/caskhead-owner:local restore /recover/owner.zip)
```

```bash
"${recover[@]}" --preview && "${recover[@]}" --to-new /recover/restored --yes
```

Only proceed on success. The original collection isn't mounted. To inspect the recovered copy, extract the same source ZIP into a **new** folder. From that new folder in the same terminal, run `test ! -e data && test ! -L data && cp -a -- "$recovery/restored" data`. Stop on any error. Start there with the first-start command. Check the bottles, photos and tasting history before relying on the copy. Keep the original untouched.

## Change versions

Verify and practice restoring a full backup first. Keep the old source, data and ZIP. Repeat the restore-to-new procedure above with the **new** source in a separate folder, building from it rather than using `--no-build`. Check the migrated copy before making new entries. If it fails, stop the new container and rebuild from the old source with the untouched old folder. Never point an older image at migrated data. Changes made only in the new copy won't appear in the old one.

## Optional prebuilt image (Podman, Linux x86-64)

For a successful reviewed delivery, use the matching commit's source ZIP and the `caskhead-linux-amd64-oci-<commit>` Actions artifact while available. Check the repository, run result and full commit before trusting either. Extract the artifact separately, then run `sha256sum -c SHA256SUMS` there. On success, `podman --remote=false load -i caskhead.oci.tar` imports `localhost/caskhead-owner:local` (replaces the local tag). Run `bash bootstrap-podman.sh --no-build` from the matching source folder. The checksum checks transfer integrity, not authorship. This is a short-lived CI build, not a signed release or registry publication.
