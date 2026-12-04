//! Pure-Rust multi-threaded HTTP/1.1 + SSE server & live file watcher for Forma Studio.

use crate::agent::{
    merge_all_scene_parts, run_agent_turn, visible_part_names, AgentConfig, AgentEvent,
    AgentTurnRequest,
};
use crate::project::{
    evaluate_project, list_checkpoints, list_project_files, load_manifest, now_unix,
    project_fingerprint, restore_checkpoint, safe_project_path, save_checkpoint, save_manifest,
    EvalBundleResult,
};
use crate::registry::{get_registry_item, search_registry};
use crate::director::{reframe_tagged_shots, solve_toric_shot, ShotRequest};
use crate::lint::lint_project;
use crate::snapshot::{render_contact_sheet_png, SnapshotOptions};
use crate::timeline::{load_timeline, resolve_timeline_cues, save_timeline, TimelineDoc};
use crate::tts::{generate_tts, TtsRequest, VOICE_PRESETS};
use crate::viewport::serialize_project_viewport;
use forma_core::export::{export_mesh_bytes_with_unit, write_scene_glb_bytes_with_unit};
use forma_core::render::{
    render_blueprint_svg_string, render_quad_png_bytes, render_view_png_bytes,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

const STUDIO_HTML: &str = include_str!("studio.html");
const MAX_BODY_BYTES: usize = 8 * 1024 * 1024;

pub struct StudioState {
    pub root: PathBuf,
    pub last_eval: Mutex<Result<EvalBundleResult, String>>,
    pub sse_clients: Mutex<Vec<mpsc::Sender<(String, String)>>>,
    pub run_counter: AtomicU64,
}

impl StudioState {
    pub fn new(root: PathBuf) -> Arc<Self> {
        let initial = evaluate_project(&root, true, None);
        Arc::new(Self {
            root,
            last_eval: Mutex::new(initial),
            sse_clients: Mutex::new(Vec::new()),
            run_counter: AtomicU64::new(1),
        })
    }

    pub fn reeval_and_broadcast(&self, overrides: Option<&BTreeMap<String, f64>>) {
        let res = evaluate_project(&self.root, true, overrides);
        {
            let mut guard = self.last_eval.lock().unwrap();
            *guard = res;
        }
        self.broadcast("scene_updated", &json!({ "ts": now_unix() }).to_string());
    }

    pub fn broadcast(&self, event: &str, data: &str) {
        let mut clients = self.sse_clients.lock().unwrap();
        clients.retain(|tx| tx.send((event.to_string(), data.to_string())).is_ok());
    }

    pub fn build_state_json(&self) -> Value {
        let manifest = load_manifest(&self.root).unwrap_or_default();
        let files = list_project_files(&self.root).unwrap_or_default();
        let checkpoints = list_checkpoints(&self.root).unwrap_or_default();
        let timeline = load_timeline(&self.root);
        let default_cfg = AgentConfig::default();

        let eval_guard = self.last_eval.lock().unwrap();
        match &*eval_guard {
            Ok(ev) => {
                let viewport = serialize_project_viewport(&self.root, &ev.scene, &manifest);
                json!({
                    "ok": ev.observation.ok,
                    "eval_error": null,
                    "elapsed_ms": ev.observation.elapsed_ms,
                    "observation_text": ev.observation.text,
                    "bundled_code": ev.bundled_code,
                    "warnings": ev.observation.warnings,
                    "manifest": manifest,
                    "timeline": timeline,
                    "files": files,
                    "checkpoints": checkpoints,
                    "viewport": viewport,
                    "default_agent": {
                        "provider": default_cfg.provider,
                        "model": default_cfg.model,
                        "base_url": default_cfg.base_url,
                        "has_env_key": !default_cfg.resolved_api_key().is_empty()
                    }
                })
            }
            Err(err) => json!({
                "ok": false,
                "eval_error": err,
                "elapsed_ms": 0.0,
                "observation_text": format!("ERR: {err}"),
                "warnings": [err],
                "manifest": manifest,
                "timeline": timeline,
                "files": files,
                "checkpoints": checkpoints,
                "viewport": { "unit": manifest.unit, "bbox_min": [-1,-1,0], "bbox_max": [1,1,1], "parts": [] },
                "default_agent": {
                    "provider": default_cfg.provider,
                    "model": default_cfg.model,
                    "base_url": default_cfg.base_url,
                    "has_env_key": !default_cfg.resolved_api_key().is_empty()
                }
            }),
        }
    }
}

pub fn start_studio_server(root: PathBuf, host: &str, port: u16, open_browser: bool) -> Result<(), String> {
    let addr = format!("{host}:{port}");
    let listener = TcpListener::bind(&addr).map_err(|e| format!("failed to bind {addr}: {e}"))?;
    let state = StudioState::new(root.clone());

    // Start lightweight background file watcher for instant hot-reload (including external agents!)
    {
        let st = Arc::clone(&state);
        thread::spawn(move || {
            let mut last_fp = project_fingerprint(&st.root);
            loop {
                thread::sleep(Duration::from_millis(350));
                let fp = project_fingerprint(&st.root);
                if fp != last_fp {
                    last_fp = fp;
                    st.reeval_and_broadcast(None);
                }
            }
        });
    }

    let url = format!("http://{addr}");
    println!("Forma Studio running at {url}");
    println!("Workspace: {}", root.display());
    println!("Hot-reload active — edit files in Studio or with any external AI agent.");

    if open_browser {
        open_url_in_browser(&url);
    }

    for stream in listener.incoming().flatten() {
        let st = Arc::clone(&state);
        thread::spawn(move || {
            handle_connection(stream, st);
        });
    }
    Ok(())
}

fn open_url_in_browser(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

struct HttpRequest {
    method: String,
    path: String,
    query: HashMap<String, String>,
    body: Vec<u8>,
}

fn parse_http_request(stream: &TcpStream) -> Result<HttpRequest, String> {
    let mut reader = BufReader::new(stream);
    let mut req_line = String::new();
    if reader.read_line(&mut req_line).map_err(|e| e.to_string())? == 0 {
        return Err("empty request".into());
    }
    let parts: Vec<&str> = req_line.split_whitespace().collect();
    if parts.len() < 2 {
        return Err("malformed request line".into());
    }
    let method = parts[0].to_string();
    let raw_target = parts[1];
    let (path_raw, query_raw) = match raw_target.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (raw_target, None),
    };
    let path = url_decode(path_raw);
    let mut query = HashMap::new();
    if let Some(q) = query_raw {
        for pair in q.split('&') {
            if pair.is_empty() {
                continue;
            }
            if let Some((k, v)) = pair.split_once('=') {
                query.insert(url_decode(k), url_decode(v));
            } else {
                query.insert(url_decode(pair), String::new());
            }
        }
    }

    let mut content_length: usize = 0;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).map_err(|e| e.to_string())?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                content_length = v.trim().parse().unwrap_or(0);
            }
        }
    }
    if content_length > MAX_BODY_BYTES {
        return Err("request body too large".into());
    }
    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body).map_err(|e| e.to_string())?;
    }

    Ok(HttpRequest {
        method,
        path,
        query,
        body,
    })
}

fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                    out.push((h << 4) | l);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn write_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
    extra_headers: &[(&str, &str)],
) {
    let mut hdr = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-store\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Connection: close\r\n",
        body.len()
    );
    for (k, v) in extra_headers {
        hdr.push_str(&format!("{k}: {v}\r\n"));
    }
    hdr.push_str("\r\n");
    let _ = stream.write_all(hdr.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn write_json(stream: &mut TcpStream, status: &str, val: &Value) {
    let body = serde_json::to_vec(val).unwrap_or_else(|_| b"{}".to_vec());
    write_response(stream, status, "application/json; charset=utf-8", &body, &[]);
}

fn handle_connection(mut stream: TcpStream, state: Arc<StudioState>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let req = match parse_http_request(&stream) {
        Ok(r) => r,
        Err(_) => return,
    };

    if req.method == "OPTIONS" {
        write_response(
            &mut stream,
            "204 No Content",
            "text/plain",
            b"",
            &[
                ("Access-Control-Allow-Methods", "GET, POST, OPTIONS"),
                ("Access-Control-Allow-Headers", "Content-Type"),
            ],
        );
        return;
    }

    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/") | ("GET", "/index.html") => {
            write_response(
                &mut stream,
                "200 OK",
                "text/html; charset=utf-8",
                STUDIO_HTML.as_bytes(),
                &[],
            );
        }
        ("GET", "/fonts/ibm-plex-arabic.woff2") => write_response(
            &mut stream,
            "200 OK",
            "font/woff2",
            include_bytes!("fonts/ibm-plex-sans-arabic-bold.woff2"),
            &[],
        ),
        ("GET", "/fonts/ibm-plex-arabic-latin.woff2") => write_response(
            &mut stream,
            "200 OK",
            "font/woff2",
            include_bytes!("fonts/ibm-plex-sans-arabic-bold-latin.woff2"),
            &[],
        ),
        ("GET", "/fonts/ibm-plex-arabic-license.txt") => write_response(
            &mut stream,
            "200 OK",
            "text/plain; charset=utf-8",
            include_bytes!("fonts/OFL-IBM-Plex-Sans-Arabic.txt"),
            &[],
        ),
        ("GET", "/api/events") => {
            handle_sse(stream, state);
        }
        ("GET", "/api/update") => {
            write_json(&mut stream, "200 OK", &crate::update::status_json());
        }
        ("GET", "/api/state") => {
            let payload = state.build_state_json();
            write_json(&mut stream, "200 OK", &payload);
        }
        ("GET", "/api/timeline") => {
            let doc = load_timeline(&state.root);
            write_json(&mut stream, "200 OK", &serde_json::to_value(doc).unwrap_or_else(|_| json!({})));
        }
        ("POST", "/api/timeline") => {
            match serde_json::from_slice::<TimelineDoc>(&req.body) {
                Ok(doc) => match save_timeline(&state.root, &doc) {
                    Ok(()) => {
                        state.broadcast("scene_updated", &json!({ "ts": now_unix() }).to_string());
                        write_json(&mut stream, "200 OK", &json!({ "ok": true, "timeline": doc }));
                    }
                    Err(e) => write_json(&mut stream, "500 Internal Server Error", &json!({ "error": e })),
                },
                Err(e) => write_json(&mut stream, "400 Bad Request", &json!({ "error": e.to_string() })),
            }
        }
        ("GET", "/api/lint") => match lint_project(&state.root) {
            Ok(rep) => write_json(&mut stream, "200 OK", &json!(rep)),
            Err(e) => write_json(&mut stream, "422 Unprocessable Entity", &json!({ "error": e })),
        },
        ("GET", "/api/snapshot") => {
            let mut opts = SnapshotOptions::default();
            if let Some(g) = req.query.get("grid") {
                if let Some((c, r)) = g.split_once('x') {
                    opts.cols = c.parse().unwrap_or(4);
                    opts.rows = r.parse().unwrap_or(3);
                }
            }
            if let Some(sz) = req.query.get("safe_zones") {
                opts.safe_zones = sz != "0" && sz != "false";
            }
            match render_contact_sheet_png(&state.root, &opts) {
                Ok((png, _)) => write_response(&mut stream, "200 OK", "image/png", &png, &[]),
                Err(e) => write_json(&mut stream, "422 Unprocessable Entity", &json!({ "error": e })),
            }
        }
        ("POST", "/api/director/shot") => {
            match serde_json::from_slice::<ShotRequest>(&req.body) {
                Ok(shot_req) => {
                    let manifest = load_manifest(&state.root).unwrap_or_default();
                    let ev_res = evaluate_project(&state.root, false, None);
                    match ev_res {
                        Ok(ev) => {
                            let vp = serialize_project_viewport(&state.root, &ev.scene, &manifest);
                            let mut tl = load_timeline(&state.root);
                            match solve_toric_shot(&vp, &tl, &shot_req) {
                                Ok(shot) => {
                                    if let Some(pos) = tl.shots.iter().position(|s| s.id == shot.id) {
                                        tl.shots[pos] = shot.clone();
                                    } else {
                                        tl.shots.push(shot.clone());
                                    }
                                    tl.shots.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap_or(std::cmp::Ordering::Equal));
                                    let _ = save_timeline(&state.root, &tl);
                                    state.broadcast("scene_updated", &json!({ "ts": now_unix() }).to_string());
                                    write_json(&mut stream, "200 OK", &json!({ "ok": true, "shot": shot, "timeline": tl }));
                                }
                                Err(e) => write_json(&mut stream, "422 Unprocessable Entity", &json!({ "error": e })),
                            }
                        }
                        Err(e) => write_json(&mut stream, "422 Unprocessable Entity", &json!({ "error": e })),
                    }
                }
                Err(e) => write_json(&mut stream, "400 Bad Request", &json!({ "error": e.to_string() })),
            }
        }
        ("POST", "/api/director/reframe") => {
            let manifest = load_manifest(&state.root).unwrap_or_default();
            match evaluate_project(&state.root, false, None) {
                Ok(ev) => {
                    let vp = serialize_project_viewport(&state.root, &ev.scene, &manifest);
                    let mut tl = load_timeline(&state.root);
                    let reframed = reframe_tagged_shots(&vp, &mut tl);
                    let cues = resolve_timeline_cues(&mut tl);
                    let _ = save_timeline(&state.root, &tl);
                    state.broadcast("scene_updated", &json!({ "ts": now_unix() }).to_string());
                    write_json(&mut stream, "200 OK", &json!({ "ok": true, "reframed": reframed, "cues": cues, "timeline": tl }));
                }
                Err(e) => write_json(&mut stream, "422 Unprocessable Entity", &json!({ "error": e })),
            }
        }
        ("POST", "/api/cues/sync") => {
            let mut tl = load_timeline(&state.root);
            let rep = resolve_timeline_cues(&mut tl);
            let _ = save_timeline(&state.root, &tl);
            state.broadcast("scene_updated", &json!({ "ts": now_unix() }).to_string());
            write_json(&mut stream, "200 OK", &json!({ "ok": true, "report": rep, "timeline": tl }));
        }
        ("GET", "/api/tts/voices") => {
            write_json(&mut stream, "200 OK", &json!({ "voices": VOICE_PRESETS }));
        }
        ("POST", "/api/tts") => {
            match serde_json::from_slice::<TtsRequest>(&req.body) {
                Ok(tts_req) => match generate_tts(&state.root, &tts_req) {
                    Ok(res) => {
                        state.broadcast("scene_updated", &json!({ "ts": now_unix() }).to_string());
                        write_json(&mut stream, "200 OK", &json!({ "ok": true, "result": res }));
                    }
                    Err(e) => write_json(&mut stream, "422 Unprocessable Entity", &json!({ "error": e })),
                },
                Err(e) => write_json(&mut stream, "400 Bad Request", &json!({ "error": e.to_string() })),
            }
        }
        ("GET", "/api/file") => {
            let Some(rel) = req.query.get("path") else {
                write_json(&mut stream, "400 Bad Request", &json!({ "error": "missing path" }));
                return;
            };
            match safe_project_path(&state.root, rel)
                .and_then(|p| fs::read_to_string(&p).map_err(|e| e.to_string()))
            {
                Ok(content) => write_json(
                    &mut stream,
                    "200 OK",
                    &json!({ "path": rel, "content": content }),
                ),
                Err(e) => write_json(&mut stream, "404 Not Found", &json!({ "error": e })),
            }
        }
        ("GET", "/api/asset") => {
            let Some(rel) = req.query.get("path") else {
                write_json(&mut stream, "400 Bad Request", &json!({ "error": "missing path" }));
                return;
            };
            match safe_project_path(&state.root, rel)
                .and_then(|p| fs::read(&p).map_err(|e| e.to_string()))
            {
                Ok(bytes) => {
                    let ext = Path::new(rel)
                        .extension()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_lowercase();
                    let mime = match ext.as_str() {
                        "mp3" => "audio/mpeg",
                        "wav" => "audio/wav",
                        "ogg" => "audio/ogg",
                        "m4a" => "audio/mp4",
                        "png" => "image/png",
                        "jpg" | "jpeg" => "image/jpeg",
                        "svg" => "image/svg+xml",
                        "mp4" => "video/mp4",
                        "webm" => "video/webm",
                        "glb" | "vrm" => "model/gltf-binary",
                        _ => "application/octet-stream",
                    };
                    write_response(&mut stream, "200 OK", mime, &bytes, &[]);
                }
                Err(e) => write_json(&mut stream, "404 Not Found", &json!({ "error": e })),
            }
        }
        ("POST", "/api/file") => {
            let body: Value = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    write_json(&mut stream, "400 Bad Request", &json!({ "error": e.to_string() }));
                    return;
                }
            };
            let Some(rel) = body.get("path").and_then(|v| v.as_str()) else {
                write_json(&mut stream, "400 Bad Request", &json!({ "error": "missing path" }));
                return;
            };
            let Some(content) = body.get("content").and_then(|v| v.as_str()) else {
                write_json(&mut stream, "400 Bad Request", &json!({ "error": "missing content" }));
                return;
            };
            match safe_project_path(&state.root, rel).and_then(|p| {
                if let Some(parent) = p.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                fs::write(&p, content).map_err(|e| e.to_string())
            }) {
                Ok(()) => {
                    state.reeval_and_broadcast(None);
                    let payload = state.build_state_json();
                    write_json(&mut stream, "200 OK", &payload);
                }
                Err(e) => write_json(&mut stream, "400 Bad Request", &json!({ "error": e })),
            }
        }
        ("POST", "/api/params") => {
            let body: Value = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    write_json(&mut stream, "400 Bad Request", &json!({ "error": e.to_string() }));
                    return;
                }
            };
            let commit = body
                .get("commit")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let mut overrides = BTreeMap::new();
            if let Some(obj) = body.get("params").and_then(|v| v.as_object()) {
                for (k, v) in obj {
                    if let Some(f) = v.as_f64() {
                        overrides.insert(k.clone(), f);
                    }
                }
            }
            if commit {
                if let Ok(mut manifest) = load_manifest(&state.root) {
                    for (k, v) in &overrides {
                        if let Some(def) = manifest.params.get_mut(k) {
                            def.value = *v;
                        }
                    }
                    let _ = save_manifest(&state.root, &manifest);
                }
                state.reeval_and_broadcast(None);
            } else {
                let res = evaluate_project(&state.root, true, Some(&overrides));
                {
                    let mut guard = state.last_eval.lock().unwrap();
                    *guard = res;
                }
            }
            let payload = state.build_state_json();
            write_json(&mut stream, "200 OK", &payload);
        }
        ("POST", "/api/checkpoint") => {
            let body: Value = serde_json::from_slice(&req.body).unwrap_or_else(|_| json!({}));
            let label = body
                .get("label")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("Manual checkpoint");
            let eval_res = evaluate_project(&state.root, true, None).ok();
            match save_checkpoint(&state.root, label, "user", eval_res.as_ref()) {
                Ok(meta) => {
                    state.broadcast("scene_updated", &json!({ "ts": now_unix() }).to_string());
                    write_json(&mut stream, "200 OK", &json!({ "checkpoint": meta }));
                }
                Err(e) => write_json(&mut stream, "500 Internal Server Error", &json!({ "error": e })),
            }
        }
        ("POST", "/api/rollback") => {
            let body: Value = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    write_json(&mut stream, "400 Bad Request", &json!({ "error": e.to_string() }));
                    return;
                }
            };
            let Some(id) = body.get("id").and_then(|v| v.as_str()) else {
                write_json(&mut stream, "400 Bad Request", &json!({ "error": "missing id" }));
                return;
            };
            match restore_checkpoint(&state.root, id) {
                Ok(_) => {
                    state.reeval_and_broadcast(None);
                    let payload = state.build_state_json();
                    write_json(&mut stream, "200 OK", &payload);
                }
                Err(e) => write_json(&mut stream, "404 Not Found", &json!({ "error": e })),
            }
        }
        ("GET", "/api/render") => {
            let view = req
                .query
                .get("view")
                .map(|s| s.as_str())
                .unwrap_or("quad");
            let size: usize = req
                .query
                .get("size")
                .and_then(|s| s.parse().ok())
                .unwrap_or(640)
                .clamp(256, 1280);
            let part = req.query.get("part").filter(|s| !s.is_empty()).map(|s| s.as_str());

            let eval_guard = state.last_eval.lock().unwrap();
            let png_res = match &*eval_guard {
                Ok(ev) => {
                    let mesh_res = if let Some(p) = part {
                        ev.scene.merged_mesh(Some(p)).map_err(|e| e.to_string())
                    } else {
                        merge_all_scene_parts(&ev.scene)
                    };
                    mesh_res.and_then(|m| {
                        if view == "quad" {
                            render_quad_png_bytes(&m, size)
                        } else {
                            render_view_png_bytes(&m, size, view)
                        }
                    })
                }
                Err(e) => Err(e.clone()),
            };
            match png_res {
                Ok(bytes) => write_response(&mut stream, "200 OK", "image/png", &bytes, &[]),
                Err(e) => write_json(&mut stream, "422 Unprocessable Entity", &json!({ "error": e })),
            }
        }
        ("GET", "/api/blueprint") => {
            let part = req.query.get("part").filter(|s| !s.is_empty()).map(|s| s.as_str());
            let eval_guard = state.last_eval.lock().unwrap();
            let svg_res = match &*eval_guard {
                Ok(ev) => {
                    let title = part.unwrap_or("ASSEMBLY");
                    let mesh_res = if let Some(p) = part {
                        ev.scene.merged_mesh(Some(p)).map_err(|e| e.to_string())
                    } else {
                        merge_all_scene_parts(&ev.scene)
                    };
                    mesh_res.and_then(|m| render_blueprint_svg_string(&m, title))
                }
                Err(e) => Err(e.clone()),
            };
            match svg_res {
                Ok(svg) => write_response(
                    &mut stream,
                    "200 OK",
                    "image/svg+xml; charset=utf-8",
                    svg.as_bytes(),
                    &[],
                ),
                Err(e) => write_json(&mut stream, "422 Unprocessable Entity", &json!({ "error": e })),
            }
        }
        ("GET", "/api/export") => {
            let fmt = req
                .query
                .get("format")
                .map(|s| s.to_lowercase())
                .unwrap_or_else(|| "glb".into());
            let part = req.query.get("part").filter(|s| !s.is_empty()).map(|s| s.as_str());
            let manifest = load_manifest(&state.root).unwrap_or_default();
            let filename = format!("{}.{fmt}", manifest.name.replace(' ', "_"));

            let eval_guard = state.last_eval.lock().unwrap();
            let res: Result<(Vec<u8>, &str), String> = match &*eval_guard {
                Ok(ev) => match fmt.as_str() {
                    "glb" if part.is_none() => {
                        let names = visible_part_names(&ev.scene);
                        let mut arcs = Vec::new();
                        for n in &names {
                            if let Ok(a) = ev.scene.get_part(n) {
                                arcs.push((n.as_str(), a, [0.0, 0.0, 0.0]));
                            }
                        }
                        write_scene_glb_bytes_with_unit(&arcs, true, ev.scene.unit)
                            .map(|b| (b, "model/gltf-binary"))
                    }
                    "glb" | "step" | "stp" | "3mf" | "stl" | "obj" => {
                        let mesh = if let Some(p) = part {
                            ev.scene.merged_mesh(Some(p)).map_err(|e| e.to_string())
                        } else {
                            merge_all_scene_parts(&ev.scene)
                        };
                        mesh.and_then(|m| export_mesh_bytes_with_unit(&m, &fmt, ev.scene.unit))
                            .map(|b| (b, "application/octet-stream"))
                    }
                    "svg" => {
                        let mesh = if let Some(p) = part {
                            ev.scene.merged_mesh(Some(p)).map_err(|e| e.to_string())
                        } else {
                            merge_all_scene_parts(&ev.scene)
                        };
                        mesh.and_then(|m| render_blueprint_svg_string(&m, &manifest.name))
                            .map(|s| (s.into_bytes(), "image/svg+xml"))
                    }
                    "png" => {
                        let mesh = if let Some(p) = part {
                            ev.scene.merged_mesh(Some(p)).map_err(|e| e.to_string())
                        } else {
                            merge_all_scene_parts(&ev.scene)
                        };
                        mesh.and_then(|m| render_quad_png_bytes(&m, 1024))
                            .map(|b| (b, "image/png"))
                    }
                    other => Err(format!("unsupported export format '{other}'")),
                },
                Err(e) => Err(e.clone()),
            };
            match res {
                Ok((bytes, mime)) => {
                    let disp = format!("attachment; filename=\"{filename}\"");
                    write_response(
                        &mut stream,
                        "200 OK",
                        mime,
                        &bytes,
                        &[("Content-Disposition", &disp)],
                    );
                }
                Err(e) => write_json(&mut stream, "422 Unprocessable Entity", &json!({ "error": e })),
            }
        }
        ("GET", "/api/registry") => {
            let q = req.query.get("q").map(|s| s.as_str()).unwrap_or("");
            let items = search_registry(q);
            write_json(&mut stream, "200 OK", &json!({ "items": items }));
        }
        ("POST", "/api/registry/insert") => {
            let body: Value = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    write_json(&mut stream, "400 Bad Request", &json!({ "error": e.to_string() }));
                    return;
                }
            };
            let Some(id) = body.get("id").and_then(|v| v.as_str()) else {
                write_json(&mut stream, "400 Bad Request", &json!({ "error": "missing id" }));
                return;
            };
            let replace = body
                .get("replace")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let Some(item) = get_registry_item(id) else {
                write_json(&mut stream, "404 Not Found", &json!({ "error": format!("unknown registry id '{id}'") }));
                return;
            };
            let eval_before = evaluate_project(&state.root, true, None).ok();
            let _ = save_checkpoint(
                &state.root,
                &format!("Before insert {}", item.id),
                "user",
                eval_before.as_ref(),
            );
            let rel = format!("parts/{}.forma", item.id);
            let write_res = safe_project_path(&state.root, &rel).and_then(|p| {
                if let Some(parent) = p.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                fs::write(&p, item.code).map_err(|e| e.to_string())
            });
            if let Err(e) = write_res {
                write_json(&mut stream, "500 Internal Server Error", &json!({ "error": e }));
                return;
            }
            let asm_path = state.root.join("assembly.forma");
            let inc = format!("@include \"{rel}\"");
            let mut asm = if replace {
                format!("{inc}\n")
            } else {
                let existing = fs::read_to_string(&asm_path).unwrap_or_default();
                if existing.contains(&inc) {
                    existing
                } else {
                    format!("{inc}\n{existing}")
                }
            };
            if !asm.ends_with('\n') {
                asm.push('\n');
            }
            let _ = fs::write(&asm_path, asm);
            state.reeval_and_broadcast(None);
            let eval_after = evaluate_project(&state.root, true, None).ok();
            let _ = save_checkpoint(
                &state.root,
                &format!("Inserted {}", item.name),
                "user",
                eval_after.as_ref(),
            );
            let payload = state.build_state_json();
            write_json(&mut stream, "200 OK", &payload);
        }
        ("POST", "/api/agent/run") => {
            let agent_req: AgentTurnRequest = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    write_json(&mut stream, "400 Bad Request", &json!({ "error": e.to_string() }));
                    return;
                }
            };
            let n = state.run_counter.fetch_add(1, Ordering::SeqCst);
            let run_id = format!("run_{n}");
            let st = Arc::clone(&state);
            let rid = run_id.clone();

            thread::spawn(move || {
                let _res = run_agent_turn(&st.root, &rid, &agent_req, |ev: AgentEvent| {
                    if ev.kind == "scene_changed" {
                        st.reeval_and_broadcast(None);
                    }
                    if let Ok(s) = serde_json::to_string(&ev) {
                        st.broadcast("agent_event", &s);
                    }
                });
                st.reeval_and_broadcast(None);
            });

            write_json(&mut stream, "202 Accepted", &json!({ "run_id": run_id }));
        }
        _ => {
            write_json(
                &mut stream,
                "404 Not Found",
                &json!({ "error": format!("not found: {} {}", req.method, req.path) }),
            );
        }
    }
}

fn handle_sse(mut stream: TcpStream, state: Arc<StudioState>) {
    let _ = stream.set_read_timeout(None);
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let hdr = "HTTP/1.1 200 OK\r\n\
               Content-Type: text/event-stream\r\n\
               Cache-Control: no-cache\r\n\
               Connection: keep-alive\r\n\
               Access-Control-Allow-Origin: *\r\n\r\n\
               event: connected\ndata: {}\n\n";
    if stream.write_all(hdr.as_bytes()).is_err() || stream.flush().is_err() {
        return;
    }

    let (tx, rx) = mpsc::channel::<(String, String)>();
    {
        state.sse_clients.lock().unwrap().push(tx);
    }

    loop {
        match rx.recv_timeout(Duration::from_secs(15)) {
            Ok((ev, data)) => {
                let msg = format!("event: {ev}\ndata: {data}\n\n");
                if stream.write_all(msg.as_bytes()).is_err() || stream.flush().is_err() {
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if stream.write_all(b": keepalive\n\n").is_err() || stream.flush().is_err() {
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}

/// Export all manifest-configured build artifacts into `out_dir` (`forma-studio build`).
pub fn build_project_artifacts(root: &Path, out_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let manifest = load_manifest(root)?;
    let ev = evaluate_project(root, true, None)?;
    if !ev.observation.ok {
        return Err(format!(
            "build refused: project failed strict manifold check:\n{}",
            ev.observation.text
        ));
    }
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let stem = manifest.name.replace(' ', "_");
    let combined = merge_all_scene_parts(&ev.scene)?;
    let mut written = Vec::new();

    for fmt in &manifest.exports {
        let f = fmt.to_lowercase();
        let path = out_dir.join(format!("{stem}.{f}"));
        match f.as_str() {
            "glb" => {
                let names = visible_part_names(&ev.scene);
                let mut arcs = Vec::new();
                for n in &names {
                    if let Ok(a) = ev.scene.get_part(n) {
                        arcs.push((n.as_str(), a, [0.0, 0.0, 0.0]));
                    }
                }
                let bytes = write_scene_glb_bytes_with_unit(&arcs, true, ev.scene.unit)?;
                fs::write(&path, bytes).map_err(|e| e.to_string())?;
                written.push(path);
            }
            "step" | "stp" | "3mf" | "stl" | "obj" => {
                let bytes = export_mesh_bytes_with_unit(&combined, &f, ev.scene.unit)?;
                fs::write(&path, bytes).map_err(|e| e.to_string())?;
                written.push(path);
            }
            "svg" => {
                let svg = render_blueprint_svg_string(&combined, &manifest.name)?;
                fs::write(&path, svg).map_err(|e| e.to_string())?;
                written.push(path);
            }
            "png" => {
                let png = render_quad_png_bytes(&combined, 1024)?;
                fs::write(&path, png).map_err(|e| e.to_string())?;
                written.push(path);
            }
            _ => {}
        }
    }
    Ok(written)
}

/// Deterministic YouTube Shorts asset & frame-sequence generator (`forma-studio shorts`).
/// Sweeps a chosen parameter across `frames` frames, renders crisp studio PNG frames + hero angles +
/// SVG blueprint + a HyperFrames/FFmpeg-ready `storyboard.json`, and compiles a 9:16 MP4 if `ffmpeg` is on PATH.
pub fn build_shorts_pack(
    root: &Path,
    out_dir: &Path,
    param_opt: Option<&str>,
    frames: usize,
    fps: u32,
    size: usize,
    hook: Option<&str>,
) -> Result<(Vec<PathBuf>, Option<PathBuf>), String> {
    let manifest = load_manifest(root)?;
    let frames_dir = out_dir.join("frames");
    fs::create_dir_all(&frames_dir).map_err(|e| e.to_string())?;

    let sweep_key: Option<String> = param_opt
        .map(|s| s.to_string())
        .or_else(|| manifest.params.keys().next().cloned());

    let mut written = Vec::new();
    let frame_count = frames.clamp(4, 240);
    let views = ["iso", "front", "right", "top", "quad"];

    // 1. Render deterministic angle key-frames for snappy HyperFrames/Shorts jump-cuts
    let base_ev = evaluate_project(root, true, None)?;
    let base_mesh = merge_all_scene_parts(&base_ev.scene)?;
    for v in views {
        let png = if v == "quad" {
            render_quad_png_bytes(&base_mesh, size)?
        } else {
            render_view_png_bytes(&base_mesh, size, v)?
        };
        let p = out_dir.join(format!("shot_{v}.png"));
        fs::write(&p, png).map_err(|e| e.to_string())?;
        written.push(p);
    }
    let bp_path = out_dir.join("shot_blueprint.svg");
    fs::write(&bp_path, render_blueprint_svg_string(&base_mesh, &manifest.name)?)
        .map_err(|e| e.to_string())?;
    written.push(bp_path);

    // 2. Render deterministic ping-pong parametric morph sequence
    let mut param_trace = Vec::new();
    for i in 0..frame_count {
        let t = i as f64 / (frame_count.saturating_sub(1).max(1)) as f64;
        // Smooth ease-in-out ping-pong (0 -> 1 -> 0) for seamless looping YouTube Shorts!
        let wave = 0.5 - 0.5 * (t * std::f64::consts::TAU).cos();
        let mut overrides = BTreeMap::new();
        if let Some(ref key) = sweep_key {
            if let Some(def) = manifest.params.get(key) {
                let val = def.min + (def.max - def.min) * wave;
                overrides.insert(key.clone(), val);
                param_trace.push(json!({ "frame": i, "param": key, "value": (val * 100.0).round() / 100.0 }));
            }
        }
        let ev = evaluate_project(root, true, if overrides.is_empty() { None } else { Some(&overrides) })?;
        let mesh = merge_all_scene_parts(&ev.scene)?;
        let png = render_view_png_bytes(&mesh, size, "iso")?;
        let fp = frames_dir.join(format!("frame_{i:04}.png"));
        fs::write(&fp, png).map_err(|e| e.to_string())?;
        written.push(fp);
    }

    // 3. Emit HyperFrames / FFmpeg storyboard manifest
    let headline = hook.unwrap_or(&manifest.description);
    let storyboard = json!({
        "format": "youtube-shorts-9x16",
        "resolution": [1080, 1920],
        "fps": fps,
        "project": manifest.name,
        "hook": headline,
        "sweep_param": sweep_key,
        "frame_count": frame_count,
        "frames_glob": "frames/frame_%04d.png",
        "key_shots": ["shot_iso.png", "shot_front.png", "shot_right.png", "shot_top.png", "shot_quad.png", "shot_blueprint.svg"],
        "ffmpeg_cmd": format!(
            "ffmpeg -y -framerate {fps} -i frames/frame_%04d.png -vf \"scale=1080:1080:force_original_aspect_ratio=decrease,pad=1080:1920:(ow-iw)/2:(oh-ih)/2:color=#0b1020\" -c:v libx264 -pix_fmt yuv420p short_9x16.mp4"
        ),
        "param_trace": param_trace
    });
    let sb_path = out_dir.join("storyboard.json");
    fs::write(&sb_path, serde_json::to_string_pretty(&storyboard).unwrap())
        .map_err(|e| e.to_string())?;
    written.push(sb_path);

    // 4. Optional auto-compile to 1080x1920 MP4 if ffmpeg is installed locally
    let mp4_path = out_dir.join(format!("{}_short_9x16.mp4", manifest.name.replace(' ', "_")));
    let ff = std::process::Command::new("ffmpeg")
        .current_dir(out_dir)
        .args([
            "-y",
            "-framerate",
            &fps.to_string(),
            "-i",
            "frames/frame_%04d.png",
            "-vf",
            "scale=1080:1080:force_original_aspect_ratio=decrease,pad=1080:1920:(ow-iw)/2:(oh-ih)/2:color=#0b1020",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            mp4_path.file_name().unwrap().to_str().unwrap(),
        ])
        .output();
    let compiled_mp4 = match ff {
        Ok(o) if o.status.success() && mp4_path.is_file() => Some(mp4_path),
        _ => None,
    };

    Ok((written, compiled_mp4))
}
