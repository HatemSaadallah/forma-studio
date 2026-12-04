---
name: forma-studio-project
description: Author, verify, and build multi-part parametric 3D models in a Forma Studio project using Forma-Pipe.
---

# Forma Studio Project Skill

This directory is a Git-friendly parametric 3D modeling workspace powered by **Forma**.

## Project Layout
- `forma.json` — Model unit (`mm`/`m`), live parametric sliders (`params`), entry script, and export targets.
- `design.md` — Engineering brief, target dimensions, mating tolerances, and acceptance criteria.
- `parts/*.forma` — Modular sub-parts written in `Forma-Pipe`. Reference `forma.json` parameters with `{{param_name}}`.
- `assembly.forma` — Stitches parts via `@include "parts/..."` and runs spatial queries (`section()`, `clearance()`).

## CLI Commands (Hot-Reload Friendly)
- `forma-studio preview` — Live WebGL2 3D Studio GUI (auto-reloads whenever you edit any file!).
- `forma-studio check` — Bundles and strictly verifies `WT=ok NM=0 B=0` across all parts.
- `forma-studio build` — Exports `.glb`, `.step`, `.3mf`, `.svg` blueprint, and 4-view `.png` into `dist/`.

## Modeling Rules
1. Keep every part strictly watertight (`WT=ok NM=0 B=0`).
2. Make through-hole cutters taller than the target plate to avoid grazing coplanar caps.
3. Apply `bevel(vertical, w)` *before* `shell(t)` when hollowing enclosures.
4. Overlap joined solids slightly (e.g. `0.2 mm`) before `add(...)` so boolean unions stay clean.
