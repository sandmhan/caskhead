#!/usr/bin/env bash
# Exercise build failure and launcher behavior without a container engine.
set -euo pipefail
unset CASKHEAD_CATALOG
bash tests/catalog-launchers.sh
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
export scratch

# Stand in for the CLI, including the shape checked before the image build.
docker() {
    if [[ $* == 'context inspect --format {{.Endpoints.docker.Host}}' ]]; then
        echo unix:///var/run/docker.sock
        return 0
    fi
    if [[ $* == "compose -f compose.yaml up ${docker_image_args:-} --wait --wait-timeout 60" ]]; then
        [[ $(stat -c %a data) == 700 && $CASKHEAD_UID == "$(id -u)" && $CASKHEAD_GID == "$(id -g)" ]] || return 98
        [[ ${CASKHEAD_UI:-default} == "${test_ui:-default}" ]] || return 98
        echo "docker-up:${CASKHEAD_UI:-default}" >> "$scratch/launches"
        return 0
    fi
    case ${6:-} in
        config)
            jq -n --arg data "${5%/*}/data" '{services:{caskhead:{
                ports:[{host_ip:"127.0.0.1",published:"8080",target:8080}],
                volumes:[{type:"bind",source:$data,target:"/data"}]}}}' ;;
        build)
            echo attempt >> "$scratch/attempts"
            printf '%s\n' "$diagnostic" >&2
            return 47 ;;
        down) return 0 ;;
        *) return 99 ;;
    esac
}
export -f docker

check() {
    export diagnostic=$1
    : > "$scratch/attempts"
    local status=0
    bash tests/compose-smoke.sh > "$scratch/log" 2>&1 || status=$?
    [[ $status == 47 && $(wc -l < "$scratch/attempts") == 1 ]]
    grep -Fq "::error::Compose $2 (exit 47)" "$scratch/log"
}

transient='failed to fetch token: timeout'
check "failed to solve: $transient" 'image metadata lookup failed'
check "warning: $transient"$'\nfailed to solve: process cargo build failed' 'build failed'
check "failed to authorize: $transient" 'registry access'
check $'ERROR: failed to read dockerfile\n'"$transient" 'build failed'
check "warning: $transient" 'build failed'
check "level=warning msg=\"$transient\"" 'build failed'
check $'HTTP/2 429\n'"$transient" 'registry rate limit'
check $'error[E0308]: mismatched types\n'"$transient" 'build failed'
check $'401 Unauthorized\n'"$transient" 'registry access'
check $'error: could not compile package\n'"$transient" 'build failed'
check $'429 Too Many Requests\n'"$transient" 'registry rate limit'

# Copy only the launchers into a synthetic checkout. Never touch live ./data.
launch="$scratch/launcher checkout"
mkdir "$launch"
cp bootstrap-docker.sh bootstrap-podman.sh "$launch/"

podman() {
    case "$*" in
        '--remote=false info --format {{.Host.Security.Rootless}}') echo "$test_rootless" ;;
        '--remote=false build --tag localhost/caskhead-owner:local .')
            echo podman-build >> "$scratch/launches"
            return "$test_build_status" ;;
        '--remote=false network inspect --format {{.Driver}}:{{.Labels.caskhead}} caskhead-owner')
            echo "${test_network:-bridge:owner}" ;;
        '--remote=false network create --ignore --driver bridge --label caskhead=owner caskhead-owner')
            echo podman-network >> "$scratch/launches" ;;
        *)
            [[ $(stat -c %a data) == 700 ]] || return 98
            local -a expected=(--remote=false run --detach --rm --name caskhead-owner
                --network caskhead-owner --publish 127.0.0.1:8080:8080 --pull never
                --userns keep-id --user "$(id -u):$(id -g)"
                --read-only --read-only-tmpfs=false --cap-drop ALL --security-opt no-new-privileges
                --volume "$PWD/data:/data:Z")
            if [[ ${test_ui:-default} == legacy ]]; then expected+=(--env CASKHEAD_UI=legacy); fi
            expected+=(localhost/caskhead-owner:local container-serve --owner)
            (( $# == ${#expected[@]} )) || return 99
            local arg
            for arg in "${expected[@]}"; do
                [[ $1 == "$arg" ]] || return 99
                shift
            done
            echo "podman-run:${test_ui:-default}" >> "$scratch/launches" ;;
    esac
}
curl() {
    [[ $* == "--noproxy * --fail --silent"*' http://127.0.0.1:8080/healthz' ]] || return 99
    printf '%s\n' "$test_health"
}
unset DOCKER_HOST CASKHEAD_UI
export -f docker podman curl
export test_health=ok test_rootless=true test_build_status=0 docker_image_args=--build

: > "$scratch/launches"
if DOCKER_HOST=tcp://remote.invalid bash "$launch/bootstrap-docker.sh" > "$scratch/log" 2>&1; then exit 1; fi
[[ $(bash "$launch/bootstrap-docker.sh") == ok ]]
export docker_image_args='--no-build --pull never'
[[ $(bash "$launch/bootstrap-docker.sh" --no-build) == ok ]]
[[ $(CASKHEAD_UI=legacy test_ui=legacy bash "$launch/bootstrap-docker.sh" --no-build) == ok ]]
if test_health=wrong bash "$launch/bootstrap-docker.sh" --no-build > "$scratch/log" 2>&1; then exit 1; fi
[[ $(< "$scratch/launches") == $'docker-up:default\ndocker-up:default\ndocker-up:legacy\ndocker-up:default' ]]

: > "$scratch/launches"
for option in --machine --machine-url; do
    args=("$option")
    if [[ $option == --machine ]]; then args+=(cellar); fi
    status=0
    bash "$launch/bootstrap-podman.sh" "${args[@]}" > "$scratch/log" 2>&1 || status=$?
    [[ $status == 2 && ! -s $scratch/launches ]]
done
[[ $(bash "$launch/bootstrap-podman.sh") == ok ]]
[[ $(bash "$launch/bootstrap-podman.sh" --no-build) == ok ]]
[[ $(CASKHEAD_UI=legacy test_ui=legacy bash "$launch/bootstrap-podman.sh" --no-build) == ok ]]
status=0
test_build_status=47 bash "$launch/bootstrap-podman.sh" > "$scratch/log" 2>&1 || status=$?
[[ $status == 47 ]]
if test_rootless=false bash "$launch/bootstrap-podman.sh" --no-build > "$scratch/log" 2>&1; then exit 1; fi
[[ $(< "$scratch/launches") == $'podman-build\npodman-network\npodman-run:default\npodman-network\npodman-run:default\npodman-network\npodman-run:legacy\npodman-build' ]]

if test_network=bridge:other bash "$launch/bootstrap-podman.sh" --no-build > "$scratch/log" 2>&1; then exit 1; fi
grep -Fq 'dedicated Caskhead bridge' "$scratch/log"

# Both launchers reject insecure directory modes and symlinks before launch.
: > "$scratch/launches"
chmod 755 "$launch/data"
for engine in docker podman; do
    if bash "$launch/bootstrap-$engine.sh" --no-build > "$scratch/log" 2>&1; then exit 1; fi
    case $engine in
        docker) grep -Fq 'private ./data directory' "$scratch/log" ;;
        podman) grep -Fq './data has mode 755; expected 700.' "$scratch/log" ;;
    esac
done
[[ $(stat -c %a "$launch/data") == 755 ]]
mv "$launch/data" "$launch/synthetic-data"
chmod 700 "$launch/synthetic-data"
ln -s synthetic-data "$launch/data"
for engine in docker podman; do
    if bash "$launch/bootstrap-$engine.sh" --no-build > "$scratch/log" 2>&1; then exit 1; fi
    grep -Fq 'non-symlink data directory' "$scratch/log"
done
test -L "$launch/data"
rm "$launch/data"
printf 'synthetic file\n' > "$launch/data"
if bash "$launch/bootstrap-podman.sh" --no-build > "$scratch/log" 2>&1; then exit 1; fi
grep -Fq './data exists but is not a directory.' "$scratch/log"
[[ $(< "$launch/data") == 'synthetic file' && ! -s $scratch/launches ]]
