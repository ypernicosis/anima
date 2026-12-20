//! The assembled scene: world-space objects ready for the renderer, built from the project's
//! scene list (built-in city generators + `.tmodel` models imported from the modeling mode).
//!
//! OWNER: artista GEOMETRIA (build), consumido por render/UI.

use crate::city;
use crate::io;
use crate::math::*;
use crate::mesh::{Mesh, Part};
use crate::project::Project;
use std::path::Path;
use std::sync::Arc;

#[derive(Clone)]
pub struct Object {
    pub name: String,
    pub mesh: Arc<Mesh>,
    /// world matrix (engine Z-up)
    pub matrix: Mat4,
    /// per-object random 0..1
    pub obj_rnd: f32,
}

#[derive(Clone, Default)]
pub struct Scene {
    pub objects: Vec<Object>,
    /// problems met while building (missing model, unknown generator); the rest still builds
    pub errors: Vec<String>,
}

impl Scene {
    pub fn ntris(&self) -> usize {
        self.objects.iter().map(|o| o.mesh.ntris()).sum()
    }
    pub fn bounds(&self) -> (V3, V3) {
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for o in &self.objects {
            let (a, b) = o.mesh.bounds();
            for i in 0..8 {
                let c = [if i & 1 == 0 { a[0] } else { b[0] }, if i & 2 == 0 { a[1] } else { b[1] }, if i & 4 == 0 { a[2] } else { b[2] }];
                let p = o.matrix.point(c);
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
        }
        if lo[0] > hi[0] {
            return ([0.0; 3], [0.0; 3]);
        }
        (lo, hi)
    }
}

/// Build the whole scene: each visible entry is a generator (`params`, `seed`) or a `.tmodel`
/// file; the entry's location / rotation (degrees, XYZ) / scale wraps every part it produces.
/// Unknown generators and models that fail to load go to `Scene::errors`; the remaining entries
/// still build. Returning `Err` from one entry never discards the others.
pub fn build(project: &Project, root: &Path, progress: &(dyn Fn(f32, &str) + Sync)) -> Scene {
    let mut scene = Scene::default();
    let entries: Vec<_> = project.scene.objects.iter().filter(|e| e.visible()).collect();
    let total = entries.len().max(1);
    for (i, e) in entries.iter().enumerate() {
        let label = if e.name.trim().is_empty() {
            e.generator.clone().or_else(|| e.model.clone()).unwrap_or_else(|| "objeto".into())
        } else {
            e.name.clone()
        };
        progress(i as f32 / total as f32, &format!("construindo {label}"));
        let m_entry = trs(e.location, e.rotation, e.scale);
        // a valid entry is a generator or a model: accept a scene that has both by trying the
        // generator first (the UI never sets both; a missing generator falls through to the model)
        let gen = e.generator.as_deref().map(str::trim).filter(|g| !g.is_empty());
        let mdl = e.model.as_deref().map(str::trim).filter(|m| !m.is_empty());
        let mut parts: Result<Vec<Part>, String> = if let Some(g) = gen {
            match g.to_ascii_lowercase().as_str() {
                "cidade" => Ok(city::cidade(&e.params, e.seed)),
                "quarteirao" | "example_block" => Ok(city::example_block(e.seed)),
                other => Err(format!("gerador desconhecido: {other}")),
            }
        } else {
            Err("entrada sem generator nem model".into())
        };
        if parts.is_err() {
            if let Some(m) = mdl {
                let p = Path::new(m);
                let full = if p.is_absolute() { p.to_path_buf() } else { root.join(p) };
                parts = io::import_tmodel(&full, e.seed);
            }
        }
        match parts {
            Ok(parts) => {
                for (k, p) in parts.into_iter().enumerate() {
                    let mut r = Rng::from_str(&format!("{}_{}_{}", label, e.seed, k));
                    scene.objects.push(Object { name: p.name.clone(), mesh: Arc::new(p.mesh), matrix: m_entry, obj_rnd: r.f32() });
                }
            }
            Err(err) => scene.errors.push(format!("{label}: {err}")),
        }
    }
    progress(1.0, "cena pronta");
    scene
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{SceneEntry, SceneSpec};
    use crate::mesh::Builder;

    fn entry(name: &str, generator: Option<&str>, model: Option<&str>, seed: i64) -> SceneEntry {
        SceneEntry { name: name.into(), generator: generator.map(str::to_string), model: model.map(str::to_string), seed, location: [0.0; 3], rotation: [0.0; 3], scale: [1.0; 3], visible: true, params: serde_json::json!({}) }
    }

    #[test]
    fn build_trata_geradores_modelos_e_erros_sem_derrubar_o_resto() {
        let dir = std::env::temp_dir().join(format!("cinematica_scene_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // um .tmodel pequeno exportado pela própria engine
        let mut b = Builder::new("m");
        b.boxx([0.0, 0.0, 0.0], [2.0, 3.0, 4.0], "limestone");
        let mesh = Arc::new(b.build());
        let model_scene = Scene { objects: vec![Object { name: "caixa".into(), mesh, matrix: Mat4::t(1.0, 2.0, 3.0), obj_rnd: 0.2 }], errors: vec![] };
        io::export_tmodel(&model_scene, &dir.join("caixa.tmodel")).unwrap();

        let mut proj = Project::default();
        let mut e_city = entry("cidade_a", Some("cidade"), None, 3);
        e_city.params = serde_json::json!({"colunas": 1, "filas": 1, "quarteirao": 40, "andares_min": 2, "andares_max": 3, "rua": 12});
        e_city.location = [100.0, 0.0, 0.0];
        let mut e_quart = entry("quarteirao_a", Some("quarteirao"), None, 1);
        e_quart.location = [0.0, 500.0, 0.0];
        let mut e_model = entry("meu_modelo", None, Some("caixa.tmodel"), 9);
        e_model.location = [0.0, -50.0, 0.0];
        e_model.scale = [2.0, 2.0, 2.0];
        let mut e_hidden = entry("escondido", Some("example_block"), None, 0);
        e_hidden.visible = false;
        let proj_entries = vec![
            e_city,
            e_quart,
            e_model,
            e_hidden,
            entry("gerador_ruim", Some("nao_existe"), None, 0),
            entry("modelo_faltando", None, Some("nao_existe.tmodel"), 0),
            entry("vazio", None, None, 0),
        ];
        proj.scene = SceneSpec { objects: proj_entries };
        let sc = build(&proj, &dir, &|_, _| {});
        assert_eq!(sc.errors.len(), 3, "{:?}", sc.errors);
        assert!(sc.errors.iter().any(|e| e.contains("gerador desconhecido: nao_existe")));
        assert!(sc.errors.iter().any(|e| e.contains("modelo_faltando")));
        assert!(sc.errors.iter().any(|e| e.contains("vazio")));
        // objetos: 1 cidade (ruas) + quarteirão pequeno (ruas + 1 quarteirão) + 1 modelo
        let names: Vec<&str> = sc.objects.iter().map(|o| o.name.as_str()).collect();
        assert!(names.contains(&"ruas"), "{names:?}");
        assert!(names.contains(&"caixa"), "{names:?}");
        // 2 (cidade 1×1: ruas + quarteirao_0_0) + 8 (quarteirão: chao + 7 blocos) + 1 (modelo) = 11;
        // a entrada escondida (example_block) não entra
        assert_eq!(sc.objects.len(), 11, "{names:?}");
        assert_eq!(names.iter().filter(|n| **n == "bloco_1").count(), 1, "só o quarteirão visível gera blocos");
        // matriz da entrada aplicada: o objeto do modelo (local x 1..3, y 2..5, z 3..7) com escala 2
        // e locação (0,-50,0) fica em x 2..6, y -46..-40, z 6..14
        let obj = sc.objects.iter().find(|o| o.name == "caixa").unwrap();
        let (lo, hi) = obj.mesh.bounds();
        let a = obj.matrix.point(lo);
        let b2 = obj.matrix.point(hi);
        assert!((a[0] - 2.0).abs() < 1e-3 && (b2[0] - 6.0).abs() < 1e-3, "{a:?} {b2:?}");
        assert!((a[1] + 46.0).abs() < 1e-3 && (b2[1] + 40.0).abs() < 1e-3, "{a:?} {b2:?}");
        assert!((a[2] - 6.0).abs() < 1e-3 && (b2[2] - 14.0).abs() < 1e-3, "{a:?} {b2:?}");
        assert!(sc.objects.iter().all(|o| o.obj_rnd >= 0.0 && o.obj_rnd < 1.0));
        // limites globais finitos e build determinístico
        let (lo, hi) = sc.bounds();
        assert!(lo.iter().chain(hi.iter()).all(|v| v.is_finite() && v.abs() < 2000.0));
        let sc2 = build(&proj, &dir, &|_, _| {});
        assert_eq!(sc.ntris(), sc2.ntris());
        assert_eq!(sc.errors, sc2.errors);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn build_com_lista_vazia_nao_quebra() {
        let proj = Project::default();
        let sc = build(&proj, Path::new("."), &|_, _| {});
        assert!(sc.objects.is_empty());
        assert!(sc.errors.is_empty());
        assert_eq!(sc.bounds(), ([0.0; 3], [0.0; 3]));
    }
}
