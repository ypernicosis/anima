//! Port fiel do exemplo `examples/village` do repositório oficial
//! `cinematic-city-blender` (MIT): `lib/valley.py`, `assets/terrain.py`, `houses.py`,
//! `church.py`, `forest.py`, `dressing.py`, `sky_veil.py`, `smoke_spots.py` e `greybox.py`.
//!
//! Montagem: [`build`] devolve a cena completa do `shot.json` (`terrain`, `houses`, `church`,
//! `forest`, `dressing`, `sky_veil`, `smoke_spots`), na mesma ordem; [`build_module`] constrói
//! um módulo isolado. [`build_collection`] / [`build_collections`] preservam as coleções e os
//! lotes de instância (`InstanceSet`) sem expandir as 28 mil árvores — use-os quando quiser a
//! cena com instâncias reais compartilhando `Arc<Mesh>`.
//!
//! `params` opcionais (no estilo do `harbour.rs`):
//! - `{"module": "terrain"}` ou `{"modules": ["terrain", "houses"]}` (também `modulo`,
//!   `modulos`, `only`, `apenas`; aceita string separada por vírgulas) constrói só os módulos
//!   pedidos, na ordem pedida;
//! - booleanos `terrain`, `houses`, `church`, `forest`, `dressing`, `sky_veil`, `smoke_spots`
//!   (e aliases em português `terreno`, `casas`, `igreja`, `floresta`, `figurino`, `ceu`,
//!   `fumaca`) ligam/desligam módulos; os sete do `shot.json` vêm ligados por padrão;
//! - `greybox` (ou `include_greybox` / `incluir_greybox` / `all` / `todos`) inclui o
//!   `greybox.py`, que no exemplo serve só para testar câmera/luz e não está em `modules`.
//!
//! O RNG do crate é SplitMix64 (mesmo CRC-32 de seed do kit, stream diferente do PCG64 do
//! numpy) e `people.rs`/`city.rs` usam o port fiel das pessoas; por isso posições/contagens que
//! dependem de sorteios (`plots()`, floresta, cercas, carros, fumaça) são estatisticamente
//! equivalentes às do Blender, enquanto a geometria determinística (grades de terreno, malhas
//! dos módulos, materiais, transforms, seeds nominais e topologia) segue 1:1 o Python.
//!
//! Limitações honestas da API `Vec<Part>`: `Part` possui a malha (não há `Arc` nem atributos de
//! geometria/instância). As ~28,8 mil instâncias de árvores ficam compactas em
//! `InstanceSet` nas coleções e [`build`] devolve uma cópia de cada malha-fonte posicionada na
//! primeira instância; atributos de geometria do terreno (`lane`/`wood`) e a visibilidade do
//! `veil` (`visible_shadow=False`) ficam disponíveis via funções/constantes e no `ShadeAttrs` do
//! renderizador, mas não viajam dentro de `Part`.

#[path = "village_church.rs"]
pub mod church;
#[path = "village_dressing.rs"]
pub mod dressing;
#[path = "village_forest.rs"]
pub mod forest;
#[path = "village_greybox.rs"]
pub mod greybox;
#[path = "village_houses.rs"]
pub mod houses;
#[path = "village_people.rs"]
mod people;
#[path = "village_sky_veil.rs"]
pub mod sky_veil;
#[path = "village_smoke_spots.rs"]
pub mod smoke_spots;
#[path = "village_terrain.rs"]
pub mod terrain;
#[path = "village_util.rs"]
mod util;
#[path = "village_valley.rs"]
pub mod valley;

use crate::mesh::{Collection, Part};
use serde_json::Value;

/// Ordem oficial dos módulos do `examples/village/shot.json` (a cena renderizada).
pub const MODULES: [&str; 7] = [
    "terrain",
    "houses",
    "church",
    "forest",
    "dressing",
    "sky_veil",
    "smoke_spots",
];
/// Todos os módulos do exemplo, incluindo o `greybox.py` de teste.
pub const ALL_MODULES: [&str; 8] = [
    "terrain",
    "houses",
    "church",
    "forest",
    "dressing",
    "sky_veil",
    "smoke_spots",
    "greybox",
];

/// Câmera do `shot.json`: `loc`, `look`, `lens`.
pub const CAMERA_LOC: [f32; 3] = [3.0, -68.0, 31.0];
pub const CAMERA_LOOK: [f32; 3] = [-4.0, 120.0, 10.0];
pub const LENS: f32 = 25.0;

/// Converte um nome de módulo (aceita português/atalhos) para o nome canônico.
pub fn canonical_module(name: &str) -> Option<&'static str> {
    match name.trim().to_ascii_lowercase().as_str() {
        "terrain" | "terreno" => Some("terrain"),
        "houses" | "casas" | "house" => Some("houses"),
        "church" | "igreja" => Some("church"),
        "forest" | "floresta" | "trees" => Some("forest"),
        "dressing" | "figurino" | "atuacao" | "props" => Some("dressing"),
        "sky_veil" | "skyveil" | "ceu" | "veu" => Some("sky_veil"),
        "smoke_spots" | "smokespots" | "fumaca" | "chamines" => Some("smoke_spots"),
        "greybox" | "grey" | "caixas_cinza" => Some("greybox"),
        _ => None,
    }
}

fn parse_module_list(v: &Value) -> Vec<&'static str> {
    let mut raw: Vec<String> = Vec::new();
    match v {
        Value::String(s) => {
            for part in s.split(|c: char| c == ',' || c.is_whitespace()) {
                if !part.is_empty() {
                    raw.push(part.to_string());
                }
            }
        }
        Value::Array(a) => {
            for item in a {
                if let Some(s) = item.as_str() {
                    raw.push(s.to_string());
                }
            }
        }
        _ => {}
    }
    let mut out = Vec::new();
    for name in raw {
        let low = name.trim().to_ascii_lowercase();
        if low == "all" || low == "todos" || low == "tudo" {
            for m in ALL_MODULES {
                if !out.contains(&m) {
                    out.push(m);
                }
            }
            continue;
        }
        if let Some(m) = canonical_module(&low) {
            if !out.contains(&m) {
                out.push(m);
            }
        }
    }
    out
}

fn truthy(v: &Value) -> Option<bool> {
    match v {
        Value::Bool(b) => Some(*b),
        Value::Number(n) => Some(n.as_f64().unwrap_or(0.0) != 0.0),
        Value::String(s) => {
            let l = s.trim().to_ascii_lowercase();
            Some(matches!(
                l.as_str(),
                "1" | "true" | "sim" | "yes" | "on" | "todos" | "all"
            ))
        }
        _ => None,
    }
}

fn selected_modules(params: &Value) -> Vec<&'static str> {
    let list_val = params
        .get("modules")
        .or_else(|| params.get("modulos"))
        .or_else(|| params.get("only"))
        .or_else(|| params.get("apenas"));
    if let Some(v) = list_val {
        return parse_module_list(v);
    }
    if let Some(s) = params
        .get("module")
        .or_else(|| params.get("modulo"))
        .and_then(|v| v.as_str())
    {
        let low = s.trim().to_ascii_lowercase();
        if low == "all" || low == "todos" || low == "tudo" {
            return ALL_MODULES.to_vec();
        }
        return parse_module_list(&Value::String(s.to_string()));
    }
    let all_on = params
        .get("all")
        .or_else(|| params.get("todos"))
        .and_then(truthy)
        .unwrap_or(false);
    let mut out: Vec<&'static str> = if all_on {
        ALL_MODULES.to_vec()
    } else {
        MODULES.to_vec()
    };
    let flags: [(&str, &[&str]); 8] = [
        ("terrain", &["terrain", "terreno"]),
        ("houses", &["houses", "casas"]),
        ("church", &["church", "igreja"]),
        ("forest", &["forest", "floresta", "trees"]),
        ("dressing", &["dressing", "figurino", "atuacao"]),
        ("sky_veil", &["sky_veil", "skyveil", "ceu", "veu"]),
        (
            "smoke_spots",
            &["smoke_spots", "smokespots", "fumaca", "chamines"],
        ),
        ("greybox", &["greybox", "grey", "caixas_cinza"]),
    ];
    for (name, keys) in flags {
        let mut val: Option<bool> = None;
        for k in keys {
            if let Some(v) = params.get(*k) {
                if let Some(b) = truthy(v) {
                    val = Some(b);
                }
            }
        }
        if name == "greybox" {
            if let Some(v) = params
                .get("include_greybox")
                .or_else(|| params.get("incluir_greybox"))
            {
                if let Some(b) = truthy(v) {
                    val = Some(b);
                }
            }
        }
        if let Some(on) = val {
            if on {
                if !out.contains(&name) {
                    out.push(name);
                }
            } else {
                out.retain(|m| *m != name);
            }
        }
    }
    let order = ALL_MODULES;
    out.sort_by_key(|m| order.iter().position(|x| x == m).unwrap_or(99));
    out
}

/// Constrói um módulo específico do village (`"terrain"`, `"houses"`, `"church"`,
/// `"forest"`, `"dressing"`, `"sky_veil"`, `"smoke_spots"`, `"greybox"`). Devolve `None` para
/// nome desconhecido.
pub fn build_module(name: &str, _params: &Value, _seed: i64) -> Option<Vec<Part>> {
    let m = canonical_module(name)?;
    Some(match m {
        "terrain" => terrain::build(),
        "houses" => houses::build(),
        "church" => church::build(),
        "forest" => forest::build(),
        "dressing" => dressing::build(),
        "sky_veil" => sky_veil::build(),
        "smoke_spots" => smoke_spots::build(),
        "greybox" => greybox::build(),
        _ => return None,
    })
}

fn module_collection(name: &str) -> Option<Collection> {
    Some(match name {
        "terrain" => terrain::build_collection(),
        "houses" => houses::build_collection(),
        "church" => church::build_collection(),
        "forest" => forest::build_collection(),
        "dressing" => dressing::build_collection(),
        "sky_veil" => sky_veil::build_collection(),
        "greybox" => greybox::build_collection(),
        "smoke_spots" => Collection::new("smoke_spots"),
        _ => return None,
    })
}

/// Coleções por módulo selecionado, na ordem pedida (smoke_spots não cria geometria).
pub fn build_collections(params: &Value, _seed: i64) -> Vec<Collection> {
    let mut out = Vec::new();
    for m in selected_modules(params) {
        if m == "smoke_spots" {
            continue;
        }
        if let Some(c) = module_collection(m) {
            out.push(c);
        }
    }
    out
}

/// Cena completa compacta: junta os itens (objetos posicionados + lotes `InstanceSet` com
/// malhas compartilhadas) de todos os módulos selecionados numa coleção `village`.
pub fn build_collection(params: &Value, _seed: i64) -> Collection {
    let mut root = Collection::new("village");
    for c in build_collections(params, 0) {
        root.items.extend(c.items);
    }
    root
}

/// Contrato de `assets::build`: monta a cena do exemplo (`shot.json`) ou um recorte conforme
/// `params` (ver documentação do módulo).
pub fn build(params: &Value, seed: i64) -> Vec<Part> {
    let selected = selected_modules(params);
    let mut out = Vec::new();
    for m in selected {
        if let Some(ps) = build_module(m, params, seed) {
            out.extend(ps);
        }
    }
    out
}

/// Luzes pontuais dos postes (`dressing.py`), separadas da geometria.
pub fn lights() -> Vec<dressing::LampLight> {
    dressing::build_with_lights().lights
}

/// Pontos de fumaça que o `smoke_spots.py` gravaria em `steam.json`.
pub fn smoke() -> Vec<smoke_spots::SmokeSpot> {
    smoke_spots::spots()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material;
    use crate::math::*;
    use crate::mesh::CollectionItem;
    use serde_json::json;
    use std::collections::HashSet;
    use std::sync::Arc;

    fn stats(parts: &[Part]) -> (usize, usize, usize, usize) {
        let verts: usize = parts.iter().map(|p| p.mesh.verts.len()).sum();
        let faces: usize = parts.iter().map(|p| p.mesh.faces.len()).sum();
        let tris: usize = parts.iter().map(|p| p.mesh.ntris()).sum();
        (parts.len(), verts, faces, tris)
    }

    fn check_materials(parts: &[Part]) {
        for p in parts {
            for s in &p.mesh.slots {
                assert!(
                    material::has(s),
                    "material {s:?} fora do registry (peça {})",
                    p.name
                );
            }
        }
    }

    fn check_collection_materials(c: &Collection) {
        for p in c.items.iter() {
            match p {
                CollectionItem::Placed(p) => {
                    for s in &p.mesh.slots {
                        assert!(
                            material::has(s),
                            "material {s:?} fora do registry (peça {})",
                            p.name
                        );
                    }
                }
                CollectionItem::Instances(set) => {
                    for m in &set.sources {
                        for s in &m.slots {
                            assert!(
                                material::has(s),
                                "material {s:?} fora do registry (lote {})",
                                set.name
                            );
                        }
                    }
                }
            }
        }
    }

    fn bounds(parts: &[Part]) -> (V3, V3) {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for p in parts {
            let (a, b) = p.mesh.bounds();
            for i in 0..3 {
                lo[i] = lo[i].min(a[i]);
                hi[i] = hi[i].max(b[i]);
            }
        }
        (lo, hi)
    }

    #[test]
    fn selecao_de_modulos_por_params() {
        let sel = selected_modules(&json!({}));
        assert_eq!(sel, MODULES.to_vec());
        let sel = selected_modules(&json!({"module": "terrain"}));
        assert_eq!(sel, vec!["terrain"]);
        let sel = selected_modules(&json!({"modules": ["houses", "church"]}));
        assert_eq!(sel, vec!["houses", "church"]);
        let sel = selected_modules(&json!({"only": "dressing,sky_veil"}));
        assert_eq!(sel, vec!["dressing", "sky_veil"]);
        let sel = selected_modules(&json!({"all": true}));
        assert_eq!(sel, ALL_MODULES.to_vec());
        let sel = selected_modules(&json!({"greybox": true, "forest": false}));
        assert!(sel.contains(&"greybox"));
        assert!(!sel.contains(&"forest"));
        assert_eq!(sel.len(), 7);
        let sel = selected_modules(&json!({"module": "todos"}));
        assert_eq!(sel, ALL_MODULES.to_vec());
        assert_eq!(canonical_module("igreja"), Some("church"));
        assert_eq!(canonical_module("desconhecido"), None);
        let sky = build_module("sky_veil", &json!({}), 0).expect("sky_veil");
        assert_eq!(stats(&sky), (1, 96, 24, 48));
        assert!(build_module("desconhecido", &json!({}), 0).is_none());
        assert!(build_module("desconhecido", &json!({}), 0).is_none());
    }

    #[test]
    fn terreno_contagens_exatas_e_materiais() {
        // Referência Blender (facebook? não: Python/Blender offline, refstats):
        // near 440.444 v / 439.110 f / 878.220 tris; mid 267.289 / 266.256 / 532.512;
        // far 461.456 / 460.089 / 920.178; ridge_behind 236 / 59 / 118.
        let m = terrain::cached_meshes();
        let by =
            |name: &str| -> &crate::mesh::Mesh { &m.iter().find(|(n, _)| n == name).unwrap().1 };
        assert_eq!(
            (
                by("near").verts.len(),
                by("near").faces.len(),
                by("near").ntris()
            ),
            (440_444, 439_110, 878_220)
        );
        assert_eq!(
            (
                by("mid").verts.len(),
                by("mid").faces.len(),
                by("mid").ntris()
            ),
            (267_289, 266_256, 532_512)
        );
        assert_eq!(
            (
                by("far").verts.len(),
                by("far").faces.len(),
                by("far").ntris()
            ),
            (461_456, 460_089, 920_178)
        );
        assert_eq!(
            (
                by("ridge_behind").verts.len(),
                by("ridge_behind").faces.len(),
                by("ridge_behind").ntris()
            ),
            (236, 59, 118)
        );
        let c = terrain::build_collection();
        check_collection_materials(&c);
        // atributos de geometria do snow_ground/alp
        assert!(terrain::lane_value(19.0, 98.0) <= -0.6); // praça sem marcas de rodas
        assert!(terrain::lane_value(900.0, 900.0) >= 49.0); // longe das pistas
        assert!(terrain::mounds(-32.0, -17.0) >= 0.0 && terrain::mounds(-32.0, -17.0) <= 1.2);
        let near = &m[0].1;
        let (lo, hi) = near.bounds();
        assert!(lo[0] <= -124.0 && hi[0] >= 124.0);
        assert!(lo[1] <= -69.0 && hi[1] >= 239.0);
    }

    #[test]
    fn igreja_e_ceu_veil_estrutura() {
        let ch = church::build();
        check_materials(&ch);
        assert_eq!(ch.len(), 2);
        assert_eq!(ch[0].name, "church");
        assert_eq!(ch[1].name, "churchyard");
        // Referência Blender: church 69.022 v / 56.609 f / 112.599 tris (varia com RNG dos
        // shingles/pingentes); igreja/campanário/spire são determinísticos em estrutura.
        let church_m = &ch[0].mesh;
        assert!(church_m.verts.len() > 50_000 && church_m.verts.len() < 90_000);
        assert!(church_m.ntris() > 80_000 && church_m.ntris() < 160_000);
        let mats: HashSet<&str> = ch
            .iter()
            .flat_map(|p| p.mesh.slots.iter().map(String::as_str))
            .collect();
        for m in [
            "plaster_white",
            "limestone",
            "snow_roof",
            "shingle",
            "spire",
            "clock",
            "gold",
            "iron",
            "interior_dark",
            "timber_dark",
            "win",
        ] {
            assert!(mats.contains(m), "igreja sem material {m}");
        }
        let (lo, hi) = bounds(&ch);
        assert!(
            lo[0] > 0.0 && lo[0] < 20.0 && hi[0] > 38.0 && hi[0] < 50.0,
            "x {lo:?}..{hi:?}"
        );
        assert!(
            lo[1] > 80.0 && hi[1] > 115.0 && hi[1] < 130.0,
            "y {lo:?}..{hi:?}"
        );
        assert!(
            lo[2] > 0.0 && lo[2] < 6.0 && hi[2] > 44.0 && hi[2] < 55.0,
            "z {lo:?}..{hi:?}"
        );

        let sv = sky_veil::build();
        check_materials(&sv);
        assert_eq!(stats(&sv), (1, 96, 24, 48));
        assert_eq!(sv[0].name, "veil");
        assert_eq!(sv[0].mesh.slots, vec!["veil".to_string()]);
        let (lo, hi) = bounds(&sv);
        assert!(lo[2] >= 300.0 - 1e-3 && hi[2] <= 6500.0 + 1e-3);
        assert!(lo[1] > 4000.0 && hi[0] > 4000.0);
        assert!(lo[0] < -4000.0 && hi[0] > 4000.0);
    }

    #[test]
    fn casas_projetos_e_lotes() {
        // Referência Blender: 102 casas, 15 projetos, 104 chaminés; sem contar nuvens.
        let (n_plots, n_designs) = houses::plot_stats();
        assert!((90..=120).contains(&n_plots), "lotes: {n_plots}");
        assert!(n_designs >= 12, "projetos usados: {n_designs}");
        for i in 0..15usize {
            let d = houses::design(i);
            let m = &d.mesh;
            assert!(m.ntris() > 2_000, "projeto {i}: {} tris", m.ntris());
            assert!(d.dims.0 > 4.0 && d.dims.1 > 3.0 && d.dims.2 > 0.7);
            let has = |name: &str| m.slots.iter().any(|s| s == name);
            let mut wants = vec!["snow_roof", "timber_dark", "limestone", "ice"];
            if i != 12 && i != 13 {
                wants.push("shingle");
            }
            if !(11..=13).contains(&i) {
                wants.push("win");
            }
            for want in wants {
                assert!(has(want), "projeto {i} sem {want}");
            }
            if i % 3 == 0 {
                assert!(has("timber_dark") || has("timber_grey") || has("timber_warm"));
            }
        }
        let tops = houses::chimney_tops();
        assert!(tops.len() >= n_plots, "chaminés: {}", tops.len());
        assert!(tops.len() <= n_plots + 40);
        let c = houses::build_collection();
        check_collection_materials(&c);
        assert_eq!(c.items.len(), n_plots);
        assert_eq!(c.flatten().len(), n_plots);
        // o cache compartilha a mesma malha entre cópias
        let first = c.flatten();
        assert!(first[0].name.starts_with("house_0"));
        let d0 = first[0].mesh.clone();
        assert!(Arc::ptr_eq(&d0, &houses::design(valley::plots()[0].d).mesh));
    }

    #[test]
    fn floresta_lotes_e_contagens() {
        let c = forest::build_collection();
        check_collection_materials(&c);
        let infos = forest::batch_infos(&c);
        assert_eq!(infos.len(), 3);
        let by = |n: &str| infos.iter().find(|b| b.name == n).unwrap();
        let near = by("spruce_near");
        let far = by("spruce_far");
        let bare = by("bare_trees");
        assert_eq!(near.name, "spruce_near");
        assert_eq!(far.name, "spruce_far");
        assert_eq!(bare.name, "bare_trees");
        assert_eq!(near.source_tris.len(), 6);
        assert_eq!(far.source_tris.len(), 5);
        assert_eq!(bare.source_tris.len(), 3);
        // Referência Blender: 785 near + 46 jardim, 28.047 far, 60 bare.
        assert!(
            near.copies >= 500 && near.copies <= 1200,
            "near {}",
            near.copies
        );
        assert!(
            far.copies > 20_000 && far.copies < 36_000,
            "far {}",
            far.copies
        );
        assert_eq!(bare.copies, 60);
        // malhas-fonte: referência 286.043 tris únicas; RNG SplitMix muda ramos de 7% dos
        // galhos, então a faixa é ampla mas a ordem de grandeza é a mesma.
        let unique_tris: usize = infos.iter().flat_map(|b| b.source_tris.iter()).sum();
        assert!(
            unique_tris > 150_000 && unique_tris < 500_000,
            "unique {unique_tris}"
        );
        let parts = forest::build();
        check_materials(&parts);
        assert_eq!(parts.len(), 14);
        let tris: usize = parts.iter().map(|p| p.mesh.ntris()).sum();
        assert_eq!(tris, unique_tris);
        // determinismo dos lotes (mesmas seeds nominais)
        let c2 = forest::build_collection();
        let infos2 = forest::batch_infos(&c2);
        for (a, b) in infos.iter().zip(infos2.iter()) {
            assert_eq!(a.name, b.name);
            assert_eq!(a.copies, b.copies);
            assert_eq!(a.source_tris, b.source_tris);
        }
        for (ia, ib) in c.items.iter().zip(c2.items.iter()) {
            if let (CollectionItem::Instances(a), CollectionItem::Instances(b)) = (ia, ib) {
                assert_eq!(a.mats.len(), b.mats.len());
                for (ma, mb) in a.mats.iter().zip(b.mats.iter()) {
                    assert_eq!(ma.0, mb.0);
                }
            }
        }
    }

    #[test]
    fn dressing_postes_carros_pessoas_e_determinismo() {
        let d = dressing::build_with_lights();
        check_collection_materials(&d.collection);
        // Referência Blender: 38 postes (35 de pista + 3 da praça), 9 carros, 42 pessoas.
        assert!(d.lamps >= 20 && d.lamps <= 60, "postes {}", d.lamps);
        assert_eq!(d.lights.len(), d.lamps);
        assert!(d.cars >= 4 && d.cars <= 14, "carros {}", d.cars);
        assert!(d.people >= 20 && d.people <= 80, "pessoas {}", d.people);
        assert_eq!(d.wardrobe.c_out.len(), d.people);
        for (a, b) in d.wardrobe.c_out.iter().zip(d.wardrobe.c_skin.iter()) {
            assert!(a[..3].iter().all(|v| (0.01..=0.8001).contains(v)));
            assert!(b[..3].iter().all(|v| (0.01..=0.8001).contains(v)));
            assert_eq!(a[3], 1.0);
            assert_eq!(b[3], 1.0);
        }
        assert!(d.fences_vertices > 1000);
        assert!(d.tracks_vertices >= 34 * 7);
        let has = |n: &str| {
            d.collection
                .items
                .iter()
                .any(|it| matches!(it, CollectionItem::Placed(p) if p.name == n))
        };
        assert!(has("fences"));
        assert!(has("snowman"));
        assert!(has("tracks"));
        let villagers = d.collection.items.iter().find_map(|it| match it {
            CollectionItem::Instances(s) if s.name == "villagers" => Some(s.clone()),
            _ => None,
        });
        let v = villagers.expect("lote villagers");
        assert_eq!(v.mats.len(), d.people);
        assert_eq!(v.sources.len(), 120);
        assert!(v.which.iter().all(|&i| i < 120));
        // carros: 9 * 4 partes + carsnow_0..n + postes + cercas + tracks + snowman + villagers
        let parts = dressing::build();
        check_materials(&parts);
        let names: HashSet<&str> = parts.iter().map(|p| p.name.as_str()).collect();
        for n in ["fences", "snowman", "tracks"] {
            assert!(names.contains(n), "falta {n}");
        }
        assert!(parts.iter().any(|p| p.name.starts_with("carsnow_")));
        assert!(parts.iter().any(|p| p.name.starts_with("stand_hatch_")));
        assert!(parts.iter().any(|p| p.name.starts_with("villagers_")));
        // determinismo
        let d2 = dressing::build_with_lights();
        assert_eq!(d.lamps, d2.lamps);
        assert_eq!(d.cars, d2.cars);
        assert_eq!(d.people, d2.people);
        assert_eq!(d.fences_vertices, d2.fences_vertices);
        assert_eq!(d.tracks_vertices, d2.tracks_vertices);
    }

    #[test]
    fn smoke_spots_e_greybox() {
        let sp = smoke_spots::spots();
        // Referência Blender: 48 chaminés fumegam (varia com posições dos lotes/chaminés).
        assert!(sp.len() >= 20 && sp.len() <= 75, "fumaça {}", sp.len());
        assert_eq!(sp, smoke_spots::spots());
        for p in &sp {
            assert!(p.at[1] >= -60.0);
            assert_eq!(p.turn, (p.turn * 10.0).round() / 10.0);
            assert_eq!(p.scale, (p.scale * 100.0).round() / 100.0);
            assert!(p.tall >= 17.0 && p.tall <= 30.0);
            assert!(p.lift >= 7.0 && p.lift <= 16.0);
            assert!(p.density >= 0.6 && p.density <= 1.5);
        }
        let js = smoke_spots::steam_json(&sp);
        assert!(js.starts_with("[\n"));
        assert!(js.contains("\"at\""));
        assert!(smoke_spots::build().is_empty());

        let g = greybox::build();
        check_materials(&g);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].name, "grey");
        let (lo, hi) = bounds(&g);
        assert!(lo[0] < -100.0 && hi[0] > 100.0, "greybox x {lo:?}..{hi:?}");
        assert!(lo[1] < -30.0 && hi[1] > 300.0, "greybox y {lo:?}..{hi:?}");
        assert!(hi[2] > 30.0);
    }

    #[test]
    fn cena_completa_compacta_materiais_e_bounds() {
        let c = build_collection(&json!({}), 0);
        let infos = forest::batch_infos(&c);
        for n in ["spruce_near", "spruce_far", "bare_trees", "villagers"] {
            assert!(infos.iter().any(|b| b.name == n), "lote {n} ausente");
        }
        // conta objetos postos + lotes de instância (sem expandir árvores)
        let placed = c
            .items
            .iter()
            .filter(|it| matches!(it, CollectionItem::Placed(_)))
            .count();
        assert!(placed > 150, "objetos postos: {placed}");
        check_collection_materials(&c);
        // bounds da cena compacta (incluindo as instâncias de árvores)
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for pl in c.flatten() {
            let (a, b) = pl.mesh.bounds();
            for i in 0..8 {
                let corner = [
                    if i & 1 == 0 { a[0] } else { b[0] },
                    if i & 2 == 0 { a[1] } else { b[1] },
                    if i & 4 == 0 { a[2] } else { b[2] },
                ];
                let q = pl.matrix.point(corner);
                for k in 0..3 {
                    lo[k] = lo[k].min(q[k]);
                    hi[k] = hi[k].max(q[k]);
                }
            }
        }
        assert!(lo[0] < -7000.0 && hi[0] > 7000.0, "cena x {lo:?}..{hi:?}");
        assert!(lo[1] < -200.0 && hi[1] > 9000.0, "cena y {lo:?}..{hi:?}");
        assert!(
            lo[2] < 0.0 && hi[2] > 6400.0 && hi[2] < 6600.0,
            "cena z {lo:?}..{hi:?}"
        );
        let mats: HashSet<String> = c
            .items
            .iter()
            .flat_map(|it| match it {
                CollectionItem::Placed(p) => p.mesh.slots.clone(),
                CollectionItem::Instances(s) => {
                    s.sources.iter().flat_map(|m| m.slots.clone()).collect()
                }
            })
            .collect();
        // materiais das estações + pessoas + veículos + inverno
        for want in [
            "snow_ground",
            "alp",
            "snow_roof",
            "timber_dark",
            "plaster_white",
            "spire",
            "spruce",
            "bark",
            "veil",
            "win",
            "ppl_outer",
            "ppl_skin",
            "veh_paint",
            "lamp_glow",
            "print",
        ] {
            assert!(mats.contains(want), "cena sem material {want}");
        }
        assert!(mats.len() >= 60, "materiais distintos: {}", mats.len());
        // recortes e booleanos
        let only_terrain = build(&json!({"module": "terrain"}), 0);
        assert_eq!(only_terrain.len(), 4);
        assert_eq!(only_terrain[0].name, "near");
        assert_eq!(only_terrain[3].name, "ridge_behind");
        let only_grey = build(&json!({"module": "greybox"}), 0);
        assert_eq!(only_grey.len(), 1);
        assert!(only_grey[0].name == "grey");
        let sem_floresta = build_collection(&json!({"forest": false}), 0);
        let sem_names: Vec<String> = sem_floresta
            .items
            .iter()
            .filter_map(|it| match it {
                CollectionItem::Placed(p) => Some(p.name.clone()),
                _ => None,
            })
            .collect();
        assert!(!sem_names.iter().any(|n| n.starts_with("spruce_")));
        assert!(sem_names.iter().any(|n| n == "near"));
        assert!(sem_names.iter().any(|n| n.starts_with("house_")));
        let so_ceu = build(&json!({"only": ["sky_veil"]}), 0);
        assert_eq!(stats(&so_ceu), (1, 96, 24, 48));
        assert!(build(&json!({"only": ["smoke_spots"]}), 0).is_empty());
    }

    #[test]
    fn build_completo_e_deterministico() {
        fn meta(parts: &[Part]) -> Vec<(String, usize, usize, usize, Vec<String>, u32)> {
            parts
                .iter()
                .map(|p| {
                    let v0 = p.mesh.verts.first().map(|v| v[0].to_bits()).unwrap_or(0);
                    (
                        p.name.clone(),
                        p.mesh.verts.len(),
                        p.mesh.faces.len(),
                        p.mesh.ntris(),
                        p.mesh.slots.clone(),
                        v0,
                    )
                })
                .collect()
        }
        let a = build(&json!({}), 0);
        check_materials(&a);
        let sa = stats(&a);
        let ma = meta(&a);
        drop(a);
        let b = build(&json!({}), 3);
        check_materials(&b);
        let sb = stats(&b);
        let mb = meta(&b);
        assert_eq!(sa, sb);
        assert_eq!(ma, mb);
        assert!(sa.0 > 150 && sa.0 < 400, "partes: {}", sa.0);
        // geometria determinística (terreno 2,33M, igreja ~120k, céu 48, casas e floresta)
        assert!(sa.3 > 6_000_000 && sa.3 < 12_000_000, "tris: {}", sa.3);
        // ids
        let p = json!({"all": true});
        let all = build_collection(&p, 0);
        assert!(all.items.iter().any(|it| match it {
            CollectionItem::Placed(p) => p.name == "grey",
            _ => false,
        }));
    }
}
