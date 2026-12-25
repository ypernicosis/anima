//! Interchange with the visual studio's modeling mode and with other tools:
//! - `import_tmodel`: read a `.tmodel` (the modelagem document, Y-up) through `techne_core::model::io::load`,
//!   evaluate each object's modifier stack + world transform, convert Y-up → engine Z-up, and map
//!   the material names that the engine library knows (rest keep the tmodel base colour as a
//!   constant material through a `__const:<r>,<g>,<b>` pseudo-name understood by `material::shade`).
//! - `export_tmodel`: bake the engine scene (Z-up) into a `techne_core::model::Main` (Y-up) and save
//!   it with `.tmodel`, so the owner can open what the engine generated in the modeling mode.
//! - `export_obj`: Wavefront `.obj` (+ `.mtl` beside it with colours, `usemtl` and `vt` UVs).
//!
//! OWNER: artista GEOMETRIA.

use crate::material;
use crate::math::*;
use crate::mesh::{box_uv, det3, Face, Mesh, Part};
use crate::scene::Scene;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;
use techne_core::engine::math::v3 as mv3;
use techne_core::model::io as mio;
use techne_core::model::{BMesh, Main, ObjectKind};

/// Axis conversion: modelagem (Y-up) → engine (Z-up): (x, y, z) → (x, −z, y); inverse: (x, y, z) → (x, z, −y).
pub fn yup_to_zup(p: [f32; 3]) -> [f32; 3] {
    [p[0], -p[2], p[1]]
}
pub fn zup_to_yup(p: [f32; 3]) -> [f32; 3] {
    [p[0], p[2], -p[1]]
}

/// Matrix of the Y-up → Z-up rotation `C` (a rotation of +90° about X): `yup_to_zup(p) = C · p`.
pub fn c_yup_to_zup() -> Mat4 {
    Mat4::r(90.0, 0)
}

/// Constant-colour pseudo-material name (`__const:r,g,b`).
pub fn const_name(c: [f32; 3]) -> String {
    format!("__const:{:.4},{:.4},{:.4}", c[0], c[1], c[2])
}

/// Parse a `__const:r,g,b` pseudo-name back to its colour.
pub fn parse_const(name: &str) -> Option<[f32; 3]> {
    let rest = name.strip_prefix("__const:")?;
    let mut it = rest.split(',');
    let r = it.next()?.trim().parse::<f32>().ok()?;
    let g = it.next()?.trim().parse::<f32>().ok()?;
    let b = it.next()?.trim().parse::<f32>().ok()?;
    Some([r, g, b])
}

/// Plausible base colours (scene-linear) for the kit's material names, used when writing `.tmodel`
/// and `.mtl` metadata (the actual look comes from `material::shade`, which owns the real palette).
pub fn material_base_color(name: &str) -> [f32; 3] {
    if let Some(c) = parse_const(name) {
        return c;
    }
    let c: Option<[f32; 3]> = match name {
        "brick_tan" => Some([0.36, 0.21, 0.11]),
        "brick_brown" => Some([0.20, 0.10, 0.06]),
        "brick_red" => Some([0.30, 0.11, 0.07]),
        "brick_grey" => Some([0.26, 0.25, 0.24]),
        "limestone" => Some([0.46, 0.43, 0.37]),
        "terracotta" => Some([0.45, 0.21, 0.11]),
        "concrete_clean" => Some([0.42, 0.41, 0.38]),
        "concrete_dirty" => Some([0.27, 0.26, 0.24]),
        "concrete_fin" => Some([0.44, 0.43, 0.40]),
        "curb_stone" => Some([0.35, 0.34, 0.32]),
        "stucco_white_dirty" => Some([0.52, 0.50, 0.46]),
        "stucco_grey" => Some([0.36, 0.36, 0.35]),
        "stucco_cream" => Some([0.52, 0.45, 0.34]),
        "roof_silver" => Some([0.38, 0.40, 0.42]),
        "roof_tar" => Some([0.07, 0.07, 0.07]),
        "roof_membrane_grey" => Some([0.25, 0.25, 0.25]),
        "roof_gravel" => Some([0.32, 0.31, 0.29]),
        "soil" => Some([0.14, 0.09, 0.06]),
        "metal_galv" | "metal_galv_dirty" => Some([0.42, 0.44, 0.46]),
        "metal_alu" => Some([0.60, 0.62, 0.64]),
        "metal_white" => Some([0.62, 0.63, 0.62]),
        "metal_grey" => Some([0.38, 0.39, 0.40]),
        "metal_dark" | "metal_louvre_dark" => Some([0.09, 0.09, 0.10]),
        "metal_black" => Some([0.03, 0.03, 0.03]),
        "metal_rust" => Some([0.26, 0.11, 0.05]),
        "metal_rust_dark" => Some([0.14, 0.07, 0.04]),
        "metal_green" => Some([0.16, 0.28, 0.18]),
        "wood_tank" => Some([0.34, 0.25, 0.16]),
        "wood_tank_roof" => Some([0.30, 0.22, 0.14]),
        "wood_plank" => Some([0.24, 0.18, 0.12]),
        "rubber_black" => Some([0.03, 0.03, 0.03]),
        "plastic_white" => Some([0.62, 0.62, 0.60]),
        "glass_window" => Some([0.30, 0.36, 0.42]),
        "glass_tower" => Some([0.12, 0.16, 0.24]),
        "glass_curtain" => Some([0.16, 0.20, 0.24]),
        "glass_skylight" => Some([0.20, 0.26, 0.28]),
        "interior_dark" => Some([0.02, 0.02, 0.02]),
        "asphalt" => Some([0.07, 0.07, 0.075]),
        "asphalt_patch" => Some([0.05, 0.05, 0.055]),
        "paint_white_worn" => Some([0.55, 0.54, 0.51]),
        "paint_yellow_worn" => Some([0.50, 0.30, 0.05]),
        "paint_red" => Some([0.50, 0.07, 0.05]),
        "paint_blue" => Some([0.07, 0.16, 0.42]),
        "concrete_sidewalk" => Some([0.35, 0.34, 0.32]),
        "pavers_brick" => Some([0.30, 0.17, 0.11]),
        "manhole" => Some([0.10, 0.10, 0.10]),
        "kit_cedar" => Some([0.46, 0.30, 0.16]),
        "kit_cedar_roof" => Some([0.36, 0.26, 0.17]),
        "kit_board" => Some([0.30, 0.24, 0.17]),
        "kit_radome" => Some([0.62, 0.62, 0.58]),
        "kit_insul" => Some([0.48, 0.47, 0.43]),
        "kit_tarp_blue" => Some([0.03, 0.08, 0.18]),
        "kit_tarp_green" => Some([0.05, 0.12, 0.07]),
        "kit_tarp_grey" => Some([0.24, 0.24, 0.23]),
        "kit_cardboard" => Some([0.23, 0.17, 0.11]),
        "kit_leaf" => Some([0.22, 0.20, 0.08]),
        "kit_paper" => Some([0.62, 0.60, 0.54]),
        "kit_puddle" => Some([0.04, 0.04, 0.035]),
        "kit_stain" => Some([0.10, 0.07, 0.05]),
        _ => None,
    };
    if let Some(c) = c {
        return c;
    }
    // the kit's own stub rule: rng(name).random(3) * .25 + .3
    let mut r = Rng::from_str(name);
    [
        0.3 + 0.25 * r.f32(),
        0.3 + 0.25 * r.f32(),
        0.3 + 0.25 * r.f32(),
    ]
}

/// Material slot name for an object material of a `.tmodel`: known engine material keeps its name,
/// anything else becomes `__const:r,g,b` from the base colour (an existing `__const:` name stays).
fn imported_slot_name(mname: &str, color: [f32; 3]) -> String {
    if material::has(mname) || mname.starts_with("__const:") {
        mname.to_string()
    } else {
        const_name(color)
    }
}

/// Load a `.tmodel` as engine parts. Every visible Mesh object is evaluated (modifier stack
/// applied), transformed to world space (Y-up), converted to engine Z-up (`C · M · C⁻¹`, i.e.
/// `yup_to_zup(M · v)`) and baked into one world-space mesh; its faces get engine material names
/// (`material::has`) or `__const:r,g,b` pseudo-names, box-metre UVs and a per-face `rnd` derived
/// from the seed and the object name. Empty / non-mesh objects are skipped.
pub fn import_tmodel(path: &Path, seed: i64) -> Result<Vec<Part>, String> {
    let mut main = Main::new();
    mio::load(&mut main, path).map_err(|e| format!("{}: {e}", path.display()))?;
    let c = c_yup_to_zup();
    let mut parts: Vec<Part> = Vec::new();
    let mut scene_rng = Rng::from_str(&format!("tmodel_{seed}"));
    for (oi, obj) in main.objects.iter().enumerate() {
        if obj.kind != ObjectKind::Mesh || !obj.visible {
            continue;
        }
        let Some(bm) = main.eval_mesh(obj.id) else {
            continue;
        };
        if bm.faces.is_empty() || bm.verts.is_empty() {
            continue;
        }
        let name = if obj.name.trim().is_empty() {
            format!("objeto_{}", oi + 1)
        } else {
            obj.name.clone()
        };
        // world matrix in the model's Y-up space, then C · M · C⁻¹ in the engine's Z-up space
        let mut w = [0.0f32; 16];
        w.copy_from_slice(&obj.transform.matrix().m);
        let m_engine = c.mul(Mat4(w)).mul(Mat4::r(-90.0, 0));
        let flip = det3(m_engine) < 0.0;
        let verts: Vec<V3> = bm
            .verts
            .iter()
            .map(|v| m_engine.point(yup_to_zup([v.co.x, v.co.y, v.co.z])))
            .collect();
        let base_rnd = frac(scene_rng.f32() + Rng::from_str(&format!("{seed}:{name}:{oi}")).f32());
        let mut rnd_stream = Rng::from_str(&format!("faces:{seed}:{name}:{oi}"));
        let mut slots: Vec<String> = Vec::new();
        let mut slot_of: HashMap<u16, u16> = HashMap::new();
        let mut slot_rnd: Vec<f32> = Vec::new();
        let mut faces: Vec<Face> = Vec::with_capacity(bm.faces.len());
        for f in &bm.faces {
            if f.verts.len() < 3 || f.verts.iter().any(|&i| i as usize >= verts.len()) {
                continue;
            }
            let mat = obj
                .materials
                .get(f.material as usize)
                .and_then(|id| main.materials.iter().find(|m| m.id == *id));
            let mname = match mat {
                Some(m) => imported_slot_name(&m.name, m.base_color),
                None => const_name(obj.color),
            };
            let slot = match slot_of.get(&f.material) {
                Some(&s) => s,
                None => {
                    let s = slots.len() as u16;
                    slots.push(mname);
                    slot_of.insert(f.material, s);
                    slot_rnd.push(frac(base_rnd + 0.37 * s as f32 + 0.2 * rnd_stream.f32()));
                    s
                }
            };
            let mut v = f.verts.clone();
            if flip {
                v.reverse();
            }
            let uv = box_uv(&verts, &v);
            faces.push(Face {
                v,
                uv,
                mat: slot,
                rnd: slot_rnd[slot as usize],
                smooth: f.smooth,
            });
        }
        if faces.is_empty() {
            continue;
        }
        parts.push(Part {
            name,
            mesh: Mesh {
                verts,
                faces,
                slots,
            },
            rnd: base_rnd,
        });
    }
    if parts.is_empty() {
        return Err("o modelo não tem objetos de malha visíveis".into());
    }
    Ok(parts)
}

/// Write the engine scene as a `.tmodel` (modeling mode document, Y-up): every scene object is
/// baked into world space, converted Z-up → Y-up and stored as a Mesh object with identity
/// transform; materials are created once per slot name with a plausible base colour.
pub fn export_tmodel(scene: &Scene, path: &Path) -> Result<(), String> {
    let mut main = Main::new();
    let mut mat_ids: HashMap<String, u32> = HashMap::new();
    let mut count = 0usize;
    for o in &scene.objects {
        if o.mesh.faces.is_empty() || o.mesh.verts.is_empty() {
            continue;
        }
        let mut local_ids: Vec<u32> = Vec::new();
        let mut mesh_slot_to_local: Vec<u16> = Vec::with_capacity(o.mesh.slots.len());
        for name in &o.mesh.slots {
            let id = match mat_ids.get(name) {
                Some(&id) => id,
                None => {
                    let col = material_base_color(name);
                    let id = main.add_material(name.clone(), col);
                    if let Some(m) = main.materials.iter_mut().find(|m| m.id == id) {
                        if name.starts_with("glass") {
                            m.roughness = 0.08;
                            m.metallic = 0.0;
                        } else if name.starts_with("metal") {
                            m.roughness = 0.38;
                            m.metallic = 0.85;
                        } else {
                            m.roughness = 0.75;
                            m.metallic = 0.0;
                        }
                    }
                    mat_ids.insert(name.clone(), id);
                    id
                }
            };
            mesh_slot_to_local.push(local_ids.len() as u16);
            local_ids.push(id);
        }
        if local_ids.is_empty() {
            let col = material_base_color("concrete_clean");
            let id = main.add_material("concrete_clean".to_string(), col);
            local_ids.push(id);
            mesh_slot_to_local.push(0);
        }
        let wverts: Vec<_> = o
            .mesh
            .verts
            .iter()
            .map(|&v| {
                let p = zup_to_yup(o.matrix.point(v));
                mv3(p[0], p[1], p[2])
            })
            .collect();
        let mut faces: Vec<Vec<u32>> = Vec::with_capacity(o.mesh.faces.len());
        let mut fmats: Vec<u16> = Vec::with_capacity(o.mesh.faces.len());
        let mut fsmooth: Vec<bool> = Vec::with_capacity(o.mesh.faces.len());
        for f in &o.mesh.faces {
            if f.v.len() < 3 || f.v.iter().any(|&i| i as usize >= wverts.len()) {
                continue;
            }
            faces.push(f.v.clone());
            let local = mesh_slot_to_local.get(f.mat as usize).copied().unwrap_or(0) as usize;
            fmats.push(local.min(local_ids.len() - 1) as u16);
            fsmooth.push(f.smooth);
        }
        if faces.is_empty() {
            continue;
        }
        let mut bm = BMesh::from_parts(wverts, faces, Some(fmats));
        for (i, f) in bm.faces.iter_mut().enumerate() {
            f.smooth = fsmooth.get(i).copied().unwrap_or(false);
        }
        let name = if o.name.trim().is_empty() {
            format!("objeto_{}", count + 1)
        } else {
            o.name.clone()
        };
        main.add_mesh_object_with_materials(name, bm, local_ids);
        count += 1;
    }
    if count == 0 {
        return Err("a cena não tem geometria para exportar".into());
    }
    mio::save(&main, path)
}

/// OBJ/MTL material token: only `[A-Za-z0-9_.-]` (everything else becomes `_`).
fn token(name: &str, fallback: &str) -> String {
    let t: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let t = t.trim_matches('_').to_string();
    if t.is_empty() {
        fallback.to_string()
    } else {
        t
    }
}

/// Write the engine scene as a Wavefront `.obj` in engine coordinates (Z-up, metres; vertices in
/// world space, `vt` corner UVs, `usemtl` per material) and a `.mtl` beside it with the material
/// colours and `Kd`/`Ks`/`d`. Written atomically (temp file + rename).
pub fn export_obj(scene: &Scene, path: &Path) -> Result<(), String> {
    let mtl_path = path.with_extension("mtl");
    let mtl_file = mtl_path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "cena.mtl".into());
    let mut tokens: Vec<String> = Vec::new();
    let mut token_of: HashMap<String, String> = HashMap::new();
    let mut token_used: HashMap<String, usize> = HashMap::new();
    let intern = |slot: &str,
                  tokens: &mut Vec<String>,
                  token_of: &mut HashMap<String, String>,
                  token_used: &mut HashMap<String, usize>|
     -> String {
        if let Some(t) = token_of.get(slot) {
            return t.clone();
        }
        let base = token(slot, "material");
        let n = token_used.entry(base.clone()).or_insert(0);
        let t = if *n == 0 {
            base.clone()
        } else {
            format!("{base}__{n}")
        };
        *n += 1;
        tokens.push(slot.to_string());
        token_of.insert(slot.to_string(), t.clone());
        t
    };
    // First pass: collect materials in order of appearance (keeps .mtl deterministic).
    for o in &scene.objects {
        for f in &o.mesh.faces {
            if f.v.len() < 3 {
                continue;
            }
            let slot = o
                .mesh
                .slots
                .get(f.mat as usize)
                .map(String::as_str)
                .unwrap_or("concrete_clean");
            intern(slot, &mut tokens, &mut token_of, &mut token_used);
        }
    }
    let mut body = String::with_capacity(1 << 20);
    let mut base: u32 = 1;
    let mut vt_base: u32 = 1;
    let mut objects = 0usize;
    for o in &scene.objects {
        if o.mesh.faces.is_empty() || o.mesh.verts.is_empty() {
            continue;
        }
        let _ = writeln!(body, "o {}", token(&o.name, "objeto"));
        for v in &o.mesh.verts {
            let p = o.matrix.point(*v);
            let _ = writeln!(body, "v {:.4} {:.4} {:.4}", p[0], p[1], p[2]);
        }
        let mut cur: Option<u16> = None;
        for f in &o.mesh.faces {
            if f.v.len() < 3 || f.v.iter().any(|&i| i as usize >= o.mesh.verts.len()) {
                continue;
            }
            if cur != Some(f.mat) {
                let slot = o
                    .mesh
                    .slots
                    .get(f.mat as usize)
                    .map(String::as_str)
                    .unwrap_or("concrete_clean");
                if let Some(t) = token_of.get(slot) {
                    let _ = writeln!(body, "usemtl {t}");
                }
                cur = Some(f.mat);
            }
            let n = f.v.len();
            for c in 0..n {
                let uv = f.uv.get(c).copied().unwrap_or([0.0, 0.0]);
                let _ = writeln!(body, "vt {:.4} {:.4}", uv[0], uv[1]);
            }
            body.push('f');
            for c in 0..n {
                let _ = write!(body, " {}/{}", base + f.v[c], vt_base + c as u32);
            }
            body.push('\n');
            vt_base += n as u32;
        }
        base += o.mesh.verts.len() as u32;
        objects += 1;
    }
    if objects == 0 {
        return Err("a cena não tem geometria para exportar".into());
    }
    let mut obj = String::with_capacity(body.len() + 128);
    let _ = writeln!(
        obj,
        "# techne cinematica — cena (eixos da engine: +Z para cima, metros)"
    );
    let _ = writeln!(obj, "mtllib {mtl_file}");
    obj.push_str(&body);

    let mut mtl = String::from("# techne cinematica — materiais\n");
    for slot in &tokens {
        let t = token_of
            .get(slot)
            .cloned()
            .unwrap_or_else(|| "material".into());
        let c = material_base_color(slot);
        let glass = slot.starts_with("glass");
        let metal = slot.starts_with("metal_");
        let _ = writeln!(mtl, "\nnewmtl {t}");
        let _ = writeln!(mtl, "Ka 0.0000 0.0000 0.0000");
        let _ = writeln!(mtl, "Kd {:.4} {:.4} {:.4}", c[0], c[1], c[2]);
        if metal || glass {
            let _ = writeln!(mtl, "Ks 0.6000 0.6000 0.6000");
            let _ = writeln!(mtl, "Ns {:.1}", if glass { 220.0 } else { 120.0 });
        } else {
            let _ = writeln!(mtl, "Ks 0.0400 0.0400 0.0400");
            let _ = writeln!(mtl, "Ns 24.0");
        }
        if glass {
            let _ = writeln!(mtl, "Ni 1.5200");
            let _ = writeln!(mtl, "d 0.4500");
            let _ = writeln!(mtl, "illum 4");
        } else {
            let _ = writeln!(mtl, "d 1.0000");
            let _ = writeln!(mtl, "illum 2");
        }
    }
    mio::write_atomic(path, obj.as_bytes())?;
    mio::write_atomic(&mtl_path, mtl.as_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::Builder;
    use crate::scene::Object;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;
    use techne_core::model::{Modifier, Transform};

    static CONTADOR: AtomicU32 = AtomicU32::new(0);

    fn temp_path(ext: &str) -> std::path::PathBuf {
        let n = CONTADOR.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "cinematica_teste_{}_{}_{}.{}",
            std::process::id(),
            n,
            2026,
            ext
        ))
    }

    #[test]
    fn conversao_de_eixos_ida_e_volta() {
        let p = [1.5, -2.0, 3.25];
        let z = yup_to_zup(p);
        assert_eq!(z, [1.5, -3.25, -2.0]);
        assert_eq!(zup_to_yup(z), p);
        // C · p = yup_to_zup(p) e C · M · C⁻¹ coincide com a conversão direta
        let c = c_yup_to_zup();
        let q = c.point(p);
        assert!(
            (q[0] - z[0]).abs() < 1e-5 && (q[1] - z[1]).abs() < 1e-5 && (q[2] - z[2]).abs() < 1e-5
        );
        let m = trs([10.0, 2.0, -4.0], [20.0, 35.0, -15.0], [1.0, 1.0, 1.0]);
        let e = c.mul(m).mul(Mat4::r(-90.0, 0));
        let a = e.point(yup_to_zup([0.3, 0.7, -1.1]));
        let b = yup_to_zup(m.point([0.3, 0.7, -1.1]));
        for i in 0..3 {
            assert!((a[i] - b[i]).abs() < 1e-4, "{a:?} vs {b:?}");
        }
    }

    #[test]
    fn export_e_import_tmodel_ida_e_volta() {
        let mut b = Builder::new("rt");
        b.boxm(
            [0.0, 0.0, 0.0],
            [2.0, 1.0, 3.0],
            "limestone",
            0.05,
            None,
            Some(0.4),
            "",
        );
        b.quad(
            [0.0, 0.0, 3.0],
            [2.0, 0.0, 3.0],
            [2.0, 1.0, 3.0],
            [0.0, 1.0, 3.0],
            "__const:0.2000,0.4000,0.6000",
            None,
            Some(0.7),
        );
        let mesh = b.build();
        let tris = mesh.ntris();
        let mat = trs([15.0, -8.0, 2.5], [0.0, 0.0, 90.0], [1.0, 1.0, 1.0]);
        let scene = Scene {
            objects: vec![Object {
                name: "torre_teste".into(),
                mesh: Arc::new(mesh),
                matrix: mat,
                obj_rnd: 0.3,
            }],
            errors: vec![],
        };
        let p = temp_path("tmodel");
        export_tmodel(&scene, &p).unwrap();
        let texto = std::fs::read_to_string(&p).unwrap();
        assert!(texto.contains("techne.tmodel"));
        let parts = import_tmodel(&p, 7).unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].name, "torre_teste");
        assert_eq!(parts[0].mesh.ntris(), tris);
        assert!(
            parts[0].mesh.slots.iter().any(|s| s == "limestone"),
            "{:?}",
            parts[0].mesh.slots
        );
        assert!(
            parts[0]
                .mesh
                .slots
                .iter()
                .any(|s| s == "__const:0.2000,0.4000,0.6000"),
            "{:?}",
            parts[0].mesh.slots
        );
        // os vértices importados (Z-up) coincidem com o mundo da cena original
        let src = &scene.objects[0].mesh.verts;
        let dst = &parts[0].mesh.verts;
        assert_eq!(src.len(), dst.len());
        for (a, b2) in src.iter().zip(dst.iter()) {
            let w = mat.point(*a);
            for k in 0..3 {
                assert!((w[k] - b2[k]).abs() < 1e-3, "{w:?} vs {b2:?}");
            }
        }
        // importar de novo com outra seed muda o rnd, não a geometria
        let parts2 = import_tmodel(&p, 8).unwrap();
        assert_eq!(parts2[0].mesh.ntris(), tris);
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn import_avalia_modificadores_e_converte_yup_para_zup() {
        let mut main = Main::new();
        let bm = BMesh::from_parts(
            vec![
                mv3(0.0, 0.0, 0.0),
                mv3(1.0, 0.0, 0.0),
                mv3(1.0, 1.0, 0.0),
                mv3(0.0, 1.0, 0.0),
            ],
            vec![vec![0, 1, 2, 3]],
            Some(vec![0]),
        );
        let mid = main.add_material("meu_material", [0.8, 0.2, 0.1]);
        let id = main.add_mesh_object_with_materials("quad", bm, vec![mid]);
        {
            let o = main.object_mut(id).unwrap();
            // no modelagem o up é +Y: sobe 5 m
            o.transform = Transform {
                location: mv3(2.0, 5.0, -3.0),
                rotation: mv3(0.0, 0.0, 0.0),
                scale: mv3(1.0, 1.0, 1.0),
            };
            o.modifiers.push(Modifier::Array {
                count: 3,
                offset: [0.0, 1.0, 0.0],
            });
        }
        let p = temp_path("tmodel");
        mio::save(&main, &p).unwrap();
        let parts = import_tmodel(&p, 1).unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].mesh.faces.len(), 3, "array de 3 cópias");
        // material desconhecido vira __const com a cor base
        assert_eq!(
            parts[0].mesh.slots,
            vec!["__const:0.8000,0.2000,0.1000".to_string()]
        );
        // quad local 1×1 em XY do modelagem, 3 cópias ao longo de +Y (up do modelagem):
        // mundo Y-up x 2..3, y 5..8, z -3  →  engine Z-up x 2..3, y = 3, z 5..8
        let (lo, hi) = parts[0].mesh.bounds();
        assert!(
            (lo[0] - 2.0).abs() < 1e-4 && (hi[0] - 3.0).abs() < 1e-4,
            "x: {lo:?} {hi:?}"
        );
        assert!(
            (lo[1] - 3.0).abs() < 1e-4 && (hi[1] - 3.0).abs() < 1e-4,
            "y: {lo:?} {hi:?}"
        );
        assert!(
            (lo[2] - 5.0).abs() < 1e-4 && (hi[2] - 8.0).abs() < 1e-4,
            "z: {lo:?} {hi:?}"
        );
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn export_obj_escreve_mtl_uv_e_materiais() {
        let mut b = Builder::new("obj");
        b.boxx([0.0, 0.0, 0.0], [1.0, 1.0, 1.0], "brick_tan");
        b.quad_unit(
            [0.0, 0.0, 2.0],
            [1.0, 0.0, 2.0],
            [1.0, 1.0, 2.0],
            [0.0, 1.0, 2.0],
            "signal red",
            None,
        );
        let scene = Scene {
            objects: vec![Object {
                name: "caixa 1".into(),
                mesh: Arc::new(b.build()),
                matrix: Mat4::t(1.0, 0.0, 0.0),
                obj_rnd: 0.5,
            }],
            errors: vec![],
        };
        let p = temp_path("obj");
        export_obj(&scene, &p).unwrap();
        let obj = std::fs::read_to_string(&p).unwrap();
        let mtl = std::fs::read_to_string(p.with_extension("mtl")).unwrap();
        assert!(obj.contains("mtllib "), "{obj}");
        assert!(obj.contains("o caixa_1"));
        assert!(obj.contains("usemtl brick_tan"));
        assert!(obj.contains("usemtl signal_red"));
        assert!(obj.contains("vt "));
        assert_eq!(obj.lines().filter(|l| l.starts_with("f ")).count(), 7);
        assert_eq!(obj.lines().filter(|l| l.starts_with("v ")).count(), 12);
        // mundo: caixa transladada em +1 em X
        assert!(obj.contains("v 2.0000 "), "{obj}");
        assert!(
            mtl.contains("newmtl brick_tan") && mtl.contains("newmtl signal_red"),
            "{mtl}"
        );
        assert!(mtl.contains("Kd "));
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(p.with_extension("mtl"));
    }

    #[test]
    fn cores_e_nomes_const() {
        assert_eq!(const_name([0.2, 0.4, 0.6]), "__const:0.2000,0.4000,0.6000");
        let c = parse_const("__const:0.25,0.5,0.125").unwrap();
        assert!(
            (c[0] - 0.25).abs() < 1e-6 && (c[1] - 0.5).abs() < 1e-6 && (c[2] - 0.125).abs() < 1e-6
        );
        assert!(parse_const("limestone").is_none());
        assert!(imported_slot_name("limestone", [0.1, 0.1, 0.1]) == "limestone");
        assert!(imported_slot_name("xpto", [0.1, 0.2, 0.3]).starts_with("__const:"));
        assert!(
            imported_slot_name("__const:0.1000,0.2000,0.3000", [0.1, 0.2, 0.3])
                == "__const:0.1000,0.2000,0.3000"
        );
    }
}
