//! Port fiel de `examples/village/assets/sky_veil.py`: nuvem alta fina que ainda pega o sol —
//! um único cartão transparente 9,5 km atrás dos picos, com faixas desenhadas pelo vento.
//! A visibilidade (`visible_shadow/diffuse/glossy = False`) não existe em `Part`; fica registrada
//! no relatório do módulo principal.

use crate::mesh::{collection, Builder, Collection, Part};

use super::util::linspace;

pub const NO_SHADOW: bool = true;

pub fn build_collection() -> Collection {
    let mut c = collection("sky_veil");
    let mut b = Builder::new("veil");
    let n = 24usize;
    let a: Vec<f32> = linspace(40.0, 140.0, n + 1)
        .into_iter()
        .map(|d| d.to_radians())
        .collect();
    let dist = 9500.0f32;
    for i in 0..n {
        let t1 = a[i + 1];
        let t0 = a[i];
        let p = [dist * t1.cos(), dist * t1.sin()];
        let q = [dist * t0.cos(), dist * t0.sin()];
        let u0 = (n - i - 1) as f32 / n as f32 * 16.6;
        let u1 = (n - i) as f32 / n as f32 * 16.6;
        let uv = Some([[u0, 0.0], [u1, 0.0], [u1, 6.2], [u0, 6.2]]);
        b.quad(
            [p[0], p[1], 300.0],
            [q[0], q[1], 300.0],
            [q[0], q[1], 6500.0],
            [p[0], p[1], 6500.0],
            "veil",
            uv,
            None,
        );
    }
    b.obj("veil", &mut c, None);
    c
}

pub fn build() -> Vec<Part> {
    build_collection().to_parts()
}
