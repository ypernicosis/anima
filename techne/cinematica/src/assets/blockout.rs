//! Port fiel de `source/assets/blockout.py` (kit cinematic-city-blender, MIT).
//!
//! Caixa cinza do layout usada para conferir o solve de câmera; não entra na cena final.

use crate::mesh::{collection, Builder, Part};
use serde_json::Value;

/// Volumes do layout (`LAY` do Python): 14 massas + piso.
pub const LAY: [([f32; 3], [f32; 3]); 14] = [
    ([-100.0, -131.3, 0.0], [-50.0, -20.0, 126.5]),
    ([22.0, -160.0, 0.0], [62.0, -97.0, 95.5]),
    ([32.5, -121.3, 95.0], [45.0, -107.3, 112.0]),
    ([47.6, -128.2, 0.0], [70.0, -106.0, 112.0]),
    ([18.0, -97.0, 0.0], [61.5, -51.0, 86.0]),
    ([-57.0, 4.5, 0.0], [-25.0, 66.0, 9.0]),
    ([-31.0, 20.0, 0.0], [-18.0, 30.0, 38.0]),
    ([-34.0, 55.0, 0.0], [-19.0, 62.0, 38.0]),
    ([14.5, 8.6, 0.0], [46.5, 28.6, 66.5]),
    ([13.4, -60.0, 0.0], [18.0, -9.0, 9.0]),
    ([42.0, -13.0, 0.0], [68.0, 30.0, 170.0]),
    ([69.0, -13.0, 0.0], [100.0, 30.0, 170.0]),
    ([-120.0, 105.0, 0.0], [-35.0, 140.0, 40.0]),
    ([-42.0, -110.0, 0.0], [-18.0, -74.5, 8.0]),
];

/// Porto de `blockout.build()`: um único objeto `blk` na coleção `blockout`.
pub fn build(_params: &Value, _seed: i64) -> Vec<Part> {
    let mut c = collection("blockout");
    let mut b = Builder::new("blk");
    for &(lo, hi) in LAY.iter() {
        b.boxm(lo, hi, "blk", 0.0, None, None, "");
    }
    b.boxm(
        [-120.0, -260.0, -1.0],
        [140.0, 230.0, 0.0],
        "blk",
        0.0,
        None,
        None,
        "",
    );
    b.obj("blk", &mut c, None);
    c.to_parts()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn blockout_estatisticas_do_python_e_determinismo() {
        let a = build(&json!({}), 0);
        let b = build(&json!({}), 7);
        assert_eq!(a.len(), 1, "um único objeto 'blk'");
        assert_eq!(a[0].name, "blk");
        assert_eq!(
            a[0].mesh.verts.len(),
            120,
            "15 caixas × 8 vértices (Python)"
        );
        assert_eq!(a[0].mesh.faces.len(), 90, "15 caixas × 6 faces (Python)");
        assert_eq!(a[0].mesh.ntris(), 180, "15 caixas × 12 triângulos (Python)");
        assert_eq!(a[0].mesh.slots, vec!["blk".to_string()]);
        let (lo, hi) = a[0].mesh.bounds();
        assert_eq!(lo, [-120.0, -260.0, -1.0]);
        assert_eq!(hi, [140.0, 230.0, 170.0]);
        // determinismo: mesmos vértices/faces/triângulos em builds repetidos
        assert_eq!(a[0].mesh.verts, b[0].mesh.verts);
        assert_eq!(a[0].mesh.ntris(), b[0].mesh.ntris());
        assert_eq!(a[0].mesh.faces.len(), b[0].mesh.faces.len());
        // LAY do Python: 14 massas + piso = 15 caixas
        assert_eq!(LAY.len(), 14);
        // 'blk' é o material stub do blockout no kit (não está no registry de 337);
        // material::shade devolve cinza neutro determinístico sem pânico.
        assert!(!crate::material::has("blk"));
    }
}
