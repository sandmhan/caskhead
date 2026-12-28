#!/usr/bin/env bash
# Stage the Arch package twice without installing or launching anything.
set -euo pipefail
startdir=$(cd "$(dirname "$0")/../packaging/arch" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
srcdir="$tmp/src"
pkgdir="$tmp/pkg"
export HOME="$tmp/home"
mkdir -p "$srcdir/target/release" "$HOME/.local/share/caskhead/photos"
printf 'fictional' > "$HOME/.local/share/caskhead/photos/example.png"
cp -a "$HOME" "$tmp/before"
source "$startdir/PKGBUILD"
[[ " ${makedepends[*]} " == *' nodejs-lts-krypton '* ]] || { echo 'Expected build-only Node.js 24' >&2; exit 1; }
[[ " ${depends[*]} " != *' nodejs'* ]] || { echo 'Unexpected Node.js runtime dependency' >&2; exit 1; }
for revision in old new; do
    printf '%s' "$revision" > "$srcdir/target/release/caskhead"
    package
    cmp "$srcdir/target/release/caskhead" "$pkgdir/usr/bin/caskhead"
    test -x "$pkgdir/usr/bin/caskhead-desktop"
    test -x "$pkgdir/usr/lib/caskhead/caskhead-window"
    cmp "$startdir/../../desktop/linux.py" "$pkgdir/usr/lib/caskhead/linux.py"
    test -f "$pkgdir/usr/share/applications/caskhead.desktop"
    test -f "$pkgdir/usr/share/icons/hicolor/scalable/apps/caskhead.svg"
    test -f "$pkgdir/usr/share/licenses/caskhead/LICENSE"
    test "$(find "$pkgdir" ! -type d | wc -l)" -eq 7
    diff -r "$tmp/before" "$HOME"
done
