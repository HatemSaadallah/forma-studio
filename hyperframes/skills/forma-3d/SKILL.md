---
name: forma-3d
description: Generate watertight 3D models, articulated 3D characters, dioramas (.glb), and word-synced multilingual neural TTS voiceovers (Arabic, English, etc.) using Forma + Forma Studio, and mount them inside HyperFrames compositions with Three.js PBR + hf-seek.
---

# Forma 3D + Multilingual TTS Skill for HyperFrames

Use this skill whenever a HyperFrames video calls for custom **3D characters, 3D product reveals, 3D maps/dioramas, cutaway CAD explainers, or free neural multilingual voiceovers (Arabic, English, French, Spanish)**.

## 1. Generate Strictly Watertight 3D Scenes (`.glb`) in Milliseconds

Use the workspace **Forma** pure-Rust 3D engine (via `forma-studio`, `forma` CLI, or `forma-mcp`):

```bash
# Build a modular Forma-Pipe project into a multi-node glTF 2.0 (.glb) scene
./target/release/forma-studio build ./my-3d-scene --out ./my-3d-scene/dist

# Or single-shot from Forma-Pipe directly to assets/scene.glb
./target/release/forma eval --strict --scene --out ./assets/scene.glb script.forma
```

### 3D Modeling Rules for Cinematic Quality
- Always apply `| smooth(angle=50)` on curved character limbs, heads, barrels, rings, and ocean surfaces so Three.js renders silky-smooth PBR shading instead of flat CAD facets.
- Prefix internal construction helpers with `_` (e.g., `_hull_1`) so only final named assembly nodes are exported into `assets/scene.glb`.
- Name articulated character bones predictably (`anchor_torso`, `anchor_head`, `anchor_visor`, `anchor_arm_l`, `anchor_arm_r`, `anchor_leg_l`, `anchor_leg_r`) so the Three.js `hf-seek` animation script can animate them hierarchically by node name.

## 2. Generate Word-Synced Multilingual Voiceover (Arabic / English / etc.)

Use `forma-studio tts` to synthesize ONE continuous neural audio stream (zero drift!) with exact millisecond `WordBoundary` timestamps:

```bash
./target/release/forma-studio tts ./my-project \
  --file script.txt \
  --provider edge \
  --voice ar-SA-HamedNeural \
  --rate +20% \
  --out assets/voiceover.mp3
```

Providers supported natively: `edge` (free Microsoft Neural voices: `ar-SA-HamedNeural`, `ar-EG-ShakirNeural`, `en-US-AndrewNeural`, etc.), `openai` (`/v1/audio/speech`), and `elevenlabs` (`eleven_multilingual_v2`).

## 3. Mount Inside a HyperFrames Composition (Three.js PBR + `hf-seek`)

Follow HyperFrames' strict deterministic contract (`skills/hyperframes/SKILL.md` & `references/runtimes.md`):

1. Load `assets/scene.glb` via Three.js `GLTFLoader`.
2. Configure cinematic lighting & tone mapping:
   - `renderer.toneMapping = THREE.ACESFilmicToneMapping; renderer.toneMappingExposure = 1.15;`
   - `renderer.shadowMap.enabled = true; renderer.shadowMap.type = THREE.PCFSoftShadowMap;`
   - Attach a `PMREMGenerator` + `RoomEnvironment` IBL so metallic gold, steel, ceramic, and ocean materials reflect softly.
   - Tightly fit the key `DirectionalLight` shadow frustum (`2048x2048`, `bias = -0.0005`).
3. Drive ALL camera shots, character gestures, prop motions, and word-synced captions purely from `t` inside `window.addEventListener("hf-seek", ...)` AND register the paused GSAP timeline on `window.__timelines["main-comp"]`.
4. Never use `Date.now()`, `performance.now()`, or `Math.random()` inside render logic.
5. Embed `<audio id="vo" data-start="0" data-duration="..." src="assets/voiceover.mp3"></audio>` declaratively so HyperFrames' Studio & Producer mix audio cleanly.

See the complete working reference in `hyperframes/examples/forma-3d-short/index.html`.
