//! Hybrid External 3D Asset Pipeline (`.glb` / `.vrm` binary glTF 2.0 loader, registry block
//! installer, and pluggable neural Text-to-3D `.glb` generator for TRELLIS / Hunyuan3D / Tripo).

use crate::project::{
    load_manifest, safe_project_path, save_manifest, ExternalAssetDef, FormaManifest,
};
use crate::registry::get_registry_item;
use crate::viewport::{PartInvariantsDto, ViewportPart};
use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Serialize)]
pub struct GlbSummary {
    pub vertices: usize,
    pub triangles: usize,
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
    pub size: [f64; 3],
    pub animation_clips: Vec<String>,
    pub joint_count: usize,
}

#[derive(Debug, Clone)]
pub struct LoadedGlbMesh {
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub colors: Vec<f32>,
    pub pbr: Vec<f32>,
    pub edges: Vec<f32>,
    pub summary: GlbSummary,
}

/// Parse a binary glTF 2.0 (`.glb` or `.vrm`) file and transform it according to `def`
/// into Forma's Z-up world space so it renders natively in Studio WebGL2, `shot`, `lint`, and `snapshot`.
pub fn load_glb_for_viewport(
    full_path: &Path,
    def: &ExternalAssetDef,
    part_index: usize,
) -> Result<ViewportPart, String> {
    let bytes = fs::read(full_path)
        .map_err(|e| format!("failed to read GLB '{}': {e}", full_path.display()))?;
    let mesh = parse_glb_bytes(&bytes, def)?;
    let s = &mesh.summary;
    let dto = PartInvariantsDto {
        verts: s.vertices,
        faces: s.triangles,
        watertight: true,
        non_manifold_edges: 0,
        boundary_edges: 0,
        genus: 0,
        volume: (s.size[0] * s.size[1] * s.size[2]).max(0.0) * 0.35,
        bbox_min: s.bbox_min,
        bbox_max: s.bbox_max,
        size: s.size,
        components: 1,
        tags: vec![("glb_asset".into(), s.triangles)],
    };
    Ok(ViewportPart {
        name: def.name.clone(),
        mat_name: "glb_pbr".into(),
        index: part_index,
        is_last: false,
        invariants: dto,
        positions: mesh.positions,
        normals: mesh.normals,
        colors: mesh.colors,
        pbr: mesh.pbr,
        edges: mesh.edges,
    })
}

pub fn inspect_glb_file(path: &Path) -> Result<GlbSummary, String> {
    let bytes =
        fs::read(path).map_err(|e| format!("failed to read '{}': {e}", path.display()))?;
    let dummy = ExternalAssetDef {
        name: "preview".into(),
        path: String::new(),
        scale: 1.0,
        target_size: None,
        pos: [0.0, 0.0, 0.0],
        rot_deg: [0.0, 0.0, 0.0],
        ground_z0: false,
        y_up_to_z_up: true,
        clip: None,
    };
    Ok(parse_glb_bytes(&bytes, &dummy)?.summary)
}

pub fn parse_glb_bytes(bytes: &[u8], def: &ExternalAssetDef) -> Result<LoadedGlbMesh, String> {
    if bytes.len() < 20 {
        return Err("file is too small to be a valid binary .glb".into());
    }
    let magic = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    if magic != 0x4654_6C67 {
        return Err("invalid .glb header magic (expected 'glTF' 0x46546C67)".into());
    }
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    if version != 2 {
        return Err(format!("unsupported glTF binary version {version} (expected 2)"));
    }

    let mut offset = 12usize;
    let mut json_slice: Option<&[u8]> = None;
    let mut bin_slice: &[u8] = &[];

    while offset + 8 <= bytes.len() {
        let chunk_len = u32::from_le_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]) as usize;
        let chunk_type = u32::from_le_bytes([
            bytes[offset + 4],
            bytes[offset + 5],
            bytes[offset + 6],
            bytes[offset + 7],
        ]);
        offset += 8;
        if offset + chunk_len > bytes.len() {
            return Err("truncated .glb chunk".into());
        }
        let data = &bytes[offset..offset + chunk_len];
        offset += chunk_len;
        if chunk_type == 0x4E4F_534A && json_slice.is_none() {
            json_slice = Some(data);
        } else if chunk_type == 0x004E_4942 && bin_slice.is_empty() {
            bin_slice = data;
        }
    }

    let json_bytes = json_slice.ok_or_else(|| "missing JSON chunk in .glb".to_string())?;
    let gltf: Value =
        serde_json::from_slice(json_bytes).map_err(|e| format!("invalid glTF JSON: {e}"))?;

    let animation_clips: Vec<String> = gltf
        .get("animations")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .enumerate()
                .map(|(i, a)| {
                    a.get("name")
                        .and_then(|s| s.as_str())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| format!("clip_{i}"))
                })
                .collect()
        })
        .unwrap_or_default();

    let joint_count: usize = gltf
        .get("skins")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .map(|s| {
                    s.get("joints")
                        .and_then(|j| j.as_array())
                        .map(|j| j.len())
                        .unwrap_or(0)
                })
                .sum()
        })
        .unwrap_or(0);

    let nodes = gltf.get("nodes").and_then(|v| v.as_array());
    let meshes = gltf.get("meshes").and_then(|v| v.as_array());

    let mut raw_pos: Vec<[f64; 3]> = Vec::new();
    let mut raw_nrm: Vec<[f64; 3]> = Vec::new();
    let mut raw_col: Vec<[f32; 3]> = Vec::new();
    let mut raw_pbr: Vec<[f32; 2]> = Vec::new();

    if let Some(mesh_arr) = meshes {
        if let Some(node_arr) = nodes {
            // Find root nodes from default scene (or nodes that have no parent)
            let roots: Vec<usize> = if let Some(scenes) =
                gltf.get("scenes").and_then(|v| v.as_array())
            {
                let sc_idx = gltf.get("scene").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                scenes
                    .get(sc_idx)
                    .and_then(|s| s.get("nodes"))
                    .and_then(|n| n.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_u64().map(|u| u as usize))
                            .collect()
                    })
                    .unwrap_or_default()
            } else {
                let mut has_parent = vec![false; node_arr.len()];
                for n in node_arr {
                    if let Some(ch) = n.get("children").and_then(|c| c.as_array()) {
                        for c in ch {
                            if let Some(ci) = c.as_u64() {
                                if (ci as usize) < has_parent.len() {
                                    has_parent[ci as usize] = true;
                                }
                            }
                        }
                    }
                }
                (0..node_arr.len()).filter(|&i| !has_parent[i]).collect()
            };

            let id_mat = mat4_identity();
            for r in roots {
                visit_gltf_node(
                    &gltf,
                    bin_slice,
                    node_arr,
                    mesh_arr,
                    r,
                    &id_mat,
                    &mut raw_pos,
                    &mut raw_nrm,
                    &mut raw_col,
                    &mut raw_pbr,
                    0,
                )?;
            }
        } else {
            let id_mat = mat4_identity();
            for m in mesh_arr {
                extract_gltf_mesh(
                    &gltf,
                    bin_slice,
                    m,
                    &id_mat,
                    &mut raw_pos,
                    &mut raw_nrm,
                    &mut raw_col,
                    &mut raw_pbr,
                )?;
            }
        }
    }

    if raw_pos.is_empty() {
        return Err("GLB contains 0 triangle vertices".into());
    }

    // 1. Optional glTF Y-up -> Forma Z-up right-handed basis conversion: (x, y, z) -> (x, -z, y)
    if def.y_up_to_z_up {
        for p in &mut raw_pos {
            *p = [p[0], -p[2], p[1]];
        }
        for n in &mut raw_nrm {
            *n = [n[0], -n[2], n[1]];
        }
    }

    // 2. Measure pre-transform bounding box for `target_size` normalization
    let (pre_min, pre_max) = compute_bbox(&raw_pos);
    let max_dim = (pre_max[0] - pre_min[0])
        .max(pre_max[1] - pre_min[1])
        .max(pre_max[2] - pre_min[2])
        .max(1e-9);
    let uniform_scale = if let Some(ts) = def.target_size {
        (ts / max_dim) * def.scale
    } else {
        def.scale
    };

    // Center XY before rotating/scaling so placement `pos` acts cleanly on the object's center
    let cx = 0.5 * (pre_min[0] + pre_max[0]);
    let cy = 0.5 * (pre_min[1] + pre_max[1]);
    let cz = 0.5 * (pre_min[2] + pre_max[2]);
    let rot_m = euler_deg_mat3(def.rot_deg);

    for i in 0..raw_pos.len() {
        let local = [
            (raw_pos[i][0] - cx) * uniform_scale,
            (raw_pos[i][1] - cy) * uniform_scale,
            (raw_pos[i][2] - cz) * uniform_scale,
        ];
        raw_pos[i] = mat3_mul_vec(&rot_m, local);
        raw_nrm[i] = normalize3(mat3_mul_vec(&rot_m, raw_nrm[i]));
    }

    let (rot_min, _) = compute_bbox(&raw_pos);
    let z_lift = if def.ground_z0 { -rot_min[2] } else { cz * uniform_scale };

    for p in &mut raw_pos {
        p[0] += def.pos[0];
        p[1] += def.pos[1];
        p[2] += z_lift + def.pos[2];
    }

    let (bbox_min, bbox_max) = compute_bbox(&raw_pos);
    let size = [
        (bbox_max[0] - bbox_min[0]).max(0.0),
        (bbox_max[1] - bbox_min[1]).max(0.0),
        (bbox_max[2] - bbox_min[2]).max(0.0),
    ];

    let mut positions = Vec::with_capacity(raw_pos.len() * 3);
    let mut normals = Vec::with_capacity(raw_nrm.len() * 3);
    let mut colors = Vec::with_capacity(raw_col.len() * 3);
    let mut pbr = Vec::with_capacity(raw_pbr.len() * 2);

    for i in 0..raw_pos.len() {
        positions.extend_from_slice(&[
            raw_pos[i][0] as f32,
            raw_pos[i][1] as f32,
            raw_pos[i][2] as f32,
        ]);
        normals.extend_from_slice(&[
            raw_nrm[i][0] as f32,
            raw_nrm[i][1] as f32,
            raw_nrm[i][2] as f32,
        ]);
        colors.extend_from_slice(&raw_col[i]);
        pbr.extend_from_slice(&raw_pbr[i]);
    }

    let summary = GlbSummary {
        vertices: raw_pos.len(),
        triangles: raw_pos.len() / 3,
        bbox_min,
        bbox_max,
        size,
        animation_clips,
        joint_count,
    };

    Ok(LoadedGlbMesh {
        positions,
        normals,
        colors,
        pbr,
        edges: Vec::new(),
        summary,
    })
}

#[allow(clippy::too_many_arguments)]
fn visit_gltf_node(
    gltf: &Value,
    bin: &[u8],
    nodes: &[Value],
    meshes: &[Value],
    node_idx: usize,
    parent_mat: &[f64; 16],
    out_pos: &mut Vec<[f64; 3]>,
    out_nrm: &mut Vec<[f64; 3]>,
    out_col: &mut Vec<[f32; 3]>,
    out_pbr: &mut Vec<[f32; 2]>,
    depth: usize,
) -> Result<(), String> {
    if depth > 64 || node_idx >= nodes.len() {
        return Ok(());
    }
    let node = &nodes[node_idx];
    let local = node_local_matrix(node);
    let world = mat4_mul(parent_mat, &local);

    if let Some(m_idx) = node.get("mesh").and_then(|v| v.as_u64()) {
        if let Some(mesh_val) = meshes.get(m_idx as usize) {
            extract_gltf_mesh(
                gltf, bin, mesh_val, &world, out_pos, out_nrm, out_col, out_pbr,
            )?;
        }
    }

    if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
        for ch in children {
            if let Some(ci) = ch.as_u64() {
                visit_gltf_node(
                    gltf,
                    bin,
                    nodes,
                    meshes,
                    ci as usize,
                    &world,
                    out_pos,
                    out_nrm,
                    out_col,
                    out_pbr,
                    depth + 1,
                )?;
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn extract_gltf_mesh(
    gltf: &Value,
    bin: &[u8],
    mesh_val: &Value,
    world: &[f64; 16],
    out_pos: &mut Vec<[f64; 3]>,
    out_nrm: &mut Vec<[f64; 3]>,
    out_col: &mut Vec<[f32; 3]>,
    out_pbr: &mut Vec<[f32; 2]>,
) -> Result<(), String> {
    let Some(prims) = mesh_val.get("primitives").and_then(|v| v.as_array()) else {
        return Ok(());
    };
    let materials = gltf.get("materials").and_then(|v| v.as_array());

    for prim in prims {
        let mode = prim.get("mode").and_then(|v| v.as_u64()).unwrap_or(4);
        if mode != 4 {
            continue; // Only TRIANGLES
        }
        let Some(attrs) = prim.get("attributes").and_then(|v| v.as_object()) else {
            continue;
        };
        let Some(pos_acc) = attrs.get("POSITION").and_then(|v| v.as_u64()) else {
            continue;
        };

        let positions = read_vec3_f32_accessor(gltf, bin, pos_acc as usize)?;
        if positions.is_empty() {
            continue;
        }
        let normals = attrs
            .get("NORMAL")
            .and_then(|v| v.as_u64())
            .and_then(|idx| read_vec3_f32_accessor(gltf, bin, idx as usize).ok());
        let vert_colors = attrs
            .get("COLOR_0")
            .and_then(|v| v.as_u64())
            .and_then(|idx| read_color_accessor(gltf, bin, idx as usize).ok());

        let (mut base_col, metallic, roughness) = ([0.78f32, 0.82, 0.88], 0.15f32, 0.45f32);
        let mut mat_pbr = (metallic, roughness);
        if let (Some(mats), Some(mi)) = (materials, prim.get("material").and_then(|v| v.as_u64())) {
            if let Some(m) = mats.get(mi as usize) {
                if let Some(pbr) = m.get("pbrMetallicRoughness") {
                    if let Some(bcf) = pbr.get("baseColorFactor").and_then(|v| v.as_array()) {
                        if bcf.len() >= 3 {
                            base_col = [
                                bcf[0].as_f64().unwrap_or(0.8) as f32,
                                bcf[1].as_f64().unwrap_or(0.8) as f32,
                                bcf[2].as_f64().unwrap_or(0.8) as f32,
                            ];
                        }
                    }
                    let met = pbr
                        .get("metallicFactor")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.1) as f32;
                    let rough = pbr
                        .get("roughnessFactor")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.5) as f32;
                    mat_pbr = (met, rough);
                }
            }
        }

        let indices: Vec<usize> = if let Some(idx_acc) = prim.get("indices").and_then(|v| v.as_u64())
        {
            read_indices_accessor(gltf, bin, idx_acc as usize)?
        } else {
            (0..positions.len()).collect()
        };

        for tri in indices.chunks_exact(3) {
            let (i0, i1, i2) = (tri[0], tri[1], tri[2]);
            if i0 >= positions.len() || i1 >= positions.len() || i2 >= positions.len() {
                continue;
            }
            let p0 = mat4_transform_point(world, positions[i0]);
            let p1 = mat4_transform_point(world, positions[i1]);
            let p2 = mat4_transform_point(world, positions[i2]);

            let fallback_n = {
                let u = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
                let v = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
                normalize3([
                    u[1] * v[2] - u[2] * v[1],
                    u[2] * v[0] - u[0] * v[2],
                    u[0] * v[1] - u[1] * v[0],
                ])
            };

            for &vi in &[i0, i1, i2] {
                let pw = match vi {
                    x if x == i0 => p0,
                    x if x == i1 => p1,
                    _ => p2,
                };
                let nw = if let Some(ref ns) = normals {
                    if vi < ns.len() {
                        normalize3(mat4_transform_dir(world, ns[vi]))
                    } else {
                        fallback_n
                    }
                } else {
                    fallback_n
                };
                let c = if let Some(ref vcs) = vert_colors {
                    if vi < vcs.len() {
                        [
                            vcs[vi][0] * base_col[0],
                            vcs[vi][1] * base_col[1],
                            vcs[vi][2] * base_col[2],
                        ]
                    } else {
                        base_col
                    }
                } else {
                    base_col
                };
                out_pos.push(pw);
                out_nrm.push(nw);
                out_col.push(c);
                out_pbr.push([mat_pbr.0, mat_pbr.1]);
            }
        }
    }
    Ok(())
}

fn accessor_view<'a>(
    gltf: &'a Value,
    bin: &'a [u8],
    acc_idx: usize,
) -> Result<(&'a [u8], usize, usize, u64, &'a str), String> {
    let accs = gltf
        .get("accessors")
        .and_then(|v| v.as_array())
        .ok_or("missing accessors")?;
    let views = gltf
        .get("bufferViews")
        .and_then(|v| v.as_array())
        .ok_or("missing bufferViews")?;
    let acc = accs.get(acc_idx).ok_or("accessor index out of range")?;
    let bv_idx = acc
        .get("bufferView")
        .and_then(|v| v.as_u64())
        .ok_or("accessor missing bufferView")? as usize;
    let bv = views.get(bv_idx).ok_or("bufferView index out of range")?;

    let bv_offset = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let acc_offset = acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let stride = bv.get("byteStride").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let count = acc.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let comp_type = acc.get("componentType").and_then(|v| v.as_u64()).unwrap_or(0);
    let kind = acc.get("type").and_then(|v| v.as_str()).unwrap_or("");

    let start = bv_offset + acc_offset;
    if start > bin.len() {
        return Err("accessor offset exceeds BIN chunk".into());
    }
    Ok((&bin[start..], count, stride, comp_type, kind))
}

fn read_vec3_f32_accessor(
    gltf: &Value,
    bin: &[u8],
    acc_idx: usize,
) -> Result<Vec<[f64; 3]>, String> {
    let (slice, count, stride, comp_type, kind) = accessor_view(gltf, bin, acc_idx)?;
    if comp_type != 5126 || kind != "VEC3" {
        return Err(format!("expected FLOAT VEC3 accessor, got {comp_type} {kind}"));
    }
    let step = if stride == 0 { 12 } else { stride };
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let o = i * step;
        if o + 12 > slice.len() {
            break;
        }
        let x = f32::from_le_bytes([slice[o], slice[o + 1], slice[o + 2], slice[o + 3]]) as f64;
        let y = f32::from_le_bytes([slice[o + 4], slice[o + 5], slice[o + 6], slice[o + 7]]) as f64;
        let z =
            f32::from_le_bytes([slice[o + 8], slice[o + 9], slice[o + 10], slice[o + 11]]) as f64;
        out.push([x, y, z]);
    }
    Ok(out)
}

fn read_color_accessor(gltf: &Value, bin: &[u8], acc_idx: usize) -> Result<Vec<[f32; 3]>, String> {
    let (slice, count, stride, comp_type, kind) = accessor_view(gltf, bin, acc_idx)?;
    let comps = if kind == "VEC4" { 4 } else { 3 };
    let mut out = Vec::with_capacity(count);
    match comp_type {
        5126 => {
            let step = if stride == 0 { comps * 4 } else { stride };
            for i in 0..count {
                let o = i * step;
                if o + 12 > slice.len() {
                    break;
                }
                let r = f32::from_le_bytes([slice[o], slice[o + 1], slice[o + 2], slice[o + 3]]);
                let g =
                    f32::from_le_bytes([slice[o + 4], slice[o + 5], slice[o + 6], slice[o + 7]]);
                let b =
                    f32::from_le_bytes([slice[o + 8], slice[o + 9], slice[o + 10], slice[o + 11]]);
                out.push([r, g, b]);
            }
        }
        5121 => {
            let step = if stride == 0 { comps } else { stride };
            for i in 0..count {
                let o = i * step;
                if o + 3 > slice.len() {
                    break;
                }
                out.push([
                    slice[o] as f32 / 255.0,
                    slice[o + 1] as f32 / 255.0,
                    slice[o + 2] as f32 / 255.0,
                ]);
            }
        }
        5123 => {
            let step = if stride == 0 { comps * 2 } else { stride };
            for i in 0..count {
                let o = i * step;
                if o + 6 > slice.len() {
                    break;
                }
                let r = u16::from_le_bytes([slice[o], slice[o + 1]]) as f32 / 65535.0;
                let g = u16::from_le_bytes([slice[o + 2], slice[o + 3]]) as f32 / 65535.0;
                let b = u16::from_le_bytes([slice[o + 4], slice[o + 5]]) as f32 / 65535.0;
                out.push([r, g, b]);
            }
        }
        _ => {}
    }
    Ok(out)
}

fn read_indices_accessor(gltf: &Value, bin: &[u8], acc_idx: usize) -> Result<Vec<usize>, String> {
    let (slice, count, stride, comp_type, _) = accessor_view(gltf, bin, acc_idx)?;
    let mut out = Vec::with_capacity(count);
    match comp_type {
        5121 => {
            let step = if stride == 0 { 1 } else { stride };
            for i in 0..count {
                let o = i * step;
                if o >= slice.len() {
                    break;
                }
                out.push(slice[o] as usize);
            }
        }
        5123 => {
            let step = if stride == 0 { 2 } else { stride };
            for i in 0..count {
                let o = i * step;
                if o + 2 > slice.len() {
                    break;
                }
                out.push(u16::from_le_bytes([slice[o], slice[o + 1]]) as usize);
            }
        }
        5125 => {
            let step = if stride == 0 { 4 } else { stride };
            for i in 0..count {
                let o = i * step;
                if o + 4 > slice.len() {
                    break;
                }
                out.push(
                    u32::from_le_bytes([slice[o], slice[o + 1], slice[o + 2], slice[o + 3]])
                        as usize,
                );
            }
        }
        other => return Err(format!("unsupported index componentType {other}")),
    }
    Ok(out)
}

// ============================================================================
// Asset CLI / Agent Operations (`import`, `add-block`, `generate`, `remove`)
// ============================================================================

/// Import an external `.glb` or `.vrm` file into `<project>/assets/<name>.glb` and register it in `forma.json`.
pub fn import_external_glb(
    project_root: &Path,
    src_file: &Path,
    as_name: Option<&str>,
    target_size: Option<f64>,
    scale: f64,
    pos: [f64; 3],
    rot_deg: [f64; 3],
    ground_z0: bool,
) -> Result<(ExternalAssetDef, GlbSummary), String> {
    if !src_file.is_file() {
        return Err(format!("GLB file not found: {}", src_file.display()));
    }
    let stem = as_name
        .map(|s| s.to_string())
        .or_else(|| {
            src_file
                .file_stem()
                .and_then(|s| s.to_str())
                .map(|s| s.replace(['-', ' '], "_"))
        })
        .unwrap_or_else(|| "asset_1".into());

    let assets_dir = project_root.join("assets");
    fs::create_dir_all(&assets_dir).map_err(|e| format!("create assets dir: {e}"))?;
    let rel_dest = format!("assets/{stem}.glb");
    let dest_path = safe_project_path(project_root, &rel_dest)?;

    // Copy if external to project/assets
    let same = src_file
        .canonicalize()
        .ok()
        .zip(dest_path.canonicalize().ok())
        .map(|(a, b)| a == b)
        .unwrap_or(false);
    if !same {
        fs::copy(src_file, &dest_path)
            .map_err(|e| format!("failed to copy GLB into {}: {e}", dest_path.display()))?;
    }

    let raw_summary = inspect_glb_file(&dest_path)?;
    let default_clip = raw_summary.animation_clips.first().cloned();
    let def = ExternalAssetDef {
        name: stem.clone(),
        path: rel_dest,
        scale,
        target_size,
        pos,
        rot_deg,
        ground_z0,
        y_up_to_z_up: true,
        clip: default_clip,
    };

    // Validate transformed load
    let vp = load_glb_for_viewport(&dest_path, &def, 1)?;
    let final_summary = GlbSummary {
        vertices: vp.invariants.verts,
        triangles: vp.invariants.faces,
        bbox_min: vp.invariants.bbox_min,
        bbox_max: vp.invariants.bbox_max,
        size: vp.invariants.size,
        animation_clips: raw_summary.animation_clips,
        joint_count: raw_summary.joint_count,
    };

    let mut manifest = load_manifest(project_root)?;
    manifest.assets.retain(|a| a.name != stem);
    manifest.assets.push(def.clone());
    save_manifest(project_root, &manifest)?;

    Ok((def, final_summary))
}

/// HyperFrames `blocks add`-style installer: drops a verified `Forma-Pipe` registry component
/// into `parts/<as_name>.forma` and wires `@include "parts/<as_name>.forma"` into `assembly.forma`.
pub fn add_registry_block_to_project(
    project_root: &Path,
    registry_id: &str,
    as_name: Option<&str>,
) -> Result<String, String> {
    let item = get_registry_item(registry_id).ok_or_else(|| {
        format!("unknown registry block '{registry_id}' (run `forma-studio asset blocks` to list)")
    })?;
    let file_stem = as_name.unwrap_or(item.id);
    let rel_part = format!("parts/{file_stem}.forma");
    let part_path = safe_project_path(project_root, &rel_part)?;
    if let Some(p) = part_path.parent() {
        fs::create_dir_all(p).map_err(|e| format!("create parts dir: {e}"))?;
    }
    fs::write(&part_path, format!("# Registry Block: {} — {}\n{}\n", item.name, item.description, item.code.trim()))
        .map_err(|e| format!("write {}: {e}", part_path.display()))?;

    let manifest = load_manifest(project_root).unwrap_or_default();
    let entry_path = safe_project_path(project_root, &manifest.entry)?;
    let include_line = format!("@include \"{rel_part}\"");
    let existing = fs::read_to_string(&entry_path).unwrap_or_default();
    if !existing.contains(&include_line) {
        let updated = if existing.trim().is_empty() {
            format!("{include_line}\n")
        } else {
            format!("{include_line}\n{existing}")
        };
        fs::write(&entry_path, updated).map_err(|e| format!("update {}: {e}", manifest.entry))?;
    }
    Ok(rel_part)
}

/// Pluggable Neural Text-to-3D `.glb` generator hook:
/// - Executes a local CLI command template (`--cmd` or `$FORMA_3D_GEN_CMD`, e.g. TRELLIS.2 / Hunyuan3D / TripoSG)
///   substituting `{prompt}` and `{out}` with the prompt and target `.glb` path, OR
/// - Calls Tripo3D's REST v2 text-to-model endpoint when `TRIPO_API_KEY` is configured.
pub fn generate_external_3d_asset(
    project_root: &Path,
    prompt: &str,
    as_name: &str,
    cmd_template: Option<&str>,
    target_size: Option<f64>,
    pos: [f64; 3],
) -> Result<(ExternalAssetDef, GlbSummary), String> {
    let assets_dir = project_root.join("assets");
    fs::create_dir_all(&assets_dir).map_err(|e| format!("create assets dir: {e}"))?;
    let out_glb = assets_dir.join(format!("{as_name}.glb"));

    let env_cmd = std::env::var("FORMA_3D_GEN_CMD").ok();
    let chosen_cmd = cmd_template.or(env_cmd.as_deref());

    if let Some(tpl) = chosen_cmd {
        let rendered = tpl
            .replace("{prompt}", prompt)
            .replace("{out}", &out_glb.to_string_lossy());
        let status = if cfg!(windows) {
            Command::new("powershell")
                .args(["-NoProfile", "-Command", &rendered])
                .status()
        } else {
            Command::new("sh").args(["-c", &rendered]).status()
        }
        .map_err(|e| format!("failed to launch 3D generator command: {e}"))?;
        if !status.success() || !out_glb.is_file() {
            return Err(format!(
                "3D generator command exited without writing {}",
                out_glb.display()
            ));
        }
        return import_external_glb(
            project_root,
            &out_glb,
            Some(as_name),
            target_size,
            1.0,
            pos,
            [0.0, 0.0, 0.0],
            true,
        );
    }

    if let Ok(tripo_key) = std::env::var("TRIPO_API_KEY") {
        if !tripo_key.trim().is_empty() {
            run_tripo_text_to_glb(tripo_key.trim(), prompt, &out_glb)?;
            return import_external_glb(
                project_root,
                &out_glb,
                Some(as_name),
                target_size,
                1.0,
                pos,
                [0.0, 0.0, 0.0],
                true,
            );
        }
    }

    Err(
        "No neural 3D backend configured. Either:\n  \
         1) Set FORMA_3D_GEN_CMD (or pass --cmd \"python run_trellis.py --prompt '{prompt}' --out '{out}'\") for local TRELLIS.2 / Hunyuan3D / TripoSG, OR\n  \
         2) Set TRIPO_API_KEY for cloud Text-to-GLB, OR\n  \
         3) Import any existing .glb/.vrm via `forma-studio asset import <file.glb> --as <name>`."
            .into(),
    )
}

fn run_tripo_text_to_glb(api_key: &str, prompt: &str, out_glb: &Path) -> Result<(), String> {
    let create: Value = ureq::post("https://api.tripo3d.ai/v2/openapi/task")
        .header("Authorization", &format!("Bearer {api_key}"))
        .send_json(serde_json::json!({
            "type": "text_to_model",
            "prompt": prompt
        }))
        .map_err(|e| format!("Tripo task creation failed: {e}"))?
        .body_mut()
        .read_json()
        .map_err(|e| format!("Tripo JSON error: {e}"))?;

    let task_id = create
        .pointer("/data/task_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("unexpected Tripo response: {create}"))?
        .to_string();

    for _ in 0..90 {
        std::thread::sleep(std::time::Duration::from_secs(2));
        let poll: Value = ureq::get(&format!("https://api.tripo3d.ai/v2/openapi/task/{task_id}"))
            .header("Authorization", &format!("Bearer {api_key}"))
            .call()
            .map_err(|e| format!("Tripo poll failed: {e}"))?
            .body_mut()
            .read_json()
            .map_err(|e| format!("Tripo poll JSON error: {e}"))?;
        let status = poll
            .pointer("/data/status")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if status == "success" {
            let url = poll
                .pointer("/data/output/pbr_model")
                .or_else(|| poll.pointer("/data/output/model"))
                .and_then(|v| v.as_str())
                .ok_or("Tripo succeeded without model URL")?;
            let mut resp = ureq::get(url)
                .call()
                .map_err(|e| format!("download GLB failed: {e}"))?;
            let bytes = resp
                .body_mut()
                .read_to_vec()
                .map_err(|e| format!("read GLB bytes: {e}"))?;
            fs::write(out_glb, bytes).map_err(|e| format!("save GLB: {e}"))?;
            return Ok(());
        } else if status == "failed" || status == "cancelled" {
            return Err(format!("Tripo task {task_id} ended with status '{status}'"));
        }
    }
    Err("Tripo generation timed out after 180s".into())
}

pub fn append_manifest_assets_to_viewport(
    project_root: &Path,
    manifest: &FormaManifest,
    vp: &mut crate::viewport::ViewportPayload,
) {
    for asset in &manifest.assets {
        let Ok(full) = safe_project_path(project_root, &asset.path) else {
            continue;
        };
        let next_idx = vp.parts.len() + 1;
        if let Ok(part) = load_glb_for_viewport(&full, asset, next_idx) {
            for k in 0..3 {
                vp.bbox_min[k] = vp.bbox_min[k].min(part.invariants.bbox_min[k]);
                vp.bbox_max[k] = vp.bbox_max[k].max(part.invariants.bbox_max[k]);
            }
            vp.parts.push(part);
        }
    }
}

// ============================================================================
// Small 3D Transform Helpers
// ============================================================================

fn mat4_identity() -> [f64; 16] {
    [
        1.0, 0.0, 0.0, 0.0, //
        0.0, 1.0, 0.0, 0.0, //
        0.0, 0.0, 1.0, 0.0, //
        0.0, 0.0, 0.0, 1.0,
    ]
}

fn mat4_mul(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
    let mut o = [0.0f64; 16];
    for c in 0..4 {
        for r in 0..4 {
            o[c * 4 + r] = a[r] * b[c * 4]
                + a[4 + r] * b[c * 4 + 1]
                + a[8 + r] * b[c * 4 + 2]
                + a[12 + r] * b[c * 4 + 3];
        }
    }
    o
}

fn node_local_matrix(node: &Value) -> [f64; 16] {
    if let Some(m) = node.get("matrix").and_then(|v| v.as_array()) {
        if m.len() == 16 {
            let mut out = [0.0f64; 16];
            for i in 0..16 {
                out[i] = m[i].as_f64().unwrap_or(if i % 5 == 0 { 1.0 } else { 0.0 });
            }
            return out;
        }
    }
    let t = node
        .get("translation")
        .and_then(|v| v.as_array())
        .map(|a| {
            [
                a.first().and_then(|x| x.as_f64()).unwrap_or(0.0),
                a.get(1).and_then(|x| x.as_f64()).unwrap_or(0.0),
                a.get(2).and_then(|x| x.as_f64()).unwrap_or(0.0),
            ]
        })
        .unwrap_or([0.0, 0.0, 0.0]);
    let q = node
        .get("rotation")
        .and_then(|v| v.as_array())
        .map(|a| {
            [
                a.first().and_then(|x| x.as_f64()).unwrap_or(0.0),
                a.get(1).and_then(|x| x.as_f64()).unwrap_or(0.0),
                a.get(2).and_then(|x| x.as_f64()).unwrap_or(0.0),
                a.get(3).and_then(|x| x.as_f64()).unwrap_or(1.0),
            ]
        })
        .unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let s = node
        .get("scale")
        .and_then(|v| v.as_array())
        .map(|a| {
            [
                a.first().and_then(|x| x.as_f64()).unwrap_or(1.0),
                a.get(1).and_then(|x| x.as_f64()).unwrap_or(1.0),
                a.get(2).and_then(|x| x.as_f64()).unwrap_or(1.0),
            ]
        })
        .unwrap_or([1.0, 1.0, 1.0]);

    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let (x2, y2, z2) = (x + x, y + y, z + z);
    let (xx, xy, xz) = (x * x2, x * y2, x * z2);
    let (yy, yz, zz) = (y * y2, y * z2, z * z2);
    let (wx, wy, wz) = (w * x2, w * y2, w * z2);

    [
        (1.0 - (yy + zz)) * s[0],
        (xy + wz) * s[0],
        (xz - wy) * s[0],
        0.0,
        (xy - wz) * s[1],
        (1.0 - (xx + zz)) * s[1],
        (yz + wx) * s[1],
        0.0,
        (xz + wy) * s[2],
        (yz - wx) * s[2],
        (1.0 - (xx + yy)) * s[2],
        0.0,
        t[0],
        t[1],
        t[2],
        1.0,
    ]
}

fn mat4_transform_point(m: &[f64; 16], p: [f64; 3]) -> [f64; 3] {
    [
        m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
        m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
        m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
    ]
}

fn mat4_transform_dir(m: &[f64; 16], d: [f64; 3]) -> [f64; 3] {
    [
        m[0] * d[0] + m[4] * d[1] + m[8] * d[2],
        m[1] * d[0] + m[5] * d[1] + m[9] * d[2],
        m[2] * d[0] + m[6] * d[1] + m[10] * d[2],
    ]
}

fn euler_deg_mat3(deg: [f64; 3]) -> [[f64; 3]; 3] {
    let (rx, ry, rz) = (
        deg[0].to_radians(),
        deg[1].to_radians(),
        deg[2].to_radians(),
    );
    let (cx, sx) = (rx.cos(), rx.sin());
    let (cy, sy) = (ry.cos(), ry.sin());
    let (cz, sz) = (rz.cos(), rz.sin());
    // Rz * Ry * Rx
    [
        [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
        [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
        [-sy, cy * sx, cy * cx],
    ]
}

fn mat3_mul_vec(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

fn normalize3(v: [f64; 3]) -> [f64; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 1e-12 && l.is_finite() {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        [0.0, 0.0, 1.0]
    }
}

fn compute_bbox(pts: &[[f64; 3]]) -> ([f64; 3], [f64; 3]) {
    let mut mn = [f64::INFINITY; 3];
    let mut mx = [f64::NEG_INFINITY; 3];
    for p in pts {
        for k in 0..3 {
            mn[k] = mn[k].min(p[k]);
            mx[k] = mx[k].max(p[k]);
        }
    }
    if !mn[0].is_finite() {
        return ([0.0; 3], [0.0; 3]);
    }
    (mn, mx)
}
