//! Deterministic 3D Video Timeline, Hierarchical Character Rig & Semantic `@word`/`@cue` Trigger Engine (`timeline.json`).
//! Mirrors HyperFrames' seekable, code-driven video composition model — extended to
//! 3D articulated characters, Toric camera choreography, word-synced triggers, cutaway reveals, and kinetic captions.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineDoc {
    #[serde(default = "default_title")]
    pub title: String,
    /// "9:16" (YouTube Shorts / TikTok / Reels), "16:9" (YouTube), or "1:1"
    #[serde(default = "default_aspect")]
    pub aspect: String,
    #[serde(default = "default_fps")]
    pub fps: u32,
    #[serde(default = "default_duration")]
    pub duration: f64,
    /// Optional relative path to voiceover/music track (e.g. "assets/voiceover.mp3")
    #[serde(default)]
    pub audio: Option<String>,
    /// Right-to-left text direction for Arabic/Hebrew kinetic captions
    #[serde(default)]
    pub rtl: bool,
    #[serde(default)]
    pub background: BackgroundStyle,
    /// Named symbolic cue timestamps (e.g. `{"beat_drop": 4.2, "reveal": 8.5}`) usable via `@cue('reveal')`
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cues: BTreeMap<String, f64>,
    /// Hierarchical parent-child rig definitions (characters, articulated arms/heads, nested props)
    #[serde(default)]
    pub rig: Vec<RigNode>,
    /// Multi-shot camera choreography track
    #[serde(default)]
    pub shots: Vec<CameraShot>,
    /// Procedural character behaviors & keyframed part animations
    #[serde(default)]
    pub animations: Vec<PartAnimation>,
    /// Word-highlighted kinetic captions (YouTube Shorts style)
    #[serde(default)]
    pub captions: Vec<CaptionClip>,
    /// HyperFrames-style kinetic motion graphics overlays (big stat cards, news chyrons, source pills)
    #[serde(default)]
    pub overlays: Vec<OverlayClip>,
}

fn default_title() -> String {
    "3D Video Composition".into()
}
fn default_aspect() -> String {
    "9:16".into()
}
fn default_fps() -> u32 {
    30
}
fn default_duration() -> f64 {
    12.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackgroundStyle {
    /// Optional "editorial" backdrop with a softer spotlight and clean frame edges.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    #[serde(default = "default_bg_top")]
    pub top_color: String,
    #[serde(default = "default_bg_bot")]
    pub bottom_color: String,
    #[serde(default = "default_badge")]
    pub badge: String,
    #[serde(default = "default_true")]
    pub show_telemetry: bool,
}

fn default_bg_top() -> String {
    "#0c1428".into()
}
fn default_bg_bot() -> String {
    "#060912".into()
}
fn default_badge() -> String {
    "FORMA 3D VIDEO STUDIO".into()
}
fn default_true() -> bool {
    true
}

impl Default for BackgroundStyle {
    fn default() -> Self {
        Self {
            style: None,
            top_color: default_bg_top(),
            bottom_color: default_bg_bot(),
            badge: default_badge(),
            show_telemetry: true,
        }
    }
}

/// Defines a bone/pivot relationship for a named 3D part so character limbs & heads rotate naturally.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RigNode {
    /// Name of the Forma part (e.g., "bot_head", "bot_arm_r")
    pub part: String,
    /// Optional parent part name (e.g., "bot_torso")
    #[serde(default)]
    pub parent: Option<String>,
    /// Local joint pivot in world/model coordinates `[x, y, z]`
    #[serde(default)]
    pub pivot: [f64; 3],
    /// Semantic rig role: "root" | "torso" | "head" | "arm_l" | "arm_r" | "leg_l" | "leg_r" | "prop"
    #[serde(default)]
    pub role: String,
}

/// A camera shot segment on the video timeline (interpolates smoothly from `from` -> `to`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CameraShot {
    pub id: String,
    pub label: String,
    pub start: f64,
    pub end: f64,
    /// Optional semantic cue expression for shot start (e.g. `"@word('هرمز')-0.2s"`, `"@cue('intro')"`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_cue: Option<String>,
    /// Optional semantic cue expression for shot end (e.g. `"@word('برنت')"`, `"@end"`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_cue: Option<String>,
    /// Optional declarative duration in seconds when paired with `at_cue`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dur: Option<f64>,
    /// Optional semantic focus part(s) (e.g. `"anchor_head"` or `"bar_brent,oil_barrel"`) for auto-framing & lint checks
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<String>,
    /// Optional Toric cinematography style (`"establish"`, `"hero"`, `"medium"`, `"closeup"`, `"over-shoulder"`, `"top-down"`, `"low-angle"`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    /// Optional reference part for `"over-shoulder"` shots
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_subject: Option<String>,
    /// Camera target point `[x, y, z]` at shot start
    pub target: [f64; 3],
    /// Optional end target for smooth pan/dolly
    #[serde(default)]
    pub target_end: Option<[f64; 3]>,
    /// Orbit yaw in radians (start -> end)
    pub yaw_from: f64,
    pub yaw_to: f64,
    /// Orbit pitch in radians (start -> end)
    pub pitch_from: f64,
    pub pitch_to: f64,
    /// Camera distance (start -> end)
    pub dist_from: f64,
    pub dist_to: f64,
    /// Optional live cutaway sweep during this shot: "none" | "x" | "y" | "z"
    #[serde(default = "default_none")]
    pub clip_axis: String,
    #[serde(default = "default_one")]
    pub clip_from: f64,
    #[serde(default = "default_one")]
    pub clip_to: f64,
    /// Easing: "easeInOut" | "linear" | "easeOut"
    #[serde(default = "default_ease")]
    pub easing: String,
}

fn default_none() -> String {
    "none".into()
}
fn default_one() -> f64 {
    1.0
}
fn default_ease() -> String {
    "easeInOut".into()
}

/// Procedural character behavior OR custom keyframed transform on a part/group.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartAnimation {
    pub id: String,
    /// Target part name (or semantic role prefix like "bot" when action is a character preset)
    pub target: String,
    /// Action type:
    ///   Character actions: "idle" | "wave" | "talk" | "point_right" | "point_left" | "walk" | "celebrate" | "nod"
    ///   Prop actions: "spin" | "hover" | "pop_in" | "explode_z" | "keyframe" | "gltf_clip"
    pub action: String,
    pub start: f64,
    pub end: f64,
    /// Optional semantic cue expression for animation start (e.g. `"@word('برنت')"`, `"@shot('shot_2').start+0.3s"`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_cue: Option<String>,
    /// Optional semantic cue expression for animation end
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_cue: Option<String>,
    /// Optional duration in seconds when paired with `at_cue`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dur: Option<f64>,
    /// Amplitude / speed multiplier (default 1.0)
    #[serde(default = "default_one")]
    pub intensity: f64,
    /// Optional explicit keyframe deltas for `action == "keyframe"`
    #[serde(default)]
    pub pos_from: Option<[f64; 3]>,
    #[serde(default)]
    pub pos_to: Option<[f64; 3]>,
    #[serde(default)]
    pub rot_deg_from: Option<[f64; 3]>,
    #[serde(default)]
    pub rot_deg_to: Option<[f64; 3]>,
    #[serde(default)]
    pub scale_from: Option<f64>,
    #[serde(default)]
    pub scale_to: Option<f64>,
}

/// Exact per-word speech timing (from Edge TTS WordBoundary or Whisper transcript).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptionWord {
    pub text: String,
    pub start: f64,
    pub end: f64,
}

/// Word-highlighted kinetic caption block (YouTube Shorts style).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptionClip {
    pub id: String,
    pub start: f64,
    pub end: f64,
    pub text: String,
    /// "hook" (large title) | "subtitle" (word-pop) | "editorial" (quiet word emphasis) | "callout" (accent pill)
    #[serde(default = "default_caption_style")]
    pub style: String,
    /// Accent color for the active spoken word
    #[serde(default = "default_accent")]
    pub accent: String,
    /// Optional exact word-level timestamps; when non-empty, active word syncs to the millisecond!
    #[serde(default)]
    pub words: Vec<CaptionWord>,
}

/// HyperFrames-inspired kinetic broadcast overlay card (stat counter, lower-third chyron, source attribution).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlayClip {
    pub id: String,
    /// "stat_card" | "lower_third" | "source_pill" | "world_label"
    pub kind: String,
    pub start: f64,
    pub end: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_cue: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_cue: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dur: Option<f64>,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default = "default_accent")]
    pub accent: String,
    /// "top_center" | "top_right" | "top_left" | "mid_top" | "bottom"
    #[serde(default = "default_overlay_pos")]
    pub position: String,
    /// World coordinates for a label that follows the camera.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<[f64; 3]>,
}

fn default_overlay_pos() -> String {
    "top_center".into()
}
fn default_caption_style() -> String {
    "subtitle".into()
}
fn default_accent() -> String {
    "#38bdf8".into()
}

impl Default for TimelineDoc {
    fn default() -> Self {
        Self {
            title: "Forma 3D Short".into(),
            aspect: "9:16".into(),
            fps: 30,
            duration: 10.0,
            audio: None,
            rtl: false,
            background: BackgroundStyle::default(),
            cues: BTreeMap::new(),
            rig: Vec::new(),
            shots: vec![
                CameraShot {
                    id: "shot_1".into(),
                    label: "Hero Intro".into(),
                    start: 0.0,
                    end: 4.5,
                    at_cue: None,
                    end_cue: None,
                    dur: None,
                    focus: None,
                    style: Some("establish".into()),
                    from_subject: None,
                    target: [0.0, 0.0, 28.0],
                    target_end: None,
                    yaw_from: -1.85,
                    yaw_to: -1.15,
                    pitch_from: 0.25,
                    pitch_to: 0.42,
                    dist_from: 240.0,
                    dist_to: 210.0,
                    clip_axis: "none".into(),
                    clip_from: 1.0,
                    clip_to: 1.0,
                    easing: "easeInOut".into(),
                },
                CameraShot {
                    id: "shot_2".into(),
                    label: "Cutaway Reveal".into(),
                    start: 4.5,
                    end: 7.5,
                    at_cue: None,
                    end_cue: None,
                    dur: None,
                    focus: None,
                    style: Some("cutaway".into()),
                    from_subject: None,
                    target: [0.0, 0.0, 28.0],
                    target_end: None,
                    yaw_from: -0.9,
                    yaw_to: 0.5,
                    pitch_from: 0.48,
                    pitch_to: 0.38,
                    dist_from: 195.0,
                    dist_to: 215.0,
                    clip_axis: "z".into(),
                    clip_from: 1.0,
                    clip_to: 0.35,
                    easing: "easeInOut".into(),
                },
                CameraShot {
                    id: "shot_3".into(),
                    label: "360 Finale".into(),
                    start: 7.5,
                    end: 10.0,
                    at_cue: None,
                    end_cue: None,
                    dur: None,
                    focus: None,
                    style: Some("hero".into()),
                    from_subject: None,
                    target: [0.0, 0.0, 28.0],
                    target_end: None,
                    yaw_from: 0.5,
                    yaw_to: 2.4,
                    pitch_from: 0.42,
                    pitch_to: 0.32,
                    dist_from: 215.0,
                    dist_to: 245.0,
                    clip_axis: "none".into(),
                    clip_from: 1.0,
                    clip_to: 1.0,
                    easing: "easeOut".into(),
                },
            ],
            animations: Vec::new(),
            captions: vec![
                CaptionClip {
                    id: "cap_1".into(),
                    start: 0.2,
                    end: 3.5,
                    text: "AI DESIGNED THIS 3D SCENE IN MILLISECONDS".into(),
                    style: "hook".into(),
                    accent: "#38bdf8".into(),
                    words: Vec::new(),
                },
                CaptionClip {
                    id: "cap_2".into(),
                    start: 4.5,
                    end: 7.4,
                    text: "SLICE INSIDE TO SEE EVERY WATERTIGHT WALL".into(),
                    style: "subtitle".into(),
                    accent: "#34d399".into(),
                    words: Vec::new(),
                },
                CaptionClip {
                    id: "cap_3".into(),
                    start: 7.6,
                    end: 9.8,
                    text: "BUILT WITH FORMA 3D VIDEO STUDIO".into(),
                    style: "subtitle".into(),
                    accent: "#fbbf24".into(),
                    words: Vec::new(),
                },
            ],
            overlays: Vec::new(),
        }
    }
}

// ============================================================================
// Semantic Cue & `@word(...)` Expression Evaluator
// ============================================================================

#[derive(Debug, Clone, Default, Serialize)]
pub struct CueSyncReport {
    pub resolved: Vec<String>,
    pub unresolved: Vec<String>,
}

/// Normalize token for fuzzy word matching across English & Arabic (strips punctuation, tatweel & diacritics).
pub fn normalize_word_token(s: &str) -> String {
    s.chars()
        .filter(|&c| {
            let u = c as u32;
            // Strip Arabic tashkeel / harakat + tatweel
            if (0x064B..=0x065F).contains(&u) || u == 0x0670 || u == 0x0640 {
                return false;
            }
            c.is_alphanumeric() || ('\u{0600}'..='\u{06FF}').contains(&c)
        })
        .map(|c| {
            // Normalize Arabic alef variants (أ إ آ -> ا) & teh marbuta (ة -> ه) for resilient matching
            match c {
                'أ' | 'إ' | 'آ' => 'ا',
                _ => c.to_lowercase().next().unwrap_or(c),
            }
        })
        .collect()
}

/// Flatten all timed words in `doc` (uses exact `CaptionWord` timestamps when present,
/// otherwise linearly interpolates word slots across `doc.captions`).
pub fn collect_timed_words(doc: &TimelineDoc) -> Vec<CaptionWord> {
    let mut out = Vec::new();
    for cap in &doc.captions {
        if !cap.words.is_empty() {
            out.extend(cap.words.iter().cloned());
        } else {
            let toks: Vec<&str> = cap.text.split_whitespace().collect();
            if toks.is_empty() {
                continue;
            }
            let span = (cap.end - cap.start).max(0.05);
            let step = span / (toks.len() as f64);
            for (i, t) in toks.into_iter().enumerate() {
                out.push(CaptionWord {
                    text: t.to_string(),
                    start: cap.start + (i as f64) * step,
                    end: cap.start + ((i + 1) as f64) * step,
                });
            }
        }
    }
    out
}

fn split_trailing_offset(expr: &str) -> (&str, f64) {
    let s = expr.trim();
    // Look for a `+` or `-` AFTER any closing `)` (or after `@start` / `@end`)
    let search_from = s.rfind(')').map(|i| i + 1).unwrap_or(0);
    let tail = &s[search_from..];
    if let Some(rel_idx) = tail.rfind(['+', '-']) {
        let split_at = search_from + rel_idx;
        if split_at > 0 {
            let base = s[..split_at].trim();
            let off_raw = s[split_at..].trim();
            if let Some(off) = parse_time_delta(off_raw) {
                return (base, off);
            }
        }
    }
    (s, 0.0)
}

pub fn parse_time_delta(raw: &str) -> Option<f64> {
    let t = raw.trim();
    if let Some(ms) = t.strip_suffix("ms") {
        return ms.trim().parse::<f64>().ok().map(|v| v / 1000.0);
    }
    if let Some(sec) = t.strip_suffix('s') {
        return sec.trim().parse::<f64>().ok();
    }
    t.parse::<f64>().ok()
}

fn parse_func_args(inside: &str) -> (String, Option<usize>) {
    // e.g. `'هرمز', 2` or `"20%"` or `bernt`
    let mut parts = inside.splitn(2, ',');
    let first = parts
        .next()
        .unwrap_or("")
        .trim()
        .trim_matches(|c| c == '\'' || c == '"')
        .to_string();
    let occ = parts
        .next()
        .and_then(|p| p.trim().parse::<usize>().ok())
        .map(|n| n.max(1));
    (first, occ)
}

/// Evaluate a cue expression against `doc`:
/// - `"4.2"` or `"4.2s"` or `"4200ms"`
/// - `"@start"`, `"@end"`, `"@end-2.0s"`
/// - `"@cue('drop')+0.2s"`
/// - `"@word('هرمز')"`, `"@word('برنت', 2)"`, `"@word('quantum').end+0.15s"`
/// - `"@shot('shot_1').end"`, `"@shot('shot_2').start+0.5s"`
pub fn eval_cue_expr(expr: &str, doc: &TimelineDoc) -> Result<f64, String> {
    let raw = expr.trim();
    if raw.is_empty() {
        return Err("empty cue expression".into());
    }
    if let Some(sec) = parse_time_delta(raw) {
        return Ok(sec.max(0.0));
    }

    let (base, offset) = split_trailing_offset(raw);
    let (core, want_end) = if let Some(b) = base.strip_suffix(".end") {
        (b.trim(), true)
    } else if let Some(b) = base.strip_suffix(".start") {
        (b.trim(), false)
    } else {
        (base, false)
    };

    let base_sec = if core == "@start" {
        0.0
    } else if core == "@end" {
        doc.duration
    } else if let Some(rest) = core.strip_prefix("@cue(").and_then(|s| s.strip_suffix(')')) {
        let (name, _) = parse_func_args(rest);
        doc.cues
            .get(&name)
            .copied()
            .ok_or_else(|| format!("cue '{name}' not found in timeline.cues"))?
    } else if let Some(rest) = core.strip_prefix("@shot(").and_then(|s| s.strip_suffix(')')) {
        let (shot_id, _) = parse_func_args(rest);
        let shot = doc
            .shots
            .iter()
            .find(|s| s.id == shot_id)
            .ok_or_else(|| format!("shot '{shot_id}' not found in timeline.shots"))?;
        if want_end { shot.end } else { shot.start }
    } else if let Some(rest) = core.strip_prefix("@word(").and_then(|s| s.strip_suffix(')')) {
        let (query, occ_opt) = parse_func_args(rest);
        let occ = occ_opt.unwrap_or(1);
        let q_norm = normalize_word_token(&query);
        if q_norm.is_empty() {
            return Err(format!("invalid empty @word query in '{expr}'"));
        }
        let words = collect_timed_words(doc);
        if words.is_empty() {
            return Err(format!(
                "cannot resolve {expr}: timeline has no captions/words yet (run `forma-studio tts` first)"
            ));
        }
        // Pass 1: exact normalized token match
        let mut matches: Vec<&CaptionWord> = words
            .iter()
            .filter(|w| normalize_word_token(&w.text) == q_norm)
            .collect();
        // Pass 2: substring containment fallback (great for Arabic prefixes like "والنفط" matching "نفط" or "20%")
        if matches.is_empty() && q_norm.chars().count() >= 3 {
            matches = words
                .iter()
                .filter(|w| {
                    let wn = normalize_word_token(&w.text);
                    let wlen = wn.chars().count();
                    wlen >= 3 && (wn.contains(&q_norm) || (wlen >= 4 && q_norm.contains(&wn)))
                })
                .collect();
        }
        if matches.is_empty() {
            let sample: Vec<String> = words.iter().take(10).map(|w| w.text.clone()).collect();
            return Err(format!(
                "@word('{query}') not found in transcript (first words: {})",
                sample.join(", ")
            ));
        }
        let chosen = matches
            .get(occ - 1)
            .copied()
            .unwrap_or_else(|| *matches.last().unwrap());
        if want_end { chosen.end } else { chosen.start }
    } else {
        return Err(format!(
            "unrecognized cue expression '{expr}' (expected seconds, @word('...'), @cue('...'), @shot('...'), @start, or @end)"
        ));
    };

    let t = ((base_sec + offset) * 1000.0).round() / 1000.0;
    Ok(t.max(0.0))
}

/// Parse a CLI `--at` specification:
/// - Range `"2.5..6.0"` or `"@word('هرمز')..@word('برنت')"` -> `(start, end, start_cue, end_cue)`
/// - Single `"4.0"` or `"@word('هرمز')"` + `dur` -> `(start, start + dur, start_cue, None)`
pub fn parse_at_spec(
    at: &str,
    dur_override: Option<f64>,
    default_dur: f64,
    doc: &TimelineDoc,
) -> Result<(f64, f64, Option<String>, Option<String>), String> {
    let raw = at.trim();
    if let Some((lhs, rhs)) = raw.split_once("..") {
        let s = eval_cue_expr(lhs, doc)?;
        let e = eval_cue_expr(rhs, doc)?;
        let s_cue = if lhs.trim().starts_with('@') {
            Some(lhs.trim().to_string())
        } else {
            None
        };
        let e_cue = if rhs.trim().starts_with('@') {
            Some(rhs.trim().to_string())
        } else {
            None
        };
        Ok((s, e.max(s + 0.05), s_cue, e_cue))
    } else {
        let s = eval_cue_expr(raw, doc)?;
        let d = dur_override.unwrap_or(default_dur).max(0.05);
        let s_cue = if raw.starts_with('@') {
            Some(raw.to_string())
        } else {
            None
        };
        Ok((s, s + d, s_cue, None))
    }
}

/// Re-evaluate all `at_cue` / `end_cue` triggers across `shots`, `animations`, and `overlays`.
/// Automatically called after `forma-studio tts` and `forma-studio cue sync`.
pub fn resolve_timeline_cues(doc: &mut TimelineDoc) -> CueSyncReport {
    let mut report = CueSyncReport::default();

    // 1. Resolve shots first (so animations/overlays can reference `@shot('...').start`)
    let snap = doc.clone();
    for shot in &mut doc.shots {
        let prev_dur = (shot.end - shot.start).max(0.1);
        if let Some(cue) = shot.at_cue.clone() {
            match eval_cue_expr(&cue, &snap) {
                Ok(t) => {
                    shot.start = t;
                    if shot.end_cue.is_none() {
                        shot.end = t + shot.dur.unwrap_or(prev_dur);
                    }
                    report.resolved.push(format!("shot '{}' start -> {:.2}s ({cue})", shot.id, t));
                }
                Err(e) => report.unresolved.push(format!("shot '{}': {e}", shot.id)),
            }
        }
        if let Some(ecue) = shot.end_cue.clone() {
            match eval_cue_expr(&ecue, &snap) {
                Ok(t) => {
                    shot.end = t.max(shot.start + 0.05);
                    report.resolved.push(format!("shot '{}' end -> {:.2}s ({ecue})", shot.id, shot.end));
                }
                Err(e) => report.unresolved.push(format!("shot '{}' end: {e}", shot.id)),
            }
        }
    }

    // 2. Resolve animations against updated shots
    let snap2 = doc.clone();
    for anim in &mut doc.animations {
        let prev_dur = (anim.end - anim.start).max(0.1);
        if let Some(cue) = anim.at_cue.clone() {
            match eval_cue_expr(&cue, &snap2) {
                Ok(t) => {
                    anim.start = t;
                    if anim.end_cue.is_none() {
                        anim.end = t + anim.dur.unwrap_or(prev_dur);
                    }
                    report
                        .resolved
                        .push(format!("anim '{}' ({}) -> {:.2}s..{:.2}s ({cue})", anim.id, anim.target, anim.start, anim.end));
                }
                Err(e) => report.unresolved.push(format!("anim '{}': {e}", anim.id)),
            }
        }
        if let Some(ecue) = anim.end_cue.clone() {
            match eval_cue_expr(&ecue, &snap2) {
                Ok(t) => {
                    anim.end = t.max(anim.start + 0.05);
                    report.resolved.push(format!("anim '{}' end -> {:.2}s ({ecue})", anim.id, anim.end));
                }
                Err(e) => report.unresolved.push(format!("anim '{}' end: {e}", anim.id)),
            }
        }
    }

    // 3. Resolve overlays
    for ov in &mut doc.overlays {
        let prev_dur = (ov.end - ov.start).max(0.1);
        if let Some(cue) = ov.at_cue.clone() {
            match eval_cue_expr(&cue, &snap2) {
                Ok(t) => {
                    ov.start = t;
                    if ov.end_cue.is_none() {
                        ov.end = t + ov.dur.unwrap_or(prev_dur);
                    }
                    report.resolved.push(format!("overlay '{}' -> {:.2}s..{:.2}s ({cue})", ov.id, ov.start, ov.end));
                }
                Err(e) => report.unresolved.push(format!("overlay '{}': {e}", ov.id)),
            }
        }
        if let Some(ecue) = ov.end_cue.clone() {
            match eval_cue_expr(&ecue, &snap2) {
                Ok(t) => {
                    ov.end = t.max(ov.start + 0.05);
                    report.resolved.push(format!("overlay '{}' end -> {:.2}s ({ecue})", ov.id, ov.end));
                }
                Err(e) => report.unresolved.push(format!("overlay '{}' end: {e}", ov.id)),
            }
        }
    }

    report
}

pub fn load_timeline(root: &Path) -> TimelineDoc {
    let path = root.join("timeline.json");
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(mut doc) = serde_json::from_str::<TimelineDoc>(&raw) {
            let _ = resolve_timeline_cues(&mut doc);
            return doc;
        }
    }
    TimelineDoc::default()
}

pub fn save_timeline(root: &Path, doc: &TimelineDoc) -> Result<(), String> {
    let path = root.join("timeline.json");
    let mut resolved = doc.clone();
    let _ = resolve_timeline_cues(&mut resolved);
    let json = serde_json::to_string_pretty(&resolved).map_err(|e| e.to_string())?;
    fs::write(&path, format!("{json}\n"))
        .map_err(|e| format!("failed to write {}: {e}", path.display()))
}
