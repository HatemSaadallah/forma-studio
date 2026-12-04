# Changelog

All notable changes to **Forma Studio** (`forma-studio`) are documented here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and
the project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Forma Studio is versioned independently of the upstream Forma kernel crates
(`forma-core`, `forma-lang`, `forma`, `forma-mcp`), which stay at the upstream
workspace version. Releases are tagged `studio-v<version>`.

## [Unreleased]

### Fixed

- `irm .../install.ps1 | iex` failed because the script started with a UTF-8 BOM.
- `forma-studio update` printed Windows paths with a `\\?\` prefix.

## [0.5.0] - 2026-12-04

First versioned release of Forma Studio as a standalone desktop app and CLI.

### Added

- **Studio app.** One native binary serves a local WebGL2 UI at
  `http://127.0.0.1:4173` with live hot-reload of project files. The UI opens
  in the 3D Video Studio; the CAD viewport, code editor, 4-view/blueprint and
  diagnostics stages remain available as tabs.
- **Video timeline.** Multi-track `timeline.json` with camera shots, part
  animations, rigged characters, captions (including RTL Arabic), stat
  overlays, and a synced voiceover track. Scrubbable playback in the UI.
- **Text-to-speech.** `forma-studio tts` with Edge neural voices (free),
  OpenAI and ElevenLabs, with word-boundary timings for caption sync.
- **`@word` cues.** Shots and animations can start at a spoken word
  (`--at "@word('...')"`); `forma-studio cue sync|set|list` resolves them
  against the voiceover timings.
- **Shot solver.** `forma-studio shot add|list|reframe` places cameras from
  framing intents (establish, hero, close-up, over-shoulder, ...) using a
  Toric-space solver and re-frames tagged shots when geometry changes.
- **3D linter.** `forma-studio lint [--json] [--strict]` checks framing,
  floating parts, caption timing and timeline consistency.
- **Contact sheets.** `forma-studio snapshot` renders a grid of frames with
  optional safe-zone overlays for quick visual review.
- **Hybrid assets.** `forma-studio asset import|add-block|generate|list|remove`
  brings external `.glb` models, verified registry blocks, or generated assets
  into a project.
- **Rendering.** `scripts/render_video.py` renders frame-accurate 1080×1920 /
  1920×1080 / 1080×1080 MP4 through headless Chrome/Edge and FFmpeg, with
  bundled IBM Plex Sans Arabic for deterministic text, editorial caption
  styles, optional sharpening and loudness normalization.
- **AI director.** `forma-studio agent` and the in-app chat drive modeling and
  timeline edits through OpenAI, Anthropic, Gemini, OpenRouter, Ollama, or an
  offline demo provider.
- **Project CLI.** `init` (templates: `short`, `enclosure`, `flange`, `mug`,
  `blank`), `preview`, `check`, `build`, `shorts`.
- **Versioning and updates.** `forma-studio --version`; the version is shown
  in the UI. `preview` checks GitHub Releases at most once every 24 hours
  (silent when offline) and shows a notice in the terminal and a dismissible
  banner in the UI. `forma-studio update` downloads the release archive for
  the current platform, verifies it against `SHA256SUMS.txt`, and replaces the
  installed binaries; `update --check` only reports. Disable the launch check
  with `FORMA_STUDIO_NO_UPDATE_CHECK=1` or `--no-update-check`.
- **Packaging.** Release workflow builds Windows (`.zip`, NSIS `-setup.exe`),
  macOS (arm64/x86_64 `.tar.gz`, universal `.pkg`), Linux (`.tar.gz`, `.deb`,
  `.rpm`, Arch `.pkg.tar.zst`), plus `install.ps1` / `install.sh`, a Homebrew
  formula, a PKGBUILD, and `SHA256SUMS.txt`. The release fails if the tag does
  not match the crate version.

### Changed

- The default project created by `forma-studio preview` in an empty folder is
  now the `short` (video) template instead of the CAD `enclosure`.

### Removed

- The npm/WASM package (`forma-3d`, `crates/forma-wasm`), the HTTP server
  (`crates/forma-server`) and its Dockerfile, and the vendored HyperFrames
  source tree with its launcher mode.

[Unreleased]: https://github.com/HatemSaadallah/forma-studio/compare/studio-v0.5.0...HEAD
[0.5.0]: https://github.com/HatemSaadallah/forma-studio/releases/tag/studio-v0.5.0
