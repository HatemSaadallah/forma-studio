# Forma Studio — HyperFrames for 3D Video

**An agent-native 3D video generator, articulated 3D character & scene studio, and parametric CAD engine — built in pure Rust.**

<p align="center">
  <a href="#1-quick-start--launch-the-ui-locally">Quick Start</a> &middot;
  <a href="#2-example-workspaces-examples">Examples</a> &middot;
  <a href="#3-repository-structure">Repository Layout</a> &middot;
  <a href="#4-architecture--capabilities">Capabilities</a> &middot;
  <a href="#5-end-to-end-3d-shorts-workflows">Workflows</a> &middot;
  <a href="#6-install--multi-os-cicd-distribution">Install &amp; CI/CD</a> &middot;
  <a href="#7-cli-reference--testing">CLI Reference</a>
</p>

<p align="center">
  <img src="assets/studio_arabic_short_frame.png" alt="60-second Arabic 3D YouTube Short with RTL kinetic captions and Strait of Hormuz 3D newsroom" width="27%" />
  <img src="assets/studio_character_short_demo.png" alt="Forma-Bot articulated 3D character host and gyroscopic quantum core" width="35%" />
  <img src="assets/studio_tube_dac_demo.png" alt="Hi-Fi Vacuum-Tube DAC Amp generated in 29.6 ms" width="35%" />
</p>

> **Left ([`examples/arabic-news-short/`](examples/arabic-news-short/)):** 59.5s **1080×1920 Arabic 3D YouTube Short** with neural Arabic voiceover (`ar-SA-HamedNeural`), exact `WordBoundary` RTL captions, articulated 3D anchor, and animated Strait of Hormuz diorama.  
> **Center ([`examples/character-short/`](examples/character-short/)):** 12s **9:16 3D Character Short** featuring **Forma-Bot** (7-part rigged presenter) and a hovering gyroscopic Quantum Core driven by `timeline.json`.  
> **Right ([`examples/tube-dac-cad/`](examples/tube-dac-cad/)):** 10-part watertight (`WT=ok NM=0`) **Vacuum-Tube DAC Headphone Amp** generated in **29.6 ms** with 6 live parametric sliders.

---

## 1. Quick Start — Launch the UI Locally

Turnkey launch scripts in [`scripts/`](scripts/) automatically locate or compile `forma-studio` and open the UI in your browser (`http://127.0.0.1:4173`).

### Windows (PowerShell)
```powershell
# Launch Pure-Rust Forma Studio UI (defaults to the 60s Arabic 3D Short)
.\scripts\launch-ui.ps1

# Launch specific example workspaces
.\scripts\launch-ui.ps1 -Scene character     # 12s Forma-Bot 3D Character Short
.\scripts\launch-ui.ps1 -Scene cad           # 10-part Vacuum-Tube DAC CAD Studio
.\scripts\launch-ui.ps1 -Scene new           # Scaffold & open ./my-3d-short

# Launch the official HyperFrames Web Studio UI (Three.js PBR + hf-seek, Node 22+)
.\scripts\launch-ui.ps1 -Mode hyperframes

# Preview the Product Landing Page (site/index.html)
.\scripts\launch-ui.ps1 -Mode site -Port 8080
```

### macOS & Linux (Bash)
```bash
./scripts/launch-ui.sh                       # 60s Arabic 3D Short in Forma Studio UI
./scripts/launch-ui.sh --scene character     # 12s Forma-Bot 3D Character Short
./scripts/launch-ui.sh --scene cad           # Vacuum-Tube DAC CAD Studio
./scripts/launch-ui.sh --mode hyperframes    # Official HyperFrames Web Studio UI
./scripts/launch-ui.sh --mode site           # Product Landing Page server
```

### Direct CLI or `npm run` Shortcuts
If `forma-studio` is already installed on your `PATH`:
```bash
forma-studio preview ./examples/arabic-news-short
# or via package.json scripts:
npm run ui              # Arabic 3D Short
npm run ui:character    # Forma-Bot Character Short
npm run ui:cad          # Tube DAC CAD Assembly
npm run ui:hyperframes  # HyperFrames Web Studio UI
npm run site            # Landing page on http://127.0.0.1:8080
```

---

## 2. Example Workspaces (`examples/`)

| Workspace | Format | Highlights | Launch Command |
|---|---|---|---|
| [`examples/arabic-news-short/`](examples/arabic-news-short/) | 9:16 Short (60s) | Animated ocean & tankers, articulated 3D anchor, kinetic stat overlays (`33 كم`, `20%`, `$95+`), RTL Arabic word-synced neural TTS | `.\scripts\launch-ui.ps1 -Scene arabic` |
| [`examples/character-short/`](examples/character-short/) | 9:16 Short (12s) | Hierarchical 7-part **Forma-Bot** rig (`torso` → `head` → `visor`, `arms`), Quantum Core prop, English neural voiceover | `.\scripts\launch-ui.ps1 -Scene character` |
| [`examples/tube-dac-cad/`](examples/tube-dac-cad/) | Parametric CAD | 10-part `@include` assembly, live variable sliders, PBR glass/brass/aluminum, 1-click `.glb` / `.step` / `.3mf` / `.stl` / `.svg` export | `.\scripts\launch-ui.ps1 -Scene cad` |
| [`hyperframes/examples/forma-3d-short/`](hyperframes/examples/forma-3d-short/) | HyperFrames Web | Forma `.glb` + Three.js PBR + `hf-seek` deterministic composition running inside the official HyperFrames Studio UI | `.\scripts\launch-ui.ps1 -Mode hyperframes` |

---

## 3. Repository Structure

```text
forma-studio/
├── crates/
│   ├── forma-core/          # Pure-Rust watertight polyhedral CSG, bevel, loft, UV & export kernel
│   ├── forma-lang/          # Forma-Pipe DSL parser, evaluator & GBNF grammar generator
│   ├── forma-cli/           # Headless `forma` CLI (~2.2 MB)
│   ├── forma-mcp/           # Stateful JSON-RPC 2.0 MCP server (`forma-mcp`) for AI coding agents
│   ├── forma-studio/        # Pure-Rust 3D Video & CAD Studio server, WebGL2 PBR GUI, TTS & AI Director
│   ├── forma-server/        # Lightweight HTTP eval server
│   └── forma-wasm/          # ~0.8 MB WebAssembly build target
├── examples/                # Ready-to-run 3D Short & CAD workspaces
│   ├── arabic-news-short/   # 60s Arabic Strait of Hormuz 3D News Short
│   ├── character-short/     # 12s Forma-Bot + Quantum Core 3D Short
│   └── tube-dac-cad/        # 10-part Parametric Vacuum-Tube DAC Amp
├── scripts/                 # Local launch & rendering automation
│   ├── launch-ui.ps1        # Turnkey Windows UI launcher (Studio, HyperFrames, Landing Page)
│   ├── launch-ui.sh         # Turnkey macOS / Linux UI launcher
│   └── render_video.py      # Deterministic headless Chrome CDP + FFmpeg 1080x1920 MP4 renderer
├── hyperframes/             # Vendored HyperFrames monorepo + `skills/forma-3d/` + 3D Short example
├── packaging/               # Installers & native package specs (NSIS, .pkg, Homebrew, .deb, .rpm, Arch)
├── site/                    # Zero-dependency product landing page (`site/index.html`)
├── .github/workflows/       # Multi-OS CI (`studio-ci.yml`), Releases (`studio-release.yml`) & Pages
├── grammar/                 # Formal GBNF grammar for constrained LLM decoding
└── docs/                    # Architecture audits, benchmarks & verification reports
```

Every **Forma Studio** project folder is a clean, diffable Git workspace:
```text
examples/character-short/
├── forma.json               # Units ("mm"), live parametric sliders, export targets
├── timeline.json            # Aspect (9:16/16:9/1:1), fps, rig pivots, camera shots, animations, captions
├── design.md                # Creative & engineering brief
├── assembly.forma           # Composes character + stage + props via @include
├── parts/*.forma            # Modular watertight 3D components
└── assets/voiceover.mp3     # Generated neural TTS audio synced to captions[].words
```

---

## 4. Architecture & Capabilities

[HyperFrames](https://github.com/heygen-com/hyperframes) proved that AI agents produce far better videos when scenes are **deterministic, editable code** rather than hallucinated diffusion pixels. **Forma Studio** extends that architecture to **full 3D worlds and characters**:

| HyperFrames (2D Web Video) | **Forma Studio (3D Video + Characters + CAD)** |
|---|---|
| HTML / CSS / SVG scenes | Strictly watertight **`Forma-Pipe` (`.forma`)** 3D characters, stages & assemblies (`WT=ok NM=0`) |
| GSAP / `data-*` seekable DOM timeline | Declarative **`timeline.json`** (hierarchical 3D bone pivots, camera tracking shots, cutaway planes, overlays) |
| 2D motion presets | **3D character actions** (`wave`, `talk`, `walk`, `point_right`, `point_left`, `celebrate`, `nod`, `idle`) + **prop motions** (`spin`, `hover`, `pop_in`, `explode_z`, `keyframe`) |
| Browser DOM preview | **Single pure-Rust binary (~6 MB)** serving a **WebGL2 Cook-Torrance GGX PBR Studio** with 2048×2048 PCF soft shadows, studio IBL, ACES Filmic tone mapping, animated water & bloom |
| External audio timing | **Native Rust Neural TTS** (`edge`, `openai`, `elevenlabs`) with exact `WordBoundary` millisecond subtitle sync & full RTL Arabic |
| MP4 export | In-browser **1-Click Video Recorder** + headless frame-accurate **1080×1920 H.264+AAC MP4** (`scripts/render_video.py`), plus `.glb`, `.step`, `.3mf`, `.stl`, `.svg` |

---

## 5. End-to-End 3D Shorts Workflows

### A. Scaffold & Voice a New 3D YouTube Short
```bash
# 1. Create a 9:16 3D Short workspace
forma-studio init ./my-short --template short

# 2. Synthesize word-synced neural voiceover (free Edge neural voices, OpenAI, or ElevenLabs)
forma-studio tts ./my-short \
  --provider edge \
  --voice ar-SA-HamedNeural \
  --rate +10% \
  --text "مرحباً بكم في استوديو فورما... جيل جديد من صناعة الفيديو ثلاثي الأبعاد بالذكاء الاصطناعي."

# 3. Preview & scrub live in Studio (or click `🎙 Voiceover TTS` directly inside the GUI)
forma-studio preview ./my-short
```

### B. Command-Driven 3D Direction (`@word` Cues, Toric Auto-Framing, Linter & Contact Sheets)
```bash
# Bind 3D animations & Toric camera shots directly to spoken words (auto-resyncs whenever TTS changes!)
forma-studio shot add ./examples/arabic-news-short --style medium-closeup --focus anchor_head --at "0..@word('هرمز')"
forma-studio anim add ./examples/arabic-news-short bar_brent --action pop_in --at "@word('برنت')" --dur 0.8s

# Run the <50ms 3D Spatial, Physics & Camera Frustum Linter (floating parts, collisions, 9:16 safe-zones, occlusions)
forma-studio lint ./examples/arabic-news-short

# Render a zero-GPU 4x3 storyboard contact sheet PNG with timecodes & 9:16 safe-zone guides in ~140ms
forma-studio snapshot ./examples/arabic-news-short --grid 4x3 --out ./examples/arabic-news-short/dist/review.png

# Compose verified Forma-Pipe blocks OR import external .glb / .vrm assets alongside procedural CAD
forma-studio asset add-block ./my-short robo_host --as cohost
forma-studio asset import ./my-short ./tanker.glb --as hero_tanker --scale-size 24 --at 10,0,0
```

### C. Direct Scenes with the Autonomous AI Agent
Configure `ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `GEMINI_API_KEY`, `OPENROUTER_API_KEY`, or local `Ollama` via Studio **⚙ Settings** or environment variables:
```bash
forma-studio agent ./my-short \
  --provider anthropic \
  --prompt "Add a second camera shot where Forma-Bot walks forward, points at a copper loft duct, and slices it open with bold kinetic captions"
```

### D. Render Frame-Accurate 1080×1920 MP4 Headlessly
```bash
pip install websocket-client imageio-ffmpeg
python scripts/render_video.py ./examples/arabic-news-short ./examples/arabic-news-short/dist/hormuz_arabic_short_60s.mp4 24 --normalize-audio
```

Forma Studio renders the scene and captions at the delivery resolution. FFmpeg converts the frames to Rec.709 and encodes the MP4. See [the rendering options](scripts/README.md#2-headless-frame-accurate-mp4-video-renderer-render_videopy) for faster previews, sharpening, and narration leveling.

---

## 6. Install & Multi-OS CI/CD Distribution

Native packages for **Windows**, **macOS**, **Debian/Ubuntu**, **Fedora/RHEL**, and **Arch Linux** are built automatically by [`.github/workflows/studio-release.yml`](.github/workflows/studio-release.yml), tested on every push by [`.github/workflows/studio-ci.yml`](.github/workflows/studio-ci.yml), and showcased on [`site/index.html`](site/index.html) ([`.github/workflows/pages.yml`](.github/workflows/pages.yml)).

| Platform | One-Line / Package Install | CI/CD Release Artifacts |
|---|---|---|
| **Windows (x86_64)** | `irm https://hatemsaadallah.github.io/forma-studio/install.ps1 \| iex`<br/>*(Local build install: `.\packaging\install.ps1 -LocalBinDir .\target\release`)* | NSIS `-setup.exe`, `.zip`, `install.ps1` |
| **macOS (arm64 + x86_64)** | `curl -fsSL https://hatemsaadallah.github.io/forma-studio/install.sh \| sh` | Universal `.pkg`, `.tar.gz`, [`forma-studio.rb`](packaging/homebrew/forma-studio.rb) |
| **Debian / Ubuntu** | `sudo apt install ./forma-studio_<ver>_amd64.deb` | `.deb` + `.desktop` launcher, `.tar.gz` |
| **Fedora / RHEL** | `sudo dnf install ./forma-studio-<ver>-1.x86_64.rpm` | `.rpm` (`fedora:41`), `.tar.gz` |
| **Arch Linux** | `sudo pacman -U ./forma-studio-<ver>-1-x86_64.pkg.tar.zst` *(or `makepkg -si` in [`packaging/arch/`](packaging/arch/PKGBUILD))* | `.pkg.tar.zst`, `PKGBUILD` |

Cut a new multi-OS GitHub Release at any time by pushing a tag:
```bash
git tag v0.4.2 && git push origin v0.4.2
```

---

## 7. CLI Reference & Testing

```bash
# Workspace & Studio UI
forma-studio init [dir] [--template short|enclosure|flange|mug|blank] [--name NAME]
forma-studio preview [dir] [--port 4173] [--host 127.0.0.1] [--no-open]
forma-studio check [dir]
forma-studio build [dir] [--out dist]

# 3D Cinematography, Semantic Cues, Spatial Linter & Storyboard Snapshots
forma-studio lint [dir] [--json] [--strict]
forma-studio shot add [dir] --style <establish|hero|medium|closeup|over-shoulder|low-angle|top-down|cutaway> --focus <part|all> --at <0..4|"@word('...')"> [--dur 4s] [--from PART] [--orbit DEG] [--dolly MULT]
forma-studio shot reframe [dir] | forma-studio shot list [dir]
forma-studio anim add [dir] <target> --action <pop_in|spin|hover|wave|talk|point_right|...> --at <0..3|"@word('...')"> [--dur 1.0s]
forma-studio cue sync [dir] | forma-studio cue set [dir] <name> <sec> | forma-studio cue list [dir]
forma-studio snapshot [dir] [--grid 4x3] [--at 0,2.5,5] [--no-safe-zones] [--out review.png]

# Hybrid .glb Assets, Registry Blocks, Neural TTS & AI Agent
forma-studio asset import [dir] <file.glb> [--as NAME] [--scale-size NUM] [--at x,y,z]
forma-studio asset add-block [dir] <block_id> [--as NAME] | forma-studio asset blocks
forma-studio asset generate [dir] --prompt "..." --as NAME [--cmd "..."] [--scale-size NUM]
forma-studio asset list [dir] | forma-studio asset remove [dir] <name>
forma-studio tts [dir] [--text "..."] [--from-timeline] [--provider edge|openai|elevenlabs] [--voice NAME] [--rate +10%]
forma-studio shorts [dir] [--out shorts] [--param NAME] [--frames 48] [--fps 24] [--size 768] [--hook "..."]
forma-studio agent [dir] --prompt "..." [--provider openai|anthropic|gemini|openrouter|ollama|demo] [--model MODEL]
```

Run the test suites:
```bash
cargo test -p forma-studio   # Studio templates, 12 registry parts, checkpoints, agent & HTTP/GLB/PNG/SVG endpoints
cargo test                   # Core Forma mesh kernel & Forma-Pipe suites
npm test                     # WASM / CLI smoke tests
```

---

## Credits & License

Built on top of the open-source [**Forma**](https://github.com/wrong-nebula/forma) pure-Rust headless 3D modeling engine, with vendored Studio integration from [**HyperFrames**](https://github.com/heygen-com/hyperframes) (Apache-2.0).  
Licensed under **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)** — see [`LICENSE`](LICENSE).
