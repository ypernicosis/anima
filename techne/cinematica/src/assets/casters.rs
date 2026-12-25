//! Port fiel de `source/assets/casters.py` — massa fora de câmera que molda o sol: uma laje
//! alta a oeste põe o telhado da torre esquerda na sombra (parapeito, topo do tanque e mastro
//! continuam iluminados). Verificação de raios do script: em direção ao sol um ponto anda
//! (-.537,+.843) por metro e sobe .51; raios da avenida, praça, R1 e R2 cruzam x=-150 ao norte
//! de y=128 ou acima de z=235.

use crate::math::Mat4;
use crate::mesh::{collection, Builder, Part};
use serde_json::Value;

fn arange(a: f64, b: f64, step: f64) -> Vec<f32> {
    if step == 0.0 {
        return Vec::new();
    }
    let n = ((b - a) / step).ceil();
    if !(n > 0.0) {
        return Vec::new();
    }
    (0..n as i64)
        .map(|i| (a + i as f64 * step) as f32)
        .collect()
}

/// Porto de `casters.build()`: uma única malha `caster_west` na coleção `casters`.
pub fn build(_params: &Value, _seed: i64) -> Vec<Part> {
    let mut c = collection("casters");
    let mut b = Builder::new("cast");
    let _r = crate::math::rng("cast"); // o script cria o stream; não sorteia nada
    b.boxm(
        [-172.0, -45.0, 0.0],
        [-150.0, 128.0, 211.0],
        "brick_grey",
        0.0,
        None,
        None,
        "",
    );
    b.boxm(
        [-168.0, -20.0, 211.0],
        [-155.0, 30.0, 219.0],
        "brick_grey",
        0.0,
        None,
        None,
        "",
    );
    b.boxm(
        [-166.0, 70.0, 211.0],
        [-157.0, 95.0, 216.0],
        "brick_grey",
        0.0,
        None,
        None,
        "",
    );
    for y in arange(-42.0, 126.0, 4.2) {
        for z in arange(6.0, 206.0, 3.9) {
            b.quad(
                [-149.9, y, z],
                [-149.9, y + 2.1, z],
                [-149.9, y + 2.1, z + 2.2],
                [-149.9, y, z + 2.2],
                "glass_curtain",
                None,
                None,
            );
        }
    }
    b.obj("caster_west", &mut c, None);
    c.to_parts()
}

// Silence unused import if Mat4 is only referenced in docs/API expectations.
#[allow(dead_code)]
fn _m() -> Mat4 {
    Mat4::IDENTITY
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashSet;

    #[test]
    fn casters_contagens_e_materiais() {
        let a = build(&json!({}), 0);
        let b = build(&json!({}), 0);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].name, "caster_west");
        assert_eq!(a[0].mesh.verts.len(), b[0].mesh.verts.len());
        assert_eq!(a[0].mesh.ntris(), b[0].mesh.ntris());
        assert_eq!(a[0].mesh.faces.len(), b[0].mesh.faces.len());
        // 3 caixas (8 vértices, 6 faces, 12 tris cada) + 40*52 quads de vidro
        let quads = 40 * 52;
        assert_eq!(a[0].mesh.verts.len(), 3 * 8 + quads * 4);
        assert_eq!(a[0].mesh.faces.len(), 3 * 6 + quads);
        assert_eq!(a[0].mesh.ntris(), 3 * 12 + quads * 2);
        let mats: HashSet<&str> = a[0].mesh.slots.iter().map(|s| s.as_str()).collect();
        assert_eq!(mats, ["brick_grey", "glass_curtain"].into_iter().collect());
        for s in &a[0].mesh.slots {
            assert!(crate::material::has(s), "material {s}");
        }
        // bounds: x -172..-149.9, y -45..128, z 0..219
        let (lo, hi) = a[0].mesh.bounds();
        assert!((lo[0] + 172.0).abs() < 1e-4 && (hi[0] + 149.9).abs() < 1e-4);
        assert!((lo[1] + 45.0).abs() < 1e-4 && (hi[1] - 128.0).abs() < 1e-4);
        assert!(lo[2].abs() < 1e-4 && (hi[2] - 219.0).abs() < 1e-4);
        // vértices idênticos entre builds
        for (va, vb) in a[0].mesh.verts.iter().zip(b[0].mesh.verts.iter()) {
            assert_eq!(va, vb);
        }
        // todos os vidros têm a mesma face e rnd (stream determinístico)
        let glass: Vec<_> = a[0]
            .mesh
            .faces
            .iter()
            .filter(|f| a[0].mesh.slots[f.mat as usize] == "glass_curtain")
            .collect();
        assert_eq!(glass.len(), quads);
        assert!(glass.iter().all(|f| !f.smooth && f.uv.len() == 4));
        // UVs do vidro vêm do box-map no plano YZ (normal em X): u = y, v = z
        let g0 = glass[0];
        let y0 =
            g0.v.iter()
                .map(|&i| a[0].mesh.verts[i as usize][1])
                .fold(f32::MAX, f32::min);
        assert!((g0.uv[0][0] - y0).abs() < 1e-3);
    }
}
