//! Git-friendly 3D project workspace, multi-file `@include` + `{{param}}` bundler,
//! starter templates, and revision checkpoints.

use forma_core::{Observation, Scene, Unit};
use forma_lang::{eval_script, Dialect};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParamDef {
    pub value: f64,
    #[serde(default = "default_min")]
    pub min: f64,
    #[serde(default = "default_max")]
    pub max: f64,
    #[serde(default = "default_step")]
    pub step: f64,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub description: String,
}

fn default_min() -> f64 {
    0.1
}
fn default_max() -> f64 {
    100.0
}
fn default_step() -> f64 {
    0.5
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalAssetDef {
    /// Unique part/node name inside the scene & timeline (e.g. "cargo_heli", "anchor_avatar")
    pub name: String,
    /// Relative path inside project (e.g. "assets/cargo_heli.glb")
    pub path: String,
    /// Uniform scale multiplier (applied before target_size if target_size is None)
    #[serde(default = "default_one_f64")]
    pub scale: f64,
    /// Optional target max bounding-box dimension in project units (e.g. `19.0` to normalize a mesh to 19 units long)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_size: Option<f64>,
    /// World translation `[x, y, z]` in Forma Z-up coordinates
    #[serde(default)]
    pub pos: [f64; 3],
    /// Euler rotation `[rx, ry, rz]` in degrees
    #[serde(default)]
    pub rot_deg: [f64; 3],
    /// Automatically rest the asset's lowest Z vertex on `pos[2]` (default true)
    #[serde(default = "default_true_bool")]
    pub ground_z0: bool,
    /// Convert standard glTF Y-up coordinates into Forma Z-up `(x, -z, y)` (default true)
    #[serde(default = "default_true_bool")]
    pub y_up_to_z_up: bool,
    /// Optional embedded glTF skeletal animation clip name to play on the timeline
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip: Option<String>,
}

fn default_one_f64() -> f64 {
    1.0
}
fn default_true_bool() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FormaManifest {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_unit")]
    pub unit: String,
    #[serde(default = "default_entry")]
    pub entry: String,
    #[serde(default)]
    pub params: BTreeMap<String, ParamDef>,
    #[serde(default = "default_exports")]
    pub exports: Vec<String>,
    /// External `.glb` / `.vrm` 3D assets composed alongside procedural `.forma` parts
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assets: Vec<ExternalAssetDef>,
}

fn default_unit() -> String {
    "mm".into()
}
fn default_entry() -> String {
    "assembly.forma".into()
}
fn default_exports() -> Vec<String> {
    vec![
        "glb".into(),
        "step".into(),
        "3mf".into(),
        "svg".into(),
        "png".into(),
    ]
}

impl Default for FormaManifest {
    fn default() -> Self {
        Self {
            name: "forma-project".into(),
            description: "Parametric Forma-Pipe 3D project".into(),
            unit: default_unit(),
            entry: default_entry(),
            params: BTreeMap::new(),
            exports: default_exports(),
            assets: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckpointMeta {
    pub id: String,
    pub label: String,
    pub author: String,
    pub timestamp: u64,
    pub summary: String,
    pub watertight: bool,
    pub parts_count: usize,
    pub elapsed_ms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileEntry {
    pub path: String,
    pub kind: String,
    pub size: u64,
}

#[derive(Debug, Clone)]
pub struct EvalBundleResult {
    pub scene: Scene,
    pub observation: Observation,
    pub bundled_code: String,
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Safely resolve a relative path inside `root`, rejecting traversal (`..`) or absolute paths.
pub fn safe_project_path(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let cleaned = rel.trim().replace('\\', "/");
    if cleaned.is_empty() {
        return Err("empty file path".into());
    }
    let p = Path::new(&cleaned);
    if p.is_absolute() {
        return Err(format!("absolute path not allowed: '{rel}'"));
    }
    let mut out = root.to_path_buf();
    for comp in p.components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                if s == ".git" {
                    return Err("access to .git is forbidden".into());
                }
                out.push(seg);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("invalid path traversal: '{rel}'"));
            }
        }
    }
    Ok(out)
}

pub fn load_manifest(root: &Path) -> Result<FormaManifest, String> {
    let path = root.join("forma.json");
    if !path.exists() {
        return Ok(FormaManifest::default());
    }
    let raw = fs::read_to_string(&path)
        .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("invalid forma.json: {e}"))
}

pub fn save_manifest(root: &Path, manifest: &FormaManifest) -> Result<(), String> {
    let path = root.join("forma.json");
    let json = serde_json::to_string_pretty(manifest).map_err(|e| e.to_string())?;
    fs::write(&path, format!("{json}\n"))
        .map_err(|e| format!("failed to write {}: {e}", path.display()))
}

pub fn list_project_files(root: &Path) -> Result<Vec<FileEntry>, String> {
    let mut files = Vec::new();
    collect_files_rec(root, root, &mut files)?;
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

fn collect_files_rec(root: &Path, dir: &Path, out: &mut Vec<FileEntry>) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    let entries = fs::read_dir(dir).map_err(|e| format!("read_dir {}: {e}", dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name == ".git" || name == "dist" || name == "target" || name == "node_modules" {
            continue;
        }
        if name == ".forma" {
            // Expose .forma/SKILL.md if present, skip checkpoints dir
            let skill = path.join("SKILL.md");
            if skill.is_file() {
                if let Ok(meta) = fs::metadata(&skill) {
                    out.push(FileEntry {
                        path: ".forma/SKILL.md".into(),
                        kind: "markdown".into(),
                        size: meta.len(),
                    });
                }
            }
            continue;
        }
        if path.is_dir() {
            collect_files_rec(root, &path, out)?;
        } else if path.is_file() {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let kind = match path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase()
                .as_str()
            {
                "forma" => "forma",
                "json" => "json",
                "md" => "markdown",
                "glb" | "stl" | "obj" => "asset",
                _ => "text",
            }
            .to_string();
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            out.push(FileEntry {
                path: rel,
                kind,
                size,
            });
        }
    }
    Ok(())
}

/// Compute a lightweight modification fingerprint across all tracked project files for hot-reload.
pub fn project_fingerprint(root: &Path) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let Ok(files) = list_project_files(root) else {
        return 0;
    };
    for f in files {
        if let Ok(p) = safe_project_path(root, &f.path) {
            if let Ok(meta) = fs::metadata(&p) {
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_nanos() as u64)
                    .unwrap_or(0);
                for b in f.path.as_bytes() {
                    hash ^= *b as u64;
                    hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
                }
                hash ^= meta.len() ^ mtime;
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
    }
    hash
}

/// Bundle entry `.forma` file, resolving `@include "..."` directives and `{{param}}` variables.
pub fn bundle_project(
    root: &Path,
    manifest: &FormaManifest,
    param_overrides: Option<&BTreeMap<String, f64>>,
) -> Result<String, String> {
    let mut params: BTreeMap<String, f64> = manifest
        .params
        .iter()
        .map(|(k, v)| (k.clone(), v.value))
        .collect();
    if let Some(ov) = param_overrides {
        for (k, v) in ov {
            if v.is_finite() {
                params.insert(k.clone(), *v);
            }
        }
    }

    let mut out = String::new();
    let mut visited = HashSet::new();
    expand_file(root, &manifest.entry, &params, &mut visited, &mut out)?;

    let has_units = out.lines().any(|l| l.trim_start().starts_with("units("));
    if !has_units && !manifest.unit.is_empty() {
        let mut with_unit = format!("units(\"{}\")\n", manifest.unit);
        with_unit.push_str(&out);
        Ok(with_unit)
    } else {
        Ok(out)
    }
}

fn expand_file(
    root: &Path,
    rel_path: &str,
    params: &BTreeMap<String, f64>,
    visited: &mut HashSet<String>,
    out: &mut String,
) -> Result<(), String> {
    let norm = rel_path.trim().replace('\\', "/");
    if !visited.insert(norm.clone()) {
        return Err(format!("cyclic @include detected for '{norm}'"));
    }
    let full = safe_project_path(root, &norm)?;
    let raw = fs::read_to_string(&full)
        .map_err(|e| format!("failed to read '{norm}': {e}"))?;

    out.push_str(&format!("# --- begin {norm} ---\n"));
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("@include") {
            let inc = rest.trim().trim_matches('"').trim_matches('\'');
            if inc.is_empty() {
                return Err(format!("{norm}:{}: empty @include target", idx + 1));
            }
            expand_file(root, inc, params, visited, out)?;
            continue;
        }
        let substituted = substitute_params(line, params)?;
        out.push_str(&substituted);
        out.push('\n');
    }
    out.push_str(&format!("# --- end {norm} ---\n"));
    visited.remove(&norm);
    Ok(())
}

fn substitute_params(line: &str, params: &BTreeMap<String, f64>) -> Result<String, String> {
    if !line.contains("{{") {
        return Ok(line.to_string());
    }
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            return Err(format!("unclosed parameter placeholder in: {line}"));
        };
        let key = after[..end].trim();
        let Some(&val) = params.get(key) else {
            return Err(format!(
                "unknown parameter '{{{{{key}}}}}' (define it in forma.json)"
            ));
        };
        let formatted = if (val - val.round()).abs() < 1e-9 {
            format!("{:.1}", val)
        } else {
            format!("{val}")
        };
        out.push_str(&formatted);
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

/// Bundle and strictly evaluate the project in Forma.
pub fn evaluate_project(
    root: &Path,
    strict: bool,
    param_overrides: Option<&BTreeMap<String, f64>>,
) -> Result<EvalBundleResult, String> {
    let manifest = load_manifest(root)?;
    let bundled_code = bundle_project(root, &manifest, param_overrides)?;
    let mut scene = Scene::new();
    scene.strict_manifold = strict;
    scene.allow_fs_import = true;
    if let Ok(u) = Unit::parse(&manifest.unit) {
        scene.unit = u;
    }
    // Load project assets into scene in-memory map so `load("assets/...")` works regardless of CWD
    let assets_dir = root.join("assets");
    if assets_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(&assets_dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_file() {
                    if let Ok(bytes) = fs::read(&p) {
                        let fname = e.file_name().to_string_lossy().to_string();
                        scene.insert_asset(format!("assets/{fname}"), bytes.clone());
                        scene.insert_asset(fname, bytes);
                    }
                }
            }
        }
    }
    let observation = eval_script(&mut scene, Dialect::Pipe, &bundled_code)?;
    Ok(EvalBundleResult {
        scene,
        observation,
        bundled_code,
    })
}

/// Save a full snapshot of project source files to `.forma/checkpoints/<id>/`.
pub fn save_checkpoint(
    root: &Path,
    label: &str,
    author: &str,
    eval_res: Option<&EvalBundleResult>,
) -> Result<CheckpointMeta, String> {
    let ts = now_unix();
    let existing = list_checkpoints(root)?;
    let seq = existing.len() + 1;
    let id = format!("cp_{seq:03}_{ts}");
    let cp_dir = root.join(".forma").join("checkpoints").join(&id);
    let files_dir = cp_dir.join("files");
    fs::create_dir_all(&files_dir)
        .map_err(|e| format!("failed to create checkpoint dir: {e}"))?;

    for entry in list_project_files(root)? {
        if entry.path.starts_with(".forma/") || entry.kind == "asset" {
            continue;
        }
        let src = safe_project_path(root, &entry.path)?;
        let dst = files_dir.join(&entry.path);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let _ = fs::copy(&src, &dst);
    }

    let (watertight, parts_count, elapsed_ms, summary) = if let Some(ev) = eval_res {
        let parts = ev.observation.parts.len();
        let wt = ev.observation.ok && parts > 0;
        let sum = ev
            .observation
            .text
            .lines()
            .next()
            .unwrap_or("evaluated")
            .to_string();
        (wt, parts, ev.observation.elapsed_ms, sum)
    } else {
        (true, 0, 0.0, "snapshot".into())
    };

    let meta = CheckpointMeta {
        id: id.clone(),
        label: label.to_string(),
        author: author.to_string(),
        timestamp: ts,
        summary,
        watertight,
        parts_count,
        elapsed_ms,
    };
    let meta_json = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?;
    fs::write(cp_dir.join("meta.json"), meta_json).map_err(|e| e.to_string())?;
    Ok(meta)
}

pub fn list_checkpoints(root: &Path) -> Result<Vec<CheckpointMeta>, String> {
    let dir = root.join(".forma").join("checkpoints");
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut list = Vec::new();
    let entries = fs::read_dir(&dir).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let meta_path = entry.path().join("meta.json");
        if meta_path.is_file() {
            if let Ok(raw) = fs::read_to_string(&meta_path) {
                if let Ok(meta) = serde_json::from_str::<CheckpointMeta>(&raw) {
                    list.push(meta);
                }
            }
        }
    }
    list.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(list)
}

pub fn restore_checkpoint(root: &Path, id: &str) -> Result<CheckpointMeta, String> {
    if id.contains("..") || id.contains('/') || id.contains('\\') {
        return Err(format!("invalid checkpoint id '{id}'"));
    }
    let cp_dir = root.join(".forma").join("checkpoints").join(id);
    let meta_path = cp_dir.join("meta.json");
    let files_dir = cp_dir.join("files");
    if !meta_path.is_file() || !files_dir.is_dir() {
        return Err(format!("checkpoint '{id}' not found"));
    }
    let meta: CheckpointMeta = serde_json::from_str(
        &fs::read_to_string(&meta_path).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;

    // Remove existing .forma / json / md source files in root & parts/ before restoring
    for entry in list_project_files(root)? {
        if entry.path.starts_with(".forma/") || entry.kind == "asset" {
            continue;
        }
        if let Ok(p) = safe_project_path(root, &entry.path) {
            let _ = fs::remove_file(p);
        }
    }
    copy_dir_recursive(&files_dir, root)?;
    Ok(meta)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    for entry in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let p = entry.path();
        let target = dst.join(entry.file_name());
        if p.is_dir() {
            fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            copy_dir_recursive(&p, &target)?;
        } else {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::copy(&p, &target).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Scaffold a new HyperFrames-style Forma Studio 3D project.
pub fn init_project(root: &Path, name: &str, template: &str) -> Result<FormaManifest, String> {
    fs::create_dir_all(root.join("parts")).map_err(|e| e.to_string())?;
    fs::create_dir_all(root.join("assets")).map_err(|e| e.to_string())?;
    fs::create_dir_all(root.join(".forma")).map_err(|e| e.to_string())?;

    let (manifest, design_md, files): (FormaManifest, &str, Vec<(&str, &str)>) = match template
        .to_lowercase()
        .as_str()
    {
        "short" | "video" | "character" => {
            let mut params = BTreeMap::new();
            params.insert(
                "bot_x".into(),
                ParamDef {
                    value: -38.0,
                    min: -60.0,
                    max: -15.0,
                    step: 2.0,
                    label: "Character X Pos (mm)".into(),
                    description: "Horizontal stage position of Forma-Bot presenter".into(),
                },
            );
            params.insert(
                "prop_x".into(),
                ParamDef {
                    value: 38.0,
                    min: 15.0,
                    max: 65.0,
                    step: 2.0,
                    label: "Hero Prop X Pos (mm)".into(),
                    description: "Horizontal stage position of the floating 3D prop".into(),
                },
            );
            params.insert(
                "core_r".into(),
                ParamDef {
                    value: 14.0,
                    min: 8.0,
                    max: 22.0,
                    step: 1.0,
                    label: "Reactor Core Radius (mm)".into(),
                    description: "Radius of the hovering golden core orb".into(),
                },
            );
            let m = FormaManifest {
                name: name.into(),
                description: "12-second animated 3D YouTube Short featuring an articulated robot host and hovering quantum core".into(),
                unit: "mm".into(),
                entry: "assembly.forma".into(),
                params,
                exports: default_exports(),
                assets: Vec::new(),
            };
            let design = "# 3D Video Brief — Forma-Bot Quantum Core Short (9:16)\n\n\
                - **Format:** 12-second 9:16 vertical 3D video (`timeline.json`).\n\
                - **Cast & Props:**\n\
                  - **Forma-Bot (`parts/character.forma`):** Articulated 7-part 3D character rigged with shoulder, neck, and torso pivots (`wave`, `talk`, `point_right`, `celebrate`).\n\
                  - **Quantum Core (`parts/prop.forma`):** Hovering gyroscopic 3D reactor with spinning nested rings and golden core.\n\
                  - **Broadcast Stage (`parts/stage.forma`):** Illuminated obsidian pedestal with glowing cyan rim.\n\
                - **Shots:** 1) Bot Wave Hook → 2) Point & Core Reveal → 3) Cutaway Close-Up → 4) Hero Celebration Outro.\n";
            let part_stage = "\
# Stepped broadcast pedestal stage
stage_base = cyl(96.0, 10.0, segs=48, z0=-10.0)
  | add(cyl(82.0, 3.0, segs=48, z0=-1.5))
  | mat(\"stage_obsidian\", color=(0.11, 0.14, 0.21), metallic=0.68, roughness=0.34)

stage_ring = pipe(87.0, 82.0, 2.5) | align_z0(-0.5)
  | mat(\"stage_cyan_glow\", color=(0.20, 0.78, 0.98), metallic=0.14, roughness=0.14)
";
            let part_char = "\
# Articulated 3D Presenter Character (Forma-Bot) positioned at x = {{bot_x}}
bot_leg_l = cyl(6.2, 24.0, segs=20, at=({{bot_x}} - 9.5, 0.0, 0.0), z0=0.0)
  | add(box(13.5, 19.0, 6.0, at=({{bot_x}} - 9.5, -3.0, 0.0), z0=0.0) | bevel(vertical, 3.0, segs=2))
  | mat(\"bot_slate\", color=(0.23, 0.28, 0.37), metallic=0.68, roughness=0.34)

bot_leg_r = cyl(6.2, 24.0, segs=20, at=({{bot_x}} + 9.5, 0.0, 0.0), z0=0.0)
  | add(box(13.5, 19.0, 6.0, at=({{bot_x}} + 9.5, -3.0, 0.0), z0=0.0) | bevel(vertical, 3.0, segs=2))
  | mat(\"bot_slate\", color=(0.23, 0.28, 0.37), metallic=0.68, roughness=0.34)

bot_torso = box(34.0, 22.0, 34.0, at=({{bot_x}}, 0.0, 0.0), z0=23.0)
  | bevel(vertical, 7.0, segs=3)
  | add(cyl(7.0, 5.0, segs=24, axis=y, at=({{bot_x}}, -10.0, 42.0)))
  | mat(\"bot_ceramic\", color=(0.88, 0.91, 0.96), metallic=0.20, roughness=0.26)

bot_head = box(36.0, 26.0, 26.0, at=({{bot_x}}, 0.0, 0.0), z0=60.0)
  | bevel(vertical, 8.0, segs=3)
  | add(cyl(5.5, 8.0, segs=20, at=({{bot_x}}, 0.0, 0.0), z0=55.5))
  | add(cyl(1.8, 12.0, segs=12, at=({{bot_x}}, 0.0, 0.0), z0=84.5))
  | add(sphere(3.6) | move({{bot_x}}, 0.0, 97.5))
  | mat(\"bot_ceramic\", color=(0.91, 0.94, 0.98), metallic=0.18, roughness=0.24)

bot_visor = box(26.0, 4.0, 12.0, at=({{bot_x}}, -12.2, 73.0))
  | bevel(vertical, 1.4, segs=2)
  | mat(\"bot_visor_glow\", color=(0.20, 0.84, 1.0), metallic=0.10, roughness=0.10)

bot_arm_l = cyl(5.0, 26.0, segs=20, at=({{bot_x}} - 22.5, 0.0, 0.0), z0=28.0)
  | add(sphere(6.0) | move({{bot_x}} - 22.5, 0.0, 52.0))
  | add(sphere(5.4) | move({{bot_x}} - 22.5, 0.0, 28.0))
  | mat(\"bot_teal\", color=(0.16, 0.64, 0.72), metallic=0.62, roughness=0.30)

bot_arm_r = cyl(5.0, 26.0, segs=20, at=({{bot_x}} + 22.5, 0.0, 0.0), z0=28.0)
  | add(sphere(6.0) | move({{bot_x}} + 22.5, 0.0, 52.0))
  | add(sphere(5.4) | move({{bot_x}} + 22.5, 0.0, 28.0))
  | mat(\"bot_teal\", color=(0.16, 0.64, 0.72), metallic=0.62, roughness=0.30)
";
            let part_prop = "\
# Hovering Gyroscopic Quantum Core Prop positioned at x = {{prop_x}}
core_emitter = cyl(24.0, 8.0, segs=32, at=({{prop_x}}, 0.0, 0.0), z0=0.0)
  | add(cone(20.0, 14.0, 6.0) | align_z0(7.0) | move({{prop_x}}, 0.0, 0.0))
  | mat(\"emitter_copper\", color=(0.80, 0.46, 0.30), metallic=0.88, roughness=0.28)

core_orb = sphere({{core_r}})
  | move({{prop_x}}, 0.0, 54.0)
  | mat(\"core_amber_glow\", color=(0.98, 0.68, 0.20), metallic=0.22, roughness=0.14)

core_ring_inner = torus({{core_r}} + 8.0, 2.4)
  | rot(55, 20, 0)
  | move({{prop_x}}, 0.0, 54.0)
  | mat(\"ring_brass\", color=(0.88, 0.72, 0.36), metallic=0.92, roughness=0.20)

core_ring_outer = torus({{core_r}} + 15.0, 2.8)
  | rot(72, -35, 0)
  | move({{prop_x}}, 0.0, 54.0)
  | mat(\"ring_teal\", color=(0.18, 0.74, 0.86), metallic=0.78, roughness=0.24)
";
            let asm = "\
@include \"parts/stage.forma\"
@include \"parts/character.forma\"
@include \"parts/prop.forma\"
";
            let tl_json = r##"{
  "title": "Forma-Bot Presents: Quantum Core",
  "aspect": "9:16",
  "fps": 30,
  "duration": 12.0,
  "background": {
    "top_color": "#0c1428",
    "bottom_color": "#060912",
    "badge": "FORMA 3D VIDEO STUDIO",
    "show_telemetry": true
  },
  "rig": [
    { "part": "bot_torso", "parent": null, "pivot": [-38.0, 0.0, 24.0], "role": "torso" },
    { "part": "bot_head", "parent": "bot_torso", "pivot": [-38.0, 0.0, 60.0], "role": "head" },
    { "part": "bot_visor", "parent": "bot_head", "pivot": [-38.0, 0.0, 60.0], "role": "visor" },
    { "part": "bot_arm_l", "parent": "bot_torso", "pivot": [-60.5, 0.0, 52.0], "role": "arm_l" },
    { "part": "bot_arm_r", "parent": "bot_torso", "pivot": [-15.5, 0.0, 52.0], "role": "arm_r" },
    { "part": "bot_leg_l", "parent": null, "pivot": [-47.5, 0.0, 24.0], "role": "leg_l" },
    { "part": "bot_leg_r", "parent": null, "pivot": [-28.5, 0.0, 24.0], "role": "leg_r" },
    { "part": "core_orb", "parent": null, "pivot": [38.0, 0.0, 54.0], "role": "prop" },
    { "part": "core_ring_inner", "parent": "core_orb", "pivot": [38.0, 0.0, 54.0], "role": "prop" },
    { "part": "core_ring_outer", "parent": "core_orb", "pivot": [38.0, 0.0, 54.0], "role": "prop" }
  ],
  "shots": [
    {
      "id": "shot_hook",
      "label": "1. Bot Wave Hook",
      "start": 0.0,
      "end": 3.0,
      "target": [-38.0, 0.0, 56.0],
      "target_end": [-32.0, 0.0, 54.0],
      "yaw_from": -1.85,
      "yaw_to": -1.45,
      "pitch_from": 0.16,
      "pitch_to": 0.22,
      "dist_from": 195.0,
      "dist_to": 210.0,
      "clip_axis": "none",
      "clip_from": 1.0,
      "clip_to": 1.0,
      "easing": "easeInOut"
    },
    {
      "id": "shot_reveal",
      "label": "2. Point & Core Reveal",
      "start": 3.0,
      "end": 6.5,
      "target": [-10.0, 0.0, 48.0],
      "target_end": [8.0, 0.0, 50.0],
      "yaw_from": -1.45,
      "yaw_to": -1.10,
      "pitch_from": 0.22,
      "pitch_to": 0.34,
      "dist_from": 265.0,
      "dist_to": 290.0,
      "clip_axis": "none",
      "clip_from": 1.0,
      "clip_to": 1.0,
      "easing": "easeInOut"
    },
    {
      "id": "shot_cutaway",
      "label": "3. Core Close-Up",
      "start": 6.5,
      "end": 9.5,
      "target": [38.0, 0.0, 52.0],
      "target_end": [38.0, 0.0, 54.0],
      "yaw_from": -1.1,
      "yaw_to": 0.45,
      "pitch_from": 0.32,
      "pitch_to": 0.44,
      "dist_from": 155.0,
      "dist_to": 145.0,
      "clip_axis": "z",
      "clip_from": 1.0,
      "clip_to": 0.48,
      "easing": "easeInOut"
    },
    {
      "id": "shot_outro",
      "label": "4. Hero Celebration",
      "start": 9.5,
      "end": 12.0,
      "target": [0.0, 0.0, 48.0],
      "target_end": [0.0, 0.0, 52.0],
      "yaw_from": -1.75,
      "yaw_to": -1.25,
      "pitch_from": 0.24,
      "pitch_to": 0.30,
      "dist_from": 295.0,
      "dist_to": 275.0,
      "clip_axis": "none",
      "clip_from": 1.0,
      "clip_to": 1.0,
      "easing": "easeOut"
    }
  ],
  "animations": [
    { "id": "anim_idle", "target": "bot", "action": "idle", "start": 0.0, "end": 12.0, "intensity": 1.0 },
    { "id": "anim_wave", "target": "bot", "action": "wave", "start": 0.1, "end": 2.8, "intensity": 1.1 },
    { "id": "anim_talk", "target": "bot", "action": "talk", "start": 2.8, "end": 6.5, "intensity": 1.0 },
    { "id": "anim_point", "target": "bot", "action": "point_right", "start": 3.2, "end": 6.4, "intensity": 1.0 },
    { "id": "anim_celebrate", "target": "bot", "action": "celebrate", "start": 9.5, "end": 12.0, "intensity": 1.15 },
    { "id": "anim_core_pop", "target": "core_orb", "action": "pop_in", "start": 3.0, "end": 4.2, "intensity": 1.0 },
    { "id": "anim_core_hover", "target": "core_orb", "action": "hover", "start": 4.2, "end": 12.0, "intensity": 1.0 },
    { "id": "anim_ring_in", "target": "core_ring_inner", "action": "spin", "start": 3.0, "end": 12.0, "intensity": 1.4 },
    { "id": "anim_ring_out", "target": "core_ring_outer", "action": "spin", "start": 3.0, "end": 12.0, "intensity": -0.9 }
  ],
  "captions": [
    { "id": "c1", "start": 0.1, "end": 2.9, "text": "THIS ENTIRE 3D VIDEO WAS WRITTEN AS CODE", "style": "hook", "accent": "#38bdf8" },
    { "id": "c2", "start": 3.1, "end": 6.3, "text": "RIGGED 3D CHARACTERS PLUS WATERTIGHT PROPS", "style": "subtitle", "accent": "#34d399" },
    { "id": "c3", "start": 6.6, "end": 9.4, "text": "LIVE CUTAWAY SLICES WITH ZERO BLENDER", "style": "subtitle", "accent": "#fbbf24" },
    { "id": "c4", "start": 9.6, "end": 11.9, "text": "BUILT IN PURE RUST WITH FORMA STUDIO", "style": "subtitle", "accent": "#38bdf8" }
  ]
}
"##;
            (
                m,
                design,
                vec![
                    ("parts/stage.forma", part_stage),
                    ("parts/character.forma", part_char),
                    ("parts/prop.forma", part_prop),
                    ("assembly.forma", asm),
                    ("timeline.json", tl_json),
                ],
            )
        }
        "flange" => {
            let mut params = BTreeMap::new();
            params.insert(
                "width".into(),
                ParamDef {
                    value: 100.0,
                    min: 60.0,
                    max: 180.0,
                    step: 2.0,
                    label: "Plate Width (mm)".into(),
                    description: "Overall X width of the mounting flange".into(),
                },
            );
            params.insert(
                "depth".into(),
                ParamDef {
                    value: 56.0,
                    min: 36.0,
                    max: 120.0,
                    step: 2.0,
                    label: "Plate Depth (mm)".into(),
                    description: "Overall Y depth of the mounting flange".into(),
                },
            );
            params.insert(
                "thickness".into(),
                ParamDef {
                    value: 10.0,
                    min: 4.0,
                    max: 25.0,
                    step: 1.0,
                    label: "Thickness (mm)".into(),
                    description: "Plate thickness along Z".into(),
                },
            );
            params.insert(
                "bore_r".into(),
                ParamDef {
                    value: 14.0,
                    min: 5.0,
                    max: 24.0,
                    step: 0.5,
                    label: "Center Bore Radius (mm)".into(),
                    description: "Central shaft bore radius".into(),
                },
            );
            params.insert(
                "bolt_r".into(),
                ParamDef {
                    value: 5.0,
                    min: 2.0,
                    max: 9.0,
                    step: 0.5,
                    label: "Bolt Hole Radius (mm)".into(),
                    description: "Radius of the 4 corner mounting holes".into(),
                },
            );
            let m = FormaManifest {
                name: name.into(),
                description: "Parametric 5-hole brushed-steel mounting flange".into(),
                unit: "mm".into(),
                entry: "assembly.forma".into(),
                params,
                exports: default_exports(),
                assets: Vec::new(),
            };
            let design = "# Design Brief — Parametric Mounting Flange\n\n\
                - **Units:** Millimeters (`mm`), Z-up.\n\
                - **Geometry:** Rectangular steel plate with beveled vertical corners, central bore, and 4 symmetric corner bolt holes.\n\
                - **Verification:** `WT=ok NM=0 B=0`, genus `g=5` (5 through-holes), verified via `section(flange, 5.0)`.\n";
            let part_flange = "\
# Parametric 5-hole brushed-steel mounting flange
flange = box({{width}}, {{depth}}, {{thickness}}, z0=0)
  | bevel(vertical, 6.0, segs=3)
  | cut(cyl({{bore_r}}, {{thickness}} + 10.0))
  | cut(cyl({{bolt_r}}, {{thickness}} + 10.0), at=[
      (-{{width}} * 0.35, -{{depth}} * 0.28, 0),
      (-{{width}} * 0.35,  {{depth}} * 0.28, 0),
      ( {{width}} * 0.35, -{{depth}} * 0.28, 0),
      ( {{width}} * 0.35,  {{depth}} * 0.28, 0)
    ])
  | mat(\"brushed_steel\", color=(0.56, 0.68, 0.84), metallic=0.88, roughness=0.26)
";
            let asm = "\
@include \"parts/flange.forma\"

section(flange, {{thickness}} * 0.5)
";
            (
                m,
                design,
                vec![("parts/flange.forma", part_flange), ("assembly.forma", asm)],
            )
        }
        "mug" => {
            let mut params = BTreeMap::new();
            params.insert(
                "radius".into(),
                ParamDef {
                    value: 42.0,
                    min: 28.0,
                    max: 60.0,
                    step: 1.0,
                    label: "Outer Radius (mm)".into(),
                    description: "Cup outer cylinder radius".into(),
                },
            );
            params.insert(
                "height".into(),
                ParamDef {
                    value: 96.0,
                    min: 60.0,
                    max: 140.0,
                    step: 2.0,
                    label: "Cup Height (mm)".into(),
                    description: "Cup height along Z".into(),
                },
            );
            params.insert(
                "wall".into(),
                ParamDef {
                    value: 5.5,
                    min: 3.0,
                    max: 10.0,
                    step: 0.5,
                    label: "Wall Thickness (mm)".into(),
                    description: "Ceramic wall thickness".into(),
                },
            );
            params.insert(
                "handle_r".into(),
                ParamDef {
                    value: 6.0,
                    min: 4.0,
                    max: 10.0,
                    step: 0.5,
                    label: "Handle Tube Radius (mm)".into(),
                    description: "Thickness of the curved ergonomic handle".into(),
                },
            );
            let m = FormaManifest {
                name: name.into(),
                description: "Parametric terracotta ceramic mug with curved handle".into(),
                unit: "mm".into(),
                entry: "assembly.forma".into(),
                params,
                exports: default_exports(),
                assets: Vec::new(),
            };
            let design = "# Design Brief — Ceramic Mug\n\n\
                - **Units:** Millimeters (`mm`), Z-up.\n\
                - **Geometry:** Hollow cylindrical ceramic vessel with smooth curved arc handle.\n\
                - **Verification:** `WT=ok NM=0 B=0`, genus `g=1` (confirms open handle loop).\n";
            let part_mug = "\
body = cyl({{radius}}, {{height}}, segs=36, z0=0)
  | shell({{wall}}, open_top=true)
handle = arc_tube(center=({{radius}} - 2.0, 0, {{height}} * 0.5), rx=24.0, rz={{height}} * 0.28, start=-85, end=85, r={{handle_r}})
mug = body
  | add(handle)
  | mat(\"terracotta\", color=(0.76, 0.38, 0.25), metallic=0.04, roughness=0.68)
";
            let asm = "\
@include \"parts/mug.forma\"

section(mug, {{height}} * 0.5)
";
            (
                m,
                design,
                vec![("parts/mug.forma", part_mug), ("assembly.forma", asm)],
            )
        }
        "blank" => {
            let mut params = BTreeMap::new();
            params.insert(
                "size".into(),
                ParamDef {
                    value: 40.0,
                    min: 10.0,
                    max: 150.0,
                    step: 2.0,
                    label: "Cube Size (mm)".into(),
                    description: "Base block dimension".into(),
                },
            );
            let m = FormaManifest {
                name: name.into(),
                description: "Blank parametric Forma-Pipe project".into(),
                unit: "mm".into(),
                entry: "assembly.forma".into(),
                params,
                exports: default_exports(),
                assets: Vec::new(),
            };
            let design = "# Design Brief\n\nDescribe your 3D model, target dimensions, and constraints here.\n";
            let part_main = "\
part = box({{size}}, {{size}}, {{size}}, z0=0)
  | bevel(vertical, 3.0, segs=2)
  | mat(\"slate_aluminum\", color=(0.58, 0.65, 0.74), metallic=0.65, roughness=0.35)
";
            let asm = "@include \"parts/main.forma\"\n";
            (
                m,
                design,
                vec![("parts/main.forma", part_main), ("assembly.forma", asm)],
            )
        }
        _ => {
            // Default: rich multi-part anodized electronics enclosure (great showcase for Studio!)
            let mut params = BTreeMap::new();
            params.insert(
                "width".into(),
                ParamDef {
                    value: 84.0,
                    min: 50.0,
                    max: 160.0,
                    step: 2.0,
                    label: "Width (mm)".into(),
                    description: "Enclosure outer X width".into(),
                },
            );
            params.insert(
                "depth".into(),
                ParamDef {
                    value: 58.0,
                    min: 38.0,
                    max: 120.0,
                    step: 2.0,
                    label: "Depth (mm)".into(),
                    description: "Enclosure outer Y depth".into(),
                },
            );
            params.insert(
                "height".into(),
                ParamDef {
                    value: 28.0,
                    min: 16.0,
                    max: 70.0,
                    step: 1.0,
                    label: "Body Height (mm)".into(),
                    description: "Lower housing Z height".into(),
                },
            );
            params.insert(
                "wall".into(),
                ParamDef {
                    value: 3.5,
                    min: 2.0,
                    max: 8.0,
                    step: 0.5,
                    label: "Wall Thickness (mm)".into(),
                    description: "Enclosure shell wall thickness".into(),
                },
            );
            params.insert(
                "bevel_r".into(),
                ParamDef {
                    value: 6.0,
                    min: 1.5,
                    max: 14.0,
                    step: 0.5,
                    label: "Corner Bevel (mm)".into(),
                    description: "Vertical corner fillet radius".into(),
                },
            );
            params.insert(
                "lid_lift".into(),
                ParamDef {
                    value: 6.0,
                    min: 0.0,
                    max: 35.0,
                    step: 1.0,
                    label: "Exploded Lid Lift (mm)".into(),
                    description: "Preview separation gap between housing and top lid (0 = closed)".into(),
                },
            );
            let m = FormaManifest {
                name: name.into(),
                description: "Multi-part anodized aluminum electronics enclosure with internal standoffs and vented lid".into(),
                unit: "mm".into(),
                entry: "assembly.forma".into(),
                params,
                exports: default_exports(),
                assets: Vec::new(),
            };
            let design = "# Design Brief — Anodized Electronics Enclosure\n\n\
                - **Units:** Millimeters (`mm`), Z-up.\n\
                - **Architecture:** 3-part assembly:\n\
                  1. `housing` (`parts/housing.forma`): Rounded hollow body with USB-C side cutout.\n\
                  2. `standoffs` (`parts/standoffs.forma`): 4 internal PCB mounting bosses seated cleanly on the inner floor.\n\
                  3. `lid` (`parts/lid.forma`): Matching beveled top cover with cooling vent slots and indicator aperture.\n\
                - **Verification:** All parts strictly watertight (`WT=ok NM=0 B=0`), verified cross-section and clearance.\n";
            let part_housing = "\
# Lower electronics housing with rounded vertical corners and front USB-C port cutout
housing = box({{width}}, {{depth}}, {{height}}, z0=0)
  | bevel(vertical, {{bevel_r}}, segs=3)
  | shell({{wall}}, open_top=true)
  | cut(box(14.0, 20.0, 7.0, at=(0, -{{depth}} * 0.5, {{wall}} + 7.0)))
  | mat(\"anodized_teal\", color=(0.16, 0.56, 0.62), metallic=0.72, roughness=0.32)
";
            let part_standoffs = "\
# Four internal PCB mounting standoffs seated inside the housing floor
_standoff_base = cyl(4.2, 8.0, segs=20, z0={{wall}} - 0.5)
  | cut(cyl(1.6, 12.0, segs=16, z0={{wall}} - 1.0))
standoffs = _standoff_base
  | move(-{{width}} * 0.34, -{{depth}} * 0.30, 0)
  | add(_standoff_base, at=[
      (-{{width}} * 0.34,  {{depth}} * 0.30, 0),
      ( {{width}} * 0.34, -{{depth}} * 0.30, 0),
      ( {{width}} * 0.34,  {{depth}} * 0.30, 0)
    ])
  | mat(\"machined_brass\", color=(0.82, 0.66, 0.32), metallic=0.88, roughness=0.28)
";
            let part_lid = "\
# Matching beveled lid with 3 cooling ventilation slots
lid = box({{width}}, {{depth}}, 4.0, z0={{height}} + {{lid_lift}})
  | bevel(vertical, {{bevel_r}}, segs=3)
  | cut(box({{width}} * 0.42, 3.0, 12.0), at=[
      (0, -10.0, {{height}} + {{lid_lift}} + 2.0),
      (0,   0.0, {{height}} + {{lid_lift}} + 2.0),
      (0,  10.0, {{height}} + {{lid_lift}} + 2.0)
    ])
  | mat(\"slate_charcoal\", color=(0.24, 0.28, 0.35), metallic=0.55, roughness=0.42)
";
            let asm = "\
@include \"parts/housing.forma\"
@include \"parts/standoffs.forma\"
@include \"parts/lid.forma\"

section(housing, {{height}} * 0.5)
clearance(housing, lid)
";
            (
                m,
                design,
                vec![
                    ("parts/housing.forma", part_housing),
                    ("parts/standoffs.forma", part_standoffs),
                    ("parts/lid.forma", part_lid),
                    ("assembly.forma", asm),
                ],
            )
        }
    };

    save_manifest(root, &manifest)?;
    fs::write(root.join("design.md"), design_md).map_err(|e| e.to_string())?;
    for (rel, content) in files {
        let p = safe_project_path(root, rel)?;
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(p, content).map_err(|e| e.to_string())?;
    }
    fs::write(root.join(".forma").join("SKILL.md"), PROJECT_SKILL_MD)
        .map_err(|e| e.to_string())?;

    // Save initial verified checkpoint
    let eval_res = evaluate_project(root, true, None).ok();
    let _ = save_checkpoint(root, "Initial scaffold", "system", eval_res.as_ref());
    Ok(manifest)
}

const PROJECT_SKILL_MD: &str = r#"---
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
"#;
