//! Port fiel do exemplo `examples/harbour` do repositório oficial
//! `cinematic-city-blender` (MIT): `quay.py`, `stacks.py`, `cranes.py`, `ship.py`,
//! `warehouse.py`, `far.py` e `greybox.py`.
//!
//! Cada módulo Python virou um submódulo público com o mesmo `build` (além dos helpers
//! de geometria expostos: [`stacks::mesh`], [`stacks::face`], [`quay::lamp_post`],
//! [`quay::high_mast`], [`quay::tractor`], [`quay::worker`], [`far::gull`],
//! [`far::shed`], [`ship::hw`], [`ship::stem`], [`ship::ztop`], [`cranes::crane`], ...).
//!
//! API principal: [`build`] monta a cena completa do harbour na ordem do `shot.json`
//! oficial (`quay`, `stacks`, `cranes`, `ship`, `warehouse`, `far`). O `greybox.py` é o
//! módulo de teste de câmera/luz do exemplo, fora da lista `modules` do `shot.json`;
//! fica disponível em [`greybox::build`] e entra no `build` com `{"greybox": true}`,
//! `{"modules": [..., "greybox"]}` ou `{"all": true}`.
//!
//! Recortes por `params`:
//! - `{"module": "stacks"}` ou `{"modules": ["quay", "stacks"]}` (aceita string com
//!   vírgulas) constrói só os módulos listados, na ordem pedida;
//! - booleanos `quay`, `stacks`, `cranes`, `ship`, `warehouse`, `far`, `greybox`
//!   ligam/desligam módulos (os seis do shot vêm ligados por padrão; `greybox` desligado);
//! - `"all": true` / `"todos": true` inclui os sete.
//!
//! O parâmetro `seed` existe pelo contrato de `assets::build`, mas o exemplo Python usa
//! seeds nominais fixos (`rng('quay')`, `rng('yard')`, `rng('far')`, `MB(('lamp', 12.0, 2))`,
//! ...), então o resultado não depende de `seed` (como `street.rs`). O RNG do crate é
//! SplitMix64 (mesmo CRC-32 de seed do kit, stream diferente do PCG64 do numpy) e o
//! `vehicles::text` usa o font vetorial do crate em vez do Bfont do Blender; os ramos
//! aleatórios de contagem (alturas dos containers, carga do navio/far, lixo, hastes)
//! e os letreiros diferem numericamente do Blender, mas a geometria determinística bate
//! com a referência (ver testes).

#[path = "harbour_cranes.rs"]
pub mod cranes;
#[path = "harbour_far.rs"]
pub mod far;
#[path = "harbour_greybox.rs"]
pub mod greybox;
#[path = "harbour_quay.rs"]
pub mod quay;
#[path = "harbour_ship.rs"]
pub mod ship;
#[path = "harbour_stacks.rs"]
pub mod stacks;
#[path = "harbour_warehouse.rs"]
pub mod warehouse;

use crate::math::{Mat4, Rng, V3};
use crate::mesh::{Builder, Collection, Part, Placed};
use serde_json::Value;
use std::sync::Arc;

/// Ordem oficial dos módulos do `examples/harbour/shot.json` (a cena renderizada).
pub const MODULES: [&str; 6] = ["quay", "stacks", "cranes", "ship", "warehouse", "far"];
/// Todos os módulos do exemplo, incluindo o `greybox.py` de teste.
pub const ALL_MODULES: [&str; 7] = [
    "quay",
    "stacks",
    "cranes",
    "ship",
    "warehouse",
    "far",
    "greybox",
];

/// `np.arange(start, stop, step)` (f64, resultado f32 como os vertices do kit).
pub(crate) fn arange(start: f64, stop: f64, step: f64) -> Vec<f32> {
    if step == 0.0 {
        return Vec::new();
    }
    let n = ((stop - start) / step).ceil();
    if !(n > 0.0) {
        return Vec::new();
    }
    (0..n as usize)
        .map(|i| (start + i as f64 * step) as f32)
        .collect()
}

/// `np.linspace(a, b, n)` (endpoint exato em b, como o numpy).
pub(crate) fn linspace(a: f64, b: f64, n: usize) -> Vec<f32> {
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![a as f32];
    }
    let step = (b - a) / (n - 1) as f64;
    (0..n)
        .map(|i| {
            if i == n - 1 {
                b as f32
            } else {
                (a + step * i as f64) as f32
            }
        })
        .collect()
}

/// `round()` do Python (empate para o par) em f64.
pub(crate) fn py_round(x: f64) -> f64 {
    let f = x.floor();
    let d = x - f;
    if (d - 0.5).abs() < 1e-9 {
        if (f as i64) % 2 == 0 {
            f
        } else {
            f + 1.0
        }
    } else if (d + 0.5).abs() < 1e-9 {
        let g = f - 1.0;
        if (g as i64) % 2 == 0 {
            g
        } else {
            f
        }
    } else {
        x.round()
    }
}

/// `str(float)` do Python para montar os seeds de `MB(('lamp', 12.0, 2))` etc.
pub(crate) fn py_float(x: f32) -> String {
    if x.is_finite() && x.fract() == 0.0 {
        format!("{:.1}", x)
    } else {
        format!("{}", x)
    }
}

/// `rng.integers(lo, hi)` com `lo` negativo (o `Rng::integers` do crate é usize).
pub(crate) fn integers_signed(r: &mut Rng, lo: i64, hi: i64) -> i64 {
    if hi <= lo {
        return lo;
    }
    lo + r.usize((hi - lo) as usize) as i64
}

/// `rng.choice(opcoes, p=probabilidades)` — um único `random()` como no numpy.
pub(crate) fn weighted_pick<'a>(r: &mut Rng, options: &'a [(&'a str, f32)]) -> &'a str {
    let u = r.random();
    let mut acc = 0.0f32;
    for &(name, p) in options {
        acc += p;
        if u < acc {
            return name;
        }
    }
    options.last().map(|o| o.0).unwrap_or("")
}

/// Insere um [`Part`] já pronto numa [`Collection`] (para o `V.put` de `vehicles.rs`, que
/// devolve `Vec<Part>` em vez de receber a coleção como o `put` do Python).
pub(crate) fn push_part(c: &mut Collection, p: Part) {
    c.add_placed(Placed {
        name: p.name,
        mesh: Arc::new(p.mesh),
        matrix: Mat4::IDENTITY,
        obj_rnd: p.rnd,
    });
}

/// Atalhos para os defaults do `MB` do Python (bevel 0, m None, rnd None, skip "").
pub(crate) fn bx(b: &mut Builder, lo: V3, hi: V3, mat: &str, bevel: f32) {
    b.boxm(lo, hi, mat, bevel, None, None, "");
}
pub(crate) fn beam0(b: &mut Builder, p0: V3, p1: V3, w: f32, h: f32, mat: &str) {
    b.beam(p0, p1, w, h, mat, [0.0, 0.0, 1.0], 0.0, None);
}
pub(crate) fn cyl0(b: &mut Builder, p0: V3, p1: V3, r: f32, mat: &str, seg: usize) {
    b.cyl(p0, p1, r, mat, seg, None, true, None, true);
}
pub(crate) fn cyl2(b: &mut Builder, p0: V3, p1: V3, r: f32, mat: &str, seg: usize, r2: f32) {
    b.cyl(p0, p1, r, mat, seg, Some(r2), true, None, true);
}
pub(crate) fn tube0(b: &mut Builder, pts: &[V3], r: f32, mat: &str, seg: usize, bend: Option<f32>) {
    b.tube(pts, r, mat, seg, bend, true, None);
}
pub(crate) fn quad0(b: &mut Builder, p0: V3, p1: V3, p2: V3, p3: V3, mat: &str) {
    b.quad(p0, p1, p2, p3, mat, None, None);
}
pub(crate) fn ring0(b: &mut Builder, c: V3, r_out: f32, r_in: f32, h: f32, mat: &str, seg: usize) {
    b.ring(c, r_out, r_in, h, mat, seg, None, None);
}

/// `vehicles.text` (letreiro no plano XY local de `m`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn text(
    b: &mut Builder,
    s: &str,
    m: Mat4,
    h: f32,
    mat: &str,
    wide: f32,
    bold: f32,
    bend: f32,
) {
    crate::assets::vehicles::text(b, s, m, h, mat, wide, bold, bend);
}

/// `vehicles.ell` (elipsoide).
#[allow(clippy::too_many_arguments)]
pub(crate) fn ell(
    b: &mut Builder,
    c: V3,
    r: V3,
    mat: &str,
    n: usize,
    m: Option<Mat4>,
    rnd: Option<f32>,
) {
    crate::assets::vehicles::ell(b, c, r, mat, n, m, rnd);
}

/// Converte um nome de módulo (aceita português/atalhos) para o nome canônico.
pub fn canonical_module(name: &str) -> Option<&'static str> {
    match name.trim().to_ascii_lowercase().as_str() {
        "quay" | "cais" => Some("quay"),
        "stacks" | "yard" | "pilhas" => Some("stacks"),
        "cranes" | "gruas" => Some("cranes"),
        "ship" | "navio" => Some("ship"),
        "warehouse" | "shed" | "armazem" => Some("warehouse"),
        "far" | "fundo" => Some("far"),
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
    // booleanos por módulo (os seis do shot vêm ligados; greybox só se pedido)
    let flags: [(&str, &[&str]); 7] = [
        ("quay", &["quay", "cais"]),
        ("stacks", &["stacks", "yard", "pilhas"]),
        ("cranes", &["cranes", "gruas"]),
        ("ship", &["ship", "navio"]),
        ("warehouse", &["warehouse", "shed", "armazem"]),
        ("far", &["far", "fundo"]),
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
    // ordem canônica quando o usuário só usou flags
    let order = ALL_MODULES;
    out.sort_by_key(|m| order.iter().position(|x| x == m).unwrap_or(99));
    out
}

/// Constrói um módulo específico do harbour (`"quay"`, `"stacks"`, `"cranes"`, `"ship"`,
/// `"warehouse"`, `"far"`, `"greybox"`). Devolve `None` para nome desconhecido.
pub fn build_module(name: &str, params: &Value, seed: i64) -> Option<Vec<Part>> {
    let m = canonical_module(name)?;
    Some(match m {
        "quay" => quay::build(params, seed),
        "stacks" => stacks::build(params, seed),
        "cranes" => cranes::build(params, seed),
        "ship" => ship::build(params, seed),
        "warehouse" => warehouse::build(params, seed),
        "far" => far::build(params, seed),
        "greybox" => greybox::build(params, seed),
        _ => return None,
    })
}

/// Contrato de `assets::build`: monta o harbour completo (módulos do `shot.json`) ou um
/// recorte conforme `params` (ver documentação do módulo).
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material;
    use serde_json::json;
    use std::collections::HashSet;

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
        let mut p = serde_json::Map::new();
        p.insert("modules".into(), json!(["ship", "quay"]));
        let sel = selected_modules(&Value::Object(p));
        assert_eq!(sel, vec!["ship", "quay"]);
        let sel = selected_modules(&json!({"module": "stacks"}));
        assert_eq!(sel, vec!["stacks"]);
        let sel = selected_modules(&json!({}));
        assert_eq!(sel, MODULES.to_vec());
        let sel = selected_modules(&json!({"all": true}));
        assert_eq!(sel, ALL_MODULES.to_vec());
        let sel = selected_modules(&json!({"greybox": true, "stacks": false}));
        assert!(!sel.contains(&"stacks"));
        assert_eq!(sel.last(), Some(&"greybox"));
        assert_eq!(sel.len(), 6);
        let sel = selected_modules(&json!({"modules": "quay,far"}));
        assert_eq!(sel, vec!["quay", "far"]);
        assert_eq!(canonical_module("navio"), Some("ship"));
        assert_eq!(canonical_module("desconhecido"), None);
    }

    #[test]
    fn greybox_bate_com_python() {
        // Referência Blender (harbour_greybox): 1 objeto, 91 caixas, 728 verts, 546 faces,
        // 1092 tris, bounds exatos (as alturas aleatórias não mudam a contagem).
        let p = greybox::build(&json!({}), 0);
        assert_eq!(stats(&p), (1, 728, 546, 1092));
        assert_eq!(p[0].name, "greybox");
        assert_eq!(p[0].mesh.slots, vec!["grey_test".to_string()]);
        let (lo, hi) = bounds(&p);
        assert_eq!(lo, [-260.0, -60.0, -4.2]);
        assert_eq!(hi, [900.0, 1500.0, 58.0]);
        // `grey_test` não é material do registry: no Python vira o stub cinza de `core.mat`
        // (mesmo comportamento de `material::shade` para nomes desconhecidos).
        let q = greybox::build(&json!({}), 7);
        let (sa, sb) = (stats(&p), stats(&q));
        assert_eq!(sa, sb);
        assert_eq!(p[0].mesh.faces.len(), q[0].mesh.faces.len());
        // determinismo vértice a vértice (seeds nominais fixos, independente de seed)
        assert_eq!(p[0].mesh.verts, q[0].mesh.verts);
        for (fa, fb) in p[0].mesh.faces.iter().zip(q[0].mesh.faces.iter()) {
            assert_eq!(fa.v, fb.v);
            assert_eq!(fa.mat, fb.mat);
            assert_eq!(fa.uv, fb.uv);
        }
    }

    #[test]
    fn quay_geometria_deterministica_bate_com_python() {
        // Referência Blender do módulo quay (objetos sem texto/font e sem ramos RNG de
        // contagem): slabs, cope, reachstacker, bollards, fenders, lamps, masts, tractors,
        // men, cones, coils, forks, sea.
        let parts = quay::build(&json!({}), 0);
        check_materials(&parts);
        let by_name = |name: &str| -> &Part {
            parts
                .iter()
                .find(|p| p.name == name)
                .unwrap_or_else(|| panic!("peça {name} ausente"))
        };
        assert_eq!(
            stats(std::slice::from_ref(by_name("slabs"))),
            (1, 73988, 40074, 67820)
        );
        assert_eq!(
            stats(std::slice::from_ref(by_name("cope"))),
            (1, 11832, 7794, 14868)
        );
        assert_eq!(
            stats(std::slice::from_ref(by_name("reachstacker"))),
            (1, 1172, 336, 852)
        );
        assert_eq!(stats(std::slice::from_ref(by_name("sea"))), (1, 8, 2, 4));
        let group = |prefix: &str| -> Vec<&Part> {
            parts
                .iter()
                .filter(|p| p.name.starts_with(prefix))
                .collect()
        };
        let gstats = |prefix: &str| -> (usize, usize, usize, usize) {
            let g = group(prefix);
            let verts: usize = g.iter().map(|p| p.mesh.verts.len()).sum();
            let faces: usize = g.iter().map(|p| p.mesh.faces.len()).sum();
            let tris: usize = g.iter().map(|p| p.mesh.ntris()).sum();
            (g.len(), verts, faces, tris)
        };
        // (n, verts, faces, tris) da referência Blender
        assert_eq!(gstats("bollards_"), (29, 7656, 1450, 4756));
        assert_eq!(gstats("fenders_"), (34, 13872, 4726, 10336));
        assert_eq!(gstats("lamps_"), (15, 8972, 3104, 6452));
        assert_eq!(gstats("masts_"), (5, 5210, 2215, 4220));
        assert_eq!(gstats("tractors_"), (7, 14980, 4214, 10808));
        assert_eq!(gstats("men_"), (22, 19360, 6490, 13728));
        assert_eq!(gstats("cones_"), (10, 1920, 540, 1320));
        assert_eq!(gstats("coils_"), (14, 7056, 1932, 3864));
        assert_eq!(gstats("forks_"), (3, 2088, 624, 1560));
        // loads: 5 containers; geometria com texto usa o font vetorial do crate (contagem
        // de vértices difere do Bfont do Blender), mas o número de cópias e materiais é o mesmo.
        let loads = group("loads_");
        assert_eq!(loads.len(), 5);
        let load_mats: HashSet<&str> = loads
            .iter()
            .flat_map(|p| p.mesh.slots.iter().map(String::as_str))
            .collect();
        for m in [
            "hb_cont",
            "hb_mark",
            "interior_dark",
            "metal_galv",
            "metal_galv_dirty",
            "rubber_black",
        ] {
            assert!(load_mats.contains(m), "loads sem material {m}");
        }
        // timber/knheaps (madeira) e debris variam com o RNG; verificam-se faixas e a malha base
        let timber = group("timber_");
        assert!(
            timber.len() >= 15 && timber.len() <= 45,
            "timber: {}",
            timber.len()
        );
        // malha base do feixe (16*13 ripas + 3*2 tábuas etc: 8*13 + 3 + 2 = 109 caixas)
        let tmesh = quay::timber_mesh();
        assert_eq!(tmesh.ntris(), 109 * 12);
        // malha do cone/fork/lamp batem com a referência do Python
        let lamp2 = quay::lamp_post(12.0, 2);
        let lamp1 = quay::lamp_post(12.0, 1);
        assert_eq!(
            (lamp2.verts.len(), lamp2.faces.len(), lamp2.ntris()),
            (628, 218, 452)
        );
        assert_eq!(
            (lamp1.verts.len(), lamp1.faces.len(), lamp1.ntris()),
            (404, 135, 288)
        );
        // bounds global do quay (mar e cais)
        let (lo, hi) = bounds(&parts);
        assert!(lo[0] <= -6000.0 && hi[0] >= 6000.0, "x {lo:?} {hi:?}");
        assert!(lo[1] <= -200.0 && hi[1] >= 7000.0, "y {lo:?} {hi:?}");
        assert!(lo[2] <= -5.0 && hi[2] >= 27.0, "z {lo:?} {hi:?}");
        // determinismo completo (os seeds nominais são fixos)
        let again = quay::build(&json!({}), 0);
        assert_eq!(stats(&parts), stats(&again));
    }

    #[test]
    fn stacks_e_containers_fieis() {
        // Constantes e placement do Python.
        assert_eq!(stacks::BLOCKS, [-53.5, -80.0, -106.5, -133.0]);
        assert_eq!(stacks::W, 2.44);
        assert_eq!(stacks::H, 2.59);
        assert_eq!(stacks::NAMES.len(), 6);
        // face() de stacks.py: W/E/S/T são produtos exatos de T e R.
        let f = stacks::face(1.0, 2.0, 3.0, 'W');
        let expect = Mat4::t(1.0, 2.0, 3.0)
            .mul(Mat4::r(-90.0, 2))
            .mul(Mat4::r(90.0, 0));
        for i in 0..16 {
            assert!((f.0[i] - expect.0[i]).abs() < 1e-6, "W[{i}]");
        }
        let s = stacks::face(0.0, 0.0, 0.0, 'S');
        for i in 0..16 {
            let e = Mat4::r(90.0, 0).0[i];
            assert!((s.0[i] - e).abs() < 1e-6, "S[{i}]");
        }
        // Container: base centre na origem, eixo longo Y, 12.19 x 2.44 x 2.59 (+ detalhes).
        let m = stacks::mesh(12.19, 0);
        let (lo, hi) = m.bounds();
        assert!(
            (lo[0] + 1.26).abs() < 0.15 && (hi[0] - 1.26).abs() < 0.15,
            "x {lo:?}..{hi:?}"
        );
        assert!(
            (lo[1] + 6.13).abs() < 0.2 && (hi[1] - 6.13).abs() < 0.2,
            "y {lo:?}..{hi:?}"
        );
        assert!(
            lo[2] <= 0.0 && hi[2] >= 2.59 && hi[2] < 2.75,
            "z {lo:?}..{hi:?}"
        );
        let body_mats: HashSet<String> = m.slots.iter().cloned().collect();
        for want in [
            "hb_cont",
            "hb_mark",
            "interior_dark",
            "metal_galv",
            "metal_galv_dirty",
            "rubber_black",
        ] {
            assert!(body_mats.contains(want), "container sem {want}");
        }
        check_materials(&[Part {
            name: "cont".into(),
            mesh: (*m).clone(),
            rnd: 0.0,
        }]);
        // 20-foot tem o mesmo perfil e metade do comprimento.
        let s6 = stacks::mesh(6.06, 1);
        let (lo6, hi6) = s6.bounds();
        assert!(
            hi6[1] - lo6[1] < 6.5 && hi6[1] - lo6[1] > 5.8,
            "20ft y {lo6:?}..{hi6:?}"
        );
        // A geometria do container independe do seed de build e é cacheada.
        let m_again = stacks::mesh(12.19, 0);
        assert!(Arc::ptr_eq(&m, &m_again));
        // Build do módulo: yard com partes e bounds coerentes; contagem de containers pode
        // variar com o RNG (alturas/twins/loose), mas fica na vizinhança da referência (1154).
        let a = stacks::build(&json!({}), 0);
        let b = stacks::build(&json!({}), 0);
        assert_eq!(stats(&a), stats(&b));
        check_materials(&a);
        assert!(a.len() > 800 && a.len() < 1500, "containers: {}", a.len());
        let (lo, hi) = bounds(&a);
        assert!(lo[0] < -130.0 && hi[0] > -39.0, "x {lo:?}..{hi:?}");
        assert!(
            lo[1] > 62.0 && lo[1] < 70.0 && hi[1] > 340.0,
            "y {lo:?}..{hi:?}"
        );
        assert!(lo[2] >= 0.0 && hi[2] > 10.0, "z {lo:?}..{hi:?}");
        for p in &a {
            assert!(p.name.starts_with("yard40_") || p.name.starts_with("yard20_"));
        }
    }

    #[test]
    fn cranes_ship_warehouse_far_estrutura_e_referencias() {
        // cranes: 2 guindastes + 2 containers no spreader (texto difere do Bfont).
        let cr = cranes::build(&json!({}), 0);
        check_materials(&cr);
        assert_eq!(cr.len(), 4);
        let names: Vec<&str> = cr.iter().map(|p| p.name.as_str()).collect();
        assert!(names.contains(&"sts4") && names.contains(&"sts5"));
        assert_eq!(
            cr.iter().filter(|p| p.name.starts_with("cont_12_")).count(),
            2
        );
        let (lo, hi) = bounds(&cr);
        assert!(lo[0] <= -50.3 && hi[0] >= 56.3, "cranes x {lo:?}..{hi:?}");
        assert!(
            lo[1] > 123.0 && lo[1] < 124.0 && hi[1] > 237.0 && hi[1] < 238.0,
            "cranes y {lo:?}..{hi:?}"
        );
        assert!(
            lo[2] > 0.0 && hi[2] > 64.0 && hi[2] < 65.0,
            "cranes z {lo:?}..{hi:?}"
        );
        let sts4 = cr.iter().find(|p| p.name == "sts4").unwrap();
        let sts5 = cr.iter().find(|p| p.name == "sts5").unwrap();
        // mesmos materiais do Python (18)
        for m in [
            "hb_crane",
            "hb_crane_white",
            "hb_mark",
            "hb_safety",
            "hb_cabin",
            "veh_glass_tint",
            "metal_alu",
            "metal_louvre_dark",
        ] {
            assert!(sts4.mesh.slots.iter().any(|s| s == m), "sts4 sem {m}");
            assert!(sts5.mesh.slots.iter().any(|s| s == m), "sts5 sem {m}");
        }
        let (l4, h4) = sts4.mesh.bounds();
        assert!(
            (l4[0] + 50.4).abs() < 0.6 && (h4[0] - 56.4).abs() < 0.6,
            "sts4 x {l4:?} {h4:?}"
        );
        assert!(
            (l4[2] - 0.06).abs() < 1.0 && (h4[2] - 64.8).abs() < 1.0,
            "sts4 z {l4:?} {h4:?}"
        );

        // ship: hull + 4 props K.put + deckcargo + gear + 2 railings + pipe = 258 partes
        // na referência (deckcargo 249 depende do RNG; gear/hull/railings/pipe fixos).
        let sh = ship::build(&json!({}), 0);
        check_materials(&sh);
        let gear = sh.iter().find(|p| p.name == "gear").expect("gear");
        // Referência Blender exata (sem texto no gear): 34500/12499/25664.
        assert_eq!(
            (
                gear.mesh.verts.len(),
                gear.mesh.faces.len(),
                gear.mesh.ntris()
            ),
            (34500, 12499, 25664)
        );
        assert!(sh.iter().any(|p| p.name == "hull"));
        assert_eq!(
            sh.iter()
                .filter(|p| p.name.starts_with("deckcargo_"))
                .count()
                > 100,
            true
        );
        assert!(sh.iter().any(|p| p.name.starts_with("KR_railing_")));
        assert!(sh.iter().any(|p| p.name.starts_with("KR_pipes_")));
        let (lo, hi) = bounds(&sh);
        assert!(lo[0] < 0.0 && hi[0] > 33.0, "ship x {lo:?}..{hi:?}");
        assert!(lo[1] < 50.0 && hi[1] > 300.0, "ship y {lo:?}..{hi:?}");
        assert!(lo[2] > -4.0 && hi[2] > 40.0, "ship z {lo:?}..{hi:?}");
        // determinismo do gear (mesmo RNG de builder nominal)
        let sh2 = ship::build(&json!({}), 0);
        let gear2 = sh2.iter().find(|p| p.name == "gear").unwrap();
        assert_eq!(gear.mesh.verts, gear2.mesh.verts);

        // warehouse: shed + parapet + plant; bounds do galpão e materiais do shed.
        let wh = warehouse::build(&json!({}), 0);
        check_materials(&wh);
        let shed = wh.iter().find(|p| p.name == "shed").expect("shed");
        assert!(shed.mesh.slots.iter().any(|s| s == "hb_sheet"));
        assert!(shed.mesh.slots.iter().any(|s| s == "brick_red"));
        assert!(shed.mesh.slots.iter().any(|s| s == "roof_tar"));
        assert!(shed.mesh.slots.iter().any(|s| s == "glass_window"));
        assert!(wh.iter().any(|p| p.name.starts_with("KR_parapet_")));
        let (lo, hi) = bounds(&wh);
        assert!(
            lo[0] > -107.0 && lo[0] < -105.0,
            "warehouse x {lo:?}..{hi:?}"
        );
        assert!(hi[0] < -60.0 && hi[0] > -64.0, "warehouse x {lo:?}..{hi:?}");
        assert!(lo[1] > 43.0 && lo[1] < 45.0, "warehouse y {lo:?}..{hi:?}");
        assert!(hi[1] > 101.0 && hi[1] < 104.0, "warehouse y {lo:?}..{hi:?}");
        assert!(
            lo[2] >= 0.0 && hi[2] > 25.0 && hi[2] < 30.0,
            "warehouse z {lo:?}..{hi:?}"
        );

        // far: tug e gulls batem exatos; far inclui silos/galpões/navio/hills.
        let fa = far::build(&json!({}), 0);
        check_materials(&fa);
        let tug = fa.iter().find(|p| p.name == "tug").expect("tug");
        assert_eq!(
            (tug.mesh.verts.len(), tug.mesh.faces.len(), tug.mesh.ntris()),
            (1156, 280, 722)
        );
        let gulls: Vec<&Part> = fa
            .iter()
            .filter(|p| p.name.starts_with("gullflock_"))
            .collect();
        assert_eq!(gulls.len(), 35);
        let gv: usize = gulls.iter().map(|p| p.mesh.verts.len()).sum();
        let gf: usize = gulls.iter().map(|p| p.mesh.faces.len()).sum();
        let gt: usize = gulls.iter().map(|p| p.mesh.ntris()).sum();
        assert_eq!((gv, gf, gt), (4830, 1155, 2835));
        let farp = fa.iter().find(|p| p.name == "far").expect("far");
        assert!(farp.mesh.slots.iter().any(|s| s == "soil"));
        assert!(farp.mesh.slots.iter().any(|s| s == "hb_sheet"));
        let (lo, hi) = bounds(&fa);
        assert!(lo[0] <= -1400.0 && hi[0] >= 1200.0, "far x {lo:?}..{hi:?}");
        assert!(hi[1] <= 1760.01 && lo[1] < 60.0, "far y {lo:?}..{hi:?}");
        assert!(lo[2] <= -5.0 && hi[2] > 65.0, "far z {lo:?}..{hi:?}");
        // determinismo do módulo far (mesmos seeds nominais)
        let fa2 = far::build(&json!({}), 0);
        assert_eq!(stats(&fa), stats(&fa2));
    }

    #[test]
    fn build_completo_monta_cena_do_shot_json() {
        let all = build(&json!({}), 0);
        check_materials(&all);
        let (p, v, f, t) = stats(&all);
        // Referência Blender (stream numpy PCG64 + fonte Bfont), somando os módulos do
        // shot.json: 2.951 partes / 4.963.146 verts / 2.959.219 faces / 5.117.007 tris.
        // O RNG SplitMix64 muda os ramos de contagem (containers, carga, lixo, paletes)
        // e o font vetorial muda os letreiros; por isso as faixas amplas.
        assert!(p > 2400 && p < 3600, "partes: {p}");
        assert!(v > 4_000_000 && v < 6_500_000, "verts: {v}");
        assert!(f > 2_100_000 && f < 3_500_000, "faces: {f}");
        assert!(t > 4_000_000 && t < 6_500_000, "tris: {t}");
        let mats: HashSet<&str> = all
            .iter()
            .flat_map(|q| q.mesh.slots.iter().map(String::as_str))
            .collect();
        // 103 materiais base distintos na união dos módulos (Python: ~103 após tirar
        // sufixos .001 do Blender).
        assert!(
            mats.len() >= 90 && mats.len() <= 120,
            "materiais: {}",
            mats.len()
        );
        let has = |name: &str| all.iter().any(|q| q.name == name);
        let any = |prefix: &str| all.iter().any(|q| q.name.starts_with(prefix));
        for name in [
            "slabs",
            "cope",
            "sea",
            "reachstacker",
            "sts4",
            "sts5",
            "cont_12_4",
            "cont_12_2",
            "hull",
            "gear",
            "shed",
            "tug",
            "far",
        ] {
            assert!(has(name), "peça {name} ausente no build completo");
        }
        for prefix in [
            "bollards_",
            "fenders_",
            "lamps_",
            "yard40_",
            "yard20_",
            "deckcargo_",
            "KR_railing_",
            "KR_pipes_",
            "KR_parapet_",
            "gullflock_",
        ] {
            assert!(any(prefix), "instâncias {prefix} ausentes");
        }
        assert!(
            !has("greybox"),
            "greybox não faz parte dos modules do shot.json"
        );
        let (lo, hi) = bounds(&all);
        assert!(lo[0] <= -6000.0 && hi[0] >= 6000.0, "x {lo:?}..{hi:?}");
        assert!(lo[1] <= -200.0 && hi[1] >= 7000.0, "y {lo:?}..{hi:?}");
        assert!(
            lo[2] <= -5.0 && hi[2] > 65.0 && hi[2] < 80.0,
            "z {lo:?}..{hi:?}"
        );
    }

    #[test]
    fn build_geral_recortes_e_determinismo() {
        let only_grey = build(&json!({"module": "greybox"}), 0);
        assert_eq!(stats(&only_grey), (1, 728, 546, 1092));
        let only_quay = build(&json!({"modules": ["quay"]}), 0);
        assert_eq!(only_quay.iter().filter(|p| p.name == "slabs").count(), 1);
        let grey_plus = build(&json!({"greybox": true}), 0);
        assert!(grey_plus.iter().any(|p| p.name == "greybox"));
        assert!(grey_plus.iter().any(|p| p.name == "slabs"));
        assert!(grey_plus.iter().any(|p| p.name == "sts4"));
        assert!(grey_plus.iter().any(|p| p.name == "hull"));
        assert!(grey_plus.iter().any(|p| p.name == "shed"));
        assert!(grey_plus.iter().any(|p| p.name == "tug"));
        // determinismo de um recorte multi-módulo (quay + far)
        let a = build(&json!({"modules": ["quay", "far"]}), 0);
        let b = build(&json!({"modules": ["quay", "far"]}), 3);
        assert_eq!(a.len(), b.len());
        assert_eq!(stats(&a), stats(&b));
        for (pa, pb) in a.iter().zip(b.iter()) {
            // os nomes KR_* do kit_roof usam um contador global (muda entre builds);
            // todo o resto (e a geometria) precisa ser idêntico.
            if !pa.name.starts_with("KR_") {
                assert_eq!(pa.name, pb.name);
            }
            assert_eq!(pa.mesh.verts, pb.mesh.verts, "peça {}", pa.name);
            assert_eq!(pa.mesh.ntris(), pb.mesh.ntris(), "peça {}", pa.name);
        }
    }
}
