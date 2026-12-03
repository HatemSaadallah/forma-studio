//! Curated, verified watertight parametric component registry (inspired by hyperframes-registry).
//! Both the Studio GUI and the autonomous AI agent can search and insert these blocks.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct RegistryItem {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    pub tags: &'static [&'static str],
    pub unit: &'static str,
    pub code: &'static str,
}

pub const REGISTRY: &[RegistryItem] = &[
    RegistryItem {
        id: "flange_plate",
        name: "5-Hole Mounting Flange",
        category: "mechanical",
        description: "Beveled steel mounting plate with central bore and 4 corner bolt holes (batch CSG).",
        tags: &["flange", "plate", "mounting", "holes", "steel", "mechanical"],
        unit: "mm",
        code: r#"# 5-Hole Mounting Flange (mm)
flange_plate = box(80, 44, 8, z0=0)
  | bevel(vertical, 4.0, segs=3)
  | cut(cyl(10.0, 20.0))
  | cut(cyl(4.0, 20.0), at=[(-28, -12, 0), (-28, 12, 0), (28, -12, 0), (28, 12, 0)])
  | mat("brushed_steel", color=(0.56, 0.68, 0.84), metallic=0.88, roughness=0.25)
"#,
    },
    RegistryItem {
        id: "beveled_enclosure",
        name: "Beveled Electronics Enclosure",
        category: "enclosure",
        description: "Rounded hollow project housing with clean uniform walls (bevel before shell).",
        tags: &["enclosure", "case", "housing", "box", "electronics", "shell"],
        unit: "mm",
        code: r#"# Beveled Electronics Enclosure (mm)
enclosure = box(76, 52, 26, z0=0)
  | bevel(vertical, 5.5, segs=3)
  | shell(3.2, open_top=true)
  | mat("anodized_teal", color=(0.18, 0.56, 0.62), metallic=0.70, roughness=0.34)
"#,
    },
    RegistryItem {
        id: "hex_bolt",
        name: "Helical Hex Bolt",
        category: "hardware",
        description: "Watertight hexagonal head bolt joined with a helical screw thread shank.",
        tags: &["bolt", "screw", "thread", "fastener", "hex", "hardware"],
        unit: "mm",
        code: r#"# Helical Threaded Hex Bolt (mm)
bolt_head = cyl(10.0, 6.0, segs=6, z0=0)
bolt_shank = thread(4.6, 5.8, 2.4, 7) | align_z0(5.5)
hex_bolt = bolt_head
  | add(bolt_shank)
  | mat("titanium", color=(0.74, 0.78, 0.84), metallic=0.92, roughness=0.22)
"#,
    },
    RegistryItem {
        id: "mounting_boss",
        name: "Counterbored PCB Standoff",
        category: "hardware",
        description: "Flanged cylindrical mounting boss with M3 through-bore and counterbore pocket.",
        tags: &["boss", "standoff", "pcb", "m3", "mount", "spacer"],
        unit: "mm",
        code: r#"# Counterbored PCB Standoff Boss (mm)
mounting_boss = cyl(7.0, 2.5, segs=24, z0=0)
  | add(cyl(4.5, 11.0, segs=24, z0=2.0))
  | cut(cyl(1.7, 20.0, segs=18, z0=-2.0))
  | cut(cyl(3.0, 4.0, segs=18, z0=10.0))
  | mat("brass", color=(0.84, 0.68, 0.34), metallic=0.88, roughness=0.28)
"#,
    },
    RegistryItem {
        id: "l_bracket",
        name: "Gusseted L-Bracket",
        category: "mechanical",
        description: "90-degree structural angle bracket with mounting holes on both flanges.",
        tags: &["bracket", "angle", "structural", "mount", "l-bracket"],
        unit: "mm",
        code: r#"# 90-Degree Structural L-Bracket (mm)
l_base = box(50, 32, 6, z0=0)
  | cut(cyl(3.2, 16.0), at=[(-12, -8, 0), (-12, 8, 0)])
l_wall = box(6, 32, 42, at=(22, 0, 21))
  | cut(cyl(3.2, 16.0, axis=x), at=[(22, -8, 28), (22, 8, 28)])
l_bracket = l_base
  | add(l_wall)
  | mat("powdercoat_slate", color=(0.30, 0.35, 0.42), metallic=0.45, roughness=0.48)
"#,
    },
    RegistryItem {
        id: "pipe_tee",
        name: "3-Way Pipe Tee Fitting",
        category: "plumbing",
        description: "Hollow cylindrical T-junction manifold with clean bore intersection.",
        tags: &["pipe", "tee", "tube", "manifold", "fitting", "plumbing"],
        unit: "mm",
        code: r#"# 3-Way Hollow Pipe Tee (mm)
tee_outer = cyl(14.0, 64.0, segs=28, axis=x)
  | add(cyl(14.0, 34.0, segs=28, axis=z, at=(0, 0, 17)))
pipe_tee = tee_outer
  | cut(cyl(10.0, 74.0, segs=28, axis=x))
  | cut(cyl(10.0, 44.0, segs=28, axis=z, at=(0, 0, 20)))
  | mat("copper", color=(0.82, 0.48, 0.34), metallic=0.88, roughness=0.28)
"#,
    },
    RegistryItem {
        id: "loft_duct",
        name: "Square-to-Octagon Loft Duct",
        category: "industrial",
        description: "Hollow multi-section aerodynamic transition duct built with loft + shell.",
        tags: &["loft", "duct", "transition", "airflow", "hvac", "copper"],
        unit: "mm",
        code: r#"# Hollow Square-to-Octagon Transition Duct (mm)
loft_duct = loft([
    (0.0,  [(-22,-22), (22,-22), (22,22), (-22,22)]),
    (48.0, [(16,0), (11.3,11.3), (0,16), (-11.3,11.3), (-16,0), (-11.3,-11.3), (0,-16), (11.3,-11.3)])
  ], segs=32)
  | shell(3.0, open_top=true)
  | mat("brushed_copper", color=(0.80, 0.46, 0.32), metallic=0.86, roughness=0.30)
"#,
    },
    RegistryItem {
        id: "ceramic_mug",
        name: "Ergonomic Ceramic Mug",
        category: "product",
        description: "Hollow cylindrical vessel joined seamlessly with an arc-swept handle.",
        tags: &["mug", "cup", "vessel", "handle", "product", "ceramic"],
        unit: "mm",
        code: r#"# Ceramic Mug with Curved Handle (mm)
mug_body = cyl(38, 88, segs=32, z0=0) | shell(5.0, open_top=true)
mug_handle = arc_tube(center=(36, 0, 44), rx=22, rz=24, start=-85, end=85, r=5.5)
ceramic_mug = mug_body
  | add(mug_handle)
  | mat("terracotta", color=(0.74, 0.38, 0.25), metallic=0.05, roughness=0.70)
"#,
    },
    RegistryItem {
        id: "vent_grille",
        name: "Slotted Ventilation Panel",
        category: "enclosure",
        description: "Beveled cooling faceplate with batched parallel airflow slots.",
        tags: &["vent", "grille", "slots", "panel", "cooling", "enclosure"],
        unit: "mm",
        code: r#"# Slotted Cooling Ventilation Panel (mm)
vent_grille = box(72, 48, 4.0, z0=0)
  | bevel(vertical, 4.0, segs=3)
  | cut(box(48, 3.2, 12.0), at=[(0,-14,2), (0,-7,2), (0,0,2), (0,7,2), (0,14,2)])
  | mat("anodized_dark", color=(0.22, 0.26, 0.32), metallic=0.60, roughness=0.40)
"#,
    },
    RegistryItem {
        id: "control_knob",
        name: "Ribbed Rotary Control Knob",
        category: "product",
        description: "Tapered audio/instrument dial with radial grip ribs and D-shaft socket.",
        tags: &["knob", "dial", "rotary", "audio", "ribbed", "radial"],
        unit: "mm",
        code: r#"# Ribbed Rotary Control Knob (mm)
_knob_core = cone(18.0, 15.0, 18.0) | align_z0(0)
_knob_ribs = box(3.2, 2.2, 16.0, z0=1.0) | radial(12, r=16.0, axis=z)
control_knob = _knob_core
  | add(_knob_ribs)
  | cut(cyl(3.2, 14.0, segs=20, z0=-1.0))
  | mat("machined_black", color=(0.18, 0.20, 0.24), metallic=0.72, roughness=0.30)
"#,
    },
    RegistryItem {
        id: "robo_host",
        name: "Articulated 3D Bot Character",
        category: "character",
        description: "Rig-ready 3D presenter character (legs, torso, head, visor, antenna, left/right arms) ready for wave/talk/point/celebrate animations in timeline.json.",
        tags: &["character", "robot", "avatar", "host", "mascot", "rig", "video", "shorts"],
        unit: "mm",
        code: r#"# Articulated 3D Presenter Bot (rig-ready parts: bot_leg_l/r, bot_torso, bot_head, bot_visor, bot_arm_l/r)
bot_leg_l = cyl(6.5, 24.0, segs=20, at=(-10.0, 0.0, 0.0), z0=0.0)
  | add(box(14.0, 20.0, 6.0, at=(-10.0, -3.0, 0.0), z0=0.0) | bevel(vertical, 3.0, segs=2))
  | mat("bot_slate", color=(0.24, 0.29, 0.38), metallic=0.65, roughness=0.35)

bot_leg_r = cyl(6.5, 24.0, segs=20, at=(10.0, 0.0, 0.0), z0=0.0)
  | add(box(14.0, 20.0, 6.0, at=(10.0, -3.0, 0.0), z0=0.0) | bevel(vertical, 3.0, segs=2))
  | mat("bot_slate", color=(0.24, 0.29, 0.38), metallic=0.65, roughness=0.35)

bot_torso = box(34.0, 22.0, 34.0, z0=23.0)
  | bevel(vertical, 7.0, segs=3)
  | add(cyl(7.0, 5.0, segs=24, axis=y, at=(0.0, -10.0, 42.0)))
  | mat("bot_ceramic", color=(0.86, 0.90, 0.95), metallic=0.22, roughness=0.28)

bot_head = box(36.0, 26.0, 26.0, z0=60.0)
  | bevel(vertical, 8.0, segs=3)
  | add(cyl(5.5, 8.0, segs=20, z0=55.5))
  | add(cyl(1.8, 12.0, segs=12, z0=84.5))
  | add(sphere(3.6) | move(0.0, 0.0, 97.5))
  | mat("bot_ceramic", color=(0.90, 0.93, 0.97), metallic=0.20, roughness=0.25)

bot_visor = box(26.0, 4.0, 12.0, at=(0.0, -12.2, 73.0))
  | bevel(vertical, 1.4, segs=2)
  | mat("bot_visor_glow", color=(0.18, 0.82, 0.98), metallic=0.12, roughness=0.12)

bot_arm_l = cyl(5.2, 26.0, segs=20, at=(-23.0, 0.0, 0.0), z0=28.0)
  | add(sphere(6.2) | move(-23.0, 0.0, 52.0))
  | add(sphere(5.6) | move(-23.0, 0.0, 28.0))
  | mat("bot_teal", color=(0.16, 0.64, 0.72), metallic=0.62, roughness=0.30)

bot_arm_r = cyl(5.2, 26.0, segs=20, at=(23.0, 0.0, 0.0), z0=28.0)
  | add(sphere(6.2) | move(23.0, 0.0, 52.0))
  | add(sphere(5.6) | move(23.0, 0.0, 28.0))
  | mat("bot_teal", color=(0.16, 0.64, 0.72), metallic=0.62, roughness=0.30)
"#,
    },
    RegistryItem {
        id: "studio_stage",
        name: "Illuminated Studio Pedestal Stage",
        category: "stage",
        description: "Stepped circular broadcast pedestal with glowing rim ring for 3D character shorts and product reveals.",
        tags: &["stage", "pedestal", "floor", "studio", "platform", "video", "shorts"],
        unit: "mm",
        code: r#"# Stepped Circular Broadcast Stage (mm)
stage_base = cyl(95.0, 8.0, segs=48, z0=-8.0)
  | add(cyl(82.0, 4.0, segs=48, z0=-1.0))
  | mat("stage_obsidian", color=(0.12, 0.15, 0.22), metallic=0.68, roughness=0.32)

stage_ring = pipe(86.0, 81.0, 2.5) | align_z0(-0.5)
  | mat("stage_cyan_glow", color=(0.22, 0.78, 0.98), metallic=0.15, roughness=0.15)
"#,
    },
];

pub fn search_registry(query: &str) -> Vec<&'static RegistryItem> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return REGISTRY.iter().collect();
    }
    let terms: Vec<&str> = q.split_whitespace().collect();
    REGISTRY
        .iter()
        .filter(|item| {
            let hay = format!(
                "{} {} {} {} {}",
                item.id,
                item.name,
                item.category,
                item.description,
                item.tags.join(" ")
            )
            .to_lowercase();
            terms.iter().all(|t| hay.contains(t))
        })
        .collect()
}

pub fn get_registry_item(id: &str) -> Option<&'static RegistryItem> {
    REGISTRY.iter().find(|item| item.id == id)
}
