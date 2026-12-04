# Forma Studio

**A HyperFrames-style 3D video studio and CLI, built on a watertight pure-Rust 3D kernel.**

Scenes, characters and camera work are plain files (`.forma` geometry + `timeline.json`) that you, or an AI agent, edit as code. One native binary serves a local studio UI with live preview, and the same binary drives the whole pipeline from the terminal: voiceover → word cues → shots → lint → snapshot → render.

<p align="center">
  <img src="assets/studio_arabic_short_frame.png" alt="Arabic 3D news short with RTL captions" width="27%" />
  <img src="assets/studio_character_short_demo.png" alt="Forma-Bot character short" width="35%" />
  <img src="assets/studio_tube_dac_demo.png" alt="Parametric vacuum-tube DAC assembly" width="35%" />
</p>

[Install](#install) · [Quick start](#quick-start) · [Video workflow](#video-workflow) · [CLI reference](#cli-reference) · [Updating](#updating) · [Releases](#versioning-and-releases) · [Repo layout](#repository-layout)

## What you get

- **`forma-studio`**: the desktop app. `forma-studio preview` starts a local UI at `http://127.0.0.1:4173` that opens in the **3D Video Studio**: a 9:16 / 16:9 / 1:1 player with camera, animation, caption and voiceover tracks. Edits to project files from any editor or agent hot-reload. A **CAD viewport**, code editor, 4-view/blueprint sheet and diagnostics are available as tabs.
- **A project CLI** for scripting the same work: text-to-speech, `@word` cues, a shot solver, a 3D linter, contact sheets, asset import, builds and an AI director.
- **`forma`** and **`forma-mcp`**: the upstream Forma modeling CLI and MCP server, shipped in the same package (see [AGENTS.md](AGENTS.md)).

Geometry is checked on every change (`WT=ok NM=0`: watertight, no non-manifold edges). The UI needs a browser with WebGL2. TTS and MP4 rendering use optional external tools (below).

## Install

Every release on the [Releases page](https://github.com/HatemSaadallah/forma-studio/releases/latest) has packages for each OS, plus `SHA256SUMS.txt`. Each package installs `forma-studio`, `forma` and `forma-mcp`.

| Platform | Command |
|---|---|
| **Windows** (x86_64) | `irm https://hatemsaadallah.github.io/forma-studio/install.ps1 \| iex` (per-user install to `%LOCALAPPDATA%\FormaStudio\bin`, adds PATH + Start Menu/Desktop shortcuts), or run `forma-studio-<ver>-windows-x86_64-setup.exe` |
| **macOS** (Apple Silicon / Intel) | `curl -fsSL https://hatemsaadallah.github.io/forma-studio/install.sh \| bash` (installs to `~/.local/bin`), or the universal `.pkg` |
| **Debian / Ubuntu** | `sudo apt install ./forma-studio_<ver>_amd64.deb` |
| **Fedora / RHEL** | `sudo dnf install ./forma-studio-<ver>-1.x86_64.rpm` |
| **Arch Linux** | `sudo pacman -U ./forma-studio-<ver>-1-x86_64.pkg.tar.zst` (or `makepkg -si` with the release `PKGBUILD`) |
| **Other Linux x86_64** | `install.sh` above, or extract `forma-studio-<ver>-linux-x86_64.tar.gz` onto your PATH |
| **From source** | `cargo build --release -p forma-studio -p forma-cli -p forma-mcp` (Rust stable) |

The install scripts verify the download against `SHA256SUMS.txt`. Pin a version with `-Version 0.5.0` (PowerShell) or `FORMA_STUDIO_VERSION=0.5.0` (shell).

**Optional tools**

| Feature | Needs |
|---|---|
| Free Edge neural voices (`tts --provider edge`) | Python with `pip install edge-tts` |
| OpenAI / ElevenLabs voices | `OPENAI_API_KEY` / `ELEVENLABS_API_KEY` |
| MP4 rendering (`scripts/render_video.py`) | Python, Chrome or Edge, `pip install websocket-client imageio-ffmpeg` |
| AI director / chat | An API key for Anthropic, OpenAI, Gemini or OpenRouter, or a local Ollama. A demo provider works offline |

## Quick start

```bash
forma-studio --version
forma-studio init my-short --template short   # 9:16 character short
forma-studio preview my-short                 # opens http://127.0.0.1:4173
```

Run `forma-studio preview` in an empty folder and it scaffolds a `short` project in `./forma-workspace`. The Windows shortcuts do this in your Documents folder.

To open the bundled examples from a clone of this repo:

```bash
forma-studio preview examples/arabic-news-short   # 60 s Arabic news short, RTL captions
forma-studio preview examples/character-short     # 12 s Forma-Bot character short
forma-studio preview examples/tube-dac-cad        # parametric CAD assembly
```

`scripts/launch-ui.ps1` / `scripts/launch-ui.sh` do the same, building the binary first if needed (see [scripts/README.md](scripts/README.md)).

A project is a plain folder you can diff and commit:

```text
my-short/
├── forma.json        # units, parameters (UI sliders), export targets
├── timeline.json     # aspect, fps, rig pivots, shots, animations, captions, audio
├── assembly.forma    # composes parts via @include
├── parts/*.forma     # watertight Forma-Pipe parts
├── design.md         # brief for you and the agent
└── assets/           # voiceover.mp3, imported .glb models
```

## Video workflow

```bash
P=my-short

# 1. Voiceover with word timings (edge is free; openai / elevenlabs need keys)
forma-studio tts $P --provider edge --voice en-US-AndrewNeural --text "Meet Forma-Bot. It builds watertight 3D in pure Rust."
# or read the caption text from the timeline:
forma-studio tts $P --from-timeline

# 2. Tie animation and camera timing to spoken words
forma-studio anim add $P core_orb --action pop_in --at "@word('Forma-Bot')" --dur 0.8s
forma-studio shot add $P --style closeup --focus core_orb --at "@word('watertight')" --dur 3s
forma-studio cue sync $P          # re-resolve @word cues after the voiceover changes
forma-studio shot reframe $P      # re-solve tagged shots after geometry changes

# 3. Check the cut
forma-studio lint $P              # floating parts, collisions, framing, safe zones, timing
forma-studio snapshot $P --grid 4x3 --out $P/dist/review.png

# 4. Render a 1080x1920 MP4 (headless Chrome/Edge + FFmpeg)
python scripts/render_video.py $P $P/dist/short.mp4 24 --normalize-audio
```

In the UI the same steps are buttons (**Voiceover TTS**, **Sync & Reframe**, **Lint 3D**, **Contact Sheet**, **Render Video**). Shot styles: `establish`, `hero`, `medium`, `closeup`, `over-shoulder`, `low-angle`, `top-down`, `cutaway`. Render options (resolution, sharpening, loudness) are in [scripts/README.md](scripts/README.md).

**Assets.** Mix procedural parts with external models:

```bash
forma-studio asset blocks                                   # list verified registry blocks
forma-studio asset add-block $P robo_host --as cohost
forma-studio asset import $P ./tanker.glb --as tanker --scale-size 24 --at 10,0,0
```

**AI director.** `forma-studio agent $P --provider anthropic --prompt "..."`, or the chat panel in the UI, edits parts and the timeline. Every edit is verified and checkpointed, so you can roll back. Keys come from the UI settings or the environment (`ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `GEMINI_API_KEY`, `OPENROUTER_API_KEY`).

## CLI reference

```text
forma-studio init [dir] [--template short|enclosure|flange|mug|blank] [--name NAME]
forma-studio preview [dir] [--port 4173] [--host 127.0.0.1] [--no-open] [--no-update-check]
forma-studio check [dir]                       # strict watertight check (exit 1 on failure)
forma-studio build [dir] [--out dist]          # export .glb/.step/.3mf/.stl/.svg/.png targets

forma-studio tts [dir] [--text "..."] [--from-timeline] [--provider edge|openai|elevenlabs] [--voice NAME] [--rate +0%]
forma-studio cue sync|list [dir]  |  forma-studio cue set [dir] <name> <sec>
forma-studio shot add [dir] --style <style> --focus <part|all> --at <0..4|"@word('...')"> [--dur 4s] [--from PART] [--orbit DEG] [--dolly MULT]
forma-studio shot list|reframe [dir]
forma-studio anim add [dir] <target> --action <pop_in|spin|hover|wave|talk|nod|point_right|...> --at <0..3|"@word('...')"> [--dur 1.0s]
forma-studio anim list [dir]
forma-studio lint [dir] [--json] [--strict]
forma-studio snapshot [dir] [--grid 4x3] [--at 0,2.5,5] [--no-safe-zones] [--out review.png]

forma-studio asset import [dir] <file.glb> [--as NAME] [--scale-size NUM] [--at x,y,z]
forma-studio asset add-block [dir] <block_id> [--as NAME]  |  asset blocks  |  asset list [dir]  |  asset remove [dir] <name>
forma-studio asset generate [dir] --prompt "..." --as NAME [--cmd "..."]
forma-studio shorts [dir] [--out shorts] [--param NAME] [--frames 48] [--fps 24] [--hook "..."]
forma-studio agent [dir] --prompt "..." [--provider openai|anthropic|gemini|openrouter|ollama|demo] [--model M] [--no-visual]

forma-studio update [--check]
forma-studio --version | --help
```

## Updating

When `forma-studio preview` starts, it checks GitHub Releases in the background. The check has a 4-second timeout, runs at most once every 24 hours, and stays silent when you're offline. If a newer version exists, the terminal prints a notice and the UI shows a banner you can dismiss.

```bash
forma-studio update --check   # report installed vs. latest, change nothing
forma-studio update           # download, verify, and install the latest release
```

`update` downloads the archive for your OS and architecture, checks it against the release's `SHA256SUMS.txt`, and replaces `forma-studio` (plus `forma` and `forma-mcp` if they sit next to it). On Windows the running executable is renamed to `*.old` and removed on the next start. If you installed with `.deb`, `.rpm`, pacman or `.pkg`, upgrade through that package manager instead.

To turn off the launch check, set `FORMA_STUDIO_NO_UPDATE_CHECK=1` or pass `--no-update-check`. The cached result lives in `%LOCALAPPDATA%\FormaStudio`, `~/Library/Caches/forma-studio` or `~/.cache/forma-studio`.

## Versioning and releases

Forma Studio uses [Semantic Versioning](https://semver.org/). Its version is set in [`crates/forma-studio/Cargo.toml`](crates/forma-studio/Cargo.toml), independent of the upstream kernel crates (`forma-core`, `forma-lang`, `forma`, `forma-mcp`, still at upstream `0.4.2`). Changes are recorded in [CHANGELOG.md](CHANGELOG.md).

To cut a release:

1. Bump `version` in `crates/forma-studio/Cargo.toml` and add a `## [x.y.z]` section to `CHANGELOG.md`.
2. Push to `main` and wait for **Forma Studio CI** to pass.
3. Tag and push: `git tag studio-vX.Y.Z && git push origin studio-vX.Y.Z`.

[`studio-release.yml`](.github/workflows/studio-release.yml) fails if the tag doesn't match the crate version or the changelog has no section for it. It builds the Windows `.zip` and `-setup.exe`, the macOS arm64/x86_64 `.tar.gz` and universal `.pkg`, and the Linux `.tar.gz`, `.deb`, `.rpm` and `.pkg.tar.zst`, then publishes them with `install.ps1`, `install.sh`, a Homebrew formula, a `PKGBUILD`, `SHA256SUMS.txt`, and the changelog section as release notes. Running the workflow manually builds everything as a dry run without publishing.

[`studio-ci.yml`](.github/workflows/studio-ci.yml) builds the workspace and runs the studio and kernel tests on Ubuntu, macOS and Windows for every push and PR. [`pages.yml`](.github/workflows/pages.yml) deploys the landing page in [`site/`](site/).

## Repository layout

```text
crates/
  forma-studio/   the app: local server + UI (src/studio.html), project CLI, TTS, director, linter, updater
  forma-core/     upstream Forma mesh kernel: booleans, bevel, loft, UVs, renderer, import/export
  forma-lang/     upstream Forma-Pipe language
  forma-cli/      upstream `forma` CLI
  forma-mcp/      upstream `forma-mcp` MCP server
examples/         arabic-news-short, character-short, tube-dac-cad
scripts/          launch-ui.ps1 / launch-ui.sh, render_video.py (MP4 renderer)
packaging/        install.ps1, install.sh, NSIS, macOS .pkg, .deb, .rpm, Arch, Homebrew
site/             landing page (GitHub Pages)
grammar/          Forma-Pipe GBNF grammar
docs/, bench/     upstream Forma reports and benchmarks
```

Development:

```bash
cargo build --workspace
cargo test -p forma-studio                                        # studio unit + HTTP tests
cargo test --release -p forma-core -p forma-lang -p forma-cli -p forma-mcp
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for kernel contribution rules.

## Credits and license

- **[Forma](https://github.com/wrong-nebula/forma)** by wrong-nebula is the upstream pure-Rust 3D modeling engine. `forma-core`, `forma-lang`, `forma` and `forma-mcp` come from it, and this repository is a fork.
- **[HyperFrames](https://github.com/heygen-com/hyperframes)** (Apache-2.0) inspired the "video as editable code" workflow, timeline model and lint/snapshot tooling. No HyperFrames code is bundled.
- IBM Plex Sans Arabic is bundled under the SIL Open Font License ([`crates/forma-studio/src/fonts/`](crates/forma-studio/src/fonts/)).

Licensed under the **GNU General Public License v3.0 or later** ([LICENSE](LICENSE)), the same license as upstream Forma.
