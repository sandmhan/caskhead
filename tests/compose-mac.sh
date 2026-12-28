#!/usr/bin/env bash
# Simulate the Darwin command surface on Linux, not a Desktop engine test.
set -euo pipefail
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
export HOME="$scratch" TMPDIR="$scratch/" BASH_COMPAT=3.2
unset DOCKER_HOST DOCKER_CONTEXT CONTAINER_HOST CONTAINER_CONNECTION CASKHEAD_UI CASKHEAD_CATALOG
mkdir -p "$HOME/.docker/run" "$HOME/runtime #?% space/podman" "$HOME/Zip folder" \
    "$HOME/unsafe/podman" "$HOME/link" "$HOME/not-socket"
chmod 777 "$HOME/unsafe"
ln -s 'runtime #?% space' "$HOME/runtime-alias"
cp bootstrap-{docker,podman}.sh "$HOME/Zip folder/"
cd "$HOME/Zip folder"
gnu_stat=$(type -P stat)
export gnu_stat
# Emulate BSD stat only in this fixture. Leave GNU stat on PATH for Podman
# so an unqualified BSD-style invocation fails, as on a Mac with GNU first.
python3 - <<'PY'
from pathlib import Path
import socket

launcher = Path('bootstrap-podman.sh')
launcher.write_text(launcher.read_text().replace('/usr/bin/stat', '"$HOME/bsd-stat"'))

home = Path.home()
for relative in ('.docker/run/docker.sock', 'runtime #?% space/podman/podman-machine-default-api.sock',
                 'runtime #?% space/podman/cellar-test-api.sock', 'unsafe/podman/podman-machine-default-api.sock'):
    with socket.socket(socket.AF_UNIX) as sock:
        sock.bind(str(home / relative))
(home / 'link/podman-machine-default-api.sock').symlink_to(
    home / 'runtime #?% space/podman/podman-machine-default-api.sock')
(home / 'not-socket/podman-machine-default-api.sock').touch()
PY
uname() { echo Darwin; }
id() { case $1 in -u) echo 501;; -g) echo 20;; *) return 98;; esac; }
cat > "$HOME/bsd-stat" <<'SH'
#!/usr/bin/env bash
[[ $# == 3 && $1 == -f ]] || exit 1
raw=$("$gnu_stat" -c %f -- "$3") || exit 1
case $2 in
    %Lp) printf '%o\n' "$((0x$raw & 0777))" ;; # Apple's low field drops special bits.
    %Op) printf '%s%o\n' "${bsd_zero:-}" "0x$raw" ;;
    '%u:%Op')
        owner=$("$gnu_stat" -c %u -- "$3") || exit 1
        [[ $owner != "$EUID" ]] || owner=501
        printf '%s:%o\n' "$owner" "0x$raw" ;;
    *) exit 1 ;;
esac
SH
chmod 700 "$HOME/bsd-stat"
mkdir "$HOME/docker-bin"
ln -s ../bsd-stat "$HOME/docker-bin/stat"
run_docker() {
    # Only Docker still needs PATH-level BSD emulation.
    PATH="$HOME/docker-bin:$PATH" bash bootstrap-docker.sh "$@"
}
curl() {
    : > data/owner-8080-synthetic.txt
    chmod "${mock_mode:-600}" data/owner-8080-synthetic.txt
    echo ok
}
docker() {
    case $* in
        'context inspect --format {{.Endpoints.docker.Host}}') echo "${endpoint_mock:-unix://$HOME/.docker/run/docker.sock}" ;;
        'info --format {{.OperatingSystem}}') echo 'Docker Desktop' ;;
        'compose -f compose.yaml up '* )
            [[ $CASKHEAD_UID:$CASKHEAD_GID == 501:20 && $* == "compose -f compose.yaml up $flags --wait --wait-timeout 60" ]] || return 99
            echo up >> "$HOME/events" ;;
        *) return 97 ;;
    esac
}
podman() {
    local name=${test_machine:-podman-machine-default}
    if [[ $1 == machine ]]; then
        [[ $* == "machine inspect --format {{.Name}}|{{.State}}|{{.Rootful}}|{{with .ConnectionInfo.PodmanSocket}}{{.Path}}{{end}} -- $name" ]] || return 98
        [[ ${inspect_error:-0} == 0 ]] || return 1
        printf '%s|%s|%s|%s\n' "${inspect_name:-$name}" "${inspect_state:-running}" \
            "${inspect_rootful:-false}" "${inspect_socket-$HOME/runtime-alias/podman/$name-api.sock}"
        return
    fi
    [[ $1 == --url && $2 == "unix://$HOME/runtime%20%23%3F%25%20space/podman/$name-api.sock" ]] || return 96
    shift 2
    case $1 in
        info) [[ ${info_error:-0} == 0 ]] && echo "${host_rootless:-true}" ;;
        build) echo build >> "$HOME/events" ;;
        network) if [[ $2 == inspect ]]; then echo bridge:owner; fi ;;
        run)
            local renderer=''
            if [[ ${expect_legacy:-} == 1 ]]; then renderer=' --env CASKHEAD_UI=legacy'; fi
            [[ $* == *'--publish 127.0.0.1:8080:8080 --pull never'* && $* == *'--userns keep-id:uid=501,gid=20 --user 501:20'* && $* == *"--volume $PWD/data:/data$renderer localhost/caskhead-owner:local container-serve --owner" ]] || return 95
            echo run >> "$HOME/events" ;;
        stop) [[ $2 == caskhead-owner ]] && echo stop >> "$HOME/events" ;;
        *) return 97 ;;
    esac
}
export -f uname id curl docker podman
export flags=--build
run_docker
export flags='--no-build --pull never'
run_docker --no-build
mv data docker-data
bash bootstrap-podman.sh
[[ $(stat -c %a data) == 700 ]]
bash bootstrap-podman.sh --stop
bsd_zero=0 bash bootstrap-podman.sh --no-build
for bad in unix:///tmp/other.sock ssh://remote.invalid; do
    if endpoint_mock=$bad run_docker --no-build; then exit 1; fi
done
[[ $(bash bootstrap-podman.sh --machine-url) == "unix://$HOME/runtime%20%23%3F%25%20space/podman/podman-machine-default-api.sock" ]]
CASKHEAD_UI=legacy expect_legacy=1 test_machine=cellar-test bash bootstrap-podman.sh --machine cellar-test --no-build
test_machine=cellar-test bash bootstrap-podman.sh --machine cellar-test --stop
[[ $(test_machine=cellar-test bash bootstrap-podman.sh --machine cellar-test --machine-url) == "unix://$HOME/runtime%20%23%3F%25%20space/podman/cellar-test-api.sock" ]]
reject() {
    local message=$1
    shift
    if env "$@" bash bootstrap-podman.sh --no-build > "$HOME/failure" 2>&1; then exit 1; fi
    grep -Fq "$message" "$HOME/failure"
}
reject 'Unset CONTAINER_HOST' CONTAINER_HOST=ssh://remote.invalid
reject 'Unset CONTAINER_HOST' CONTAINER_CONNECTION=remote
reject 'Could not inspect local Podman Machine' inspect_error=1
reject 'is not running' inspect_state=stopped
reject 'is configured rootful' inspect_rootful=true
reject 'Unexpected machine inspection output' inspect_name=other
reject 'Unexpected machine inspection output' inspect_rootful=unknown
reject 'Unexpected machine inspection output' inspect_socket=$'/wrong\n/line'
reject 'did not report a machine-specific absolute Unix socket' inspect_socket=
reject 'did not report a machine-specific absolute Unix socket' inspect_socket=relative/podman-machine-default-api.sock
reject 'did not report a machine-specific absolute Unix socket' inspect_socket=ssh://example.invalid/podman-machine-default-api.sock
reject 'did not report a machine-specific absolute Unix socket' "inspect_socket=$HOME/.docker/run/docker.sock"
reject 'is a symbolic link' "inspect_socket=$HOME/link/podman-machine-default-api.sock"
reject 'is not a Unix socket' "inspect_socket=$HOME/not-socket/podman-machine-default-api.sock"
reject 'socket was not found' "inspect_socket=$HOME/podman-machine-default-api.sock"
reject 'socket directory is not trusted' "inspect_socket=$HOME/unsafe/podman/podman-machine-default-api.sock"
reject 'Could not connect to the local API socket' info_error=1
reject 'service did not report rootless mode' host_rootless=false
if bash bootstrap-podman.sh --machine '../other'; then exit 1; fi
if mock_mode=644 run_docker --no-build; then exit 1; fi
for bad_mode in 644 4600; do
    if mock_mode=$bad_mode bash bootstrap-podman.sh --no-build > "$HOME/failure" 2>&1; then exit 1; fi
    grep -Fq 'No private sign-in file available.' "$HOME/failure"
done
chmod 1700 data
if bsd_zero=0 bash bootstrap-podman.sh --no-build > "$HOME/failure" 2>&1; then exit 1; fi
grep -Fq './data has mode 1700; expected 700.' "$HOME/failure"
[[ $(stat -c %a data) == 1700 ]]
chmod 755 data
printf 'synthetic collection\n' > data/keep.txt
if run_docker --no-build; then exit 1; fi
if bash bootstrap-podman.sh --no-build > "$HOME/failure" 2>&1; then exit 1; fi
grep -Fq './data has mode 755; expected 700.' "$HOME/failure"
[[ $(stat -c %a data) == 755 && $(< data/keep.txt) == 'synthetic collection' ]]
chmod 500 data
if bash bootstrap-podman.sh --no-build > "$HOME/failure" 2>&1; then exit 1; fi
grep -Fq './data is not writable by your account.' "$HOME/failure"
chmod 700 data
[[ $(< "$HOME/events") == $'up\nup\nbuild\nrun\nstop\nrun\nrun\nstop\nup\nrun\nrun' ]]
