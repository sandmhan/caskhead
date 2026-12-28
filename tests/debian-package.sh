#!/usr/bin/env bash
# Exercise native packaging and dpkg lifecycle without compiling or opening Caskhead.
set -euo pipefail
export LC_ALL=C
# dpkg checks for ldconfig and start-stop-daemon even with no maintainer scripts.
export PATH="$PATH:/usr/sbin:/sbin"
repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
test -x "$repo/packaging/debian/build.sh" || { echo 'Debian package builder missing' >&2; exit 1; }
for tool in dpkg dpkg-deb dpkg-query dpkg-shlibdeps desktop-file-validate; do
    command -v "$tool" >/dev/null || { echo "Missing package test tool: $tool" >&2; exit 1; }
done
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT

# Replace the build toolchain; dpkg and its resolver run normally on Debian/Ubuntu.
mkdir "$tmp/bin"
cat >"$tmp/bin/node" <<'SH'
#!/bin/sh
set -eu
test "$*" = --version
printf '%s\n' "${TEST_NODE_VERSION:-v24.0.0}"
SH
cat >"$tmp/bin/cargo" <<'SH'
#!/bin/sh
set -eu
test "$CASKHEAD_DESKTOP_HELPER" = /usr/lib/caskhead/caskhead-window
test "$#" -eq 9
test "$1 $2 $3 $4 $5 $6 $7 $8" = 'build --locked --release --features ocr --bin caskhead --target'
mkdir -p "$CARGO_TARGET_DIR/$9/release"
cp /usr/bin/true "$CARGO_TARGET_DIR/$9/release/caskhead"
SH
chmod +x "$tmp/bin/node" "$tmp/bin/cargo"

if PATH="$tmp/bin:$PATH" TEST_NODE_VERSION=v22.0.0 \
    bash "$repo/packaging/debian/build.sh" "$tmp/out" >"$tmp/old-node.log" 2>&1; then
    echo 'Builder accepted an unsupported Node.js version' >&2
    exit 1
fi
grep -Fq 'Build requires Node.js 24' "$tmp/old-node.log"
test ! -e "$tmp/out"

arch=$(dpkg --print-architecture)
export HOME="$tmp/root/home/test" XDG_DATA_HOME="$tmp/root/home/test/xdg"
export CASKHEAD_DATA_DIR="$tmp/root/home/test/custom"
for collection in "$HOME/.local/share/caskhead" "$XDG_DATA_HOME/caskhead" "$CASKHEAD_DATA_DIR"; do
    mkdir -p "$collection/photos"
    printf 'synthetic database marker\n' >"$collection/caskhead.sqlite3"
    printf 'synthetic photo marker\n' >"$collection/photos/sample.png"
done
cp -a "$HOME" "$tmp/original-home"
assert_collection_unchanged() {
    diff -r -- "$tmp/original-home" "$HOME"
    diff -u <(find "$tmp/original-home" -printf '%m %T@ %P\n' | sort) \
        <(find "$HOME" -printf '%m %T@ %P\n' | sort)
}

version=$(python3 -I -c 'import sys, tomllib; print(tomllib.load(sys.stdin.buffer)["package"]["version"])' <"$repo/Cargo.toml")
version=${version%%+*}
version=${version/-/\~}
for revision in 1 2; do
    PATH="$tmp/bin:$PATH" TEST_NODE_VERSION=v24.0.0 \
        bash "$repo/packaging/debian/build.sh" "$tmp/out" "$revision"
    deb="$tmp/out/caskhead_${version}-${revision}_${arch}.deb"
    test "$(dpkg-deb -f "$deb" Package)" = caskhead
    test "$(dpkg-deb -f "$deb" Version)" = "$version-$revision"
    test "$(dpkg-deb -f "$deb" Architecture)" = "$arch"
    depends=$(dpkg-deb -f "$deb" Depends)
    [[ $depends != *nodejs* ]]
    for dependency in libc6 python3 python3-gi gir1.2-glib-2.0 gir1.2-gtk-3.0 gir1.2-soup-3.0 gir1.2-webkit2-4.1 gsettings-desktop-schemas bubblewrap xdg-dbus-proxy; do
        [[ ", $depends, " == *", $dependency,"* || ", $depends, " == *", $dependency ("* ]]
    done
    dpkg-deb -e "$deb" "$tmp/control"
    test "$(find "$tmp/control" -mindepth 1 -maxdepth 1 -printf '%f\n' | sort)" = $'control\nmd5sums'
    dpkg-deb -x "$deb" "$tmp/extracted"
    (
        cd "$tmp/extracted"
        test "$(find . ! -type d -printf '%p\n' | LC_ALL=C sort)" = './usr/bin/caskhead
./usr/bin/caskhead-desktop
./usr/lib/caskhead/caskhead-window
./usr/lib/caskhead/linux.py
./usr/share/applications/caskhead.desktop
./usr/share/doc/caskhead/copyright
./usr/share/icons/hicolor/scalable/apps/caskhead.svg'
        cmp usr/bin/caskhead /usr/bin/true
        test -x usr/bin/caskhead-desktop
        test -x usr/lib/caskhead/caskhead-window
        cmp usr/lib/caskhead/linux.py "$repo/desktop/linux.py"
        desktop-file-validate usr/share/applications/caskhead.desktop
        grep -Fx 'Exec=/usr/bin/caskhead-desktop' usr/share/applications/caskhead.desktop
        grep -Fx 'Terminal=false' usr/share/applications/caskhead.desktop
        grep -Fx 'Icon=caskhead' usr/share/applications/caskhead.desktop
    )
done

# Operate only on the temporary root and database. Dependency resolution is not
# part of this fixture; no runtime packages are installed or scripts executed.
mkdir -p "$tmp/root/var/lib/dpkg"
dpkg_cmd=(dpkg --root="$tmp/root" --force-not-root --force-depends)
for revision in 1 2; do
    "${dpkg_cmd[@]}" --install "$tmp/out/caskhead_${version}-${revision}_${arch}.deb"
    installed=$(dpkg-query --admindir="$tmp/root/var/lib/dpkg" -W -f='${Version}' caskhead)
    test "$installed" = "$version-$revision"
    test -x "$tmp/root/usr/bin/caskhead-desktop"
    assert_collection_unchanged
done
"${dpkg_cmd[@]}" --purge caskhead
test ! -e "$tmp/root/usr/bin/caskhead"
test ! -e "$tmp/root/usr/share/applications/caskhead.desktop"
assert_collection_unchanged
echo 'Debian package structure and synthetic collection retention passed'
