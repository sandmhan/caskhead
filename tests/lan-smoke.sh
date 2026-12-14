#!/usr/bin/env bash
# Linux native LAN smoke. The caller configures loopback in a fresh unshare -Urn.
# Requires iproute2, Python 3 (namespace ownership check) and curl.
set -euo pipefail
shopt -s nullglob
umask 077

fail() { echo "$*" >&2; exit 1; }

request() {
    # -q disables ~/.curlrc; use only the literal addresses in this namespace.
    curl -q --noproxy '*' --silent --connect-timeout 1 --max-time 3 "$@"
}

expect_status() {
    local expected=$1 url=$2 status
    shift 2
    status=$(request -o /dev/null -w '%{http_code}' "$@" "$url") || fail "Request failed: $url"
    [[ $status == "$expected" ]] || fail "Expected HTTP $expected for $url, got $status"
}

expect_closed() {
    local status=0
    request -o /dev/null "$1" || status=$?
    # A timeout or HTTP error does not demonstrate a closed listener.
    [[ $status == 7 ]] || fail "Expected connection failure after TERM: $1 (curl exit $status)"
}

check_binds() {
    # A wildcard listener could serve the expected routes, too. Inspect both
    # address families, and require exactly the two advertised listening sockets.
    ss -Hlnt "( sport = :${desktop##*:} or sport = :${lan##*:} )" |
        awk -v owner="${desktop#http://}" -v phone="$lan" '
            $4 == owner { desktop_count++ }
            $4 == phone { phone_count++ }
            END { exit !(NR == 2 && desktop_count == 1 && phone_count == 1) }
        ' || fail 'Expected only the loopback desktop and configured phone binds'
}

check_routes() {
    local response
    expect_status 200 "$desktop/healthz"
    response=$(request --fail "$desktop/healthz") && [[ $response == ok ]] || fail 'Desktop health check failed'
    expect_status 200 "$desktop/owner/login"
    expect_status 200 "$phone/mobile"
    expect_status 404 "$desktop/mobile"
    expect_status 404 "$phone/owner/login"
    expect_status 404 "$phone/healthz"
    expect_status 400 "$desktop/owner/login" -H 'Host: untrusted.invalid'
    expect_status 403 "$phone/mobile" -H 'Host: untrusted.invalid'
}

check_lifecycle() {
    local files=("$tmp/data"/owner-*.txt)
    # Check metadata only; never open the launch credential.
    if (( ${#files[@]} != 1 )) || [[ ! -s ${files[0]} ]]; then
        fail 'Expected one nonempty owner launch file'
    fi

    kill -TERM "$server" || fail 'Could not send TERM to caskhead'
    await_exit 200 || fail 'Caskhead did not stop after TERM'
    local status=0
    wait "$server" || status=$?
    unset server
    [[ $status == 0 ]] || fail "Caskhead did not exit cleanly after TERM (exit $status)"

    expect_closed "$desktop/healthz"
    expect_closed "$phone/mobile"
    files=("$tmp/data"/owner-*.txt)
    (( ${#files[@]} == 0 )) || fail 'Unused owner launch file left after shutdown'
}

require_namespace() {
    [[ $(uname -s) == Linux && $EUID == 0 ]] || fail 'Run in a Linux unshare -Urn namespace'
    # A one-ID root mapping is required, not host root or a shared network
    # namespace entered with only unshare -Ur. Verify the network's owner.
    awk '$1 == 0 && $3 == 1 { mapped = 1 } END { exit !(NR == 1 && mapped) }' /proc/self/uid_map ||
        fail 'Expected a single mapped root UID (unshare -Urn)'
    python3 -I -S - 2>/dev/null <<'PY' || fail 'Network namespace must be owned by this user namespace (unshare -Urn)'
import fcntl
import os

net = os.open('/proc/self/ns/net', os.O_RDONLY)
owner = fcntl.ioctl(net, 0xb701)  # Linux NS_GET_USERNS
raise SystemExit(not os.path.samestat(os.fstat(owner), os.stat('/proc/self/ns/user')))
PY
    [[ $(awk -F: 'NR > 2 {gsub(/ /, "", $1); print $1}' /proc/net/dev) == lo ]] ||
        fail 'LAN smoke requires only loopback'
    [[ -n $(ip -o link show dev lo up) ]] || fail 'Bring lo up before running LAN smoke'
    ip -o -4 addr show dev lo | awk -v addr="$lan_ip/32" '$4 == addr { found = 1 } END { exit !found }' ||
        fail "Configure $lan_ip/32 on lo before running LAN smoke"
}

await_exit() {
    local i
    for ((i=0; i<$1; i++)); do
        if ! kill -0 "$server" 2>/dev/null; then return 0; fi
        sleep 0.1
    done
    ! kill -0 "$server" 2>/dev/null
}

cleanup() {
    if [[ -n ${server:-} ]]; then
        kill -KILL "$server" 2>/dev/null || true
        if await_exit 20; then wait "$server" 2>/dev/null || true; fi
    fi
    rm -rf -- "$tmp"
}

startup_desktop() {
    # Emit only the known-safe desktop origin. Do not echo the startup log.
    LC_ALL=C awk -v phone="$phone/mobile" '
        /^Listening on http:\/\/127[.]0[.]0[.]1:[1-9][0-9]*\/healthz$/ {
            desktop = $3
            sub(/\/healthz$/, "", desktop)
        }
        !phone_seen && index($0, phone) {
            phone_seen = 1
            for (i = 1; i <= NF; i++) if ($i == phone) ordered = warned
        }
        /^Warning: unencrypted HTTP on trusted private Wi-Fi only\./ { warned = 1 }
        END { if (desktop && ordered) print desktop; else exit 1 }
    ' "$tmp/listen"
}

[[ $# == 1 ]] || fail 'Usage: bash tests/lan-smoke.sh /path/to/caskhead'
binary=$1
[[ $binary == */* ]] || binary=./$binary
[[ -f $binary && -x $binary ]] || fail 'Expected an executable native caskhead binary'
for tool in ip ss python3 curl; do
    command -v "$tool" >/dev/null || fail "Required tool missing: $tool"
done
lan_ip=192.168.1.10
lan=$lan_ip:8081
phone=http://$lan
require_namespace

tmp=$(mktemp -d)
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
: >"$tmp/listen"
"$binary" serve --owner --port 0 --lan "$lan" --accept-plaintext --data-dir "$tmp/data" \
    >/dev/null 2>"$tmp/listen" &
server=$!
for ((i=0; i<100; i++)); do
    if desktop=$(startup_desktop); then break; fi
    kill -0 "$server" 2>/dev/null || break
    sleep 0.1
done
[[ -n $desktop ]] || fail 'Expected desktop health URL and an unencrypted warning before the phone URL'
check_binds
check_routes
check_lifecycle
echo 'Native LAN startup warning, route isolation, Host rejection and graceful shutdown passed'
