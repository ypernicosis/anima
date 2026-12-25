// Port of KiCad 10.0.8 plugins/3d/oce/loadmodel.cpp (readIGES): the faces that IGESControl_Reader builds from trimmed
// surfaces (144), faces (510) and bare surfaces (128).

use std::collections::HashSet;

use truck_meshalgo::prelude::*;
use truck_stepio::r#in::alias::{Curve3D, Surface};
use truck_topology::compress::{CompressedEdge, CompressedEdgeIndex, CompressedFace};

use super::geometry::{Builder, lift};
use super::records::Entry;
use super::super::step::{Compressed, Rgb};

const CLOSE_PER_LENGTH: f64 = 1e-4;
const MINIMUM_CLOSE: f64 = 1e-6;
const STANDARD_COLOURS: [Rgb; 8] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 1.0, 0.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0], [1.0, 1.0, 1.0]];

pub struct Face {
    pub piece: Compressed,
    pub colour: Option<Rgb>,
}

fn close(a: Point3, b: Point3, tolerance: f64) -> bool {
    a.distance(b) <= tolerance
}

struct Placed {
    curve: Curve3D,
    forward: bool,
}

impl Placed {
    fn start(&self) -> Point3 {
        if self.forward { self.curve.front() } else { self.curve.back() }
    }

    fn end(&self) -> Point3 {
        if self.forward { self.curve.back() } else { self.curve.front() }
    }
}

fn chain(curves: Vec<Curve3D>) -> Option<Vec<Placed>> {
    let points: Vec<Point3> = curves.iter().flat_map(|curve| {
        let (low, high) = curve.range_tuple();
        [curve.front(), curve.subs((low + high) / 2.0), curve.back()]
    }).collect();
    let reach = points.iter().map(|point| point.distance(points[0])).fold(0.0, f64::max);
    let tolerance = reach * CLOSE_PER_LENGTH + MINIMUM_CLOSE;
    let count = curves.len();
    if count == 0 {
        return None;
    }
    if count == 1 {
        let curve = curves.into_iter().next()?;
        return close(curve.front(), curve.back(), tolerance).then_some(vec![Placed { curve, forward: true }]);
    }
    let first_forward = {
        let (a, b) = (&curves[0], &curves[1]);
        let joins = |end: Point3| close(end, b.front(), tolerance) || close(end, b.back(), tolerance);
        if joins(a.back()) {
            true
        } else if joins(a.front()) {
            false
        } else {
            return None;
        }
    };
    let mut placed: Vec<Placed> = Vec::with_capacity(count);
    let mut current = if first_forward { curves[0].back() } else { curves[0].front() };
    for (n, curve) in curves.into_iter().enumerate() {
        let forward = if n == 0 {
            first_forward
        } else if close(curve.front(), current, tolerance) {
            true
        } else if close(curve.back(), current, tolerance) {
            false
        } else {
            return None;
        };
        let piece = Placed { curve, forward };
        current = piece.end();
        placed.push(piece);
    }
    close(current, placed[0].start(), tolerance).then_some(placed)
}

fn sample(placed: &[Placed], surface: &Surface) -> Vec<(f64, f64)> {
    let mut previous = None;
    let mut uv = Vec::new();
    for piece in placed {
        let (low, high) = piece.curve.range_tuple();
        for n in 0..8 {
            let t = f64::from(n) / 8.0;
            let t = if piece.forward { low + (high - low) * t } else { high - (high - low) * t };
            let point = piece.curve.subs(t);
            let found = surface.search_parameter(point, previous, 100).or_else(|| surface.search_nearest_parameter(point, previous, 100));
            if let Some(found) = found {
                previous = Some(found);
                uv.push(found);
            }
        }
    }
    uv
}

fn area(points: &[(f64, f64)]) -> f64 {
    (0..points.len()).map(|n| {
        let (a, b) = (points[n], points[(n + 1) % points.len()]);
        a.0 * b.1 - b.0 * a.1
    }).sum::<f64>() / 2.0
}

fn reverse(placed: Vec<Placed>) -> Vec<Placed> {
    placed.into_iter().rev().map(|piece| Placed { curve: piece.curve, forward: !piece.forward }).collect()
}

fn assemble(surface: Surface, loops: Vec<Vec<Curve3D>>) -> Option<Compressed> {
    let mut vertices: Vec<Point3> = Vec::new();
    let mut edges: Vec<CompressedEdge<Curve3D>> = Vec::new();
    let mut boundaries = Vec::new();
    for (n, curves) in loops.into_iter().enumerate() {
        let mut placed = chain(curves)?;
        let counter_clockwise = area(&sample(&placed, &surface)) > 0.0;
        if counter_clockwise != (n == 0) {
            placed = reverse(placed);
        }
        let first = vertices.len();
        let count = placed.len();
        for piece in &placed {
            vertices.push(piece.start());
        }
        let mut wire = Vec::new();
        for (index, piece) in placed.into_iter().enumerate() {
            let (a, b) = (first + index, first + (index + 1) % count);
            let ends = if piece.forward { (a, b) } else { (b, a) };
            wire.push(CompressedEdgeIndex { index: edges.len(), orientation: piece.forward });
            edges.push(CompressedEdge { vertices: ends, curve: piece.curve });
        }
        boundaries.push(wire);
    }
    Some(Compressed { vertices, edges, faces: vec![CompressedFace { boundaries, orientation: true, surface }] })
}

impl Builder<'_> {
    fn colour(&self, entry: &Entry) -> Option<Rgb> {
        match entry.colour {
            1..=8 => Some(STANDARD_COLOURS[entry.colour as usize - 1]),
            value if value < 0 => {
                let definition = self.iges.entry(value.unsigned_abs() as usize).filter(|entry| entry.kind == 314)?;
                Some([definition.real(0)? / 100.0, definition.real(1)? / 100.0, definition.real(2)? / 100.0])
            }
            _ => None,
        }
    }

    fn edge_loop(&self, pointer: usize) -> Option<Vec<Curve3D>> {
        let entry = self.iges.entry(pointer).filter(|entry| entry.kind == 508)?;
        let count = entry.count(0)?;
        let mut curves = Vec::new();
        let mut at = 1;
        for _ in 0..count {
            let (kind, list, index) = (entry.int(at)?, entry.pointer(at + 1), entry.count(at + 2)?);
            at += 4 + 1 + 2 * entry.count(at + 4)?;
            if kind != 0 {
                continue;
            }
            let list = self.iges.entry(list).filter(|entry| entry.kind == 504)?;
            let curve = list.pointer(1 + 5 * (index.checked_sub(1)?));
            curves.extend(self.curve(curve)?);
        }
        Some(curves)
    }

    fn trimmed(&self, entry: &Entry) -> Option<Compressed> {
        let surface = self.surface(entry.pointer(0))?;
        let mut loops = vec![if entry.int(1)? == 0 { Self::natural_boundary(&surface)? } else { self.curve_on_surface(entry.pointer(3), &surface)? }];
        for n in 0..entry.count(2)? {
            loops.push(self.curve_on_surface(entry.pointer(4 + n), &surface)?);
        }
        assemble(surface, loops)
    }

    fn boundary_loop(&self, pointer: usize, surface: &Surface) -> Option<Vec<Curve3D>> {
        let entry = self.iges.entry(pointer).filter(|entry| entry.kind == 141)?;
        let parameter_space_preferred = entry.int(1)? == 2;
        let mut at = 4;
        let mut curves = Vec::new();
        for _ in 0..entry.count(3)? {
            let (model, parameters) = (entry.pointer(at), entry.count(at + 2)?);
            let flat: Vec<usize> = (0..parameters).map(|k| entry.pointer(at + 3 + k)).collect();
            at += 3 + parameters;
            if model != 0 && !(parameter_space_preferred && !flat.is_empty()) {
                curves.extend(self.curve(model)?);
            } else {
                for pointer in flat {
                    curves.extend(self.curve(pointer)?.iter().map(|curve| lift(curve, surface)));
                }
            }
        }
        Some(curves)
    }

    fn bounded(&self, entry: &Entry) -> Option<Compressed> {
        let surface = self.surface(entry.pointer(1))?;
        let mut loops = Vec::new();
        for n in 0..entry.count(2)? {
            loops.push(self.boundary_loop(entry.pointer(3 + n), &surface)?);
        }
        if loops.is_empty() {
            loops.push(Self::natural_boundary(&surface)?);
        }
        assemble(surface, loops)
    }

    fn face(&self, entry: &Entry) -> Option<Compressed> {
        let surface = self.surface(entry.pointer(0))?;
        let count = entry.count(1)?;
        let mut loops = Vec::new();
        for n in 0..count {
            loops.push(self.edge_loop(entry.pointer(3 + n))?);
        }
        assemble(surface, loops)
    }

    pub fn faces(&self) -> Vec<Face> {
        let mut used = HashSet::new();
        for entry in &self.iges.entries {
            match entry.kind {
                144 => {
                    used.insert(entry.pointer(0));
                }
                510 => {
                    used.insert(entry.pointer(0));
                }
                143 => {
                    used.insert(entry.pointer(1));
                }
                _ => {}
            }
        }
        let mut faces = Vec::new();
        for entry in self.iges.entries.iter().filter(|entry| !entry.blanked) {
            let (piece, surface) = match entry.kind {
                144 => (self.trimmed(entry), entry.pointer(0)),
                510 => (self.face(entry), entry.pointer(0)),
                143 => (self.bounded(entry), entry.pointer(1)),
                128 if entry.independent && !used.contains(&entry.de) => {
                    let piece = self.surface(entry.de).and_then(|surface| Self::natural_boundary(&surface).and_then(|boundary| assemble(surface, vec![boundary])));
                    (piece, entry.de)
                }
                _ => continue,
            };
            let Some(piece) = piece else { continue };
            let colour = self.colour(entry).or_else(|| self.iges.entry(surface).and_then(|surface| self.colour(surface)));
            faces.push(Face { piece, colour });
        }
        faces
    }
}
