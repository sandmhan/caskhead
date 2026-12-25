#!/usr/bin/env bash
# Simulate the Darwin command surface on Linux, not a Desktop engine test.
set -euo pipefail
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
export HOME="$scratch" TMPDIR="$scratch/" BASH_COMPAT=3.2
unset DOCKER_HOST DOCKER_CONTEXT CONTAINER_HOST CONTAINER_CONNECTION
mkdir -p "$HOME/.docker/run" "$HOME/podman" "$HOME/Zip folder"
cp bootstrap-{docker,podman}.sh "$HOME/Zip folder/"
cd "$HOME/Zip folder"
python3 - <<'PY'
from pathlib import Path
import socket
for relative in ('.docker/run/docker.sock', 'podman/podman-machine-default-api.sock'):
    with socket.socket(socket.AF_UNIX) as sock:
        sock.bind(str(Path.home() / relative))
PY
uname() { echo Darwin; }
id() { case $1 in -u) echo 501;; -g) echo 20;; *) return 98;; esac; }
stat() { [[ $1 == -f && $2 == %Lp ]] && command stat -c %a "$3"; }
curl() {
    : > data/owner-8080-synthetic.txt
    chmod "${mock_mode:-600}" data/owner-8080-synthetic.txt
    echo ok
}
docker() {
    case $* in
        'context inspect --format {{.Endpoints.docker.Host}}') echo "${endpoint_mock:-unix://$HOME/.docker/run/docker.sock}" ;;
        'info --format {{.OperatingSystem}}') echo 'Docker Desktop' ;;
        'compose -f compose.yaml up '* )
            [[ $CASKHEAD_UID:$CASKHEAD_GID == 501:20 && $* == "compose -f compose.yaml up $flags --wait --wait-timeout 60" ]] || return 99
            echo up >> "$HOME/events" ;;
        *) return 97 ;;
    esac
}
podman() {
    if [[ $1 == machine ]]; then
        [[ $* == 'machine inspect --format {{.State}}:{{.Rootful}}:{{.ConnectionInfo.PodmanSocket.Path}} podman-machine-default' ]] || return 98
        echo "${machine_mock:-running:false:${TMPDIR}podman/podman-machine-default-api.sock}"
        return
    fi
    [[ $1 == --url && $2 == "unix://${TMPDIR}podman/podman-machine-default-api.sock" ]] || return 96
    shift 2
    case $1 in
        info) echo true ;;
        build) echo build >> "$HOME/events" ;;
        network) if [[ $2 == inspect ]]; then echo bridge:owner; fi ;;
        run)
            [[ $* == *'--publish 127.0.0.1:8080:8080 --pull never'* && $* == *'--userns keep-id:uid=501,gid=20 --user 501:20'* && $* == *"--volume $PWD/data:/data localhost/caskhead-owner:local container-serve --owner" ]] || return 95
            echo run >> "$HOME/events" ;;
        stop) [[ $2 == caskhead-owner ]] && echo stop >> "$HOME/events" ;;
        *) return 97 ;;
    esac
}
export -f uname id stat curl docker podman
export flags=--build
bash bootstrap-docker.sh
export flags='--no-build --pull never'
bash bootstrap-docker.sh --no-build
bash bootstrap-podman.sh
bash bootstrap-podman.sh --stop
bash bootstrap-podman.sh --no-build
for bad in unix:///tmp/other.sock ssh://remote.invalid; do
    if endpoint_mock=$bad bash bootstrap-docker.sh --no-build; then exit 1; fi
done
for bad in running:true:unknown stopped:false:unknown running:false:/tmp/other.sock; do
    if machine_mock=$bad bash bootstrap-podman.sh --no-build; then exit 1; fi
done
if CONTAINER_HOST=ssh://remote.invalid bash bootstrap-podman.sh --no-build; then exit 1; fi
if mock_mode=644 bash bootstrap-docker.sh --no-build; then exit 1; fi
if mock_mode=644 bash bootstrap-podman.sh --no-build; then exit 1; fi
chmod 755 data
if bash bootstrap-docker.sh --no-build; then exit 1; fi
if bash bootstrap-podman.sh --no-build; then exit 1; fi
[[ $(< "$HOME/events") == $'up\nup\nbuild\nrun\nstop\nrun\nup\nrun' ]]
