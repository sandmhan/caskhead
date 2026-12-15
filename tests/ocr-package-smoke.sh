#!/usr/bin/env bash
# Linux Nix sandbox: bash tests/ocr-package-smoke.sh default|ocr BINARY
set -euo pipefail
umask 077

fail() { printf 'OCR package smoke: %s\n' "$1" >&2; exit 1; }

[[ $# -eq 2 && ( $1 == default || $1 == ocr ) ]] || fail 'expected variant and executable'
variant=$1
app=$2
[[ $(awk -F: 'NR > 2 {gsub(/ /, "", $1); print $1}' /proc/net/dev) == lo ]] ||
    fail 'offline check requires only loopback'

tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
data="$tmp/synthetic-private-store"
engine="$tmp/synthetic-private-engine path"
models="$tmp/synthetic-private-model path"

serve() {
    local binary=$1
    shift
    # Bound a regressed startup.
    timeout -k 1s 5s "$binary" serve --port 0 "$@"
}

assert_no_store() {
    [[ ! -e $data && ! -L $data ]] || fail "$1 initialized the data directory"
}

serve "$app" --data-dir "$data" --help >"$tmp/help" 2>&1 || fail "$variant serve --help failed"
assert_no_store "$variant serve --help"
for flag in --tesseract --tessdata; do
    if [[ $variant == default ]]; then
        if grep -Fq -- "$flag" "$tmp/help"; then fail "default help advertises $flag"; fi
    else
        grep -Eq -- "^[[:blank:]]+$flag([[:blank:]]|$)" "$tmp/help" ||
            fail "OCR help is missing the $flag option"
    fi
done

reject() {
    local binary=$1 scenario=$2 status=0
    shift 2
    serve "$binary" "$@" >"$tmp/stdout" 2>"$tmp/stderr" || status=$?
    assert_no_store "$scenario"
    # Never echo the captured output, even when the redaction check fails.
    if grep -Fq -- 'synthetic-private-' "$tmp/stdout" "$tmp/stderr"; then
        fail "$scenario disclosed a private path"
    fi
    [[ $status -eq 2 ]] || fail "$scenario expected usage exit 2 (got $status)"
    grep -Fq -- 'serve --help' "$tmp/stderr" || fail "$scenario missing usage diagnostic"
}

if [[ $variant == default ]]; then
    reject "$app" 'default with --tesseract' --data-dir "$data" --tesseract "$engine"
    reject "$app" 'default with --tessdata' --data-dir "$data" "--tessdata=$models"
    echo 'Offline default package OCR exclusion and path redaction passed'
    exit 0
fi
ocr=$app
reject "$ocr" 'OCR without LAN opt-in' --data-dir "$data" --tesseract "$engine" "--tessdata=$models"

# Isolate missing and relative paths from missing LAN flags. An empty data
# directory override stops an unexpectedly valid parse before storage or bind;
# reject still requires the OCR usage diagnostic, not a data directory error.
lan=(--data-dir '' --owner --lan 192.168.1.10:8081 --accept-plaintext)
reject "$ocr" 'OCR with only --tesseract' "${lan[@]}" --tesseract "$engine"
reject "$ocr" 'OCR with only --tessdata' "${lan[@]}" "--tessdata=$models"
reject "$ocr" 'OCR with relative engine path' "${lan[@]}" --tesseract 'synthetic-private-relative/engine' "--tessdata=$models"
reject "$ocr" 'OCR with relative model path' "${lan[@]}" --tesseract "$engine" '--tessdata=synthetic-private-relative/models'

echo 'Offline package OCR help, opt-in rejection and path redaction passed'
