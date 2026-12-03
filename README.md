# Forma Studio — HyperFrames for 3D Video

**An agent-native 3D video generator, articulated 3D character & scene studio, and automated YouTube Shorts engine — built in Rust on top of the pure-Rust Forma 3D kernel.**

<p align="center">
  <img src="assets/studio_arabic_short_frame.png" alt="60-second Arabic 3D YouTube Short with RTL kinetic captions and Strait of Hormuz 3D newsroom" width="27%" />
  <img src="assets/studio_character_short_demo.png" alt="Forma-Bot articulated 3D character host and gyroscopic quantum core" width="35%" />
  <img src="assets/studio_tube_dac_demo.png" alt="Hi-Fi Vacuum-Tube DAC Amp generated in 29.6 ms" width="35%" />
</p>

> **Left (`demo-arabic-short/`):** 59.5-second **1080×1920 Arabic 3D YouTube Short** with neural Arabic voiceover (`ar-SA-HamedNeural`), RTL word-by-word kinetic captions, articulated 3D news anchor, and animated Strait of Hormuz diorama (sailing tankers + rising 3D market pillars).  
> **Center (`demo-short/`):** 12-second animated 9:16 YouTube Short featuring **Forma-Bot** (7-part rigged 3D presenter) and hovering gyroscopic Quantum Core driven by `timeline.json`.  
> **Right (`demo-studio/`):** 10-part parametric Vacuum-Tube DAC Amp generated in **29.6 ms** with 6 live sliders.

---

## The Idea: HyperFrames, Upgraded to Full 3D Video + Characters

[HyperFrames](https://github.com/heygen-com/hyperframes) proved that AI agents make vastly better videos when scenes are **deterministic, editable code** instead of hallucinated diffusion pixels. **Forma Studio** brings that exact paradigm to **3D video production**:

| HyperFrames (2D Web Video) | **Forma Studio (3D Video + Characters)** |
|---|---|
| HTML / CSS / JS scenes | Modular, strictly watertight **`Forma-Pipe` (`.forma`)** 3D characters, stages & props |
| GSAP / `data-*` seekable timeline | Declarative **`timeline.json`** (hierarchical 3D rig pivots, multi-shot cameras, cutaway slices, captions) |
| DOM motion presets | Built-in **3D character actions** (`wave`, `talk`, `walk`, `point_right`, `point_left`, `celebrate`, `nod`, `idle`) + **prop animations** (`spin`, `hover`, `pop_in`, `explode_z`, `keyframe`) |
| Studio timeline preview & scrub | **Pure-Rust binary (~5 MB)** serving a live **WebGL2 PBR 3D Video Studio** with scrubbable multi-track timeline (`Camera Shots` / `3D Motion` / `Captions`) |
| Frame-accurate MP4 export | 1-click **9:16 / 16:9 / 1:1 Video Renderer** in Studio + headless **`forma-studio shorts`** frame/FFmpeg pipeline |

---

## Install & Multi-OS CI/CD Distribution

Pre-built native packages for **Windows**, **macOS**, **Debian/Ubuntu**, **Fedora/RHEL**, and **Arch Linux** are automatically built and published via [`.github/workflows/studio-release.yml`](.github/workflows/studio-release.yml), alongside continuous multi-OS tests in [`.github/workflows/studio-ci.yml`](.github/workflows/studio-ci.yml) and the product landing page in [`site/index.html`](site/index.html) (deployed via [`.github/workflows/pages.yml`](.github/workflows/pages.yml)).

| Platform | One-Line / Package Install | Artifacts Built by CI/CD |
|---|---|---|
| **Windows (x86_64)** | `irm https://hatemsaadallah.github.io/forma-studio/install.ps1 \| iex` (or local `.\packaging\install.ps1 -LocalBinDir .\target\release`) | NSIS `-setup.exe`, `.zip`, `install.ps1` |
| **macOS (arm64 + x86_64)** | `curl -fsSL https://hatemsaadallah.github.io/forma-studio/install.sh \| sh` | Universal `.pkg`, `.tar.gz`, [`forma-studio.rb`](packaging/homebrew/forma-studio.rb) |
| **Debian / Ubuntu** | `sudo apt install ./forma-studio_<ver>_amd64.deb` | `.deb` + `.desktop` launcher, `.tar.gz` |
| **Fedora / RHEL** | `sudo dnf install ./forma-studio-<ver>-1.x86_64.rpm` | `.rpm` (`fedora:41`), `.tar.gz` |
| **Arch Linux** | `sudo pacman -U ./forma-studio-<ver>-1-x86_64.pkg.tar.zst` (or `makepkg -si` in [`packaging/arch/`](packaging/arch/PKGBUILD)) | `.pkg.tar.zst`, `PKGBUILD` |

To cut a new multi-OS GitHub Release, push a version tag:
```bash
git tag v0.4.2 && git push origin v0.4.2
```

---

## Using the Full HyperFrames Studio UI & Agent (`hyperframes/`)

This repository includes the full open-source [**HyperFrames**](https://github.com/heygen-com/hyperframes) monorepo inside [`hyperframes/`](hyperframes/) — complete with its **Studio UI** (`packages/studio`), **Studio Server** (`packages/studio-server`), **Producer / Renderer** (`packages/producer`), **Registry**, and **Agent Skills** (`skills/`) — extended with our custom **[`forma-3d` Skill](hyperframes/skills/forma-3d/SKILL.md)** and a working **Forma 3D × Three.js PBR HyperFrames Composition** ([`hyperframes/examples/forma-3d-short/`](hyperframes/examples/forma-3d-short/index.html)):

```bash
# Option A — Launch HyperFrames' official Studio UI on the Forma 3D Short composition
cd hyperframes
bun install
bun run studio   # or: npx hyperframes preview ./examples/forma-3d-short

# Option B — Launch Forma Studio's native pure-Rust binary (zero Node/Bun install needed)
./target/release/forma-studio preview ./demo-arabic-short
```

---

## Automated YouTube Shorts & 3D Video Workflows

### 1. Direct an Animated 3D Character Short Inside Studio (`▶ 3D Video Studio`)

```bash
# Build once
cargo build --release -p forma-studio

# Launch the included 12-second animated Forma-Bot 3D Short
./target/release/forma-studio preview ./demo-short
```

Open the **`▶ 3D Video Studio`** tab:
- **Scrubbable Multi-Track Timeline:** Click or drag across **Camera Shots**, **3D Motion**, and **Captions** tracks to scrub frame-by-frame.
- **Articulated 3D Characters:** Parent-child bone pivots (`bot_torso` → `bot_head` → `bot_visor`, `bot_arm_l`, `bot_arm_r`) evaluate smoothly in WebGL2 at every timestamp `t`.
- **Word-by-Word Kinetic Captions:** YouTube Shorts-style active-word highlight + spring scale synced to your caption timeline.
- **Aspect Switcher & 1-Click Export:** Toggle **9:16 Shorts**, **16:9 Landscape**, or **1:1 Square**, and click **`● Render Video`** to record deterministically from `0.00s` to `duration`.

### 2. Prompt the AI Director Agent (Text → 3D Characters + Props + `timeline.json`)

The built-in Rust AI Director has full tools for both **3D geometry** (`write_file`, `set_params`, `eval_project`, `inspect_visual`, `registry_search`) and **3D video choreography** (`read_timeline`, `write_timeline`):

```bash
# Scaffold a fresh animated 3D Short project
./target/release/forma-studio init ./my-short --template short

# Direct the AI Agent headlessly (or chat live inside Studio)
./target/release/forma-studio agent ./my-short \
  --provider anthropic \
  --prompt "Add a second shot where Forma-Bot walks forward, points at a copper loft duct, and slices it open with high-energy YouTube Shorts captions"
```

### 3. Headless Frame-Accurate MP4 Rendering + Arabic Voiceover (`scripts/render_video.py`)

Render any `forma-studio` project (including articulated characters, synced `.mp3` voiceovers, and RTL Arabic word-by-word kinetic captions) deterministically to a broadcast **1080×1920 MP4** via headless Chrome + FFmpeg — zero frame drops:

```bash
# Preview the included 60-second Arabic Strait of Hormuz 3D News Short with live audio sync
./target/release/forma-studio preview ./demo-arabic-short

# Or render a deterministic 1080x1920 MP4 directly (with synced Arabic neural voiceover baked in)
python scripts/render_video.py ./demo-arabic-short ./demo-arabic-short/dist/hormuz_arabic_short_60s.mp4 24
```

You can also use the zero-GPU CLI batch exporter for parametric morph PNG sequences:

```bash
./target/release/forma-studio shorts ./demo-studio \
  --out ./demo-studio/shorts \
  --param tube_h \
  --frames 72 \
  --fps 24 \
  --hook "AI Built This Tube Amp in 29ms"
```

---

## Project Structure (Git-Friendly 3D Video Workspace)

```text
demo-short/
├── forma.json           # Model unit ("mm"), live parametric sliders, export targets
├── timeline.json        # Aspect (9:16/16:9), fps, duration, rig pivots, shots, animations, captions
├── design.md            # Creative & engineering brief
├── assembly.forma       # Composes character + stage + props via @include
├── parts/
│   ├── stage.forma      # Illuminated broadcast pedestal
│   ├── character.forma  # Articulated 7-part Forma-Bot presenter character
│   └── prop.forma       # Hovering gyroscopic Quantum Core
└── .forma/
    ├── SKILL.md         # Drop-in instructions for Claude Code / Cursor / Codex / Antigravity
    └── checkpoints/     # Automatic pre/post-edit rollback snapshots
```

---

## Supported 3D Rig, Cinematic PBR & Animation Primitives (`timeline.json`)

- **Cinematic WebGL2 PBR Engine:** Cook-Torrance GGX PBR, 2048×2048 PCF soft shadows, procedural studio softbox IBL reflections, ACES Filmic tone mapping, animated ocean water ripples, emissive HDR selective bloom, and smooth vertex normals (`| smooth(angle=50)`).
- **Character Behaviors (`target: "bot"` / `"anchor"`):** `idle`, `wave`, `talk`, `point_right`, `point_left`, `walk`, `celebrate`, `nod`
- **Prop & Assembly Motions (`target: "<part_name>"`):** `spin`, `hover`, `pop_in` (spring overshoot), `explode_z`, `keyframe` (`pos_from/to`, `rot_deg_from/to`, `scale_from/to`)
- **HyperFrames-Style Kinetic Overlays (`overlays`):** Spring-animated `stat_card` metrics (`33 كم`, `20%`, `16M → 9M`, `$95+`) and `source_pill` attribution badges timed to exact spoken anchor words.
- **Exact Word-Level Subtitle Sync (`captions[].words`):** Single-stream `edge-tts` `WordBoundary` millisecond timestamps grouped into crisp 3–4 word Shorts lines (LTR & RTL Arabic) with zero drift.
- **Camera Shots:** Smoothly interpolated `target → target_end`, `yaw_from/to`, `pitch_from/to`, `dist_from/to`, plus live cutaway slicing (`clip_axis: "x"|"y"|"z"`, `clip_from/to`)
- **Built-In Verified Registry (`12` watertight components):** Includes `robo_host` (articulated 3D character), `studio_stage` (broadcast pedestal), plus mechanical/product props (`flange_plate`, `beveled_enclosure`, `hex_bolt`, `mounting_boss`, `l_bracket`, `pipe_tee`, `loft_duct`, `ceramic_mug`, `vent_grille`, `control_knob`).

---

## CLI Reference

```bash
forma-studio init [dir] [--template short|enclosure|flange|mug|blank] [--name NAME]
forma-studio preview [dir] [--port 4173] [--host 127.0.0.1] [--no-open]
forma-studio check [dir]
forma-studio build [dir] [--out dist]
forma-studio shorts [dir] [--out shorts] [--param NAME] [--frames 48] [--fps 24] [--size 768] [--hook "..."]
forma-studio tts [dir] [--text "..."] [--from-timeline] [--provider edge|openai|elevenlabs] [--voice ar-SA-HamedNeural] [--rate +10%] [--out assets/voiceover.mp3]
forma-studio agent [dir] --prompt "..." [--provider openai|anthropic|gemini|openrouter|ollama|demo] [--model MODEL]
```

## Built-In Multilingual TTS (Arabic, English, French, Spanish & More)

TTS is built directly into **Forma Studio** across the **GUI**, **CLI**, and **AI Agent**:
- **Studio GUI:** Click **`🎙 Voiceover TTS`** inside the `▶ 3D Video Studio` tab, pick a provider (**Free Neural Edge TTS**, **OpenAI TTS**, or **ElevenLabs Multilingual v2**), select a voice (e.g. `ar-SA-HamedNeural`, `ar-EG-ShakirNeural`, `en-US-AndrewNeural`, `onyx`), and click **Generate & Attach** — automatically attaches to `timeline.json`, auto-enables RTL captions for Arabic, and mixes audio into video exports.
- **CLI:** `forma-studio tts ./demo-arabic-short --from-timeline --provider edge --voice ar-SA-HamedNeural --rate +10%`
- **AI Agent Tool:** The autonomous agent can call `generate_tts` directly when creating 3D Shorts end-to-end.

## AI Provider Configuration

Set via the Studio **⚙ Settings** button or environment variables:
- **Anthropic Claude** (`ANTHROPIC_API_KEY`) — tool use + 4-view VLM visual critique
- **OpenAI** (`OPENAI_API_KEY`) — GPT-4.1 / GPT-4o tool calls + VLM visual critique
- **Google Gemini** (`GEMINI_API_KEY`) — Gemini 2.5 Flash / Pro function calling + vision
- **OpenRouter** (`OPENROUTER_API_KEY`) — any cloud model
- **Ollama** (`http://127.0.0.1:11434`) — local zero-cost inference
- **Local Demo** — built-in zero-key assistant for immediate testing

---

## Testing

```bash
cargo test -p forma-studio   # Verifies all 5 templates (incl. short character scene), all 12 registry items, checkpoints, demo agent, HTTP/GLB/PNG/SVG endpoints
cargo test                   # Core Forma mesh kernel & Forma-Pipe suites
```

---

## Credits & License

Built on top of the open-source [**Forma**](https://github.com/wrong-nebula/forma) pure-Rust headless 3D modeling engine.  
Licensed under **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)** — see [`LICENSE`](LICENSE).
