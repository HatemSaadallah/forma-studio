//! forma-studio: HyperFrames-style AI 3D modeling agent, project CLI, and live WebGL2 Studio GUI.
//!
//! Commands:
//!   forma-studio init [dir] [--template enclosure|flange|mug|blank] [--name NAME]
//!   forma-studio preview [dir] [--port 4173] [--host 127.0.0.1] [--no-open]
//!   forma-studio check [dir]
//!   forma-studio build [dir] [--out dist]
//!   forma-studio agent [dir] --prompt "..." [--provider openai|anthropic|gemini|openrouter|ollama|demo] [--model MODEL]

mod agent;
mod project;
mod registry;
mod server;
mod timeline;
mod tts;
mod viewport;

use agent::{run_agent_turn, AgentConfig, AgentTurnRequest};
use project::{evaluate_project, init_project};
use server::{build_project_artifacts, build_shorts_pack, start_studio_server};
use std::path::PathBuf;
use std::process;

fn print_help() {
    println!(
        "forma-studio 0.4.2 — HyperFrames-style AI 3D modeling studio & autonomous agent built in Rust on Forma\n\
         \n\
         USAGE:\n\
           forma-studio init [dir] [--template short|enclosure|flange|mug|blank] [--name NAME]\n\
           forma-studio preview [dir] [--port 4173] [--host 127.0.0.1] [--no-open]\n\
           forma-studio check [dir]\n\
           forma-studio build [dir] [--out dist]\n\
           forma-studio shorts [dir] [--out shorts] [--param NAME] [--frames 48] [--fps 24] [--size 768] [--hook \"...\"]\n\
           forma-studio tts [dir] [--text \"...\"] [--from-timeline] [--provider edge|openai|elevenlabs] [--voice NAME] [--rate +0%] [--out assets/voiceover.mp3]\n\
           forma-studio agent [dir] --prompt \"...\" [--provider ...] [--model ...] [--no-visual]\n\
           forma-studio [dir]   (shortcut: scaffolds starter workspace if empty and launches Studio GUI)\n\
         \n\
         ENVIRONMENT VARIABLES (optional; can also be configured in Studio Settings):\n\
           OPENAI_API_KEY | ANTHROPIC_API_KEY | GEMINI_API_KEY | OPENROUTER_API_KEY"
    );
}

fn ensure_project_exists(dir: &PathBuf) -> Result<(), String> {
    if !dir.join("forma.json").is_file() && !dir.join("assembly.forma").is_file() {
        let name = dir
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty() && *s != ".")
            .unwrap_or("forma-enclosure");
        println!(
            "No forma.json found in {} — scaffolding starter 'enclosure' project...",
            dir.display()
        );
        init_project(dir, name, "enclosure")?;
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if matches!(
        args.first().map(|s| s.as_str()),
        Some("-h" | "--help" | "help")
    ) {
        print_help();
        return;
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
            if let Err(e) = ensure_project_exists(&dir) {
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
                    arg if !arg.starts_with('-') && !dir_set => {
                        dir = PathBuf::from(arg);
                        dir_set = true;
                        i += 1;
                    }
                    _ => i += 1,
                }
            }
            // If current directory already has forma.json and user didn't pass a dir, use "."
            if !dir_set && PathBuf::from("forma.json").is_file() {
                dir = PathBuf::from(".");
            }
            if let Err(e) = ensure_project_exists(&dir) {
                eprintln!("ERR: {e}");
                process::exit(1);
            }
            let canon = dir.canonicalize().unwrap_or(dir);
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
    use crate::project::{bundle_project, evaluate_project, init_project, load_manifest, restore_checkpoint, save_checkpoint};
    use crate::registry::REGISTRY;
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

        // Mutate width parameter
        let mut m = load_manifest(&dir).unwrap();
        m.params.get_mut("width").unwrap().value = 140.0;
        project::save_manifest(&dir, &m).unwrap();
        assert_eq!(load_manifest(&dir).unwrap().params["width"].value, 140.0);

        // Rollback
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
    fn studio_http_endpoints_serve_gui_state_renders_and_glb() {
        use std::io::{Read, Write};
        use std::net::{TcpListener, TcpStream};
        use std::thread;
        use std::time::Duration;

        let dir = temp_dir("http");
        init_project(&dir, "http_enc", "enclosure").unwrap();

        // Pick a free ephemeral port
        let probe = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = probe.local_addr().unwrap().port();
        drop(probe);

        let srv_dir = dir.clone();
        thread::spawn(move || {
            let _ = start_studio_server(srv_dir, "127.0.0.1", port, false);
        });

        // Wait briefly for listener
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

        let state_raw = http_get("/api/state");
        let state_str = String::from_utf8_lossy(&state_raw);
        assert!(state_str.starts_with("HTTP/1.1 200 OK"));
        assert!(state_str.contains("\"housing\"") && state_str.contains("\"lid\""));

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
