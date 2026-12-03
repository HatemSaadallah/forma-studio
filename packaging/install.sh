#!/usr/bin/env bash
set -euo pipefail

REPO="${FORMA_STUDIO_REPO:-HatemSaadallah/forma-studio}"
INSTALL_DIR="${FORMA_STUDIO_DIR:-$HOME/.local/bin}"
VERSION="${FORMA_STUDIO_VERSION:-latest}"

OS="$(uname -s)"
ARCH="$(uname -m)"

case "$OS" in
  Darwin)
    case "$ARCH" in
      arm64|aarch64) ASSET_SUFFIX="macos-aarch64.tar.gz" ;;
      x86_64)        ASSET_SUFFIX="macos-x86_64.tar.gz" ;;
      *) echo "Unsupported macOS arch: $ARCH"; exit 1 ;;
    esac
    ;;
  Linux)
    case "$ARCH" in
      x86_64|amd64) ASSET_SUFFIX="linux-x86_64.tar.gz" ;;
      aarch64|arm64) ASSET_SUFFIX="linux-aarch64.tar.gz" ;;
      *) echo "Unsupported Linux arch: $ARCH"; exit 1 ;;
    esac
    ;;
  *)
    echo "Unsupported OS: $OS (use install.ps1 on Windows)"
    exit 1
    ;;
esac

mkdir -p "$INSTALL_DIR"

if [ "$VERSION" = "latest" ]; then
  API_URL="https://api.github.com/repos/${REPO}/releases/latest"
  TAG="$(curl -fsSL "$API_URL" | sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p' | head -n1)"
  VERSION="${TAG#v}"
else
  TAG="v${VERSION#v}"
  VERSION="${TAG#v}"
fi

DL_URL="https://github.com/${REPO}/releases/download/${TAG}/forma-studio-${VERSION}-${ASSET_SUFFIX}"
echo "Downloading Forma Studio ${VERSION} (${ASSET_SUFFIX})..."
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

curl -fsSL "$DL_URL" -o "$TMP/pkg.tar.gz"
tar -xzf "$TMP/pkg.tar.gz" -C "$TMP"

for bin in forma-studio forma forma-mcp; do
  if [ -f "$TMP/$bin" ]; then
    install -m 755 "$TMP/$bin" "$INSTALL_DIR/$bin"
  fi
done

echo "Installed Forma Studio into $INSTALL_DIR"
case ":$PATH:" in
  *":$INSTALL_DIR:"*) ;;
  *) echo "Add to PATH: export PATH=\"$INSTALL_DIR:\$PATH\"" ;;
esac
echo "Run: forma-studio preview"
