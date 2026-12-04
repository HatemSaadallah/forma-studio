#!/usr/bin/env bash
# Launch Forma Studio UI, HyperFrames Web Studio UI, or the Landing Page locally.
#
# Examples:
#   ./scripts/launch-ui.sh                        # Launch Forma Studio UI (60s Arabic 3D Short)
#   ./scripts/launch-ui.sh --scene character      # Launch Forma-Bot 3D Character Short
#   ./scripts/launch-ui.sh --scene cad            # Launch Vacuum-Tube DAC Parametric CAD Studio
#   ./scripts/launch-ui.sh --mode hyperframes     # Launch official HyperFrames Studio UI (Node 22+)
#   ./scripts/launch-ui.sh --mode site            # Serve the product landing page (site/index.html)

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

MODE="studio"
SCENE="arabic"
PORT="4173"
HOST_ADDR="127.0.0.1"
REBUILD=0
NO_OPEN=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --mode|-m)    MODE="$2"; shift 2 ;;
    --scene|-s)   SCENE="$2"; shift 2 ;;
    --port|-p)    PORT="$2"; shift 2 ;;
    --host)       HOST_ADDR="$2"; shift 2 ;;
    --rebuild)    REBUILD=1; shift ;;
    --no-open)    NO_OPEN=1; shift ;;
    -h|--help)
      sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      SCENE="$1"; shift ;;
  esac
done

resolve_studio_bin() {
  local rel_bin="$REPO_ROOT/target/release/forma-studio"
  if [[ "$REBUILD" -eq 1 ]]; then
    echo "[build] Compiling forma-studio (--release)..." >&2
    cargo build --release -p forma-studio >&2
    echo "$rel_bin"
    return
  fi
  if [[ -x "$rel_bin" ]]; then
    echo "$rel_bin"
    return
  fi
  if command -v forma-studio >/dev/null 2>&1; then
    command -v forma-studio
    return
  fi
  echo "[build] forma-studio binary not found yet; building release binary..." >&2
  cargo build --release -p forma-studio >&2
  echo "$rel_bin"
}

if [[ "$MODE" == "site" ]]; then
  URL="http://${HOST_ADDR}:${PORT}"
  echo "=========================================================="
  echo "  Forma Studio — Landing Page Server ($URL)"
  echo "=========================================================="
  if [[ "$NO_OPEN" -eq 0 ]]; then
    (command -v open >/dev/null && open "$URL") || (command -v xdg-open >/dev/null && xdg-open "$URL") || true
  fi
  exec python3 -m http.server "$PORT" --bind "$HOST_ADDR" --directory "$REPO_ROOT/site"
fi

if [[ "$MODE" == "hyperframes" ]]; then
  HF_DIR="$REPO_ROOT/hyperframes/examples/forma-3d-short"
  echo "=========================================================="
  echo "  HyperFrames Web Studio UI ($HF_DIR)"
  echo "=========================================================="
  EXTRA=()
  [[ "$NO_OPEN" -eq 1 ]] && EXTRA+=("--no-open")
  exec npx -y hyperframes preview "$HF_DIR" --port "$PORT" "${EXTRA[@]}"
fi

BIN="$(resolve_studio_bin)"
case "$SCENE" in
  arabic)           PROJECT_DIR="$REPO_ROOT/examples/arabic-news-short" ;;
  character|short)  PROJECT_DIR="$REPO_ROOT/examples/character-short" ;;
  cad)              PROJECT_DIR="$REPO_ROOT/examples/tube-dac-cad" ;;
  new)
    PROJECT_DIR="$REPO_ROOT/my-3d-short"
    [[ -f "$PROJECT_DIR/forma.json" ]] || "$BIN" init "$PROJECT_DIR" --template short
    ;;
  /*)               PROJECT_DIR="$SCENE" ;;
  *)                PROJECT_DIR="$REPO_ROOT/$SCENE" ;;
esac

echo "=========================================================="
echo "  Forma Studio — Pure-Rust 3D Video & CAD UI"
echo "  Binary    : $BIN"
echo "  Workspace : $PROJECT_DIR"
echo "  URL       : http://${HOST_ADDR}:${PORT}"
echo "=========================================================="

EXTRA=()
[[ "$NO_OPEN" -eq 1 ]] && EXTRA+=("--no-open")
exec "$BIN" preview "$PROJECT_DIR" --host "$HOST_ADDR" --port "$PORT" "${EXTRA[@]}"
