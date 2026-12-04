//! Pure-Rust 3D Spatial, Physics & Camera Frustum Linter (`forma-studio lint`).
//!
//! Inspired by `hyperframes lint` + `CADCodeVerify` + `SceneCraft`, runs in <30 ms with zero GPU
//! and checks:
//! 1. Mesh manifold invariants (`WT=ok NM=0`)
//! 2. Semantic `@word(...)` / `@cue(...)` trigger resolution & timeline shot coverage
//! 3. Spatial physics: unintended floating objects & deep sibling mesh collisions
//! 4. Camera framing: camera-inside-mesh, 9:16 safe-zone cropping, off-screen focus & raycast occlusion

use crate::director::{combined_parts_bbox, resolve_focus_parts, segment_hits_aabb, video_webgl_aspect};
use crate::project::{evaluate_project, load_manifest};
use crate::timeline::{resolve_timeline_cues, CameraShot, TimelineDoc};
use crate::viewport::{serialize_project_viewport, ViewportPayload};
use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::time::Instant;

#[derive(Debug, Clone, Serialize)]
pub struct LintIssue {
    /// `"error"` | `"warn"` | `"info"`
    pub severity: String,
    /// e.g. `"geometry/manifold"`, `"timeline/cue"`, `"spatial/floating"`, `"camera/safe-zone"`, `"camera/occluded"`
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LintReport {
    pub ok: bool,
    pub errors: usize,
    pub warnings: usize,
    pub elapsed_ms: f64,
    pub parts_checked: usize,
    pub shots_checked: usize,
    pub issues: Vec<LintIssue>,
    pub summary_text: String,
}

pub fn lint_project(root: &Path) -> Result<LintReport, String> {
    let t0 = Instant::now();
    let manifest = load_manifest(root)?;
    let ev = evaluate_project(root, false, None)?;
    let vp = serialize_project_viewport(root, &ev.scene, &manifest);

    // Load raw timeline (before cue auto-patching) so unresolved cues are caught explicitly
    let tl_path = root.join("timeline.json");
    let has_timeline_file = tl_path.is_file();
    let mut tl: TimelineDoc = if has_timeline_file {
        let raw = fs::read_to_string(&tl_path)
            .map_err(|e| format!("failed to read {}: {e}", tl_path.display()))?;
        serde_json::from_str(&raw).map_err(|e| format!("invalid timeline.json: {e}"))?
    } else {
        TimelineDoc::default()
    };

    let mut issues = Vec::new();

    // 1. Geometry & Manifold Check
    for p in &vp.parts {
        if !p.invariants.watertight || p.invariants.non_manifold_edges > 0 {
            issues.push(LintIssue {
                severity: "error".into(),
                code: "geometry/manifold".into(),
                message: format!(
                    "part '{}' is non-manifold (WT={} NM={} B={})",
                    p.name,
                    p.invariants.watertight,
                    p.invariants.non_manifold_edges,
                    p.invariants.boundary_edges
                ),
                time_sec: None,
                target: Some(p.name.clone()),
                hint: Some("Make cutting primitives slightly oversize to avoid grazing coplanar caps.".into()),
            });
        }
    }

    // 2. Cue Resolution & Timeline Coverage Check (when timeline.json is present)
    if has_timeline_file {
        let cue_rep = resolve_timeline_cues(&mut tl);
        for err in cue_rep.unresolved {
            issues.push(LintIssue {
                severity: "error".into(),
                code: "timeline/cue".into(),
                message: format!("unresolved cue trigger: {err}"),
                time_sec: None,
                target: None,
                hint: Some("Run `forma-studio tts` to populate word timings or check spelling inside @word('...').".into()),
            });
        }
        lint_timeline_coverage(&tl, &mut issues);
        lint_camera_shots(&vp, &tl, &mut issues);
    }

    // 3. Spatial Physics: Floating Objects & Unintended Deep Penetrations
    lint_spatial_physics(&vp, if has_timeline_file { Some(&tl) } else { None }, &mut issues);

    let errors = issues.iter().filter(|i| i.severity == "error").count();
    let warnings = issues.iter().filter(|i| i.severity == "warn").count();
    let elapsed_ms = (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
    let shots_checked = if has_timeline_file { tl.shots.len() } else { 0 };

    let status = if errors > 0 {
        "FAIL"
    } else if warnings > 0 {
        "WARN"
    } else {
        "OK"
    };

    let mut lines = vec![format!(
        "{status} [{elapsed_ms:.2}ms] parts={} shots={} errors={errors} warnings={warnings}",
        vp.parts.len(),
        shots_checked
    )];
    for iss in &issues {
        let tag = match iss.severity.as_str() {
            "error" => "ERR ",
            "warn" => "WARN",
            _ => "INFO",
        };
        let t_str = iss
            .time_sec
            .map(|t| format!(" @{t:.2}s"))
            .unwrap_or_default();
        lines.push(format!("  [{tag}] {}{t_str}: {}", iss.code, iss.message));
        if let Some(ref h) = iss.hint {
            lines.push(format!("         hint: {h}"));
        }
    }

    Ok(LintReport {
        ok: errors == 0,
        errors,
        warnings,
        elapsed_ms,
        parts_checked: vp.parts.len(),
        shots_checked,
        issues,
        summary_text: lines.join("\n"),
    })
}

fn lint_timeline_coverage(tl: &TimelineDoc, issues: &mut Vec<LintIssue>) {
    if tl.shots.is_empty() {
        issues.push(LintIssue {
            severity: "warn".into(),
            code: "timeline/no-shots".into(),
            message: "timeline.json has 0 camera shots (falling back to default turntable)".into(),
            time_sec: Some(0.0),
            target: None,
            hint: Some("Add framed shots with `forma-studio shot add --style hero --focus all --at 0..4`.".into()),
        });
        return;
    }

    let mut sorted = tl.shots.clone();
    sorted.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap_or(std::cmp::Ordering::Equal));

    if sorted[0].start > 0.5 {
        issues.push(LintIssue {
            severity: "warn".into(),
            code: "timeline/gap".into(),
            message: format!(
                "first camera shot '{}' starts at {:.2}s (leaving 0.00s..{:.2}s uncovered)",
                sorted[0].id, sorted[0].start, sorted[0].start
            ),
            time_sec: Some(0.0),
            target: Some(sorted[0].id.clone()),
            hint: None,
        });
    }

    for pair in sorted.windows(2) {
        let gap = pair[1].start - pair[0].end;
        if gap > 0.5 {
            issues.push(LintIssue {
                severity: "warn".into(),
                code: "timeline/gap".into(),
                message: format!(
                    "uncovered {:.2}s camera gap between '{}' ({:.2}s) and '{}' ({:.2}s)",
                    gap, pair[0].id, pair[0].end, pair[1].id, pair[1].start
                ),
                time_sec: Some(pair[0].end),
                target: Some(pair[1].id.clone()),
                hint: None,
            });
        }
    }

    let last_end = sorted.iter().map(|s| s.end).fold(0.0_f64, f64::max);
    if tl.duration - last_end > 0.75 {
        issues.push(LintIssue {
            severity: "warn".into(),
            code: "timeline/gap".into(),
            message: format!(
                "shots end at {:.2}s while timeline duration is {:.2}s",
                last_end, tl.duration
            ),
            time_sec: Some(last_end),
            target: None,
            hint: None,
        });
    }
}

fn lint_spatial_physics(
    vp: &ViewportPayload,
    tl: Option<&TimelineDoc>,
    issues: &mut Vec<LintIssue>,
) {
    if vp.parts.len() < 2 {
        return;
    }
    let scene_h = (vp.bbox_max[2] - vp.bbox_min[2]).max(1.0);
    let floor_z = vp.bbox_min[2];
    let float_tol = (scene_h * 0.08).max(1.5);

    // Parts intentionally suspended (children in rig, or animated via hover/spin/pop_in/explode_z, or named ring/core/visor/eyes/tube/lid)
    let mut exempt_floating: HashSet<String> = HashSet::new();
    let mut rig_pairs: HashSet<(String, String)> = HashSet::new();
    if let Some(doc) = tl {
        for r in &doc.rig {
            if let Some(ref par) = r.parent {
                exempt_floating.insert(r.part.clone());
                rig_pairs.insert((r.part.clone(), par.clone()));
                rig_pairs.insert((par.clone(), r.part.clone()));
            }
            if r.role != "root" && r.role != "leg_l" && r.role != "leg_r" && !r.role.is_empty() {
                exempt_floating.insert(r.part.clone());
            }
        }
        for a in &doc.animations {
            if matches!(a.action.as_str(), "hover" | "explode_z" | "keyframe") {
                exempt_floating.insert(a.target.clone());
            }
        }
    }

    for p in &vp.parts {
        let nl = p.name.to_lowercase();
        let structural_attachment = nl.contains("head")
            || nl.contains("arm")
            || nl.contains("torso")
            || nl.contains("visor")
            || nl.contains("eye")
            || nl.contains("tie")
            || nl.contains("ring")
            || nl.contains("core")
            || nl.contains("lid")
            || nl.contains("cap")
            || nl.contains("knob")
            || nl.contains("control")
            || nl.contains("meter");
        if exempt_floating.contains(&p.name) || structural_attachment {
            continue;
        }
        let z_min = p.invariants.bbox_min[2];
        if z_min <= floor_z + float_tol {
            continue;
        }

        // Check if any supporting object sits directly beneath `p`'s XY footprint
        let mut nearest_gap = z_min - floor_z;
        let mut nearest_name = "ground_plane".to_string();
        let mut supported = false;

        for other in &vp.parts {
            if other.name == p.name {
                continue;
            }
            if !xy_footprints_overlap(
                p.invariants.bbox_min,
                p.invariants.bbox_max,
                other.invariants.bbox_min,
                other.invariants.bbox_max,
            ) {
                continue;
            }
            let top_z = other.invariants.bbox_max[2];
            // Resting on or embedded in `other`
            if z_min >= other.invariants.bbox_min[2] - 1e-3 && (z_min - top_z) <= float_tol {
                supported = true;
                break;
            }
            if top_z < z_min && (z_min - top_z) < nearest_gap {
                nearest_gap = z_min - top_z;
                nearest_name = other.name.clone();
            }
        }

        if !supported {
            issues.push(LintIssue {
                severity: "warn".into(),
                code: "spatial/floating".into(),
                message: format!(
                    "part '{}' floats {:.2}{} above '{}' (z_min={:.2})",
                    p.name, nearest_gap, vp.unit, nearest_name, z_min
                ),
                time_sec: None,
                target: Some(p.name.clone()),
                hint: Some(format!(
                    "Ground with `| on({nearest_name})` / `z0=0`, or add a `hover` animation if intentional."
                )),
            });
        }
    }

    // Sibling severe AABB penetration check (ignores stage/water/chassis containers and rig joints)
    for i in 0..vp.parts.len() {
        for j in (i + 1)..vp.parts.len() {
            let a = &vp.parts[i];
            let b = &vp.parts[j];
            if rig_pairs.contains(&(a.name.clone(), b.name.clone())) || shares_rig_prefix(&a.name, &b.name) {
                continue;
            }
            if is_environment_base(&a.name) || is_environment_base(&b.name) {
                continue;
            }
            let ox = (a.invariants.bbox_max[0].min(b.invariants.bbox_max[0])
                - a.invariants.bbox_min[0].max(b.invariants.bbox_min[0]))
            .max(0.0);
            let oy = (a.invariants.bbox_max[1].min(b.invariants.bbox_max[1])
                - a.invariants.bbox_min[1].max(b.invariants.bbox_min[1]))
            .max(0.0);
            let oz = (a.invariants.bbox_max[2].min(b.invariants.bbox_max[2])
                - a.invariants.bbox_min[2].max(b.invariants.bbox_min[2]))
            .max(0.0);
            if ox <= 0.0 || oy <= 0.0 || oz <= 0.0 {
                continue;
            }
            let min_vol = (a.invariants.size[0] * a.invariants.size[1] * a.invariants.size[2])
                .min(b.invariants.size[0] * b.invariants.size[1] * b.invariants.size[2])
                .max(1e-6);
            let inter_vol = ox * oy * oz;
            if inter_vol / min_vol > 0.45 {
                issues.push(LintIssue {
                    severity: "warn".into(),
                    code: "spatial/collision".into(),
                    message: format!(
                        "parts '{}' and '{}' overlap by {:.0}% of smaller bounding volume ([{:.1}, {:.1}, {:.1}])",
                        a.name,
                        b.name,
                        (inter_vol / min_vol) * 100.0,
                        ox,
                        oy,
                        oz
                    ),
                    time_sec: None,
                    target: Some(format!("{},{}", a.name, b.name)),
                    hint: Some("Check placement offsets or run `clearance(part_a, part_b)` in assembly.forma.".into()),
                });
            }
        }
    }
}

fn lint_camera_shots(vp: &ViewportPayload, tl: &TimelineDoc, issues: &mut Vec<LintIssue>) {
    if vp.parts.is_empty() {
        return;
    }
    let aspect = video_webgl_aspect(&tl.aspect);
    let fov_y = 38.0_f64.to_radians();

    for shot in &tl.shots {
        let dur = (shot.end - shot.start).max(0.001);
        for &u_raw in &[0.15_f64, 0.50, 0.85] {
            let t = shot.start + dur * u_raw;
            let u = ease_val(&shot.easing, u_raw);
            let cam = eval_shot_camera(shot, u);

            // Check if camera eye sits inside any solid non-environment mesh AABB
            for p in &vp.parts {
                if point_in_aabb(cam.eye, p.invariants.bbox_min, p.invariants.bbox_max) {
                    issues.push(LintIssue {
                        severity: "error".into(),
                        code: "camera/inside-mesh".into(),
                        message: format!(
                            "shot '{}' camera eye [{:.1},{:.1},{:.1}] clips inside part '{}'",
                            shot.id, cam.eye[0], cam.eye[1], cam.eye[2], p.name
                        ),
                        time_sec: Some(t),
                        target: Some(shot.id.clone()),
                        hint: Some(format!(
                            "Increase `dist_from`/`dist_to` or re-solve via `forma-studio shot add --id {} --focus ...`.",
                            shot.id
                        )),
                    });
                    break;
                }
            }

            // If shot declares a semantic `focus`, verify frustum safe-zone & line-of-sight occlusion!
            if let Some(ref focus) = shot.focus {
                let focus_parts = resolve_focus_parts(vp, focus);
                if focus_parts.is_empty() {
                    if (u_raw - 0.15).abs() < 1e-6 {
                        issues.push(LintIssue {
                            severity: "warn".into(),
                            code: "camera/missing-focus".into(),
                            message: format!(
                                "shot '{}' references focus '{}' which matches 0 parts",
                                shot.id, focus
                            ),
                            time_sec: Some(shot.start),
                            target: Some(shot.id.clone()),
                            hint: None,
                        });
                    }
                    continue;
                }

                let (f_min, f_max) = combined_parts_bbox(&focus_parts, vp);
                let f_center = [
                    0.5 * (f_min[0] + f_max[0]),
                    0.5 * (f_min[1] + f_max[1]),
                    0.5 * (f_min[2] + f_max[2]),
                ];

                if let Some((ndc_x, ndc_y)) = project_point_ndc(f_center, &cam, fov_y, aspect) {
                    if ndc_x.abs() > 1.02 || ndc_y.abs() > 1.02 {
                        issues.push(LintIssue {
                            severity: "error".into(),
                            code: "camera/off-screen".into(),
                            message: format!(
                                "shot '{}' focus '{}' center projects outside viewport (ndc=[{:.2}, {:.2}])",
                                shot.id, focus, ndc_x, ndc_y
                            ),
                            time_sec: Some(t),
                            target: Some(shot.id.clone()),
                            hint: Some("Run `forma-studio shot reframe` to auto-center and fit focus targets.".into()),
                        });
                        break;
                    } else if ndc_x.abs() > 0.88 || ndc_y.abs() > 0.88 {
                        issues.push(LintIssue {
                            severity: "warn".into(),
                            code: "camera/safe-zone".into(),
                            message: format!(
                                "shot '{}' focus '{}' is near viewport edge / UI chrome (ndc=[{:.2}, {:.2}])",
                                shot.id, focus, ndc_x, ndc_y
                            ),
                            time_sec: Some(t),
                            target: Some(shot.id.clone()),
                            hint: Some("Run `forma-studio shot reframe` to bring subject inside the 9:16 safe zone.".into()),
                        });
                        break;
                    }
                } else {
                    issues.push(LintIssue {
                        severity: "error".into(),
                        code: "camera/behind-lens".into(),
                        message: format!("shot '{}' focus '{}' is behind the camera plane", shot.id, focus),
                        time_sec: Some(t),
                        target: Some(shot.id.clone()),
                        hint: None,
                    });
                    break;
                }

                // Line-of-sight occlusion check at midpoint (`u_raw == 0.50`)
                if (u_raw - 0.50).abs() < 1e-6 && !focus.eq_ignore_ascii_case("all") {
                    let focus_names: Vec<&str> = focus_parts.iter().map(|p| p.name.as_str()).collect();
                    let from_ref = shot.from_subject.as_deref().unwrap_or("");
                    let dx = (f_max[0] - f_min[0]) * 0.22;
                    let dy = (f_max[1] - f_min[1]) * 0.22;
                    let dz = (f_max[2] - f_min[2]) * 0.22;
                    let samples = [
                        f_center,
                        [f_center[0] - dx, f_center[1], f_center[2] + dz],
                        [f_center[0] + dx, f_center[1], f_center[2] + dz],
                        [f_center[0], f_center[1] - dy, f_center[2] - dz],
                        [f_center[0], f_center[1] + dy, f_center[2] - dz],
                    ];
                    let mut occluder_name: Option<String> = None;
                    let mut blocked = 0usize;
                    for sp in &samples {
                        for p in &vp.parts {
                            if focus_names.contains(&p.name.as_str())
                                || (!from_ref.is_empty() && p.name.starts_with(from_ref))
                                || is_environment_base(&p.name)
                            {
                                continue;
                            }
                            if segment_hits_aabb(cam.eye, *sp, p.invariants.bbox_min, p.invariants.bbox_max)
                                && ray_hits_part_triangles(cam.eye, *sp, p)
                            {
                                blocked += 1;
                                occluder_name = Some(p.name.clone());
                                break;
                            }
                        }
                    }
                    if blocked >= 4 {
                        issues.push(LintIssue {
                            severity: "warn".into(),
                            code: "camera/occluded".into(),
                            message: format!(
                                "shot '{}' focus '{}' is occluded ({}/5 sightlines) by '{}'",
                                shot.id,
                                focus,
                                blocked,
                                occluder_name.unwrap_or_else(|| "foreground object".into())
                            ),
                            time_sec: Some(t),
                            target: Some(shot.id.clone()),
                            hint: Some("Run `forma-studio shot reframe` to pick an un-occluded camera azimuth.".into()),
                        });
                    }
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct EvalCamera {
    pub eye: [f64; 3],
    pub target: [f64; 3],
}

pub fn ease_val(kind: &str, u: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    match kind {
        "linear" => u,
        "easeOut" => 1.0 - (1.0 - u).powi(3),
        _ => {
            if u < 0.5 {
                4.0 * u * u * u
            } else {
                1.0 - (-2.0 * u + 2.0).powi(3) / 2.0
            }
        }
    }
}

pub fn eval_shot_camera(shot: &CameraShot, u: f64) -> EvalCamera {
    let tend = shot.target_end.unwrap_or(shot.target);
    let target = [
        shot.target[0] + (tend[0] - shot.target[0]) * u,
        shot.target[1] + (tend[1] - shot.target[1]) * u,
        shot.target[2] + (tend[2] - shot.target[2]) * u,
    ];
    let yaw = shot.yaw_from + (shot.yaw_to - shot.yaw_from) * u;
    let pitch = shot.pitch_from + (shot.pitch_to - shot.pitch_from) * u;
    let dist = shot.dist_from + (shot.dist_to - shot.dist_from) * u;
    let (cp, sp) = (pitch.cos(), pitch.sin());
    let (cy, sy) = (yaw.cos(), yaw.sin());
    let eye = [
        target[0] + dist * cp * cy,
        target[1] + dist * cp * sy,
        target[2] + dist * sp,
    ];
    EvalCamera { eye, target }
}

pub fn project_point_ndc(
    pt: [f64; 3],
    cam: &EvalCamera,
    fov_y_rad: f64,
    aspect: f64,
) -> Option<(f64, f64)> {
    let fwd = norm3([
        cam.target[0] - cam.eye[0],
        cam.target[1] - cam.eye[1],
        cam.target[2] - cam.eye[2],
    ]);
    let up_world = [0.0, 0.0, 1.0];
    let right = norm3(cross3(fwd, up_world));
    let up = cross3(right, fwd);

    let rel = [pt[0] - cam.eye[0], pt[1] - cam.eye[1], pt[2] - cam.eye[2]];
    let z_cam = dot3(rel, fwd);
    if z_cam <= 0.05 {
        return None;
    }
    let x_cam = dot3(rel, right);
    let y_cam = dot3(rel, up);
    let f = 1.0 / (fov_y_rad * 0.5).tan();
    let ndc_x = (x_cam * (f / aspect)) / z_cam;
    let ndc_y = (y_cam * f) / z_cam;
    Some((ndc_x, ndc_y))
}

/// Exact Möller–Trumbore ray-triangle occlusion test along `p0 -> p1` (`t in (0.03, 0.96)`).
fn ray_hits_part_triangles(p0: [f64; 3], p1: [f64; 3], part: &crate::viewport::ViewportPart) -> bool {
    let dir = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
    for tri in part.positions.chunks_exact(9) {
        let v0 = [tri[0] as f64, tri[1] as f64, tri[2] as f64];
        let v1 = [tri[3] as f64, tri[4] as f64, tri[5] as f64];
        let v2 = [tri[6] as f64, tri[7] as f64, tri[8] as f64];
        let e1 = [v1[0] - v0[0], v1[1] - v0[1], v1[2] - v0[2]];
        let e2 = [v2[0] - v0[0], v2[1] - v0[1], v2[2] - v0[2]];
        let h = cross3(dir, e2);
        let a = dot3(e1, h);
        if a.abs() < 1e-9 {
            continue;
        }
        let f = 1.0 / a;
        let s = [p0[0] - v0[0], p0[1] - v0[1], p0[2] - v0[2]];
        let u = f * dot3(s, h);
        if !(0.0..=1.0).contains(&u) {
            continue;
        }
        let q = cross3(s, e1);
        let v = f * dot3(dir, q);
        if v < 0.0 || u + v > 1.0 {
            continue;
        }
        let t = f * dot3(e2, q);
        if t > 0.03 && t < 0.96 {
            return true;
        }
    }
    false
}

fn xy_footprints_overlap(a_min: [f64; 3], a_max: [f64; 3], b_min: [f64; 3], b_max: [f64; 3]) -> bool {
    a_min[0] <= b_max[0] && a_max[0] >= b_min[0] && a_min[1] <= b_max[1] && a_max[1] >= b_min[1]
}

fn point_in_aabb(p: [f64; 3], mn: [f64; 3], mx: [f64; 3]) -> bool {
    p[0] > mn[0] && p[0] < mx[0] && p[1] > mn[1] && p[1] < mx[1] && p[2] > mn[2] && p[2] < mx[2]
}

fn shares_rig_prefix(a: &str, b: &str) -> bool {
    let pa = a.split('_').next().unwrap_or("");
    let pb = b.split('_').next().unwrap_or("");
    !pa.is_empty() && pa.len() >= 3 && pa == pb
}

fn is_environment_base(name: &str) -> bool {
    let nl = name.to_lowercase();
    nl.contains("stage")
        || nl.contains("podium")
        || nl.contains("water")
        || nl.contains("floor")
        || nl.contains("ground")
        || nl.contains("coast")
        || nl.contains("chassis")
        || nl.contains("housing")
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm3(v: [f64; 3]) -> [f64; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 1e-12 {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        [0.0, 1.0, 0.0]
    }
}
