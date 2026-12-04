#!/usr/bin/env bash
# Forma Studio installer for macOS and Linux (x86_64; macOS also arm64).
#   curl -fsSL https://hatemsaadallah.github.io/forma-studio/install.sh | bash
# Installs forma-studio, forma and forma-mcp into ~/.local/bin (override with
# FORMA_STUDIO_DIR). Downloads are verified against SHA256SUMS.txt.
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
      *) echo "Unsupported macOS arch: $ARCH" >&2; exit 1 ;;
    esac
    ;;
  Linux)
    case "$ARCH" in
      x86_64|amd64) ASSET_SUFFIX="linux-x86_64.tar.gz" ;;
      *) echo "No prebuilt Linux package for $ARCH yet; build from source (see README)." >&2; exit 1 ;;
    esac
    ;;
  *)
    echo "Unsupported OS: $OS (use install.ps1 on Windows)" >&2
    exit 1
    ;;
esac

if [ "$VERSION" = "latest" ]; then
  TAG="$(curl -fsSL -H "User-Agent: forma-studio-installer" "https://api.github.com/repos/${REPO}/releases/latest" \
    | sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p' | head -n1)"
  if [ -z "$TAG" ]; then
    echo "Could not determine the latest release of ${REPO}" >&2
    exit 1
  fi
else
  VERSION="${VERSION#studio-v}"
  TAG="studio-v${VERSION#v}"
fi
VERSION="${TAG#studio-v}"
VERSION="${VERSION#v}"

ASSET="forma-studio-${VERSION}-${ASSET_SUFFIX}"
BASE_URL="https://github.com/${REPO}/releases/download/${TAG}"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

echo "Downloading Forma Studio ${VERSION} (${ASSET})..."
curl -fsSL "${BASE_URL}/${ASSET}" -o "$TMP/$ASSET"
curl -fsSL "${BASE_URL}/SHA256SUMS.txt" -o "$TMP/SHA256SUMS.txt"

EXPECTED="$(awk -v f="$ASSET" '{ n = $2; sub(/^\*/, "", n); if (n == f) { print tolower($1); exit } }' "$TMP/SHA256SUMS.txt")"
if [ -z "$EXPECTED" ]; then
  echo "SHA256SUMS.txt has no entry for $ASSET" >&2
  exit 1
fi
if command -v sha256sum >/dev/null 2>&1; then
  ACTUAL="$(sha256sum "$TMP/$ASSET" | awk '{print $1}')"
else
  ACTUAL="$(shasum -a 256 "$TMP/$ASSET" | awk '{print $1}')"
fi
if [ "$EXPECTED" != "$ACTUAL" ]; then
  echo "Checksum mismatch for $ASSET: expected $EXPECTED, got $ACTUAL" >&2
  exit 1
fi
echo "Checksum OK."

mkdir -p "$TMP/unpacked" "$INSTALL_DIR"
tar -xzf "$TMP/$ASSET" -C "$TMP/unpacked"
for bin in forma-studio forma forma-mcp; do
  if [ -f "$TMP/unpacked/$bin" ]; then
    # Stage then rename so a running binary is replaced atomically.
    install -m 755 "$TMP/unpacked/$bin" "$INSTALL_DIR/.$bin.new"
    mv -f "$INSTALL_DIR/.$bin.new" "$INSTALL_DIR/$bin"
  fi
done

echo "Installed $("$INSTALL_DIR/forma-studio" --version) into $INSTALL_DIR"
case ":$PATH:" in
  *":$INSTALL_DIR:"*) ;;
  *) echo "Add to PATH: export PATH=\"$INSTALL_DIR:\$PATH\"" ;;
esac
echo "Run: forma-studio preview"
