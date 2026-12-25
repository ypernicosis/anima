use crate::geom::V2;
use crate::geom::seg::{Ecoord, Seg};
use crate::geom::shape_line_chain::ShapeLineChain;
use crate::geom::shape_poly_set::ShapePolySet;

struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }

    fn range(&mut self, lo: i32, hi: i32) -> i32 {
        lo + (self.next() % (hi as i64 - lo as i64 + 1) as u64) as i32
    }
}

fn star(random: &mut SplitMix64, centre: V2, radius: i32, count: usize, jagged: bool) -> ShapeLineChain {
    let points: Vec<V2> = (0..count)
        .map(|index| {
            let angle = index as f64 / count as f64 * std::f64::consts::TAU;
            let reach = if jagged { random.range(radius / 3, radius) } else { radius } as f64;
            let point = V2::new(centre.x + (reach * angle.cos()) as i32, centre.y + (reach * angle.sin()) as i32);
            if random.range(0, 20) == 0 { centre } else { point }
        })
        .collect();
    ShapeLineChain::from_points(&points, true)
}

fn linear_scan(set: &ShapePolySet, segment: &Seg, polygon: i32) -> (Ecoord, V2) {
    if set.contains(segment.a, polygon, 1, false) && set.contains(segment.b, polygon, 1, false) {
        return (0, (segment.a + segment.b) / 2.0);
    }
    let mut it = set.citerate_segments_with_holes_outline(polygon);
    let mut min_distance = it.get(set).squared_distance_seg(segment);
    let mut nearest = it.get(set).nearest_point_seg(segment);
    it.advance(set);
    while it.valid() && min_distance > 0 {
        let s = it.get(set);
        let current = s.squared_distance_seg(segment);
        if current < min_distance {
            nearest = s.nearest_point_seg(segment);
            min_distance = current;
        }
        it.advance(set);
    }
    (min_distance.max(0), nearest)
}

#[test]
fn the_distance_from_a_large_polygon_to_a_segment_and_its_nearest_point_equal_kicads_scan_in_order() {
    let mut random = SplitMix64(17);
    for case in 0..600 {
        let mut set = ShapePolySet::new();
        let count = random.range(64, 400) as usize;
        let outline = set.add_outline(&star(&mut random, V2::ZERO, 5_000_000, count, case % 3 != 0));
        if case % 2 == 0 {
            let (centre, holes) = (V2::new(random.range(-500_000, 500_000), 0), random.range(3, 200) as usize);
            set.add_hole(&star(&mut random, centre, 1_000_000, holes, true), outline);
        }
        let span = [100, 2_000_000, 12_000_000][case % 3];
        for _ in 0..20 {
            let a = V2::new(random.range(-span, span), random.range(-span, span));
            let b = if random.range(0, 6) == 0 { a } else { V2::new(a.x + random.range(-span / 4, span / 4), a.y + random.range(-span / 4, span / 4)) };
            let segment = Seg::new(a, b);
            let mut nearest = V2::ZERO;
            let distance = set.squared_distance_to_polygon_seg(&segment, outline, Some(&mut nearest));
            assert_eq!((distance, nearest), linear_scan(&set, &segment, outline), "case {case}, segment {a:?} {b:?}");
            assert_eq!(set.squared_distance_to_polygon_seg(&segment, outline, None), distance);
        }
    }
}
