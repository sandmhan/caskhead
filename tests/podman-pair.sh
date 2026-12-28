#!/usr/bin/env bash
# #204: bash tests/podman-pair.sh on a disposable native Linux runner with
# local rootless Podman, a full checkout, jq, Python 3 and loopback 8080 free.
# Synthetic trial images only. No publication or in-place downgrade.
set -euo pipefail
umask 077
old=28dd5dc97e0722390db6094b5fb06a2b7ac94669
new=0eff768018f26cedd62adfa686b79290c6980a79
[[ $# == 0 && $EUID != 0 && $(uname -s) == Linux ]]
[[ -z ${CONTAINER_HOST:-} && -z ${CONTAINER_CONNECTION:-} ]]
case $(uname -m) in
    x86_64) platform=linux/amd64 ;;
    aarch64) platform=linux/arm64 ;;
    *) exit 1 ;;
esac
git merge-base --is-ancestor "$old" "$new"
unset CASKHEAD_UI CASKHEAD_CATALOG DOCKER_DEFAULT_PLATFORM
# Never stream build diagnostics, container logs, HTTP bodies or sign-in paths.
exec 3>&1 >/dev/null 2>&1
p=(podman --remote=false)
tmp=$(mktemp -d /tmp/caskhead-pair-XXXXXXXXXXXX)
name=${tmp##*/}
name=${name,,}
work=$tmp/work
rollback=$work/recovery
phase=preflight
network=
cid=
tags=()
cleanup() {
    local status=$? tag
    trap - EXIT
    set +e
    if [[ -n $cid ]]; then "${p[@]}" rm -f "$cid" || status=1; fi
    if [[ -n $network ]]; then "${p[@]}" network rm "$network" || status=1; fi
    for tag in "${tags[@]}"; do "${p[@]}" image rm "$tag" || status=1; done
    rm -rf -- "$tmp" || status=1
    if ((status)); then echo "Rootless Podman pair failed: $phase or cleanup" >&3
    else echo 'Rootless Podman pair passed: native OCI reloads, upgrade readback and offline rollback' >&3; fi
    exit "$status"
}
trap cleanup EXIT
trap 'exit 1' INT TERM

unused() {
    # Exit 1 means absent; engine errors are not permission to reuse a name.
    if "${p[@]}" "$1" exists "$2"; then return 1; else [[ $? == 1 ]]; fi
}
[[ $("${p[@]}" info --format '{{.Host.Security.Rootless}}') == true ]]
unused network "$name"
unused container "$name"
mkdir -p "$work/data" "$rollback"
declare -A images
for rev in "$old" "$new"; do
    phase="build and reload ${rev:0:8}"
    echo "$phase" >&3
    mkdir "$tmp/$rev"
    git archive "$rev" | tar -x -C "$tmp/$rev"
    tag="localhost/$name:${rev:0:8}"
    unused image "$tag"
    "${p[@]}" build --tag "$tag" "$tmp/$rev"
    tags+=("$tag")
    images[$rev]=$("${p[@]}" image inspect --format '{{.Id}}' "$tag")
    [[ -n ${images[$rev]} ]]
    "${p[@]}" save --format oci-archive -o "$tmp/image.tar" "$tag"
    "${p[@]}" image rm "$tag"
    unused image "$tag"
    "${p[@]}" load -i "$tmp/image.tar"
    rm "$tmp/image.tar"
    [[ $("${p[@]}" image inspect --format '{{.Id}} {{.Os}}/{{.Architecture}}' "$tag") == "${images[$rev]} $platform" ]]
done
[[ ${images[$old]} != "${images[$new]}" ]]

phase='dedicated bridge'
"${p[@]}" network create --driver bridge "$name"
network=$name
[[ $("${p[@]}" network inspect --format '{{.Driver}}' "$network") == bridge ]]
user="$EUID:$(id -g)"
run=("${p[@]}" run --pull never --userns keep-id --user "$user" --read-only
     --read-only-tmpfs=false --cap-drop ALL --security-opt no-new-privileges)

# Mirror the Linux launcher's restrictions with private names and no --replace.
# Keep the stopped container just long enough to check graceful exit.
owner() {
    local rev=$1 root=$2 action=$3
    local -a ui=()
    if [[ $action == recreated ]]; then ui=(--env CASKHEAD_UI=legacy); fi
    phase="${rev:0:8} $action"
    echo "$phase" >&3
    mkdir -p "$root/frontend/owner"
    cp "$tmp/$rev/frontend/owner/manifest.json" "$root/frontend/owner/"
    [[ $(stat -c '%a:%u' "$root/data") == "700:$EUID" ]]
    python3 -IB - <<'PY'
import socket
with socket.socket() as probe:
    probe.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    probe.bind(('127.0.0.1', 8080))
PY
    cid=$("${run[@]}" --detach --name "$name" --network "$network" --publish 127.0.0.1:8080:8080 \
        --volume "$root/data:/data:Z" "${ui[@]}" "${images[$rev]}" container-serve --owner)
    "${p[@]}" inspect --type container "$cid" | jq -e --arg image "${images[$rev]}" \
        --arg data "$root/data" --arg user "$user" --arg network "$network" '
        .[0] | .Image == $image and .Config.User == $user and .HostConfig.ReadonlyRootfs and
        .HostConfig.Privileged == false and (.NetworkSettings.Networks | keys == [$network]) and
        .NetworkSettings.Ports == {"8080/tcp":[{"HostIp":"127.0.0.1","HostPort":"8080"}]} and
        (.Mounts | length == 1 and .[0].Type == "bind" and .[0].Source == $data and .[0].Destination == "/data")'
    # Wait for this process's file before any authenticated HTTP exchange.
    local deadline=$((SECONDS + 60))
    until compgen -G "$root/data/owner-8080-*.txt" >/dev/null &&
          [[ $(curl -q --noproxy '*' -fsS --max-time 2 http://127.0.0.1:8080/healthz) == ok ]]; do
        ((SECONDS < deadline)) || return 1
        sleep 1
    done
    python3 -IB "$tmp/$rev/tests/container-owner-http.py" "$action" "$root" podman "$cid"
    "${p[@]}" stop "$cid"
    [[ $("${p[@]}" inspect --type container -f '{{.State.ExitCode}}' "$cid") == 0 ]]
    "${p[@]}" rm "$cid"
    cid=
}

owner "$old" "$work" populate
owner "$old" "$work" recreated # The old helper downloads the pre-upgrade ZIP here.
backup=$(sha256sum "$rollback/owner.zip")
state() { find "$1" -type f -print0 | sort -z | xargs -0 sha256sum; }
mv "$work/data" "$tmp/original"
original=$(state "$tmp/original")
cp -a "$tmp/original" "$work/data"
# 'restored' checks default-renderer readback with a fresh owner session.
owner "$new" "$work" restored
upgraded=$(state "$work/data")
[[ $(sha256sum "$rollback/owner.zip") == "$backup" ]]

phase='offline old-image recovery'
# Only the ZIP workspace is mounted. No owner process, credentials or network.
restore=("${run[@]}" --rm --network none -e TMPDIR=/recover -v "$rollback:/recover:Z"
         "${images[$old]}" restore /recover/owner.zip)
[[ $("${restore[@]}" --preview --json) == '{"verified":true}' ]]
[[ $("${restore[@]}" --to-new /recover/data --yes --json) == '{"restored":true}' ]]
cp "$work"/{previous-cookie,bottle,expected.png} "$rollback/"
owner "$old" "$rollback" restored
[[ $(state "$tmp/original") == "$original" && $(state "$work/data") == "$upgraded" ]]
[[ $(sha256sum "$rollback/owner.zip") == "$backup" ]]
