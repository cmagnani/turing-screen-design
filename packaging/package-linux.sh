#!/usr/bin/env bash
set -euo pipefail

if [[ $# != 2 ]]; then
    printf 'Usage: %s <release-binary> <dpkg-shlibdeps-output>\n' "$0" >&2
    exit 2
fi

root=$(cd -- "$(dirname -- "$0")/.." && pwd)
binary=$(realpath -- "$1")
dependencies=$(sed -n 's/^shlibs:Depends=//p' "$2")
if [[ ! -x "$binary" || -z "$dependencies" ]]; then
    printf 'An executable and its Debian library dependencies are required.\n' >&2
    exit 2
fi
if ! LC_ALL=C readelf -h "$binary" | grep -q 'Machine:.*X86-64'; then
    printf 'This packaging recipe requires a Linux x86-64 executable.\n' >&2
    exit 2
fi

name=turing-screen-design
version=$(sed -n 's/^version = "\([0-9][0-9.]*\)"$/\1/p' "$root/Cargo.toml")
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    printf 'Expected a numeric major.minor.patch version in Cargo.toml.\n' >&2
    exit 2
fi

desktop=io.github.turingscreendesign.Editor.desktop
bundle="$name-$version-linux-x86_64"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
stage="$work/$bundle"
output="$work/output"
mkdir -- "$output"

desktop-file-validate "$root/packaging/$desktop"
install -Dm755 "$binary" "$stage/usr/bin/$name"
install -Dm644 "$root/packaging/$desktop" "$stage/usr/share/applications/$desktop"
install -Dm644 -t "$stage/usr/share/doc/$name" "$root"/README*.md
install -m644 "$root/packaging/INSTALL.md" "$stage/INSTALL.md"
tar --sort=name --owner=0 --group=0 --numeric-owner -czf "$output/$bundle.tgz" -C "$work" "$bundle"

deb="$work/deb"
mkdir -p -- "$deb/DEBIAN"
cp -a -- "$stage/usr" "$deb/"
cat > "$deb/DEBIAN/control" <<EOF
Package: $name
Version: $version-1
Section: graphics
Priority: optional
Architecture: amd64
Maintainer: Turing Screen Design
Installed-Size: $(du -sk "$deb/usr" | cut -f1)
Depends: $dependencies
Description: Drag-and-drop theme editor for Turing Smart Screen Python
 Standalone Rust and GTK4 editor for creating, importing, and exporting
 Turing Smart Screen Python themes.
EOF
dpkg-deb --root-owner-group --build "$deb" "$output/${name}_${version}-1_amd64.deb"

rpm_top="$work/rpm"
mkdir -p -- "$rpm_top/SOURCES" "$rpm_top/db" "$rpm_top/tmp"
cp -- "$output/$bundle.tgz" "$rpm_top/SOURCES/"
rpm --dbpath "$rpm_top/db" --initdb
rpmbuild -bb --target x86_64 --define "_topdir $rpm_top" \
    --define "_dbpath $rpm_top/db" --define "_tmppath $rpm_top/tmp" \
    --define "application_version $version" "$root/packaging/$name.spec"
cp -- "$rpm_top"/RPMS/x86_64/*.rpm "$output/"

arch_work="$work/arch"
mkdir -- "$arch_work"
cp -- "$root/packaging/PKGBUILD" "$output/$bundle.tgz" "$arch_work/"
(
    cd -- "$arch_work"
    export TURING_SCREEN_DESIGN_VERSION="$version"
    TURING_SCREEN_DESIGN_SHA256=$(sha256sum "$bundle.tgz" | cut -d ' ' -f1)
    export TURING_SCREEN_DESIGN_SHA256
    export PKGDEST="$output" SRCDEST="$arch_work" BUILDDIR="$arch_work"
    makepkg --nodeps --nocolor
)

(
    cd -- "$output"
    sha256sum -- *.deb *.rpm *.pkg.tar.zst *.tgz > SHA256SUMS
)
mkdir -p -- "$root/dist"
install -m644 -t "$root/dist" "$output/"*
