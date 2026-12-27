#!/usr/bin/env bash
# Build a native binary package without installing it or opening a collection.
set -euo pipefail
umask 022
export LC_ALL=C

fail() { printf '%s\n' "$*" >&2; exit 1; }
(( $# <= 2 )) || fail 'Usage: build.sh [OUT_DIR [DEBIAN_REVISION]]'
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
repo=$(cd -- "$here/../.." && pwd -P)
out=$(realpath -m -- "${1:-$repo/target/debian}")
revision=${2:-1}
[[ $revision =~ ^[1-9][0-9]*$ ]] || fail 'Debian revision must be a positive integer'
for tool in dpkg dpkg-deb dpkg-shlibdeps readelf cargo python3 node; do
    command -v "$tool" >/dev/null || fail "Missing build tool: $tool (use a native Debian/Ubuntu build host)"
done
[[ $(node --version) == v24.* ]] || fail 'Build requires Node.js 24 to embed the owner UI'

arch=$(dpkg --print-architecture)
case "$arch" in
    amd64) target=x86_64-unknown-linux-gnu; loader=/lib64/ld-linux-x86-64.so.2 ;;
    arm64) target=aarch64-unknown-linux-gnu; loader=/lib/ld-linux-aarch64.so.1 ;;
    *) fail "Unsupported Debian architecture: $arch" ;;
esac
upstream=$(python3 -I -c 'import sys, tomllib; print(tomllib.load(sys.stdin.buffer)["package"]["version"])' <"$repo/Cargo.toml")
# Debian sorts ~ before stable; Cargo's build metadata does not affect ordering.
upstream=${upstream%%+*}
version=${upstream/-/\~}-$revision
dpkg --validate-version "$version"

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
stage=$work/package
(
    cd -- "$repo"
    # The helper's fixed system path is embedded in the Rust binary, not set at launch.
    unset LIBSQLITE3_SYS_USE_PKG_CONFIG
    export CASKHEAD_DESKTOP_HELPER=/usr/lib/caskhead/caskhead-window
    export CARGO_TARGET_DIR="$work/target"
    cargo build --locked --release --features ocr --bin caskhead --target "$target"
)
binary=$work/target/$target/release/caskhead
program_headers=$(readelf -lW "$binary")
[[ $program_headers == *"[Requesting program interpreter: $loader]"* ]] || fail 'Expected a native glibc executable'
dynamic=$(readelf -dW "$binary")
[[ $dynamic != *'(RPATH)'* && $dynamic != *'(RUNPATH)'* ]] || fail 'Packaged binary must not use an embedded library search path'

install -Dm755 "$binary" "$stage/usr/bin/caskhead"
install -Dm755 "$here/caskhead-desktop" "$stage/usr/bin/caskhead-desktop"
install -Dm755 "$here/caskhead-window" "$stage/usr/lib/caskhead/caskhead-window"
install -Dm644 "$repo/desktop/linux.py" "$stage/usr/lib/caskhead/linux.py"
install -Dm644 "$here/caskhead.desktop" "$stage/usr/share/applications/caskhead.desktop"
install -Dm644 "$here/caskhead.svg" "$stage/usr/share/icons/hicolor/scalable/apps/caskhead.svg"
install -Dm644 "$repo/LICENSE" "$stage/usr/share/doc/caskhead/copyright"

# dpkg-shlibdeps requires a source control file in its working directory.
mkdir -p "$work/debian" "$stage/DEBIAN"
printf 'Source: caskhead\n\nPackage: caskhead\nArchitecture: any\n' >"$work/debian/control"
substvars=$(cd -- "$work" && dpkg-shlibdeps -O -e"$stage/usr/bin/caskhead")
case "$substvars" in
    shlibs:Depends=?*) shlibs=${substvars#shlibs:Depends=} ;;
    *) fail 'No native library dependencies were resolved' ;;
esac
size=$(du -sk -- "$stage/usr" | cut -f1)
cat >"$stage/DEBIAN/control" <<EOF
Package: caskhead
Version: $version
Architecture: $arch
Maintainer: Caskhead contributors <sandmhan@users.noreply.github.com>
Section: utils
Priority: optional
Installed-Size: $size
Depends: $shlibs, python3, python3-gi, gir1.2-glib-2.0 (>= 2.84), gir1.2-gtk-3.0, gir1.2-soup-3.0, gir1.2-webkit2-4.1 (>= 2.40), gsettings-desktop-schemas, bubblewrap, xdg-dbus-proxy
Homepage: https://github.com/sandmhan/caskhead
Description: private local whiskey cellar manager
 Caskhead opens your collection in a private desktop window and stores it
 locally. Installation does not start a service or create a collection.
EOF
# Keep package-manager integrity metadata scoped to the installed application.
(cd -- "$stage" && find usr -type f -print0 | sort -z | xargs -0 md5sum >DEBIAN/md5sums)

mkdir -p -- "$out"
archive=caskhead_${version}_${arch}.deb
dpkg-deb --root-owner-group --build "$stage" "$work/$archive"
mv -- "$work/$archive" "$out/$archive"
printf '%s\n' "$out/$archive"
