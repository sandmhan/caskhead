#!/usr/bin/env bash
# Linux CI; build from the committed tree, never mount the developer's ./data.
set -Eeuo pipefail
# Public job annotations must identify the failed check without echoing
# commands, environment values, Docker diagnostics or temporary paths.
trap 'printf "::error file=tests/compose-smoke.sh,line=%d::Compose smoke failed (exit %d)\n" "$LINENO" "$?" >&2' ERR
tmp=$(mktemp -d)
project="caskhead-${tmp##*.}"
compose=(docker compose -p "${project,,}" -f "$tmp/compose.yaml")
cleanup() {
    if [[ -n ${offline:-} ]]; then docker rm -f "$offline" >/dev/null || true; fi
    if [[ -n ${started:-} ]]; then "${compose[@]}" down --rmi local || true; fi
    rm -rf "$tmp"
}
trap cleanup EXIT
git archive HEAD | tar -x -C "$tmp"
mkdir -m 700 "$tmp/data"
export CASKHEAD_UID CASKHEAD_GID
CASKHEAD_UID=$(id -u)
CASKHEAD_GID=$(id -g)
test "$CASKHEAD_UID" != 0
"${compose[@]}" config --format json | jq -e --arg data "$tmp/data" '
    .services.caskhead |
    (.ports | length == 1 and .[0].host_ip == "127.0.0.1" and
        .[0].published == "8080" and .[0].target == 8080) and
    (.volumes | length == 1 and .[0].type == "bind" and
        .[0].source == $data and .[0].target == "/data")'
started=1
# Use the same local BuildKit cache for Compose and the decoder's shared build stage.
# Retry only a transient base-image lookup, never a compiler or test failure.
# Keep BuildKit output in the ordinary job log, not in public annotations.
transient='failed to (resolve source metadata|fetch (anonymous |oauth )?token).*( 50[0234]([[:space:]]|$)|timeout|connection reset)'
for attempt in 1 2; do
    if "${compose[@]}" build --builder default 2>&1 | tee "$tmp/build.log"; then
        break
    else
        status=$?
    fi
    # Earlier diagnostics can veto a retry but must never enable one.
    last=$(tail -n 1 "$tmp/build.log")
    reason='build failed'
    if grep -Eiq '429 Too Many Requests|toomanyrequests|pull rate limit' "$tmp/build.log"; then
        reason='registry rate limit'
    elif grep -Eiq 'failed to authorize|unauthorized|denied|forbidden| (401|403)([[:space:]]|$)' "$tmp/build.log"; then
        reason='registry access'
    elif grep -Eiq 'cargo (build|test)|could not compile|manifest unknown|not found|invalid checksum' "$tmp/build.log"; then
        reason='build failed'
    elif grep -Eiq 'warning:' <<< "$last" ||
         grep -Ei 'error:|failed to |fatal:' "$tmp/build.log" | grep -Eiv "$transient" >/dev/null; then
        reason='build failed'
    elif grep -Eiq "$transient" <<< "$last"; then
        reason='registry unavailable'
        if [[ $attempt == 1 ]]; then
            echo '::warning::Compose registry unavailable; retrying build once in 30 seconds' >&2
            sleep 30
            continue
        fi
    elif grep -Eiq 'failed to (resolve source metadata|load metadata for)' <<< "$last"; then
        reason='image metadata lookup failed'
    elif grep -Eiq 'cannot connect to the docker daemon|failed to dial|no builder' "$tmp/build.log"; then
        reason='builder unavailable'
    fi
    printf '::error::Compose %s (exit %d)\n' "$reason" "$status" >&2
    exit "$status"
done
# Never export the decoder test image or run it with user data.
docker buildx build --builder default --target decoder-test --output=type=cacheonly "$tmp"
start_and_stop() {
    "${compose[@]}" up --no-build --pull never -d --wait --wait-timeout 60
    local cid
    cid=$("${compose[@]}" ps -q caskhead)
    docker inspect "$cid" | jq -e --arg user "$CASKHEAD_UID:$CASKHEAD_GID" '
        .[0] | .State.Health.Status == "healthy" and .Config.User == $user and
        .NetworkSettings.Ports == {"8080/tcp":[{"HostIp":"127.0.0.1","HostPort":"8080"}]}'
    test "$(curl --noproxy '*' -fsS --max-time 5 http://127.0.0.1:8080/healthz)" = ok
    test "$(curl --noproxy '*' -sS --max-time 5 -H 'Host: untrusted.invalid' -o /dev/null -w '%{http_code}' http://127.0.0.1:8080/healthz)" = 400
    image=$(docker inspect -f '{{.Image}}' "$cid")
    "${compose[@]}" stop
    test "$(docker inspect -f '{{.State.ExitCode}}' "$cid")" = 0
    "${compose[@]}" down
}
start_and_stop
db=$tmp/data/caskhead.sqlite3
test -s "$db"
test "$(stat -c %u "$db")" = "$CASKHEAD_UID"
sqlite3 "$db" "INSERT INTO distillery(id, name) VALUES (zeroblob(16), 'Compose fixture');"
start_and_stop
check_row() {
    test "$(sqlite3 -readonly "$db" 'SELECT name FROM distillery WHERE id = zeroblob(16)')" = 'Compose fixture'
    test "$(sqlite3 -readonly "$db" 'PRAGMA integrity_check')" = ok
}
check_row
# No published ports or external connectivity; probe the same image from within.
offline=$(docker run -d --network none --read-only --cap-drop ALL \
    --user "$CASKHEAD_UID:$CASKHEAD_GID" -v "$tmp/data:/data" "$image" container-serve)
test "$(docker inspect -f '{{.HostConfig.NetworkMode}}' "$offline")" = none
for ((i=0; i<60; i++)); do
    if [[ $(docker inspect -f '{{.State.Health.Status}}' "$offline") == healthy ]]; then break; fi
    sleep 1
done
test "$(docker inspect -f '{{.State.Health.Status}}' "$offline")" = healthy
docker stop "$offline"
test "$(docker inspect -f '{{.State.ExitCode}}' "$offline")" = 0
check_row
echo 'Compose loopback, Host rejection, restart persistence and offline health passed'
