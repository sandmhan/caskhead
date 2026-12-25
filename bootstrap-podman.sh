#!/usr/bin/env bash
# Local rootless Linux Podman or the default local Podman Machine on macOS.
set -euo pipefail
cd -- "$(dirname "$0")"
if (( $# > 1 )) || { (( $# == 1 )) && [[ $1 != --no-build && $1 != --stop ]]; }; then
    echo 'Usage: ./bootstrap-podman.sh [--no-build|--stop]' >&2
    exit 2
fi
if (( EUID == 0 )) || [[ -L data ]]; then
    echo 'Use a regular account and a non-symlink data directory.' >&2
    exit 1
fi
user=$(id -u):$(id -g)
if [[ $(uname -s) == Darwin ]]; then
    # Pin the connection to the socket forwarded by the local default VM.
    # Do not use the active (possibly remote) Podman connection.
    socket=${TMPDIR%/}/podman/podman-machine-default-api.sock
    if [[ -n ${CONTAINER_HOST:-} || -n ${CONTAINER_CONNECTION:-} ||
          ! -S $socket || ! -O $socket || -L $socket ||
          $(podman machine inspect --format '{{.State}}:{{.Rootful}}:{{.ConnectionInfo.PodmanSocket.Path}}' podman-machine-default) != "running:false:$socket" ]]; then
        echo 'Start the default local rootless Podman Machine and unset remote overrides.' >&2
        exit 1
    fi
    podman=(podman --url "unix://$socket")
    # Map the VM user to the Mac account IDs, not the image defaults.
    mapping="keep-id:uid=$(id -u),gid=$(id -g)"
    label= # Home is shared by the VM; do not relabel macOS files.
    permissions=(stat -f %Lp)
else
    podman=(podman --remote=false)
    mapping=keep-id
    label=:Z
    permissions=(stat -c %a)
fi
if [[ $("${podman[@]}" info --format '{{.Host.Security.Rootless}}') != true ]]; then
    echo 'Expected a local rootless Podman installation.' >&2
    exit 1
fi
if [[ ${1:-} == --stop ]]; then
    "${podman[@]}" stop caskhead-owner
    exit 0
fi
umask 077
mkdir -p data
if [[ ! -O data || ! -w data || $("${permissions[@]}" data) != 700 ]]; then
    echo 'Expected a writable, private ./data directory owned by you (mode 700).' >&2
    exit 1
fi
image=localhost/caskhead-owner:local
if (( $# == 0 )); then
    "${podman[@]}" build --tag "$image" .
fi
"${podman[@]}" network create --ignore --driver bridge --label caskhead=owner caskhead-owner >/dev/null
if [[ $("${podman[@]}" network inspect --format '{{.Driver}}:{{.Labels.caskhead}}' caskhead-owner) != bridge:owner ]]; then
    echo 'Expected a dedicated Caskhead bridge. Check for a network name conflict.' >&2
    exit 1
fi
# keep-id maps the account owning the mode-700 bind mount to the same
# non-root UID/GID in the container. :Z privately relabels it for SELinux.
"${podman[@]}" run --detach --rm --name caskhead-owner \
    --network caskhead-owner --publish 127.0.0.1:8080:8080 --pull never \
    --userns "$mapping" --user "$user" \
    --read-only --read-only-tmpfs=false --cap-drop ALL --security-opt no-new-privileges \
    --volume "$PWD/data:/data$label" "$image" container-serve --owner >/dev/null

deadline=$((SECONDS + 60))
while (( SECONDS < deadline )); do
    if health=$(curl --noproxy '*' --fail --silent --max-time 1 http://127.0.0.1:8080/healthz) && [[ $health == ok ]]; then
        if [[ $(uname -s) == Darwin ]]; then
            for file in data/owner-8080-*.txt; do
                if [[ ! -f $file || -L $file || ! -O $file || ! -r $file || $(stat -f %Lp "$file") != 600 ]]; then
                    echo 'No private sign-in file available. Stop with --stop and check Home folder sharing.' >&2
                    exit 1
                fi
            done
        fi
        echo 'Open http://127.0.0.1:8080/owner/login and choose the newest owner-8080-*.txt in ./data (valid for five minutes after server start).' >&2
        echo ok
        exit 0
    fi
    sleep 1
done
echo 'Local health check timed out. Check the data mount or stop with bash bootstrap-podman.sh --stop.' >&2
exit 1
