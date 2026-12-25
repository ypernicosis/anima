// Port of KiCad 10.0.8 3d-viewer/3d_rendering/raytracing/shapes2D (filled_circle_2d, ring_2d, round_segment_2d,
// 4pt_polygon_2d and triangle_2d, with ConvertPolygonToTriangles) and raytracing/ray.cpp (RAYSEG2D): the 2D objects
// of the viewer layers.

use crate::geom::shape_poly_set::ShapePolySet;

pub type Sfvec2f = [f32; 2];

const S_MIN_DOT: f32 = f32::EPSILON * 4.0 * f32::EPSILON * 4.0;

fn sub(a: Sfvec2f, b: Sfvec2f) -> Sfvec2f {
    [a[0] - b[0], a[1] - b[1]]
}

fn add(a: Sfvec2f, b: Sfvec2f) -> Sfvec2f {
    [a[0] + b[0], a[1] + b[1]]
}

fn dot(a: Sfvec2f, b: Sfvec2f) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

fn scale(v: Sfvec2f, factor: f32) -> Sfvec2f {
    [v[0] * factor, v[1] * factor]
}

fn normalize(v: Sfvec2f) -> Sfvec2f {
    scale(v, 1.0 / dot(v, v).sqrt())
}

#[derive(Debug, Clone, PartialEq)]
pub struct RoundSegment2d {
    pub start: Sfvec2f,
    pub end: Sfvec2f,
    pub radius: f32,
    pub radius_squared: f32,
    pub width: f32,
    pub left_start: Sfvec2f,
    pub left_end: Sfvec2f,
    pub left_dir: Sfvec2f,
    pub right_start: Sfvec2f,
    pub right_end: Sfvec2f,
    pub right_dir: Sfvec2f,
}

impl RoundSegment2d {
    pub fn new(start: Sfvec2f, end: Sfvec2f, width: f32) -> RoundSegment2d {
        let dir = normalize(sub(end, start));
        let radius = width / 2.0;
        let left_radius_offset = [-dir[1] * radius, dir[0] * radius];
        let left_start = add(start, left_radius_offset);
        let left_end = add(end, left_radius_offset);
        let right_radius_offset = [-left_radius_offset[0], -left_radius_offset[1]];
        let right_start = add(end, right_radius_offset);
        let right_end = add(start, right_radius_offset);
        RoundSegment2d {
            start,
            end,
            radius,
            radius_squared: radius * radius,
            width,
            left_start,
            left_end,
            left_dir: normalize(sub(left_end, left_start)),
            right_start,
            right_end,
            right_dir: normalize(sub(right_end, right_start)),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Object2d {
    FilledCircle { center: Sfvec2f, radius: f32 },
    Ring { center: Sfvec2f, inner_radius: f32, outer_radius: f32 },
    RoundSegment(RoundSegment2d),
    Polygon4pt([Sfvec2f; 4]),
    Triangle([Sfvec2f; 3]),
}

pub fn is_segment_a_circle(start: Sfvec2f, end: Sfvec2f) -> bool {
    let vec = sub(end, start);
    start == end || vec[0] * vec[0] + vec[1] * vec[1] <= S_MIN_DOT
}

pub fn add_filled_circle_2d(container: &mut Vec<Object2d>, center: Sfvec2f, radius: f32) {
    if radius > 0.0 {
        container.push(Object2d::FilledCircle { center, radius });
    }
}

pub fn add_ring_2d(container: &mut Vec<Object2d>, center: Sfvec2f, inner_radius: f32, outer_radius: f32) {
    if outer_radius > inner_radius && inner_radius > 0.0 {
        container.push(Object2d::Ring { center, inner_radius, outer_radius });
    }
}

pub fn add_round_segment_2d(container: &mut Vec<Object2d>, start: Sfvec2f, end: Sfvec2f, width: f32) {
    if is_segment_a_circle(start, end) {
        add_filled_circle_2d(container, start, width / 2.0);
        return;
    }
    if width > 0.0 {
        container.push(Object2d::RoundSegment(RoundSegment2d::new(start, end, width)));
    }
}

pub fn convert_polygon_to_triangles(poly_list: &mut ShapePolySet, container: &mut Vec<Object2d>, biu_to_3d_units_scale: f32) {
    poly_list.cache_triangulation(false, false);
    let conver_d = f64::from(biu_to_3d_units_scale);
    let point = |p: crate::geom::V2| [(f64::from(p.x) * conver_d) as f32, (-f64::from(p.y) * conver_d) as f32];
    for j in 0..poly_list.triangulated_poly_count() {
        let tri_poly = poly_list.triangulated_polygon(j as i32);
        for i in 0..tri_poly.get_triangle_count() {
            let (a, b, c) = tri_poly.get_triangle(i);
            container.push(Object2d::Triangle([point(a), point(b), point(c)]));
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RaySeg2d {
    pub start: Sfvec2f,
    pub end: Sfvec2f,
    pub end_minus_start: Sfvec2f,
    pub length: f32,
    pub dir: Sfvec2f,
    pub inv_dir: Sfvec2f,
    pub dot_end_minus_start: f32,
}

impl RaySeg2d {
    pub fn new(start: Sfvec2f, end: Sfvec2f) -> RaySeg2d {
        let end_minus_start = sub(end, start);
        let dir = normalize(end_minus_start);
        let largest_below_max = f32::from_bits(f32::MAX.to_bits() - 1);
        let inv_dir = [
            if dir[0].abs() < f32::EPSILON { largest_below_max } else { 1.0 / dir[0] },
            if dir[1].abs() < f32::EPSILON { largest_below_max } else { 1.0 / dir[1] },
        ];
        RaySeg2d {
            start,
            end,
            end_minus_start,
            length: dot(end_minus_start, end_minus_start).sqrt(),
            dir,
            inv_dir,
            dot_end_minus_start: dot(end_minus_start, end_minus_start),
        }
    }

    fn intersect_segment(&self, start: Sfvec2f, end_minus_start: Sfvec2f) -> bool {
        let rxs = self.end_minus_start[0] * end_minus_start[1] - self.end_minus_start[1] * end_minus_start[0];
        if rxs.abs() <= f32::EPSILON {
            return false;
        }
        let inv_rxs = 1.0 / rxs;
        let pq = sub(start, self.start);
        let t = (pq[0] * end_minus_start[1] - pq[1] * end_minus_start[0]) * inv_rxs;
        if !(0.0..=1.0).contains(&t) {
            return false;
        }
        let u = (pq[0] * self.end_minus_start[1] - pq[1] * self.end_minus_start[0]) * inv_rxs;
        (0.0..=1.0).contains(&u)
    }

    fn intersect_circle(&self, center: Sfvec2f, radius: f32) -> bool {
        let qx = self.start[0] - center[0];
        let qy = self.start[1] - center[1];
        let qd = qx * self.dir[0] + qy * self.dir[1];
        let qq = qx * qx + qy * qy;
        let discriminantsqr = qd * qd - (qq - radius * radius);
        if discriminantsqr < f32::EPSILON {
            return false;
        }
        let discriminant = discriminantsqr.sqrt();
        let t1 = -qd - discriminant;
        let t2 = -qd + discriminant;
        !((t1 < 0.0 || t1 > self.length) && (t2 < 0.0 || t2 > self.length))
    }

    pub fn distance_to_point_squared(&self, point: Sfvec2f) -> f32 {
        let mut p = sub(point, self.start);
        let c1 = dot(p, self.end_minus_start);
        if c1 < f32::EPSILON {
            return dot(p, p);
        }
        if self.dot_end_minus_start <= c1 {
            p = sub(point, self.end);
        } else {
            let b = c1 / self.dot_end_minus_start;
            p = sub(point, add(self.start, scale(self.end_minus_start, b)));
        }
        dot(p, p)
    }
}

impl Object2d {
    pub fn is_point_inside(&self, point: Sfvec2f) -> bool {
        match self {
            Object2d::FilledCircle { center, radius } => {
                let v = sub(*center, point);
                v[0] * v[0] + v[1] * v[1] <= radius * radius
            }
            Object2d::RoundSegment(segment) => {
                RaySeg2d::new(segment.start, segment.end).distance_to_point_squared(point) <= segment.radius_squared
            }
            _ => unreachable!("a hole container holds circles and round segments"),
        }
    }

    pub fn intersects(&self, seg: &RaySeg2d) -> bool {
        match self {
            Object2d::FilledCircle { center, radius } => {
                let qx = seg.start[0] - center[0];
                let qy = seg.start[1] - center[1];
                let qd = qx * seg.dir[0] + qy * seg.dir[1];
                let qq = qx * qx + qy * qy;
                let discriminantsqr = qd * qd - (qq - radius * radius);
                if discriminantsqr < f32::EPSILON {
                    return false;
                }
                let discriminant = discriminantsqr.sqrt();
                let t1 = -qd - discriminant;
                let t2 = -qd + discriminant;
                (t1 > 0.0 && t1 < seg.length) || (t2 > 0.0 && t2 < seg.length)
            }
            Object2d::RoundSegment(segment) => {
                if self.is_point_inside(seg.start) && self.is_point_inside(seg.end) {
                    return false;
                }
                seg.intersect_segment(segment.left_start, sub(segment.left_end, segment.left_start))
                    || seg.intersect_segment(segment.right_start, sub(segment.right_end, segment.right_start))
                    || seg.intersect_circle(segment.start, segment.radius)
                    || seg.intersect_circle(segment.end, segment.radius)
            }
            _ => unreachable!("a hole container holds circles and round segments"),
        }
    }

    pub fn bbox(&self) -> (Sfvec2f, Sfvec2f) {
        match self {
            Object2d::FilledCircle { center, radius } => {
                ([center[0] - radius, center[1] - radius], [center[0] + radius, center[1] + radius])
            }
            Object2d::RoundSegment(segment) => (
                [segment.start[0].min(segment.end[0]) - segment.radius, segment.start[1].min(segment.end[1]) - segment.radius],
                [segment.start[0].max(segment.end[0]) + segment.radius, segment.start[1].max(segment.end[1]) + segment.radius],
            ),
            _ => unreachable!("a hole container holds circles and round segments"),
        }
    }
}
