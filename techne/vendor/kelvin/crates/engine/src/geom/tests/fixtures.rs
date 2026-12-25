// Port of KiCad 10.0.8 qa/tests/libs/kimath/geometry/fixtures_geometry.h
// and qa/qa_utils/geometry/{line_chain,poly_set,seg}_construction.cpp and geom_test_utils.h.

#![allow(dead_code)]

use crate::geom::V2;
use crate::geom::seg::Seg;
use crate::geom::shape_arc::ShapeArc;
use crate::geom::shape_line_chain::ShapeLineChain;
use crate::geom::shape_poly_set::ShapePolySet;

pub struct CommonTestData {
    pub empty_poly_set: ShapePolySet,
    pub unique_vertex_poly_set: ShapePolySet,
    pub solid_poly_set: ShapePolySet,
    pub holey_poly_set: ShapePolySet,
    pub curved_poly_wrap_round: ShapePolySet,
    pub holey_curved_poly_single: ShapePolySet,
    pub holey_curved_poly_multi: ShapePolySet,
    pub holey_curved_poly_inter: ShapePolySet,
    pub unique_points: Vec<V2>,
    pub holey_points: Vec<V2>,
    pub holey_segments: Vec<Seg>,
}

fn arc(a: (i32, i32), b: (i32, i32), c: (i32, i32)) -> ShapeArc {
    ShapeArc::new(V2::new(a.0, a.1), V2::new(b.0, b.1), V2::new(c.0, c.1), 0)
}

fn closed(mut chain: ShapeLineChain) -> ShapeLineChain {
    chain.set_closed(true);
    chain
}

fn arcs_chain(arcs: &[ShapeArc]) -> ShapeLineChain {
    let mut chain = ShapeLineChain::new();
    for a in arcs {
        chain.append_arc(a);
    }
    closed(chain)
}

fn point_arcs_chain(p: (i32, i32), arcs: &[ShapeArc]) -> ShapeLineChain {
    let mut chain = ShapeLineChain::new();
    chain.append(V2::new(p.0, p.1), false);
    for a in arcs {
        chain.append_arc(a);
    }
    chain
}

impl CommonTestData {
    pub fn new() -> CommonTestData {
        let unique_points = vec![V2::new(100, 50)];
        let holey_points: Vec<V2> = [
            (100, 100),
            (0, 100),
            (0, 0),
            (100, 0),
            (10, 10),
            (10, 20),
            (15, 15),
            (20, 20),
            (20, 10),
            (40, 10),
            (40, 20),
            (60, 10),
        ]
        .iter()
        .map(|&(x, y)| V2::new(x, y))
        .collect();
        let hp = &holey_points;
        let holey_segments = [(0, 1), (1, 2), (2, 3), (3, 0), (4, 5), (5, 6), (6, 7), (7, 8), (8, 4), (9, 10), (10, 11), (11, 9)]
            .iter()
            .map(|&(i, j)| Seg::new(hp[i], hp[j]))
            .collect();

        let mut unique_vertex_poly_set = ShapePolySet::new();
        unique_vertex_poly_set.add_outline(&closed(ShapeLineChain::from_points(&unique_points, false)));

        let mut solid_poly_set = ShapePolySet::new();
        solid_poly_set.new_outline();
        solid_poly_set.new_outline();
        solid_poly_set.new_outline();

        let mut holey_poly_set = ShapePolySet::new();
        holey_poly_set.add_outline(&closed(ShapeLineChain::from_points(&hp[0..4], false)));
        holey_poly_set.add_hole(&closed(ShapeLineChain::from_points(&hp[4..9], false)), -1);
        holey_poly_set.add_hole(&closed(ShapeLineChain::from_points(&hp[9..12], false)), -1);

        let mut curved_poly_wrap_round = ShapePolySet::new();
        curved_poly_wrap_round.add_outline(&arcs_chain(&[
            arc((-4300000, -6950000), (2000000, 0), (-4300000, 6950000)),
            arc((-4300000, 2200000), (-2700000, 0), (-4300000, -2200000)),
        ]));

        let mut oline0 = point_arcs_chain(
            (244000, 180000),
            &[
                arc((582000, 232000), (614000, 354000), (450000, 436000)),
                arc((450000, 436000), (310000, 480000), (502000, 614000)),
            ],
        );
        oline0.append(V2::new(872000, 202000), false);
        let mut holey_curved_poly_single = ShapePolySet::new();
        holey_curved_poly_single.add_outline(&closed(oline0));
        holey_curved_poly_single.add_hole(
            &closed(point_arcs_chain(
                (370000, 482000),
                &[
                    arc((342000, 576000), (436000, 552000), (474000, 622000)),
                    arc((474000, 622000), (534000, 520000), (518000, 470000)),
                ],
            )),
            -1,
        );
        holey_curved_poly_single.add_hole(
            &arcs_chain(&[
                arc((680000, 286000), (728000, 306000), (760000, 258000)),
                arc((760000, 258000), (746000, 222000), (686000, 260000)),
            ]),
            -1,
        );

        let mut holey_curved_poly_multi = holey_curved_poly_single.clone();
        holey_curved_poly_multi.add_outline(&closed(point_arcs_chain(
            (640000, 840000),
            &[
                arc((829000, 959000), (990000, 736000), (951000, 461000)),
                arc((951000, 461000), (600000, 572000), (620000, 726000)),
            ],
        )));
        holey_curved_poly_multi.add_hole(
            &closed(point_arcs_chain(
                (670000, 482000),
                &[
                    arc((642000, 576000), (736000, 652000), (774000, 622000)),
                    arc((774000, 622000), (834000, 520000), (818000, 470000)),
                ],
            )),
            -1,
        );
        holey_curved_poly_multi.add_hole(
            &arcs_chain(&[
                arc((680000, 286000), (728000, 306000), (760000, 258000)),
                arc((760000, 258000), (746000, 222000), (686000, 260000)),
            ]),
            -1,
        );

        let mut holey_curved_poly_inter = ShapePolySet::new();
        holey_curved_poly_inter.add_outline(&closed(point_arcs_chain(
            (340000, 540000),
            &[
                arc((629000, 659000), (790000, 436000), (751000, 161000)),
                arc((651000, 161000), (300000, 272000), (320000, 426000)),
            ],
        )));
        holey_curved_poly_inter.add_hole(
            &arcs_chain(&[
                arc((680000, 486000), (728000, 506000), (760000, 458000)),
                arc((760000, 458000), (746000, 422000), (686000, 460000)),
            ]),
            -1,
        );

        CommonTestData {
            empty_poly_set: ShapePolySet::new(),
            unique_vertex_poly_set,
            solid_poly_set,
            holey_poly_set,
            curved_poly_wrap_round,
            holey_curved_poly_single,
            holey_curved_poly_multi,
            holey_curved_poly_inter,
            unique_points,
            holey_points,
            holey_segments,
        }
    }
}

pub fn build_rect_chain(size: V2, centre: V2) -> ShapeLineChain {
    let pts = [
        V2::new(centre.x - size.x / 2, centre.y - size.y / 2),
        V2::new(centre.x - size.x / 2, centre.y + size.y / 2),
        V2::new(centre.x + size.x / 2, centre.y + size.y / 2),
        V2::new(centre.x + size.x / 2, centre.y - size.y / 2),
    ];
    closed(ShapeLineChain::from_points(&pts, false))
}

pub fn build_square_chain(size: i32, centre: V2) -> ShapeLineChain {
    build_rect_chain(V2::new(size, size), centre)
}

pub fn build_polyset(outlines: &[ShapeLineChain]) -> ShapePolySet {
    let mut polyset = ShapePolySet::new();
    for outline in outlines {
        polyset.add_outline(outline);
    }
    polyset
}

pub fn is_outline_valid(chain: &ShapeLineChain) -> bool {
    let mut prev_arc_idx: isize = -1;
    let mut tested_arcs = std::collections::BTreeSet::new();
    if chain.point_count() > 0 && !chain.is_closed() && chain.is_shared_pt(0) {
        return false;
    }
    for i in 0..chain.point_count() as usize {
        let arc_idx = chain.arc_index(i);
        if arc_idx >= 0 {
            if prev_arc_idx != arc_idx && tested_arcs.contains(&arc_idx) {
                return false;
            }
            let arc = chain.arc(arc_idx as usize);
            if !arc.collide_point(chain.cpoint(i as i32), ShapeArc::default_accuracy_for_pcb(), None, None) {
                return false;
            }
            tested_arcs.insert(arc_idx);
        }
        if prev_arc_idx != arc_idx {
            if prev_arc_idx >= 0 {
                let point_to_test =
                    if chain.is_shared_pt(i) { chain.cpoint(i as i32) } else { chain.cpoint(i as i32 - 1) };
                if chain.arc(prev_arc_idx as usize).p1() != point_to_test {
                    return false;
                }
            }
            if arc_idx >= 0 && chain.arc(arc_idx as usize).p0() != chain.cpoint(i as i32) {
                return false;
            }
        }
        prev_arc_idx = arc_idx;
    }
    if prev_arc_idx >= 0 {
        let last_arc = chain.arc(prev_arc_idx as usize);
        if chain.is_closed() && chain.is_shared_pt(0) {
            if chain.cshapes()[0].0 != prev_arc_idx || last_arc.p1() != chain.cpoint(0) {
                return false;
            }
        } else if last_arc.p1() != chain.clast_point() {
            return false;
        }
    }
    true
}

pub fn is_poly_set_valid(set: &ShapePolySet) -> bool {
    (0..set.outline_count()).all(|i| {
        is_outline_valid(set.coutline(i)) && (0..set.hole_count(i)).all(|j| is_outline_valid(set.chole(i, j)))
    })
}

pub fn is_close(a: f64, b: f64, percent: f64) -> bool {
    let diff = (a - b).abs();
    if diff == 0.0 {
        return true;
    }
    let tol = percent / 100.0;
    diff / a.abs() <= tol && diff / b.abs() <= tol
}

pub fn check_unordered_matches<E: std::fmt::Debug, F: std::fmt::Debug>(
    expected: &[E],
    found: &[F],
    matches: impl Fn(&E, &F) -> bool,
) {
    for e in expected {
        assert!(found.iter().any(|f| matches(e, f)), "expected {e:?} not found in {found:?}");
    }
    for f in found {
        assert!(expected.iter().any(|e| matches(e, f)), "found {f:?} not expected in {expected:?}");
    }
}

pub fn build_h_seg(start: V2, length: i32) -> Seg {
    Seg::new(start, V2::new(start.x + length, start.y))
}

pub fn segments_have_same_end_points(seg1: &Seg, seg2: &Seg) -> bool {
    (seg1.a == seg2.a && seg1.b == seg2.b) || (seg1.a == seg2.b && seg1.b == seg2.a)
}
