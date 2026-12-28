#!/usr/bin/env bash
# Run in a fresh Linux network namespace with only loopback, e.g. a Nix sandbox.
set -euo pipefail
# Nix's non-interactive Bash lacks compgen. Count actual matches only.
shopt -s nullglob
unset CASKHEAD_UI
binary=${1:?expected path to packaged caskhead}
if [[ $(awk -F: 'NR > 2 {gsub(/ /, "", $1); print $1}' /proc/net/dev) != lo ]]; then
    echo 'Offline check requires only loopback' >&2
    exit 1
fi

tmp=$(mktemp -d)
cleanup() {
    if [[ -n ${server:-} ]]; then
        kill -KILL "$server" 2>/dev/null || true
        wait "$server" 2>/dev/null || true
    fi
    rm -rf "$tmp"
}
trap cleanup EXIT

start_and_stop() {
    : >"$tmp/listen"
    "$binary" serve --data-dir "$tmp/data" --port 0 "$@" 2>"$tmp/listen" &
    server=$!
    for ((i=0; i<100; i++)); do
        if grep -q '^Listening on ' "$tmp/listen"; then break; fi
        kill -0 "$server" 2>/dev/null || break
        sleep 0.1
    done
    read -r _ _ url <"$tmp/listen" || { echo 'No startup message' >&2; exit 1; }
    echo "Checking $url"
    [[ $url =~ ^http://127\.0\.0\.1:[0-9]+/healthz$ ]]
    response=$(curl --noproxy '*' --fail --silent --show-error --max-time 3 "$url")
    test "$response" = ok
    local login=404 account=404 asset=404
    local files=("$tmp/data"/owner-*.txt)
    if [[ ${1:-} == --owner ]]; then
        login=200
        account=401
        if [[ ${CASKHEAD_UI:-} != legacy ]]; then asset=401; fi
        if (( ${#files[@]} != 1 )) || [[ ! -s ${files[0]} ]]; then
            echo 'Expected one nonempty owner file with opt-in' >&2
            exit 1
        fi
    elif (( ${#files[@]} )); then
        echo 'Unexpected owner file without opt-in' >&2
        exit 1
    fi
    local owner=${url%/healthz}/owner
    test "$(curl --noproxy '*' -sS --max-time 3 -o /dev/null -w '%{http_code}' "$owner/login")" = "$login"
    test "$(curl --noproxy '*' -sS --max-time 3 -o /dev/null -w '%{http_code}' "$owner")" = "$account"
    # The redesign asset route must exist but deny anonymous reads, and be absent in legacy mode.
    test "$(curl --noproxy '*' -sS --max-time 3 -o /dev/null -w '%{http_code}' "$owner/ui/assets/owner.js")" = "$asset"
    kill -TERM "$server"
    wait "$server"
    unset server
    files=("$tmp/data"/owner-*.txt)
    if (( ${#files[@]} )); then
        echo 'Unused sign-in file left after normal shutdown' >&2
        exit 1
    fi
}

db=$tmp/data/caskhead.sqlite3
start_and_stop
test -s "$db"
sqlite3 "$db" "INSERT INTO distillery(id, name) VALUES (zeroblob(16), 'Offline fixture');"
start_and_stop
test "$(sqlite3 -readonly "$db" 'SELECT name FROM distillery WHERE id = zeroblob(16)')" = 'Offline fixture'
start_and_stop --owner
CASKHEAD_UI=legacy start_and_stop --owner
test "$(sqlite3 -readonly "$db" 'PRAGMA integrity_check')" = ok
echo 'Offline loopback health, graceful shutdown, SQLite restart, owner opt-in and UI fallback passed'
