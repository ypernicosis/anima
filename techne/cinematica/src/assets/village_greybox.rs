//! Port fiel de `examples/village/assets/greybox.py`: casas cinzentas nos lotes reais, para
//! julgar câmera, sol, céu e névoa antes de qualquer detalhe.

use crate::math::*;
use crate::mesh::{collection, Builder, Part};

use super::valley::{self, CHURCH};

pub fn build_collection() -> crate::mesh::Collection {
    let mut c = collection("greybox");
    let mut b = Builder::new("grey");
    for p in valley::plots() {
        let m = Mat4::t(p.x, p.y, p.z).mul(Mat4::r(p.yaw, 2));
        b.boxm(
            [-6.5, -4.5, -3.0],
            [6.5, 4.5, 6.0],
            "plaster",
            0.0,
            Some(m),
            None,
            "",
        );
        for s in [-1.0f32, 1.0] {
            let pts: Vec<V3> = [
                (-7.4f32, 5.6f32, 5.2f32),
                (7.4, 5.6, 5.2),
                (7.4, 0.0, 10.6),
                (-7.4, 0.0, 10.6),
            ]
            .iter()
            .map(|&(a, pp, q)| m.point([a, s * pp, q]))
            .collect();
            let face = if s < 0.0 {
                vec![vec![0u32, 1, 2, 3]]
            } else {
                vec![vec![3u32, 2, 1, 0]]
            };
            b.add(pts, face, "snow_roof", None, None, false);
        }
        b.quad_unit(
            m.point([-2.0, -4.56, 3.6]),
            m.point([2.0, -4.56, 3.6]),
            m.point([2.0, -4.56, 4.8]),
            m.point([-2.0, -4.56, 4.8]),
            "win",
            None,
        );
        b.quad_unit(
            m.point([6.56, -1.6, 3.6]),
            m.point([6.56, 1.6, 3.6]),
            m.point([6.56, 1.6, 4.8]),
            m.point([6.56, -1.6, 4.8]),
            "win",
            None,
        );
    }
    let (x, y, _l, yaw) = CHURCH;
    let z = valley::h(x, y);
    let m = Mat4::t(x, y, z).mul(Mat4::r(yaw, 2));
    b.boxm(
        [-10.0, -5.0, -3.0],
        [10.0, 5.0, 9.0],
        "plaster",
        0.0,
        Some(m),
        None,
        "",
    );
    b.boxm(
        [-15.0, -2.6, -3.0],
        [-10.0, 2.6, 20.0],
        "plaster",
        0.0,
        Some(m),
        None,
        "",
    );
    b.cyl(
        m.point([-12.5, 0.0, 20.0]),
        m.point([-12.5, 0.0, 36.0]),
        3.4,
        "copper",
        4,
        Some(0.0),
        true,
        None,
        true,
    );
    b.obj("grey", &mut c, None);
    c
}

pub fn build() -> Vec<Part> {
    build_collection().to_parts()
}
