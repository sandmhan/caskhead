#!/usr/bin/env bash
# Linux: bash tests/output-alias-smoke.sh /absolute/path/to/caskhead
# Requires unprivileged user namespaces and util-linux. All mounts are private.
set -euo pipefail
binary=${1:?expected absolute path to caskhead}
unshare -Urnmpf --kill-child bash -es -- "$binary" <<'ISOLATED'
set -uo pipefail
umask 077
ip link set lo up
mount -t tmpfs tmpfs /tmp
cd /tmp
mkdir live alias outside live/nested
mount --bind live alias
"$1" serve --port 0 --data-dir alias 2>startup &
server=$!
trap 'kill "$server" 2>/dev/null || true' EXIT
for ((i=0; i<100; i++)); do
    if grep -q '^Listening on ' startup; then break; fi
    sleep 0.1
done
grep -q '^Listening on ' startup
kill -TERM "$server"
wait "$server"
trap - EXIT

for kind in csv json backup; do
    if [[ $kind == backup ]]; then
        args=(backup)
    else
        args=(export --format "$kind")
    fi
    "$1" "${args[@]}" --data-dir alias --output "outside/$kind"
    test -s "outside/$kind"
    for pair in 'alias live' 'live alias'; do
        read -r source dest <<<"$pair"
        for parent in "$dest" "$dest/nested"; do
            status=0
            "$1" "${args[@]}" --data-dir "$source" --output "$parent/$kind" 2>errors || status=$?
            if [[ $status != 1 || -e $parent/$kind ]]; then
                echo "Unexpected $kind result for bind alias $parent (exit $status)" >&2
                exit 1
            fi
        done
    done
done
echo 'CSV, JSON and ZIP refused live directory aliases and their descendants'
ISOLATED
