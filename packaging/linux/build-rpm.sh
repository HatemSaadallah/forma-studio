#!/usr/bin/env bash
set -euo pipefail

VERSION="${1:?usage: build-rpm.sh <version> <bin_dir> <out_dir>}"
BIN_DIR="${2:?missing bin_dir}"
OUT_DIR="${3:?missing out_dir}"

TOPDIR="$(mktemp -d)"
trap 'rm -rf "$TOPDIR"' EXIT

mkdir -p "$TOPDIR"/{BUILD,RPMS,SOURCES,SPECS,SRPMS}
cp "$BIN_DIR/forma-studio" "$TOPDIR/SOURCES/"
cp "$BIN_DIR/forma" "$TOPDIR/SOURCES/"
cp "$BIN_DIR/forma-mcp" "$TOPDIR/SOURCES/"
cp packaging/linux/forma-studio.desktop "$TOPDIR/SOURCES/"
cp LICENSE "$TOPDIR/SOURCES/"
cp packaging/linux/forma-studio.spec "$TOPDIR/SPECS/"

rpmbuild -bb \
  --define "_topdir $TOPDIR" \
  --define "version ${VERSION}" \
  --define "dist %{nil}" \
  "$TOPDIR/SPECS/forma-studio.spec"

mkdir -p "$OUT_DIR"
find "$TOPDIR/RPMS" -name '*.rpm' -exec cp {} "$OUT_DIR/" \;
echo "Built RPM package(s) in $OUT_DIR"
