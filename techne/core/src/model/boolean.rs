//! Boolean mesh operations (CSG) implemented with a BSP tree over polygons.
//!
//! The algorithm follows the classic constructive-solid-geometry idea: each
//! closed solid is turned into a set of polygons with outward planes, a BSP
//! tree is built from those planes, and clipping one tree against the other
//! classifies what is inside, outside or on the surface. The implementation
//! here is original Rust for techne; it handles coplanar faces, tolerances,
//! degenerate input and rebuilds a clean [`BMesh`] from the surviving polygons.

use super::bmesh::{BMesh, BMFace, BMVert};
use motor::math::V3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// How far a vertex may sit from a plane and still count as lying on it.
const PLANE_EPS: f32 = 1e-5;
/// Two points closer than this inside one polygon are the same corner.
const RING_EPS: f32 = 1e-6;
/// Output vertices closer than this are welded together.
const WELD_EPS: f32 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BooleanOp {
    Union,
    Subtract,
    Intersect,
}

impl BooleanOp {
    pub const ALL: [BooleanOp; 3] = [BooleanOp::Union, BooleanOp::Subtract, BooleanOp::Intersect];

    pub fn label(self) -> &'static str {
        match self {
            BooleanOp::Union => "união",
            BooleanOp::Subtract => "subtrair",
            BooleanOp::Intersect => "interseção",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            BooleanOp::Union => "union",
            BooleanOp::Subtract => "subtract",
            BooleanOp::Intersect => "intersect",
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Plane {
    normal: V3,
    /// Plane equation: `normal · p = w`.
    w: f32,
}

impl Plane {
    fn from_ring(verts: &[V3]) -> Option<Plane> {
        let nv = verts.len();
        if nv < 3 {
            return None;
        }
        // Newell's method gives a stable normal for non-planar n-gons too.
        let mut n = V3::default();
        let mut c = V3::default();
        for i in 0..nv {
            let p = verts[i];
            let q = verts[(i + 1) % nv];
            n.x += (p.y - q.y) * (p.z + q.z);
            n.y += (p.z - q.z) * (p.x + q.x);
            n.z += (p.x - q.x) * (p.y + q.y);
            c += p;
        }
        let len = n.len();
        if !len.is_finite() || len <= 1e-7 {
            return None;
        }
        let normal = n * (1.0 / len);
        let center = c * (1.0 / nv as f32);
        Some(Plane { normal, w: normal.dot(center) })
    }

    fn flip(&mut self) {
        self.normal = -self.normal;
        self.w = -self.w;
    }
}

#[derive(Clone, Debug)]
struct Poly {
    verts: Vec<V3>,
    plane: Plane,
    material: u16,
    smooth: bool,
}

impl Poly {
    fn new(mut verts: Vec<V3>, material: u16, smooth: bool) -> Option<Poly> {
        if !normalize_ring(&mut verts) {
            return None;
        }
        let plane = Plane::from_ring(&verts)?;
        Some(Poly { verts, plane, material, smooth })
    }

    fn flip(&mut self) {
        self.verts.reverse();
        self.plane.flip();
    }
}

fn finite(p: V3) -> bool {
    p.x.is_finite() && p.y.is_finite() && p.z.is_finite()
}

fn dist2(a: V3, b: V3) -> f32 {
    let d = a - b;
    d.x * d.x + d.y * d.y + d.z * d.z
}

/// Remove repeated consecutive corners, collinear points and degenerate rings.
/// Returns false when fewer than three distinct non-collinear points remain.
fn normalize_ring(verts: &mut Vec<V3>) -> bool {
    if verts.len() < 3 || verts.iter().any(|p| !finite(*p)) {
        return false;
    }
    let eps2 = RING_EPS * RING_EPS;
    let mut out: Vec<V3> = Vec::with_capacity(verts.len());
    for &p in verts.iter() {
        if let Some(&q) = out.last() {
            if dist2(q, p) <= eps2 {
                continue;
            }
        }
        out.push(p);
    }
    while out.len() > 1 && dist2(out[0], *out.last().unwrap()) <= eps2 {
        out.pop();
    }
    if out.len() < 3 {
        return false;
    }
    // Strip vertices that lie on a straight line between their neighbours.
    let mut changed = true;
    while changed && out.len() >= 3 {
        changed = false;
        let n = out.len();
        for i in 0..n {
            let prev = out[(i + n - 1) % n];
            let cur = out[i];
            let next = out[(i + 1) % n];
            let e1 = cur - prev;
            let e2 = next - cur;
            let l1 = e1.len();
            let l2 = e2.len();
            if l1 <= 1e-9 || l2 <= 1e-9 || (e1.cross(e2).len() <= 1e-7 * l1 * l2 && e1.dot(e2) > 0.0) {
                out.remove(i);
                changed = true;
                break;
            }
        }
    }
    if out.len() < 3 {
        return false;
    }
    // A ring whose Newell vector vanishes has no area.
    let mut n = V3::default();
    for i in 0..out.len() {
        let p = out[i];
        let q = out[(i + 1) % out.len()];
        n.x += (p.y - q.y) * (p.z + q.z);
        n.y += (p.z - q.z) * (p.x + q.x);
        n.z += (p.x - q.x) * (p.y + q.y);
    }
    if !n.len().is_finite() || n.len() <= 1e-7 {
        return false;
    }
    *verts = out;
    true
}

/// Split a polygon by a plane. Coplanar polygons go to the front or back list
/// depending on whether their normal agrees with the splitting plane.
fn split_polygon(plane: Plane, poly: &Poly, coplanar_front: &mut Vec<Poly>, coplanar_back: &mut Vec<Poly>, front: &mut Vec<Poly>, back: &mut Vec<Poly>) {
    let n = poly.verts.len();
    // Bit 1 = some vertex is in front, bit 2 = some vertex is behind.
    let mut kinds = 0u8;
    let mut dists: Vec<f32> = Vec::with_capacity(n);
    for &v in &poly.verts {
        let d = plane.normal.dot(v) - plane.w;
        if d > PLANE_EPS {
            kinds |= 1;
        } else if d < -PLANE_EPS {
            kinds |= 2;
        }
        dists.push(d);
    }
    match kinds {
        0 => {
            if poly.plane.normal.dot(plane.normal) >= 0.0 {
                coplanar_front.push(poly.clone());
            } else {
                coplanar_back.push(poly.clone());
            }
        }
        1 => front.push(poly.clone()),
        2 => back.push(poly.clone()),
        _ => {
            let mut fverts: Vec<V3> = Vec::with_capacity(n + 2);
            let mut bverts: Vec<V3> = Vec::with_capacity(n + 2);
            for i in 0..n {
                let j = (i + 1) % n;
                let vi = poly.verts[i];
                let vj = poly.verts[j];
                let di = dists[i];
                let dj = dists[j];
                let front_i = di > PLANE_EPS;
                let back_i = di < -PLANE_EPS;
                if !back_i {
                    fverts.push(vi);
                }
                if !front_i {
                    bverts.push(vi);
                }
                let front_j = dj > PLANE_EPS;
                let back_j = dj < -PLANE_EPS;
                if (front_i && back_j) || (back_i && front_j) {
                    let denom = di - dj;
                    if denom.abs() > 1e-12 {
                        let t = di / denom;
                        let p = vi + (vj - vi) * t;
                        fverts.push(p);
                        bverts.push(p);
                    }
                }
            }
            if let Some(p) = Poly::new(fverts, poly.material, poly.smooth) {
                front.push(p);
            }
            if let Some(p) = Poly::new(bverts, poly.material, poly.smooth) {
                back.push(p);
            }
        }
    }
}

struct BspNode {
    plane: Option<Plane>,
    front: Option<Box<BspNode>>,
    back: Option<Box<BspNode>>,
    polys: Vec<Poly>,
}

impl BspNode {
    fn new() -> BspNode {
        BspNode { plane: None, front: None, back: None, polys: Vec::new() }
    }

    fn from_polys(polys: Vec<Poly>) -> BspNode {
        let mut node = BspNode::new();
        node.build(polys);
        node
    }

    fn build(&mut self, polys: Vec<Poly>) {
        if polys.is_empty() {
            return;
        }
        let plane = match self.plane {
            Some(p) => p,
            None => {
                let p = polys[0].plane;
                self.plane = Some(p);
                p
            }
        };
        let mut front = Vec::new();
        let mut back = Vec::new();
        for p in polys {
            let mut cf = Vec::new();
            let mut cb = Vec::new();
            split_polygon(plane, &p, &mut cf, &mut cb, &mut front, &mut back);
            self.polys.extend(cf);
            self.polys.extend(cb);
        }
        if !front.is_empty() {
            self.front.get_or_insert_with(|| Box::new(BspNode::new())).build(front);
        }
        if !back.is_empty() {
            self.back.get_or_insert_with(|| Box::new(BspNode::new())).build(back);
        }
    }

    /// Remove the parts of `polys` that lie inside this (solid) BSP tree.
    fn clip_polygons(&self, polys: Vec<Poly>) -> Vec<Poly> {
        let Some(plane) = self.plane else {
            return polys;
        };
        let mut front = Vec::new();
        let mut back = Vec::new();
        for p in polys {
            let mut cf = Vec::new();
            let mut cb = Vec::new();
            split_polygon(plane, &p, &mut cf, &mut cb, &mut front, &mut back);
            front.extend(cf);
            back.extend(cb);
        }
        if let Some(f) = &self.front {
            front = f.clip_polygons(front);
        }
        if let Some(b) = &self.back {
            back = b.clip_polygons(back);
        } else {
            back.clear();
        }
        front.extend(back);
        front
    }

    /// Clip all polygons in this tree against another solid.
    fn clip_to(&mut self, other: &BspNode) {
        let own = std::mem::take(&mut self.polys);
        self.polys = other.clip_polygons(own);
        if let Some(f) = &mut self.front {
            f.clip_to(other);
        }
        if let Some(b) = &mut self.back {
            b.clip_to(other);
        }
    }

    fn invert(&mut self) {
        for p in &mut self.polys {
            p.flip();
        }
        if let Some(plane) = &mut self.plane {
            plane.flip();
        }
        if let Some(f) = &mut self.front {
            f.invert();
        }
        if let Some(b) = &mut self.back {
            b.invert();
        }
        std::mem::swap(&mut self.front, &mut self.back);
    }

    fn all_polygons(&self) -> Vec<Poly> {
        let mut out = self.polys.clone();
        if let Some(f) = &self.front {
            out.extend(f.all_polygons());
        }
        if let Some(b) = &self.back {
            out.extend(b.all_polygons());
        }
        out
    }
}

/// Convert a BMesh into polygons. Coplanar/degenerate faces are dropped and
/// each closed component is oriented outward before entering the BSP.
fn mesh_to_polys(m: &BMesh, override_style: Option<(u16, bool)>) -> Vec<Poly> {
    let nv = m.verts.len();
    let mut tmp = m.clone();
    tmp.faces.retain(|f| {
        f.verts.len() >= 3
            && f.verts.iter().all(|&v| {
                let vi = v as usize;
                vi < nv && finite(m.verts[vi].co)
            })
    });
    if tmp.faces.is_empty() {
        return Vec::new();
    }
    tmp.orient_outward();
    let mut out = Vec::with_capacity(tmp.faces.len());
    for f in &tmp.faces {
        let ring: Vec<V3> = f.verts.iter().map(|&v| tmp.verts[v as usize].co).collect();
        let (material, smooth) = override_style.unwrap_or((f.material, f.smooth));
        if let Some(p) = Poly::new(ring, material, smooth) {
            out.push(p);
        }
    }
    out
}

struct Welder {
    tol: f32,
    inv_tol: f32,
    verts: Vec<BMVert>,
    cells: HashMap<(i64, i64, i64), Vec<u32>>,
}

impl Welder {
    fn new(tol: f32) -> Welder {
        Welder { tol, inv_tol: 1.0 / tol.max(1e-9), verts: Vec::new(), cells: HashMap::new() }
    }

    fn cell(p: V3) -> (i64, i64, i64) {
        (p.x.floor() as i64, p.y.floor() as i64, p.z.floor() as i64)
    }

    fn add(&mut self, p: V3) -> u32 {
        let scaled = V3 { x: p.x * self.inv_tol, y: p.y * self.inv_tol, z: p.z * self.inv_tol };
        let (cx, cy, cz) = Self::cell(scaled);
        let tol2 = self.tol * self.tol;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(list) = self.cells.get(&(cx + dx, cy + dy, cz + dz)) {
                        for &id in list {
                            if dist2(self.verts[id as usize].co, p) <= tol2 {
                                return id;
                            }
                        }
                    }
                }
            }
        }
        let id = self.verts.len() as u32;
        self.verts.push(BMVert { co: p, sel: false });
        self.cells.entry((cx, cy, cz)).or_default().push(id);
        id
    }
}

fn polys_to_mesh(polys: Vec<Poly>) -> BMesh {
    let mut welder = Welder::new(WELD_EPS);
    let mut faces = Vec::new();
    for poly in polys {
        let mut ring = poly.verts;
        if !normalize_ring(&mut ring) {
            continue;
        }
        let mut vs: Vec<u32> = Vec::with_capacity(ring.len());
        for p in ring {
            let id = welder.add(p);
            if vs.last() != Some(&id) {
                vs.push(id);
            }
        }
        if vs.len() > 2 && vs.first() == vs.last() {
            vs.pop();
        }
        if vs.len() < 3 {
            continue;
        }
        // Drop self-touching polygons that reuse a vertex.
        let mut seen = std::collections::HashSet::with_capacity(vs.len());
        if vs.iter().any(|v| !seen.insert(*v)) {
            continue;
        }
        faces.push(BMFace { verts: vs, sel: false, material: poly.material, smooth: poly.smooth });
    }
    let mut out = BMesh { verts: welder.verts, edges: Vec::new(), faces, uvs: Vec::new() };
    out.rebuild_edges();
    out.compact();
    // Do not reorient whole shells outward here: a subtraction can leave an
    // inner cavity whose faces must stay inverted (negative volume). The BSP
    // already preserves each polygon's winding.
    out.rebuild_edges();
    out
}

/// Evaluate the boolean operation between two meshes, returning a fresh mesh.
///
/// The result inherits face materials (and smoothing) from `a`; `b` uses the
/// first face style of `a` as its fallback so no foreign material slot leaks
/// into the result. Degenerate faces are removed and the result is compacted.
pub fn csg(a: &BMesh, b: &BMesh, op: BooleanOp) -> BMesh {
    let style = a.faces.first().map(|f| (f.material, f.smooth)).unwrap_or((0, false));
    let polys_a = mesh_to_polys(a, None);
    let polys_b = mesh_to_polys(b, Some(style));

    if polys_a.is_empty() {
        // Nothing in A: subtract/intersect are empty, union is B (restyled).
        if op == BooleanOp::Union {
            return polys_to_mesh(polys_b);
        }
        return BMesh::new();
    }
    if polys_b.is_empty() {
        // Nothing in B: union/subtract keep A, intersect is empty.
        if op == BooleanOp::Intersect {
            return BMesh::new();
        }
        return polys_to_mesh(polys_a);
    }

    let mut na = BspNode::from_polys(polys_a);
    let mut nb = BspNode::from_polys(polys_b);
    let result = match op {
        BooleanOp::Union => {
            na.clip_to(&nb);
            nb.clip_to(&na);
            nb.invert();
            nb.clip_to(&na);
            nb.invert();
            na.build(nb.all_polygons());
            na.all_polygons()
        }
        BooleanOp::Subtract => {
            na.invert();
            na.clip_to(&nb);
            nb.clip_to(&na);
            nb.invert();
            nb.clip_to(&na);
            nb.invert();
            na.build(nb.all_polygons());
            na.invert();
            na.all_polygons()
        }
        BooleanOp::Intersect => {
            na.invert();
            nb.clip_to(&na);
            nb.invert();
            na.clip_to(&nb);
            nb.clip_to(&na);
            na.build(nb.all_polygons());
            na.invert();
            na.all_polygons()
        }
    };
    polys_to_mesh(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use motor::math::v3;

    fn shifted(m: &mut BMesh, d: V3) {
        for v in &mut m.verts {
            v.co += d;
        }
    }

    fn assert_near(actual: f32, expected: f32, tol: f32, what: &str) {
        assert!((actual - expected).abs() <= tol, "{what}: esperado {expected}, obtido {actual}");
    }

    #[test]
    fn subtract_cubo_maior_menos_cubo_deslocado() {
        let a = BMesh::cube(2.0); // volume 8
        let mut b = BMesh::cube(1.0); // volume 1
        shifted(&mut b, v3(1.0, 0.0, 0.0)); // metade dentro: interseção 0.5
        let r = csg(&a, &b, BooleanOp::Subtract);
        assert!(r.faces.len() >= 6, "faces: {}", r.faces.len());
        assert!(!r.verts.is_empty());
        assert!(!r.edges.is_empty());
        // O volume assinado deve ser o do sólido resultante (8 - 0.5).
        assert_near(r.signed_volume(), 7.5, 0.05, "subtração");
    }

    #[test]
    fn union_intersect_e_disjuntos() {
        let a = BMesh::cube(2.0);
        let mut b = BMesh::cube(1.0);
        shifted(&mut b, v3(1.0, 0.0, 0.0));

        let u = csg(&a, &b, BooleanOp::Union);
        assert!(u.faces.len() >= 6);
        assert_near(u.signed_volume(), 8.5, 0.05, "união");

        let i = csg(&a, &b, BooleanOp::Intersect);
        assert!(i.faces.len() >= 6);
        assert_near(i.signed_volume(), 0.5, 0.02, "interseção");

        // Disjuntos
        let mut c = BMesh::cube(1.0);
        shifted(&mut c, v3(3.0, 0.0, 0.0));
        let u2 = csg(&a, &c, BooleanOp::Union);
        assert_near(u2.signed_volume(), 9.0, 0.05, "união disjunta");
        let i2 = csg(&a, &c, BooleanOp::Intersect);
        assert!(i2.faces.is_empty() || i2.signed_volume().abs() < 0.01, "interseção disjunta: {} faces / {}", i2.faces.len(), i2.signed_volume());
        let s2 = csg(&a, &c, BooleanOp::Subtract);
        assert_near(s2.signed_volume(), 8.0, 0.05, "subtração sem sobreposição");
    }

    #[test]
    fn aninhado_e_coplanar() {
        let a = BMesh::cube(2.0);
        let b = BMesh::cube(1.0); // totalmente dentro, sem tocar as faces

        let s = csg(&a, &b, BooleanOp::Subtract);
        assert_near(s.signed_volume(), 7.0, 0.05, "subtração aninhada");
        assert!(s.faces.len() >= 12, "faces: {}", s.faces.len());

        let u = csg(&a, &b, BooleanOp::Union);
        assert_near(u.signed_volume(), 8.0, 0.05, "união aninhada");

        let i = csg(&a, &b, BooleanOp::Intersect);
        assert_near(i.signed_volume(), 1.0, 0.05, "interseção aninhada");

        // Mesmo cubo: faces coplanares sobrepostas não podem duplicar volume.
        let same = csg(&a, &a.clone(), BooleanOp::Union);
        assert_near(same.signed_volume(), 8.0, 0.05, "união coplanar");
        let diff = csg(&a, &a.clone(), BooleanOp::Subtract);
        assert!(diff.signed_volume().abs() < 0.05, "subtração coplanar: {}", diff.signed_volume());
        let inter = csg(&a, &a.clone(), BooleanOp::Intersect);
        assert_near(inter.signed_volume(), 8.0, 0.05, "interseção coplanar");
    }

    #[test]
    fn materiais_e_smooth_herdados_de_a() {
        let mut a = BMesh::cube(2.0);
        for f in &mut a.faces {
            f.material = 3;
            f.smooth = true;
        }
        let mut b = BMesh::cube(1.0);
        for f in &mut b.faces {
            f.material = 9;
            f.smooth = false;
        }
        shifted(&mut b, v3(1.0, 0.0, 0.0));
        let r = csg(&a, &b, BooleanOp::Union);
        assert!(!r.faces.is_empty());
        assert!(r.faces.iter().all(|f| f.material == 3), "material de B vazou: {:?}", r.faces.iter().map(|f| f.material).collect::<Vec<_>>());
        assert!(r.faces.iter().all(|f| f.smooth));
    }

    #[test]
    fn primitivas_curvas_nao_panica_e_conservam_volume() {
        let cyl = BMesh::cylinder(16, 1.0, 2.0);
        let mut sphere = BMesh::uv_sphere(16, 8, 0.8);
        shifted(&mut sphere, v3(0.5, 0.0, 0.0));
        let cv = cyl.signed_volume().abs();
        let sv = sphere.signed_volume().abs();
        for op in BooleanOp::ALL {
            let r = csg(&cyl, &sphere, op);
            assert!(r.faces.len() >= 4, "{op:?} faces={}", r.faces.len());
            assert!(r.signed_volume().is_finite(), "{op:?} volume finito");
            let v = r.signed_volume();
            match op {
                BooleanOp::Union => {
                    assert!(v > cv.max(sv) * 0.5, "união: {v}");
                    assert!(v <= cv + sv + 0.2, "união: {v}");
                }
                BooleanOp::Subtract => {
                    assert!(v > 0.0 && v < cv + 0.2, "subtração: {v}");
                }
                BooleanOp::Intersect => {
                    assert!(v > 0.0 && v <= cv.min(sv) + 0.2, "interseção: {v}");
                }
            }
        }
    }

    #[test]
    fn entrada_degenerada_nao_panica() {
        let empty = BMesh::new();
        let cube = BMesh::cube(2.0);
        let plane = BMesh::plane(2.0);
        for op in BooleanOp::ALL {
            let e1 = csg(&empty, &cube, op);
            assert!(e1.faces.len() <= cube.faces.len() + 1);
            let e2 = csg(&cube, &empty, op);
            assert!(e2.signed_volume().is_finite());
            let _ = csg(&empty, &empty, op);
            let _ = csg(&plane, &cube, op);
            let _ = csg(&cube, &plane, op);
            let _ = csg(&plane, &plane, op);
        }
        // Face com índice inválido e face com vértices repetidos.
        let mut bad = BMesh::from_parts(
            vec![v3(0.0, 0.0, 0.0), v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)],
            vec![vec![0, 1, 2], vec![0, 0, 0, 1], vec![0, 1, 99]],
            None,
        );
        bad.rebuild_edges();
        for op in BooleanOp::ALL {
            let r = csg(&bad, &cube, op);
            assert!(r.signed_volume().is_finite(), "malformada: {op:?}");
            let r2 = csg(&cube, &bad, op);
            assert!(r2.signed_volume().is_finite(), "malformada invertida: {op:?}");
        }
    }
}
