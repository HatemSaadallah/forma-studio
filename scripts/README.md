# Scripts Reference (`scripts/`)

Helper scripts for launching the local Studio UIs and rendering deterministic 1080×1920 MP4 videos.

## 1. Launch Local UI (`launch-ui.ps1` / `launch-ui.sh`)

### Windows (PowerShell)
```powershell
# Default: Pure-Rust Forma Studio UI on examples/arabic-news-short (http://127.0.0.1:4173)
.\scripts\launch-ui.ps1

# Switch built-in example scenes
.\scripts\launch-ui.ps1 -Scene arabic       # 60s Arabic Strait of Hormuz 3D News Short
.\scripts\launch-ui.ps1 -Scene character    # 12s Forma-Bot 3D Character Short
.\scripts\launch-ui.ps1 -Scene cad          # 10-part Vacuum-Tube DAC Parametric CAD Assembly
.\scripts\launch-ui.ps1 -Scene new          # Scaffold & open ./my-3d-short

# Launch the official HyperFrames Web Studio UI (Three.js PBR + hf-seek)
.\scripts\launch-ui.ps1 -Mode hyperframes

# Serve the Product Landing Page locally (site/index.html)
.\scripts\launch-ui.ps1 -Mode site -Port 8080

# Rebuild Rust binary first or use a custom port
.\scripts\launch-ui.ps1 -Rebuild -Port 4200
```

### macOS / Linux (Bash)
```bash
./scripts/launch-ui.sh
./scripts/launch-ui.sh --scene character
./scripts/launch-ui.sh --scene cad
./scripts/launch-ui.sh --mode hyperframes
./scripts/launch-ui.sh --mode site --port 8080
```

---

## 2. Headless Frame-Accurate MP4 Video Renderer (`render_video.py`)

Renders any `forma-studio` project with a `timeline.json` (and optional neural TTS voiceover track) deterministically via headless Chrome/Edge CDP + FFmpeg:

```powershell
# Install lightweight Python helpers once
pip install websocket-client imageio-ffmpeg

# Render 1080x1920 H.264 + AAC YouTube Short at 24 fps
python scripts/render_video.py examples/arabic-news-short examples/arabic-news-short/dist/hormuz_short.mp4 24
python scripts/render_video.py examples/character-short examples/character-short/dist/character_short.mp4 24
```
