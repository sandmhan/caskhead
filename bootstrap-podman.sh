#!/usr/bin/env bash
# Local rootless Linux Podman or a local Podman Machine on macOS.
set -euo pipefail
cd -- "$(dirname "$0")"
usage() {
    echo 'Usage: ./bootstrap-podman.sh [--machine NAME] [--no-build|--stop|--machine-url] (--machine and --machine-url: Mac only)' >&2
    exit 2
}
platform=$(uname -s)
machine='podman-machine-default'
if [[ ${1:-} == --machine ]]; then
    (( $# >= 2 )) || usage
    [[ $platform == Darwin && $2 =~ ^[a-zA-Z0-9][a-zA-Z0-9_.-]*$ ]] || usage
    machine=$2
    shift 2
fi
(( $# <= 1 )) || usage
action=${1:-build}
case $action in
    build) (( $# == 0 )) || usage ;;
    --no-build|--stop) ;;
    --machine-url) [[ $platform == Darwin ]] || usage ;;
    *) usage ;;
esac
if (( EUID == 0 )) || [[ -L data ]]; then
    echo 'Use a regular account and a non-symlink data directory.' >&2
    exit 1
fi
fail() { printf '%s\n' "$1" >&2; exit 1; }
user=$(id -u):$(id -g)
trusted_socket_directory() {
    local dir=$1 meta owner mode private=false
    [[ -O $dir ]] || return 1
    # Refuse foreign or writable ancestors (except root-owned sticky dirs),
    # and require an account-private directory on the way to the socket.
    while [[ -n $dir ]]; do
        meta=$(/usr/bin/stat -f '%u:%Op' "$dir") || return 1
        owner=${meta%%:*}
        mode=${meta#*:}
        [[ $owner == 0 || $owner == "${user%%:*}" ]] || return 1
        [[ $mode =~ ^0*4[0-7][0-7][0145][0145]$ ||
            ( $owner == 0 && $mode =~ ^0*41[0-7]{3}$ ) ]] || return 1
        if [[ $owner == "${user%%:*}" && $mode =~ ^0*4[0-7][0-7]00$ ]]; then
            private=true
        fi
        dir=${dir%/*}
    done
    [[ $private == true ]]
}
mac_socket_fits() {
    local LC_ALL=C
    (( ${#1} <= 103 )) # Podman's Darwin socket path limit, in bytes.
}
if [[ $platform == Darwin ]]; then
    if [[ -n ${CONTAINER_HOST:-} || -n ${CONTAINER_CONNECTION:-} ]]; then
        fail 'Unset CONTAINER_HOST and CONTAINER_CONNECTION before using local Podman Machine.'
    fi
    # Inspect the explicitly selected local VM, not the active connection.
    format='{{.Name}}|{{.State}}|{{.Rootful}}|{{with .ConnectionInfo.PodmanSocket}}{{.Path}}{{end}}'
    if ! inspection=$(podman machine inspect --format "$format" -- "$machine"); then
        fail "Could not inspect local Podman Machine '$machine'. Check 'podman machine list' and use --machine NAME for a named machine."
    fi
    IFS='|' read -r inspected state rootful socket <<< "$inspection"
    if [[ $inspection == *[[:cntrl:]]* || $socket == *'|'* || $inspected != "$machine" ||
          ! $state =~ ^[a-z]+$ || ( $rootful != true && $rootful != false ) ]]; then
        fail 'Unexpected machine inspection output. Check your Podman version and machine config.'
    fi
    [[ $state == running ]] || fail "Podman Machine '$machine' is not running. Run: podman machine start $machine"
    [[ $rootful == false ]] || fail "Podman Machine '$machine' is configured rootful. Use a local rootless machine instead."
    if [[ $socket != /* || ${socket##*/} != "$machine-api.sock" ]]; then
        fail "Podman Machine '$machine' did not report a machine-specific absolute Unix socket."
    fi
    parent=${socket%/*}
    missing_socket="Podman Machine '$machine' socket was not found. Use the same Terminal environment as its startup."
    if ! parent=$(CDPATH='' cd -P -- "${parent:-/}" && pwd -P); then
        fail "$missing_socket"
    fi
    canonical_socket=${parent%/}/${socket##*/}
    [[ ! -L $canonical_socket ]] || fail "Podman Machine '$machine' socket is a symbolic link; use the direct machine socket."
    [[ -e $canonical_socket ]] || fail "$missing_socket"
    [[ -S $canonical_socket ]] || fail "Podman Machine '$machine' endpoint is not a Unix socket."
    [[ -O $canonical_socket ]] || fail "Podman Machine '$machine' socket is not owned by your account."
    if [[ $parent == *[[:cntrl:]]* || ! $socket -ef $canonical_socket ]] || ! trusted_socket_directory "$parent"; then
        fail "Podman Machine '$machine' socket directory is not trusted. Use your private local runtime directory."
    fi
    socket=$canonical_socket
    mac_socket_fits "$socket" || fail 'The direct Podman Machine socket path is too long on macOS. Use a local rootless machine with a shorter direct socket path.'

    # Podman uses Go URL parsing then dials the decoded Unix path. Encode
    # characters that can change the path or begin a query or fragment.
    socket_url=${socket//%/%25}
    socket_url=${socket_url//\?/%3F}
    socket_url=${socket_url//\#/%23}
    socket_url="unix://${socket_url// /%20}"
    podman=(podman --url "$socket_url")
    mapping="keep-id:uid=${user%%:*},gid=${user#*:}"
    label= # Home is shared by the VM; do not relabel macOS files.
    stop="bash bootstrap-podman.sh --machine $machine --stop"
else
    podman=(podman --remote=false)
    mapping=keep-id
    label=:Z
    stop='bash bootstrap-podman.sh --stop'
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
if ! rootless=$("${podman[@]}" info --format '{{.Host.Security.Rootless}}'); then
    fail 'Could not connect to the local API socket or query Podman info. Check the local Podman installation or machine.'
fi
[[ $rootless == true ]] || fail 'The local Podman service did not report rootless mode.'
if [[ $action == --machine-url ]]; then
    printf '%s\n' "$socket_url"
    exit 0
fi
if [[ $action == --stop ]]; then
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
if [[ -n ${CASKHEAD_CATALOG:-} ]]; then
    if [[ $platform != Linux || $CASKHEAD_CATALOG != /* || $CASKHEAD_CATALOG == *:* ||
          -L $CASKHEAD_CATALOG || ! -f $CASKHEAD_CATALOG || ! -r $CASKHEAD_CATALOG ]]; then
        fail 'CASKHEAD_CATALOG needs an absolute, readable, non-symlink file on Linux (no colon).'
    fi
fi
image=localhost/caskhead-owner:local
if [[ $action == build ]]; then
    "${podman[@]}" build --tag "$image" .
fi
"${podman[@]}" network create --ignore --driver bridge --label caskhead=owner caskhead-owner >/dev/null
if [[ $("${podman[@]}" network inspect --format '{{.Driver}}:{{.Labels.caskhead}}' caskhead-owner) != bridge:owner ]]; then
    echo 'Expected a dedicated Caskhead bridge. Check for a network name conflict.' >&2
    exit 1
fi
# keep-id maps the account owning the mode-700 bind mount to the same
# non-root UID/GID in the container. :Z privately relabels it for SELinux.
run=(run --detach --rm --name caskhead-owner
    --network caskhead-owner --publish 127.0.0.1:8080:8080 --pull never
    --userns "$mapping" --user "$user"
    --read-only --read-only-tmpfs=false --cap-drop ALL --security-opt no-new-privileges
    --volume "$PWD/data:/data$label")
# Never relabel an external catalog or grant write access to it.
if [[ -n ${CASKHEAD_CATALOG:-} ]]; then
    run+=(--volume "$CASKHEAD_CATALOG:/catalog.json:ro" --env CASKHEAD_CATALOG=/catalog.json)
fi
# Pass the value explicitly so a remote local VM need not inherit host env.
if [[ -n ${CASKHEAD_UI:-} ]]; then
    run+=(--env "CASKHEAD_UI=$CASKHEAD_UI")
fi
"${podman[@]}" "${run[@]}" "$image" container-serve --owner >/dev/null

deadline=$((SECONDS + 60))
while (( SECONDS < deadline )); do
    if health=$(curl --noproxy '*' --fail --silent --max-time 1 http://127.0.0.1:8080/healthz) && [[ $health == ok ]]; then
        if [[ $platform == Darwin ]]; then
            for file in data/owner-8080-*.txt; do
                if [[ ! -f $file || -L $file || ! -O $file || ! -r $file ]] ||
                    ! mode=$(file_mode "$file" 10) || [[ $mode != 600 ]]; then
                    printf 'No private sign-in file available. Stop with %s and check Home folder sharing.\n' "$stop" >&2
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
printf 'Local health check timed out. Check the data mount or stop with %s.\n' "$stop" >&2
exit 1
