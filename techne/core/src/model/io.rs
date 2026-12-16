//! Scene IO: `.tmodel` (the techne model document), OBJ and STL.
//!
//! `.tmodel` is JSON with the data-blocks flattened by name: objects carry
//! their transform, modifier stack, material slots and mesh arrays. OBJ and STL
//! are the interchange formats; OBJ export applies the modifier stack and the
//! world transform, so another app sees what the viewport shows.

use super::bmesh::BMesh;
use super::modifiers::Modifier;
use super::scene::{Main, ObjectKind, Transform};
use motor::math::v3;
use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;

pub const FORMAT: &str = "techne.tmodel";

/// Writes the bytes beside the destination and renames them over it, so a
/// crash mid-save leaves the previous file intact (and never a half `.tmodel`
/// or `.obj`). Used by the model document and both exporters.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut tmp = tempfile::Builder::new().prefix(".techne-").suffix(".tmp").tempfile_in(dir).map_err(|e| e.to_string())?;
    tmp.write_all(bytes).map_err(|e| e.to_string())?;
    tmp.flush().map_err(|e| e.to_string())?;
    // `persist` replaces the destination in one rename; on failure the old
    // file was never touched.
    tmp.persist(path).map_err(|e| e.error.to_string())?;
    Ok(())
}

pub fn save(main: &Main, path: &Path) -> Result<(), String> {
    let mats: Vec<Value> = main
        .materials
        .iter()
        .map(|m| {
            json!({
                "id": m.id,
                "name": m.name,
                "color": m.base_color,
                "metallic": m.metallic,
                "roughness": m.roughness,
                "image": m.image,
            })
        })
        .collect();
    let mut objects = Vec::new();
    for o in &main.objects {
        let mesh = o.mesh.and_then(|id| main.mesh(id));
        let mut v = json!({
            "id": o.id,
            "name": o.name,
            "kind": match o.kind {
                ObjectKind::Mesh => "mesh",
                ObjectKind::Empty => "empty",
                ObjectKind::Camera => "camera",
                ObjectKind::Light => "light",
            },
            "location": o.transform.location.to_arr(),
            "rotation": o.transform.rotation.to_arr(),
            "scale": o.transform.scale.to_arr(),
            "visible": o.visible,
            "color": o.color,
            "collection": o.collection,
            "materials": o.materials,
            "modifiers": serde_json::to_value(&o.modifiers).map_err(|e| e.to_string())?,
            "anim": serde_json::to_value(&o.anim).map_err(|e| e.to_string())?,
        });
        if let Some(mesh) = mesh {
            v["mesh_name"] = json!(mesh.name);
            v["verts"] = json!(mesh.bm.verts.iter().map(|v| v.co.to_arr()).collect::<Vec<_>>());
            v["faces"] = json!(mesh.bm.faces.iter().map(|f| f.verts.clone()).collect::<Vec<_>>());
            v["face_materials"] = json!(mesh.bm.faces.iter().map(|f| f.material).collect::<Vec<_>>());
            v["face_smooth"] = json!(mesh.bm.faces.iter().map(|f| f.smooth).collect::<Vec<_>>());
            if !mesh.bm.uvs.is_empty() {
                v["uvs"] = json!(mesh.bm.uvs);
            }
        }
        objects.push(v);
    }
    let collections: Vec<Value> = main
        .collections
        .iter()
        .map(|c| json!({ "id": c.id, "name": c.name, "parent": c.parent, "visible": c.visible, "expanded": c.expanded }))
        .collect();
    let doc = json!({
        "format": FORMAT,
        "version": 1,
        "active_collection": main.active_collection,
        "materials": mats,
        "collections": collections,
        "objects": objects,
    });
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
    write_atomic(path, text.as_bytes())
}

pub fn load(main: &mut Main, path: &Path) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let doc: Value = serde_json::from_str(&text).map_err(|e| format!("{e}"))?;
    if doc["format"].as_str() != Some(FORMAT) {
        return Err("não é um .tmodel do techne".into());
    }
    let mut fresh = Main::new();
    // materials first, with a map from the file's ids to ours
    let mut mat_map: std::collections::HashMap<u64, u32> = std::collections::HashMap::new();
    if let Some(a) = doc["materials"].as_array() {
        for m in a {
            let id = fresh.add_material(m["name"].as_str().unwrap_or("material"), color(m["color"].as_array()));
            if let Some(mut mm) = fresh.materials.iter_mut().find(|x| x.id == id) {
                mm.metallic = m["metallic"].as_f64().unwrap_or(0.0) as f32;
                mm.roughness = m["roughness"].as_f64().unwrap_or(0.55) as f32;
                mm.image = m["image"].as_str().map(str::to_string);
            }
            if let Some(old) = m["id"].as_u64() {
                mat_map.insert(old, id);
            }
        }
    }
    if let Some(a) = doc["collections"].as_array() {
        for c in a {
            let id = c["id"].as_u64().unwrap_or(0) as u32;
            if id <= 1 {
                continue;
            }
            fresh.collections.push(super::scene::Collection {
                id,
                name: c["name"].as_str().unwrap_or("coleção").into(),
                parent: c["parent"].as_u64().map(|x| x as u32),
                visible: c["visible"].as_bool().unwrap_or(true),
                expanded: c["expanded"].as_bool().unwrap_or(true),
            });
            fresh.next_id = fresh.next_id.max(id + 1);
        }
    }
    if let Some(a) = doc["objects"].as_array() {
        for o in a {
            let kind = o["kind"].as_str().unwrap_or("mesh");
            let name = o["name"].as_str().unwrap_or("objeto").to_string();
            let mut mats: Vec<u32> = Vec::new();
            if let Some(ms) = o["materials"].as_array() {
                for m in ms {
                    if let Some(id) = m.as_u64().and_then(|x| mat_map.get(&x)).copied() {
                        mats.push(id);
                    }
                }
            }
            if mats.is_empty() {
                mats.push(fresh.default_material());
            }
            let id = if kind == "mesh" {
                let verts: Vec<_> = o["verts"].as_array().map(|a| a.iter().map(|v| point(v)).collect()).unwrap_or_default();
                let faces: Vec<Vec<u32>> = o["faces"].as_array().map(|a| a.iter().filter_map(|f| f.as_array().map(|v| v.iter().filter_map(|x| x.as_u64().map(|n| n as u32)).collect())).collect()).unwrap_or_default();
                let fm: Vec<u16> = o["face_materials"].as_array().map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0) as u16).collect()).unwrap_or_default();
                let fs: Vec<bool> = o["face_smooth"].as_array().map(|a| a.iter().map(|x| x.as_bool().unwrap_or(false)).collect()).unwrap_or_default();
                let mesh = BMesh::from_parts(verts, faces, Some(fm));
                let mut mesh = mesh;
                for (i, f) in mesh.faces.iter_mut().enumerate() {
                    if let Some(s) = fs.get(i) {
                        f.smooth = *s;
                    }
                }
                mesh.uvs = o["uvs"].as_array().map(|a| a.iter().map(|uv| [uv[0].as_f64().unwrap_or(0.0) as f32, uv[1].as_f64().unwrap_or(0.0) as f32]).collect::<Vec<_>>()).unwrap_or_default();
                if mesh.uvs.len() != mesh.verts.len() {
                    mesh.uvs.clear();
                }
                fresh.add_mesh_object_with_materials(name.clone(), mesh, mats.clone())
            } else {
                let at = point(&o["location"]);
                fresh.add_empty(name.clone(), at)
            };
            // Resolve the collection before borrowing the object mutably.
            let collection = o["collection"]
                .as_u64()
                .map(|x| x as u32)
                .filter(|x| fresh.collections.iter().any(|c| c.id == *x))
                .unwrap_or(fresh.active_collection);
            if let Some(obj) = fresh.object_mut(id) {
                obj.transform = Transform {
                    location: point(&o["location"]),
                    rotation: point(&o["rotation"]),
                    scale: point(&o["scale"]),
                };
                obj.visible = o["visible"].as_bool().unwrap_or(true);
                obj.color = color(o["color"].as_array());
                obj.collection = collection;
                if let Ok(mods) = serde_json::from_value::<Vec<Modifier>>(o["modifiers"].clone()) {
                    obj.modifiers = mods;
                }
                if let Ok(anim) = serde_json::from_value::<super::anim::AnimTrack>(o["anim"].clone()) {
                    obj.anim = anim;
                }
            }
        }
    }
    fresh.active_collection = doc["active_collection"].as_u64().map(|x| x as u32).unwrap_or(fresh.active_collection);
    for (i, o) in fresh.objects.iter_mut().enumerate() {
        o.selected = i == 0;
    }
    fresh.revision += 1;
    fresh.geometry_revision += 1;
    *main = fresh;
    Ok(())
}

fn point(v: &Value) -> motor::math::V3 {
    let a = v.as_array();
    v3(
        a.and_then(|a| a.first()).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
        a.and_then(|a| a.get(1)).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
        a.and_then(|a| a.get(2)).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
    )
}

fn color(v: Option<&Vec<Value>>) -> [f32; 3] {
    let a = v;
    [
        a.and_then(|a| a.first()).and_then(|x| x.as_f64()).unwrap_or(0.64) as f32,
        a.and_then(|a| a.get(1)).and_then(|x| x.as_f64()).unwrap_or(0.68) as f32,
        a.and_then(|a| a.get(2)).and_then(|x| x.as_f64()).unwrap_or(0.74) as f32,
    ]
}

/// The evaluated scene as one OBJ, with a group per object and the world
/// transform baked in.
pub fn export_obj(main: &Main, path: &Path) -> Result<(), String> {
    let mut s = String::from("# techne — cena modelada\n");
    let mut base = 1u32;
    for o in &main.objects {
        if !o.visible || o.kind != ObjectKind::Mesh {
            continue;
        }
        let Some(bm) = main.eval_mesh(o.id) else { continue };
        let world = o.transform.matrix();
        let name = o.name.replace(' ', "_");
        s.push_str(&format!("o {name}\n"));
        for v in &bm.verts {
            let p = world.point(v.co);
            s.push_str(&format!("v {:.6} {:.6} {:.6}\n", p.x, p.y, p.z));
        }
        for f in &bm.faces {
            s.push('f');
            for v in &f.verts {
                s.push_str(&format!(" {}", v + base));
            }
            s.push('\n');
        }
        base += bm.verts.len() as u32;
    }
    write_atomic(path, s.as_bytes())
}

pub fn export_stl(main: &Main, path: &Path, binary: bool) -> Result<(), String> {
    let mut tris: Vec<([f32; 3], [[f32; 3]; 3])> = Vec::new();
    for o in &main.objects {
        if !o.visible || o.kind != ObjectKind::Mesh {
            continue;
        }
        let Some(bm) = main.eval_mesh(o.id) else { continue };
        let world = o.transform.matrix();
        for f in &bm.faces {
            if f.verts.len() < 3 {
                continue;
            }
            let p: Vec<[f32; 3]> = f.verts.iter().map(|&i| world.point(bm.verts[i as usize].co).to_arr()).collect();
            for k in 1..p.len() - 1 {
                let a = p[0];
                let b = p[k];
                let c = p[k + 1];
                let n = tri_normal(a, b, c);
                tris.push((n, [a, b, c]));
            }
        }
    }
    if binary {
        let mut out = vec![0u8; 80];
        out.extend_from_slice(&(tris.len() as u32).to_le_bytes());
        for (n, t) in &tris {
            for x in n {
                out.extend_from_slice(&x.to_le_bytes());
            }
            for p in t {
                for x in p {
                    out.extend_from_slice(&x.to_le_bytes());
                }
            }
            out.extend_from_slice(&0u16.to_le_bytes());
        }
        write_atomic(path, &out)
    } else {
        let mut s = String::from("solid techne\n");
        for (n, t) in &tris {
            s.push_str(&format!("facet normal {} {} {}\n  outer loop\n", n[0], n[1], n[2]));
            for p in t {
                s.push_str(&format!("    vertex {} {} {}\n", p[0], p[1], p[2]));
            }
            s.push_str("  endloop\nendfacet\n");
        }
        s.push_str("endsolid techne\n");
        write_atomic(path, s.as_bytes())
    }
}

fn tri_normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9);
    [n[0] / len, n[1] / len, n[2] / len]
}

/// Convert an arbitrary OBJ file into a new object in the scene.
pub fn import_obj(main: &mut Main, path: &Path) -> Result<u32, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let bm = BMesh::from_obj(&text)?;
    let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "objeto".into());
    main.push_undo("importar OBJ");
    Ok(main.add_mesh_object(name, bm))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Primitive, ObjectKind};

    #[test]
    fn o_tmodel_ida_e_volta_preserva_a_malha() {
        let mut m = Main::new();
        let id = m.add_primitive(Primitive::Cube, 2.0);
        m.add_modifier(id, Modifier::Bevel { width: 0.1 });
        m.object_mut(id).unwrap().transform.location = v3(1.0, 2.0, 3.0);
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("cena.tmodel");
        save(&m, &p).unwrap();
        let mut n = Main::new();
        load(&mut n, &p).unwrap();
        assert_eq!(n.objects.len(), 1);
        assert_eq!(n.object(n.objects[0].id).unwrap().name, "cubo");
        assert!((n.object(n.objects[0].id).unwrap().transform.location.x - 1.0).abs() < 1e-4);
        assert_eq!(n.eval_mesh(n.objects[0].id).unwrap().faces.len(), 26);
    }

    #[test]
    fn o_tmodel_preserva_uv_e_chaves_de_animacao() {
        use crate::model::{Interp, UvProjection};
        let mut m = Main::new();
        let id = m.add_primitive(Primitive::Cube, 2.0);
        let o = m.object_mut(id).unwrap();
        o.transform.location = v3(0.0, 0.0, 0.0);
        m.object_mesh_mut(id).unwrap().uv_project(UvProjection::Sphere);
        m.key_object(id, 0.0, Interp::Linear);
        m.object_mut(id).unwrap().transform.location = v3(3.0, 1.0, -2.0);
        m.object_mut(id).unwrap().transform.rotation = v3(0.0, 45.0, 0.0);
        m.key_object(id, 2.0, Interp::Ease);
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("anim.tmodel");
        save(&m, &p).unwrap();
        let mut n = Main::new();
        load(&mut n, &p).unwrap();
        let o = n.object(n.objects[0].id).unwrap();
        assert_eq!(o.anim.len(), 2, "as duas chaves voltam do arquivo");
        assert_eq!(o.anim.keys[0].interp, Interp::Linear);
        assert_eq!(o.anim.keys[1].interp, Interp::Ease);
        let bm = n.object_mesh(o.id).unwrap();
        assert_eq!(bm.uvs.len(), bm.verts.len());
        assert_eq!(bm.uvs, m.object_mesh(id).unwrap().uvs);
    }

    #[test]
    fn o_obj_exporta_a_cena_transformada() {
        let mut m = Main::new();
        let id = m.add_primitive(Primitive::Cube, 2.0);
        m.object_mut(id).unwrap().transform.location = v3(5.0, 0.0, 0.0);
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("cena.obj");
        export_obj(&m, &p).unwrap();
        let s = std::fs::read_to_string(&p).unwrap();
        assert!(s.contains("v 6.000000"), "{s}");
        assert_eq!(s.lines().filter(|l| l.starts_with("f ")).count(), 6);
    }

    #[test]
    fn o_importador_obj_cria_um_objeto() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("tri.obj");
        std::fs::write(&p, "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
        let mut m = Main::new();
        let id = import_obj(&mut m, &p).unwrap();
        assert_eq!(m.object(id).unwrap().kind, ObjectKind::Mesh);
        assert_eq!(m.object_mesh(id).unwrap().faces.len(), 1);
    }

    fn temporarios(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(".techne-"))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn o_save_atomico_troca_o_arquivo_e_nao_deixa_temporario() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("cena.tmodel");
        std::fs::write(&p, "lixo antigo").unwrap();
        let mut m = Main::new();
        m.add_primitive(Primitive::Cube, 2.0);
        save(&m, &p).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains(FORMAT), "{text}");
        assert!(temporarios(d.path()).is_empty(), "{:?}", temporarios(d.path()));
    }

    #[test]
    fn o_obj_e_o_stl_sobrescritos_saem_de_uma_vez() {
        let d = tempfile::tempdir().unwrap();
        let mut m = Main::new();
        m.add_primitive(Primitive::Cube, 2.0);
        let obj = d.path().join("cena.obj");
        let stl = d.path().join("cena.stl");
        std::fs::write(&obj, "antigo").unwrap();
        std::fs::write(&stl, "antigo").unwrap();
        export_obj(&m, &obj).unwrap();
        export_stl(&m, &stl, false).unwrap();
        assert!(std::fs::read_to_string(&obj).unwrap().starts_with("# techne"));
        assert!(std::fs::read_to_string(&stl).unwrap().starts_with("solid techne"));
        assert!(temporarios(d.path()).is_empty(), "{:?}", temporarios(d.path()));
    }

    #[cfg(unix)]
    #[test]
    fn falha_no_save_atomico_preserva_o_arquivo_antigo() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("cena.tmodel");
        std::fs::write(&p, "conteudo antigo").unwrap();
        let mut perms = std::fs::metadata(d.path()).unwrap().permissions();
        perms.set_mode(0o555);
        std::fs::set_permissions(d.path(), perms).unwrap();
        let m = Main::new();
        let err = save(&m, &p);
        // restore first so the tempdir can clean itself even on failure
        let mut perms = std::fs::metadata(d.path()).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(d.path(), perms).unwrap();
        assert!(err.is_err(), "gravar num diretório sem permissão deveria falhar");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "conteudo antigo");
        assert!(temporarios(d.path()).is_empty(), "{:?}", temporarios(d.path()));
    }
}
