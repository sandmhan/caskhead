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
platform=$(uname -s)
if [[ $platform == Darwin ]]; then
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
else
    podman=(podman --remote=false)
    mapping=keep-id
    label=:Z
fi
file_mode() {
    if [[ $platform != Darwin ]]; then
        stat -c %a -- "$1"
        return
    fi
    # Use Apple's full octal mode: %Lp masks off set-ID and sticky bits.
    # Match the expected type (4 = directory, 10 = regular file) and retain
    # all four permission digits, allowing an optional zero prefix on the mode.
    local raw pattern="^0*${2}([0-7]{4})$"
    raw=$(/usr/bin/stat -f '%Op' "$1") || return 1
    [[ $raw =~ $pattern ]] || return 1
    printf '%s\n' "${BASH_REMATCH[1]#0}"
}
if [[ $("${podman[@]}" info --format '{{.Host.Security.Rootless}}') != true ]]; then
    echo 'Expected a local rootless Podman installation.' >&2
    exit 1
fi
if [[ ${1:-} == --stop ]]; then
    "${podman[@]}" stop caskhead-owner
    exit 0
fi
umask 077
if [[ ! -e data && ! -L data ]] && ! mkdir -m 700 data; then
    echo 'Could not create private ./data. Check that the extracted folder is writable.' >&2
    exit 1
fi
if [[ -L data ]]; then
    echo 'Use a non-symlink data directory.' >&2
    exit 1
fi
if [[ ! -d data ]]; then
    echo './data exists but is not a directory.' >&2
    exit 1
fi
if [[ ! -O data ]]; then
    echo './data is not owned by your account. Do not run this launcher with sudo.' >&2
    exit 1
fi
if [[ ! -w data ]]; then
    echo './data is not writable by your account.' >&2
    exit 1
fi
if ! mode=$(file_mode data 4); then
    echo 'Could not determine the permissions of ./data.' >&2
    exit 1
fi
if [[ $mode != 700 ]]; then
    printf './data has mode %s; expected 700. No permissions were changed.\n' "$mode" >&2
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
        if [[ $platform == Darwin ]]; then
            for file in data/owner-8080-*.txt; do
                if [[ ! -f $file || -L $file || ! -O $file || ! -r $file ]] ||
                    ! mode=$(file_mode "$file" 10) || [[ $mode != 600 ]]; then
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
