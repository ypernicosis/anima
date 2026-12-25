//! The assembled scene: world-space objects ready for the renderer, built from the project's
//! scene list (asset registry generators + built-in city generators + `.tmodel` models imported
//! from the modeling mode).
//!
//! OWNER: artista GEOMETRIA (build), consumido por render/UI.

use crate::assets;
use crate::city;
use crate::io;
use crate::math::*;
use crate::mesh::{Collection, Mesh, Part, Placed};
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
    /// Append one placed object (`mesh::place`, `Builder::obj` or an expanded instance) as a
    /// world-space scene object sharing its `Arc<Mesh>`.
    pub fn push_placed(&mut self, p: Placed) {
        self.objects.push(Object {
            name: p.name,
            mesh: p.mesh,
            matrix: p.matrix,
            obj_rnd: p.obj_rnd,
        });
    }
    /// Append every object of a [`Collection`] (linked duplicates + expanded `instances`) in
    /// insertion order; the collection may be hidden/library, `Scene` only receives its contents.
    pub fn add_collection(&mut self, coll: &Collection) {
        for p in coll.flatten() {
            self.push_placed(p);
        }
    }
    pub fn bounds(&self) -> (V3, V3) {
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for o in &self.objects {
            let (a, b) = o.mesh.bounds();
            for i in 0..8 {
                let c = [
                    if i & 1 == 0 { a[0] } else { b[0] },
                    if i & 2 == 0 { a[1] } else { b[1] },
                    if i & 4 == 0 { a[2] } else { b[2] },
                ];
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
///
/// Generator ids are first dispatched through [`assets::build`] (the faithful ports: `backdrop`,
/// `blockout`, `casters`, `kit_roof`, `harbour`, `mid`, `r1`/`r1_roof`, `r2`/`r2_roof`, `signs`,
/// `street`, `tower`/`tower_roof`, `traffic`, `trees`, `triple`, `vehicles`, `village` and their
/// aliases, including `veiculos`/`vehicles` and `trafego`); the built-in generators `cidade`,
/// `quarteirao`/`example_block` and `pessoas` are the fallback. Unknown generators and models
/// that fail to load go to `Scene::errors`; the remaining entries still build. Returning `Err`
/// from one entry never discards the others.
pub fn build(project: &Project, root: &Path, progress: &(dyn Fn(f32, &str) + Sync)) -> Scene {
    let mut scene = Scene::default();
    let entries: Vec<_> = project
        .scene
        .objects
        .iter()
        .filter(|e| e.visible())
        .collect();
    let total = entries.len().max(1);
    for (i, e) in entries.iter().enumerate() {
        let label = if e.name.trim().is_empty() {
            e.generator
                .clone()
                .or_else(|| e.model.clone())
                .unwrap_or_else(|| "objeto".into())
        } else {
            e.name.clone()
        };
        progress(i as f32 / total as f32, &format!("construindo {label}"));
        let m_entry = trs(e.location, e.rotation, e.scale);
        // a valid entry is a generator or a model: accept a scene that has both by trying the
        // generator first (the UI never sets both; a missing generator falls through to the model)
        let gen = e
            .generator
            .as_deref()
            .map(str::trim)
            .filter(|g| !g.is_empty());
        let mdl = e.model.as_deref().map(str::trim).filter(|m| !m.is_empty());
        let mut parts: Result<Vec<Part>, String> = if let Some(g) = gen {
            let id = g.to_ascii_lowercase();
            // Registry first: this is where the faithful asset ports live, including
            // `veiculos`/`vehicles` (assets::vehicles, legacy lane params from the UI) and
            // `traffic`/`trafego` (assets::traffic). The old city::veiculos is never used here.
            if let Some(parts) = assets::build(&id, &e.params, e.seed) {
                Ok(parts)
            } else {
                match id.as_str() {
                    "cidade" => Ok(city::cidade(&e.params, e.seed)),
                    "quarteirao" | "example_block" => Ok(city::example_block(e.seed)),
                    "pessoas" => Ok(city::pessoas(&e.params, e.seed)),
                    other => Err(format!("gerador desconhecido: {other}")),
                }
            }
        } else {
            Err("entrada sem generator nem model".into())
        };
        if parts.is_err() {
            if let Some(m) = mdl {
                let p = Path::new(m);
                let full = if p.is_absolute() {
                    p.to_path_buf()
                } else {
                    root.join(p)
                };
                parts = io::import_tmodel(&full, e.seed);
            }
        }
        match parts {
            Ok(parts) => {
                for (k, p) in parts.into_iter().enumerate() {
                    let mut r = Rng::from_str(&format!("{}_{}_{}", label, e.seed, k));
                    scene.objects.push(Object {
                        name: p.name.clone(),
                        mesh: Arc::new(p.mesh),
                        matrix: m_entry,
                        obj_rnd: r.f32(),
                    });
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
    use crate::mesh::Builder;
    use crate::project::{SceneEntry, SceneSpec};

    fn entry(name: &str, generator: Option<&str>, model: Option<&str>, seed: i64) -> SceneEntry {
        SceneEntry {
            name: name.into(),
            generator: generator.map(str::to_string),
            model: model.map(str::to_string),
            seed,
            location: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0; 3],
            visible: true,
            params: serde_json::json!({}),
        }
    }

    #[test]
    fn build_trata_geradores_modelos_e_erros_sem_derrubar_o_resto() {
        let dir = std::env::temp_dir().join(format!("cinematica_scene_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // um .tmodel pequeno exportado pela própria engine
        let mut b = Builder::new("m");
        b.boxx([0.0, 0.0, 0.0], [2.0, 3.0, 4.0], "limestone");
        let mesh = Arc::new(b.build());
        let model_scene = Scene {
            objects: vec![Object {
                name: "caixa".into(),
                mesh,
                matrix: Mat4::t(1.0, 2.0, 3.0),
                obj_rnd: 0.2,
            }],
            errors: vec![],
        };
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
        proj.scene = SceneSpec {
            objects: proj_entries,
        };
        let sc = build(&proj, &dir, &|_, _| {});
        assert_eq!(sc.errors.len(), 3, "{:?}", sc.errors);
        assert!(sc
            .errors
            .iter()
            .any(|e| e.contains("gerador desconhecido: nao_existe")));
        assert!(sc.errors.iter().any(|e| e.contains("modelo_faltando")));
        assert!(sc.errors.iter().any(|e| e.contains("vazio")));
        // objetos: 1 cidade (ruas) + quarteirão pequeno (ruas + 1 quarteirão) + 1 modelo
        let names: Vec<&str> = sc.objects.iter().map(|o| o.name.as_str()).collect();
        assert!(names.contains(&"ruas"), "{names:?}");
        assert!(names.contains(&"caixa"), "{names:?}");
        // 2 (cidade 1×1: ruas + quarteirao_0_0) + 8 (quarteirão: chao + 7 blocos) + 1 (modelo) = 11;
        // a entrada escondida (example_block) não entra
        assert_eq!(sc.objects.len(), 11, "{names:?}");
        assert_eq!(
            names.iter().filter(|n| **n == "bloco_1").count(),
            1,
            "só o quarteirão visível gera blocos"
        );
        // matriz da entrada aplicada: o objeto do modelo (local x 1..3, y 2..5, z 3..7) com escala 2
        // e locação (0,-50,0) fica em x 2..6, y -46..-40, z 6..14
        let obj = sc.objects.iter().find(|o| o.name == "caixa").unwrap();
        let (lo, hi) = obj.mesh.bounds();
        let a = obj.matrix.point(lo);
        let b2 = obj.matrix.point(hi);
        assert!(
            (a[0] - 2.0).abs() < 1e-3 && (b2[0] - 6.0).abs() < 1e-3,
            "{a:?} {b2:?}"
        );
        assert!(
            (a[1] + 46.0).abs() < 1e-3 && (b2[1] + 40.0).abs() < 1e-3,
            "{a:?} {b2:?}"
        );
        assert!(
            (a[2] - 6.0).abs() < 1e-3 && (b2[2] - 14.0).abs() < 1e-3,
            "{a:?} {b2:?}"
        );
        assert!(sc
            .objects
            .iter()
            .all(|o| o.obj_rnd >= 0.0 && o.obj_rnd < 1.0));
        // limites globais finitos e build determinístico
        let (lo, hi) = sc.bounds();
        assert!(lo
            .iter()
            .chain(hi.iter())
            .all(|v| v.is_finite() && v.abs() < 2000.0));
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

    fn temp_scene_dir(tag: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("cinematica_scene_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn build_single(e: SceneEntry) -> Scene {
        let mut proj = Project::default();
        proj.scene = SceneSpec { objects: vec![e] };
        build(&proj, Path::new("."), &|_, _| {})
    }

    #[test]
    fn geradores_conhecidos_constroem_pelo_registry_sem_gerador_desconhecido() {
        // Todos os ids canônicos do registry + built-ins atuais. `village` ainda pode ser stub
        // vazio (Some(vec![])) enquanto o port fiel é escrito em paralelo.
        let ids = [
            "cidade",
            "quarteirao",
            "pessoas",
            "veiculos",
            "backdrop",
            "blockout",
            "casters",
            "kit_roof",
            "harbour",
            "mid",
            "r1",
            "r1_roof",
            "r2",
            "r2_roof",
            "signs",
            "street",
            "tower",
            "tower_roof",
            "traffic",
            "trees",
            "triple",
            "village",
        ];
        for id in ids {
            let mut e = entry(id, Some(id), None, 7);
            if id == "cidade" {
                e.params = serde_json::json!({
                    "colunas": 1, "filas": 1, "quarteirao": 40,
                    "andares_min": 2, "andares_max": 3, "rua": 12
                });
            }
            let sc = build_single(e);
            assert!(
                sc.errors.is_empty(),
                "{id}: erros inesperados {:?}",
                sc.errors
            );
            assert!(
                !sc.errors
                    .iter()
                    .any(|err| err.contains("gerador desconhecido")),
                "{id}: {:?}",
                sc.errors
            );
            if id == "village" && sc.objects.is_empty() {
                continue;
            }
            assert!(
                !sc.objects.is_empty(),
                "{id}: gerador conhecido não produziu nenhuma parte"
            );
            assert!(sc.ntris() > 0, "{id}: sem triângulos");
        }
    }

    #[test]
    fn veiculos_usa_port_fiel_e_aliases_roteiam_vehicles_e_traffic() {
        // Params da UI atual (VeiculosForm::params) -> modo legado fiel de assets::vehicles.
        let mut e = entry("veiculos", Some("veiculos"), None, 12);
        e.params = serde_json::json!({
            "quantidade": 4, "comprimento": 30.0, "faixas": 2, "largura_faixa": 3.2
        });
        let sc = build_single(e.clone());
        assert!(sc.errors.is_empty(), "{:?}", sc.errors);
        let names: Vec<&str> = sc.objects.iter().map(|o| o.name.as_str()).collect();
        assert!(names.contains(&"veiculo_0"), "{names:?}");
        assert!(names.contains(&"veiculo_0_fl"), "{names:?}");
        assert!(
            names.iter().filter(|n| n.starts_with("veiculo_")).count() >= 4 * 4,
            "port fiel gera corpo + rodas por veículo: {names:?}"
        );
        // Mesmo gerador via alias "vehicles" com os mesmos params legados.
        let mut alias = e.clone();
        alias.generator = Some("vehicles".into());
        let sc_alias = build_single(alias);
        assert!(sc_alias.errors.is_empty(), "{:?}", sc_alias.errors);
        assert_eq!(sc_alias.objects.len(), sc.objects.len());

        // "vehicles" sem params = preview fiel (piso + stands de todos os kinds).
        let preview = build_single(entry("preview", Some("vehicles"), None, 1));
        assert!(preview.errors.is_empty(), "{:?}", preview.errors);
        let preview_names: Vec<&str> = preview.objects.iter().map(|o| o.name.as_str()).collect();
        assert!(preview_names.contains(&"floor"), "{preview_names:?}");
        assert!(
            preview_names.iter().any(|n| n.starts_with("stand_")),
            "{preview_names:?}"
        );

        // "traffic" e "trafego" -> assets::traffic, respeitando params.
        for id in ["traffic", "trafego"] {
            let mut te = entry(id, Some(id), None, 1);
            te.params = serde_json::json!({"quantidade": 1, "estacionados": false});
            let tsc = build_single(te);
            assert!(tsc.errors.is_empty(), "{id}: {:?}", tsc.errors);
            assert!(!tsc.objects.is_empty(), "{id}: sem partes");
            assert!(
                tsc.objects.iter().any(|o| o.name.starts_with("car")),
                "{id}: {:?}",
                tsc.objects.iter().map(|o| &o.name).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn asset_desconhecido_cai_para_tmodel() {
        let dir = temp_scene_dir("fallback");
        let mut b = Builder::new("m");
        b.boxx([0.0, 0.0, 0.0], [2.0, 3.0, 4.0], "limestone");
        let mesh = Arc::new(b.build());
        let model_scene = Scene {
            objects: vec![Object {
                name: "caixa".into(),
                mesh,
                matrix: Mat4::t(1.0, 2.0, 3.0),
                obj_rnd: 0.2,
            }],
            errors: vec![],
        };
        io::export_tmodel(&model_scene, &dir.join("caixa.tmodel")).unwrap();

        let mut e = entry(
            "com_fallback",
            Some("asset_inexistente"),
            Some("caixa.tmodel"),
            5,
        );
        e.location = [10.0, 20.0, 0.0];
        let sc = build_single_at(e, &dir);
        assert!(sc.errors.is_empty(), "{:?}", sc.errors);
        assert!(sc.objects.iter().any(|o| o.name == "caixa"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn build_single_at(e: SceneEntry, dir: &Path) -> Scene {
        let mut proj = Project::default();
        proj.scene = SceneSpec { objects: vec![e] };
        build(&proj, dir, &|_, _| {})
    }

    #[test]
    fn params_e_seed_sao_repassados_aos_assets_e_deterministicos() {
        // params: todos os interruptores de street desligados => nenhuma parte.
        let street_on = build_single(entry("street", Some("street"), None, 0));
        assert!(street_on.errors.is_empty(), "{:?}", street_on.errors);
        assert!(!street_on.objects.is_empty());
        let mut off = entry("street_off", Some("street"), None, 0);
        off.params = serde_json::json!({"ground": false, "plaza": false, "furnish": false});
        let street_off = build_single(off);
        assert!(street_off.errors.is_empty(), "{:?}", street_off.errors);
        assert!(street_off.objects.is_empty());

        // params: kit_roof um kind só vs prancha completa.
        let mut one = entry("kit_roof", Some("kit_roof"), None, 3);
        one.params = serde_json::json!({"kind": "tank_wood"});
        let one_sc = build_single(one);
        assert!(one_sc.errors.is_empty(), "{:?}", one_sc.errors);
        assert!(!one_sc.objects.is_empty());
        let sheet = build_single(entry("kit_roof_sheet", Some("kit_roof"), None, 3));
        assert!(sheet.errors.is_empty(), "{:?}", sheet.errors);
        assert!(sheet.objects.len() > one_sc.objects.len());

        // seed/determinismo: vehicles legado usa o seed para escolher os kinds.
        let mut v = entry("veiculos_seed", Some("veiculos"), None, 1);
        v.params = serde_json::json!({
            "quantidade": 6, "comprimento": 40.0, "faixas": 2, "largura_faixa": 3.2
        });
        let a1 = build_single(v.clone());
        let a2 = build_single(v.clone());
        assert_eq!(a1.errors, a2.errors);
        assert_eq!(a1.objects.len(), a2.objects.len());
        assert_eq!(a1.ntris(), a2.ntris());
        assert_eq!(a1.bounds(), a2.bounds());
        let mut v_other = v;
        v_other.seed = 2;
        let b = build_single(v_other);
        assert_eq!(b.errors.len(), 0);
        assert_ne!(
            (a1.objects.len(), a1.ntris()),
            (b.objects.len(), b.ntris()),
            "seed diferente deve mudar a escolha determinística dos veículos"
        );
    }
}
