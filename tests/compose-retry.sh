#!/usr/bin/env bash
# Exercise the smoke script's failure paths without starting a Docker daemon.
set -euo pipefail
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
export scratch

# Stand in for the CLI, including the shape checked before the image build.
docker() {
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
sleep() { [[ $1 == 30 ]]; }
export -f docker sleep

check() {
    export diagnostic=$1
    : > "$scratch/attempts"
    local status=0
    bash tests/compose-smoke.sh > "$scratch/log" 2>&1 || status=$?
    [[ $status == 47 && $(wc -l < "$scratch/attempts") == "$2" ]]
    grep -Fq "::error::Compose $3 (exit 47)" "$scratch/log"
}

transient='failed to fetch token: timeout'
check "failed to solve: $transient" 2 'registry unavailable'
check "warning: $transient"$'\nfailed to solve: process cargo build failed' 1 'build failed'
check "failed to authorize: $transient" 1 'registry access'
check $'ERROR: failed to read dockerfile\n'"$transient" 1 'build failed'
check "warning: $transient" 1 'build failed'
check $'401 Unauthorized\n'"$transient" 1 'registry access'
check $'error: could not compile package\n'"$transient" 1 'build failed'
check $'429 Too Many Requests\n'"$transient" 1 'registry rate limit'
