#!/usr/bin/env bash
# Simulate the Darwin command surface on Linux, not a Desktop engine test.
set -euo pipefail
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
export HOME="$scratch" TMPDIR="$scratch/" BASH_COMPAT=3.2
unset DOCKER_HOST DOCKER_CONTEXT CONTAINER_HOST CONTAINER_CONNECTION
mkdir -p "$HOME/.docker/run" "$HOME/podman" "$HOME/Zip folder"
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

for relative in ('.docker/run/docker.sock', 'podman/podman-machine-default-api.sock'):
    with socket.socket(socket.AF_UNIX) as sock:
        sock.bind(str(Path.home() / relative))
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
    if [[ $1 == machine ]]; then
        [[ $* == 'machine inspect --format {{.State}}:{{.Rootful}}:{{.ConnectionInfo.PodmanSocket.Path}} podman-machine-default' ]] || return 98
        echo "${machine_mock:-running:false:${TMPDIR}podman/podman-machine-default-api.sock}"
        return
    fi
    [[ $1 == --url && $2 == "unix://${TMPDIR}podman/podman-machine-default-api.sock" ]] || return 96
    shift 2
    case $1 in
        info) echo true ;;
        build) echo build >> "$HOME/events" ;;
        network) if [[ $2 == inspect ]]; then echo bridge:owner; fi ;;
        run)
            [[ $* == *'--publish 127.0.0.1:8080:8080 --pull never'* && $* == *'--userns keep-id:uid=501,gid=20 --user 501:20'* && $* == *"--volume $PWD/data:/data localhost/caskhead-owner:local container-serve --owner" ]] || return 95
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
for bad in running:true:unknown stopped:false:unknown running:false:/tmp/other.sock; do
    if machine_mock=$bad bash bootstrap-podman.sh --no-build; then exit 1; fi
done
if CONTAINER_HOST=ssh://remote.invalid bash bootstrap-podman.sh --no-build; then exit 1; fi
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
[[ $(< "$HOME/events") == $'up\nup\nbuild\nrun\nstop\nrun\nup\nrun\nrun' ]]
