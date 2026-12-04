# Forma Studio (`forma-studio`)

A **HyperFrames-style 3D video studio, project CLI, parametric registry, and Rust AI agent** built on top of **Forma**. See the [root README](../../README.md) for install, the video workflow, updates and releases, and [CHANGELOG.md](../../CHANGELOG.md) for versions.

- **Opt-in workspace crate** (excluded from `default-members` — adds `0` bytes and `0` MCP tokens to core `forma` / `forma-mcp`).
- **Single native Rust binary** serving a zero-dependency, offline-capable **WebGL2 PBR Studio GUI** with live hot-reload.

---

## Quickstart

```bash
# Build native release binary
cargo build --release -p forma-studio

# 1. Scaffold a new multi-part parametric 3D project
./target/release/forma-studio init my-enclosure --template enclosure
# Templates: short | enclosure | flange | mug | blank

# 2. Launch the interactive WebGL2 Studio GUI (auto-opens browser + live hot-reload)
./target/release/forma-studio preview my-enclosure

# 3. Verify strict watertightness (WT=ok NM=0 B=0) from CLI or CI
./target/release/forma-studio check my-enclosure

# 4. Export all configured CAD/mesh artifacts (.glb, .step, .3mf, .svg, .png) into dist/
./target/release/forma-studio build my-enclosure

# 5. Run the autonomous 3D modeling agent headlessly from CLI
./target/release/forma-studio agent my-enclosure --prompt "add 4 corner mounting ears with M3 holes"
```

---

## Project Structure (Git-Friendly 3D Workspace)

```text
my-enclosure/
├── forma.json           # units ("mm"), live parametric sliders, entry file, export targets
├── design.md            # engineering brief, dimensions, tolerances
├── parts/
│   ├── housing.forma    # modular Forma-Pipe sub-parts using {{param}} variables
│   ├── standoffs.forma
│   └── lid.forma
├── assembly.forma       # composes parts via @include "parts/..." + section()/clearance()
├── assets/              # reference assets (.glb/.obj/.stl) usable via load("assets/...")
└── .forma/
    ├── SKILL.md         # drop-in skill instructions for external coding agents
    └── checkpoints/     # automatic pre/post-edit rollback snapshots
```

---

## AI Agent Providers

Configure directly in the Studio **Settings (⚙)** modal or via environment variables:

| Provider | Environment Variable | Supports Tool Calling + 4-View VLM Critique |
|---|---|---|
| **Anthropic Claude** | `ANTHROPIC_API_KEY` | Yes |
| **OpenAI** | `OPENAI_API_KEY` | Yes |
| **Google Gemini** | `GEMINI_API_KEY` | Yes |
| **OpenRouter** | `OPENROUTER_API_KEY` | Yes |
| **Ollama (Local)** | *(local `127.0.0.1:11434`)* | Yes (OpenAI-compatible) |
| **Local Demo** | *(none required)* | Built-in parametric/registry assistant for offline testing |

You can also use **any external coding agent** (Claude Code, Cursor, Codex, Antigravity) directly on the project folder while `forma-studio preview` is running — the background file watcher recompiles and pushes live updates to the WebGL2 viewport in milliseconds.
