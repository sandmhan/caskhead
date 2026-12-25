# Start a browser cellar from the ZIP

Use **one** local container engine and a trusted browser on the same computer. This Alpha uses the collection in your browser, not a desktop window. Try fictional records first. No Nix, Git, Rust, phone, account or cloud service is required. Docker Desktop and non-Linux hosts are not qualified.

## MacBook quick start — Docker Desktop first

1. Start current **Docker Desktop for Mac** and wait for the engine to run. [Download the ZIP](https://github.com/sandmhan/caskhead/archive/refs/heads/develop.zip), extract it under Home outside iCloud and other sync folders, and keep that folder. Use a location shared privately with the VM. Both pinned base images list Linux ARM64 (Apple silicon) and AMD64 (Intel). Build locally; don't force emulation.
2. In Terminal type `cd `, drag the extracted folder containing `compose.yaml` into Terminal and press Return. Leave port 8080 free. In this terminal run:

   ```sh
   unset DOCKER_HOST
   export DOCKER_CONTEXT=desktop-linux
   bash bootstrap-docker.sh
   ```

   Repeat the context setup each time you open a new terminal, including before stop or recovery. This selects Desktop's local user socket. The first build needs internet and may take several minutes. No Nix, Homebrew utilities or GNU replacements are needed. Continue at **step 3** below.

**Podman Machine alternative:** use current Podman for Mac with a local **rootless** `podman-machine-default` and the default Home share. If not provisioned, follow Podman's setup instructions; if stopped, run `podman machine start podman-machine-default`. In the extracted folder run `unset CONTAINER_HOST CONTAINER_CONNECTION` then `bash bootstrap-podman.sh`. The launcher pins the running machine's local API socket, not an arbitrary default connection. It maps the VM user to your Mac UID and group. Don't switch to rootful mode or expose an API over TCP. Continue at step 3. Both Mac paths are previews, not verified on Mac hardware.

## First start

1. [Download the source ZIP](https://github.com/sandmhan/caskhead/archive/refs/heads/develop.zip) and extract it into a new private, local folder, not a synced or shared folder. Keep the ZIP: `develop` can change. Open a terminal **in the folder containing `compose.yaml`**. Use your normal account, Bash and curl. Leave local port 8080 free. Building downloads images and locked dependencies and can take several minutes.
2. On **Linux**, run **one** command:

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
| Podman | `bash bootstrap-podman.sh --stop` | `bash bootstrap-podman.sh --no-build` |

Sign in with the **new** file and search for your bottle and tasting. Do the same stop/reopen if the code expires or you sign out. Sessions end on restart, after 30 minutes idle or after eight hours. If the image is gone, build again from the same source. Podman uses a fixed container, bridge and local image name; reserve `caskhead-owner` for this app. Don't repurpose an existing network.

If nothing opens, check `docker compose -f compose.yaml ps`, `podman machine list` (Mac) or `podman --remote=false ps` (Linux), free disk space, the port and ownership. On Mac make sure the VM shares the extracted Home folder read/write and **only** `127.0.0.1` is forwarded, not all interfaces. If the sign-in file isn't readable or the service is exposed elsewhere, stop immediately. Do not copy credentials out of a VM. Stop a failed instance before retrying. Use a real local directory, not a symlink. On SELinux Linux hosts the launchers request `:Z` for private labeling; use only a dedicated app directory. If the engine or policy denies access, check UID mapping and private bind labels with your administrator. Never disable enforcement, run as root or make the directory world-writable.

## Back up, verify and recover

In **Cellar menu → Owner session → Full backup**, check **I will keep this backup private**, then **Download full backup**. Choose a private destination outside the app folder. This ZIP contains sensitive data including older photos and is **not encrypted**. Keep a verified copy on separate protected storage. CSV is not a full backup. See [limits and recovery precautions](BACKUP_RESTORE.md).

On Mac type `bash` first to use the built-in Bash shell for the commands below. Keep your local context or machine unchanged.

**Docker only:** before stopping, in Bash in the app folder run `image=$(docker compose -f compose.yaml images -q caskhead)` and check `test -n "$image" && echo 'Image selected'`. If the selection is empty, don't continue. This selects the running service's image without guessing the Compose project name.

Stop the container. In the same terminal, create a **new** workspace and put a copy of the completed download in it named `owner.zip`:

```bash
recovery=$(mktemp -d "$HOME/caskhead-recovery.XXXXXXXX") && printf '%s\n' "$recovery"
```

In the same terminal define **one** command array for your engine. Use `:Z` for the dedicated Linux recovery directory only:

```bash
label=:Z
if [[ $(uname -s) == Darwin ]]; then label=; fi
```

```bash
# Docker (with image set as above)
recover=(docker run --rm --network none --pull never --read-only --cap-drop ALL --security-opt no-new-privileges --user "$(id -u):$(id -g)" -e TMPDIR=/recover -v "$recovery:/recover$label" "$image" restore /recover/owner.zip)
```

```bash
# Rootless Podman, same machine and account used to start the app
client=(podman --remote=false)
mapping=keep-id
if [[ $(uname -s) == Darwin ]]; then
  client=(podman --url "unix://${TMPDIR%/}/podman/podman-machine-default-api.sock")
  mapping="keep-id:uid=$(id -u),gid=$(id -g)"
fi
recover=("${client[@]}" run --rm --network none --pull never --read-only --read-only-tmpfs=false --cap-drop ALL --security-opt no-new-privileges --userns "$mapping" --user "$(id -u):$(id -g)" -e TMPDIR=/recover -v "$recovery:/recover$label" localhost/caskhead-owner:local restore /recover/owner.zip)
```

```bash
"${recover[@]}" --preview && "${recover[@]}" --to-new /recover/restored --yes
```

Only proceed on success. The original collection isn't mounted. To inspect the recovered copy, extract the same source ZIP into a **new** folder. From that new folder in the same terminal, run `test ! -e data && test ! -L data && cp -Rp "$recovery/restored" data`. Stop on any error. Start there with the first-start command. Check the bottles, photos and tasting history before relying on the copy. Keep the original untouched.

## Change versions

Verify and practice restoring a full backup first. Keep the old source, data and ZIP. Repeat the restore-to-new procedure above with the **new** source in a separate folder, building from it rather than using `--no-build`. Check the migrated copy before making new entries. If it fails, stop the new container and rebuild from the old source with the untouched old folder. Never point an older image at migrated data. Changes made only in the new copy won't appear in the old one.

## Optional prebuilt image (Podman, Linux x86-64)

This preview needs a regular user with local rootless Podman on **Linux x86-64**, but no source compilation, Nix or Rust. Use a fresh private folder and fictional data. Do not replace the tag used for another collection.

1. In a successful [Reviewed delivery run](https://github.com/sandmhan/caskhead/actions/workflows/integrate.yml) with a passing `podman` job, find the `caskhead-linux-amd64-oci-<commit>` artifact. Download it while available (GitHub sign-in required) and obtain the source ZIP for that **same full commit**, not the current `develop` ZIP. You only need the matching ZIP for the launcher and instructions. Check the repository, run result and full commit before trusting the downloads.
2. Unpack the artifact separately and run `sha256sum -c SHA256SUMS` from its folder. Stop if verification fails. Then run `podman --remote=false load -i caskhead.oci.tar`. This imports `localhost/caskhead-owner:local`; stop if the load fails.
3. In the extracted source folder, run `bash bootstrap-podman.sh --no-build` and continue at [First start, step 3](#first-start) for private browser sign-in. Use the Podman commands under [Stop and reopen](#stop-and-reopen); to open a separate recovered copy with this same locally loaded image, use `--no-build` from the new folder as well. If the local image is gone, re-import the verified archive rather than rebuilding for this preview.

The checksum checks transfer integrity, not authorship. This short-lived CI build is not a signed release, a versioned upgrade path, or evidence for Docker, arm64 or macOS.
