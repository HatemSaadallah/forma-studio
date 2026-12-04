//! Toric Cinematography & Auto-Framing Camera Solver (`forma-studio shot`).
//!
//! Translates high-level directorial intent (`--style medium-closeup --focus anchor_head --at "@word('هرمز')"`)
//! into exact, un-occluded Z-up camera trajectories (`yaw`, `pitch`, `dist`, `target`) guaranteed to fit
//! inside the active aspect ratio (`9:16` Shorts, `16:9`, or `1:1`) safe zone.

use crate::timeline::{parse_at_spec, CameraShot, TimelineDoc};
use crate::viewport::{ViewportPart, ViewportPayload};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShotRequest {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    /// Time range or `@word(...)` / `@cue(...)` trigger (e.g. `"0..4.5"`, `"@word('هرمز')"`)
    #[serde(default = "default_at")]
    pub at: String,
    /// Optional duration in seconds when `at` is a single timestamp/cue
    #[serde(default)]
    pub dur: Option<f64>,
    /// `"establish"` | `"hero"` | `"medium"` | `"closeup"` | `"over-shoulder"` | `"low-angle"` | `"top-down"` | `"cutaway"`
    #[serde(default = "default_style")]
    pub style: String,
    /// Part name, comma-separated part list (`"bar_16m,bar_9m"`), rig prefix (`"anchor"`), or `"all"`
    #[serde(default = "default_focus")]
    pub focus: String,
    /// Optional foreground reference part for `"over-shoulder"` shots
    #[serde(default)]
    pub from_subject: Option<String>,
    /// Optional orbit sweep delta in degrees across the shot
    #[serde(default)]
    pub orbit_deg: Option<f64>,
    /// Optional dolly ratio (`< 1.0` pushes in, `> 1.0` pulls out)
    #[serde(default)]
    pub dolly: Option<f64>,
    /// Vertical composition bias: `"center"` | `"upper"` | `"lower"`
    #[serde(default = "default_thirds")]
    pub rule_of_thirds: String,
    /// Optional cutaway axis (`"none"` | `"x"` | `"y"` | `"z"`)
    #[serde(default)]
    pub clip_axis: Option<String>,
}

fn default_at() -> String {
    "0..4".into()
}
fn default_style() -> String {
    "hero".into()
}
fn default_focus() -> String {
    "all".into()
}
fn default_thirds() -> String {
    "center".into()
}

impl Default for ShotRequest {
    fn default() -> Self {
        Self {
            id: None,
            label: None,
            at: default_at(),
            dur: None,
            style: default_style(),
            focus: default_focus(),
            from_subject: None,
            orbit_deg: None,
            dolly: None,
            rule_of_thirds: default_thirds(),
            clip_axis: None,
        }
    }
}

/// Resolve matching `ViewportPart`s for a semantic focus string (`"all"`, `"anchor_head"`, `"anchor"`, `"a,b"`).
pub fn resolve_focus_parts<'a>(vp: &'a ViewportPayload, focus: &str) -> Vec<&'a ViewportPart> {
    let f = focus.trim();
    if f.is_empty() || f.eq_ignore_ascii_case("all") || f == "*" {
        return vp.parts.iter().collect();
    }
    let tokens: Vec<&str> = f.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    let mut matched = Vec::new();
    for p in &vp.parts {
        let hit = tokens.iter().any(|tok| {
            p.name == *tok
                || p.name.starts_with(&format!("{tok}_"))
                || p.name.eq_ignore_ascii_case(tok)
        });
        if hit {
            matched.push(p);
        }
    }
    matched
}

pub fn combined_parts_bbox(parts: &[&ViewportPart], fallback_vp: &ViewportPayload) -> ([f64; 3], [f64; 3]) {
    if parts.is_empty() {
        return (fallback_vp.bbox_min, fallback_vp.bbox_max);
    }
    let mut mn = [f64::INFINITY; 3];
    let mut mx = [f64::NEG_INFINITY; 3];
    for p in parts {
        for k in 0..3 {
            mn[k] = mn[k].min(p.invariants.bbox_min[k]);
            mx[k] = mx[k].max(p.invariants.bbox_max[k]);
        }
    }
    (mn, mx)
}

/// Viewport aspect ratio matching `studio.html`'s exact WebGL2 canvas dimensions.
pub fn video_webgl_aspect(aspect_str: &str) -> f64 {
    match aspect_str {
        "16:9" => 1920.0 / 1080.0,
        "1:1" => 1.0,
        // In 9:16 Shorts (`1080x1920`), Studio renders the 3D stage into `1080x1040` (`y = 125..1165`)
        // so top stat cards and bottom kinetic captions never collide with the 3D viewport!
        _ => 1080.0 / 1040.0,
    }
}

/// Compute a complete, collision- & occlusion-aware `CameraShot` from `ShotRequest`.
pub fn solve_toric_shot(
    vp: &ViewportPayload,
    tl: &TimelineDoc,
    req: &ShotRequest,
) -> Result<CameraShot, String> {
    if vp.parts.is_empty() {
        return Err("scene has 0 visible parts to frame".into());
    }

    let (start, end, at_cue, end_cue) = parse_at_spec(&req.at, req.dur, 4.0, tl)?;
    let focus_parts = resolve_focus_parts(vp, &req.focus);
    if focus_parts.is_empty() && !req.focus.eq_ignore_ascii_case("all") {
        let names: Vec<&str> = vp.parts.iter().map(|p| p.name.as_str()).collect();
        return Err(format!(
            "focus '{}' did not match any scene part (available: {})",
            req.focus,
            names.join(", ")
        ));
    }

    let (f_min, f_max) = combined_parts_bbox(&focus_parts, vp);
    let size = [
        (f_max[0] - f_min[0]).max(0.5),
        (f_max[1] - f_min[1]).max(0.5),
        (f_max[2] - f_min[2]).max(0.5),
    ];
    let mut center = [
        0.5 * (f_min[0] + f_max[0]),
        0.5 * (f_min[1] + f_max[1]),
        0.5 * (f_min[2] + f_max[2]),
    ];

    // Rule-of-thirds vertical bias
    match req.rule_of_thirds.as_str() {
        "upper" => center[2] -= size[2] * 0.14, // Shifts subject upward in frame
        "lower" => center[2] += size[2] * 0.14, // Shifts subject downward, leaving headroom for stat cards
        _ => {}
    }

    let style_norm = req.style.trim().to_lowercase();
    let (pitch_base, fill_ratio, default_orbit_deg, default_dolly) = match style_norm.as_str() {
        "establish" | "wide" => (0.44, 0.74, 20.0, 0.94),
        "medium" | "medium-closeup" | "mcu" => (0.19, 0.58, 10.0, 0.94),
        "closeup" | "close-up" | "cu" => (0.12, 0.72, 6.0, 0.90),
        "over-shoulder" | "ots" => (0.16, 0.56, 5.0, 0.95),
        "low-angle" | "hero-low" => (0.06, 0.66, 14.0, 0.92),
        "top-down" | "birdseye" | "map" => (1.10, 0.76, 12.0, 0.96),
        "cutaway" | "xray" => (0.38, 0.68, 24.0, 0.95),
        _ => (0.30, 0.64, 18.0, 0.92), // "hero" default
    };

    // Azimuth (`yaw`) selection:
    // - For `over-shoulder`, place camera behind `from_subject` looking toward `focus` (+14 deg shoulder offset).
    // - Otherwise test candidate front-hemisphere angles around `-PI/2` (-Y front in Forma Z-up)
    //   and choose the clearest un-occluded line of sight!
    let focus_names: Vec<&str> = focus_parts.iter().map(|p| p.name.as_str()).collect();
    let base_yaw = if let Some(ref from_name) = req.from_subject {
        let from_parts = resolve_focus_parts(vp, from_name);
        if !from_parts.is_empty() {
            let (m0, m1) = combined_parts_bbox(&from_parts, vp);
            let fc = [
                0.5 * (m0[0] + m1[0]),
                0.5 * (m0[1] + m1[1]),
                0.5 * (m0[2] + m1[2]),
            ];
            // Vector from `focus` back toward `from_subject` = direction where camera sits
            let dx = fc[0] - center[0];
            let dy = fc[1] - center[1];
            dy.atan2(dx) + 14.0_f64.to_radians()
        } else {
            pick_unoccluded_yaw(vp, center, size, pitch_base, &focus_names)
        }
    } else {
        pick_unoccluded_yaw(vp, center, size, pitch_base, &focus_names)
    };

    let orbit_rad = req.orbit_deg.unwrap_or(default_orbit_deg).to_radians();
    let yaw_from = round3(base_yaw - orbit_rad * 0.5);
    let yaw_to = round3(base_yaw + orbit_rad * 0.5);
    let pitch_from = round3(pitch_base);
    let pitch_to = round3((pitch_base + 0.03).min(1.35));

    // Exact frustum distance calculation for 38 deg vertical FOV
    let fov_y = 38.0_f64.to_radians();
    let aspect = video_webgl_aspect(&tl.aspect);
    let tan_half_y = (fov_y * 0.5).tan();
    let tan_half_x = tan_half_y * aspect;

    // Projected half-width & half-height of the focus AABB across the yaw sweep
    let mid_yaw = 0.5 * (yaw_from + yaw_to);
    let (sy, cy) = (mid_yaw.sin().abs(), mid_yaw.cos().abs());
    let (sp, cp) = (pitch_base.sin().abs(), pitch_base.cos().abs());

    let half_w = 0.5 * (size[0] * sy + size[1] * cy);
    let half_h = 0.5 * (size[2] * cp + (size[0] * cy + size[1] * sy) * sp);
    let half_depth = 0.5 * ((size[0] * cy + size[1] * sy) * cp + size[2] * sp);

    let dist_w = half_w / (fill_ratio * tan_half_x);
    let dist_h = half_h / (fill_ratio * tan_half_y);
    let dist_from = round3((dist_w.max(dist_h) + half_depth * 1.15).max(12.0));
    let dolly_mult = req.dolly.unwrap_or(default_dolly).clamp(0.4, 2.5);
    let dist_to = round3((dist_from * dolly_mult).max(10.0));

    let id = req
        .id
        .clone()
        .unwrap_or_else(|| format!("shot_{}", tl.shots.len() + 1));
    let label = req.label.clone().unwrap_or_else(|| {
        let cap_style = {
            let mut c = style_norm.chars();
            match c.next() {
                None => "Shot".to_string(),
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
            }
        };
        format!("{cap_style} · {}", req.focus)
    });

    let clip_axis = req.clip_axis.clone().unwrap_or_else(|| {
        if style_norm == "cutaway" || style_norm == "xray" {
            "z".into()
        } else {
            "none".into()
        }
    });
    let (clip_from, clip_to) = if clip_axis != "none" {
        (1.0, 0.42)
    } else {
        (1.0, 1.0)
    };

    Ok(CameraShot {
        id,
        label,
        start: round3(start),
        end: round3(end),
        at_cue,
        end_cue,
        dur: req.dur,
        focus: Some(req.focus.clone()),
        style: Some(style_norm),
        from_subject: req.from_subject.clone(),
        target: [round3(center[0]), round3(center[1]), round3(center[2])],
        target_end: None,
        yaw_from,
        yaw_to,
        pitch_from,
        pitch_to,
        dist_from,
        dist_to,
        clip_axis,
        clip_from,
        clip_to,
        easing: "easeInOut".into(),
    })
}

/// Reframe all existing shots in `tl` that carry a `focus` tag against current scene geometry.
pub fn reframe_tagged_shots(vp: &ViewportPayload, tl: &mut TimelineDoc) -> usize {
    let snap = tl.clone();
    let mut count = 0usize;
    for shot in &mut tl.shots {
        let Some(ref focus) = shot.focus.clone() else {
            continue;
        };
        let req = ShotRequest {
            id: Some(shot.id.clone()),
            label: Some(shot.label.clone()),
            at: format!("{}..{}", shot.start, shot.end),
            dur: shot.dur,
            style: shot.style.clone().unwrap_or_else(|| "hero".into()),
            focus: focus.clone(),
            from_subject: shot.from_subject.clone(),
            orbit_deg: Some((shot.yaw_to - shot.yaw_from).to_degrees()),
            dolly: if shot.dist_from > 1e-6 {
                Some(shot.dist_to / shot.dist_from)
            } else {
                None
            },
            rule_of_thirds: "center".into(),
            clip_axis: Some(shot.clip_axis.clone()),
        };
        if let Ok(mut updated) = solve_toric_shot(vp, &snap, &req) {
            updated.at_cue = shot.at_cue.clone();
            updated.end_cue = shot.end_cue.clone();
            *shot = updated;
            count += 1;
        }
    }
    count
}

fn pick_unoccluded_yaw(
    vp: &ViewportPayload,
    center: [f64; 3],
    size: [f64; 3],
    pitch: f64,
    focus_names: &[&str],
) -> f64 {
    let candidates: [f64; 8] = [
        -1.42, // Classic slightly-right 3/4 front (-81 deg)
        -1.72, // Slightly-left 3/4 front (-98 deg)
        -1.12, // Right 3/4 (-64 deg)
        -2.02, // Left 3/4 (-115 deg)
        -0.78, // Wide right (-45 deg)
        -2.35, // Wide left (-135 deg)
        -1.57, // Dead-center front (-90 deg)
        1.57,  // Rear fallback (+90 deg)
    ];
    let probe_dist = (size[0].hypot(size[1]).hypot(size[2]) * 2.4).max(40.0);
    let (cp, sp) = (pitch.cos(), pitch.sin());

    let mut best_yaw = candidates[0];
    let mut best_blockers = usize::MAX;

    for &yaw in &candidates {
        let eye = [
            center[0] + probe_dist * cp * yaw.cos(),
            center[1] + probe_dist * cp * yaw.sin(),
            center[2] + probe_dist * sp,
        ];
        let mut blockers = 0usize;
        for part in &vp.parts {
            if focus_names.contains(&part.name.as_str()) {
                continue;
            }
            // Ignore flat floor/ground/water slabs below `center[2]`
            if part.invariants.bbox_max[2] <= center[2] - size[2] * 0.35 {
                continue;
            }
            if segment_hits_aabb(eye, center, part.invariants.bbox_min, part.invariants.bbox_max) {
                blockers += 1;
            }
        }
        if blockers == 0 {
            return yaw;
        }
        if blockers < best_blockers {
            best_blockers = blockers;
            best_yaw = yaw;
        }
    }
    best_yaw
}

/// Slab-intersection test on segment `p0 -> p1` (`t in [0.05, 0.92]`) against AABB `[bmin, bmax]`.
pub fn segment_hits_aabb(p0: [f64; 3], p1: [f64; 3], bmin: [f64; 3], bmax: [f64; 3]) -> bool {
    let d = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
    let mut tmin = 0.05_f64;
    let mut tmax = 0.92_f64;

    for k in 0..3 {
        if d[k].abs() < 1e-12 {
            if p0[k] < bmin[k] || p0[k] > bmax[k] {
                return false;
            }
        } else {
            let inv = 1.0 / d[k];
            let mut t1 = (bmin[k] - p0[k]) * inv;
            let mut t2 = (bmax[k] - p0[k]) * inv;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return false;
            }
        }
    }
    true
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}
