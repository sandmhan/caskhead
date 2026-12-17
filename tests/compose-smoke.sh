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
test ! -e "$tmp/data"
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
# Build exactly once. Diagnostic text can inform a public hint, never decide
# whether to retry or pass. Keep raw BuildKit output in the ordinary job log.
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
start_and_stop() {
    # Use the archived launcher twice with the image built above. Its project
    # must match the isolated project used for build, inspection and cleanup.
    COMPOSE_PROJECT_NAME="${project,,}" "$tmp/bootstrap-docker.sh" --no-build
    test "$(stat -c '%a:%u' "$tmp/data")" = "700:$CASKHEAD_UID"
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
