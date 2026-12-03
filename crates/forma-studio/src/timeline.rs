//! Deterministic 3D Video Timeline & Hierarchical Character Rig schema (`timeline.json`).
//! Mirrors HyperFrames' seekable, code-driven video composition model — extended to
//! 3D articulated characters, multi-shot camera choreography, cutaway reveals, and kinetic captions.

use serde::{Deserialize, Serialize};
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
    ///   Prop actions: "spin" | "hover" | "pop_in" | "explode_z" | "keyframe"
    pub action: String,
    pub start: f64,
    pub end: f64,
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
    /// "hook" (large top title) | "subtitle" (energetic lower-center word-pop) | "callout" (accent pill)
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
    /// "stat_card" | "lower_third" | "source_pill"
    pub kind: String,
    pub start: f64,
    pub end: f64,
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
            rig: Vec::new(),
            shots: vec![
                CameraShot {
                    id: "shot_1".into(),
                    label: "Hero Intro".into(),
                    start: 0.0,
                    end: 4.5,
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

pub fn load_timeline(root: &Path) -> TimelineDoc {
    let path = root.join("timeline.json");
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(doc) = serde_json::from_str::<TimelineDoc>(&raw) {
            return doc;
        }
    }
    TimelineDoc::default()
}

pub fn save_timeline(root: &Path, doc: &TimelineDoc) -> Result<(), String> {
    let path = root.join("timeline.json");
    let json = serde_json::to_string_pretty(doc).map_err(|e| e.to_string())?;
    fs::write(&path, format!("{json}\n"))
        .map_err(|e| format!("failed to write {}: {e}", path.display()))
}
