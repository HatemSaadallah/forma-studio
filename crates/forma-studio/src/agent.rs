//! Autonomous multi-turn 3D modeling agent in pure Rust.
//! Supports OpenAI-compatible (OpenAI, OpenRouter, Ollama, vLLM), Anthropic Claude,
//! Google Gemini, and a zero-key local parametric assistant (`demo`) for instant testing.

use crate::project::{
    evaluate_project, list_project_files, load_manifest, save_checkpoint, save_manifest,
    safe_project_path, ParamDef,
};
use crate::registry::{get_registry_item, search_registry};
use crate::director::{solve_toric_shot, ShotRequest};
use crate::glb_import::{add_registry_block_to_project, import_external_glb};
use crate::lint::lint_project;
use crate::snapshot::{render_contact_sheet_png, SnapshotOptions};
use crate::timeline::{load_timeline, save_timeline, TimelineDoc};
use crate::tts::{generate_tts, TtsRequest};
use crate::viewport::serialize_project_viewport;
use forma_core::render::{render_quad_png_bytes, render_view_png_bytes};
use forma_lang::{spec_topic, SPEC_PIPE};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentConfig {
    /// "openai" | "openrouter" | "ollama" | "anthropic" | "gemini" | "demo"
    #[serde(default = "default_provider")]
    pub provider: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(default = "default_visual_critique")]
    pub visual_critique: bool,
    #[serde(default = "default_max_steps")]
    pub max_steps: usize,
}

fn default_provider() -> String {
    if std::env::var("ANTHROPIC_API_KEY").is_ok() {
        "anthropic".into()
    } else if std::env::var("GEMINI_API_KEY").is_ok() {
        "gemini".into()
    } else if std::env::var("OPENROUTER_API_KEY").is_ok() {
        "openrouter".into()
    } else if std::env::var("OPENAI_API_KEY").is_ok() {
        "openai".into()
    } else {
        "demo".into()
    }
}

fn default_visual_critique() -> bool {
    true
}

fn default_max_steps() -> usize {
    10
}

impl Default for AgentConfig {
    fn default() -> Self {
        let provider = default_provider();
        let (model, base_url) = default_model_and_url(&provider);
        Self {
            provider,
            api_key: String::new(),
            model,
            base_url,
            visual_critique: true,
            max_steps: 10,
        }
    }
}

pub fn default_model_and_url(provider: &str) -> (String, String) {
    match provider {
        "anthropic" => (
            "claude-sonnet-4-20250514".into(),
            "https://api.anthropic.com/v1/messages".into(),
        ),
        "gemini" => (
            "gemini-2.5-flash".into(),
            "https://generativelanguage.googleapis.com/v1beta".into(),
        ),
        "openrouter" => (
            "anthropic/claude-sonnet-4".into(),
            "https://openrouter.ai/api/v1/chat/completions".into(),
        ),
        "ollama" => (
            "qwen2.5-coder:14b".into(),
            "http://127.0.0.1:11434/v1/chat/completions".into(),
        ),
        "openai" => (
            "gpt-4.1".into(),
            "https://api.openai.com/v1/chat/completions".into(),
        ),
        _ => ("local-parametric-demo".into(), String::new()),
    }
}

impl AgentConfig {
    pub fn resolved_api_key(&self) -> String {
        if !self.api_key.trim().is_empty() {
            return self.api_key.trim().to_string();
        }
        match self.provider.as_str() {
            "anthropic" => std::env::var("ANTHROPIC_API_KEY").unwrap_or_default(),
            "gemini" => std::env::var("GEMINI_API_KEY")
                .or_else(|_| std::env::var("GOOGLE_API_KEY"))
                .unwrap_or_default(),
            "openrouter" => std::env::var("OPENROUTER_API_KEY").unwrap_or_default(),
            "openai" => std::env::var("OPENAI_API_KEY").unwrap_or_default(),
            "ollama" => "ollama".into(),
            _ => String::new(),
        }
    }

    pub fn resolved_model(&self) -> String {
        if !self.model.trim().is_empty() {
            self.model.trim().to_string()
        } else {
            default_model_and_url(&self.provider).0
        }
    }

    pub fn resolved_base_url(&self) -> String {
        if !self.base_url.trim().is_empty() {
            self.base_url.trim().to_string()
        } else {
            default_model_and_url(&self.provider).1
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentTurnRequest {
    pub prompt: String,
    #[serde(default)]
    pub target_part: Option<String>,
    #[serde(default)]
    pub history: Vec<ChatMessage>,
    #[serde(default)]
    pub config: AgentConfig,
}

#[derive(Debug, Clone, Serialize)]
pub struct AgentEvent {
    pub run_id: String,
    pub kind: String,
    pub title: String,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_b64: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AgentTurnResult {
    pub run_id: String,
    pub reply: String,
    pub steps: usize,
    pub mutated: bool,
    pub watertight: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
struct ToolCall {
    id: String,
    name: String,
    arguments: Value,
}

#[derive(Debug, Clone)]
enum ModelTurn {
    Text(String),
    Tools {
        text: Option<String>,
        calls: Vec<ToolCall>,
        raw_assistant: Value,
    },
}

struct ToolExecOutcome {
    text: String,
    image_png_b64: Option<String>,
    mutated: bool,
}

pub fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn system_prompt(root: &Path, target_part: Option<&str>, visual_critique: bool) -> String {
    let manifest = load_manifest(root).unwrap_or_default();
    let files = list_project_files(root)
        .unwrap_or_default()
        .into_iter()
        .map(|f| f.path)
        .collect::<Vec<_>>()
        .join(", ");
    let params_json = serde_json::to_string_pretty(&manifest.params).unwrap_or_else(|_| "{}".into());
    let design_md = fs::read_to_string(root.join("design.md")).unwrap_or_default();
    let obs_text = match evaluate_project(root, true, None) {
        Ok(ev) => ev.observation.text,
        Err(e) => format!("CURRENT EVAL ERROR: {e}"),
    };
    let timeline = load_timeline(root);
    let tl_summary = format!(
        "title='{}', aspect={}, duration={}s, rig_nodes={}, shots={}, animations={}, captions={}",
        timeline.title,
        timeline.aspect,
        timeline.duration,
        timeline.rig.len(),
        timeline.shots.len(),
        timeline.animations.len(),
        timeline.captions.len()
    );
    let target_note = target_part
        .filter(|s| !s.trim().is_empty())
        .map(|p| {
            format!(
                "\nACTIVE USER SELECTION: The user clicked part `{p}` in the 3D viewport. Focus changes on `{p}` unless they ask to modify other parts."
            )
        })
        .unwrap_or_default();
    let visual_rule = if visual_critique {
        "6. After geometry edits pass strict eval, call `inspect_visual` (view=\"quad\") to visually inspect the 4-view render, verify proportions/alignments/aesthetics, and refine once if anything looks off."
    } else {
        "6. You may optionally call `inspect_visual` if you want to verify proportions."
    };

    format!(
        r#"You are Forma Studio Agent — an autonomous 3D modeling & 3D video director agent (HyperFrames for 3D) powered by Forma (pure-Rust watertight 3D kernel).

WORKFLOW RULES:
1. Keep the project clean and modular: `forma.json` (unit + params), `design.md` (brief), `parts/*.forma` (individual parts using `{{{{param}}}}` placeholders), `assembly.forma` (`@include "parts/..."`), and `timeline.json` (3D character rig pivots, multi-shot camera choreography, procedural animations, and YouTube Shorts kinetic captions). Prefix temporary construction helpers with `_` (e.g. `_foot_unit`) so only final assembly parts render.
2. When asked to create a 3D video, Short, or animated character scene:
   - Build articulated character parts cleanly (e.g. `bot_leg_l`, `bot_leg_r`, `bot_torso`, `bot_head`, `bot_visor`, `bot_arm_l`, `bot_arm_r` — or fetch `robo_host` & `studio_stage` via `registry_search`).
   - Author `timeline.json` via `write_timeline` with:
     - `rig`: parent-child bone pivots (`root`, `torso`, `head`, `arm_l`, `arm_r`, `leg_l`, `leg_r`, `prop`).
     - `shots`: multi-shot camera keyframes (`yaw_from/to`, `pitch_from/to`, `dist_from/to`, `target`, optional `clip_axis` cutaway).
     - `animations`: character behaviors (`idle`, `wave`, `talk`, `point_right`, `point_left`, `walk`, `celebrate`, `nod`) and prop actions (`spin`, `hover`, `pop_in`, `explode_z`, `keyframe`).
     - `captions`: high-energy word-highlighted captions (`hook` or `subtitle`, auto-populated with exact word timestamps by `generate_tts`).
     - `overlays`: HyperFrames-style broadcast stat cards (`stat_card` with `value`/`title`), news chyrons, and `source_pill` attribution badges timed to key spoken moments.
   - Call `generate_tts` to synthesize multilingual voiceover audio (Arabic, English, etc.) with automatic word-level subtitle sync!
3. Always read relevant files / timeline before editing so you preserve existing parts and parameters.
4. Always run `eval_project` after geometry edits and guarantee `WT=ok`, `NM=0`, `B=0` (strict watertight manifold).
5. Expose key dimensions as clean parametric sliders via `set_params`.
{visual_rule}
7. Keep your final reply concise: summarize geometry, animations/shots added, exact dimensions/watertightness, and how to play/record the 3D video in Studio.

FORMA-PIPE LANGUAGE SPEC:
{SPEC_PIPE}

CURRENT PROJECT STATE:
- Name: {name} (unit: {unit}, entry: {entry})
- Files: {files}
- Video Timeline (`timeline.json`): {tl_summary}
- Parameters (`forma.json`):
{params_json}
- Current Invariants:
{obs_text}
- `design.md`:
{design_md}{target_note}
"#,
        name = manifest.name,
        unit = manifest.unit,
        entry = manifest.entry,
    )
}

fn tool_definitions_generic() -> Vec<Value> {
    vec![
        json!({
            "name": "list_files",
            "description": "List all project files and current forma.json parameters.",
            "parameters": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "read_file",
            "description": "Read a text file in the project (e.g. assembly.forma, parts/housing.forma, design.md, forma.json).",
            "parameters": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Relative project path" }
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "write_file",
            "description": "Create or overwrite a project file (.forma, design.md, etc.). Remember to @include new parts in assembly.forma.",
            "parameters": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Relative project path (e.g. parts/lid.forma)" },
                    "content": { "type": "string", "description": "Complete file contents" }
                },
                "required": ["path", "content"]
            }
        }),
        json!({
            "name": "set_params",
            "description": "Add or update live parametric sliders in forma.json (used as {{name}} in .forma files).",
            "parameters": {
                "type": "object",
                "properties": {
                    "unit": { "type": "string", "description": "Optional unit override: mm, cm, m, in" },
                    "params": {
                        "type": "object",
                        "description": "Map of param_name -> { value, min, max, step, label, description }"
                    }
                },
                "required": ["params"]
            }
        }),
        json!({
            "name": "eval_project",
            "description": "Bundle and strictly evaluate the project in Forma. Verifies watertightness (WT=ok NM=0 B=0), bbox, volume, genus, and spatial queries.",
            "parameters": {
                "type": "object",
                "properties": {
                    "strict": { "type": "boolean", "description": "Default true; reject non-manifold solids" }
                }
            }
        }),
        json!({
            "name": "inspect_visual",
            "description": "Render Forma's native 4-view studio PNG (or a specific angle) for visual self-critique of proportions, bevels, and part alignment.",
            "parameters": {
                "type": "object",
                "properties": {
                    "view": { "type": "string", "description": "quad (default), front, right, top, iso" },
                    "part": { "type": "string", "description": "Optional single part name to isolate" }
                }
            }
        }),
        json!({
            "name": "registry_search",
            "description": "Search the built-in library of verified watertight Forma-Pipe components (flange, enclosure, bolt, boss, bracket, pipe, duct, mug, vent, knob).",
            "parameters": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Search keywords (or empty to list all)" }
                }
            }
        }),
        json!({
            "name": "spec_topic",
            "description": "Load advanced Forma-Pipe syntax on demand: deform, curves, uv, remesh, scene.",
            "parameters": {
                "type": "object",
                "properties": {
                    "topic": { "type": "string" }
                },
                "required": ["topic"]
            }
        }),
        json!({
            "name": "read_timeline",
            "description": "Read the project's 3D video timeline.json (aspect, duration, character rig pivots, camera shots, animations, kinetic captions).",
            "parameters": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "write_timeline",
            "description": "Write or update timeline.json to direct 3D camera shots, character rig animations (wave, talk, walk, point_right, celebrate, idle), prop motions (spin, hover, pop_in, explode_z, keyframe), and word-highlighted captions.",
            "parameters": {
                "type": "object",
                "properties": {
                    "timeline": { "type": "object", "description": "Full TimelineDoc JSON object" }
                },
                "required": ["timeline"]
            }
        }),
        json!({
            "name": "generate_tts",
            "description": "Synthesize a voiceover MP3 (Arabic, English, French, etc.) and automatically attach it to timeline.json. Supports 'edge' (free neural voices like ar-SA-HamedNeural, en-US-AndrewNeural), 'openai', and 'elevenlabs'. Automatically re-syncs any @word('...') cues!",
            "parameters": {
                "type": "object",
                "properties": {
                    "text": { "type": "string", "description": "Narration script to speak (leave empty with from_timeline=true to voice timeline captions)" },
                    "provider": { "type": "string", "description": "edge (default, free), openai, or elevenlabs" },
                    "voice": { "type": "string", "description": "Voice name/ID e.g. ar-SA-HamedNeural, ar-EG-ShakirNeural, en-US-AndrewNeural, onyx" },
                    "rate": { "type": "string", "description": "Speed adjustment for edge TTS e.g. +10%, +0%, -5%" },
                    "from_timeline": { "type": "boolean" }
                }
            }
        }),
        json!({
            "name": "add_camera_shot",
            "description": "Solve & add an auto-framed, un-occluded Toric camera shot to timeline.json. Supports semantic styles ('establish', 'hero', 'medium', 'closeup', 'over-shoulder', 'low-angle', 'top-down', 'cutaway') and @word('...') cue triggers.",
            "parameters": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Optional shot ID (e.g. 'shot_2')" },
                    "at": { "type": "string", "description": "Time span or cue e.g. '0..4.5' or \"@word('هرمز')..@word('برنت')\" or \"@word('quantum')\"" },
                    "dur": { "type": "number", "description": "Duration in seconds when `at` is a single cue" },
                    "style": { "type": "string", "description": "establish | hero | medium | closeup | over-shoulder | low-angle | top-down | cutaway" },
                    "focus": { "type": "string", "description": "Part name, comma-separated parts, character prefix, or 'all'" },
                    "from_subject": { "type": "string", "description": "Foreground character/part for 'over-shoulder' shots" },
                    "orbit_deg": { "type": "number", "description": "Orbit sweep angle in degrees" },
                    "dolly": { "type": "number", "description": "Distance multiplier (<1 pushes in, >1 pulls out)" }
                },
                "required": ["at", "style", "focus"]
            }
        }),
        json!({
            "name": "lint_scene",
            "description": "Run the 3D Spatial, Physics & Camera Linter (<30ms): checks manifold geometry, @word/@cue triggers, floating objects, part collisions, 9:16 safe-zone cropping, and raycast camera occlusions.",
            "parameters": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "inspect_contact_sheet",
            "description": "Render a 4x3 (12-frame) multi-timestamp storyboard PNG across timeline.json with 9:16 safe-zone guides and timecodes so you can visually critique pacing, framing, and motion in one glance.",
            "parameters": {
                "type": "object",
                "properties": {
                    "cols": { "type": "integer", "description": "Grid columns (default 4)" },
                    "rows": { "type": "integer", "description": "Grid rows (default 3)" }
                }
            }
        }),
        json!({
            "name": "import_glb_asset",
            "description": "Import an external .glb/.vrm 3D model into assets/ + forma.json OR add a verified Forma-Pipe block from the registry (`block_id`).",
            "parameters": {
                "type": "object",
                "properties": {
                    "glb_path": { "type": "string", "description": "Path to .glb/.vrm file to import" },
                    "block_id": { "type": "string", "description": "Alternatively, a verified registry block ID (e.g. 'robo_host', 'studio_stage')" },
                    "as_name": { "type": "string", "description": "Scene part name" },
                    "target_size": { "type": "number", "description": "Optional max dimension in project units" },
                    "pos": { "type": "array", "items": { "type": "number" }, "description": "[x, y, z] placement" }
                }
            }
        }),
    ]
}

fn execute_tool(
    root: &Path,
    name: &str,
    args: &Value,
    pre_checkpoint_saved: &mut bool,
    prompt_label: &str,
) -> ToolExecOutcome {
    match name {
        "list_files" => {
            let files = list_project_files(root).unwrap_or_default();
            let manifest = load_manifest(root).unwrap_or_default();
            let text = json!({
                "files": files,
                "unit": manifest.unit,
                "entry": manifest.entry,
                "params": manifest.params,
            })
            .to_string();
            ToolExecOutcome {
                text,
                image_png_b64: None,
                mutated: false,
            }
        }
        "read_file" => {
            let Some(rel) = args.get("path").and_then(|v| v.as_str()) else {
                return ToolExecOutcome {
                    text: "ERR: missing 'path'".into(),
                    image_png_b64: None,
                    mutated: false,
                };
            };
            let res = safe_project_path(root, rel)
                .and_then(|p| fs::read_to_string(&p).map_err(|e| format!("read '{rel}': {e}")));
            ToolExecOutcome {
                text: res.unwrap_or_else(|e| format!("ERR: {e}")),
                image_png_b64: None,
                mutated: false,
            }
        }
        "write_file" => {
            let Some(rel) = args.get("path").and_then(|v| v.as_str()) else {
                return ToolExecOutcome {
                    text: "ERR: missing 'path'".into(),
                    image_png_b64: None,
                    mutated: false,
                };
            };
            let Some(content) = args.get("content").and_then(|v| v.as_str()) else {
                return ToolExecOutcome {
                    text: "ERR: missing 'content'".into(),
                    image_png_b64: None,
                    mutated: false,
                };
            };
            if !*pre_checkpoint_saved {
                let eval_before = evaluate_project(root, true, None).ok();
                let _ = save_checkpoint(
                    root,
                    &format!("Before: {}", truncate_str(prompt_label, 38)),
                    "agent",
                    eval_before.as_ref(),
                );
                *pre_checkpoint_saved = true;
            }
            let res = safe_project_path(root, rel).and_then(|p| {
                if let Some(parent) = p.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                fs::write(&p, content).map_err(|e| format!("write '{rel}': {e}"))
            });
            match res {
                Ok(()) => ToolExecOutcome {
                    text: format!("OK wrote '{}' ({} bytes)", rel, content.len()),
                    image_png_b64: None,
                    mutated: true,
                },
                Err(e) => ToolExecOutcome {
                    text: format!("ERR: {e}"),
                    image_png_b64: None,
                    mutated: false,
                },
            }
        }
        "set_params" => {
            if !*pre_checkpoint_saved {
                let eval_before = evaluate_project(root, true, None).ok();
                let _ = save_checkpoint(
                    root,
                    &format!("Before: {}", truncate_str(prompt_label, 38)),
                    "agent",
                    eval_before.as_ref(),
                );
                *pre_checkpoint_saved = true;
            }
            let mut manifest = match load_manifest(root) {
                Ok(m) => m,
                Err(e) => {
                    return ToolExecOutcome {
                        text: format!("ERR: {e}"),
                        image_png_b64: None,
                        mutated: false,
                    };
                }
            };
            if let Some(u) = args.get("unit").and_then(|v| v.as_str()) {
                if !u.trim().is_empty() {
                    manifest.unit = u.trim().to_string();
                }
            }
            let mut updated = Vec::new();
            if let Some(obj) = args.get("params").and_then(|v| v.as_object()) {
                for (k, v) in obj {
                    if let Some(num) = v.as_f64() {
                        if let Some(existing) = manifest.params.get_mut(k) {
                            existing.value = num;
                            if num < existing.min {
                                existing.min = num;
                            }
                            if num > existing.max {
                                existing.max = num;
                            }
                        } else {
                            manifest.params.insert(
                                k.clone(),
                                ParamDef {
                                    value: num,
                                    min: (num * 0.25).min(num - 5.0),
                                    max: (num * 2.5).max(num + 20.0),
                                    step: if num.abs() < 5.0 { 0.25 } else { 1.0 },
                                    label: k.replace('_', " "),
                                    description: String::new(),
                                },
                            );
                        }
                        updated.push(format!("{k}={num}"));
                    } else if let Ok(def) = serde_json::from_value::<ParamDef>(v.clone()) {
                        updated.push(format!("{k}={}", def.value));
                        manifest.params.insert(k.clone(), def);
                    }
                }
            }
            match save_manifest(root, &manifest) {
                Ok(()) => ToolExecOutcome {
                    text: format!("OK updated params: {}", updated.join(", ")),
                    image_png_b64: None,
                    mutated: true,
                },
                Err(e) => ToolExecOutcome {
                    text: format!("ERR: {e}"),
                    image_png_b64: None,
                    mutated: false,
                },
            }
        }
        "eval_project" => {
            let strict = args
                .get("strict")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            match evaluate_project(root, strict, None) {
                Ok(ev) => ToolExecOutcome {
                    text: ev.observation.text,
                    image_png_b64: None,
                    mutated: false,
                },
                Err(e) => ToolExecOutcome {
                    text: format!("EVAL ERROR (strict={strict}): {e}"),
                    image_png_b64: None,
                    mutated: false,
                },
            }
        }
        "inspect_visual" => {
            let view = args
                .get("view")
                .and_then(|v| v.as_str())
                .unwrap_or("quad");
            let part = args.get("part").and_then(|v| v.as_str());
            match evaluate_project(root, false, None) {
                Ok(ev) => {
                    let mesh_res = if let Some(p) = part.filter(|s| !s.is_empty()) {
                        ev.scene.merged_mesh(Some(p)).map_err(|e| e.to_string())
                    } else {
                        merge_all_scene_parts(&ev.scene)
                    };
                    match mesh_res.and_then(|m| {
                        if view == "quad" {
                            render_quad_png_bytes(&m, 512)
                        } else {
                            render_view_png_bytes(&m, 512, view)
                        }
                    }) {
                        Ok(png) => {
                            let b64 = base64_encode(&png);
                            ToolExecOutcome {
                                text: format!(
                                    "Rendered {} preview ({} KB). Inspect proportions, silhouette, part alignment, and bevels carefully.\n{}",
                                    view,
                                    png.len() / 1024,
                                    ev.observation.text
                                ),
                                image_png_b64: Some(b64),
                                mutated: false,
                            }
                        }
                        Err(e) => ToolExecOutcome {
                            text: format!("RENDER ERR: {e}"),
                            image_png_b64: None,
                            mutated: false,
                        },
                    }
                }
                Err(e) => ToolExecOutcome {
                    text: format!("EVAL ERR before render: {e}"),
                    image_png_b64: None,
                    mutated: false,
                },
            }
        }
        "registry_search" => {
            let q = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let hits = search_registry(q);
            let payload: Vec<Value> = hits
                .into_iter()
                .map(|i| {
                    json!({
                        "id": i.id,
                        "name": i.name,
                        "category": i.category,
                        "description": i.description,
                        "unit": i.unit,
                        "code": i.code
                    })
                })
                .collect();
            ToolExecOutcome {
                text: serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "[]".into()),
                image_png_b64: None,
                mutated: false,
            }
        }
        "spec_topic" => {
            let t = args.get("topic").and_then(|v| v.as_str()).unwrap_or("");
            let text = spec_topic(t)
                .map(|s| s.to_string())
                .unwrap_or_else(|e| format!("ERR: {e}"));
            ToolExecOutcome {
                text,
                image_png_b64: None,
                mutated: false,
            }
        }
        "read_timeline" => {
            let doc = load_timeline(root);
            ToolExecOutcome {
                text: serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{}".into()),
                image_png_b64: None,
                mutated: false,
            }
        }
        "write_timeline" => {
            let Some(tl_val) = args.get("timeline") else {
                return ToolExecOutcome {
                    text: "ERR: missing 'timeline' object".into(),
                    image_png_b64: None,
                    mutated: false,
                };
            };
            match serde_json::from_value::<TimelineDoc>(tl_val.clone()) {
                Ok(doc) => {
                    if !*pre_checkpoint_saved {
                        let eval_before = evaluate_project(root, true, None).ok();
                        let _ = save_checkpoint(
                            root,
                            &format!("Before: {}", truncate_str(prompt_label, 38)),
                            "agent",
                            eval_before.as_ref(),
                        );
                        *pre_checkpoint_saved = true;
                    }
                    match save_timeline(root, &doc) {
                        Ok(()) => ToolExecOutcome {
                            text: format!(
                                "OK saved timeline.json ({}, {}s, {} shots, {} animations, {} captions)",
                                doc.aspect,
                                doc.duration,
                                doc.shots.len(),
                                doc.animations.len(),
                                doc.captions.len()
                            ),
                            image_png_b64: None,
                            mutated: true,
                        },
                        Err(e) => ToolExecOutcome {
                            text: format!("ERR: {e}"),
                            image_png_b64: None,
                            mutated: false,
                        },
                    }
                }
                Err(e) => ToolExecOutcome {
                    text: format!("ERR invalid timeline JSON: {e}"),
                    image_png_b64: None,
                    mutated: false,
                },
            }
        }
        "generate_tts" => {
            let tts_req: TtsRequest = serde_json::from_value(args.clone()).unwrap_or_default();
            match generate_tts(root, &tts_req) {
                Ok(res) => ToolExecOutcome {
                    text: format!(
                        "OK generated TTS audio '{}' ({} KB, provider={}, voice={}, rtl={}, attached_to_timeline={})",
                        res.path,
                        res.bytes / 1024,
                        res.provider,
                        res.voice,
                        res.rtl_detected,
                        res.attached_to_timeline
                    ),
                    image_png_b64: None,
                    mutated: true,
                },
                Err(e) => ToolExecOutcome {
                    text: format!("TTS ERR: {e}"),
                    image_png_b64: None,
                    mutated: false,
                },
            }
        }
        "add_camera_shot" => {
            let shot_req: ShotRequest = serde_json::from_value(args.clone()).unwrap_or_default();
            let manifest = load_manifest(root).unwrap_or_default();
            match evaluate_project(root, false, None) {
                Ok(ev) => {
                    let vp = serialize_project_viewport(root, &ev.scene, &manifest);
                    let mut tl = load_timeline(root);
                    match solve_toric_shot(&vp, &tl, &shot_req) {
                        Ok(shot) => {
                            if let Some(pos) = tl.shots.iter().position(|s| s.id == shot.id) {
                                tl.shots[pos] = shot.clone();
                            } else {
                                tl.shots.push(shot.clone());
                            }
                            tl.shots.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap_or(std::cmp::Ordering::Equal));
                            let _ = save_timeline(root, &tl);
                            ToolExecOutcome {
                                text: format!(
                                    "OK solved Toric shot '{}' ({:.2}s..{:.2}s, style={}, focus={}, dist={:.1}->{:.1}, yaw={:.2}->{:.2})",
                                    shot.id, shot.start, shot.end, shot_req.style, shot_req.focus, shot.dist_from, shot.dist_to, shot.yaw_from, shot.yaw_to
                                ),
                                image_png_b64: None,
                                mutated: true,
                            }
                        }
                        Err(e) => ToolExecOutcome {
                            text: format!("SHOT ERR: {e}"),
                            image_png_b64: None,
                            mutated: false,
                        },
                    }
                }
                Err(e) => ToolExecOutcome {
                    text: format!("EVAL ERR: {e}"),
                    image_png_b64: None,
                    mutated: false,
                },
            }
        }
        "lint_scene" => match lint_project(root) {
            Ok(rep) => ToolExecOutcome {
                text: rep.summary_text,
                image_png_b64: None,
                mutated: false,
            },
            Err(e) => ToolExecOutcome {
                text: format!("LINT ERR: {e}"),
                image_png_b64: None,
                mutated: false,
            },
        },
        "inspect_contact_sheet" => {
            let mut opts = SnapshotOptions::default();
            if let Some(c) = args.get("cols").and_then(|v| v.as_u64()) {
                opts.cols = c as usize;
            }
            if let Some(r) = args.get("rows").and_then(|v| v.as_u64()) {
                opts.rows = r as usize;
            }
            match render_contact_sheet_png(root, &opts) {
                Ok((png, res)) => ToolExecOutcome {
                    text: format!(
                        "Rendered {}x{} contact-sheet PNG ({} tiles across {:?}s, {} KB in {:.1}ms). Inspect camera framing, 9:16 safe-zones, and animation progression.",
                        opts.cols, opts.rows, res.tiles, res.timestamps, res.bytes / 1024, res.elapsed_ms
                    ),
                    image_png_b64: Some(base64_encode(&png)),
                    mutated: false,
                },
                Err(e) => ToolExecOutcome {
                    text: format!("SNAPSHOT ERR: {e}"),
                    image_png_b64: None,
                    mutated: false,
                },
            }
        }
        "import_glb_asset" => {
            let as_name = args.get("as_name").and_then(|v| v.as_str());
            if let Some(block_id) = args.get("block_id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                match add_registry_block_to_project(root, block_id, as_name) {
                    Ok(rel) => ToolExecOutcome {
                        text: format!("OK added registry block '{block_id}' into {rel} and wired @include"),
                        image_png_b64: None,
                        mutated: true,
                    },
                    Err(e) => ToolExecOutcome {
                        text: format!("BLOCK ERR: {e}"),
                        image_png_b64: None,
                        mutated: false,
                    },
                }
            } else if let Some(glb_p) = args.get("glb_path").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                let target_size = args.get("target_size").and_then(|v| v.as_f64());
                let pos = args
                    .get("pos")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        [
                            a.first().and_then(|x| x.as_f64()).unwrap_or(0.0),
                            a.get(1).and_then(|x| x.as_f64()).unwrap_or(0.0),
                            a.get(2).and_then(|x| x.as_f64()).unwrap_or(0.0),
                        ]
                    })
                    .unwrap_or([0.0, 0.0, 0.0]);
                let src = std::path::Path::new(glb_p);
                let resolved = if src.is_absolute() { src.to_path_buf() } else { root.join(src) };
                match import_external_glb(root, &resolved, as_name, target_size, 1.0, pos, [0.0; 3], true) {
                    Ok((def, sum)) => ToolExecOutcome {
                        text: format!(
                            "OK imported '{}' ({} tris, size=[{:.1},{:.1},{:.1}], clips={:?})",
                            def.name, sum.triangles, sum.size[0], sum.size[1], sum.size[2], sum.animation_clips
                        ),
                        image_png_b64: None,
                        mutated: true,
                    },
                    Err(e) => ToolExecOutcome {
                        text: format!("GLB IMPORT ERR: {e}"),
                        image_png_b64: None,
                        mutated: false,
                    },
                }
            } else {
                ToolExecOutcome {
                    text: "ERR: provide either 'glb_path' or 'block_id'".into(),
                    image_png_b64: None,
                    mutated: false,
                }
            }
        }
        other => ToolExecOutcome {
            text: format!("ERR: unknown tool '{other}'"),
            image_png_b64: None,
            mutated: false,
        },
    }
}

pub fn visible_part_names(scene: &forma_core::Scene) -> Vec<String> {
    let all = scene.part_names();
    let filtered: Vec<String> = all
        .iter()
        .filter(|n| !n.starts_with('_'))
        .cloned()
        .collect();
    if filtered.is_empty() {
        all
    } else {
        filtered
    }
}

pub fn merge_all_scene_parts(scene: &forma_core::Scene) -> Result<forma_core::PolyMesh, String> {
    let names = visible_part_names(scene);
    if names.is_empty() {
        return Err("scene has no parts".into());
    }
    let mut iter = names.into_iter();
    let first = iter.next().unwrap();
    let mut combined = (**scene.get_part(&first).map_err(|e| e.to_string())?).clone();
    for name in iter {
        if let Ok(m) = scene.get_part(&name) {
            combined.append_mesh(m);
        }
    }
    Ok(combined)
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let mut out: String = trimmed.chars().take(max_chars).collect();
        out.push_str("...");
        out
    }
}

/// Run a complete autonomous 3D agent turn, streaming live `AgentEvent` updates via `emit`.
pub fn run_agent_turn<F>(
    root: &Path,
    run_id: &str,
    req: &AgentTurnRequest,
    mut emit: F,
) -> AgentTurnResult
where
    F: FnMut(AgentEvent),
{
    let mut cfg = req.config.clone();
    if cfg.max_steps == 0 {
        cfg.max_steps = 10;
    }

    // If user didn't configure a key for a cloud provider, fall back gracefully with a clear message
    let provider = cfg.provider.to_lowercase();
    if provider == "demo" {
        return run_demo_agent(root, run_id, req, emit);
    }

    let api_key = cfg.resolved_api_key();
    if api_key.is_empty() && provider != "ollama" {
        let msg = format!(
            "No API key configured for provider '{provider}'. Open Settings (gear icon) to add an API key, set {env_hint}, or switch to 'Local Demo' mode.",
            env_hint = match provider.as_str() {
                "anthropic" => "ANTHROPIC_API_KEY",
                "gemini" => "GEMINI_API_KEY",
                "openrouter" => "OPENROUTER_API_KEY",
                _ => "OPENAI_API_KEY",
            }
        );
        emit(AgentEvent {
            run_id: run_id.into(),
            kind: "error".into(),
            title: "Missing API Key".into(),
            detail: msg.clone(),
            image_b64: None,
        });
        return AgentTurnResult {
            run_id: run_id.into(),
            reply: msg.clone(),
            steps: 0,
            mutated: false,
            watertight: true,
            error: Some(msg),
        };
    }

    let sys = system_prompt(root, req.target_part.as_deref(), cfg.visual_critique);
    let model = cfg.resolved_model();
    let base_url = cfg.resolved_base_url();

    emit(AgentEvent {
        run_id: run_id.into(),
        kind: "status".into(),
        title: format!("Planning with {provider} ({model})"),
        detail: truncate_str(&req.prompt, 120),
        image_b64: None,
    });

    let mut pre_cp_saved = false;
    let mut any_mutated = false;

    let outcome = match provider.as_str() {
        "anthropic" => run_anthropic_loop(
            root,
            run_id,
            &api_key,
            &model,
            &base_url,
            &sys,
            req,
            cfg.max_steps,
            &mut pre_cp_saved,
            &mut any_mutated,
            &mut emit,
        ),
        "gemini" => run_gemini_loop(
            root,
            run_id,
            &api_key,
            &model,
            &base_url,
            &sys,
            req,
            cfg.max_steps,
            &mut pre_cp_saved,
            &mut any_mutated,
            &mut emit,
        ),
        _ => run_openai_loop(
            root,
            run_id,
            &api_key,
            &model,
            &base_url,
            &sys,
            req,
            cfg.max_steps,
            &mut pre_cp_saved,
            &mut any_mutated,
            &mut emit,
        ),
    };

    let (reply, steps, err) = match outcome {
        Ok((text, s)) => (text, s, None),
        Err(e) => {
            emit(AgentEvent {
                run_id: run_id.into(),
                kind: "error".into(),
                title: "Agent error".into(),
                detail: e.clone(),
                image_b64: None,
            });
            (format!("Error: {e}"), 0, Some(e))
        }
    };

    let final_eval = evaluate_project(root, true, None).ok();
    let watertight = final_eval
        .as_ref()
        .map(|ev| ev.observation.ok)
        .unwrap_or(false);

    if any_mutated {
        let _ = save_checkpoint(
            root,
            &format!("Agent: {}", truncate_str(&req.prompt, 42)),
            "agent",
            final_eval.as_ref(),
        );
        emit(AgentEvent {
            run_id: run_id.into(),
            kind: "scene_changed".into(),
            title: "Checkpoint saved".into(),
            detail: if watertight {
                "Verified watertight solid (WT=ok NM=0)".into()
            } else {
                "Geometry saved (check diagnostics)".into()
            },
            image_b64: None,
        });
    }

    emit(AgentEvent {
        run_id: run_id.into(),
        kind: "assistant".into(),
        title: "Done".into(),
        detail: reply.clone(),
        image_b64: None,
    });
    emit(AgentEvent {
        run_id: run_id.into(),
        kind: "done".into(),
        title: "Turn complete".into(),
        detail: String::new(),
        image_b64: None,
    });

    AgentTurnResult {
        run_id: run_id.into(),
        reply,
        steps,
        mutated: any_mutated,
        watertight,
        error: err,
    }
}

fn http_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .into()
}

fn run_openai_loop<F>(
    root: &Path,
    run_id: &str,
    api_key: &str,
    model: &str,
    url: &str,
    sys: &str,
    req: &AgentTurnRequest,
    max_steps: usize,
    pre_cp_saved: &mut bool,
    any_mutated: &mut bool,
    emit: &mut F,
) -> Result<(String, usize), String>
where
    F: FnMut(AgentEvent),
{
    let tools: Vec<Value> = tool_definitions_generic()
        .into_iter()
        .map(|t| {
            json!({
                "type": "function",
                "function": {
                    "name": t["name"],
                    "description": t["description"],
                    "parameters": t["parameters"],
                }
            })
        })
        .collect();

    let mut messages = vec![json!({ "role": "system", "content": sys })];
    for h in req.history.iter().rev().take(8).rev() {
        messages.push(json!({ "role": h.role, "content": h.content }));
    }
    messages.push(json!({ "role": "user", "content": req.prompt }));

    let client = http_agent();

    for step in 1..=max_steps {
        let body = json!({
            "model": model,
            "messages": messages,
            "tools": tools,
            "tool_choice": "auto",
            "temperature": 0.2,
        });
        let mut r = client
            .post(url)
            .header("Content-Type", "application/json");
        if !api_key.is_empty() {
            r = r.header("Authorization", &format!("Bearer {api_key}"));
        }
        let mut resp = r
            .send_json(&body)
            .map_err(|e| format!("OpenAI-compatible request failed: {e}"))?;
        let val: Value = resp
            .body_mut()
            .read_json()
            .map_err(|e| format!("failed to parse JSON response: {e}"))?;

        let msg = val
            .pointer("/choices/0/message")
            .ok_or_else(|| format!("unexpected API response: {val}"))?
            .clone();

        let turn = parse_openai_turn(&msg)?;
        match turn {
            ModelTurn::Text(t) => return Ok((t, step)),
            ModelTurn::Tools {
                text,
                calls,
                raw_assistant,
            } => {
                if let Some(note) = text.filter(|s| !s.trim().is_empty()) {
                    emit(AgentEvent {
                        run_id: run_id.into(),
                        kind: "status".into(),
                        title: format!("Step {step}"),
                        detail: note,
                        image_b64: None,
                    });
                }
                messages.push(raw_assistant);

                let mut pending_images = Vec::new();
                for call in calls {
                    emit(AgentEvent {
                        run_id: run_id.into(),
                        kind: "tool_call".into(),
                        title: call.name.clone(),
                        detail: truncate_str(&call.arguments.to_string(), 180),
                        image_b64: None,
                    });
                    let out = execute_tool(root, &call.name, &call.arguments, pre_cp_saved, &req.prompt);
                    if out.mutated {
                        *any_mutated = true;
                        emit(AgentEvent {
                            run_id: run_id.into(),
                            kind: "scene_changed".into(),
                            title: format!("Updated via {}", call.name),
                            detail: truncate_str(&out.text, 140),
                            image_b64: None,
                        });
                    }
                    emit(AgentEvent {
                        run_id: run_id.into(),
                        kind: if out.image_png_b64.is_some() {
                            "visual"
                        } else {
                            "tool_result"
                        }
                        .into(),
                        title: format!("{} result", call.name),
                        detail: truncate_str(&out.text, 260),
                        image_b64: out.image_png_b64.clone(),
                    });
                    messages.push(json!({
                        "role": "tool",
                        "tool_call_id": call.id,
                        "content": out.text
                    }));
                    if let Some(b64) = out.image_png_b64 {
                        pending_images.push(b64);
                    }
                }
                if !pending_images.is_empty() {
                    let mut parts = vec![json!({
                        "type": "text",
                        "text": "Here is the rendered 4-view studio preview from inspect_visual. Critique proportions, alignment, wall thickness, and polish; fix any issues or summarize if clean."
                    })];
                    for b64 in pending_images {
                        parts.push(json!({
                            "type": "image_url",
                            "image_url": { "url": format!("data:image/png;base64,{b64}") }
                        }));
                    }
                    messages.push(json!({ "role": "user", "content": parts }));
                }
            }
        }
    }

    Ok((
        "Reached maximum tool iterations. Inspect the live 3D viewport and checkpoints to continue.".into(),
        max_steps,
    ))
}

fn parse_openai_turn(msg: &Value) -> Result<ModelTurn, String> {
    let content = msg
        .get("content")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    if let Some(tcs) = msg.get("tool_calls").and_then(|v| v.as_array()) {
        if !tcs.is_empty() {
            let mut calls = Vec::new();
            for tc in tcs {
                let id = tc
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("call_0")
                    .to_string();
                let name = tc
                    .pointer("/function/name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let arg_str = tc
                    .pointer("/function/arguments")
                    .and_then(|v| v.as_str())
                    .unwrap_or("{}");
                let arguments = serde_json::from_str(arg_str).unwrap_or_else(|_| json!({}));
                calls.push(ToolCall {
                    id,
                    name,
                    arguments,
                });
            }
            return Ok(ModelTurn::Tools {
                text: content,
                calls,
                raw_assistant: msg.clone(),
            });
        }
    }
    Ok(ModelTurn::Text(content.unwrap_or_default()))
}

fn run_anthropic_loop<F>(
    root: &Path,
    run_id: &str,
    api_key: &str,
    model: &str,
    url: &str,
    sys: &str,
    req: &AgentTurnRequest,
    max_steps: usize,
    pre_cp_saved: &mut bool,
    any_mutated: &mut bool,
    emit: &mut F,
) -> Result<(String, usize), String>
where
    F: FnMut(AgentEvent),
{
    let tools: Vec<Value> = tool_definitions_generic()
        .into_iter()
        .map(|t| {
            json!({
                "name": t["name"],
                "description": t["description"],
                "input_schema": t["parameters"],
            })
        })
        .collect();

    let mut messages = Vec::new();
    for h in req.history.iter().rev().take(8).rev() {
        let role = if h.role == "assistant" {
            "assistant"
        } else {
            "user"
        };
        messages.push(json!({ "role": role, "content": h.content }));
    }
    messages.push(json!({ "role": "user", "content": req.prompt }));

    let client = http_agent();

    for step in 1..=max_steps {
        let body = json!({
            "model": model,
            "max_tokens": 4096,
            "system": sys,
            "tools": tools,
            "messages": messages,
        });
        let mut resp = client
            .post(url)
            .header("Content-Type", "application/json")
            .header("x-api-key", api_key)
            .header("anthropic-version", "2023-06-01")
            .send_json(&body)
            .map_err(|e| format!("Anthropic request failed: {e}"))?;
        let val: Value = resp
            .body_mut()
            .read_json()
            .map_err(|e| format!("failed to parse Anthropic response: {e}"))?;

        let content_blocks = val
            .get("content")
            .and_then(|v| v.as_array())
            .ok_or_else(|| format!("unexpected Anthropic response: {val}"))?
            .clone();

        let mut text_parts = Vec::new();
        let mut calls = Vec::new();
        for blk in &content_blocks {
            match blk.get("type").and_then(|v| v.as_str()).unwrap_or("") {
                "text" => {
                    if let Some(t) = blk.get("text").and_then(|v| v.as_str()) {
                        text_parts.push(t.to_string());
                    }
                }
                "tool_use" => {
                    let id = blk
                        .get("id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("tu_0")
                        .to_string();
                    let name = blk
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let arguments = blk.get("input").cloned().unwrap_or_else(|| json!({}));
                    calls.push(ToolCall {
                        id,
                        name,
                        arguments,
                    });
                }
                _ => {}
            }
        }

        if calls.is_empty() {
            return Ok((text_parts.join("\n"), step));
        }

        let note = text_parts.join("\n");
        if !note.trim().is_empty() {
            emit(AgentEvent {
                run_id: run_id.into(),
                kind: "status".into(),
                title: format!("Step {step}"),
                detail: note,
                image_b64: None,
            });
        }
        messages.push(json!({ "role": "assistant", "content": content_blocks }));

        let mut tool_results = Vec::new();
        for call in calls {
            emit(AgentEvent {
                run_id: run_id.into(),
                kind: "tool_call".into(),
                title: call.name.clone(),
                detail: truncate_str(&call.arguments.to_string(), 180),
                image_b64: None,
            });
            let out = execute_tool(root, &call.name, &call.arguments, pre_cp_saved, &req.prompt);
            if out.mutated {
                *any_mutated = true;
                emit(AgentEvent {
                    run_id: run_id.into(),
                    kind: "scene_changed".into(),
                    title: format!("Updated via {}", call.name),
                    detail: truncate_str(&out.text, 140),
                    image_b64: None,
                });
            }
            emit(AgentEvent {
                run_id: run_id.into(),
                kind: if out.image_png_b64.is_some() {
                    "visual"
                } else {
                    "tool_result"
                }
                .into(),
                title: format!("{} result", call.name),
                detail: truncate_str(&out.text, 260),
                image_b64: out.image_png_b64.clone(),
            });
            let result_content = if let Some(b64) = out.image_png_b64 {
                json!([
                    { "type": "text", "text": out.text },
                    { "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": b64 } }
                ])
            } else {
                json!(out.text)
            };
            tool_results.push(json!({
                "type": "tool_result",
                "tool_use_id": call.id,
                "content": result_content
            }));
        }
        messages.push(json!({ "role": "user", "content": tool_results }));
    }

    Ok((
        "Reached maximum tool iterations. Inspect the live 3D viewport and checkpoints to continue.".into(),
        max_steps,
    ))
}

fn run_gemini_loop<F>(
    root: &Path,
    run_id: &str,
    api_key: &str,
    model: &str,
    base_url: &str,
    sys: &str,
    req: &AgentTurnRequest,
    max_steps: usize,
    pre_cp_saved: &mut bool,
    any_mutated: &mut bool,
    emit: &mut F,
) -> Result<(String, usize), String>
where
    F: FnMut(AgentEvent),
{
    let decls: Vec<Value> = tool_definitions_generic()
        .into_iter()
        .map(|t| {
            json!({
                "name": t["name"],
                "description": t["description"],
                "parameters": t["parameters"],
            })
        })
        .collect();

    let url = format!(
        "{}/models/{}:generateContent?key={}",
        base_url.trim_end_matches('/'),
        model,
        api_key
    );

    let mut contents = Vec::new();
    for h in req.history.iter().rev().take(8).rev() {
        let role = if h.role == "assistant" {
            "model"
        } else {
            "user"
        };
        contents.push(json!({ "role": role, "parts": [{ "text": h.content }] }));
    }
    contents.push(json!({ "role": "user", "parts": [{ "text": req.prompt }] }));

    let client = http_agent();

    for step in 1..=max_steps {
        let body = json!({
            "systemInstruction": { "parts": [{ "text": sys }] },
            "contents": contents,
            "tools": [{ "functionDeclarations": decls }],
            "generationConfig": { "temperature": 0.2 }
        });
        let mut resp = client
            .post(&url)
            .header("Content-Type", "application/json")
            .send_json(&body)
            .map_err(|e| format!("Gemini request failed: {e}"))?;
        let val: Value = resp
            .body_mut()
            .read_json()
            .map_err(|e| format!("failed to parse Gemini response: {e}"))?;

        let model_content = val
            .pointer("/candidates/0/content")
            .ok_or_else(|| format!("unexpected Gemini response: {val}"))?
            .clone();
        let parts = model_content
            .get("parts")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        let mut text_parts = Vec::new();
        let mut calls = Vec::new();
        for (idx, p) in parts.iter().enumerate() {
            if let Some(t) = p.get("text").and_then(|v| v.as_str()) {
                text_parts.push(t.to_string());
            }
            if let Some(fc) = p.get("functionCall") {
                let name = fc
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let arguments = fc.get("args").cloned().unwrap_or_else(|| json!({}));
                calls.push(ToolCall {
                    id: format!("gc_{idx}"),
                    name,
                    arguments,
                });
            }
        }

        if calls.is_empty() {
            return Ok((text_parts.join("\n"), step));
        }

        let note = text_parts.join("\n");
        if !note.trim().is_empty() {
            emit(AgentEvent {
                run_id: run_id.into(),
                kind: "status".into(),
                title: format!("Step {step}"),
                detail: note,
                image_b64: None,
            });
        }
        contents.push(model_content);

        let mut resp_parts = Vec::new();
        for call in calls {
            emit(AgentEvent {
                run_id: run_id.into(),
                kind: "tool_call".into(),
                title: call.name.clone(),
                detail: truncate_str(&call.arguments.to_string(), 180),
                image_b64: None,
            });
            let out = execute_tool(root, &call.name, &call.arguments, pre_cp_saved, &req.prompt);
            if out.mutated {
                *any_mutated = true;
                emit(AgentEvent {
                    run_id: run_id.into(),
                    kind: "scene_changed".into(),
                    title: format!("Updated via {}", call.name),
                    detail: truncate_str(&out.text, 140),
                    image_b64: None,
                });
            }
            emit(AgentEvent {
                run_id: run_id.into(),
                kind: if out.image_png_b64.is_some() {
                    "visual"
                } else {
                    "tool_result"
                }
                .into(),
                title: format!("{} result", call.name),
                detail: truncate_str(&out.text, 260),
                image_b64: out.image_png_b64.clone(),
            });
            resp_parts.push(json!({
                "functionResponse": {
                    "name": call.name,
                    "response": { "result": out.text }
                }
            }));
            if let Some(b64) = out.image_png_b64 {
                resp_parts.push(json!({
                    "inlineData": { "mimeType": "image/png", "data": b64 }
                }));
            }
        }
        contents.push(json!({ "role": "user", "parts": resp_parts }));
    }

    Ok((
        "Reached maximum tool iterations. Inspect the live 3D viewport and checkpoints to continue.".into(),
        max_steps,
    ))
}

/// Zero-API-key local parametric assistant so users can immediately test the full Studio workflow
/// (tool execution, live parametric edits, registry insertion, strict verification, and 4-view renders).
fn run_demo_agent<F>(
    root: &Path,
    run_id: &str,
    req: &AgentTurnRequest,
    mut emit: F,
) -> AgentTurnResult
where
    F: FnMut(AgentEvent),
{
    let q = req.prompt.to_lowercase();
    let mut pre_cp_saved = false;
    let mut mutated = false;
    let mut steps = 0usize;

    emit(AgentEvent {
        run_id: run_id.into(),
        kind: "status".into(),
        title: "Local Parametric Assistant (Demo Mode)".into(),
        detail: "Running deterministic tool loop (configure OpenAI / Anthropic / Gemini / Ollama in Settings for full freeform CAD generation).".into(),
        image_b64: None,
    });

    // 1. Check if prompt asks to build/insert a registry component
    let registry_keywords = [
        ("bolt", "hex_bolt"),
        ("screw", "hex_bolt"),
        ("flange", "flange_plate"),
        ("mug", "ceramic_mug"),
        ("cup", "ceramic_mug"),
        ("bracket", "l_bracket"),
        ("tee", "pipe_tee"),
        ("pipe", "pipe_tee"),
        ("duct", "loft_duct"),
        ("loft", "loft_duct"),
        ("knob", "control_knob"),
        ("dial", "control_knob"),
        ("vent", "vent_grille"),
        ("boss", "mounting_boss"),
        ("standoff", "mounting_boss"),
        ("enclosure", "beveled_enclosure"),
    ];

    let mut action_summary = String::new();

    if q.contains("insert") || q.contains("build") || q.contains("create") || q.contains("add ") || q.contains("make a ") {
        if let Some((_, reg_id)) = registry_keywords.iter().find(|(kw, _)| q.contains(*kw)) {
            if let Some(item) = get_registry_item(reg_id) {
                steps += 1;
                emit(AgentEvent {
                    run_id: run_id.into(),
                    kind: "tool_call".into(),
                    title: "registry_search".into(),
                    detail: format!("query=\"{reg_id}\""),
                    image_b64: None,
                });
                let part_path = format!("parts/{}.forma", item.id);
                let w_out = execute_tool(
                    root,
                    "write_file",
                    &json!({ "path": part_path, "content": item.code }),
                    &mut pre_cp_saved,
                    &req.prompt,
                );
                mutated |= w_out.mutated;
                steps += 1;
                emit(AgentEvent {
                    run_id: run_id.into(),
                    kind: "tool_call".into(),
                    title: "write_file".into(),
                    detail: format!("Created {part_path} from verified registry '{}'", item.name),
                    image_b64: None,
                });

                // Include in assembly.forma if not already included
                let asm_path = root.join("assembly.forma");
                let mut asm = fs::read_to_string(&asm_path).unwrap_or_default();
                let inc_line = format!("@include \"{part_path}\"");
                if !asm.contains(&inc_line) {
                    if q.contains("replace") || q.contains("only") {
                        asm = format!("{inc_line}\n");
                    } else {
                        asm = format!("{inc_line}\n{asm}");
                    }
                    let _ = execute_tool(
                        root,
                        "write_file",
                        &json!({ "path": "assembly.forma", "content": asm }),
                        &mut pre_cp_saved,
                        &req.prompt,
                    );
                }
                action_summary = format!(
                    "Inserted verified component **{}** (`{}`) into `{}` and wired it into `assembly.forma`.",
                    item.name, item.id, part_path
                );
            }
        }
    }

    // 2. Parametric adjustments ("wider", "taller", "thicker", "close lid", "explode", "bevel")
    if action_summary.is_empty() {
        let manifest = load_manifest(root).unwrap_or_default();
        let mut updates = BTreeMap::<String, f64>::new();
        if q.contains("close") && manifest.params.contains_key("lid_lift") {
            updates.insert("lid_lift".into(), 0.0);
        } else if (q.contains("explode") || q.contains("open") || q.contains("lift"))
            && manifest.params.contains_key("lid_lift")
        {
            updates.insert("lid_lift".into(), 18.0);
        }
        if q.contains("wider") || q.contains("bigger") {
            if let Some(p) = manifest.params.get("width") {
                updates.insert("width".into(), (p.value * 1.2).min(p.max));
            }
        }
        if q.contains("narrow") || q.contains("smaller") {
            if let Some(p) = manifest.params.get("width") {
                updates.insert("width".into(), (p.value * 0.85).max(p.min));
            }
        }
        if q.contains("taller") || q.contains("higher") {
            if let Some(p) = manifest.params.get("height") {
                updates.insert("height".into(), (p.value * 1.25).min(p.max));
            }
        }
        if q.contains("thicker") {
            if let Some(p) = manifest.params.get("wall") {
                updates.insert("wall".into(), (p.value + 1.0).min(p.max));
            } else if let Some(p) = manifest.params.get("thickness") {
                updates.insert("thickness".into(), (p.value + 2.0).min(p.max));
            }
        }
        if q.contains("round") || q.contains("bevel") || q.contains("smooth") {
            if let Some(p) = manifest.params.get("bevel_r") {
                updates.insert("bevel_r".into(), (p.value + 2.5).min(p.max));
            }
        }

        if !updates.is_empty() {
            steps += 1;
            let params_val: serde_json::Map<String, Value> = updates
                .iter()
                .map(|(k, v)| (k.clone(), json!(v)))
                .collect();
            emit(AgentEvent {
                run_id: run_id.into(),
                kind: "tool_call".into(),
                title: "set_params".into(),
                detail: serde_json::to_string(&params_val).unwrap_or_default(),
                image_b64: None,
            });
            let out = execute_tool(
                root,
                "set_params",
                &json!({ "params": params_val }),
                &mut pre_cp_saved,
                &req.prompt,
            );
            mutated |= out.mutated;
            action_summary = format!("Updated parametric dimensions ({}).", out.text);
        }
    }

    // 3. Always run strict eval + 4-view visual check
    steps += 1;
    emit(AgentEvent {
        run_id: run_id.into(),
        kind: "tool_call".into(),
        title: "eval_project".into(),
        detail: "strict=true".into(),
        image_b64: None,
    });
    let eval_out = execute_tool(
        root,
        "eval_project",
        &json!({ "strict": true }),
        &mut pre_cp_saved,
        &req.prompt,
    );
    emit(AgentEvent {
        run_id: run_id.into(),
        kind: "tool_result".into(),
        title: "eval_project".into(),
        detail: truncate_str(&eval_out.text, 260),
        image_b64: None,
    });

    if req.config.visual_critique {
        steps += 1;
        let vis_out = execute_tool(
            root,
            "inspect_visual",
            &json!({ "view": "quad" }),
            &mut pre_cp_saved,
            &req.prompt,
        );
        emit(AgentEvent {
            run_id: run_id.into(),
            kind: "visual".into(),
            title: "4-View Studio Visual Check".into(),
            detail: "Rendered zero-GPU Front / Right / Top / Iso verification sheet".into(),
            image_b64: vis_out.image_png_b64,
        });
    }

    let final_eval = evaluate_project(root, true, None).ok();
    let watertight = final_eval
        .as_ref()
        .map(|ev| ev.observation.ok)
        .unwrap_or(false);

    if mutated {
        let _ = save_checkpoint(
            root,
            &format!("Agent: {}", truncate_str(&req.prompt, 42)),
            "agent",
            final_eval.as_ref(),
        );
        emit(AgentEvent {
            run_id: run_id.into(),
            kind: "scene_changed".into(),
            title: "Scene updated".into(),
            detail: "Checkpoint saved".into(),
            image_b64: None,
        });
    }

    let reply = if action_summary.is_empty() {
        format!(
            "Inspected the project in **Local Demo Mode**.\n\n{}\n\n\
             **Try in Demo Mode:** *\"explode the lid\"*, *\"make it wider and rounder\"*, *\"insert a hex bolt\"*, or *\"insert a loft duct\"*.\n\
             **For full freeform AI 3D modeling:** Click **Settings** (top-right) and connect **OpenAI, Anthropic Claude, Gemini, OpenRouter, or local Ollama**.",
            eval_out.text
        )
    } else {
        format!("{action_summary}\n\n```\n{}\n```", eval_out.text)
    };

    emit(AgentEvent {
        run_id: run_id.into(),
        kind: "assistant".into(),
        title: "Done".into(),
        detail: reply.clone(),
        image_b64: None,
    });
    emit(AgentEvent {
        run_id: run_id.into(),
        kind: "done".into(),
        title: "Turn complete".into(),
        detail: String::new(),
        image_b64: None,
    });

    AgentTurnResult {
        run_id: run_id.into(),
        reply,
        steps,
        mutated,
        watertight,
        error: None,
    }
}
