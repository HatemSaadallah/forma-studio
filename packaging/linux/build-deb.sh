#!/usr/bin/env bash
set -euo pipefail

VERSION="${1:?usage: build-deb.sh <version> <arch: amd64|arm64> <bin_dir> <out_dir>}"
ARCH="${2:?missing arch}"
BIN_DIR="${3:?missing bin_dir}"
OUT_DIR="${4:?missing out_dir}"

PKG_ROOT="$(mktemp -d)"
trap 'rm -rf "$PKG_ROOT"' EXIT

mkdir -p "$PKG_ROOT/DEBIAN" "$PKG_ROOT/usr/bin" "$PKG_ROOT/usr/share/applications" "$PKG_ROOT/usr/share/doc/forma-studio"

install -m 755 "$BIN_DIR/forma-studio" "$PKG_ROOT/usr/bin/forma-studio"
[ -f "$BIN_DIR/forma" ] && install -m 755 "$BIN_DIR/forma" "$PKG_ROOT/usr/bin/forma"
[ -f "$BIN_DIR/forma-mcp" ] && install -m 755 "$BIN_DIR/forma-mcp" "$PKG_ROOT/usr/bin/forma-mcp"
install -m 644 packaging/linux/forma-studio.desktop "$PKG_ROOT/usr/share/applications/forma-studio.desktop"
install -m 644 LICENSE "$PKG_ROOT/usr/share/doc/forma-studio/copyright"

INSTALLED_KB="$(du -sk "$PKG_ROOT/usr" | awk '{print $1}')"

cat > "$PKG_ROOT/DEBIAN/control" <<EOF
Package: forma-studio
Version: ${VERSION}
Section: graphics
Priority: optional
Architecture: ${ARCH}
Installed-Size: ${INSTALLED_KB}
Maintainer: Hatem Saadallah <26145787+HatemSaadallah@users.noreply.github.com>
Homepage: https://github.com/HatemSaadallah/forma-studio
Description: HyperFrames-style 3D video studio on a watertight Rust 3D kernel
 Pure-Rust 3D modeling & video generation studio featuring WebGL2 PBR rendering,
 hierarchical 3D character rigs, multi-provider TTS with word-level sync,
 and a HyperFrames-style timeline with CLI tooling.
EOF

mkdir -p "$OUT_DIR"
OUT_DEB="$OUT_DIR/forma-studio_${VERSION}_${ARCH}.deb"
dpkg-deb --build --root-owner-group "$PKG_ROOT" "$OUT_DEB"
echo "Built Debian package: $OUT_DEB"
