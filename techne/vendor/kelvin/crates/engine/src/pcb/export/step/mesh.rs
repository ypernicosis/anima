use crate::geom::shape_line_chain::ShapeLineChain;
use crate::geom::shape_poly_set::ShapePolySet;
use crate::geom::V2;

use super::cuts::slab_parts;
use super::model::Solid;

pub type Point = [f64; 3];
pub type Triangle = [Point; 3];

pub struct Face {
    pub triangles: Vec<Triangle>,
}

pub(super) fn to_mm(point: V2, origin: V2) -> [f64; 2] {
    [f64::from(point.x.wrapping_sub(origin.x)) / 1e6, -f64::from(point.y.wrapping_sub(origin.y)) / 1e6]
}

pub(super) fn signed_area(points: &[[f64; 2]]) -> f64 {
    let mut sum = 0.0;
    for (index, a) in points.iter().enumerate() {
        let b = points[(index + 1) % points.len()];
        sum += a[0] * b[1] - b[0] * a[1];
    }
    sum / 2.0
}

pub(super) fn contour_points(chain: &ShapeLineChain, origin: V2) -> Vec<[f64; 2]> {
    let mut points: Vec<[f64; 2]> = chain.cpoints().iter().map(|point| to_mm(*point, origin)).collect();
    if points.len() > 1 && points.first() == points.last() {
        points.pop();
    }
    points
}

fn oriented(triangle: Triangle, up: bool) -> Triangle {
    let [a, b, c] = triangle;
    let cross = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    if (cross >= 0.0) == up { triangle } else { [a, c, b] }
}

fn cap(polygons: &ShapePolySet, origin: V2, z: f64, up: bool) -> Face {
    let mut set = polygons.clone();
    set.cache_triangulation(false, false);
    let mut triangles = Vec::new();
    for index in 0..set.triangulated_poly_count() {
        let polygon = set.triangulated_polygon(index as i32);
        for triangle in 0..polygon.get_triangle_count() {
            let (a, b, c) = polygon.get_triangle(triangle);
            let corner = |point: V2| {
                let [x, y] = to_mm(point, origin);
                [x, y, z]
            };
            triangles.push(oriented([corner(a), corner(b), corner(c)], up));
        }
    }
    Face { triangles }
}

fn walls(polygons: &ShapePolySet, origin: V2, z_low: f64, z_high: f64) -> Vec<Face> {
    let mut faces = Vec::new();
    for polygon in polygons.cpolygons() {
        for (contour_index, chain) in polygon.iter().enumerate() {
            let points = contour_points(chain, origin);
            if points.len() < 3 {
                continue;
            }
            let interior_on_left = (signed_area(&points) > 0.0) == (contour_index == 0);
            for (index, a) in points.iter().enumerate() {
                let b = points[(index + 1) % points.len()];
                let (a, b) = if interior_on_left { (*a, b) } else { (b, *a) };
                let bottom_a = [a[0], a[1], z_low];
                let bottom_b = [b[0], b[1], z_low];
                let top_a = [a[0], a[1], z_high];
                let top_b = [b[0], b[1], z_high];
                faces.push(Face { triangles: vec![[bottom_a, bottom_b, top_b], [bottom_a, top_b, top_a]] });
            }
        }
    }
    faces
}

pub fn solid_faces(solid: &Solid, origin: V2) -> Vec<Face> {
    if solid.thickness == 0.0 {
        return vec![cap(&solid.polygons, origin, solid.z, !solid.thickness.is_sign_negative())];
    }
    let mut faces = Vec::new();
    for slab in slab_parts(solid) {
        faces.push(cap(slab.bottom.as_ref().unwrap_or(&slab.polygons), origin, slab.low, false));
        faces.push(cap(slab.top.as_ref().unwrap_or(&slab.polygons), origin, slab.high, true));
        faces.extend(walls(&slab.polygons, origin, slab.low, slab.high));
    }
    faces
}
