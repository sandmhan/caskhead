#!/usr/bin/env bash
# Linux: use local rootless Podman directly, independent of Compose providers.
set -euo pipefail
cd -- "$(dirname -- "$0")"
if (( $# > 1 )) || { (( $# == 1 )) && [[ $1 != --no-build ]]; }; then
    echo 'Usage: ./bootstrap-podman.sh [--no-build]' >&2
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
podman=(podman --remote=false)
if [[ $("${podman[@]}" info --format '{{.Host.Security.Rootless}}') != true ]]; then
    echo 'Expected a local rootless Podman installation.' >&2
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
    --userns keep-id --user "$(id -u):$(id -g)" \
    --read-only --read-only-tmpfs=false --cap-drop ALL --security-opt no-new-privileges \
    --volume "$PWD/data:/data:Z" "$image" container-serve --owner >/dev/null

deadline=$((SECONDS + 60))
while (( SECONDS < deadline )); do
    if health=$(curl --noproxy '*' --fail --silent --max-time 1 http://127.0.0.1:8080/healthz) && [[ $health == ok ]]; then
        echo 'Open http://127.0.0.1:8080/owner/login and choose the newest owner-8080-*.txt in ./data (valid for five minutes after server start).' >&2
        echo ok
        exit 0
    fi
    sleep 1
done
echo 'Local health check timed out. Check podman ps or stop with podman stop caskhead-owner.' >&2
exit 1
