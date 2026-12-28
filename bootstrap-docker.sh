#!/usr/bin/env bash
# Docker Desktop for Mac or local Linux Engine. Host loopback only.
set -euo pipefail
cd -- "$(dirname "$0")"
if (( $# == 0 )); then
    image=(--build)
elif (( $# == 1 )) && [[ $1 == --no-build ]]; then
    image=(--no-build --pull never)
else
    echo 'Usage: ./bootstrap-docker.sh [--no-build]' >&2
    exit 2
fi
if (( EUID == 0 )) || [[ -L data ]]; then
    echo 'Use a regular account and a non-symlink data directory.' >&2
    exit 1
fi
# Publishing on a remote daemon's loopback would expose the wrong host.
endpoint=$(docker context inspect --format '{{.Endpoints.docker.Host}}')
if [[ $endpoint != unix:///* || ${DOCKER_HOST:-$endpoint} != "$endpoint" ]]; then
    echo 'Use a local Docker Engine with a Unix socket.' >&2
    exit 1
fi
umask 077
mkdir -p data
if [[ $(uname -s) == Darwin ]]; then
    socket=$HOME/.docker/run/docker.sock
    if [[ $endpoint != "unix://$socket" || ! -S $socket || ! -O $socket ||
          $(docker info --format '{{.OperatingSystem}}') != 'Docker Desktop' ]]; then
        echo 'Start Docker Desktop and use its local desktop-linux context.' >&2
        exit 1
    fi
    mode=$(stat -f %Lp data)
else
    mode=$(stat -c %a data)
fi
if [[ ! -O data || ! -w data || $mode != 700 ]]; then
    echo 'Expected a writable, private ./data directory owned by you (mode 700).' >&2
    exit 1
fi
CASKHEAD_UID=$(id -u)
CASKHEAD_GID=$(id -g)
export CASKHEAD_UID CASKHEAD_GID
compose=(-f compose.yaml)
if [[ -n ${CASKHEAD_CATALOG:-} ]]; then
    if [[ $(uname -s) != Linux || $CASKHEAD_CATALOG != /* || $CASKHEAD_CATALOG == *:* ||
          -L $CASKHEAD_CATALOG || ! -f $CASKHEAD_CATALOG || ! -r $CASKHEAD_CATALOG ]]; then
        echo 'CASKHEAD_CATALOG needs an absolute, readable, non-symlink file on Linux (no colon).' >&2
        exit 1
    fi
    compose+=(-f compose.catalog.yaml)
fi
docker compose "${compose[@]}" up "${image[@]}" --wait --wait-timeout 60
health=$(curl --noproxy '*' --fail --silent --show-error --max-time 5 http://127.0.0.1:8080/healthz)
if [[ $health != ok ]]; then
    echo 'Unexpected response from the local health service.' >&2
    exit 1
fi
if [[ $(uname -s) == Darwin ]]; then
    for file in data/owner-8080-*.txt; do
        if [[ ! -f $file || -L $file || ! -O $file || ! -r $file || $(stat -f %Lp "$file") != 600 ]]; then
            echo 'No private sign-in file available. Stop Compose, check Home folder sharing and reopen.' >&2
            exit 1
        fi
    done
fi
echo 'Open http://127.0.0.1:8080/owner/login and choose the newest owner-8080-*.txt in ./data (valid for five minutes after server start).' >&2
echo ok
