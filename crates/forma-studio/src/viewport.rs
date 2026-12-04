//! Compact per-part mesh serialization for the Studio's embedded WebGL2 3D viewport.
//! Extracts triangulated positions, unit corner normals, per-vertex PBR material color/params,
//! and sharp CAD feature edges directly from `forma_core::Scene`.

use forma_core::mesh::edge_key;
use forma_core::{MeshInvariants, PolyMesh, Scene};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize)]
pub struct ViewportPart {
    pub name: String,
    pub mat_name: String,
    pub index: usize,
    pub is_last: bool,
    pub invariants: PartInvariantsDto,
    /// Flat `[x, y, z, ...]` in Forma native Z-up coordinates.
    pub positions: Vec<f32>,
    /// Flat `[nx, ny, nz, ...]` unit normals per triangle vertex.
    pub normals: Vec<f32>,
    /// Flat `[r, g, b, ...]` linear/sRGB base color per triangle vertex.
    pub colors: Vec<f32>,
    /// Flat `[metallic, roughness, ...]` per triangle vertex.
    pub pbr: Vec<f32>,
    /// Sharp feature-edge line segment endpoints `[x0,y0,z0, x1,y1,z1, ...]`.
    pub edges: Vec<f32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PartInvariantsDto {
    pub verts: usize,
    pub faces: usize,
    pub watertight: bool,
    pub non_manifold_edges: usize,
    pub boundary_edges: usize,
    pub genus: i64,
    pub volume: f64,
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
    pub size: [f64; 3],
    pub components: usize,
    pub tags: Vec<(String, usize)>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ViewportPayload {
    pub unit: String,
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
    pub parts: Vec<ViewportPart>,
}

pub fn serialize_scene_viewport(scene: &Scene) -> ViewportPayload {
    let last_name = scene.last_part_name().map(|s| s.to_string());
    let mut parts = Vec::new();
    let mut g_min = [f64::INFINITY; 3];
    let mut g_max = [f64::NEG_INFINITY; 3];

    let visible = crate::agent::visible_part_names(scene);
    for (idx, name) in visible.into_iter().enumerate() {
        let Ok(mesh) = scene.get_part(&name) else {
            continue;
        };
        let inv = MeshInvariants::compute(mesh);
        for k in 0..3 {
            if inv.bbox_min[k].is_finite() {
                g_min[k] = g_min[k].min(inv.bbox_min[k]);
            }
            if inv.bbox_max[k].is_finite() {
                g_max[k] = g_max[k].max(inv.bbox_max[k]);
            }
        }
        let (positions, normals, colors, pbr, edges) = pack_polymesh(mesh, idx);
        let tags: Vec<(String, usize)> = inv
            .tags
            .iter()
            .map(|(k, &v)| (k.clone(), v))
            .collect();
        let dto = PartInvariantsDto {
            verts: inv.verts,
            faces: inv.faces,
            watertight: inv.watertight && inv.non_manifold_edges == 0 && inv.consistent_winding,
            non_manifold_edges: inv.non_manifold_edges,
            boundary_edges: inv.boundary_edges,
            genus: inv.genus,
            volume: inv.volume,
            bbox_min: inv.bbox_min,
            bbox_max: inv.bbox_max,
            size: [
                (inv.bbox_max[0] - inv.bbox_min[0]).max(0.0),
                (inv.bbox_max[1] - inv.bbox_min[1]).max(0.0),
                (inv.bbox_max[2] - inv.bbox_min[2]).max(0.0),
            ],
            components: inv.components,
            tags,
        };
        let mat_name = mesh
            .materials
            .first()
            .map(|m| m.name.clone())
            .unwrap_or_default();
        parts.push(ViewportPart {
            is_last: last_name.as_deref() == Some(name.as_str()),
            name,
            mat_name,
            index: idx + 1,
            invariants: dto,
            positions,
            normals,
            colors,
            pbr,
            edges,
        });
    }

    if !g_min[0].is_finite() {
        g_min = [-1.0, -1.0, 0.0];
        g_max = [1.0, 1.0, 1.0];
    }

    ViewportPayload {
        unit: scene.unit.to_string(),
        bbox_min: g_min,
        bbox_max: g_max,
        parts,
    }
}

/// Build a complete `ViewportPayload` combining procedural `.forma` parts AND any external
/// `.glb` / `.vrm` assets declared in `forma.json`.
pub fn serialize_project_viewport(
    project_root: &std::path::Path,
    scene: &Scene,
    manifest: &crate::project::FormaManifest,
) -> ViewportPayload {
    let mut vp = serialize_scene_viewport(scene);
    if !manifest.assets.is_empty() {
        crate::glb_import::append_manifest_assets_to_viewport(project_root, manifest, &mut vp);
    }
    vp
}

fn default_part_palette(idx: usize) -> [f32; 3] {
    const PALETTE: [[f32; 3]; 6] = [
        [0.56, 0.72, 0.86],
        [0.34, 0.76, 0.72],
        [0.86, 0.64, 0.36],
        [0.74, 0.56, 0.86],
        [0.82, 0.46, 0.42],
        [0.54, 0.80, 0.52],
    ];
    PALETTE[idx % PALETTE.len()]
}

fn pack_polymesh(
    mesh: &PolyMesh,
    part_idx: usize,
) -> (Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>) {
    let corner_normals = mesh.compute_corner_normals();
    let est_tris = mesh.faces.len().saturating_mul(2);
    let mut positions = Vec::with_capacity(est_tris * 9);
    let mut normals = Vec::with_capacity(est_tris * 9);
    let mut colors = Vec::with_capacity(est_tris * 9);
    let mut pbr = Vec::with_capacity(est_tris * 6);

    let fallback_col = default_part_palette(part_idx);

    // Track face normals per undirected edge to extract crisp CAD silhouette/crease edges
    let mut edge_faces: HashMap<(usize, usize), Vec<[f64; 3]>> = HashMap::new();

    for (fi, face) in mesh.faces.iter().enumerate() {
        let nv = face.verts.len();
        if nv < 3 {
            continue;
        }
        let fn_v = mesh.face_normal(fi);
        for ci in 0..nv {
            let a = face.verts[ci];
            let b = face.verts[(ci + 1) % nv];
            edge_faces
                .entry(edge_key(a, b))
                .or_default()
                .push([fn_v.x, fn_v.y, fn_v.z]);
        }

        let (col, met, rough) = if let Some(mat) = mesh.materials.get(face.mat_id as usize) {
            ([mat.color[0], mat.color[1], mat.color[2]], mat.metallic, mat.roughness)
        } else {
            (fallback_col, 0.25, 0.45)
        };

        let cns = &corner_normals[fi];
        let v0 = face.verts[0];
        let p0 = mesh.verts[v0];
        let n0 = cns.first().copied().unwrap_or(fn_v);

        for i in 1..(nv - 1) {
            let va = face.verts[i];
            let vb = face.verts[i + 1];
            let pa = mesh.verts[va];
            let pb = mesh.verts[vb];
            let na = cns.get(i).copied().unwrap_or(fn_v);
            let nb = cns.get(i + 1).copied().unwrap_or(fn_v);

            for (p, n) in [(p0, n0), (pa, na), (pb, nb)] {
                positions.push(p.x as f32);
                positions.push(p.y as f32);
                positions.push(p.z as f32);

                let len = (n.x * n.x + n.y * n.y + n.z * n.z).sqrt();
                if len > 1e-12 && len.is_finite() {
                    normals.push((n.x / len) as f32);
                    normals.push((n.y / len) as f32);
                    normals.push((n.z / len) as f32);
                } else {
                    normals.push(0.0);
                    normals.push(0.0);
                    normals.push(1.0);
                }

                colors.push(col[0]);
                colors.push(col[1]);
                colors.push(col[2]);

                pbr.push(met);
                pbr.push(rough);
            }
        }
    }

    // Extract sharp CAD edges (dihedral > ~28 deg or boundary/non-manifold)
    let mut edges = Vec::new();
    let cos_sharp = 28.0_f64.to_radians().cos();
    for ((a, b), fns) in edge_faces {
        let is_sharp = if fns.len() != 2 {
            true
        } else {
            let dot = fns[0][0] * fns[1][0] + fns[0][1] * fns[1][1] + fns[0][2] * fns[1][2];
            dot < cos_sharp
        };
        if is_sharp && a < mesh.verts.len() && b < mesh.verts.len() {
            let pa = mesh.verts[a];
            let pb = mesh.verts[b];
            edges.push(pa.x as f32);
            edges.push(pa.y as f32);
            edges.push(pa.z as f32);
            edges.push(pb.x as f32);
            edges.push(pb.y as f32);
            edges.push(pb.z as f32);
        }
    }

    (positions, normals, colors, pbr, edges)
}
