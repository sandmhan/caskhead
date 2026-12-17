#!/usr/bin/env bash
# Linux: start the loopback health service, not the native owner UI.
set -euo pipefail
cd -- "$(dirname -- "$0")"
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
umask 077
mkdir -p data
if [[ ! -O data || ! -w data || $(stat -c %a data) != 700 ]]; then
    echo 'Expected a writable, private ./data directory owned by you (mode 700).' >&2
    exit 1
fi
CASKHEAD_UID=$(id -u)
CASKHEAD_GID=$(id -g)
export CASKHEAD_UID CASKHEAD_GID
docker compose -f compose.yaml up "${image[@]}" --wait --wait-timeout 60
health=$(curl --noproxy '*' --fail --silent --show-error --max-time 5 http://127.0.0.1:8080/healthz)
if [[ $health != ok ]]; then
    echo 'Unexpected response from the local health service.' >&2
    exit 1
fi
echo ok
