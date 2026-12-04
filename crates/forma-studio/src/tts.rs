//! Built-in multi-provider Text-to-Speech (TTS) engine for Forma Studio.
//!
//! Supported providers:
//! - `edge`       — Free Microsoft Neural voices (Arabic, English, French, etc.) via `edge-tts` CLI/Python
//! - `openai`     — Pure-Rust HTTPS call to OpenAI `/v1/audio/speech` (`tts-1`, `tts-1-hd`, `gpt-4o-mini-tts`)
//! - `elevenlabs` — Pure-Rust HTTPS call to ElevenLabs `/v1/text-to-speech/{voice_id}` (`eleven_multilingual_v2`)

use crate::project::safe_project_path;
use crate::timeline::{load_timeline, save_timeline, CaptionClip, CaptionWord};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TtsRequest {
    /// "edge" | "openai" | "elevenlabs"
    #[serde(default = "default_tts_provider")]
    pub provider: String,
    /// Spoken text (if empty and `from_timeline` is true, joins `timeline.json` captions)
    #[serde(default)]
    pub text: String,
    /// Voice ID / name (e.g. "ar-SA-HamedNeural", "en-US-AndrewNeural", "onyx", or ElevenLabs voice ID)
    #[serde(default)]
    pub voice: String,
    /// Optional model override (e.g. "tts-1", "eleven_multilingual_v2")
    #[serde(default)]
    pub model: String,
    /// Optional speech rate for Edge TTS (e.g. "+10%", "-5%", "+0%")
    #[serde(default = "default_rate")]
    pub rate: String,
    /// Optional API key (falls back to OPENAI_API_KEY / ELEVENLABS_API_KEY)
    #[serde(default)]
    pub api_key: String,
    /// Relative output path inside project (default "assets/voiceover.mp3")
    #[serde(default = "default_out")]
    pub out_path: String,
    /// When true and `text` is empty, synthesize directly from `timeline.json` captions
    #[serde(default)]
    pub from_timeline: bool,
    /// Automatically attach generated audio path (and RTL flag if Arabic/Hebrew) to `timeline.json`
    #[serde(default = "default_true")]
    pub attach_timeline: bool,
    /// When true and word timestamps are returned (Edge TTS), rebuild `timeline.captions` with exact word-level sync!
    #[serde(default = "default_true")]
    pub sync_captions: bool,
}

fn default_tts_provider() -> String {
    "edge".into()
}
fn default_rate() -> String {
    "+0%".into()
}
fn default_out() -> String {
    "assets/voiceover.mp3".into()
}
fn default_true() -> bool {
    true
}

impl Default for TtsRequest {
    fn default() -> Self {
        Self {
            provider: default_tts_provider(),
            text: String::new(),
            voice: String::new(),
            model: String::new(),
            rate: default_rate(),
            api_key: String::new(),
            out_path: default_out(),
            from_timeline: false,
            attach_timeline: true,
            sync_captions: true,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct TtsResult {
    pub path: String,
    pub bytes: usize,
    pub provider: String,
    pub voice: String,
    pub rtl_detected: bool,
    pub attached_to_timeline: bool,
    pub duration_sec: f64,
    pub word_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct VoicePreset {
    pub provider: &'static str,
    pub id: &'static str,
    pub label: &'static str,
    pub lang: &'static str,
}

pub const VOICE_PRESETS: &[VoicePreset] = &[
    VoicePreset { provider: "edge", id: "ar-JO-TaimNeural", label: "Arabic (Levantine · Jordan Male · Conversational)", lang: "ar" },
    VoicePreset { provider: "edge", id: "ar-SY-LaithNeural", label: "Arabic (Levantine · Syria Male)", lang: "ar" },
    VoicePreset { provider: "edge", id: "ar-LB-RamiNeural", label: "Arabic (Levantine · Lebanon Male)", lang: "ar" },
    VoicePreset { provider: "edge", id: "ar-SA-HamedNeural", label: "Arabic (Saudi Male · News)", lang: "ar" },
    VoicePreset { provider: "edge", id: "ar-SA-ZariyahNeural", label: "Arabic (Saudi Female)", lang: "ar" },
    VoicePreset { provider: "edge", id: "ar-EG-ShakirNeural", label: "Arabic (Egyptian Male)", lang: "ar" },
    VoicePreset { provider: "edge", id: "ar-EG-SalmaNeural", label: "Arabic (Egyptian Female)", lang: "ar" },
    VoicePreset { provider: "edge", id: "ar-AE-HamdanNeural", label: "Arabic (UAE Male)", lang: "ar" },
    VoicePreset { provider: "edge", id: "en-US-AndrewNeural", label: "English (US Male · Natural)", lang: "en" },
    VoicePreset { provider: "edge", id: "en-US-AriaNeural", label: "English (US Female)", lang: "en" },
    VoicePreset { provider: "edge", id: "en-GB-RyanNeural", label: "English (UK Male)", lang: "en" },
    VoicePreset { provider: "edge", id: "fr-FR-HenriNeural", label: "French (Male)", lang: "fr" },
    VoicePreset { provider: "edge", id: "es-ES-AlvaroNeural", label: "Spanish (Male)", lang: "es" },
    VoicePreset { provider: "openai", id: "onyx", label: "OpenAI Onyx (Deep Narrator)", lang: "multi" },
    VoicePreset { provider: "openai", id: "nova", label: "OpenAI Nova (Energetic)", lang: "multi" },
    VoicePreset { provider: "openai", id: "alloy", label: "OpenAI Alloy (Balanced)", lang: "multi" },
    VoicePreset { provider: "openai", id: "echo", label: "OpenAI Echo (Clear)", lang: "multi" },
    VoicePreset { provider: "elevenlabs", id: "21m00Tcm4TlvDq8ikWAM", label: "ElevenLabs Rachel (Multilingual v2)", lang: "multi" },
    VoicePreset { provider: "elevenlabs", id: "pNInz6obpgDQGcFmaJgB", label: "ElevenLabs Adam (Narrator)", lang: "multi" },
];

pub fn contains_rtl(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(c as u32,
            0x0590..=0x05FF | // Hebrew
            0x0600..=0x06FF | // Arabic
            0x0750..=0x077F | // Arabic Supplement
            0x08A0..=0x08FF   // Arabic Extended
        )
    })
}

fn default_voice_for(provider: &str, text: &str) -> String {
    match provider {
        "openai" => "onyx".into(),
        "elevenlabs" => "21m00Tcm4TlvDq8ikWAM".into(),
        _ => {
            if contains_rtl(text) {
                "ar-SA-HamedNeural".into()
            } else {
                "en-US-AndrewNeural".into()
            }
        }
    }
}

/// Synthesize speech into `<root>/<out_path>` and optionally wire it into `timeline.json`.
pub fn generate_tts(root: &Path, req: &TtsRequest) -> Result<TtsResult, String> {
    let provider = if req.provider.trim().is_empty() {
        "edge".to_string()
    } else {
        req.provider.trim().to_lowercase()
    };

    let mut spoken = req.text.trim().to_string();
    if spoken.is_empty() && req.from_timeline {
        let tl = load_timeline(root);
        spoken = tl
            .captions
            .iter()
            .map(|c| c.text.trim())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(". ");
    }
    if spoken.is_empty() {
        return Err("TTS text is empty (provide 'text' or set 'from_timeline: true' with captions in timeline.json)".into());
    }

    let voice = if req.voice.trim().is_empty() {
        default_voice_for(&provider, &spoken)
    } else {
        req.voice.trim().to_string()
    };

    let rel_out = if req.out_path.trim().is_empty() {
        "assets/voiceover.mp3".to_string()
    } else {
        req.out_path.trim().replace('\\', "/")
    };
    let full_out = safe_project_path(root, &rel_out)?;
    if let Some(parent) = full_out.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create dir: {e}"))?;
    }

    let mut words: Vec<CaptionWord> = Vec::new();
    let bytes = match provider.as_str() {
        "openai" => {
            let key = if !req.api_key.trim().is_empty() {
                req.api_key.trim().to_string()
            } else {
                std::env::var("OPENAI_API_KEY").unwrap_or_default()
            };
            if key.is_empty() {
                return Err("OPENAI_API_KEY missing for OpenAI TTS (pass api_key or set OPENAI_API_KEY, or use free 'edge' provider)".into());
            }
            let model = if req.model.trim().is_empty() {
                "tts-1"
            } else {
                req.model.trim()
            };
            synth_openai_tts(&key, model, &voice, &spoken, &full_out)?
        }
        "elevenlabs" => {
            let key = if !req.api_key.trim().is_empty() {
                req.api_key.trim().to_string()
            } else {
                std::env::var("ELEVENLABS_API_KEY").unwrap_or_default()
            };
            if key.is_empty() {
                return Err("ELEVENLABS_API_KEY missing for ElevenLabs TTS (pass api_key or set ELEVENLABS_API_KEY, or use free 'edge' provider)".into());
            }
            let model = if req.model.trim().is_empty() {
                "eleven_multilingual_v2"
            } else {
                req.model.trim()
            };
            synth_elevenlabs_tts(&key, model, &voice, &spoken, &full_out)?
        }
        "edge" => {
            let rate = if req.rate.trim().is_empty() {
                "+0%"
            } else {
                req.rate.trim()
            };
            let (n, w) = synth_edge_tts_with_words(&voice, rate, &spoken, &full_out)?;
            words = w;
            n
        }
        other => {
            return Err(format!(
                "unknown TTS provider '{other}' (use 'edge', 'openai', or 'elevenlabs')"
            ));
        }
    };

    let duration_sec = words.last().map(|w| w.end + 0.35).unwrap_or(0.0);
    let word_count = words.len();
    let rtl = contains_rtl(&spoken);

    if req.attach_timeline {
        let mut tl = load_timeline(root);
        tl.audio = Some(rel_out.clone());
        if rtl {
            tl.rtl = true;
        }
        if req.sync_captions && !words.is_empty() {
            tl.captions = group_words_into_captions(&words);
            if duration_sec > 1.0 {
                tl.duration = (duration_sec * 100.0).round() / 100.0;
            }
        }
        let _ = save_timeline(root, &tl);
    }

    Ok(TtsResult {
        path: rel_out,
        bytes,
        provider,
        voice,
        rtl_detected: rtl,
        attached_to_timeline: req.attach_timeline,
        duration_sec,
        word_count,
    })
}

/// Group exact word timings into crisp 3-4 word YouTube Shorts caption blocks (HyperFrames `captions.md` style),
/// breaking cleanly on sentence punctuation or pauses >= 180 ms.
pub fn group_words_into_captions(words: &[CaptionWord]) -> Vec<CaptionClip> {
    let accents = ["#38bdf8", "#fbbf24", "#34d399", "#f87171", "#a78bfa"];
    let mut clips = Vec::new();
    let mut cur: Vec<CaptionWord> = Vec::new();

    let flush = |cur: &mut Vec<CaptionWord>, clips: &mut Vec<CaptionClip>| {
        if cur.is_empty() {
            return;
        }
        let idx = clips.len();
        let start = cur.first().unwrap().start;
        let end = cur.last().unwrap().end;
        let text = cur
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        clips.push(CaptionClip {
            id: format!("cap_{}", idx + 1),
            start,
            end,
            text,
            style: "subtitle".into(),
            accent: accents[idx % accents.len()].into(),
            words: std::mem::take(cur),
        });
    };

    for (i, w) in words.iter().enumerate() {
        if let Some(prev) = cur.last() {
            let gap = w.start - prev.end;
            let prev_ends_sent = prev.text.ends_with('.')
                || prev.text.ends_with('!')
                || prev.text.ends_with('؟')
                || prev.text.ends_with('?')
                || prev.text.ends_with('،')
                || prev.text.ends_with(',');
            if cur.len() >= 4 || gap >= 0.18 || prev_ends_sent {
                flush(&mut cur, &mut clips);
            }
        }
        cur.push(w.clone());
        if i + 1 == words.len() {
            flush(&mut cur, &mut clips);
        }
    }
    clips
}

fn synth_openai_tts(
    api_key: &str,
    model: &str,
    voice: &str,
    text: &str,
    out_path: &Path,
) -> Result<usize, String> {
    let client: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(90)))
        .build()
        .into();
    let body = json!({
        "model": model,
        "voice": voice,
        "input": text,
        "response_format": "mp3"
    });
    let mut resp = client
        .post("https://api.openai.com/v1/audio/speech")
        .header("Authorization", &format!("Bearer {api_key}"))
        .header("Content-Type", "application/json")
        .send_json(&body)
        .map_err(|e| format!("OpenAI TTS request failed: {e}"))?;

    let mut buf = Vec::new();
    resp.body_mut()
        .as_reader()
        .read_to_end(&mut buf)
        .map_err(|e| format!("failed to read OpenAI TTS audio: {e}"))?;
    if buf.len() < 128 {
        return Err("OpenAI TTS returned empty audio".into());
    }
    fs::write(out_path, &buf).map_err(|e| format!("write {}: {e}", out_path.display()))?;
    Ok(buf.len())
}

fn synth_elevenlabs_tts(
    api_key: &str,
    model: &str,
    voice_id: &str,
    text: &str,
    out_path: &Path,
) -> Result<usize, String> {
    let client: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(90)))
        .build()
        .into();
    let url = format!("https://api.elevenlabs.io/v1/text-to-speech/{voice_id}");
    let body = json!({
        "text": text,
        "model_id": model,
        "voice_settings": { "stability": 0.45, "similarity_boost": 0.78 }
    });
    let mut resp = client
        .post(&url)
        .header("xi-api-key", api_key)
        .header("Accept", "audio/mpeg")
        .header("Content-Type", "application/json")
        .send_json(&body)
        .map_err(|e| format!("ElevenLabs TTS request failed: {e}"))?;

    let mut buf = Vec::new();
    resp.body_mut()
        .as_reader()
        .read_to_end(&mut buf)
        .map_err(|e| format!("failed to read ElevenLabs TTS audio: {e}"))?;
    if buf.len() < 128 {
        return Err("ElevenLabs TTS returned empty audio".into());
    }
    fs::write(out_path, &buf).map_err(|e| format!("write {}: {e}", out_path.display()))?;
    Ok(buf.len())
}

fn synth_edge_tts_with_words(
    voice: &str,
    rate: &str,
    text: &str,
    out_path: &Path,
) -> Result<(usize, Vec<CaptionWord>), String> {
    // Write UTF-8 text to a temp file so Arabic/Unicode never mangles on Windows shell args!
    let tmp_txt = out_path.with_extension("tts_input.txt");
    let tmp_words = out_path.with_extension("tts_words.json");
    fs::write(&tmp_txt, text).map_err(|e| format!("write temp text: {e}"))?;

    let py_code = r#"
import asyncio, json, sys, edge_tts
txt_path, out_path, words_path, voice, rate = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4], sys.argv[5]
text = open(txt_path, encoding="utf-8").read()
async def run():
    comm = edge_tts.Communicate(text, voice, rate=rate, boundary="WordBoundary")
    words = []
    with open(out_path, "wb") as f:
        async for chunk in comm.stream():
            if chunk["type"] == "audio":
                f.write(chunk["data"])
            elif chunk["type"] == "WordBoundary":
                st = round(chunk["offset"] / 10_000_000.0, 3)
                en = round((chunk["offset"] + chunk["duration"]) / 10_000_000.0, 3)
                words.append({"text": chunk["text"], "start": st, "end": en})
    with open(words_path, "w", encoding="utf-8") as wf:
        json.dump(words, wf, ensure_ascii=False)
asyncio.run(run())
"#;

    let mut last_err = String::new();
    let py_bins = if cfg!(target_os = "windows") {
        ["python", "py", "python3"]
    } else {
        ["python3", "python", "py"]
    };

    let mut ok = false;
    for bin in py_bins {
        let out = Command::new(bin)
            .args([
                "-c",
                py_code,
                &tmp_txt.to_string_lossy(),
                &out_path.to_string_lossy(),
                &tmp_words.to_string_lossy(),
                voice,
                rate,
            ])
            .output();
        match out {
            Ok(res) if res.status.success() => {
                ok = true;
                break;
            }
            Ok(res) => {
                last_err = String::from_utf8_lossy(&res.stderr).trim().to_string();
            }
            Err(e) => {
                last_err = e.to_string();
            }
        }
    }
    let words: Vec<CaptionWord> = fs::read_to_string(&tmp_words)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let _ = fs::remove_file(&tmp_txt);
    let _ = fs::remove_file(&tmp_words);

    if !ok {
        return Err(format!(
            "Edge TTS failed (install once via `pip install edge-tts`, or switch provider to 'openai'/'elevenlabs'): {last_err}"
        ));
    }

    let meta = fs::metadata(out_path).map_err(|e| format!("missing output audio: {e}"))?;
    if meta.len() < 128 {
        return Err("Edge TTS produced empty audio".into());
    }
    Ok((meta.len() as usize, words))
}
