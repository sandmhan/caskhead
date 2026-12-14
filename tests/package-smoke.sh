#!/usr/bin/env bash
# Run in a fresh Linux network namespace with only loopback, e.g. a Nix sandbox.
set -euo pipefail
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
    "$binary" serve --data-dir "$tmp/data" --port 0 2>"$tmp/listen" &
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
    kill -TERM "$server"
    wait "$server"
    unset server
}

db=$tmp/data/caskhead.sqlite3
start_and_stop
test -s "$db"
sqlite3 "$db" "INSERT INTO distillery(id, name) VALUES (zeroblob(16), 'Offline fixture');"
start_and_stop
test "$(sqlite3 -readonly "$db" 'SELECT name FROM distillery WHERE id = zeroblob(16)')" = 'Offline fixture'
test "$(sqlite3 -readonly "$db" 'PRAGMA integrity_check')" = ok
echo 'Offline loopback health, graceful shutdown and SQLite restart passed'
