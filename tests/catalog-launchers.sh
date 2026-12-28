#!/usr/bin/env bash
# Synthetic local Linux launcher arguments only. No engine, service or real data.
set -euo pipefail
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
unset DOCKER_HOST CONTAINER_HOST CONTAINER_CONNECTION CASKHEAD_UI
cp bootstrap-{docker,podman}.sh catalog-path.sh "$scratch/"
cp tests/owner/synthetic-catalog.json "$scratch/demo catalog.json"
cd "$scratch"
export CASKHEAD_CATALOG="$scratch/demo catalog.json"
ln -s 'demo catalog.json' linked
mkdir -m 700 data
cp 'demo catalog.json' data/private.json
ln -s data alias
ln data/private.json second-link
cp 'demo catalog.json' data/single.json
docker() {
    case $1 in
        context) echo unix:///var/run/docker.sock ;;
        compose) [[ $* == 'compose -f compose.yaml -f compose.catalog.yaml up --no-build --pull never --wait --wait-timeout 60' ]] || return 98
            echo docker >> called ;;
        *) return 99 ;;
    esac
}
podman() {
    case $2 in
        info) echo true ;;
        network) if [[ $3 == inspect ]]; then echo bridge:owner; fi ;;
        run) while (( $# > 4 )); do
                 if [[ $1 == --volume && $2 == "$CASKHEAD_CATALOG:/catalog.json:ro" && $3 == --env && $4 == CASKHEAD_CATALOG=/catalog.json ]]; then
                     echo podman >> called
                     return 0
                 fi
                 shift
             done
             return 98 ;;
        *) return 99 ;;
    esac
}
curl() { echo ok; }
export -f docker podman curl
for engine in docker podman; do
    for bad in 'demo catalog.json' "$scratch" "$scratch/linked" "$scratch/missing" \
            "$scratch/data/single.json" "$scratch/alias/single.json" "$scratch/second-link"; do
        if CASKHEAD_CATALOG=$bad bash "bootstrap-$engine.sh" --no-build 2>error; then exit 1; fi
        grep -q CASKHEAD_CATALOG error
    done
    bash "bootstrap-$engine.sh" --no-build
    test "$(<called)" = "$engine"
    rm called
done
