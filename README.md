# Forma Studio

**An agent-native, HyperFrames-style 3D modeling studio, autonomous Rust AI agent, and 9:16 YouTube Shorts 3D content engine — powered by the pure-Rust Forma CAD kernel.**

<p align="center">
  <img src="assets/studio_tube_dac_demo.png" alt="Hi-Fi Vacuum-Tube DAC Amp generated in 29.6 ms with Forma Studio" width="82%" />
</p>

> *Generated in **29.6 ms** from modular `Forma-Pipe` code (`demo-studio/`) — 10 strictly watertight (`WT=ok NM=0 B=0`) parts, verified `1.06 mm` tube-to-cage clearance, 6 live parametric sliders, and exported to `.glb`, `.step`, `.3mf`, `.svg`, `.png`, and a 9:16 YouTube Shorts pack.*

---

## Why Forma Studio?

Traditional 3D tools (Blender, Fusion 360) are built for mouse clicks, while diffusion 3D generators hallucinate broken meshes you can't edit or animate cleanly. Inspired by **HyperFrames** for video, **Forma Studio** treats 3D models as **deterministic, Git-friendly code**:

- **Single ~5 MB Pure-Rust Binary (`forma-studio`):** Bundles the watertight Forma 3D kernel, multi-provider AI agent runtime, hot-reload file watcher, parametric registry, and an offline-capable **WebGL2 PBR Studio GUI**.
- **Works With Any Agent:** Use the built-in multi-turn AI agent inside the Studio GUI **or** point Claude Code / Cursor / Codex / Antigravity directly at the project folder while the 3D viewport live-reloads in milliseconds.
- **Built for YouTube Shorts Automation:** Includes both a **1-click 9:16 WebGL2 Shorts Recorder** inside the GUI and a **headless `forma-studio shorts` CLI pipeline** for batch rendering vertical 3D videos and parametric morph loops.

---

## Primary Use Case: Automated 3D YouTube Shorts Pipeline

Forma Studio turns text prompts or engineering ideas into crisp, repeatable **9:16 vertical 3D Shorts** without touching Blender or paying for GPU render farms.

### Workflow A — 1-Click Vertical Recorder in Studio GUI (`▶ Shorts 9:16`)

1. Launch Studio (`forma-studio preview ./demo-studio`) and open the **`▶ Shorts 9:16`** tab.
2. Set your **Hook Headline** (e.g., *"AI Designed This Tube Amp in 29ms"*) and **Sub-Badge**.
3. Pick a **Shot Choreography** preset:
   - **Hero 360° Turntable** — smooth orbital showcase with subtle camera pitch wave.
   - **Cutaway Engineering Reveal** — slices open the model along Z mid-orbit to reveal internal structure.
   - **Snappy Multi-Angle Cuts** — rhythmic ISO → Front → Top → Cutaway → Hero Spin jump-cuts.
4. Click **`● Record 9:16 Short`** — renders hardware-accelerated WebGL2 3D + kinetic headline + live CAD spec ticker (`168×124×108 mm · WT=OK · NM=0`) directly to a downloadable vertical `.webm` video.

### Workflow B — Headless Batch Shorts Pipeline (`forma-studio shorts`)

Generate deterministic, frame-accurate vertical assets for automated channels or downstream compositing in **HyperFrames**, **FFmpeg**, or **CapCut**:

```bash
# 1. Let the AI agent design or modify a parametric 3D model
forma-studio agent ./my-gadget \
  --prompt "Design a cyberpunk mechanical macropad with 6 beveled keycaps and brass rotary encoder"

# 2. Render a looping parametric morph sequence + multi-angle key shots + storyboard.json
forma-studio shorts ./my-gadget \
  --out ./my-gadget/shorts \
  --param chassis_h \
  --frames 72 \
  --fps 24 \
  --size 768 \
  --hook "AI Built This Macropad in 20ms"
```

Outputs generated automatically:
- `frames/frame_0000.png` … `frame_0071.png` — seamless ping-pong parametric morph frames
- `shot_iso.png`, `shot_front.png`, `shot_right.png`, `shot_top.png`, `shot_quad.png` — crisp jump-cut frames
- `shot_blueprint.svg` — vector engineering blueprint flash frame
- `storyboard.json` — machine-readable timeline & exact FFmpeg 1080×1920 render command (auto-compiles `*_short_9x16.mp4` immediately if `ffmpeg` is on `PATH`)

### High-Performing YouTube Shorts Formats You Can Automate

| Short Format | Visual Hook | Forma Studio Feature Used |
|---|---|---|
| **"AI Designed This in 29ms"** | Prompt → 3D reveal → SVG blueprint flash | `forma-studio agent` + `▶ Shorts 9:16` Jump-Cuts |
| **"Inside the Engineering"** | Live Z-axis slice exposing internal ribs/standoffs | Cutaway Engineering Reveal preset |
| **"Satisfying Parametric Morph"** | Seamless looping dimension & lid-explode sweep | `forma-studio shorts --param lid_lift` |
| **"From Code to 3D Print"** | Live code edit → `WT=ok NM=0` → `.3mf` export | Studio Code Editor + `forma-studio build` |
| **HyperFrames + Forma Combo** | Deterministic 3D renders + kinetic captions + TTS voiceover | `storyboard.json` + `frames/*.png` fed into HyperFrames |

---

## Quickstart

### Build Once (Rust)

```bash
cargo build --release -p forma-studio
```

### Run the Included Hi-Fi Vacuum-Tube DAC Demo

```bash
# Launch the interactive WebGL2 Studio GUI on http://127.0.0.1:4173
./target/release/forma-studio preview ./demo-studio
```

### Start a New Parametric 3D Project

```bash
# Templates: enclosure | flange | mug | blank
./target/release/forma-studio init ./my-project --template enclosure
./target/release/forma-studio preview ./my-project
```

### CLI Reference

```bash
forma-studio init [dir] [--template enclosure|flange|mug|blank] [--name NAME]
forma-studio preview [dir] [--port 4173] [--host 127.0.0.1] [--no-open]
forma-studio check [dir]
forma-studio build [dir] [--out dist]
forma-studio shorts [dir] [--out shorts] [--param NAME] [--frames 48] [--fps 24] [--size 768] [--hook "..."]
forma-studio agent [dir] --prompt "..." [--provider openai|anthropic|gemini|openrouter|ollama|demo] [--model MODEL]
```

---

## Studio GUI Features

- **Interactive WebGL2 PBR Viewport:** Orbit/pan/zoom, pixel-accurate click-to-select parts, X/Y/Z cutaway clipping plane slider, sharp CAD edges, X-Ray mode, grid, and ISO/Front/Right/Top presets.
- **Click-Part-to-Edit AI Agent:** Click any 3D part (or `◎` in the Scene tree) to focus the AI agent on that specific component.
- **Live Parametric Sliders:** Every variable in `forma.json` renders as a live slider that re-evaluates in Rust in milliseconds.
- **Built-in 4-View Visual Critique:** The agent renders Forma's ~4 ms zero-GPU 4-view PNG and sends it to your VLM (Claude / GPT / Gemini) to visually inspect proportions and alignment before finishing.
- **Checkpoint Timeline:** Automatic pre/post-edit snapshots with 1-click rollback.
- **Verified Parametric Registry:** 10 ready-to-insert watertight building blocks (flanges, enclosures, helical bolts, standoffs, brackets, pipe tees, loft ducts, mugs, vents, rotary knobs).
- **Multi-Format Export:** One-click `.glb`, faceted `.step`, `.3mf`, `.stl`, `.obj`, dimensioned `.svg` blueprint, and 4-view `.png`.

---

## Configuring AI Providers

Configure directly via **⚙ Settings** in the Studio top bar or via environment variables:

| Provider | Env Var | Notes |
|---|---|---|
| **Anthropic Claude** | `ANTHROPIC_API_KEY` | Full tool calling + 4-view VLM visual critique |
| **OpenAI** | `OPENAI_API_KEY` | GPT-4.1 / GPT-4o tool calling + VLM critique |
| **Google Gemini** | `GEMINI_API_KEY` | Gemini 2.5 Flash / Pro tool calling + VLM critique |
| **OpenRouter** | `OPENROUTER_API_KEY` | Access any frontier or open model |
| **Ollama (Local)** | *(local `127.0.0.1:11434`)* | Zero-cost local OpenAI-compatible inference |
| **Local Demo** | *(none required)* | Built-in parametric & registry assistant for instant testing |

---

## Project Layout

```text
forma/
├── crates/
│   ├── forma-studio/    # HyperFrames-style AI agent, CLI, registry, HTTP/SSE server & WebGL2 Studio GUI
│   ├── forma-core/      # Pure-Rust watertight B-Rep/polyhedral modeling kernel & zero-GPU renderer
│   ├── forma-lang/      # Declarative Forma-Pipe DSL, parser, evaluator, and GBNF grammar
│   ├── forma-cli/       # Minimal Unix CLI (~1.7 MB)
│   ├── forma-mcp/       # 789-token stdio MCP server (eval, inspect, tx, export)
│   ├── forma-server/    # Optional headless HTTP microservice
│   └── forma-wasm/      # ~0.8 MB WebAssembly bundle (forma-3d)
└── demo-studio/         # Showcase Hi-Fi Vacuum-Tube DAC Amp project (modular parts + live sliders)
```

---

## Testing

```bash
cargo test -p forma-studio   # Studio templates, registry, checkpoints, demo agent, HTTP/GLB/PNG/SVG tests
cargo test                   # Core Forma geometry, boolean, and language test suites
```

---

## Credits & License

Built on top of the open-source [**Forma**](https://github.com/wrong-nebula/forma) pure-Rust headless 3D modeling engine.  
Licensed under **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)** — see [`LICENSE`](LICENSE).
