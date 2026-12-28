#!/usr/bin/env bash
# Linux CI; build from the committed tree, never mount the developer's ./data.
set -Eeuo pipefail
# Public job annotations must identify the failed check without echoing
# commands, environment values, Docker diagnostics or temporary paths.
trap 'printf "::error file=tests/compose-smoke.sh,line=%d::Compose smoke failed (exit %d)\n" "$LINENO" "$?" >&2' ERR
engine=${1:-docker}
if (( $# > 2 )) || [[ $engine != docker && $engine != podman ]]; then
    echo 'Usage: bash tests/compose-smoke.sh [docker|podman] [amd64|arm64]' >&2
    exit 2
fi
test "$(uname -s)" = Linux
host_machine=$(uname -m)
case "$host_machine" in
    x86_64) host_arch=amd64 ;;
    aarch64) host_arch=arm64 ;;
    *) printf 'Unsupported Linux runner architecture: %s\n' "$host_machine" >&2; exit 2 ;;
esac
expected_arch=${2-$host_arch}
if [[ $host_arch != "$expected_arch" ]]; then
    printf 'Expected native Linux %s, got %s.\n' "$expected_arch" "$host_arch" >&2
    exit 2
fi
umask 077
tmp=$(mktemp -d)
project="caskhead-${tmp##*.}"
compose=(docker compose -p "${project,,}" -f "$tmp/compose.yaml")
podman_name=caskhead-owner
podman_image=localhost/caskhead-owner:local
docker_archive_tag=localhost/caskhead-owner:local
cli=("$engine")
run_options=(--read-only --cap-drop ALL --security-opt no-new-privileges --pull never)
label=
if [[ $engine == podman ]]; then
    cli+=(--remote=false)
    run_options+=(--userns keep-id --read-only-tmpfs=false)
    label=:Z
fi
cleanup() {
    if [[ -n ${offline:-} ]]; then "${cli[@]}" rm -f "$offline" >/dev/null || true; fi
    if [[ -n ${started:-} ]]; then
        if [[ $engine == docker ]]; then
            "${compose[@]}" down --rmi local || true
            if [[ ${docker_archive_tagged:-} == 1 ]]; then docker image rm "$docker_archive_tag" || true; fi
        else
            "${cli[@]}" rm -f "$podman_name" >/dev/null 2>&1 || true
            "${cli[@]}" network rm "$podman_name" >/dev/null 2>&1 || true
            "${cli[@]}" image rm "$podman_image" >/dev/null 2>&1 || true
        fi
    fi
    rm -rf "$tmp"
}
trap cleanup EXIT
git archive HEAD | tar -x -C "$tmp"
test ! -e "$tmp/data"
# Exercise the default with no override, independent of the caller's shell.
unset CASKHEAD_UI CASKHEAD_CATALOG
export CASKHEAD_UID CASKHEAD_GID
CASKHEAD_UID=$(id -u)
CASKHEAD_GID=$(id -g)
test "$CASKHEAD_UID" != 0
run_options+=(--user "$CASKHEAD_UID:$CASKHEAD_GID")

build_docker() {
    "${compose[@]}" config --format json | jq -e --arg data "$tmp/data" '
        .services.caskhead |
        (.ports | length == 1 and .[0].host_ip == "127.0.0.1" and
            .[0].published == "8080" and .[0].target == 8080) and
        (.volumes | length == 1 and .[0].type == "bind" and
            .[0].source == $data and .[0].target == "/data")'
    started=1
    # Share the local BuildKit cache with the decoder target. Build once;
    # diagnostic text never decides whether to retry or pass.
    "${compose[@]}" build --builder default 2>&1 | tee "$tmp/build.log" || {
        status=$?
        reason='build failed'
        if grep -Eiq '(^|[[:space:]])429([[:space:]]|$)|toomanyrequests|pull rate limit' "$tmp/build.log"; then
            reason='registry rate limit'
        elif grep -Eiq 'failed to authorize|unauthorized|denied|forbidden| (401|403)([[:space:]]|$)' "$tmp/build.log"; then
            reason='registry access'
        elif grep -Eiq 'error\[E[0-9]+\]|cargo (build|test)|could not compile|failed to read dockerfile' "$tmp/build.log"; then
            reason='build failed'
        elif grep -Eiq 'cannot connect to the docker daemon|failed to dial|no builder|unknown flag' "$tmp/build.log"; then
            reason='builder unavailable'
        elif tail -n 1 "$tmp/build.log" | grep -Eiq '^(ERROR: )?(failed to solve: )?failed to (resolve source metadata|fetch (anonymous |oauth )?token|load metadata for)'; then
            reason='image metadata lookup failed'
        fi
        printf '::error::Compose %s (exit %d)\n' "$reason" "$status" >&2
        exit "$status"
    }
    # Never export the decoder test image or run it with user data.
    docker buildx build --builder default --target decoder-test --output=type=cacheonly "$tmp"
}

load_docker_archive() {
    local name existing
    name=$("${compose[@]}" config --images)
    test -n "$name"
    existing=$(docker image ls --quiet --filter "reference=$docker_archive_tag")
    test -z "$existing"
    built_image=$(docker image inspect --format '{{.Id}}' "$name")
    docker image tag "$name" "$docker_archive_tag"
    docker_archive_tagged=1
    mkdir "$tmp/artifact"
    docker image save --output "$tmp/artifact/caskhead.docker.tar" "$docker_archive_tag"
    (cd "$tmp/artifact" && sha256sum caskhead.docker.tar > SHA256SUMS)
    docker image rm "$name" "$docker_archive_tag"
    existing=$(docker image ls --quiet --filter "reference=$name" --filter "reference=$docker_archive_tag")
    test -z "$existing"
    (cd "$tmp/artifact" && sha256sum -c SHA256SUMS)
    docker image load --input "$tmp/artifact/caskhead.docker.tar"
    test "$(docker image inspect --format '{{.Id}}' "$docker_archive_tag")" = "$built_image"
    test "$(docker image inspect --format '{{.Os}}/{{.Architecture}}' "$docker_archive_tag")" = "linux/$expected_arch"
    # Match the recipient's private folder/project name without editing Compose.
    docker image tag "$docker_archive_tag" "$name"
}

podman_unused() {
    if "${cli[@]}" "$1" exists "$2"; then
        echo 'Use an isolated rootless Podman account with no existing Caskhead test resources.' >&2
        return 1
    else
        test "$?" = 1 # distinguish absence from an engine error
    fi
}

require_free_port() {
    python3 - <<'PY'
import socket
import sys
with socket.socket() as probe:
    probe.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    try:
        probe.bind(("127.0.0.1", 8080))
    except OSError:
        sys.exit("Run on an isolated Linux host with 127.0.0.1:8080 available.")
PY
}

wait_healthy() {
    local i
    for ((i=0; i<60; i++)); do
        # OCI has no Docker HEALTHCHECK field. Probe inside Podman, including
        # in the network-disabled run where no port is published.
        if [[ $engine == podman ]]; then
            # shellcheck disable=SC2016
            if "${cli[@]}" exec "$1" /bin/bash -ec '
                exec 3<>/dev/tcp/127.0.0.1/8080
                printf "GET /healthz HTTP/1.1\r\nHost: 127.0.0.1:8080\r\nConnection: close\r\n\r\n" >&3
                read -r proto status rest <&3
                test "$status" = 200'; then
                return
            fi
        elif "${cli[@]}" inspect "$1" | jq -e '
            .[0].State | (.Health.Status // .Healthcheck.Status) == "healthy"' >/dev/null; then
            return
        fi
        sleep 1
    done
    echo 'Container healthcheck did not become healthy.' >&2
    return 1
}

start_owner() {
    require_free_port
    if [[ $engine == docker ]]; then
        COMPOSE_PROJECT_NAME="${project,,}" "$tmp/bootstrap-docker.sh" --no-build
        cid=$("${compose[@]}" ps -q caskhead)
    else
        started=1
        "$tmp/bootstrap-podman.sh" "$@"
        cid=$("${cli[@]}" inspect --type container "$podman_name" | jq -er '.[0].Id // .[0].ID')
    fi
    test -n "$cid"
    wait_healthy "$cid"
    test "$(stat -c '%a:%u' "$tmp/data")" = "700:$CASKHEAD_UID"
    local metadata network
    metadata=$("${cli[@]}" inspect "$cid")
    jq -e --arg user "$CASKHEAD_UID:$CASKHEAD_GID" --arg data "$tmp/data" --arg ui "${CASKHEAD_UI:-}" \
        --arg catalog "${CASKHEAD_CATALOG:-}" '
        .[0] | .Config.User == $user and .Config.Cmd == ["container-serve", "--owner"] and
        ([.Config.Env[] | select(startswith("CASKHEAD_UI="))] ==
            (if $ui == "" then [] else ["CASKHEAD_UI=" + $ui] end)) and
        .HostConfig.Privileged == false and .HostConfig.ReadonlyRootfs == true and
        .NetworkSettings.Ports == {"8080/tcp":[{"HostIp":"127.0.0.1","HostPort":"8080"}]} and
        ([.Config.Env[] | select(startswith("CASKHEAD_CATALOG="))] ==
            (if $catalog == "" then [] else ["CASKHEAD_CATALOG=/catalog.json"] end)) and
        (.Mounts | any(.Type == "bind" and .Source == $data and .Destination == "/data") and
            (if $catalog == "" then length == 1 else length == 2 and
                any(.Type == "bind" and .Source == $catalog and .Destination == "/catalog.json" and .RW == false) end))
    ' <<< "$metadata"
    network=$(jq -er '.[0].NetworkSettings.Networks | keys | select(length == 1) | .[0]' <<< "$metadata")
    test "$network" != bridge # must not use Docker's shared default bridge
    "${cli[@]}" network inspect "$network" | jq -e '.[0] | (.Driver // .driver) == "bridge"' >/dev/null
    # Check actual PID 1 restrictions and keep build tools out of the runtime.
    "${cli[@]}" exec "$cid" /bin/bash -ec '
        grep -Eq "^CapEff:[[:space:]]+0+$" /proc/1/status
        grep -Eq "^NoNewPrivs:[[:space:]]+1$" /proc/1/status
        ! command -v node >/dev/null && ! command -v npm >/dev/null'
    test "$(curl --noproxy '*' -fsS --max-time 5 http://127.0.0.1:8080/healthz)" = ok
    test "$(curl --noproxy '*' -sS --max-time 5 -H 'Host: untrusted.invalid' -o /dev/null -w '%{http_code}' http://127.0.0.1:8080/healthz)" = 400
    image=$(jq -er '.[0].Image' <<< "$metadata")
    # The launcher, recreation and restored copy must use the loaded artifact.
    test "$image" = "$built_image"
    test "$("${cli[@]}" exec "$cid" uname -m)" = "$host_machine"
}

stop_owner() {
    if [[ $engine == docker ]]; then
        "${compose[@]}" stop
        test "$(docker inspect -f '{{.State.ExitCode}}' "$cid")" = 0
        "${compose[@]}" down
    else
        "${cli[@]}" stop "$cid" # bootstrap runs with --rm
        local i
        for ((i=0; i<10; i++)); do
            if "${cli[@]}" container exists "$cid"; then
                sleep 1
            else
                test "$?" = 1 # absence, not a Podman failure
                return
            fi
        done
        echo 'Stopped Podman container was not automatically removed.' >&2
        return 1
    fi
}

restore_to_new() {
    local recovery=$1
    # No source collection mount; only the private recovery workspace is writable.
    local -a restore=("${cli[@]}" run --rm --network none "${run_options[@]}" -e TMPDIR=/recover
        -v "$recovery:/recover$label" "$image" restore /recover/owner.zip)
    test "$("${restore[@]}" --preview --json)" = '{"verified":true}'
    test "$("${restore[@]}" --to-new /recover/restored --yes --json)" = '{"restored":true}'
}

if [[ $engine == docker ]]; then
    build_docker
    load_docker_archive
    CASKHEAD_CATALOG="$tmp/tests/owner/synthetic-catalog.json" start_owner --no-build
else
    test "$("${cli[@]}" info --format '{{.Host.Security.Rootless}}')" = true
    # Launcher uses fixed names. Do not replace or clean up somebody else's instance.
    podman_unused container "$podman_name"
    podman_unused network "$podman_name"
    podman_unused image "$podman_image"
    # Build once in CI, then exercise the recipient path from a clean store.
    # Export the image, never a running container or its collection.
    started=1
    "${cli[@]}" build --tag "$podman_image" "$tmp"
    built_image=$("${cli[@]}" image inspect --format '{{.Id}}' "$podman_image")
    test -n "$built_image"
    mkdir "$tmp/artifact"
    "${cli[@]}" save --format oci-archive -o "$tmp/artifact/caskhead.oci.tar" "$podman_image"
    (cd "$tmp/artifact" && sha256sum caskhead.oci.tar > SHA256SUMS)
    "${cli[@]}" image rm "$podman_image"
    podman_unused image "$podman_image"
    (cd "$tmp/artifact" && sha256sum -c SHA256SUMS)
    "${cli[@]}" load -i "$tmp/artifact/caskhead.oci.tar"
    test "$("${cli[@]}" image inspect --format '{{.Id}}' "$podman_image")" = "$built_image"
    loaded_platform=$("${cli[@]}" image inspect --format '{{.Os}}/{{.Architecture}}' "$podman_image")
    printf 'Native runner: linux/%s; loaded OCI image: %s\n' "$host_arch" "$loaded_platform"
    test "$loaded_platform" = "linux/$expected_arch"
    CASKHEAD_CATALOG="$tmp/tests/owner/synthetic-catalog.json" start_owner --no-build
fi
first_cid=$cid
first_image=$image
python3 tests/container-owner-http.py populate "$tmp" "$engine" "$cid"
stop_owner

db=$tmp/data/caskhead.sqlite3
check_row() {
    test -s "$db"
    test "$(stat -c %u "$db")" = "$CASKHEAD_UID"
    test "$(sqlite3 -readonly "$db" 'SELECT name FROM distillery WHERE id = zeroblob(16)')" = 'Compose fixture'
    test "$(sqlite3 -readonly "$db" 'PRAGMA integrity_check')" = ok
}
# Preserve the original smoke test's independent on-disk persistence assertion.
test -s "$db"
test "$(stat -c %u "$db")" = "$CASKHEAD_UID"
sqlite3 "$db" "INSERT INTO distillery(id, name) VALUES (zeroblob(16), 'Compose fixture');"
mkdir "$tmp/recovery"
# Switch only the renderer on the same image and store, without rebuilding.
CASKHEAD_UI=legacy start_owner --no-build
test "$first_cid" != "$cid"
test "$first_image" = "$image"
python3 tests/container-owner-http.py recreated "$tmp" "$engine" "$cid"
stop_owner
check_row

# Probe health-only mode inside a genuinely network-disabled container using
# the same image and store. It must not expose owner routes or issue codes.
offline=$("${cli[@]}" run -d --network none "${run_options[@]}" \
    -v "$tmp/data:/data$label" "$image" container-serve)
test "$("${cli[@]}" inspect -f '{{.HostConfig.NetworkMode}}' "$offline")" = none
wait_healthy "$offline"
# $status is read by the shell inside the container.
# shellcheck disable=SC2016
"${cli[@]}" exec "$offline" /bin/bash -ec '
    exec 3<>/dev/tcp/127.0.0.1/8080
    printf "GET /owner/login HTTP/1.1\r\nHost: 127.0.0.1:8080\r\nConnection: close\r\n\r\n" >&3
    read -r proto status rest <&3
    test "$status" = 404'
"${cli[@]}" stop "$offline"
test "$("${cli[@]}" inspect -f '{{.State.ExitCode}}' "$offline")" = 0
"${cli[@]}" rm "$offline"
unset offline
if compgen -G "$tmp/data/owner-8080-*.txt" >/dev/null; then
    echo 'Health-only container left an owner sign-in file.' >&2
    exit 1
fi
check_row

# Recover the download from the HTTP drill with the same image, off-network.
restore_to_new "$tmp/recovery"
check_row
mv "$tmp/data" "$tmp/original-data"
mv "$tmp/recovery/restored" "$tmp/data"
start_owner --no-build
python3 tests/container-owner-http.py restored "$tmp" "$engine" "$cid"
stop_owner
check_row
if [[ ${CASKHEAD_BROWSER_SMOKE:-} == 1 ]]; then
    # Keep the full legacy controls/recovery regression on a separate fresh
    # store, then read the restored copy through the default redesign.
    mv "$tmp/data" "$tmp/http-restored-data"
    CASKHEAD_UI=legacy start_owner --no-build
    browser_cid=$cid
    node tests/browser/owner.cjs populate "$tmp/data"
    stop_owner
    CASKHEAD_UI=legacy start_owner --no-build
    test "$cid" != "$browser_cid"
    mkdir "$tmp/browser-recovery"
    node tests/browser/owner.cjs reopened "$tmp/data" "$tmp/browser-recovery/owner.zip"
    stop_owner

    # Keep the stopped original out of both the restore and the restored server.
    mv "$tmp/data" "$tmp/browser-original"
    cp -a "$tmp/browser-original" "$tmp/browser-before-restore"
    restore_to_new "$tmp/browser-recovery"
    mv "$tmp/browser-recovery/restored" "$tmp/data"
    CASKHEAD_UI=legacy start_owner --no-build
    restored_cid=$cid
    node tests/browser/owner.cjs restored "$tmp/data"
    stop_owner
    CASKHEAD_UI=legacy start_owner --no-build
    test "$cid" != "$restored_cid"
    node tests/browser/owner.cjs restored-reopened "$tmp/data"
    stop_owner
    start_owner --no-build
    node tests/browser/owner.cjs default-redesign "$tmp/data"
    stop_owner
    CASKHEAD_UI=legacy start_owner --no-build
    node tests/browser/owner.cjs fallback "$tmp/data"
    stop_owner
    # Compare all source files, including the database and photos, not just the edited field.
    diff -qr --no-dereference "$tmp/browser-before-restore" "$tmp/browser-original" >/dev/null
    echo 'Browser ZIP recovery: restored edit survived recreation; original unchanged.'
fi
mkdir -p target/container
mv "$tmp/artifact/"{caskhead.*.tar,SHA256SUMS} target/container/
printf '%s\n' "$engine loopback, owner workflow, recreation, offline health and backup recovery passed"
