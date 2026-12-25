// Port of KiCad 10.0.8 qa/tests/libs/kimath/geometry/test_dogbone.cpp.

use super::fixtures::segments_have_same_end_points;
use crate::geom::V2;
use crate::geom::corner_operations::compute_dogbone;
use crate::geom::seg::Seg;
use crate::geom::shape_arc::ShapeArc;

#[test]
fn simple_right_angle_at_origin() {
    let seg_a = Seg::new(V2::new(0, 0), V2::new(100000, 0));
    let seg_b = Seg::new(V2::new(0, 0), V2::new(0, 100000));
    let expected_arc = ShapeArc::new(V2::new(14142, 0), V2::new(0, 0), V2::new(0, 14142), 0);
    let expected_seg_a = Seg::new(V2::new(14142, 0), V2::new(100000, 0));
    let expected_seg_b = Seg::new(V2::new(0, 14142), V2::new(0, 100000));

    let result = compute_dogbone(&seg_a, &seg_b, 10000, false).expect("dogbone result");

    let expected_chord = Seg::new(expected_arc.p0(), expected_arc.p1());
    let actual_chord = Seg::new(result.arc.p0(), result.arc.p1());
    assert!(segments_have_same_end_points(&actual_chord, &expected_chord), "{actual_chord:?} vs {expected_chord:?}");
    assert_eq!(result.arc.arc_mid(), expected_arc.arc_mid());
    assert!(segments_have_same_end_points(&result.updated_seg_a.expect("seg a"), &expected_seg_a));
    assert!(segments_have_same_end_points(&result.updated_seg_b.expect("seg b"), &expected_seg_b));
    assert!(!result.small_arc_mouth);
}
