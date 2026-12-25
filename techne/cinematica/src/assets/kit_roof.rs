//! Port fiel de `source/assets/kit_roof.py` — o kit de props de telhado do cinematic-city-blender.
//!
//! **API pública principal**
//! - [`build`]: contrato de `assets::build` (`params`, `seed`) → `Vec<Part>`.
//!   - `{"kind": "tank_wood", ...params}` constrói aquele kind na origem.
//!   - `{"kind": "tank_wood", "variant": 2, ...}` varia o seed (offset do `variant`).
//!   - chaves de params podem vir no topo ou dentro de `"params": {...}`.
//!   - sem `"kind"` (ou `{"all": true}` / `"kind": "sheet"`) gera a **prancha de preview**
//!     com todos os kinds registrados, num grid determinístico de 11 m por célula.
//!   - kind desconhecido devolve vazio (use [`try_parts`] para o erro).
//! - [`put`] / [`try_put`]: equivalente a `K.put(kind, coll, matrix, seed, **params)` do
//!   Python: gera o corpo + rotores animados (bobinas `*_rotor`) e insere na `Collection`.
//! - [`put_into`]: cozinha o prop (já transformado por `matrix`, frame 0) dentro de um
//!   `Builder` existente (`stamp_mb`), sem consumir rnd do builder — útil para módulos
//!   como `tower_roof`, `r1_roof`, `r2_roof`, `signs`, `mid`, `triple`.
//! - [`objects`] / [`try_objects`]: devolve [`KitObject`] com `Arc<Mesh>`, matriz base e
//!   [`Spin`] (rpm, blades, phase, step, frames 0..241) para animar rotores.
//! - [`tris`], [`kind_names`], [`register_kind`] (kinds extras de outros módulos, como os
//!   `tr_*` de `tower_roof.py`), [`sheet`].
//!
//! **Runs de mundo** (também portados): [`duct_run`], [`pipe_run`], [`cable_run`],
//! [`railing`], [`ladder`], [`truss`], [`steel_grid`], [`trestle`], [`parapet_cap`],
//! [`debris`] e [`in_poly`].
//!
//! **Helpers** (`K._lathe`, `K._panels`, `K._louvre`, `K._pipe`, `K._valve`, ...): todos
//! reexportados no namespace deste módulo; os nomes com underscore do Python estão
//! disponíveis como aliases (`_lathe`, `_torus`, `_blob`, `_bf`, `_facing`, `_p`, ...).
//!
//! Notas de fidelidade: a geometria, materiais, UVs, atributos `rnd`, transforms e ordem
//! de chamadas seguem o Python. O gerador de números aleatórios é o `math::Rng`
//! determinístico do crate (CRC-32 do seed como no kit, mas stream próprio SplitMix64 em
//! vez do PCG64 do numpy); portanto kinds com ramificações aleatórias de geometria podem
//! variar a contagem para um mesmo seed, enquanto os kinds de contagem determinística
//! batem exatamente com a referência do Python. A `phase` dos rotores usa a mesma receita
//! (`seed`, índice da parte, translação arredondada) sobre o RNG do crate.

use crate::math::*;
use crate::mesh::{Builder, Collection, Mat4, Mesh, Part, Placed};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock};

#[path = "kit_roof_core.rs"]
pub mod kr_core;
#[path = "kit_roof_props.rs"]
mod props;
#[path = "kit_roof_props2.rs"]
mod props2;
#[path = "kit_roof_runs.rs"]
pub mod runs;

pub use kr_core::*;
pub use props::*;
pub use props2::*;
pub use runs::*;

// aliases com underscore usados pelos módulos irmãos do Python (`K._lathe`, ...)
pub use kr_core::add_fan as _add_fan;
pub use kr_core::bf as _bf;
pub use kr_core::blob as _blob;
pub use kr_core::bucket as _bucket;
pub use kr_core::cone_roof as _cone_roof;
pub use kr_core::copies as _copies;
pub use kr_core::curb as _curb;
pub use kr_core::decal_mesh as _decal_mesh;
pub use kr_core::face as _face;
pub use kr_core::facing as _facing;
pub use kr_core::flange as _flange;
pub use kr_core::foot as _foot;
pub use kr_core::frame_rect as _frame_rect;
pub use kr_core::glazed as _glazed;
pub use kr_core::guard as _guard;
pub use kr_core::handle as _handle;
pub use kr_core::ladder_fixed as _ladder;
pub use kr_core::lathe as _lathe;
pub use kr_core::loop_rect as _loop;
pub use kr_core::louvre as _louvre;
pub use kr_core::p_at as _p;
pub use kr_core::panels as _panels;
pub use kr_core::pipe as _pipe;
pub use kr_core::placard as _placard;
pub use kr_core::q_at as _q;
pub use kr_core::rail as _rail;
pub use kr_core::roof_hatch as _roof_hatch;
pub use kr_core::shroud as _shroud;
pub use kr_core::skid as _skid;
pub use kr_core::stand as _stand;
pub use kr_core::tank_pipes as _tank_pipes;
pub use kr_core::torus as _torus;
pub use kr_core::unit as _unit;
pub use kr_core::valve as _valve;
pub use kr_core::xbrace as _xbrace;

/// 35 kinds embutidos do arquivo Python (ordem alfabética).
pub const BUILTIN_KINDS: &[&str] = &[
    "ac_pad",
    "bird_spikes",
    "bucket_junk",
    "bulkhead",
    "cable_spool",
    "chiller_bank",
    "condenser",
    "cooling_tower",
    "crates",
    "elec_box",
    "exhaust_hood",
    "fan",
    "gas_bottle",
    "hatch",
    "hvac_duct_stub",
    "lattice_mast",
    "pallet",
    "plank_pile",
    "rtu",
    "sandbags",
    "sat_dish",
    "skylight_pyramid",
    "skylight_ridge",
    "split_unit",
    "stack",
    "tank_steel",
    "tank_wood",
    "tarp",
    "turbine",
    "tv_aerial",
    "vent_goose",
    "vent_mushroom",
    "vent_pipe",
    "whips",
    "window_ac",
];

/// Assinatura de um kind (equivalente a `def kind(mb, rr, **params)` retornando rotores).
pub type KindFn = fn(&mut Builder, &mut Rng, &Value) -> Vec<RotorPart>;

fn registry() -> &'static RwLock<HashMap<String, KindFn>> {
    static REG: OnceLock<RwLock<HashMap<String, KindFn>>> = OnceLock::new();
    REG.get_or_init(|| {
        let mut m: HashMap<String, KindFn> = HashMap::new();
        let b: [(&str, KindFn); 35] = [
            ("ac_pad", ac_pad),
            ("bird_spikes", bird_spikes),
            ("bucket_junk", bucket_junk),
            ("bulkhead", bulkhead),
            ("cable_spool", cable_spool),
            ("chiller_bank", chiller_bank),
            ("condenser", condenser),
            ("cooling_tower", cooling_tower),
            ("crates", crates),
            ("elec_box", elec_box),
            ("exhaust_hood", exhaust_hood),
            ("fan", fan),
            ("gas_bottle", gas_bottle),
            ("hatch", hatch),
            ("hvac_duct_stub", hvac_duct_stub),
            ("lattice_mast", lattice_mast),
            ("pallet", pallet),
            ("plank_pile", plank_pile),
            ("rtu", rtu),
            ("sandbags", sandbags),
            ("sat_dish", sat_dish),
            ("skylight_pyramid", skylight_pyramid),
            ("skylight_ridge", skylight_ridge),
            ("split_unit", split_unit),
            ("stack", stack),
            ("tank_steel", tank_steel),
            ("tank_wood", tank_wood),
            ("tarp", tarp),
            ("turbine", turbine),
            ("tv_aerial", tv_aerial),
            ("vent_goose", vent_goose),
            ("vent_mushroom", vent_mushroom),
            ("vent_pipe", vent_pipe),
            ("whips", whips),
            ("window_ac", window_ac),
        ];
        for (n, f) in b {
            m.insert(n.to_string(), f);
        }
        RwLock::new(m)
    })
}

/// Registra um kind extra (equivalente ao decorador `@K.kind`). Permite que
/// `tower_roof`, `r1_roof`, `r2_roof` etc. adicionem seus kinds ao mesmo registry de `put`.
pub fn register_kind(name: &str, f: KindFn) {
    if let Ok(mut m) = registry().write() {
        m.insert(name.to_string(), f);
    }
}

pub fn has_kind(name: &str) -> bool {
    registry()
        .read()
        .map(|m| m.contains_key(name))
        .unwrap_or(false)
}

/// Lista ordenada dos kinds registrados (embutidos + extras registrados).
pub fn kind_names() -> Vec<String> {
    let mut v: Vec<String> = registry()
        .read()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    v.sort();
    v
}

/// `Part(mesh, m, spin)` do Python + dados de animação.
#[derive(Clone, Debug)]
pub struct Spin {
    /// rpm assinado (`hand * rp`, ou 48 rpm do turbine).
    pub rpm: f32,
    pub blades: usize,
    /// fase 0..1 (mesma receita do `_spin`).
    pub phase: f32,
    /// passo em graus por frame (clip de `rpm*.25` em ±0.36*360/blades, escalado por `.9+.1*phase`).
    pub step_deg: f32,
    pub frame_start: f32,
    pub frame_end: f32,
}

impl Spin {
    pub fn new(rpm: f32, blades: usize, phase: f32) -> Self {
        let bl = blades.max(1) as f32;
        let lim = 0.36 * 360.0 / bl;
        let step_deg = (rpm * 0.25).clamp(-lim, lim) * (0.9 + 0.1 * phase);
        Spin {
            rpm,
            blades,
            phase,
            step_deg,
            frame_start: F0,
            frame_end: F1,
        }
    }
    /// Deslocamento euler Z (graus) somado ao Z base do rotor no frame dado
    /// (`phase*2π + radians(step*f)` como em `_spin`).
    pub fn offset_deg(&self, frame: f32) -> f32 {
        self.phase * 360.0 + self.step_deg * frame
    }
    /// Matriz do rotor no frame dado: `T(loc) @ Rz(offset) @ (W sem translação)` — reproduz
    /// `rotation_euler = (e.x, e.y, e.z + phase*2π + step*f)` do Blender.
    pub fn matrix_at(&self, base: Mat4, frame: f32) -> Mat4 {
        let loc = [base.0[3], base.0[7], base.0[11]];
        let mut lin = base;
        lin.0[3] = 0.0;
        lin.0[7] = 0.0;
        lin.0[11] = 0.0;
        Mat4::tv(loc)
            .mul(Mat4::r(self.offset_deg(frame), 2))
            .mul(lin)
    }
}

/// Objeto gerado: malha compartilhável + matriz base + animação de rotor opcional.
#[derive(Clone, Debug)]
pub struct KitObject {
    pub name: String,
    pub mesh: Arc<Mesh>,
    /// matriz base do objeto (antes do giro de fase do rotor); para não-rotores é a final.
    pub matrix: Mat4,
    pub spin: Option<Spin>,
    pub obj_rnd: f32,
}

impl KitObject {
    /// Matriz no frame 0 (inclui a fase do rotor, como os objetos já keyframed do Python).
    pub fn rest_matrix(&self) -> Mat4 {
        match &self.spin {
            Some(s) => s.matrix_at(self.matrix, s.frame_start),
            None => self.matrix,
        }
    }
    /// Matriz no frame pedido (0..241 para rotores; constante para o resto).
    pub fn matrix_at(&self, frame: f32) -> Mat4 {
        match &self.spin {
            Some(s) => s.matrix_at(self.matrix, frame),
            None => self.matrix,
        }
    }
}

struct GenObj {
    name: String,
    builder: Builder,
    base_matrix: Mat4,
    raw_spin: Option<(f32, usize)>,
}

fn generate(kind: &str, seed: i64, params: &Value, outer: Mat4) -> Result<Vec<GenObj>, String> {
    let f = registry()
        .read()
        .map_err(|_| "kit_roof: registry envenenado".to_string())?
        .get(kind)
        .copied();
    let Some(f) = f else {
        return Err(format!(
            "kit_roof: kind desconhecido {kind:?}; disponíveis: {:?}",
            kind_names()
        ));
    };
    let mut mb = Builder::new(&format!("kr_{}_{}", kind, seed));
    let mut rr = Rng::from_str(&format!("{}{}", kind, seed));
    let extras = f(&mut mb, &mut rr, params);
    let mut out = Vec::with_capacity(1 + extras.len());
    out.push(GenObj {
        name: kind.to_string(),
        builder: mb,
        base_matrix: outer,
        raw_spin: None,
    });
    for extra in extras {
        let mut bm = outer.mul(extra.matrix);
        // mantém exatamente a matriz do Python (sem normalizar)
        bm = bm;
        out.push(GenObj {
            name: format!("{}_rotor", kind),
            builder: extra.builder,
            base_matrix: bm,
            raw_spin: extra.spin,
        });
    }
    Ok(out)
}

fn phase_for(seed: i64, idx: usize, matrix: &Mat4) -> f32 {
    let x = matrix.0[3];
    let y = matrix.0[7];
    let z = matrix.0[11];
    let s = format!("{}{}[{:.2} {:.2} {:.2}]", seed, idx, x, y, z);
    Rng::from_str(&s).random()
}

fn build_objects(
    kind: &str,
    seed: i64,
    params: &Value,
    outer: Mat4,
) -> Result<Vec<KitObject>, String> {
    let gen = generate(kind, seed, params, outer)?;
    let mut out = Vec::with_capacity(gen.len());
    for (idx, g) in gen.into_iter().enumerate() {
        let mesh = Arc::new(g.builder.mesh(&format!("KR_{}", g.name)));
        let obj_rnd = Rng::from_str(&format!("kr_obj_{}_{}_{}", kind, seed, idx)).random();
        let spin = g.raw_spin.map(|(rpm, blades)| {
            let phase = phase_for(seed, idx, &g.base_matrix);
            Spin::new(rpm, blades, phase)
        });
        out.push(KitObject {
            name: g.name,
            mesh,
            matrix: g.base_matrix,
            spin,
            obj_rnd,
        });
    }
    Ok(out)
}

/// Objetos do kind com matriz base e spins (frame 0..241). Equivalente a `_parts` + `put`.
pub fn objects(kind: &str, seed: i64, params: &Value) -> Result<Vec<KitObject>, String> {
    build_objects(kind, seed, params, Mat4::IDENTITY)
}

pub fn try_objects(
    kind: &str,
    seed: i64,
    params: &Value,
    matrix: Mat4,
) -> Result<Vec<KitObject>, String> {
    build_objects(kind, seed, params, matrix)
}

fn objects_to_parts(objs: Vec<KitObject>, prefix: Option<&str>) -> Vec<Part> {
    objs.into_iter()
        .map(|o| {
            let rest = o.rest_matrix();
            let name = match prefix {
                Some(p) => format!("{}_{}", p, o.name),
                None => o.name.clone(),
            };
            let pl = Placed {
                name: name.clone(),
                mesh: o.mesh,
                matrix: rest,
                obj_rnd: o.obj_rnd,
            };
            let mut p = pl.to_part();
            p.name = name;
            p.rnd = o.obj_rnd;
            p
        })
        .collect()
}

fn parts_with_matrix(
    kind: &str,
    seed: i64,
    params: &Value,
    matrix: Mat4,
) -> Result<Vec<Part>, String> {
    let objs = build_objects(kind, seed, params, matrix)?;
    Ok(objects_to_parts(objs, None))
}

/// Partes de um kind (corpo + rotores) no frame 0, com a matriz externa aplicada.
pub fn try_parts(kind: &str, seed: i64, params: &Value, matrix: Mat4) -> Result<Vec<Part>, String> {
    parts_with_matrix(kind, seed, params, matrix)
}

/// Partes de um kind na origem (frame 0).
pub fn parts(kind: &str, seed: i64, params: &Value) -> Result<Vec<Part>, String> {
    parts_with_matrix(kind, seed, params, Mat4::IDENTITY)
}

/// Triângulos de um kind (todas as partes, como `K.tris(name, seed, **params)`).
pub fn tris(kind: &str, seed: i64, params: &Value) -> usize {
    objects(kind, seed, params)
        .map(|v| v.iter().map(|o| o.mesh.ntris()).sum())
        .unwrap_or(0)
}

/// Equivalente a `K.put(kind, coll, matrix, seed, **params)`: retorna os objetos
/// posicionados (corpo primeiro, depois rotores `*_rotor`), com frame 0 aplicado.
pub fn try_put(
    coll: &mut Collection,
    kind: &str,
    matrix: Mat4,
    seed: i64,
    params: &Value,
) -> Result<Vec<Placed>, String> {
    let objs = build_objects(kind, seed, params, matrix)?;
    let mut out = Vec::with_capacity(objs.len());
    for o in objs {
        let rest = o.rest_matrix();
        let p = crate::mesh::place(&o.mesh, rest, coll, Some(&o.name));
        out.push(p);
    }
    Ok(out)
}

/// `K.put(...)`; devolve vazio se o kind não existir (use [`try_put`] para o erro).
pub fn put(
    coll: &mut Collection,
    kind: &str,
    matrix: Mat4,
    seed: i64,
    params: &Value,
) -> Vec<Placed> {
    try_put(coll, kind, matrix, seed, params).unwrap_or_default()
}

/// Cozinha o prop (com `matrix`, frame 0) dentro de um `Builder` já existente.
/// Devolve `false` se o kind não existir (e não altera o builder).
pub fn put_into(b: &mut Builder, kind: &str, matrix: Mat4, seed: i64, params: &Value) -> bool {
    let gen = match generate(kind, seed, params, matrix) {
        Ok(g) => g,
        Err(_) => return false,
    };
    for (idx, g) in gen.into_iter().enumerate() {
        let final_m = match g.raw_spin {
            Some((rpm, blades)) => {
                let phase = phase_for(seed, idx, &g.base_matrix);
                Spin::new(rpm, blades, phase).matrix_at(g.base_matrix, 0.0)
            }
            None => g.base_matrix,
        };
        b.stamp_mb(&g.builder, &[final_m], false);
    }
    true
}

/// Prancha de preview com todos os kinds registrados, em grid determinístico (11 m/célula).
pub fn sheet(seed: i64) -> Vec<Part> {
    let names = kind_names();
    let n = names.len();
    if n == 0 {
        return Vec::new();
    }
    let cols = (n as f64).sqrt().ceil() as usize;
    let rows = (n + cols - 1) / cols;
    let cell = 11.0f32;
    let mut out: Vec<Part> = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let col = i % cols;
        let row = i / cols;
        let ox = (col as f32 - (cols as f32 - 1.0) / 2.0) * cell;
        let oy = ((rows as f32 - 1.0) / 2.0 - row as f32) * cell;
        if let Ok(ps) = parts(name, seed, &Value::Null) {
            for mut p in ps {
                for v in &mut p.mesh.verts {
                    v[0] += ox;
                    v[1] += oy;
                }
                p.name = format!("sheet_{}_{}", name, p.name);
                out.push(p);
            }
        }
    }
    out
}

fn variant_seed(seed: i64, params: &Value) -> i64 {
    match params.get("variant") {
        Some(Value::Number(n)) => seed.wrapping_add(
            n.as_i64()
                .unwrap_or_else(|| n.as_f64().unwrap_or(0.0) as i64),
        ),
        Some(Value::String(s)) => match s.trim().parse::<i64>() {
            Ok(v) => seed.wrapping_add(v),
            Err(_) => seed.wrapping_add(crc32(s.as_bytes()) as i64),
        },
        _ => seed,
    }
}

fn effective_params(params: &Value) -> Value {
    let mut map = serde_json::Map::new();
    if let Some(obj) = params.as_object() {
        if let Some(Value::Object(inner)) = obj.get("params") {
            for (k, v) in inner {
                map.insert(k.clone(), v.clone());
            }
        }
        for (k, v) in obj {
            if k == "kind" || k == "variant" || k == "params" || k == "all" || k == "seed" {
                continue;
            }
            map.insert(k.clone(), v.clone());
        }
    }
    Value::Object(map)
}

/// Contrato de `assets::build`:
/// - `{"kind": "<kind>", ...}` (params no topo ou em `"params"`) → aquele prop na origem;
/// - sem `"kind"` / `{"all": true}` / `"kind":"sheet"` → prancha de preview com todos os kinds;
/// - `"variant"` desloca o seed determinísticamente.
pub fn build(params: &Value, seed: i64) -> Vec<Part> {
    let eff_seed = variant_seed(seed, params);
    let kind_opt = params
        .get("kind")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    if let Some(kind) = kind_opt {
        let k = kind.trim().to_ascii_lowercase();
        if k == "all" || k == "sheet" || k == "preview" || k == "kit" {
            return sheet(eff_seed);
        }
        let ep = effective_params(params);
        return parts_with_matrix(&k, eff_seed, &ep, Mat4::IDENTITY).unwrap_or_default();
    }
    if params.get("all").and_then(|v| v.as_bool()) == Some(false) {
        let ep = effective_params(params);
        return parts_with_matrix("tank_wood", eff_seed, &ep, Mat4::IDENTITY).unwrap_or_default();
    }
    sheet(eff_seed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material;
    use serde_json::json;
    use std::collections::HashSet;

    fn check_materials(mesh: &Mesh, kind: &str) {
        for s in &mesh.slots {
            assert!(
                material::has(s),
                "kind {kind}: material {s:?} não existe em material::has"
            );
        }
    }

    fn stats_of(ps: &[Part]) -> (usize, usize, usize, usize) {
        let verts: usize = ps.iter().map(|p| p.mesh.verts.len()).sum();
        let faces: usize = ps.iter().map(|p| p.mesh.faces.len()).sum();
        let tris: usize = ps.iter().map(|p| p.mesh.ntris()).sum();
        (ps.len(), verts, faces, tris)
    }

    #[test]
    fn todos_os_kinds_tem_geometria_materiais_e_determinismo() {
        assert_eq!(BUILTIN_KINDS.len(), 35);
        for &kind in BUILTIN_KINDS {
            let ps = parts(kind, 0, &json!({})).unwrap_or_else(|e| panic!("{kind}: {e}"));
            assert!(!ps.is_empty(), "kind {kind} sem partes");
            assert!(
                ps[0].mesh.ntris() > 0,
                "kind {kind} sem triângulos no corpo"
            );
            for p in &ps {
                assert!(!p.mesh.faces.is_empty(), "kind {kind}: parte vazia");
                assert!(!p.mesh.verts.is_empty(), "kind {kind}: sem vértices");
                check_materials(&p.mesh, kind);
                let (lo, hi) = p.mesh.bounds();
                assert!(
                    lo.iter().chain(hi.iter()).all(|v| v.is_finite()),
                    "kind {kind}: bounds não finitos"
                );
                for f in &p.mesh.faces {
                    assert!(
                        f.rnd >= 0.0 && f.rnd < 1.0,
                        "kind {kind}: rnd fora de 0..1 ({})",
                        f.rnd
                    );
                    assert!(
                        f.v.iter().all(|&i| (i as usize) < p.mesh.verts.len()),
                        "kind {kind}: índice inválido"
                    );
                    assert_eq!(f.uv.len(), f.v.len(), "kind {kind}: uv/face desalinhado");
                }
            }
            // determinismo
            let a = parts(kind, 3, &json!({})).unwrap();
            let b = parts(kind, 3, &json!({})).unwrap();
            let sa = stats_of(&a);
            let sb = stats_of(&b);
            assert_eq!(sa, sb, "kind {kind}: não determinístico");
            assert_eq!(
                a[0].mesh.verts, b[0].mesh.verts,
                "kind {kind}: vértices diferem"
            );
            assert_eq!(
                a[0].mesh
                    .faces
                    .iter()
                    .map(|f| f.v.clone())
                    .collect::<Vec<_>>(),
                b[0].mesh
                    .faces
                    .iter()
                    .map(|f| f.v.clone())
                    .collect::<Vec<_>>(),
                "kind {kind}: faces diferem"
            );
        }
    }

    #[test]
    fn contagens_chave_batem_com_a_referencia_do_python() {
        // Números de referência do Blender/Python (seed 0, params padrão) para os kinds
        // cuja contagem de geometria não depende de ramos aleatórios.
        let expected: &[(&str, usize)] = &[
            ("tank_wood", 23430),
            ("tank_steel", 53338),
            ("fan", 3936),
            ("cooling_tower", 32658),
            ("chiller_bank", 31990),
            ("sat_dish", 4012),
            ("tv_aerial", 404),
            ("rtu", 13892),
            ("condenser", 5472),
            ("split_unit", 2230),
            ("ac_pad", 160),
            ("skylight_ridge", 1266),
            ("skylight_pyramid", 866),
            ("hatch", 524),
            ("vent_goose", 2820),
            ("vent_mushroom", 936),
            ("vent_pipe", 266),
            ("turbine", 1056),
            ("stack", 3704),
            ("exhaust_hood", 954),
            ("hvac_duct_stub", 678),
            ("elec_box", 808),
            ("bulkhead", 2428),
            ("bucket_junk", 2092),
            ("tarp", 8404),
            ("gas_bottle", 1204),
            ("sandbags", 900),
            ("cable_spool", 2480),
            ("bird_spikes", 1068),
        ];
        for (kind, want) in expected {
            let got = tris(kind, 0, &json!({}));
            assert_eq!(got, *want, "tris({kind}, 0) divergiu do Python");
        }
        // Kinds com ramos aleatórios de contagem (seed 0 do numpy → valores de referência
        // do Python entre parênteses); só checamos faixas amplas e plausibilidade.
        let ranges: &[(&str, usize, usize)] = &[
            ("lattice_mast", 18000, 40000), // ref 28514
            ("whips", 800, 1400),           // ref 1028
            ("window_ac", 900, 1200),       // ref 1018
            ("pallet", 500, 800),           // ref 696
            ("plank_pile", 500, 1200),      // ref 788
            // ref 1456 no numpy (1 ripado + 3 papelão); o RNG do crate sorteia 3 ripados + 1
            // papelão = 3568 (qualquer mistura dos 4 caixotes fica em 224..=5152).
            ("crates", 200, 5200),
        ];
        for &(kind, lo, hi) in ranges {
            let got = tris(kind, 0, &json!({}));
            assert!(
                got >= lo && got <= hi,
                "tris({kind},0)={got} fora de {lo}..={hi}"
            );
        }
    }

    #[test]
    fn put_into_e_put_produzem_as_mesmas_partes() {
        let mut a = Builder::new("combo");
        let mut coll = Collection::new("c");
        let params = json!({"kind": "fan", "r": 0.9});
        let m = Mat4::t(3.0, -2.0, 1.0).mul(Mat4::r(30.0, 2));
        assert!(put_into(&mut a, "fan", m, 5, &json!({"r": 0.9})));
        assert!(!put_into(&mut a, "nao_existe", m, 5, &json!({})));
        let placed = put(&mut coll, "fan", m, 5, &json!({"r": 0.9}));
        assert_eq!(placed.len(), 2); // corpo + rotor
        assert_eq!(placed[0].name, "fan");
        assert_eq!(placed[1].name, "fan_rotor");
        let mesh_a = a.mesh("combo");
        let mesh_c: usize = coll.flatten().iter().map(|p| p.mesh.ntris()).sum();
        assert_eq!(mesh_a.ntris(), mesh_c);
        assert_eq!(parts("fan", 5, &json!({"r": 0.9})).unwrap().len(), 2);
        let _ = params;
    }

    #[test]
    fn animacao_rotores_e_spin_exposta() {
        let objs = objects("fan", 0, &json!({"r": 1.2})).unwrap();
        assert_eq!(objs.len(), 2);
        assert!(objs[0].spin.is_none());
        let s = objs[1].spin.as_ref().expect("rotor com spin");
        assert_eq!(s.blades, 9);
        assert!(s.rpm.abs() > 10.0);
        assert!(s.phase >= 0.0 && s.phase < 1.0);
        assert!(s.step_deg.abs() <= 0.36 * 360.0 / 9.0 + 1e-4);
        let m0 = objs[1].matrix_at(0.0);
        let m1 = objs[1].matrix_at(120.0);
        assert!(m0.0.iter().chain(m1.0.iter()).all(|v| v.is_finite()));
        let t = objects("turbine", 0, &json!({})).unwrap();
        assert_eq!(t.len(), 2);
        assert_eq!(t[1].spin.as_ref().unwrap().rpm, 48.0);
        assert_eq!(t[1].spin.as_ref().unwrap().blades, 3);
    }

    #[test]
    fn build_aceita_kind_params_e_variant_e_sheet() {
        let p = json!({"kind": "tank_wood", "r": 1.8, "h": 3.2, "params": {"leg": 1.5}});
        let a = build(&p, 1);
        assert!(!a.is_empty());
        let b = build(
            &json!({"kind": "tank_wood", "r": 1.8, "h": 3.2, "leg": 1.5}),
            1,
        );
        assert_eq!(stats_of(&a), stats_of(&b));
        let v1 = build(&json!({"kind": "tank_wood", "variant": 1}), 1);
        let v2 = build(&json!({"kind": "tank_wood", "variant": 2}), 1);
        assert_eq!(stats_of(&v1), stats_of(&v2)); // contagem estável, geometria varia
        assert_ne!(v1[0].mesh.verts, v2[0].mesh.verts);
        assert!(build(&json!({"kind": "desconhecido"}), 0).is_empty());
        let sh = build(&json!({}), 0);
        let names: HashSet<&str> = sh.iter().map(|p| p.name.as_str()).collect();
        assert!(names.iter().any(|n| n.starts_with("sheet_tank_wood")));
        assert!(names.iter().any(|n| n.starts_with("sheet_cooling_tower")));
        assert!(sh.len() >= BUILTIN_KINDS.len());
        let tr = tris("tank_wood", 0, &json!({}));
        assert_eq!(tr, 23430);
        // variante muda o seed do stream: mesmo kind com seed+1
        assert_eq!(
            stats_of(&build(&json!({"kind": "whips", "variant": 1}), 0)),
            stats_of(&parts("whips", 1, &json!({})).unwrap())
        );
    }

    #[test]
    fn registry_aceita_kind_externo() {
        fn test_kind(mb: &mut Builder, _rr: &mut Rng, _p: &Value) -> Vec<RotorPart> {
            mb.boxx([0.0, 0.0, 0.0], [1.0, 1.0, 1.0], "concrete_dirty");
            Vec::new()
        }
        register_kind("zz_teste_externo", test_kind);
        assert!(has_kind("zz_teste_externo"));
        let ps = parts("zz_teste_externo", 0, &json!({})).unwrap();
        assert_eq!(ps.len(), 1);
        assert_eq!(ps[0].mesh.ntris(), 12);
        let mut coll = Collection::new("c");
        let pl = put(&mut coll, "zz_teste_externo", Mat4::IDENTITY, 0, &json!({}));
        assert_eq!(pl.len(), 1);
    }

    #[test]
    fn runs_de_mundo_geram_geometria_valida() {
        use crate::mesh::Collection as Coll;
        let mut c = Coll::new("runs");
        duct_run(
            &mut c,
            &[[0.0, 0.0, 1.0], [3.0, 0.0, 1.0], [3.0, 3.0, 1.0]],
            0.7,
            0.5,
            1,
            Some(0.0),
            GALV,
        );
        pipe_run(
            &mut c,
            &[[0.0, 2.0, 0.4], [4.0, 2.0, 0.4], [4.0, 5.0, 0.4]],
            0.08,
            2,
            2,
            Some(0.15),
            Some(0.0),
            GALV,
            true,
            false,
        );
        cable_run(
            &mut c,
            &[[0.0, -2.0, 0.02], [5.0, -2.0, 0.02]],
            0.016,
            4,
            3,
            false,
            0.25,
        );
        railing(
            &mut c,
            &[[0.0, 6.0, 0.0], [3.0, 6.0, 0.0], [3.0, 9.0, 0.0]],
            1.05,
            4,
            false,
            0.0,
            1.5,
            true,
            GALV,
            0.024,
        );
        ladder(
            &mut c,
            [0.0, 10.0, 0.0],
            [0.0, 10.0, 4.0],
            false,
            [0.0, -1.0, 0.0],
            5,
            GALV,
            0.9,
        );
        truss(
            &mut c,
            [0.0, 10.0, 5.0],
            [6.0, 10.0, 5.0],
            1.2,
            6,
            "metal_rust",
            0.16,
        );
        let mut sg = SteelGridOpt::default();
        sg.plates = 0.5;
        steel_grid(&mut c, [10.0, 0.0, 0.0], 2, 1, 2.6, 2.4, 2.6, 7, &sg);
        trestle(&mut c, 6.0, 4.0, 4.0, 8, None, &TrestleOpt::default());
        let mut po = ParapetOpt::default();
        po.closed = true;
        parapet_cap(
            &mut c,
            &[[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 3.0, 0.0]],
            9,
            &po,
        );
        let decals = debris(
            &mut c,
            &[[0.0, 0.0], [4.0, 0.0], [4.0, 3.0], [0.0, 3.0]],
            5.0,
            0.4,
            10,
            0.05,
            &[],
        );
        let flat = c.flatten();
        assert!(flat.len() >= 10, "runs: {}", flat.len());
        let total: usize = flat.iter().map(|p| p.mesh.ntris()).sum();
        assert!(total > 1000, "runs tris {total}");
        assert!(decals.iter().all(|p| p.mesh.ntris() == 2));
        for p in &flat {
            for s in &p.mesh.slots {
                assert!(material::has(s), "run slot {s}");
            }
            assert!(p.mesh.ntris() > 0);
        }
        // determinismo dos runs (nomes com contador global são ignorados)
        let mut c2 = Coll::new("runs2");
        duct_run(
            &mut c2,
            &[[0.0, 0.0, 1.0], [3.0, 0.0, 1.0], [3.0, 3.0, 1.0]],
            0.7,
            0.5,
            1,
            Some(0.0),
            GALV,
        );
        let a: Vec<usize> = c
            .flatten()
            .iter()
            .filter(|p| p.name.starts_with("KR_duct_"))
            .map(|p| p.mesh.ntris())
            .collect();
        let b: Vec<usize> = c2.flatten().iter().map(|p| p.mesh.ntris()).collect();
        assert_eq!(a, b);
        // in_poly simples
        let poly = [[0.0f32, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]];
        assert_eq!(in_poly(&[[1.0, 1.0], [3.0, 1.0]], &poly), vec![true, false]);
    }
}
