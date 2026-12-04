//! Zero-GPU Pure-Rust Contact-Sheet Snapshot Renderer (`forma-studio snapshot`).
//!
//! Inspired by HyperFrames' `snapshot-contactSheet` + `CADCodeVerify`, rasterizes an `N × M`
//! multi-timestamp storyboard grid PNG (with shot cameras, part animations, 9:16 safe-zone guides,
//! and burned-in timecode stamps) in ~25 ms on CPU so VLMs and humans can review an entire 3D video
//! in a single image.

use crate::lint::{ease_val, eval_shot_camera, EvalCamera};
use crate::project::{evaluate_project, load_manifest};
use crate::timeline::{load_timeline, PartAnimation, TimelineDoc};
use crate::viewport::{serialize_project_viewport, ViewportPayload};
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct SnapshotOptions {
    pub cols: usize,
    pub rows: usize,
    pub tile_w: usize,
    pub timestamps: Vec<f64>,
    pub safe_zones: bool,
}

impl Default for SnapshotOptions {
    fn default() -> Self {
        Self {
            cols: 4,
            rows: 3,
            tile_w: 270,
            timestamps: Vec::new(),
            safe_zones: true,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SnapshotResult {
    pub width: usize,
    pub height: usize,
    pub tiles: usize,
    pub timestamps: Vec<f64>,
    pub bytes: usize,
    pub elapsed_ms: f64,
}

pub fn render_contact_sheet_png(
    root: &Path,
    opts: &SnapshotOptions,
) -> Result<(Vec<u8>, SnapshotResult), String> {
    let t0 = Instant::now();
    let manifest = load_manifest(root)?;
    let ev = evaluate_project(root, false, None)?;
    let vp = serialize_project_viewport(root, &ev.scene, &manifest);
    let tl = load_timeline(root);

    let cols = opts.cols.clamp(1, 8);
    let rows = opts.rows.clamp(1, 8);
    let total_tiles = if opts.timestamps.is_empty() {
        cols * rows
    } else {
        opts.timestamps.len()
    };
    let rows_actual = if opts.timestamps.is_empty() {
        rows
    } else {
        total_tiles.div_ceil(cols)
    };

    let tile_w = opts.tile_w.clamp(120, 720);
    let tile_h = match tl.aspect.as_str() {
        "16:9" => (tile_w * 9) / 16,
        "1:1" => tile_w,
        _ => (tile_w * 16) / 9,
    }
    .max(90);

    let pad = 4usize;
    let canvas_w = cols * tile_w + (cols + 1) * pad;
    let canvas_h = rows_actual * tile_h + (rows_actual + 1) * pad;
    let mut canvas_rgb = vec![8u8; canvas_w * canvas_h * 3];

    let dur = tl.duration.max(0.5);
    let times: Vec<f64> = if !opts.timestamps.is_empty() {
        opts.timestamps.clone()
    } else if total_tiles == 1 {
        vec![dur * 0.35]
    } else {
        (0..total_tiles)
            .map(|i| {
                // Sample slightly inside start/end (`[0.02..0.97] * dur`) so pop-ins & finales show clearly
                let u = 0.02 + 0.95 * (i as f64) / ((total_tiles - 1) as f64);
                ((u * dur) * 100.0).round() / 100.0
            })
            .collect()
    };

    for (idx, &t) in times.iter().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let x0 = pad + col * (tile_w + pad);
        let y0 = pad + row * (tile_h + pad);

        let tile_rgb = render_single_tile(&vp, &tl, t, tile_w, tile_h, opts.safe_zones);
        for ty in 0..tile_h {
            let dst_row = ((y0 + ty) * canvas_w + x0) * 3;
            let src_row = (ty * tile_w) * 3;
            canvas_rgb[dst_row..dst_row + tile_w * 3]
                .copy_from_slice(&tile_rgb[src_row..src_row + tile_w * 3]);
        }
    }

    let png_bytes = encode_rgb_png(canvas_w as u32, canvas_h as u32, &canvas_rgb);
    let elapsed_ms = (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
    let res = SnapshotResult {
        width: canvas_w,
        height: canvas_h,
        tiles: times.len(),
        timestamps: times,
        bytes: png_bytes.len(),
        elapsed_ms,
    };
    Ok((png_bytes, res))
}

pub fn save_contact_sheet_png(
    root: &Path,
    out_path: &Path,
    opts: &SnapshotOptions,
) -> Result<SnapshotResult, String> {
    let (bytes, res) = render_contact_sheet_png(root, opts)?;
    if let Some(p) = out_path.parent() {
        if !p.as_os_str().is_empty() {
            fs::create_dir_all(p).map_err(|e| format!("create dir: {e}"))?;
        }
    }
    fs::write(out_path, &bytes)
        .map_err(|e| format!("failed to write {}: {e}", out_path.display()))?;
    Ok(res)
}

// ============================================================================
// Per-Tile Software 3D Z-Buffer Rasterizer + Safe-Zone & Timecode HUD
// ============================================================================

fn render_single_tile(
    vp: &ViewportPayload,
    tl: &TimelineDoc,
    t: f64,
    w: usize,
    h: usize,
    draw_safe_zones: bool,
) -> Vec<u8> {
    let mut rgb = vec![0u8; w * h * 3];
    let mut zbuf = vec![f32::INFINITY; w * h];

    // Studio obsidian gradient backdrop
    for y in 0..h {
        let v = y as f32 / (h.max(1) as f32);
        let r = (12.0 - 7.0 * v) as u8;
        let g = (22.0 - 13.0 * v) as u8;
        let b = (42.0 - 25.0 * v) as u8;
        for x in 0..w {
            let o = (y * w + x) * 3;
            rgb[o] = r;
            rgb[o + 1] = g;
            rgb[o + 2] = b;
        }
    }

    // Active shot lookup (matches studio.html)
    let active_shot = tl
        .shots
        .iter()
        .find(|s| t >= s.start && t <= s.end)
        .or_else(|| tl.shots.last());

    let (cam, shot_badge, clip_axis, clip_norm) = if let Some(s) = active_shot {
        let sdur = (s.end - s.start).max(0.001);
        let u = ease_val(&s.easing, (t - s.start) / sdur);
        let c = eval_shot_camera(s, u);
        let cn = s.clip_from + (s.clip_to - s.clip_from) * u;
        (c, s.id.clone(), s.clip_axis.as_str(), cn)
    } else {
        let ctr = [
            0.5 * (vp.bbox_min[0] + vp.bbox_max[0]),
            0.5 * (vp.bbox_min[1] + vp.bbox_max[1]),
            0.5 * (vp.bbox_min[2] + vp.bbox_max[2]),
        ];
        let diag = ((vp.bbox_max[0] - vp.bbox_min[0]).powi(2)
            + (vp.bbox_max[1] - vp.bbox_min[1]).powi(2)
            + (vp.bbox_max[2] - vp.bbox_min[2]).powi(2))
        .sqrt()
        .max(20.0);
        let yaw = -1.4 + (t / tl.duration.max(1.0)) * std::f64::consts::TAU;
        let pitch = 0.36_f64;
        let dist = diag * 1.65;
        let eye = [
            ctr[0] + dist * pitch.cos() * yaw.cos(),
            ctr[1] + dist * pitch.cos() * yaw.sin(),
            ctr[2] + dist * pitch.sin(),
        ];
        (EvalCamera { eye, target: ctr }, "AUTO".into(), "none", 1.0)
    };

    // Match studio.html 9:16 sub-viewport placement (`y = 125..1165` out of `1920`)
    let (vp_y0, vp_h) = if tl.aspect == "9:16" {
        let y0 = (h * 125) / 1920;
        let vh = ((h * 1040) / 1920).max(1);
        (y0, vh)
    } else {
        (0, h)
    };
    let aspect = w as f64 / (vp_h as f64);
    let fov_y = 38.0_f64.to_radians();
    let f_proj = 1.0 / (fov_y * 0.5).tan();

    let fwd = norm3([
        cam.target[0] - cam.eye[0],
        cam.target[1] - cam.eye[1],
        cam.target[2] - cam.eye[2],
    ]);
    let right = norm3(cross3(fwd, [0.0, 0.0, 1.0]));
    let up = cross3(right, fwd);

    let anim_xforms = eval_part_transforms(&vp, &tl, t);
    let light_dir = norm3([-0.45, -0.65, 0.78]);

    let clip_plane: Option<(usize, f64)> = match clip_axis {
        "x" => Some((0, lerp_clip(vp.bbox_min[0], vp.bbox_max[0], clip_norm))),
        "y" => Some((1, lerp_clip(vp.bbox_min[1], vp.bbox_max[1], clip_norm))),
        "z" => Some((2, lerp_clip(vp.bbox_min[2], vp.bbox_max[2], clip_norm))),
        _ => None,
    };

    for part in &vp.parts {
        let xf = anim_xforms.get(&part.name).copied().unwrap_or_default();
        if xf.scale <= 0.005 {
            continue;
        }
        let tri_count = part.positions.len() / 9;
        for ti in 0..tri_count {
            let p_base = ti * 9;
            let v0 = xf.apply([
                part.positions[p_base] as f64,
                part.positions[p_base + 1] as f64,
                part.positions[p_base + 2] as f64,
            ]);
            let v1 = xf.apply([
                part.positions[p_base + 3] as f64,
                part.positions[p_base + 4] as f64,
                part.positions[p_base + 5] as f64,
            ]);
            let v2 = xf.apply([
                part.positions[p_base + 6] as f64,
                part.positions[p_base + 7] as f64,
                part.positions[p_base + 8] as f64,
            ]);

            if let Some((ax, lim)) = clip_plane {
                if v0[ax] > lim && v1[ax] > lim && v2[ax] > lim {
                    continue;
                }
            }

            let Some(s0) = project_screen(v0, cam.eye, right, up, fwd, f_proj, aspect, w, vp_y0, vp_h) else {
                continue;
            };
            let Some(s1) = project_screen(v1, cam.eye, right, up, fwd, f_proj, aspect, w, vp_y0, vp_h) else {
                continue;
            };
            let Some(s2) = project_screen(v2, cam.eye, right, up, fwd, f_proj, aspect, w, vp_y0, vp_h) else {
                continue;
            };

            let nrm = norm3([
                part.normals.get(p_base).copied().unwrap_or(0.0) as f64,
                part.normals.get(p_base + 1).copied().unwrap_or(0.0) as f64,
                part.normals.get(p_base + 2).copied().unwrap_or(1.0) as f64,
            ]);
            let base_c = [
                part.colors.get(p_base).copied().unwrap_or(0.7),
                part.colors.get(p_base + 1).copied().unwrap_or(0.75),
                part.colors.get(p_base + 2).copied().unwrap_or(0.82),
            ];

            let ndl = dot3(nrm, light_dir).max(0.0) as f32;
            let hemi = (0.38 + 0.22 * (nrm[2] as f32 * 0.5 + 0.5)).clamp(0.2, 0.7);
            let shade = (hemi + 0.68 * ndl).min(1.25);
            let col = [
                (base_c[0] * shade * 255.0).clamp(0.0, 255.0) as u8,
                (base_c[1] * shade * 255.0).clamp(0.0, 255.0) as u8,
                (base_c[2] * shade * 255.0).clamp(0.0, 255.0) as u8,
            ];

            raster_tri(&mut rgb, &mut zbuf, w, h, s0, s1, s2, col);
        }
    }

    // Optional 9:16 Safe-Zone Guides (cyan top/bottom margins + right Shorts action rail)
    if draw_safe_zones && tl.aspect == "9:16" {
        let top_safe = (h * 140) / 1920;
        let bot_safe = (h * 1460) / 1920;
        let right_rail = (w * 920) / 1080;
        draw_dashed_hline(&mut rgb, w, h, top_safe, [56, 189, 248]);
        draw_dashed_hline(&mut rgb, w, h, bot_safe, [251, 191, 36]);
        draw_dashed_vline(&mut rgb, w, h, right_rail, top_safe, bot_safe, [148, 163, 184]);
    }

    // Active caption indicator pill near bottom
    if tl.captions.iter().any(|c| t >= c.start && t <= c.end) {
        let cy = (h * 78) / 100;
        let cw = (w * 68) / 100;
        let cx = (w - cw) / 2;
        fill_rect(&mut rgb, w, h, cx, cy, cw, 10.max(h / 32), [14, 24, 46]);
        fill_rect(&mut rgb, w, h, cx + 4, cy + 3, cw / 3, 4.max(h / 80), [56, 189, 248]);
    }

    // Top-left timecode + shot ID stamp (5x7 bitmap font)
    let label = format!("{:04.1}S {}", t, shot_badge.to_uppercase());
    fill_rect(&mut rgb, w, h, 4, 4, (label.len() * 6 + 8).min(w - 8), 13, [6, 10, 20]);
    draw_text_5x7(&mut rgb, w, h, 8, 7, &label, [224, 242, 254]);

    // Crisp 1px slate border around tile
    draw_rect_border(&mut rgb, w, h, [42, 56, 82]);

    rgb
}

#[derive(Debug, Clone, Copy)]
struct PartXform {
    pivot: [f64; 3],
    offset: [f64; 3],
    rot_z_rad: f64,
    rot_x_rad: f64,
    scale: f64,
}

impl Default for PartXform {
    fn default() -> Self {
        Self {
            pivot: [0.0; 3],
            offset: [0.0; 3],
            rot_z_rad: 0.0,
            rot_x_rad: 0.0,
            scale: 1.0,
        }
    }
}

impl PartXform {
    fn apply(&self, p: [f64; 3]) -> [f64; 3] {
        let mut x = (p[0] - self.pivot[0]) * self.scale;
        let mut y = (p[1] - self.pivot[1]) * self.scale;
        let mut z = (p[2] - self.pivot[2]) * self.scale;
        if self.rot_x_rad.abs() > 1e-6 {
            let (c, s) = (self.rot_x_rad.cos(), self.rot_x_rad.sin());
            let ny = y * c - z * s;
            let nz = y * s + z * c;
            y = ny;
            z = nz;
        }
        if self.rot_z_rad.abs() > 1e-6 {
            let (c, s) = (self.rot_z_rad.cos(), self.rot_z_rad.sin());
            let nx = x * c - y * s;
            let ny = x * s + y * c;
            x = nx;
            y = ny;
        }
        [
            x + self.pivot[0] + self.offset[0],
            y + self.pivot[1] + self.offset[1],
            z + self.pivot[2] + self.offset[2],
        ]
    }
}

fn eval_part_transforms(
    vp: &ViewportPayload,
    tl: &TimelineDoc,
    t: f64,
) -> HashMap<String, PartXform> {
    let mut map: HashMap<String, PartXform> = HashMap::new();
    for p in &vp.parts {
        let mn = p.invariants.bbox_min;
        let mx = p.invariants.bbox_max;
        let piv = tl
            .rig
            .iter()
            .find(|r| r.part == p.name)
            .map(|r| r.pivot)
            .unwrap_or([
                0.5 * (mn[0] + mx[0]),
                0.5 * (mn[1] + mx[1]),
                0.5 * (mn[2] + mx[2]),
            ]);
        map.insert(
            p.name.clone(),
            PartXform {
                pivot: piv,
                ..PartXform::default()
            },
        );
    }

    for a in &tl.animations {
        apply_anim_to_map(vp, a, t, &mut map);
    }
    map
}

fn apply_anim_to_map(
    vp: &ViewportPayload,
    a: &PartAnimation,
    t: f64,
    map: &mut HashMap<String, PartXform>,
) {
    if a.action == "pop_in" && t < a.start {
        if let Some(xf) = map.get_mut(&a.target) {
            xf.scale = 0.0;
        }
        return;
    }
    if t < a.start {
        return;
    }
    let dur = (a.end - a.start).max(0.001);
    let u = ((t - a.start) / dur).clamp(0.0, 1.0);
    let k = a.intensity;

    match a.action.as_str() {
        "spin" if t <= a.end => {
            if let Some(xf) = map.get_mut(&a.target) {
                xf.rot_z_rad += (t - a.start) * 2.2 * k;
            }
        }
        "hover" if t <= a.end => {
            if let Some(xf) = map.get_mut(&a.target) {
                xf.offset[2] += ((t - a.start) * 3.0).sin() * 2.5 * k;
            }
        }
        "pop_in" => {
            if let Some(xf) = map.get_mut(&a.target) {
                xf.scale = if t >= a.end {
                    1.0
                } else {
                    let s = ease_val("easeOut", u);
                    (s * 1.08).min(1.0 + (1.0 - u) * 0.08)
                };
            }
        }
        "explode_z" => {
            if let Some(xf) = map.get_mut(&a.target) {
                xf.offset[2] += ease_val("easeInOut", u) * 24.0 * k;
            }
        }
        "keyframe" => {
            if let Some(xf) = map.get_mut(&a.target) {
                let eu = ease_val("easeInOut", u);
                if let (Some(p0), Some(p1)) = (a.pos_from, a.pos_to) {
                    for idx in 0..3 {
                        xf.offset[idx] += p0[idx] + (p1[idx] - p0[idx]) * eu;
                    }
                }
                if let (Some(r0), Some(r1)) = (a.rot_deg_from, a.rot_deg_to) {
                    xf.rot_x_rad += (r0[0] + (r1[0] - r0[0]) * eu).to_radians();
                    xf.rot_z_rad += (r0[2] + (r1[2] - r0[2]) * eu).to_radians();
                }
                if let (Some(s0), Some(s1)) = (a.scale_from, a.scale_to) {
                    xf.scale *= s0 + (s1 - s0) * eu;
                }
            }
        }
        "wave" | "point_right" | "celebrate" if t <= a.end => {
            for p in &vp.parts {
                if p.name.starts_with(&a.target) && p.name.contains("arm_r") {
                    if let Some(xf) = map.get_mut(&p.name) {
                        xf.rot_x_rad -= 0.75 * k + ((t - a.start) * 6.0).sin() * 0.25;
                    }
                }
            }
        }
        "point_left" if t <= a.end => {
            for p in &vp.parts {
                if p.name.starts_with(&a.target) && p.name.contains("arm_l") {
                    if let Some(xf) = map.get_mut(&p.name) {
                        xf.rot_x_rad -= 0.75 * k;
                    }
                }
            }
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn project_screen(
    pt: [f64; 3],
    eye: [f64; 3],
    right: [f64; 3],
    up: [f64; 3],
    fwd: [f64; 3],
    f_proj: f64,
    aspect: f64,
    w: usize,
    vp_y0: usize,
    vp_h: usize,
) -> Option<[f32; 3]> {
    let rel = [pt[0] - eye[0], pt[1] - eye[1], pt[2] - eye[2]];
    let z = dot3(rel, fwd);
    if z <= 0.1 {
        return None;
    }
    let ndc_x = (dot3(rel, right) * (f_proj / aspect)) / z;
    let ndc_y = (dot3(rel, up) * f_proj) / z;
    let sx = ((ndc_x * 0.5 + 0.5) * (w as f64)) as f32;
    let sy = (vp_y0 as f64 + (0.5 - ndc_y * 0.5) * (vp_h as f64)) as f32;
    Some([sx, sy, z as f32])
}

#[allow(clippy::too_many_arguments)]
fn raster_tri(
    rgb: &mut [u8],
    zbuf: &mut [f32],
    w: usize,
    h: usize,
    p0: [f32; 3],
    p1: [f32; 3],
    p2: [f32; 3],
    col: [u8; 3],
) {
    let area = (p1[0] - p0[0]) * (p2[1] - p0[1]) - (p2[0] - p0[0]) * (p1[1] - p0[1]);
    if area.abs() < 1e-3 {
        return;
    }
    let min_x = p0[0].min(p1[0]).min(p2[0]).floor().max(0.0) as i32;
    let max_x = p0[0].max(p1[0]).max(p2[0]).ceil().min((w - 1) as f32) as i32;
    let min_y = p0[1].min(p1[1]).min(p2[1]).floor().max(0.0) as i32;
    let max_y = p0[1].max(p1[1]).max(p2[1]).ceil().min((h - 1) as f32) as i32;
    if min_x > max_x || min_y > max_y {
        return;
    }

    let inv_area = 1.0 / area;
    for y in min_y..=max_y {
        let py = y as f32 + 0.5;
        for x in min_x..=max_x {
            let px = x as f32 + 0.5;
            let w0 = ((p1[0] - px) * (p2[1] - py) - (p2[0] - px) * (p1[1] - py)) * inv_area;
            let w1 = ((p2[0] - px) * (p0[1] - py) - (p0[0] - px) * (p2[1] - py)) * inv_area;
            let w2 = 1.0 - w0 - w1;
            if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                let z = w0 * p0[2] + w1 * p1[2] + w2 * p2[2];
                let idx = y as usize * w + x as usize;
                if z < zbuf[idx] {
                    zbuf[idx] = z;
                    let o = idx * 3;
                    rgb[o] = col[0];
                    rgb[o + 1] = col[1];
                    rgb[o + 2] = col[2];
                }
            }
        }
    }
}

fn lerp_clip(mn: f64, mx: f64, norm: f64) -> f64 {
    let pad = ((mx - mn) * 0.05).max(0.01);
    (mn - pad) + (mx - mn + 2.0 * pad) * norm
}

// ============================================================================
// HUD Primitives + Tiny 5x7 Pixel Font + Zero-Dependency PNG Encoder
// ============================================================================

fn set_px(rgb: &mut [u8], w: usize, h: usize, x: usize, y: usize, c: [u8; 3]) {
    if x < w && y < h {
        let o = (y * w + x) * 3;
        rgb[o] = c[0];
        rgb[o + 1] = c[1];
        rgb[o + 2] = c[2];
    }
}

fn fill_rect(rgb: &mut [u8], w: usize, h: usize, x0: usize, y0: usize, rw: usize, rh: usize, c: [u8; 3]) {
    for y in y0..(y0 + rh).min(h) {
        for x in x0..(x0 + rw).min(w) {
            set_px(rgb, w, h, x, y, c);
        }
    }
}

fn draw_rect_border(rgb: &mut [u8], w: usize, h: usize, c: [u8; 3]) {
    for x in 0..w {
        set_px(rgb, w, h, x, 0, c);
        set_px(rgb, w, h, x, h - 1, c);
    }
    for y in 0..h {
        set_px(rgb, w, h, 0, y, c);
        set_px(rgb, w, h, w - 1, y, c);
    }
}

fn draw_dashed_hline(rgb: &mut [u8], w: usize, h: usize, y: usize, c: [u8; 3]) {
    if y >= h {
        return;
    }
    for x in 0..w {
        if (x / 5) % 2 == 0 {
            set_px(rgb, w, h, x, y, c);
        }
    }
}

fn draw_dashed_vline(rgb: &mut [u8], w: usize, h: usize, x: usize, y0: usize, y1: usize, c: [u8; 3]) {
    if x >= w {
        return;
    }
    for y in y0..y1.min(h) {
        if (y / 5) % 2 == 0 {
            set_px(rgb, w, h, x, y, c);
        }
    }
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        ':' => [0b00000, 0b01100, 0b01100, 0b00000, 0b01100, 0b01100, 0b00000],
        '_' | '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        'E' => [0b11111, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10001, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        ' ' => [0; 7],
        _ => [0b01110, 0b10001, 0b00110, 0b00100, 0b00000, 0b00100, 0b00000],
    }
}

fn draw_text_5x7(rgb: &mut [u8], w: usize, h: usize, x0: usize, y0: usize, text: &str, col: [u8; 3]) {
    let mut cx = x0;
    for ch in text.chars() {
        let rows = glyph_5x7(ch);
        for (ry, bits) in rows.iter().enumerate() {
            for rx in 0..5 {
                if (bits >> (4 - rx)) & 1 == 1 {
                    set_px(rgb, w, h, cx + rx, y0 + ry, col);
                }
            }
        }
        cx += 6;
        if cx + 5 >= w {
            break;
        }
    }
}

fn encode_rgb_png(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    let row_len = (width as usize) * 3;
    let mut raw = Vec::with_capacity((row_len + 1) * (height as usize));
    for y in 0..(height as usize) {
        raw.push(0u8); // Filter type 0 (None)
        raw.extend_from_slice(&rgb[y * row_len..(y + 1) * row_len]);
    }

    // Zlib stored-blocks wrapper (RFC 1950 + RFC 1951)
    let mut zdat = Vec::with_capacity(raw.len() + (raw.len() / 65535 + 1) * 5 + 6);
    zdat.extend_from_slice(&[0x78, 0x01]);
    let chunks: Vec<&[u8]> = if raw.is_empty() {
        vec![&[]]
    } else {
        raw.chunks(65535).collect()
    };
    for (i, ch) in chunks.iter().enumerate() {
        let is_last = i + 1 == chunks.len();
        zdat.push(if is_last { 0x01 } else { 0x00 });
        let len = ch.len() as u16;
        zdat.extend_from_slice(&len.to_le_bytes());
        zdat.extend_from_slice(&(!len).to_le_bytes());
        zdat.extend_from_slice(ch);
    }
    zdat.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut out = Vec::with_capacity(zdat.len() + 64);
    out.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // 8-bit depth
    ihdr[9] = 2; // Truecolor RGB
    write_png_chunk(&mut out, b"IHDR", &ihdr);
    write_png_chunk(&mut out, b"IDAT", &zdat);
    write_png_chunk(&mut out, b"IEND", &[]);
    out
}

fn write_png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc = 0xFFFF_FFFFu32;
    for &b in kind.iter().chain(data.iter()) {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    out.extend_from_slice(&(!crc).to_be_bytes());
}

fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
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
