//! forma-studio: HyperFrames-style 3D Video & CAD Studio, CLI Command Suite, and Autonomous AI Director.
//!
//! Commands:
//!   forma-studio init [dir] [--template short|enclosure|flange|mug|blank] [--name NAME]
//!   forma-studio preview [dir] [--port 4173] [--host 127.0.0.1] [--no-open]
//!   forma-studio check [dir]
//!   forma-studio lint [dir] [--json] [--strict]
//!   forma-studio shot <add|list|reframe> [dir] [--style ...] [--focus ...] [--at ...]
//!   forma-studio anim <add|list> [dir] [target] [--action ...] [--at "@word('...')"] [--dur 0.8s]
//!   forma-studio cue <sync|set|list> [dir] [name] [sec]
//!   forma-studio snapshot [dir] [--grid 4x3] [--at 0,2.5,5] [--safe-zones] [--out review.png]
//!   forma-studio asset <import|add-block|blocks|list|remove|generate> [dir] ...
//!   forma-studio build [dir] [--out dist]
//!   forma-studio shorts [dir] [--out shorts] [--param NAME] [--frames 48] [--fps 24]
//!   forma-studio tts [dir] [--text "..."] [--from-timeline] [--provider edge|openai|elevenlabs]
//!   forma-studio agent [dir] --prompt "..." [--provider openai|anthropic|gemini|openrouter|ollama|demo]
//!   forma-studio update [--check]
//!   forma-studio --version

mod agent;
mod director;
mod glb_import;
mod lint;
mod project;
mod registry;
mod server;
mod snapshot;
mod timeline;
mod tts;
mod update;
mod viewport;

use agent::{run_agent_turn, AgentConfig, AgentTurnRequest};
use director::{reframe_tagged_shots, solve_toric_shot, ShotRequest};
use glb_import::{
    add_registry_block_to_project, generate_external_3d_asset, import_external_glb,
};
use lint::lint_project;
use project::{evaluate_project, init_project, load_manifest, save_manifest};
use registry::REGISTRY;
use server::{build_project_artifacts, build_shorts_pack, start_studio_server};
use snapshot::{save_contact_sheet_png, SnapshotOptions};
use std::path::PathBuf;
use std::process;
use timeline::{
    load_timeline, parse_at_spec, parse_time_delta, resolve_timeline_cues, save_timeline,
    PartAnimation,
};
use viewport::serialize_project_viewport;

fn print_help() {
    println!(
        "forma-studio {} — Agent-Native 3D Video & CAD Studio (HyperFrames for 3D)\n\
         \n\
         CORE WORKSPACE & STUDIO UI:\n\
           forma-studio init [dir] [--template short|enclosure|flange|mug|blank] [--name NAME]\n\
           forma-studio preview [dir] [--port 4173] [--host 127.0.0.1] [--no-open] [--no-update-check]\n\
           forma-studio check [dir]\n\
           forma-studio build [dir] [--out dist]\n\
         \n\
         3D VIDEO DIRECTION, CUES, LINTING & SNAPSHOTS:\n\
           forma-studio lint [dir] [--json] [--strict]\n\
           forma-studio shot add [dir] --style <establish|hero|medium|closeup|over-shoulder|low-angle|top-down|cutaway> --focus <part|all> --at <0..4|\"@word('...')\"> [--dur 4s] [--from PART] [--orbit DEG] [--dolly MULT]\n\
           forma-studio shot reframe [dir] | forma-studio shot list [dir]\n\
           forma-studio anim add [dir] <target> --action <pop_in|spin|hover|wave|talk|point_right|...> --at <0..3|\"@word('...')\"> [--dur 1.0s]\n\
           forma-studio cue sync [dir] | forma-studio cue set [dir] <name> <sec> | forma-studio cue list [dir]\n\
           forma-studio snapshot [dir] [--grid 4x3] [--at 0,2.5,5] [--no-safe-zones] [--out review.png]\n\
         \n\
         HYBRID 3D ASSETS, VOICEOVER TTS & AI AGENT:\n\
           forma-studio asset import [dir] <file.glb> [--as NAME] [--scale-size NUM] [--at x,y,z]\n\
           forma-studio asset add-block [dir] <block_id> [--as NAME] | forma-studio asset blocks\n\
           forma-studio asset generate [dir] --prompt \"...\" --as NAME [--cmd \"...\"] [--scale-size NUM]\n\
           forma-studio asset list [dir] | forma-studio asset remove [dir] <name>\n\
           forma-studio tts [dir] [--text \"...\"] [--from-timeline] [--provider edge|openai|elevenlabs] [--voice NAME] [--rate +0%]\n\
           forma-studio shorts [dir] [--out shorts] [--param NAME] [--frames 48] [--fps 24] [--hook \"...\"]\n\
           forma-studio agent [dir] --prompt \"...\" [--provider ...] [--model ...] [--no-visual]\n\
         \n\
         UPDATES:\n\
           forma-studio update [--check]     download, verify (SHA256SUMS.txt) and install the latest release\n\
           forma-studio --version\n\
         \n\
         ENVIRONMENT VARIABLES (optional; can also be configured in Studio Settings):\n\
           OPENAI_API_KEY | ANTHROPIC_API_KEY | GEMINI_API_KEY | OPENROUTER_API_KEY | TRIPO_API_KEY | FORMA_3D_GEN_CMD\n\
           FORMA_STUDIO_NO_UPDATE_CHECK=1    disable the launch-time update check",
        update::CURRENT_VERSION
    );
}

fn ensure_project_exists(dir: &PathBuf, template: &str) -> Result<(), String> {
    if !dir.join("forma.json").is_file() && !dir.join("assembly.forma").is_file() {
        let name = dir
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty() && *s != ".")
            .unwrap_or("forma-project");
        println!(
            "No forma.json found in {} — scaffolding starter '{template}' project...",
            dir.display()
        );
        init_project(dir, name, template)?;
    }
    Ok(())
}

fn parse_vec3_csv(s: &str) -> Option<[f64; 3]> {
    let nums: Vec<f64> = s
        .split(',')
        .filter_map(|p| p.trim().parse::<f64>().ok())
        .collect();
    if nums.len() == 3 {
        Some([nums[0], nums[1], nums[2]])
    } else {
        None
    }
}

fn resolve_dir_arg(cand: Option<&String>) -> (PathBuf, bool) {
    if let Some(s) = cand {
        let p = PathBuf::from(s);
        if p.is_dir() || p.join("forma.json").is_file() {
            return (p, true);
        }
    }
    (PathBuf::from("."), false)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    update::cleanup_old_binaries();
    match args.first().map(|s| s.as_str()) {
        Some("-h" | "--help" | "help") => {
            print_help();
            return;
        }
        Some("-V" | "--version" | "version") => {
            println!("forma-studio {}", update::CURRENT_VERSION);
            return;
        }
        Some("update") => {
            let check_only = args.iter().skip(1).any(|a| a == "--check");
            if let Err(e) = update::run_update(check_only) {
                eprintln!("ERR: {e}");
                process::exit(1);
            }
            return;
        }
        _ => {}
    }

    let cmd = args.first().map(|s| s.as_str()).unwrap_or("preview");
    match cmd {
        "init" => {
            let mut dir = PathBuf::from("forma-project");
            let mut dir_set = false;
            let mut template = "enclosure".to_string();
            let mut name_override: Option<String> = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--template" | "-t" if i + 1 < args.len() => {
                        template = args[i + 1].clone();
                        i += 2;
                    }
                    "--name" | "-n" if i + 1 < args.len() => {
                        name_override = Some(args[i + 1].clone());
                        i += 2;
                    }
                    arg if !arg.starts_with('-') && !dir_set => {
                        dir = PathBuf::from(arg);
                        dir_set = true;
                        i += 1;
                    }
                    _ => i += 1,
                }
            }
            let name = name_override.unwrap_or_else(|| {
                dir.file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("forma-project")
                    .to_string()
            });
            match init_project(&dir, &name, &template) {
                Ok(manifest) => {
                    println!(
                        "Initialized Forma Studio project '{}' ({}) in {}",
                        manifest.name,
                        template,
                        dir.display()
                    );
                    println!("Next: forma-studio preview {}", dir.display());
                }
                Err(e) => {
                    eprintln!("ERR: {e}");
                    process::exit(1);
                }
            }
        }
        "check" => {
            let dir = args
                .get(1)
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            match evaluate_project(&dir, true, None) {
                Ok(ev) => {
                    println!("{}", ev.observation.text);
                    if !ev.observation.ok {
                        process::exit(1);
                    }
                }
                Err(e) => {
                    eprintln!("ERR: {e}");
                    process::exit(1);
                }
            }
        }
        "lint" => {
            let mut dir = PathBuf::from(".");
            let mut dir_set = false;
            let mut as_json = false;
            let mut strict = false;
            for a in args.iter().skip(1) {
                match a.as_str() {
                    "--json" => as_json = true,
                    "--strict" => strict = true,
                    s if !s.starts_with('-') && !dir_set => {
                        dir = PathBuf::from(s);
                        dir_set = true;
                    }
                    _ => {}
                }
            }
            match lint_project(&dir) {
                Ok(rep) => {
                    if as_json {
                        println!("{}", serde_json::to_string_pretty(&rep).unwrap_or_default());
                    } else {
                        println!("{}", rep.summary_text);
                    }
                    if rep.errors > 0 || (strict && rep.warnings > 0) {
                        process::exit(1);
                    }
                }
                Err(e) => {
                    eprintln!("ERR: {e}");
                    process::exit(1);
                }
            }
        }
        "shot" => {
            let sub = args.get(1).map(|s| s.as_str()).unwrap_or("list");
            match sub {
                "list" => {
                    let dir = args
                        .get(2)
                        .map(PathBuf::from)
                        .unwrap_or_else(|| PathBuf::from("."));
                    let tl = load_timeline(&dir);
                    println!(
                        "Timeline '{}' ({}, {:.2}s) — {} shot(s):",
                        tl.title,
                        tl.aspect,
                        tl.duration,
                        tl.shots.len()
                    );
                    for s in &tl.shots {
                        println!(
                            "  - {} [{:.2}s..{:.2}s] '{}' style={} focus={} dist={:.1}->{:.1} cue={:?}",
                            s.id,
                            s.start,
                            s.end,
                            s.label,
                            s.style.as_deref().unwrap_or("-"),
                            s.focus.as_deref().unwrap_or("-"),
                            s.dist_from,
                            s.dist_to,
                            s.at_cue
                        );
                    }
                }
                "reframe" => {
                    let dir = args
                        .get(2)
                        .map(PathBuf::from)
                        .unwrap_or_else(|| PathBuf::from("."));
                    let manifest = load_manifest(&dir).unwrap_or_default();
                    match evaluate_project(&dir, false, None) {
                        Ok(ev) => {
                            let vp = serialize_project_viewport(&dir, &ev.scene, &manifest);
                            let mut tl = load_timeline(&dir);
                            let reframed = reframe_tagged_shots(&vp, &mut tl);
                            let cues = resolve_timeline_cues(&mut tl);
                            if let Err(e) = save_timeline(&dir, &tl) {
                                eprintln!("ERR: {e}");
                                process::exit(1);
                            }
                            println!(
                                "OK reframed {} shot(s), synced {} cue(s) in {}/timeline.json",
                                reframed,
                                cues.resolved.len(),
                                dir.display()
                            );
                        }
                        Err(e) => {
                            eprintln!("ERR: {e}");
                            process::exit(1);
                        }
                    }
                }
                "add" => {
                    let mut dir = PathBuf::from(".");
                    let mut dir_set = false;
                    let mut req = ShotRequest::default();
                    let mut i = 2;
                    while i < args.len() {
                        match args[i].as_str() {
                            "--id" if i + 1 < args.len() => {
                                req.id = Some(args[i + 1].clone());
                                i += 2;
                            }
                            "--label" if i + 1 < args.len() => {
                                req.label = Some(args[i + 1].clone());
                                i += 2;
                            }
                            "--at" if i + 1 < args.len() => {
                                req.at = args[i + 1].clone();
                                i += 2;
                            }
                            "--dur" if i + 1 < args.len() => {
                                req.dur = parse_time_delta(&args[i + 1]);
                                i += 2;
                            }
                            "--style" if i + 1 < args.len() => {
                                req.style = args[i + 1].clone();
                                i += 2;
                            }
                            "--focus" if i + 1 < args.len() => {
                                req.focus = args[i + 1].clone();
                                i += 2;
                            }
                            "--from" if i + 1 < args.len() => {
                                req.from_subject = Some(args[i + 1].clone());
                                i += 2;
                            }
                            "--orbit" if i + 1 < args.len() => {
                                let cleaned = args[i + 1].trim_end_matches("deg").trim_start_matches('+');
                                req.orbit_deg = cleaned.parse::<f64>().ok();
                                i += 2;
                            }
                            "--dolly" if i + 1 < args.len() => {
                                req.dolly = args[i + 1].parse::<f64>().ok();
                                i += 2;
                            }
                            "--rule-of-thirds" if i + 1 < args.len() => {
                                req.rule_of_thirds = args[i + 1].clone();
                                i += 2;
                            }
                            "--clip" if i + 1 < args.len() => {
                                req.clip_axis = Some(args[i + 1].clone());
                                i += 2;
                            }
                            s if !s.starts_with('-') && !dir_set => {
                                dir = PathBuf::from(s);
                                dir_set = true;
                                i += 1;
                            }
                            _ => i += 1,
                        }
                    }
                    let manifest = load_manifest(&dir).unwrap_or_default();
                    let ev = match evaluate_project(&dir, false, None) {
                        Ok(e) => e,
                        Err(e) => {
                            eprintln!("ERR: {e}");
                            process::exit(1);
                        }
                    };
                    let vp = serialize_project_viewport(&dir, &ev.scene, &manifest);
                    let mut tl = load_timeline(&dir);
                    match solve_toric_shot(&vp, &tl, &req) {
                        Ok(shot) => {
                            if let Some(pos) = tl.shots.iter().position(|s| s.id == shot.id) {
                                tl.shots[pos] = shot.clone();
                            } else {
                                tl.shots.push(shot.clone());
                            }
                            tl.shots.sort_by(|a, b| {
                                a.start
                                    .partial_cmp(&b.start)
                                    .unwrap_or(std::cmp::Ordering::Equal)
                            });
                            if let Err(e) = save_timeline(&dir, &tl) {
                                eprintln!("ERR: {e}");
                                process::exit(1);
                            }
                            println!(
                                "OK added shot '{}' [{:.2}s..{:.2}s] style={} focus={} target=[{:.1},{:.1},{:.1}] dist={:.1}->{:.1}",
                                shot.id,
                                shot.start,
                                shot.end,
                                req.style,
                                req.focus,
                                shot.target[0],
                                shot.target[1],
                                shot.target[2],
                                shot.dist_from,
                                shot.dist_to
                            );
                        }
                        Err(e) => {
                            eprintln!("ERR: {e}");
                            process::exit(1);
                        }
                    }
                }
                other => {
                    eprintln!("ERR: unknown shot subcommand '{other}' (expected add | list | reframe)");
                    process::exit(2);
                }
            }
        }
        "anim" => {
            let sub = args.get(1).map(|s| s.as_str()).unwrap_or("list");
            match sub {
                "list" => {
                    let dir = args
                        .get(2)
                        .map(PathBuf::from)
                        .unwrap_or_else(|| PathBuf::from("."));
                    let tl = load_timeline(&dir);
                    println!("{} animation(s) in {}/timeline.json:", tl.animations.len(), dir.display());
                    for a in &tl.animations {
                        println!(
                            "  - {} target={} action={} [{:.2}s..{:.2}s] cue={:?}",
                            a.id, a.target, a.action, a.start, a.end, a.at_cue
                        );
                    }
                }
                "add" => {
                    let (dir, consumed_dir) = resolve_dir_arg(args.get(2));
                    let mut i = if consumed_dir { 3 } else { 2 };
                    let mut target = String::new();
                    let mut action = "pop_in".to_string();
                    let mut at_str = "0..2".to_string();
                    let mut dur_opt: Option<f64> = None;
                    let mut intensity = 1.0_f64;
                    let mut id_opt: Option<String> = None;

                    while i < args.len() {
                        match args[i].as_str() {
                            "--target" if i + 1 < args.len() => {
                                target = args[i + 1].clone();
                                i += 2;
                            }
                            "--action" if i + 1 < args.len() => {
                                action = args[i + 1].clone();
                                i += 2;
                            }
                            "--at" if i + 1 < args.len() => {
                                at_str = args[i + 1].clone();
                                i += 2;
                            }
                            "--dur" if i + 1 < args.len() => {
                                dur_opt = parse_time_delta(&args[i + 1]);
                                i += 2;
                            }
                            "--intensity" if i + 1 < args.len() => {
                                intensity = args[i + 1].parse().unwrap_or(1.0);
                                i += 2;
                            }
                            "--id" if i + 1 < args.len() => {
                                id_opt = Some(args[i + 1].clone());
                                i += 2;
                            }
                            s if !s.starts_with('-') && target.is_empty() => {
                                target = s.to_string();
                                i += 1;
                            }
                            _ => i += 1,
                        }
                    }
                    if target.is_empty() {
                        eprintln!("ERR: missing animation <target> part name");
                        process::exit(2);
                    }
                    let mut tl = load_timeline(&dir);
                    match parse_at_spec(&at_str, dur_opt, 1.2, &tl) {
                        Ok((start, end, at_cue, end_cue)) => {
                            let id = id_opt.unwrap_or_else(|| format!("anim_{}", tl.animations.len() + 1));
                            let anim = PartAnimation {
                                id: id.clone(),
                                target: target.clone(),
                                action: action.clone(),
                                start,
                                end,
                                at_cue: at_cue.clone(),
                                end_cue,
                                dur: dur_opt,
                                intensity,
                                pos_from: None,
                                pos_to: None,
                                rot_deg_from: None,
                                rot_deg_to: None,
                                scale_from: None,
                                scale_to: None,
                            };
                            if let Some(pos) = tl.animations.iter().position(|a| a.id == id) {
                                tl.animations[pos] = anim;
                            } else {
                                tl.animations.push(anim);
                            }
                            if let Err(e) = save_timeline(&dir, &tl) {
                                eprintln!("ERR: {e}");
                                process::exit(1);
                            }
                            println!(
                                "OK bound animation '{id}' ({target} -> {action}) at {start:.2}s..{end:.2}s (cue={at_cue:?})"
                            );
                        }
                        Err(e) => {
                            eprintln!("ERR: {e}");
                            process::exit(1);
                        }
                    }
                }
                other => {
                    eprintln!("ERR: unknown anim subcommand '{other}' (expected add | list)");
                    process::exit(2);
                }
            }
        }
        "cue" => {
            let sub = args.get(1).map(|s| s.as_str()).unwrap_or("sync");
            match sub {
                "sync" => {
                    let dir = args
                        .get(2)
                        .map(PathBuf::from)
                        .unwrap_or_else(|| PathBuf::from("."));
                    let mut tl = load_timeline(&dir);
                    let rep = resolve_timeline_cues(&mut tl);
                    if let Err(e) = save_timeline(&dir, &tl) {
                        eprintln!("ERR: {e}");
                        process::exit(1);
                    }
                    println!(
                        "Synced cues in {}/timeline.json: {} resolved, {} unresolved",
                        dir.display(),
                        rep.resolved.len(),
                        rep.unresolved.len()
                    );
                    for r in &rep.resolved {
                        println!("  + {r}");
                    }
                    for u in &rep.unresolved {
                        eprintln!("  ! {u}");
                    }
                    if !rep.unresolved.is_empty() {
                        process::exit(1);
                    }
                }
                "set" => {
                    let (dir, consumed) = resolve_dir_arg(args.get(2));
                    let base = if consumed { 3 } else { 2 };
                    let Some(name) = args.get(base) else {
                        eprintln!("ERR: usage: forma-studio cue set [dir] <name> <seconds>");
                        process::exit(2);
                    };
                    let Some(sec) = args.get(base + 1).and_then(|s| parse_time_delta(s)) else {
                        eprintln!("ERR: invalid cue timestamp");
                        process::exit(2);
                    };
                    let mut tl = load_timeline(&dir);
                    tl.cues.insert(name.clone(), sec);
                    let rep = resolve_timeline_cues(&mut tl);
                    if let Err(e) = save_timeline(&dir, &tl) {
                        eprintln!("ERR: {e}");
                        process::exit(1);
                    }
                    println!(
                        "Set @cue('{name}') = {sec:.2}s ({} dependent triggers updated)",
                        rep.resolved.len()
                    );
                }
                "list" => {
                    let dir = args
                        .get(2)
                        .map(PathBuf::from)
                        .unwrap_or_else(|| PathBuf::from("."));
                    let tl = load_timeline(&dir);
                    println!("Named cues ({}):", tl.cues.len());
                    for (k, v) in &tl.cues {
                        println!("  @cue('{k}') = {v:.2}s");
                    }
                }
                other => {
                    eprintln!("ERR: unknown cue subcommand '{other}' (expected sync | set | list)");
                    process::exit(2);
                }
            }
        }
        "snapshot" => {
            let mut dir = PathBuf::from(".");
            let mut dir_set = false;
            let mut opts = SnapshotOptions::default();
            let mut out_path: Option<PathBuf> = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--grid" | "-g" if i + 1 < args.len() => {
                        if let Some((c, r)) = args[i + 1].split_once('x') {
                            opts.cols = c.parse().unwrap_or(4);
                            opts.rows = r.parse().unwrap_or(3);
                        }
                        i += 2;
                    }
                    "--tile-width" if i + 1 < args.len() => {
                        opts.tile_w = args[i + 1].parse().unwrap_or(270);
                        i += 2;
                    }
                    "--at" if i + 1 < args.len() => {
                        opts.timestamps = args[i + 1]
                            .split(',')
                            .filter_map(|t| parse_time_delta(t))
                            .collect();
                        i += 2;
                    }
                    "--safe-zones" => {
                        opts.safe_zones = true;
                        i += 1;
                    }
                    "--no-safe-zones" => {
                        opts.safe_zones = false;
                        i += 1;
                    }
                    "--out" | "-o" if i + 1 < args.len() => {
                        out_path = Some(PathBuf::from(&args[i + 1]));
                        i += 2;
                    }
                    s if !s.starts_with('-') && !dir_set => {
                        dir = PathBuf::from(s);
                        dir_set = true;
                        i += 1;
                    }
                    _ => i += 1,
                }
            }
            let out = out_path.unwrap_or_else(|| dir.join("dist").join("contact_sheet.png"));
            match save_contact_sheet_png(&dir, &out, &opts) {
                Ok(res) => {
                    println!(
                        "OK [{:.1}ms] rendered {} tile(s) ({}x{} px, {} KB) -> {}",
                        res.elapsed_ms,
                        res.tiles,
                        res.width,
                        res.height,
                        res.bytes / 1024,
                        out.display()
                    );
                }
                Err(e) => {
                    eprintln!("ERR: {e}");
                    process::exit(1);
                }
            }
        }
        "asset" | "add" => {
            // `forma-studio add [dir] <block_id>` is shorthand for `forma-studio asset add-block`
            let sub = if cmd == "add" {
                "add-block"
            } else {
                args.get(1).map(|s| s.as_str()).unwrap_or("list")
            };
            let arg_start = if cmd == "add" { 1 } else { 2 };

            match sub {
                "blocks" => {
                    println!("Available verified Forma-Pipe 3D blocks ({}):", REGISTRY.len());
                    for item in REGISTRY {
                        println!("  - {:<18} [{}] {}", item.id, item.category, item.description);
                    }
                }
                "list" => {
                    let dir = args
                        .get(arg_start)
                        .map(PathBuf::from)
                        .unwrap_or_else(|| PathBuf::from("."));
                    let m = load_manifest(&dir).unwrap_or_default();
                    println!("External .glb/.vrm assets in {}/forma.json ({}):", dir.display(), m.assets.len());
                    for a in &m.assets {
                        println!(
                            "  - {} ({}) pos={:?} scale={} target_size={:?} clip={:?}",
                            a.name, a.path, a.pos, a.scale, a.target_size, a.clip
                        );
                    }
                }
                "remove" => {
                    let (dir, consumed) = resolve_dir_arg(args.get(arg_start));
                    let idx = if consumed { arg_start + 1 } else { arg_start };
                    let Some(name) = args.get(idx) else {
                        eprintln!("ERR: usage: forma-studio asset remove [dir] <name>");
                        process::exit(2);
                    };
                    let mut m = load_manifest(&dir).unwrap_or_default();
                    let before = m.assets.len();
                    m.assets.retain(|a| a.name != *name);
                    if m.assets.len() == before {
                        eprintln!("ERR: asset '{name}' not found in forma.json");
                        process::exit(1);
                    }
                    save_manifest(&dir, &m).unwrap();
                    println!("Removed asset '{name}' from {}/forma.json", dir.display());
                }
                "add-block" => {
                    let (dir, consumed) = resolve_dir_arg(args.get(arg_start));
                    let mut i = if consumed { arg_start + 1 } else { arg_start };
                    let mut block_id = String::new();
                    let mut as_name: Option<String> = None;
                    while i < args.len() {
                        match args[i].as_str() {
                            "--as" if i + 1 < args.len() => {
                                as_name = Some(args[i + 1].clone());
                                i += 2;
                            }
                            s if !s.starts_with('-') && block_id.is_empty() => {
                                block_id = s.to_string();
                                i += 1;
                            }
                            _ => i += 1,
                        }
                    }
                    if block_id.is_empty() {
                        eprintln!("ERR: missing <block_id> (run `forma-studio asset blocks` to list)");
                        process::exit(2);
                    }
                    match add_registry_block_to_project(&dir, &block_id, as_name.as_deref()) {
                        Ok(rel) => println!(
                            "OK added block '{block_id}' -> {}/{} (wired into assembly.forma)",
                            dir.display(),
                            rel
                        ),
                        Err(e) => {
                            eprintln!("ERR: {e}");
                            process::exit(1);
                        }
                    }
                }
                "import" => {
                    let (dir, consumed) = resolve_dir_arg(args.get(arg_start));
                    let mut i = if consumed { arg_start + 1 } else { arg_start };
                    let mut glb_file: Option<PathBuf> = None;
                    let mut as_name: Option<String> = None;
                    let mut target_size: Option<f64> = None;
                    let mut scale = 1.0_f64;
                    let mut pos = [0.0, 0.0, 0.0];
                    let mut rot_deg = [0.0, 0.0, 0.0];
                    let mut ground = true;

                    while i < args.len() {
                        match args[i].as_str() {
                            "--as" if i + 1 < args.len() => {
                                as_name = Some(args[i + 1].clone());
                                i += 2;
                            }
                            "--scale-size" | "--size" if i + 1 < args.len() => {
                                target_size = args[i + 1].trim_end_matches(['m', 's']).parse().ok();
                                i += 2;
                            }
                            "--scale" if i + 1 < args.len() => {
                                scale = args[i + 1].parse().unwrap_or(1.0);
                                i += 2;
                            }
                            "--at" | "--pos" if i + 1 < args.len() => {
                                if let Some(v) = parse_vec3_csv(&args[i + 1]) {
                                    pos = v;
                                }
                                i += 2;
                            }
                            "--rot" if i + 1 < args.len() => {
                                if let Some(v) = parse_vec3_csv(&args[i + 1]) {
                                    rot_deg = v;
                                }
                                i += 2;
                            }
                            "--no-ground" => {
                                ground = false;
                                i += 1;
                            }
                            s if !s.starts_with('-') && glb_file.is_none() => {
                                glb_file = Some(PathBuf::from(s));
                                i += 1;
                            }
                            _ => i += 1,
                        }
                    }
                    let Some(src) = glb_file else {
                        eprintln!("ERR: usage: forma-studio asset import [dir] <file.glb> [--as NAME] [--scale-size NUM] [--at x,y,z]");
                        process::exit(2);
                    };
                    match import_external_glb(
                        &dir,
                        &src,
                        as_name.as_deref(),
                        target_size,
                        scale,
                        pos,
                        rot_deg,
                        ground,
                    ) {
                        Ok((def, sum)) => {
                            println!(
                                "OK imported '{}' ({}) — {} tris, size=[{:.2}, {:.2}, {:.2}], joints={}, clips={:?}",
                                def.name,
                                def.path,
                                sum.triangles,
                                sum.size[0],
                                sum.size[1],
                                sum.size[2],
                                sum.joint_count,
                                sum.animation_clips
                            );
                        }
                        Err(e) => {
                            eprintln!("ERR: {e}");
                            process::exit(1);
                        }
                    }
                }
                "generate" => {
                    let (dir, consumed) = resolve_dir_arg(args.get(arg_start));
                    let mut i = if consumed { arg_start + 1 } else { arg_start };
                    let mut prompt = String::new();
                    let mut as_name = "gen_asset".to_string();
                    let mut cmd_tpl: Option<String> = None;
                    let mut target_size: Option<f64> = None;
                    let mut pos = [0.0, 0.0, 0.0];

                    while i < args.len() {
                        match args[i].as_str() {
                            "--prompt" | "-p" if i + 1 < args.len() => {
                                prompt = args[i + 1].clone();
                                i += 2;
                            }
                            "--as" if i + 1 < args.len() => {
                                as_name = args[i + 1].clone();
                                i += 2;
                            }
                            "--cmd" if i + 1 < args.len() => {
                                cmd_tpl = Some(args[i + 1].clone());
                                i += 2;
                            }
                            "--scale-size" | "--size" if i + 1 < args.len() => {
                                target_size = args[i + 1].parse().ok();
                                i += 2;
                            }
                            "--at" | "--pos" if i + 1 < args.len() => {
                                if let Some(v) = parse_vec3_csv(&args[i + 1]) {
                                    pos = v;
                                }
                                i += 2;
                            }
                            s if !s.starts_with('-') && prompt.is_empty() => {
                                prompt = s.to_string();
                                i += 1;
                            }
                            _ => i += 1,
                        }
                    }
                    if prompt.is_empty() {
                        eprintln!("ERR: usage: forma-studio asset generate [dir] --prompt \"...\" --as NAME [--cmd \"...\"]");
                        process::exit(2);
                    }
                    match generate_external_3d_asset(
                        &dir,
                        &prompt,
                        &as_name,
                        cmd_tpl.as_deref(),
                        target_size,
                        pos,
                    ) {
                        Ok((def, sum)) => println!(
                            "OK generated & imported '{}' ({}) — {} tris, size=[{:.2}, {:.2}, {:.2}]",
                            def.name, def.path, sum.triangles, sum.size[0], sum.size[1], sum.size[2]
                        ),
                        Err(e) => {
                            eprintln!("ERR: {e}");
                            process::exit(1);
                        }
                    }
                }
                other => {
                    eprintln!(
                        "ERR: unknown asset subcommand '{other}' (expected import | add-block | blocks | list | remove | generate)"
                    );
                    process::exit(2);
                }
            }
        }
        "build" => {
            let mut dir = PathBuf::from(".");
            let mut dir_set = false;
            let mut out_dir: Option<PathBuf> = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--out" | "-o" if i + 1 < args.len() => {
                        out_dir = Some(PathBuf::from(&args[i + 1]));
                        i += 2;
                    }
                    arg if !arg.starts_with('-') && !dir_set => {
                        dir = PathBuf::from(arg);
                        dir_set = true;
                        i += 1;
                    }
                    _ => i += 1,
                }
            }
            let out = out_dir.unwrap_or_else(|| dir.join("dist"));
            match build_project_artifacts(&dir, &out) {
                Ok(paths) => {
                    println!("Built {} verified artifacts:", paths.len());
                    for p in paths {
                        println!("  - {}", p.display());
                    }
                }
                Err(e) => {
                    eprintln!("ERR: {e}");
                    process::exit(1);
                }
            }
        }
        "shorts" => {
            let mut dir = PathBuf::from(".");
            let mut dir_set = false;
            let mut out_dir: Option<PathBuf> = None;
            let mut param_name: Option<String> = None;
            let mut frames: usize = 48;
            let mut fps: u32 = 24;
            let mut size: usize = 768;
            let mut hook: Option<String> = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--out" | "-o" if i + 1 < args.len() => {
                        out_dir = Some(PathBuf::from(&args[i + 1]));
                        i += 2;
                    }
                    "--param" if i + 1 < args.len() => {
                        param_name = Some(args[i + 1].clone());
                        i += 2;
                    }
                    "--frames" if i + 1 < args.len() => {
                        frames = args[i + 1].parse().unwrap_or(48);
                        i += 2;
                    }
                    "--fps" if i + 1 < args.len() => {
                        fps = args[i + 1].parse().unwrap_or(24);
                        i += 2;
                    }
                    "--size" if i + 1 < args.len() => {
                        size = args[i + 1].parse().unwrap_or(768);
                        i += 2;
                    }
                    "--hook" if i + 1 < args.len() => {
                        hook = Some(args[i + 1].clone());
                        i += 2;
                    }
                    arg if !arg.starts_with('-') && !dir_set => {
                        dir = PathBuf::from(arg);
                        dir_set = true;
                        i += 1;
                    }
                    _ => i += 1,
                }
            }
            let out = out_dir.unwrap_or_else(|| dir.join("shorts"));
            match build_shorts_pack(
                &dir,
                &out,
                param_name.as_deref(),
                frames,
                fps,
                size,
                hook.as_deref(),
            ) {
                Ok((paths, mp4)) => {
                    println!(
                        "Generated YouTube Shorts pack ({} assets) in {}",
                        paths.len(),
                        out.display()
                    );
                    if let Some(m) = mp4 {
                        println!("Compiled 9:16 MP4 video via ffmpeg: {}", m.display());
                    } else {
                        println!(
                            "Tip: install ffmpeg or open Studio's 'Shorts 9:16' tab for 1-click WebGL2 9:16 video recording."
                        );
                    }
                }
                Err(e) => {
                    eprintln!("ERR: {e}");
                    process::exit(1);
                }
            }
        }
        "tts" => {
            let mut dir = PathBuf::from(".");
            let mut dir_set = false;
            let mut req = tts::TtsRequest::default();
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--text" | "-t" if i + 1 < args.len() => {
                        req.text = args[i + 1].clone();
                        i += 2;
                    }
                    "--file" | "-f" if i + 1 < args.len() => {
                        match std::fs::read_to_string(&args[i + 1]) {
                            Ok(s) => req.text = s,
                            Err(e) => {
                                eprintln!("ERR: failed to read text file: {e}");
                                process::exit(1);
                            }
                        }
                        i += 2;
                    }
                    "--provider" | "-p" if i + 1 < args.len() => {
                        req.provider = args[i + 1].clone();
                        i += 2;
                    }
                    "--voice" | "-v" if i + 1 < args.len() => {
                        req.voice = args[i + 1].clone();
                        i += 2;
                    }
                    "--model" | "-m" if i + 1 < args.len() => {
                        req.model = args[i + 1].clone();
                        i += 2;
                    }
                    "--rate" | "-r" if i + 1 < args.len() => {
                        req.rate = args[i + 1].clone();
                        i += 2;
                    }
                    "--out" | "-o" if i + 1 < args.len() => {
                        req.out_path = args[i + 1].clone();
                        i += 2;
                    }
                    "--from-timeline" => {
                        req.from_timeline = true;
                        i += 1;
                    }
                    "--no-attach" => {
                        req.attach_timeline = false;
                        i += 1;
                    }
                    arg if !arg.starts_with('-') && !dir_set => {
                        dir = PathBuf::from(arg);
                        dir_set = true;
                        i += 1;
                    }
                    _ => i += 1,
                }
            }
            if req.text.trim().is_empty() && !req.from_timeline {
                req.from_timeline = true;
            }
            match tts::generate_tts(&dir, &req) {
                Ok(res) => {
                    println!(
                        "Generated TTS voiceover: {} ({} KB, provider={}, voice={}, rtl={}, attached={})",
                        res.path,
                        res.bytes / 1024,
                        res.provider,
                        res.voice,
                        res.rtl_detected,
                        res.attached_to_timeline
                    );
                }
                Err(e) => {
                    eprintln!("ERR: {e}");
                    process::exit(1);
                }
            }
        }
        "agent" => {
            let mut dir = PathBuf::from(".");
            let mut dir_set = false;
            let mut prompt = String::new();
            let mut target_part: Option<String> = None;
            let mut cfg = AgentConfig::default();
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--prompt" | "-p" if i + 1 < args.len() => {
                        prompt = args[i + 1].clone();
                        i += 2;
                    }
                    "--part" if i + 1 < args.len() => {
                        target_part = Some(args[i + 1].clone());
                        i += 2;
                    }
                    "--provider" if i + 1 < args.len() => {
                        cfg.provider = args[i + 1].clone();
                        i += 2;
                    }
                    "--model" if i + 1 < args.len() => {
                        cfg.model = args[i + 1].clone();
                        i += 2;
                    }
                    "--base-url" if i + 1 < args.len() => {
                        cfg.base_url = args[i + 1].clone();
                        i += 2;
                    }
                    "--no-visual" => {
                        cfg.visual_critique = false;
                        i += 1;
                    }
                    arg if !arg.starts_with('-') && !dir_set => {
                        dir = PathBuf::from(arg);
                        dir_set = true;
                        i += 1;
                    }
                    _ => i += 1,
                }
            }
            if prompt.trim().is_empty() {
                eprintln!("ERR: --prompt \"...\" is required");
                process::exit(2);
            }
            if let Err(e) = ensure_project_exists(&dir, "enclosure") {
                eprintln!("ERR: {e}");
                process::exit(1);
            }
            let req = AgentTurnRequest {
                prompt,
                target_part,
                history: Vec::new(),
                config: cfg,
            };
            let res = run_agent_turn(&dir, "cli_1", &req, |ev| {
                if ev.kind != "assistant" && ev.kind != "done" {
                    println!("[{}] {}: {}", ev.kind, ev.title, ev.detail);
                }
            });
            println!("\n{}", res.reply);
            if res.error.is_some() {
                process::exit(1);
            }
        }
        _ => {
            // `forma-studio preview [dir]` or `forma-studio [dir]`
            let start_idx = if cmd == "preview" { 1 } else { 0 };
            let mut dir = PathBuf::from("forma-workspace");
            let mut dir_set = false;
            let mut port: u16 = 4173;
            let mut host = "127.0.0.1".to_string();
            let mut open_browser = true;
            let mut update_check = true;
            let mut i = start_idx;
            while i < args.len() {
                match args[i].as_str() {
                    "--port" | "-p" if i + 1 < args.len() => {
                        port = args[i + 1].parse().unwrap_or(4173);
                        i += 2;
                    }
                    "--host" if i + 1 < args.len() => {
                        host = args[i + 1].clone();
                        i += 2;
                    }
                    "--no-open" => {
                        open_browser = false;
                        i += 1;
                    }
                    "--no-update-check" => {
                        update_check = false;
                        i += 1;
                    }
                    arg if !arg.starts_with('-') && !dir_set => {
                        dir = PathBuf::from(arg);
                        dir_set = true;
                        i += 1;
                    }
                    _ => i += 1,
                }
            }
            if !dir_set && PathBuf::from("forma.json").is_file() {
                dir = PathBuf::from(".");
            }
            if let Err(e) = ensure_project_exists(&dir, "short") {
                eprintln!("ERR: {e}");
                process::exit(1);
            }
            let canon = dir.canonicalize().unwrap_or(dir);
            update::spawn_background_check(update_check);
            if let Err(e) = start_studio_server(canon, &host, port, open_browser) {
                eprintln!("ERR: {e}");
                process::exit(1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{
        bundle_project, evaluate_project, init_project, load_manifest, restore_checkpoint,
        save_checkpoint,
    };
    use crate::registry::REGISTRY;
    use crate::snapshot::render_contact_sheet_png;
    use crate::timeline::{CaptionClip, CaptionWord};
    use forma_core::Scene;
    use forma_lang::{eval_script, Dialect};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("forma_studio_test_{tag}_{nanos}"))
    }

    #[test]
    fn all_starter_templates_evaluate_strictly_watertight() {
        for tpl in ["short", "enclosure", "flange", "mug", "blank"] {
            let dir = temp_dir(tpl);
            let manifest = init_project(&dir, &format!("test_{tpl}"), tpl)
                .unwrap_or_else(|e| panic!("init {tpl} failed: {e}"));
            let bundled = bundle_project(&dir, &manifest, None)
                .unwrap_or_else(|e| panic!("bundle {tpl} failed: {e}"));
            assert!(bundled.contains("units("), "expected units() in {tpl}");
            let ev = evaluate_project(&dir, true, None)
                .unwrap_or_else(|e| panic!("strict eval {tpl} failed: {e}"));
            assert!(
                ev.observation.ok,
                "template {tpl} not watertight:\n{}",
                ev.observation.text
            );
            assert!(
                !ev.observation.parts.is_empty(),
                "template {tpl} produced 0 parts"
            );
            let vp = viewport::serialize_scene_viewport(&ev.scene);
            assert!(!vp.parts.is_empty(), "viewport empty for {tpl}");
            assert!(
                !vp.parts[0].positions.is_empty(),
                "viewport positions empty for {tpl}"
            );
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn all_registry_components_are_strictly_watertight() {
        for item in REGISTRY {
            let mut scene = Scene::new();
            scene.strict_manifold = true;
            let script = format!("units(\"{}\")\n{}", item.unit, item.code);
            let obs = eval_script(&mut scene, Dialect::Pipe, &script)
                .unwrap_or_else(|e| panic!("registry '{}' failed strict eval: {e}", item.id));
            assert!(
                obs.ok,
                "registry '{}' failed manifold check:\n{}",
                item.id, obs.text
            );
        }
    }

    #[test]
    fn checkpoint_save_and_rollback_works() {
        let dir = temp_dir("cp");
        init_project(&dir, "cp_test", "flange").unwrap();
        let ev1 = evaluate_project(&dir, true, None).unwrap();
        let cp = save_checkpoint(&dir, "v1", "user", Some(&ev1)).unwrap();

        let mut m = load_manifest(&dir).unwrap();
        m.params.get_mut("width").unwrap().value = 140.0;
        project::save_manifest(&dir, &m).unwrap();
        assert_eq!(load_manifest(&dir).unwrap().params["width"].value, 140.0);

        restore_checkpoint(&dir, &cp.id).unwrap();
        assert_eq!(load_manifest(&dir).unwrap().params["width"].value, 100.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn demo_agent_updates_params_and_renders_visual() {
        let dir = temp_dir("demo");
        init_project(&dir, "demo_enc", "enclosure").unwrap();
        let req = AgentTurnRequest {
            prompt: "make it wider and explode the lid".into(),
            target_part: Some("lid".into()),
            history: Vec::new(),
            config: AgentConfig {
                provider: "demo".into(),
                visual_critique: true,
                ..AgentConfig::default()
            },
        };
        let mut events = Vec::new();
        let res = run_agent_turn(&dir, "t1", &req, |ev| events.push(ev));
        assert!(res.error.is_none());
        assert!(res.mutated);
        assert!(res.watertight);
        assert!(events.iter().any(|e| e.kind == "visual" && e.image_b64.is_some()));
        let m = load_manifest(&dir).unwrap();
        assert!(m.params["width"].value > 84.0);
        assert_eq!(m.params["lid_lift"].value, 18.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn build_project_exports_all_formats() {
        let dir = temp_dir("build");
        init_project(&dir, "my_flange", "flange").unwrap();
        let out = dir.join("dist");
        let files = build_project_artifacts(&dir, &out).unwrap();
        assert_eq!(files.len(), 5);
        for f in &files {
            assert!(f.is_file(), "missing artifact {}", f.display());
            assert!(std::fs::metadata(f).unwrap().len() > 100);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn word_and_cue_triggers_sync_shots_and_animations() {
        let mut doc = timeline::TimelineDoc::default();
        doc.cues.insert("reveal".into(), 6.25);
        doc.captions = vec![CaptionClip {
            id: "c1".into(),
            start: 0.0,
            end: 5.0,
            text: "مضيق هرمز وخام برنت".into(),
            style: "subtitle".into(),
            accent: "#38bdf8".into(),
            words: vec![
                CaptionWord { text: "مضيق".into(), start: 0.40, end: 0.90 },
                CaptionWord { text: "هرمز،".into(), start: 0.95, end: 1.55 },
                CaptionWord { text: "وخام".into(), start: 2.10, end: 2.60 },
                CaptionWord { text: "برنت!".into(), start: 2.65, end: 3.30 },
            ],
        }];
        doc.shots[0].at_cue = Some("@word('هرمز')-0.2s".into());
        doc.shots[0].end_cue = Some("@word('برنت').end+0.2s".into());
        doc.animations.push(PartAnimation {
            id: "a1".into(),
            target: "bar_brent".into(),
            action: "pop_in".into(),
            start: 0.0,
            end: 1.0,
            at_cue: Some("@cue('reveal')+250ms".into()),
            end_cue: None,
            dur: Some(1.2),
            intensity: 1.0,
            pos_from: None,
            pos_to: None,
            rot_deg_from: None,
            rot_deg_to: None,
            scale_from: None,
            scale_to: None,
        });

        let rep = resolve_timeline_cues(&mut doc);
        assert!(rep.unresolved.is_empty(), "unresolved: {:?}", rep.unresolved);
        assert!((doc.shots[0].start - 0.75).abs() < 1e-3);
        assert!((doc.shots[0].end - 3.50).abs() < 1e-3);
        assert!((doc.animations[0].start - 6.50).abs() < 1e-3);
        assert!((doc.animations[0].end - 7.70).abs() < 1e-3);
    }

    #[test]
    fn toric_shot_solver_and_linter_verify_framing_and_floating() {
        let dir = temp_dir("toric_lint");
        init_project(&dir, "short_test", "short").unwrap();
        let m = load_manifest(&dir).unwrap();
        let ev = evaluate_project(&dir, true, None).unwrap();
        let vp = serialize_project_viewport(&dir, &ev.scene, &m);
        let mut tl = load_timeline(&dir);

        let shot = solve_toric_shot(
            &vp,
            &tl,
            &ShotRequest {
                id: Some("shot_focus".into()),
                at: "0..12".into(),
                style: "medium-closeup".into(),
                focus: "bot_head".into(),
                ..ShotRequest::default()
            },
        )
        .unwrap();
        tl.shots = vec![shot];
        save_timeline(&dir, &tl).unwrap();

        let rep_ok = lint_project(&dir).unwrap();
        assert_eq!(rep_ok.errors, 0, "unexpected lint errors:\n{}", rep_ok.summary_text);

        // Inject an intentionally floating box + broken @word cue and verify linter catches both!
        let asm_path = dir.join("assembly.forma");
        let mut asm = std::fs::read_to_string(&asm_path).unwrap();
        asm.push_str("\nfloating_crate = box(10, 10, 10) | move(120, 120, 140)\n");
        std::fs::write(&asm_path, asm).unwrap();

        let mut bad_tl = load_timeline(&dir);
        bad_tl.animations.push(PartAnimation {
            id: "bad_cue".into(),
            target: "floating_crate".into(),
            action: "spin".into(),
            start: 0.0,
            end: 1.0,
            at_cue: Some("@word('missing_token_xyz')".into()),
            end_cue: None,
            dur: Some(1.0),
            intensity: 1.0,
            pos_from: None,
            pos_to: None,
            rot_deg_from: None,
            rot_deg_to: None,
            scale_from: None,
            scale_to: None,
        });
        // Write raw JSON directly so `save_timeline` doesn't pre-consume
        std::fs::write(
            dir.join("timeline.json"),
            serde_json::to_string_pretty(&bad_tl).unwrap(),
        )
        .unwrap();

        let rep_bad = lint_project(&dir).unwrap();
        assert!(
            rep_bad.issues.iter().any(|i| i.code == "timeline/cue"),
            "expected timeline/cue error, got:\n{}",
            rep_bad.summary_text
        );
        assert!(
            rep_bad.issues.iter().any(|i| i.code == "spatial/floating"),
            "expected spatial/floating warning, got:\n{}",
            rep_bad.summary_text
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn contact_sheet_and_hybrid_glb_import_work_end_to_end() {
        let src_dir = temp_dir("glb_src");
        init_project(&src_dir, "src_flange", "flange").unwrap();
        let dist = src_dir.join("dist");
        build_project_artifacts(&src_dir, &dist).unwrap();
        let exported_glb = dist.join("src_flange.glb");
        assert!(exported_glb.is_file());

        let dst_dir = temp_dir("glb_dst");
        init_project(&dst_dir, "hybrid_scene", "short").unwrap();

        // Add a verified registry block + import external .glb asset normalized to 45mm
        let rel_block = add_registry_block_to_project(&dst_dir, "hex_bolt", Some("hero_bolt")).unwrap();
        assert_eq!(rel_block, "parts/hero_bolt.forma");

        let (def, sum) = import_external_glb(
            &dst_dir,
            &exported_glb,
            Some("imported_flange"),
            Some(45.0),
            1.0,
            [35.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            true,
        )
        .unwrap();
        assert_eq!(def.name, "imported_flange");
        assert!(sum.triangles > 10);
        let max_s = sum.size[0].max(sum.size[1]).max(sum.size[2]);
        assert!((max_s - 45.0).abs() < 0.5, "expected max size ~45, got {:?}", sum.size);
        assert!(sum.bbox_min[2].abs() < 1e-3, "expected grounded z_min=0, got {}", sum.bbox_min[2]);

        let m = load_manifest(&dst_dir).unwrap();
        let ev = evaluate_project(&dst_dir, true, None).unwrap();
        let vp = serialize_project_viewport(&dst_dir, &ev.scene, &m);
        assert!(vp.parts.iter().any(|p| p.name == "imported_flange"));

        // Render 3x2 zero-GPU contact sheet PNG over the hybrid (.forma + .glb) scene!
        let (png, snap) = render_contact_sheet_png(
            &dst_dir,
            &SnapshotOptions {
                cols: 3,
                rows: 2,
                tile_w: 180,
                timestamps: Vec::new(),
                safe_zones: true,
            },
        )
        .unwrap();
        assert_eq!(&png[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        assert_eq!(snap.tiles, 6);
        assert!(png.len() > 20_000);

        let _ = std::fs::remove_dir_all(&src_dir);
        let _ = std::fs::remove_dir_all(&dst_dir);
    }

    #[test]
    fn studio_http_endpoints_serve_gui_state_renders_and_glb() {
        use std::io::{Read, Write};
        use std::net::{TcpListener, TcpStream};
        use std::thread;
        use std::time::Duration;

        let dir = temp_dir("http");
        init_project(&dir, "http_enc", "enclosure").unwrap();

        let probe = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = probe.local_addr().unwrap().port();
        drop(probe);

        let srv_dir = dir.clone();
        thread::spawn(move || {
            let _ = start_studio_server(srv_dir, "127.0.0.1", port, false);
        });

        let mut connected = false;
        for _ in 0..30 {
            if TcpStream::connect(("127.0.0.1", port)).is_ok() {
                connected = true;
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        assert!(connected, "studio server did not bind in time");

        let http_get = |path: &str| -> Vec<u8> {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            let req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
            s.write_all(req.as_bytes()).unwrap();
            let mut buf = Vec::new();
            s.read_to_end(&mut buf).unwrap();
            buf
        };

        let html = String::from_utf8_lossy(&http_get("/")).into_owned();
        assert!(html.starts_with("HTTP/1.1 200 OK"), "bad / response");
        assert!(html.contains("FORMA STUDIO") && html.contains("glCanvas"));

        for path in ["/fonts/ibm-plex-arabic.woff2", "/fonts/ibm-plex-arabic-latin.woff2"] {
            let raw = http_get(path);
            let body = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
            assert!(raw.starts_with(b"HTTP/1.1 200 OK"));
            assert!(String::from_utf8_lossy(&raw[..body]).contains("Content-Type: font/woff2"));
            assert!(raw[body..].starts_with(b"wOF2"));
        }

        let state_raw = http_get("/api/state");
        let state_str = String::from_utf8_lossy(&state_raw);
        assert!(state_str.starts_with("HTTP/1.1 200 OK"));
        assert!(state_str.contains("\"housing\"") && state_str.contains("\"lid\""));

        let upd = String::from_utf8_lossy(&http_get("/api/update")).into_owned();
        assert!(upd.starts_with("HTTP/1.1 200 OK"));
        assert!(upd.contains(&format!("\"current\":\"{}\"", update::CURRENT_VERSION)));
        assert!(upd.contains("\"update_available\":false"));

        let lint_str = String::from_utf8_lossy(&http_get("/api/lint")).into_owned();
        assert!(lint_str.starts_with("HTTP/1.1 200 OK") && lint_str.contains("\"ok\":true"));

        let snap_raw = http_get("/api/snapshot?grid=2x2");
        let ssplit = snap_raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
        assert_eq!(&snap_raw[ssplit..ssplit + 4], b"\x89PNG", "expected contact sheet PNG");

        let png_raw = http_get("/api/render?view=quad&size=256");
        let split = png_raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
        assert_eq!(&png_raw[split..split + 4], b"\x89PNG", "expected PNG header");

        let svg_raw = String::from_utf8_lossy(&http_get("/api/blueprint")).into_owned();
        assert!(svg_raw.contains("<svg"), "expected SVG blueprint");

        let glb_raw = http_get("/api/export?format=glb");
        let gsplit = glb_raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
        assert_eq!(&glb_raw[gsplit..gsplit + 4], b"glTF", "expected glTF binary magic");

        let voices_raw = String::from_utf8_lossy(&http_get("/api/tts/voices")).into_owned();
        assert!(voices_raw.contains("ar-SA-HamedNeural") && voices_raw.contains("onyx"));
        assert!(tts::contains_rtl("مضيق هرمز"));
        assert!(!tts::contains_rtl("Forma Studio"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
