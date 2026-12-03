#!/usr/bin/env bash
set -euo pipefail

VERSION="${1:?usage: build-pkg.sh <version> <bin_dir> <out_dir>}"
BIN_DIR="${2:?missing bin_dir}"
OUT_DIR="${3:?missing out_dir}"

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

mkdir -p "$STAGE/usr/local/bin"
install -m 755 "$BIN_DIR/forma-studio" "$STAGE/usr/local/bin/forma-studio"
[ -f "$BIN_DIR/forma" ] && install -m 755 "$BIN_DIR/forma" "$STAGE/usr/local/bin/forma"
[ -f "$BIN_DIR/forma-mcp" ] && install -m 755 "$BIN_DIR/forma-mcp" "$STAGE/usr/local/bin/forma-mcp"

mkdir -p "$OUT_DIR"
OUT_PKG="$OUT_DIR/forma-studio-${VERSION}-macos-universal.pkg"
pkgbuild \
  --root "$STAGE" \
  --identifier "dev.forma.studio" \
  --version "$VERSION" \
  --install-location "/" \
  "$OUT_PKG"

echo "Built macOS installer package: $OUT_PKG"
