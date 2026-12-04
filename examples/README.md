# Forma Studio — Example Workspaces

Each subdirectory is a self-contained, Git-friendly **Forma Studio** workspace (`forma.json`, `assembly.forma`, `parts/*.forma`, and optional `timeline.json` + voiceover assets).

| Example | Type | Description | Launch UI Command |
|---|---|---|---|
| [`arabic-news-short/`](arabic-news-short/) | 9:16 3D YouTube Short (60s) | Strait of Hormuz 3D diorama with animated tankers, ocean shader, articulated 3D anchor character, kinetic stat overlays, and exact `WordBoundary` RTL Arabic neural voiceover. | `forma-studio preview ./examples/arabic-news-short` |
| [`character-short/`](character-short/) | 9:16 3D Character Short (12s) | **Forma-Bot** 7-part articulated 3D presenter rig + hovering gyroscopic Quantum Core driven by `timeline.json` and neural English voiceover. | `forma-studio preview ./examples/character-short` |
| [`tube-dac-cad/`](tube-dac-cad/) | Parametric 3D CAD Assembly | 10-part strictly watertight (`WT=ok NM=0`) Vacuum-Tube DAC Headphone Amplifier with 6 live parametric sliders and GLB/STEP/3MF/STL/SVG export. | `forma-studio preview ./examples/tube-dac-cad` |

> **HyperFrames Web Composition:** See [`../hyperframes/examples/forma-3d-short/`](../hyperframes/examples/forma-3d-short/) for the Three.js PBR + `hf-seek` composition running inside the official HyperFrames Studio UI.

## Quick Launch (from Repo Root)

```powershell
# Windows PowerShell
.\scripts\launch-ui.ps1                    # Launches arabic-news-short (default)
.\scripts\launch-ui.ps1 -Scene character   # Launches character-short
.\scripts\launch-ui.ps1 -Scene cad         # Launches tube-dac-cad
.\scripts\launch-ui.ps1 -Mode hyperframes  # Launches HyperFrames Web Studio UI
```

```bash
# macOS / Linux
./scripts/launch-ui.sh                     # Launches arabic-news-short (default)
./scripts/launch-ui.sh --scene character   # Launches character-short
./scripts/launch-ui.sh --scene cad         # Launches tube-dac-cad
./scripts/launch-ui.sh --mode hyperframes  # Launches HyperFrames Web Studio UI
```
