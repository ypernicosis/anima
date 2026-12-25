//! Port fiel de `examples/village/assets/smoke_spots.py`: encontra os topos reais das chaminés
//! (via `houses.chimney_tops()`) e devolve os pontos de fumaça (`steam.json` no Python). Não
//! adiciona nada à geometria da cena.
//!
//! O script original grava `steam.json` no disco; este port não escreve arquivos: expõe
//! [`spots`] e [`steam_json`] (o mesmo conteúdo JSON) para o chamador gravar se quiser.

use crate::math::rng;
use crate::mesh::Part;

use super::houses;
use super::util::round_to;

/// Câmera do `shot.json` (x, y) usada para limitar a fumaça à vista.
pub const CAM_XY: (f32, f32) = (3.0, -68.0);

#[derive(Clone, Debug, PartialEq)]
pub struct SmokeSpot {
    pub at: [f32; 3],
    pub turn: f32,
    pub scale: f32,
    pub density: f32,
    pub tall: f32,
    pub lift: f32,
}

/// `smoke_spots.build()`: os topos de chaminé que soltam fumaça, na ordem dos lotes.
pub fn spots() -> Vec<SmokeSpot> {
    let mut r = rng("smoke");
    let k = CAM_XY;
    let mut out = Vec::new();
    for c in houses::chimney_tops() {
        let (x, y, z) = (c[0], c[1], c[2]);
        let d = ((x - k.0).powi(2) + (y - k.1).powi(2)).sqrt();
        if y < -60.0 || d > 330.0 {
            continue;
        }
        if r.random() > if d < 200.0 { 0.62 } else { 0.45 } {
            continue;
        }
        out.push(SmokeSpot {
            at: [round_to(x, 2), round_to(y, 2), round_to(z, 2)],
            turn: round_to(18.0 + r.normal(9.0), 1),
            scale: round_to(r.uniform(0.8, 1.2), 2),
            density: round_to(r.uniform(0.6, 1.5), 2),
            tall: round_to(r.uniform(17.0, 30.0), 1),
            lift: round_to(r.uniform(7.0, 16.0), 1),
        });
    }
    out
}

/// O conteúdo de `steam.json` como no `json.dumps` do Python (chaves na ordem do dict).
pub fn steam_json(list: &[SmokeSpot]) -> String {
    let mut s = String::from("[\n");
    for (i, p) in list.iter().enumerate() {
        s.push_str(&format!(
            "{{\"at\": [{:.2}, {:.2}, {:.2}], \"turn\": {:.1}, \"scale\": {:.2}, \"density\": {:.2}, \"tall\": {:.1}, \"lift\": {:.1}}}",
            p.at[0], p.at[1], p.at[2], p.turn, p.scale, p.density, p.tall, p.lift
        ));
        if i + 1 < list.len() {
            s.push(',');
        }
        s.push('\n');
    }
    s.push_str("]\n");
    s
}

/// O módulo não adiciona geometria à cena (como no Python).
pub fn build() -> Vec<Part> {
    Vec::new()
}
