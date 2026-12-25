// Port of KiCad 10.0.8 qa/tests/libs/kimath/geometry/test_ellipse_to_bezier.cpp.

use crate::geom::V2D;
use crate::geom::bezier_curves::{Bezier, transform_ellipse_to_beziers};
use crate::geom::eda_angle::{ANGLE_0, ANGLE_180, EdaAngle, FULL_CIRCLE};
use crate::geom::ellipse::Ellipse;

const MAX_ERROR: f64 = 0.01;

type Pt = (f64, f64);

fn bezier(b: [Pt; 4]) -> Bezier {
    let v = |p: Pt| V2D::new(p.0, p.1);
    Bezier { start: v(b[0]), c1: v(b[1]), c2: v(b[2]), end: v(b[3]) }
}

fn ellipse(center: Pt, major: Pt, ratio: f64, start: EdaAngle, end: EdaAngle) -> Ellipse {
    Ellipse::from_major_axis(V2D::new(center.0, center.1), V2D::new(major.0, major.1), ratio, start, end)
}

#[test]
fn ellipse_to_bezier() {
    let cases = [
        (
            "full circle",
            ellipse((0.0, 0.0), (100.0, 0.0), 1.0, ANGLE_0, FULL_CIRCLE),
            vec![
                [(100.0, 0.0), (100.0, -55.22847498307934), (55.228474983079344, -100.0), (0.0, -100.0)],
                [(0.0, -100.0), (-55.22847498307934, -100.0), (-100.0, -55.228474983079344), (-100.0, 0.0)],
                [(-100.0, 0.0), (-100.0, 55.22847498307934), (-55.228474983079344, 100.0), (0.0, 100.0)],
                [(0.0, 100.0), (55.22847498307934, 100.0), (100.0, 55.228474983079344), (100.0, 0.0)],
            ],
        ),
        (
            "ellipse",
            ellipse((0.0, 0.0), (-100.0, 0.0), 0.5, ANGLE_0, FULL_CIRCLE),
            vec![
                [(-100.0, 0.0), (-100.0, 27.61423749153967), (-55.228474983079344, 50.0), (0.0, 50.0)],
                [(0.0, 50.0), (55.22847498307934, 50.0), (100.0, 27.614237491539672), (100.0, 0.0)],
                [(100.0, 0.0), (100.0, -27.61423749153967), (55.228474983079344, -50.0), (0.0, -50.0)],
                [(0.0, -50.0), (-55.22847498307934, -50.0), (-100.0, -27.614237491539672), (-100.0, 0.0)],
            ],
        ),
        (
            "arc1",
            ellipse((0.0, 0.0), (100.0, 0.0), 0.5, ANGLE_180, FULL_CIRCLE),
            vec![
                [(-100.0, 0.0), (-100.0, 27.61423749153967), (-55.228474983079344, 50.0), (0.0, 50.0)],
                [(0.0, 50.0), (55.22847498307934, 50.0), (100.0, 27.614237491539672), (100.0, 0.0)],
            ],
        ),
        (
            "arc2",
            ellipse((223.0, 165.0), (372.0, 634.0), 0.96, EdaAngle::radians(4.437), EdaAngle::radians(0.401)),
            vec![
                [(-463.86, 336.27), (-389.81, 608.33), (-170.75, 818.49), (99.52, 876.73)],
                [(99.52, 876.73), (369.80, 934.98), (643.36, 831.0), (803.07, 609.31)],
            ],
        ),
        (
            "arc3",
            ellipse((112.75, 490.24), (304.54, 129.16), 7.14, EdaAngle::radians(1.90), EdaAngle::radians(1.09)),
            vec![
                [(886.98, -1609.17), (608.61, -1333.45), (110.16, -394.92), (-305.88, 636.89)],
                [(-305.88, 636.89), (-721.93, 1668.69), (-940.88, 2509.32), (-829.87, 2648.63)],
                [(-829.87, 2648.63), (-718.85, 2787.95), (-308.47, 2187.55), (152.23, 1211.78)],
                [(152.23, 1211.78), (612.93, 236.01), (996.95, -846.11), (1071.24, -1377.92)],
            ],
        ),
    ];
    for (name, input, expected) in cases {
        let mut out = Vec::new();
        transform_ellipse_to_beziers(&input, &mut out);
        assert_eq!(expected.len(), out.len(), "{name}");
        for (e, o) in expected.into_iter().map(bezier).zip(&out) {
            for (ep, op) in [(e.start, o.start), (e.c1, o.c1), (e.c2, o.c2), (e.end, o.end)] {
                assert!((ep - op).euclidean_norm() <= MAX_ERROR, "{name}: expected {ep:?}, got {op:?}");
            }
        }
    }
}
