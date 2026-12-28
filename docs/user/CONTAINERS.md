# Start a browser cellar from the ZIP

Use **one** local container engine and a trusted browser on the same computer. Docker Compose is the standard path; rootless Podman uses its own launcher, not `podman compose`. Both start an authenticated browser app, not a desktop window or a phone listener. Try fictional records first.

- **Source ZIP:** the launcher builds the image and opens the redesigned [owner interface](OWNER_UI.md) by default. The first build needs internet access. No Nix, Git, Rust or Caskhead account is required.
- **Prebuilt CI archive:** the [Docker archive](#optional-prebuilt-image-docker-compose-on-linux) or [Podman OCI archive](#optional-prebuilt-image-rootless-podman-on-linux) replaces the image build, not the matching source ZIP that supplies the launcher. Use the archive for your engine and architecture. Older images may have only the original view.

Native Linux CI exercises both engines on `amd64` and `arm64`. These are previews, not a versioned release. [Portable qualification](../ACCEPTANCE.md#portable-oci-qualification), including recipient Mac rootless Podman Machine and Docker Desktop, is still pending.

## Native Linux quick start

Use a regular account, Bash and curl. No VM or Podman Machine is needed. **On Mac**, use the [Docker Desktop or Podman Machine setup](#macbook-quick-start--docker-desktop-first) instead. Leave `CASKHEAD_CATALOG` unset on Mac and for ordinary startup without a catalog.

Check **one** local engine before building. Stop if a check fails; don't switch to `sudo` or a remote daemon.

- **Docker:** `docker context inspect --format '{{.Endpoints.docker.Host}}'` should show your local `unix:///…` socket. Check `docker version` (server 28+), `docker compose version` and `docker buildx version`.
- **Podman:** `podman --remote=false info --format '{{.Host.Security.Rootless}}'` must print `true`. Use your own account with subordinate UID/GID mappings.

[Download the source ZIP](https://github.com/sandmhan/caskhead/archive/refs/heads/develop.zip) and extract it to a private, non-synced folder under your home directory. From the folder containing `compose.yaml`, with port 8080 free, build and start with `bash bootstrap-docker.sh` or `bash bootstrap-podman.sh`. For a matching CI archive, use the engine-specific instructions above instead. `--no-build` reuses the local image without updating it.

After `ok`, [sign in and save a practice bottle and tasting](#first-start) (steps 3–4). Then [stop and reopen](#stop-and-reopen) and check both are still there.

### Try a local catalog on Linux

With the matching catalog-capable image already built or loaded, [stop the app](#stop-and-reopen). From the same extracted folder run **one** of these instead of the ordinary reopen command:

```bash
CASKHEAD_CATALOG="$PWD/tests/owner/synthetic-catalog.json" bash bootstrap-docker.sh --no-build
```

```bash
CASKHEAD_CATALOG="$PWD/tests/owner/synthetic-catalog.json" bash bootstrap-podman.sh --no-build
```

Sign in again. In **Add bottle → Browse local catalog**, search `00000000000116` and choose **Review match**. Check for Example Amber, 750 mL and release year 2024. No save is needed. Repeat the setting on each start to keep the read-only mount. To remove it, stop and reopen without the setting. For a different file, follow the [verified snapshot precautions](LOCAL_CATALOG.md#use-your-own-snapshot); changing the catalog does not undo saved edits.

## MacBook quick start — Docker Desktop first

1. Start current **Docker Desktop for Mac** and wait for the engine to run. [Download the ZIP](https://github.com/sandmhan/caskhead/archive/refs/heads/develop.zip), extract it under Home outside iCloud and other sync folders, and keep that folder. Use a location shared privately with the VM. Use the native image architecture: Linux `arm64` on Apple silicon and `amd64` on Intel. Don't force emulation.
2. In Terminal type `cd `, drag the extracted folder containing `compose.yaml` into Terminal and press Return. Leave port 8080 free. In this terminal run:

   ```sh
   unset DOCKER_HOST
   export DOCKER_CONTEXT=desktop-linux
   bash bootstrap-docker.sh
   ```

   Repeat the context setup each time you open a new terminal, including before stop or recovery. This selects Desktop's local user socket. The first build needs internet and may take several minutes. No Nix, Homebrew utilities or GNU replacements are needed. Continue at [First start, step 3](#first-start).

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

The launcher uses the selected machine's direct Unix socket from `podman machine inspect` and verifies that its API actually runs rootless. It maps your Mac UID and group into the container. The VM must share the extracted Home folder read/write. Switching the machine to rootless does not change host file ownership or permissions. Keep the extracted folder privately shared with the VM and `./data` owned and writable by your account with mode `700`; [check permissions if rejected](#podman-rejects-data). Do not use `sudo`, loosen permissions or expose the API over TCP. Keep the same machine and Terminal environment for stop, reopen and recovery. Continue at [First start, step 3](#first-start).

## First start

1. [Download the source ZIP](https://github.com/sandmhan/caskhead/archive/refs/heads/develop.zip) and extract it into a new private, local folder, not a synced or shared folder. Keep the ZIP: `develop` can change. Open a terminal **in the folder containing `compose.yaml`**. Use your normal account, Bash and curl. Leave local port 8080 free. Building downloads images and locked dependencies and can take several minutes.
2. On **Linux**, run **one** command:

   | Local engine | Start and build |
   |---|---|
   | Docker Engine 28+ with standard bridge NAT, Buildx and Compose v2 or newer with `up --wait` | `bash bootstrap-docker.sh` |
   | Rootless Podman with subordinate UID/GID mappings and bridge networking (no Compose provider needed) | `bash bootstrap-podman.sh` |

3. After `ok`, open [Owner sign-in](http://127.0.0.1:8080/owner/login) in a private browser profile. Use **127.0.0.1**, not `localhost`. Choose **Choose your sign-in file**, select the newest `owner-8080-*.txt` in the extracted folder’s **data** directory and choose **Sign in** within five minutes of startup. Never print, upload, share, back up or paste the code into a URL. The file normally disappears after sign-in. `/healthz` showing `ok` is not the collection.
4. In **Collection**, choose **Add bottle** and save a fictional purchase. Find it with **Search name or brand** and **Apply**, open its details and choose **Add tasting**. Check the note under **History** before stopping. See [Navigate the owner interface](OWNER_UI.md#navigate-the-owner-interface) for the current controls.

**Keep the extracted folder.** If you later try [Nix](INSTALLATION.md#nix), use a fresh, separate extraction: running a local flake here could copy private files into the Nix store. The launcher creates `./data` (private mode `700`, owned by you) and mounts it as `/data`. The database and photos live there, not in the image. Don't run two copies against it. Use only a trusted local engine; Docker daemon access can grant host control. Never enable host networking, direct routing, remote forwarding, a public port or other services on this bridge. No phone pairing or LAN listener. HTTP is not encrypted. Avoid other local web services: browser cookies are shared across ports on the same host.

## Stop and reopen

From the redesigned **Collection**, choose **Owner settings → Sign out** (in the legacy view, **Cellar menu → Owner session → Sign out**), then close the tabs. Closing a tab alone leaves the server running. Use the same folder and Docker context or Podman machine as before. Wait for the stop command to succeed before reopening:

| Engine | Stop and remove the container | Reopen with the locally built image, even offline |
|---|---|---|
| Docker | `docker compose -f compose.yaml down` | `bash bootstrap-docker.sh --no-build` |
| Podman | `bash bootstrap-podman.sh --stop` | `bash bootstrap-podman.sh --no-build` |

Sign in with the **new** file and search for your bottle and tasting. Do the same stop/reopen if the code expires or you sign out. Sessions end on restart, after 30 minutes idle or after eight hours. If the image is gone, build again from the same source or reload the verified matching archive if that is how you started. Podman uses a fixed container, bridge and local image name; reserve `caskhead-owner` for this app. Don't repurpose an existing network or start a second collection on the same port.

For a named Mac Podman Machine, keep `--machine NAME` before `--stop` or `--no-build` (for example, `bash bootstrap-podman.sh --machine cellar --stop`).

If nothing opens, check `docker compose -f compose.yaml ps`, `podman machine list` (Mac) or `podman --remote=false ps` (Linux), free disk space, the port and ownership. The launchers fix host port 8080; `--port 0` is for native `serve`, not either launcher. On Mac make sure the VM shares the extracted Home folder read/write and **only** `127.0.0.1` is forwarded, not all interfaces. If the sign-in file isn't readable or the service is exposed elsewhere, stop immediately. Do not copy credentials out of a VM. Stop a failed instance before retrying. Use a real local directory, not a symlink. On SELinux Linux hosts the launchers request `:Z` for private labeling; use only a dedicated app directory. If the engine or policy denies access, check UID mapping and private bind labels with your administrator. Never disable enforcement, run as root or make the directory world-writable.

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

Podman needs a real directory you own and can write to, with mode `700`. The launcher does not change an existing directory's permissions. On **Linux**, from the extracted folder run `stat -c '%F %a %u' ./data` and `id -u`. Expect a directory, mode `700` and your numeric UID. If it is your own private writable directory and only the mode is wrong, use `chmod 700 ./data`, never recursive `chmod` or `sudo`.

On **Mac**, paste the following in Terminal **from the extracted folder containing `bootstrap-podman.sh`**. It reads metadata only and does not start Podman or open sign-in files:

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

Open **Transfers → Backup settings** (or **Cellar menu → Owner session** in the legacy view). Under **Full backup**, check **I will keep this backup private**, then choose **Download full backup**. Confirm the download completed in a private location outside the app folder. The ZIP contains sensitive data including older photos and is **not encrypted**. Keep a verified copy on separate protected storage. CSV is not a full backup. If the browser hits its 64 MiB limit or times out repeatedly, use the image's CLI as shown below. See [limits and recovery precautions](BACKUP_RESTORE.md).

In the original app folder, use Bash (on Mac, enter `bash` first) and keep the same Docker context or Podman machine.

**Docker only:** before stopping, select the service's image without guessing the Compose project name. Stop if either command fails:

```bash
image=$(docker compose -f compose.yaml images -q caskhead) && test -n "$image"
```

[Stop the container](#stop-and-reopen). In the same terminal create a **new** private workspace. If you used the browser, put a copy of the completed download in it named `owner.zip`:

```bash
recovery=$(mktemp -d "$HOME/caskhead-recovery.XXXXXXXX") && printf '%s\n' "$recovery"
```

In the same terminal define **one** command array for your engine. Use private `:Z` labeling only for dedicated app and recovery directories on Linux, never on Mac:

```bash
label=:Z
if [[ $(uname -s) == Darwin ]]; then label=; fi
```

```bash
# Docker (with image set as above)
local_run=(docker run --rm --network none --pull never --read-only --cap-drop ALL --security-opt no-new-privileges --user "$(id -u):$(id -g)" -e TMPDIR=/recover -v "$recovery:/recover$label")
```

```bash
# Rootless Podman: same local account and, on Mac, the same machine
client=(podman --remote=false)
mapping=keep-id
if [[ $(uname -s) == Darwin ]]; then
  unset CONTAINER_HOST CONTAINER_CONNECTION
  machine=podman-machine-default # Replace only if you started with a named machine.
  url=$(bash bootstrap-podman.sh --machine "$machine" --machine-url) || exit 1
  client=(podman --url "$url")
  mapping="keep-id:uid=$(id -u),gid=$(id -g)"
fi
image=localhost/caskhead-owner:local
local_run=("${client[@]}" run --rm --network none --pull never --read-only --read-only-tmpfs=false --cap-drop ALL --security-opt no-new-privileges --userns "$mapping" --user "$(id -u):$(id -g)" -e TMPDIR=/recover -v "$recovery:/recover$label")
```

**Only if you did not download a ZIP:** from the original app folder, with the service stopped, make one using the image's CLI. Check that `./data` is the existing collection. This command mounts it for SQLite coordination files but does not migrate the database. Stop on failure and check whether a completed ZIP exists before trying again.

```bash
test -d "$PWD/data" && test ! -L "$PWD/data" && test -f "$PWD/data/caskhead.sqlite3" &&
  "${local_run[@]}" -v "$PWD/data:/data$label" "$image" backup --data-dir /data --output /recover/owner.zip
```

Verify and restore with only the recovery workspace mounted, **not** the original collection:

```bash
"${local_run[@]}" "$image" restore /recover/owner.zip --preview &&
  "${local_run[@]}" "$image" restore /recover/owner.zip --to-new /recover/restored --yes
```

Stop on any error. A failed confirmation can leave a destination; keep it, the ZIP and the original. Recovery needs a filesystem that supports exclusive rename. If the VM share cannot support it, do not replace the original; use [recovery to a new directory](BACKUP_RESTORE.md#recover-to-a-new-directory) with the matching native CLI on a compatible private local filesystem.

To inspect the recovered copy, extract the same source ZIP into a **new** folder with a distinct name. From there in the same terminal, run `test ! -e data && test ! -L data && cp -Rp "$recovery/restored" data`. For Docker, first tag the exact local image for the new folder's Compose project: `new_image=$(docker compose -f compose.yaml config --images) && test -n "$new_image" && docker image tag "$image" "$new_image"`. Stop on any error. Start with your launcher and `--no-build` (on a named Mac Podman Machine, keep `--machine NAME` before it). Sign in with the new file, check the bottles, photos and tasting history, then stop the recovered copy before reopening the original.

## Change versions

1. With the old image, [verify and recover a full backup](#back-up-verify-and-recover) to a new directory. Keep the old source folder, its `data`, the verified ZIP and the old image archive if you used one.
2. Copy the recovered data into the **new** source folder as described above, with neither server running. For a source build, run the launcher **without** `--no-build` so it builds the new image. For a prebuilt preview, load the **new matching archive** and follow that engine's `--no-build` steps. Do not tag the old image into the new project for an upgrade. Podman reuses the same local tag across versions. On Linux, keep any verified catalog file separately and repeat its `CASKHEAD_CATALOG` setting only with a compatible image.
3. Sign in and check the migrated copy, including photos and tastings, before making new entries. Reopen and check again. If you need to go back, stop the new container, then rebuild from the old source or reload and select the old verified archive in the original folder. Never point an older image at migrated data. Changes made only in the new copy won't appear in the old one.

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

<a id="optional-prebuilt-image-docker-compose-on-linux-x86-64"></a>

## Optional prebuilt image (Docker Compose on Linux)

Use the same [local Docker Engine and Compose prerequisites](#first-start) as the build path. This preview uses a Docker archive, not the Podman OCI tar. Use a new private, non-synced source folder and fictional data. Keep port 8080 free and use a trusted local Unix-socket context. Do not replace the local tag used for another collection.

1. Run `uname -m`. In a successful [Reviewed delivery run](https://github.com/sandmhan/caskhead/actions/workflows/integrate.yml), download the matching archive and the source ZIP for the **same full commit**. Follow the [download safeguards above](#optional-prebuilt-image-rootless-podman-on-linux).

   | `uname -m` | Job | Artifact |
   |---|---|---|
   | `x86_64` | `compose (amd64)` | `caskhead-linux-amd64-docker-<commit>` |
   | `aarch64` | `compose (arm64)` | `caskhead-linux-arm64-docker-<commit>` |

2. Unpack the artifact separately and run `sha256sum -c SHA256SUMS && docker image load --input caskhead.docker.tar` from that folder. Stop on any failure. `docker image inspect --format '{{.Os}}/{{.Architecture}}' localhost/caskhead-owner:local` must report the `linux/amd64` or `linux/arm64` platform you selected.
3. In the matching, extracted source folder, bind that image to this folder's Compose project and start it without building or pulling:

   ```sh
   image=$(docker compose -f compose.yaml config --images) && test -n "$image" &&
     docker image tag localhost/caskhead-owner:local "$image" &&
     bash bootstrap-docker.sh --no-build
   ```

   Stop if any command fails. After `ok`, follow [First start, step 3](#first-start) for private sign-in. Keep `data` when stopping and recreating. Reload the verified archive and repeat the tag step if the image is missing. Like the Podman archive, this is a short-lived Linux CI preview, not a release or Docker Desktop qualification.
