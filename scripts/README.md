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

Forma Studio renders the PBR scene, camera animation and captions at each frame timestamp in headless Chrome or Edge. It streams lossless PNG frames to FFmpeg, which handles the SDR color conversion, audio mix level, and H.264/AAC MP4 delivery.

```powershell
# Install lightweight Python helpers once
pip install websocket-client imageio-ffmpeg

# Render a 720x1280 review clip
python scripts/render_video.py examples/character-short examples/character-short/dist/review.mp4 24 --quality preview

# Render native 1080x1920 with mild sharpening and two-pass loudness normalization
python scripts/render_video.py examples/arabic-news-short examples/arabic-news-short/dist/hormuz_short.mp4 24 --normalize-audio --sharpen
```

`--quality delivery` is the default. Studio draws the geometry and caption text at the final resolution, and FFmpeg encodes with CRF 17. Delivery supports 1080×1920, 1920×1080, and 1080×1080 according to the timeline aspect ratio. Preview uses the editor resolution and a faster encode.

`--sharpen` applies a light luma-only filter. `--normalize-audio` measures the timeline mix before export and targets −16 LUFS with a −2 dBTP ceiling. FFmpeg pads shorter audio tracks with silence through the final video frame.

Forma bundles IBM Plex Sans Arabic and loads it before capture. Set `rtl: true` for Arabic text, `style: "editorial"` on captions for quiet word emphasis, and `background.style: "editorial"` for a frame without broadcast graphics.

The script uses the FFmpeg binary provided by `imageio-ffmpeg`. Set `IMAGEIO_FFMPEG_EXE` to use an installed build with the `libx264` encoder and the `colorspace`, `unsharp`, and `loudnorm` filters.
