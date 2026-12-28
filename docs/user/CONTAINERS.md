# Start a browser cellar from the ZIP

Both launchers build the redesigned UI by default from this source. [Switch to the temporary legacy view](OWNER_UI.md#temporary-fallback) by stopping and recreating the container with `CASKHEAD_UI=legacy`; do not replace the data directory. Older prebuilt images may lack the redesign.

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

[Podman Machine is an alternative](#use-a-local-rootless-podman-machine). Both Mac paths are previews, not verified on Mac hardware.

### Use a local rootless Podman Machine

Use current Podman for Mac with the default Home share. In Terminal, from the extracted folder containing `bootstrap-podman.sh`, list your local machines and inspect the one you intend to use. Replace `podman-machine-default` on the first line with the exact name from the list if you use a named machine. If none is provisioned, follow Podman's setup instructions for a local rootless machine.

```sh
machine=podman-machine-default
unset CONTAINER_HOST CONTAINER_CONNECTION
podman machine list
podman machine inspect --format '{{.Name}} state={{.State}} rootful={{.Rootful}}' "$machine"
```

- If you see `rootful=false` and `state=running`, leave the machine running. If it is stopped, run `podman machine start "$machine"`.
- If you see `rootful=true`, first arrange downtime if the VM is running: stopping it interrupts **all containers on that machine**, not just Caskhead. Stop only if it is running, and don't continue if stop fails:

  ```sh
  podman machine stop "$machine"
  ```

  Once it is stopped, switch it to rootless and start it:

  ```sh
  podman machine set --rootful=false "$machine" &&
    podman machine start "$machine"
  ```

  Rootful and rootless Podman use separate storage in the VM. Existing rootful containers, images and named volumes are not deleted, but won't appear in the rootless store. They aren't migrated by this command; you may need to rebuild images for rootless use. If other workloads depend on the current mode, prefer a separate local rootless machine.

Stop on errors. Repeat the inspect command and confirm `state=running` and `rootful=false`. In the same Terminal run:

```sh
bash bootstrap-podman.sh --machine "$machine"
```

The launcher uses the selected machine's direct Unix socket from `podman machine inspect` and verifies that its API actually runs rootless. It maps the VM user to your Mac UID and group. The switch does not change ownership or permissions of host bind mounts. Keep the extracted folder privately shared with the VM and `./data` owned and writable by your account with mode `700`; [check permissions if rejected](#podman-rejects-data). Do not use `sudo`, loosen permissions or expose the API over TCP. Keep the same machine and Terminal environment for stop, reopen and recovery. Continue at [First start, step 3](#first-start).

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

For a named Mac Podman Machine, keep `--machine NAME` before `--stop` or `--no-build` (for example, `bash bootstrap-podman.sh --machine cellar --stop`).

If nothing opens, check `docker compose -f compose.yaml ps`, `podman machine list` (Mac) or `podman --remote=false ps` (Linux), free disk space, the port and ownership. On Mac make sure the VM shares the extracted Home folder read/write and **only** `127.0.0.1` is forwarded, not all interfaces. If the sign-in file isn't readable or the service is exposed elsewhere, stop immediately. Do not copy credentials out of a VM. Stop a failed instance before retrying. Use a real local directory, not a symlink. On SELinux Linux hosts the launchers request `:Z` for private labeling; use only a dedicated app directory. If the engine or policy denies access, check UID mapping and private bind labels with your administrator. Never disable enforcement, run as root or make the directory world-writable.

### Mac Podman Machine does not connect

From the extracted folder use these commands to check the default machine; replace `podman-machine-default` if you use a named machine. This does not start a container or read sign-in files:

```sh
unset CONTAINER_HOST CONTAINER_CONNECTION
podman --version
podman machine list
podman machine inspect --format '{{.Name}} state={{.State}} rootful={{.Rootful}}{{with .ConnectionInfo.PodmanSocket}} socket={{.Path}}{{end}}' podman-machine-default
bash bootstrap-podman.sh --machine podman-machine-default --machine-url
```

Start the selected machine if stopped. If the machine is configured rootful, follow [the rootless setup above](#use-a-local-rootless-podman-machine). If its API still does not report rootless operation, do not use it for Caskhead. If the socket is missing, inspect it from the same Terminal environment used for machine startup: Podman versions can derive the runtime path from `TMPDIR`. To compare with the Mac default, run `mac_tmp=$(/usr/bin/getconf DARWIN_USER_TEMP_DIR) && [ -d "$mac_tmp" ] && TMPDIR="$mac_tmp" bash bootstrap-podman.sh --machine podman-machine-default --machine-url`. If the checked command succeeds with that environment, use the same `TMPDIR` and machine name for all launcher operations. If a socket is rejected, do not create a replacement symlink, point the launcher at a Docker or global helper socket, or use SSH/TCP. Save the exact diagnostic; redact personal paths before sharing it.

### Podman rejects `./data`

Podman needs a real directory you own and can write to, with mode `700`. The launcher does not change an existing directory's permissions. On Mac, paste the following in Terminal **from the extracted folder containing `bootstrap-podman.sh`**. It reads metadata only and does not start Podman or open sign-in files:

```sh
/bin/bash <<'BASH'
printf 'Bash %s; uid=%s\n' "$BASH_VERSION" "$(/usr/bin/id -u)"
if [[ ! -f ./bootstrap-podman.sh ]]; then
    echo 'Open Terminal in the folder containing bootstrap-podman.sh.'
    exit 1
fi
/bin/ls -ldeO ./data
if [[ -L ./data || ! -d ./data ]]; then
    echo './data is missing, a symlink, or not a directory.'
    exit 1
fi
[[ -O ./data ]] && echo 'Owned by this account: yes' || echo 'Owned by this account: no'
[[ -w ./data ]] && echo 'Writable by this account: yes' || echo 'Writable by this account: no'
/usr/bin/stat -f 'Full octal mode=%Op' ./data
BASH
```

On Mac, full mode `40700` (or `040700`) means directory mode `700`. If the full mode is `40755` (or `040755`) and this is your own writable directory in a private local folder, `chmod 700 ./data` changes only the directory's mode, not its contents. Do not use `sudo` or recursive `chmod`, and do not delete or replace `./data`. If the launcher still rejects the directory, keep the exact launcher error and diagnostic output for troubleshooting; redact personal details and never send a sign-in file or its contents.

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
  unset CONTAINER_HOST CONTAINER_CONNECTION
  machine=podman-machine-default # Replace only if you started with a named machine.
  url=$(bash bootstrap-podman.sh --machine "$machine" --machine-url) || exit 1
  client=(podman --url "$url")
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

## Optional prebuilt image (rootless Podman on Linux)

This preview needs local rootless Podman on Linux (see [prerequisites above](#first-start)), but no source compilation, Nix or Rust. Use a private, non-synced folder and fictional data. Do not replace the local image tag used for another collection.

1. Run `uname -m`. In a successful [Reviewed delivery run](https://github.com/sandmhan/caskhead/actions/workflows/integrate.yml), find the passing `podman` job and artifact for your Linux host:

   | `uname -m` | Job | Artifact |
   |---|---|---|
   | `x86_64` | `podman (amd64)` | `caskhead-linux-amd64-oci-<commit>` |
   | `aarch64` | `podman (arm64)` | `caskhead-linux-arm64-oci-<commit>` |

   Do not force emulation if neither matches. Download the artifact while available (seven days; GitHub sign-in required). Download the run's source ZIP for the **same full commit** (select that commit in GitHub, then **Code → Download ZIP**), not the current `develop` ZIP. The matching source ZIP supplies the launcher and instructions. Check the repository, run result and full commit before trusting either download.
2. Unpack the artifact separately, open a terminal in its folder and run:

   ```sh
   sha256sum -c SHA256SUMS && podman --remote=false load -i caskhead.oci.tar
   ```

   Stop on any failure. The load imports `localhost/caskhead-owner:local`. Run `podman --remote=false image inspect --format '{{.Os}}/{{.Architecture}}' localhost/caskhead-owner:local` and check for `linux/amd64` or `linux/arm64` as selected above. Stop if it does not match.
3. In the extracted source folder, run `bash bootstrap-podman.sh --no-build`. After `ok`, open [Owner sign-in](http://127.0.0.1:8080/owner/login) and follow [First start, step 3](#first-start) to select the private one-time file. Use the Podman commands under [Stop and reopen](#stop-and-reopen); keep the same `data` folder to retain your collection. To open a separate recovered copy with the same loaded image, use `--no-build` from the new folder as well. If the image is gone, re-import the verified archive rather than rebuilding for this preview.

The checksum checks transfer integrity, not authorship. These short-lived, commit-specific CI artifacts are not signed releases, a versioned upgrade path or macOS qualification.

## Optional prebuilt image (Docker Compose on Linux x86-64)

Use the same [local Docker Engine and Compose prerequisites](#first-start) as the build path. This preview uses a separate Docker archive, not the Podman tar. Use a new private, non-synced source folder and fictional data. Keep port 8080 free and use a trusted local Unix-socket context. Do not replace the local tag used for another collection.

1. Confirm `uname -m` is `x86_64`. In a successful [Reviewed delivery run](https://github.com/sandmhan/caskhead/actions/workflows/integrate.yml), download `caskhead-linux-amd64-docker-<commit>` from the passing `compose` job and the source ZIP for that **same full commit**. Follow the [download safeguards above](#optional-prebuilt-image-rootless-podman-on-linux).
2. Unpack the artifact separately and run `sha256sum -c SHA256SUMS && docker image load --input caskhead.docker.tar` from that folder. Stop on any failure. `docker image inspect --format '{{.Os}}/{{.Architecture}}' localhost/caskhead-owner:local` must report `linux/amd64`.
3. In the matching, extracted source folder, bind that image to this folder's Compose project and start it without building or pulling:

   ```sh
   image=$(docker compose -f compose.yaml config --images) && test -n "$image" &&
     docker image tag localhost/caskhead-owner:local "$image" &&
     bash bootstrap-docker.sh --no-build
   ```

   Stop if any command fails. After `ok`, follow [First start, step 3](#first-start) for private sign-in. Keep `data` when stopping and recreating. Reload the verified archive and repeat the tag step if the image is missing. This does not qualify Docker on ARM64 or Docker Desktop.
