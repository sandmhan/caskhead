#!/usr/bin/env bash
# #204: bash tests/oci-pair.sh from a full checkout on an isolated hosted Linux
# runner with local Docker Engine, Buildx, Compose v2, jq and port 8080 free.
# Trial builds only. No publication, live directories or in-place downgrade.
set -euo pipefail
umask 077
old=28dd5dc97e0722390db6094b5fb06a2b7ac94669
new=0eff768018f26cedd62adfa686b79290c6980a79
[[ $# == 0 && $EUID != 0 && $(uname -s) == Linux ]]
git merge-base --is-ancestor "$old" "$new"
[[ -z ${DOCKER_HOST:-} && -z ${DOCKER_CONTEXT:-} && $(docker context show) == default ]]
[[ $(docker context inspect --format '{{.Endpoints.docker.Host}}') == unix:///var/run/docker.sock ]]
case $(uname -m) in
    x86_64) platform=linux/amd64 ;;
    aarch64) platform=linux/arm64 ;;
    *) exit 1 ;;
esac
unset CASKHEAD_UI CASKHEAD_CATALOG DOCKER_DEFAULT_PLATFORM COMPOSE_FILE COMPOSE_PROFILES
export COMPOSE_DISABLE_ENV_FILE=1 CASKHEAD_UID=$EUID CASKHEAD_GID
CASKHEAD_GID=$(id -g)
# Keep build output, launch filenames, container logs and session state private.
exec 3>&1 >/dev/null 2>&1
tmp=$(mktemp -d /tmp/caskhead-pair-XXXXXXXXXXXX)
project=${tmp##*/}
project=${project,,}
work=$tmp/work
compose=()
tags=()
phase=preflight
cleanup() {
    local status=$? tag
    trap - EXIT
    set +e
    if ((${#compose[@]})); then "${compose[@]}" down || status=1; fi
    for tag in "${tags[@]}"; do docker image rm "$tag" || status=1; done
    rm -rf -- "$tmp" || status=1
    if ((status)); then echo "OCI pair failed: $phase or cleanup" >&3
    else echo 'OCI pair passed: two native images, upgrade readback and isolated rollback' >&3; fi
    exit "$status"
}
trap cleanup EXIT
trap 'exit 1' INT TERM
label="label=com.docker.compose.project=$project"
containers=$(docker ps -aq --filter "$label")
networks=$(docker network ls -q --filter "$label")
[[ -z $containers && -z $networks ]]
mkdir -p "$work/data" "$work/recovery"

declare -A images
for rev in "$old" "$new"; do
    phase="build and reload ${rev:0:8}"
    echo "$phase" >&3
    mkdir "$tmp/$rev"
    git archive "$rev" | tar -x -C "$tmp/$rev"
    tag="localhost/$project:${rev:0:8}"
    existing=$(docker image ls -q --filter "reference=$tag")
    [[ -z $existing ]]
    docker buildx build --builder default --load --tag "$tag" "$tmp/$rev"
    tags+=("$tag")
    images[$rev]=$(docker image inspect -f '{{.Id}}' "$tag")
    docker image save -o "$tmp/image.tar" "$tag"
    docker image rm "$tag"
    docker image load -i "$tmp/image.tar"
    rm "$tmp/image.tar"
    [[ $(docker image inspect -f '{{.Id}} {{.Os}}/{{.Architecture}}' "$tag") == "${images[$rev]} $platform" ]]
done
[[ ${images[$old]} != "${images[$new]}" ]]

# Use each revision's own manifest and HTTP helper. 'restored' is also the
# default-renderer reopen check: fresh login, projection, photo and tasting.
owner() {
    local rev=$1 root=$2 action=$3 cid
    phase="${rev:0:8} $action"
    echo "$phase" >&3
    mkdir -p "$root/frontend/owner"
    cp "$tmp/$rev/frontend/owner/manifest.json" "$root/frontend/owner/"
    cp "$tmp/$rev/compose.yaml" "$root/compose.yaml"
    printf 'services:\n  caskhead:\n    image: localhost/%s:%s\n' "$project" "${rev:0:8}" > "$root/image.yaml"
    compose=(docker compose -p "$project" -f "$root/compose.yaml" -f "$root/image.yaml")
    "${compose[@]}" up --no-build --pull never --wait --wait-timeout 60
    cid=$("${compose[@]}" ps -q caskhead)
    docker inspect "$cid" | jq -e --arg image "${images[$rev]}" --arg data "$root/data" '
        .[0] | .Image == $image and .HostConfig.ReadonlyRootfs and
        .NetworkSettings.Ports == {"8080/tcp":[{"HostIp":"127.0.0.1","HostPort":"8080"}]} and
        (.Mounts | length == 1 and .[0].Type == "bind" and .[0].Source == $data and .[0].Destination == "/data")'
    python3 -IB "$tmp/$rev/tests/container-owner-http.py" "$action" "$root" docker "$cid"
    "${compose[@]}" stop
    [[ $(docker inspect -f '{{.State.ExitCode}}' "$cid") == 0 ]]
    "${compose[@]}" down
    compose=()
}

owner "$old" "$work" populate
# The existing legacy recreation check downloads the pre-upgrade owner ZIP.
CASKHEAD_UI=legacy owner "$old" "$work" recreated
rollback=$work/recovery
backup=$(sha256sum "$rollback/owner.zip")
# Preserve the stopped original; upgrade a copy at the same Compose bind path.
state() { find "$1" -type f -print0 | sort -z | xargs -0 sha256sum; }
mv "$work/data" "$tmp/original"
original=$(state "$tmp/original")
cp -a "$tmp/original" "$work/data"
owner "$new" "$work" restored
[[ $(sha256sum "$rollback/owner.zip") == "$backup" ]]

phase='isolated old-image restore'
# No upgraded data mount. The old server below only sees this new directory.
upgraded=$(state "$work/data")
restore=(docker run --rm --network none --pull never --read-only --cap-drop ALL
    --security-opt no-new-privileges --user "$CASKHEAD_UID:$CASKHEAD_GID" -e TMPDIR=/recover
    -v "$rollback:/recover:Z" "${images[$old]}" restore /recover/owner.zip)
[[ $("${restore[@]}" --preview --json) == '{"verified":true}' ]]
[[ $("${restore[@]}" --to-new /recover/data --yes --json) == '{"restored":true}' ]]
cp "$work"/{previous-cookie,bottle,expected.png} "$rollback/"
owner "$old" "$rollback" restored
[[ $(state "$tmp/original") == "$original" && $(state "$work/data") == "$upgraded" ]]
[[ $(sha256sum "$rollback/owner.zip") == "$backup" ]]
