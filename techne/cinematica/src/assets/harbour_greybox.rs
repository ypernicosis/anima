//! Port fiel de `examples/harbour/assets/greybox.py`: caixas cinzas que testavam câmera,
//! sol e névoa antes de existir detalhe (1 objeto, 91 caixas, 728 verts, 1.092 tris).

use super::arange;
use crate::math::rng;
use crate::mesh::{collection, Builder, Part};
use serde_json::Value;

pub fn build(_params: &Value, _seed: i64) -> Vec<Part> {
    let mut c = collection("greybox");
    let mut b = Builder::new("grey");
    let g = "grey_test";
    b.boxm(
        [-260.0, -60.0, -4.0],
        [0.0, 700.0, 0.0],
        g,
        0.0,
        None,
        None,
        "",
    );
    b.boxm(
        [0.0, -60.0, -4.2],
        [900.0, 1500.0, -3.0],
        g,
        0.0,
        None,
        None,
        "",
    );
    b.boxm(
        [-104.0, 44.0, 0.0],
        [-62.0, 100.0, 11.0],
        g,
        0.0,
        None,
        None,
        "",
    );
    b.boxm(
        [-90.0, 52.0, 11.0],
        [-76.0, 92.0, 14.0],
        g,
        0.0,
        None,
        None,
        "",
    );
    for x in [-52i32, -76, -100, -124] {
        let mut r = rng(x);
        for y in arange(112.0, 330.0, 13.0) {
            let hgt = 2.6 * r.integers(2, 6) as f32;
            b.boxm(
                [x as f32, y, 0.0],
                [x as f32 + 15.5, y + 12.2, hgt],
                g,
                0.0,
                None,
                None,
                "",
            );
        }
    }
    b.boxm(
        [3.5, 66.0, -3.0],
        [33.5, 290.0, 9.0],
        g,
        0.0,
        None,
        None,
        "",
    );
    b.boxm(
        [5.0, 100.0, 9.0],
        [32.0, 250.0, 19.0],
        g,
        0.0,
        None,
        None,
        "",
    );
    b.boxm(
        [6.0, 256.0, 9.0],
        [31.0, 274.0, 34.0],
        g,
        0.0,
        None,
        None,
        "",
    );
    for y in [128.0f32, 222.0] {
        for x in [-3.5f32, -28.0] {
            for s in [-9.0f32, 9.0] {
                b.boxm(
                    [x - 0.8, y + s - 0.8, 0.0],
                    [x + 0.8, y + s + 0.8, 38.0],
                    g,
                    0.0,
                    None,
                    None,
                    "",
                );
            }
            b.boxm(
                [x - 0.8, y - 9.0, 14.0],
                [x + 0.8, y + 9.0, 16.0],
                g,
                0.0,
                None,
                None,
                "",
            );
        }
        b.boxm(
            [-48.0, y - 3.0, 36.0],
            [52.0, y + 3.0, 39.0],
            g,
            0.0,
            None,
            None,
            "",
        );
        b.boxm(
            [-5.0, y - 1.0, 39.0],
            [-2.0, y + 1.0, 58.0],
            g,
            0.0,
            None,
            None,
            "",
        );
    }
    b.obj("greybox", &mut c, None);
    c.to_parts()
}
