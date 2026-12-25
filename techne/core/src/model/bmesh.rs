//! The edit mesh: a boundary representation with an explicit edge table and
//! face loops, in the spirit of Blender's BMesh.
//!
//! Blender keeps a half-edge structure (BMVert/BMEdge/BMFace + loops, disk and
//! radial cycles). This is the same idea in a smaller shape: faces own a loop
//! of vertex indices, edges are unique `(min, max)` pairs rebuilt from the
//! faces, and every adjacency query is derived from those two facts. Operators
//! mutate topology, set selection flags, and never leave a stale edge behind.

use motor::math::{v3, V3};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub struct BMVert {
    pub co: V3,
    pub sel: bool,
}

#[derive(Clone, Debug)]
pub struct BMEdge {
    pub a: u32,
    pub b: u32,
    pub sel: bool,
}

#[derive(Clone, Debug)]
pub struct BMFace {
    pub verts: Vec<u32>,
    pub sel: bool,
    pub material: u16,
    pub smooth: bool,
}

#[derive(Clone, Debug, Default)]
pub struct BMesh {
    pub verts: Vec<BMVert>,
    pub edges: Vec<BMEdge>,
    pub faces: Vec<BMFace>,
    /// Optional UV coordinate per vertex (same index as `verts`). Empty means
    /// the mesh has no UV layer yet; [`BMesh::ensure_uvs`] or the projections
    /// in [`super::uv`] fill it. When non-empty the invariant
    /// `uvs.len() == verts.len()` is kept by `compact`.
    pub uvs: Vec<[f32; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Element {
    Vertex,
    Edge,
    Face,
}

impl Element {
    pub fn label(self) -> &'static str {
        match self {
            Element::Vertex => "vértice",
            Element::Edge => "aresta",
            Element::Face => "face",
        }
    }
}

fn key(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

impl BMesh {
    pub fn new() -> BMesh {
        BMesh::default()
    }

    pub fn from_parts(
        verts: Vec<V3>,
        faces: Vec<Vec<u32>>,
        face_material: Option<Vec<u16>>,
    ) -> BMesh {
        let mut m = BMesh {
            verts: verts
                .into_iter()
                .map(|co| BMVert { co, sel: false })
                .collect(),
            edges: Vec::new(),
            faces: faces
                .into_iter()
                .enumerate()
                .map(|(i, verts)| BMFace {
                    verts,
                    sel: false,
                    material: face_material
                        .as_ref()
                        .and_then(|m| m.get(i).copied())
                        .unwrap_or(0),
                    smooth: false,
                })
                .collect(),
            uvs: Vec::new(),
        };
        m.rebuild_edges();
        m
    }

    // ── adjacency ────────────────────────────────────────────────────────

    /// The unique edge table, rebuilt from the faces; unaffected edges keep
    /// their selection flag.
    pub fn rebuild_edges(&mut self) {
        let old: HashMap<(u32, u32), bool> =
            self.edges.iter().map(|e| (key(e.a, e.b), e.sel)).collect();
        let mut map: HashMap<(u32, u32), usize> = HashMap::new();
        let mut edges = Vec::with_capacity(self.edges.len() + 8);
        for f in &self.faces {
            let n = f.verts.len();
            for i in 0..n {
                let a = f.verts[i];
                let b = f.verts[(i + 1) % n];
                if a == b {
                    continue;
                }
                let k = key(a, b);
                if map.contains_key(&k) {
                    continue;
                }
                map.insert(k, edges.len());
                edges.push(BMEdge {
                    a: k.0,
                    b: k.1,
                    sel: old.get(&k).copied().unwrap_or(false),
                });
            }
        }
        self.edges = edges;
    }

    pub fn edge_map(&self) -> HashMap<(u32, u32), usize> {
        self.edges
            .iter()
            .enumerate()
            .map(|(i, e)| (key(e.a, e.b), i))
            .collect()
    }

    /// For every face, the edge indices of its loop, in loop order.
    pub fn face_edges(&self) -> Vec<Vec<usize>> {
        let map = self.edge_map();
        self.faces
            .iter()
            .map(|f| {
                (0..f.verts.len())
                    .map(|i| {
                        map.get(&key(f.verts[i], f.verts[(i + 1) % f.verts.len()]))
                            .copied()
                            .unwrap_or(usize::MAX)
                    })
                    .collect()
            })
            .collect()
    }

    /// For every edge, the faces that use it.
    pub fn edge_faces(&self) -> Vec<Vec<usize>> {
        let map = self.edge_map();
        let mut out = vec![Vec::new(); self.edges.len()];
        for (fi, f) in self.faces.iter().enumerate() {
            for i in 0..f.verts.len() {
                if let Some(&ei) = map.get(&key(f.verts[i], f.verts[(i + 1) % f.verts.len()])) {
                    out[ei].push(fi);
                }
            }
        }
        out
    }

    /// For every vertex, the faces that use it.
    pub fn vert_faces(&self) -> Vec<Vec<usize>> {
        let mut out = vec![Vec::new(); self.verts.len()];
        for (fi, f) in self.faces.iter().enumerate() {
            for &v in &f.verts {
                if let Some(a) = out.get_mut(v as usize) {
                    a.push(fi);
                }
            }
        }
        out
    }

    // ── geometry ─────────────────────────────────────────────────────────

    pub fn face_normal(&self, fi: usize) -> V3 {
        let f = &self.faces[fi];
        let n = f.verts.len();
        if n < 3 {
            return v3(0.0, 0.0, 1.0);
        }
        // Newell's method: stable for non-planar polygons.
        let mut nx = 0.0;
        let mut ny = 0.0;
        let mut nz = 0.0;
        for i in 0..n {
            let p = self.verts[f.verts[i] as usize].co;
            let q = self.verts[f.verts[(i + 1) % n] as usize].co;
            nx += (p.y - q.y) * (p.z + q.z);
            ny += (p.z - q.z) * (p.x + q.x);
            nz += (p.x - q.x) * (p.y + q.y);
        }
        let n = v3(nx, ny, nz);
        if n.len() > 1e-12 {
            n.norm()
        } else {
            v3(0.0, 0.0, 1.0)
        }
    }

    pub fn face_area(&self, fi: usize) -> f32 {
        let f = &self.faces[fi];
        if f.verts.len() < 3 {
            return 0.0;
        }
        let a = self.verts[f.verts[0] as usize].co;
        let mut area = 0.0;
        for i in 1..f.verts.len() - 1 {
            let b = self.verts[f.verts[i] as usize].co - a;
            let c = self.verts[f.verts[i + 1] as usize].co - a;
            area += b.cross(c).len() * 0.5;
        }
        area
    }

    pub fn face_center(&self, fi: usize) -> V3 {
        let f = &self.faces[fi];
        if f.verts.is_empty() {
            return V3::default();
        }
        let mut c = V3::default();
        for &v in &f.verts {
            c += self.verts[v as usize].co;
        }
        c * (1.0 / f.verts.len() as f32)
    }

    /// Area-weighted vertex normals (flat faces contribute their normal once
    /// per corner; the area cancels when normalised).
    pub fn vert_normals(&self) -> Vec<V3> {
        let mut n = vec![V3::default(); self.verts.len()];
        for (fi, f) in self.faces.iter().enumerate() {
            let fn_ = self.face_normal(fi);
            for &v in &f.verts {
                if let Some(a) = n.get_mut(v as usize) {
                    *a += fn_;
                }
            }
        }
        for v in &mut n {
            if v.len() > 1e-12 {
                *v = v.norm();
            } else {
                *v = v3(0.0, 0.0, 1.0);
            }
        }
        n
    }

    pub fn bounds(&self) -> (V3, V3) {
        if self.verts.is_empty() {
            return (V3::default(), V3::default());
        }
        let mut lo = self.verts[0].co;
        let mut hi = self.verts[0].co;
        for v in &self.verts {
            lo = v3(lo.x.min(v.co.x), lo.y.min(v.co.y), lo.z.min(v.co.z));
            hi = v3(hi.x.max(v.co.x), hi.y.max(v.co.y), hi.z.max(v.co.z));
        }
        (lo, hi)
    }

    pub fn center(&self) -> V3 {
        let (lo, hi) = self.bounds();
        (lo + hi) * 0.5
    }

    pub fn radius(&self) -> f32 {
        let c = self.center();
        self.verts
            .iter()
            .map(|v| (v.co - c).len())
            .fold(0.0, f32::max)
    }

    /// Fan triangulation. Every polygon is convex for the primitives and for
    /// the operators that subdivide; an n-gon from a cut is still fan-safe for
    /// display because the fan is only used to rasterise it.
    pub fn triangles(&self) -> Vec<[u32; 3]> {
        let mut out = Vec::new();
        for f in &self.faces {
            if f.verts.len() < 3 {
                continue;
            }
            for i in 1..f.verts.len() - 1 {
                out.push([f.verts[0], f.verts[i], f.verts[i + 1]]);
            }
        }
        out
    }

    // ── selection ────────────────────────────────────────────────────────

    pub fn clear_selection(&mut self) {
        for v in &mut self.verts {
            v.sel = false;
        }
        for e in &mut self.edges {
            e.sel = false;
        }
        for f in &mut self.faces {
            f.sel = false;
        }
    }

    pub fn select_all(&mut self, on: bool) {
        for v in &mut self.verts {
            v.sel = on;
        }
        for e in &mut self.edges {
            e.sel = on;
        }
        for f in &mut self.faces {
            f.sel = on;
        }
    }

    pub fn selected_verts(&self) -> Vec<u32> {
        self.verts
            .iter()
            .enumerate()
            .filter(|(_, v)| v.sel)
            .map(|(i, _)| i as u32)
            .collect()
    }

    pub fn selected_faces(&self) -> Vec<usize> {
        self.faces
            .iter()
            .enumerate()
            .filter(|(_, f)| f.sel)
            .map(|(i, _)| i)
            .collect()
    }

    pub fn selected_edges(&self) -> Vec<usize> {
        self.edges
            .iter()
            .enumerate()
            .filter(|(_, e)| e.sel)
            .map(|(i, _)| i)
            .collect()
    }

    /// Switching between vertex/edge/face mode promotes the current selection
    /// so the work is not lost.
    pub fn promote_selection(&mut self, to: Element) {
        match to {
            Element::Vertex => {
                let faces = self.selected_faces();
                let edges = self.selected_edges();
                if !faces.is_empty() || !edges.is_empty() {
                    for fi in faces {
                        for &v in &self.faces[fi].verts {
                            self.verts[v as usize].sel = true;
                        }
                    }
                    for ei in edges {
                        self.verts[self.edges[ei].a as usize].sel = true;
                        self.verts[self.edges[ei].b as usize].sel = true;
                    }
                }
            }
            Element::Edge => {
                let verts: HashSet<u32> = self.selected_verts().into_iter().collect();
                let faces = self.selected_faces();
                if !verts.is_empty() {
                    for e in &mut self.edges {
                        if verts.contains(&e.a) && verts.contains(&e.b) {
                            e.sel = true;
                        }
                    }
                }
                for fi in faces {
                    let f = &self.faces[fi];
                    for i in 0..f.verts.len() {
                        let k = key(f.verts[i], f.verts[(i + 1) % f.verts.len()]);
                        if let Some(e) = self.edges.iter_mut().find(|e| key(e.a, e.b) == k) {
                            e.sel = true;
                        }
                    }
                }
            }
            Element::Face => {
                let verts: HashSet<u32> = self.selected_verts().into_iter().collect();
                let edges = self.selected_edges();
                if !verts.is_empty() {
                    for f in &mut self.faces {
                        if f.verts.iter().all(|v| verts.contains(v)) {
                            f.sel = true;
                        }
                    }
                }
                for ei in edges {
                    let e = self.edges[ei].clone();
                    for f in &mut self.faces {
                        if f.verts.iter().any(|v| *v == e.a) && f.verts.iter().any(|v| *v == e.b) {
                            f.sel = true;
                        }
                    }
                }
            }
        }
    }

    pub fn selected_vertices_for(&self, elem: Element) -> HashSet<u32> {
        let mut out: HashSet<u32> = self.selected_verts().into_iter().collect();
        match elem {
            Element::Vertex => {}
            Element::Edge => {
                for ei in self.selected_edges() {
                    out.insert(self.edges[ei].a);
                    out.insert(self.edges[ei].b);
                }
            }
            Element::Face => {
                for fi in self.selected_faces() {
                    for &v in &self.faces[fi].verts {
                        out.insert(v);
                    }
                }
            }
        }
        out
    }

    // ── transforms ───────────────────────────────────────────────────────

    pub fn translate_sel(&mut self, d: V3, elem: Element) {
        let verts = self.selected_vertices_for(elem);
        for &v in &verts {
            self.verts[v as usize].co += d;
        }
    }

    pub fn scale_sel(&mut self, center: V3, factor: f32, elem: Element) {
        let verts = self.selected_vertices_for(elem);
        for &v in &verts {
            let p = self.verts[v as usize].co;
            self.verts[v as usize].co = center + (p - center) * factor;
        }
    }

    pub fn rotate_sel(&mut self, center: V3, axis: V3, angle: f32, elem: Element) {
        let a = axis.norm();
        if a.len() < 1e-9 {
            return;
        }
        let (s, c) = angle.sin_cos();
        let verts = self.selected_vertices_for(elem);
        for &v in &verts {
            let p = self.verts[v as usize].co - center;
            // Rodrigues
            let r = p * c + a.cross(p) * s + a * (a.dot(p) * (1.0 - c));
            self.verts[v as usize].co = center + r;
        }
    }

    // ── topology ─────────────────────────────────────────────────────────

    /// Remove vertices no face uses, remap the faces, then rebuild edges.
    pub fn compact(&mut self) {
        let mut used = vec![false; self.verts.len()];
        for f in &self.faces {
            for &v in &f.verts {
                if let Some(u) = used.get_mut(v as usize) {
                    *u = true;
                }
            }
        }
        let mut remap = vec![u32::MAX; self.verts.len()];
        let mut verts = Vec::with_capacity(self.verts.len());
        let had_uvs = !self.uvs.is_empty();
        let old_uvs = std::mem::take(&mut self.uvs);
        let mut uvs: Vec<[f32; 2]> = if had_uvs {
            Vec::with_capacity(verts.capacity())
        } else {
            Vec::new()
        };
        for (i, v) in self.verts.iter().enumerate() {
            if used[i] {
                remap[i] = verts.len() as u32;
                verts.push(v.clone());
                if had_uvs {
                    uvs.push(old_uvs.get(i).copied().unwrap_or([0.0, 0.0]));
                }
            }
        }
        self.verts = verts;
        if had_uvs {
            self.uvs = uvs;
        }
        let mut faces = Vec::with_capacity(self.faces.len());
        for f in &self.faces {
            let mut vs = Vec::with_capacity(f.verts.len());
            for &v in &f.verts {
                let n = remap.get(v as usize).copied().unwrap_or(u32::MAX);
                if n == u32::MAX {
                    continue;
                }
                if vs.last() == Some(&n) {
                    continue;
                }
                vs.push(n);
            }
            if vs.len() > 2 && vs.first() == vs.last() {
                vs.pop();
            }
            if vs.len() >= 3 {
                faces.push(BMFace {
                    verts: vs,
                    ..f.clone()
                });
            }
        }
        self.faces = faces;
        self.rebuild_edges();
    }

    pub fn dissolve_selected(&mut self) {
        let sel: HashSet<usize> = self.selected_faces().into_iter().collect();
        if sel.is_empty() {
            return;
        }
        self.faces = self
            .faces
            .iter()
            .enumerate()
            .filter(|(i, _)| !sel.contains(i))
            .map(|(_, f)| f.clone())
            .collect();
        self.compact();
    }

    /// Delete faces touched by the current element selection, then loose
    /// vertices. This is the safe primitive behind X / Delete.
    pub fn delete_selected(&mut self, elem: Element) {
        let mut kill: HashSet<usize> = HashSet::new();
        match elem {
            Element::Face => {
                for fi in self.selected_faces() {
                    kill.insert(fi);
                }
            }
            Element::Vertex => {
                let vs: HashSet<u32> = self.selected_verts().into_iter().collect();
                for (fi, f) in self.faces.iter().enumerate() {
                    if f.verts.iter().any(|v| vs.contains(v)) {
                        kill.insert(fi);
                    }
                }
            }
            Element::Edge => {
                for ei in self.selected_edges() {
                    let e = self.edges[ei].clone();
                    for (fi, f) in self.faces.iter().enumerate() {
                        let n = f.verts.len();
                        for i in 0..n {
                            let a = f.verts[i];
                            let b = f.verts[(i + 1) % n];
                            if (a == e.a && b == e.b) || (a == e.b && b == e.a) {
                                kill.insert(fi);
                            }
                        }
                    }
                }
            }
        }
        if kill.is_empty() {
            return;
        }
        self.faces = self
            .faces
            .iter()
            .enumerate()
            .filter(|(i, _)| !kill.contains(i))
            .map(|(_, f)| f.clone())
            .collect();
        self.compact();
    }

    /// Extrude the selected face region along the average normal (0 keeps the
    /// new cap in place, which is what an interactive extrusion wants).
    pub fn extrude_region(&mut self, distance: f32) {
        let sel: Vec<usize> = self.selected_faces();
        if sel.is_empty() {
            return;
        }
        let originals: Vec<BMFace> = sel.iter().map(|&fi| self.faces[fi].clone()).collect();
        let sel_set: HashSet<usize> = sel.iter().copied().collect();
        let mut edge_count: HashMap<(u32, u32), usize> = HashMap::new();
        for f in &originals {
            let n = f.verts.len();
            for i in 0..n {
                *edge_count
                    .entry(key(f.verts[i], f.verts[(i + 1) % n]))
                    .or_insert(0) += 1;
            }
        }
        let mut boundary: Vec<(u32, u32, u16)> = Vec::new();
        for f in &originals {
            let n = f.verts.len();
            for i in 0..n {
                let a = f.verts[i];
                let b = f.verts[(i + 1) % n];
                if edge_count.get(&key(a, b)).copied().unwrap_or(0) == 1 {
                    boundary.push((a, b, f.material));
                }
            }
        }
        let mut vnormal: HashMap<u32, V3> = HashMap::new();
        for &fi in &sel {
            let n = self.face_normal(fi);
            for &v in &self.faces[fi].verts {
                *vnormal.entry(v).or_insert(V3::default()) += n;
            }
        }
        let mut vmap: HashMap<u32, u32> = HashMap::new();
        for f in &originals {
            for &v in &f.verts {
                if vmap.contains_key(&v) {
                    continue;
                }
                let mut co = self.verts[v as usize].co;
                let mut n = vnormal.get(&v).copied().unwrap_or(v3(0.0, 0.0, 1.0));
                if n.len() > 1e-9 {
                    n = n.norm();
                } else {
                    n = v3(0.0, 0.0, 1.0);
                }
                co += n * distance;
                let id = self.verts.len() as u32;
                self.verts.push(BMVert { co, sel: true });
                vmap.insert(v, id);
            }
        }
        // remove the originals, keep everything else
        self.faces = self
            .faces
            .iter()
            .enumerate()
            .filter(|(i, _)| !sel_set.contains(i))
            .map(|(_, f)| f.clone())
            .collect();
        for f in &originals {
            let verts: Vec<u32> = f.verts.iter().map(|v| vmap[v]).collect();
            self.faces.push(BMFace {
                verts,
                sel: true,
                material: f.material,
                smooth: f.smooth,
            });
        }
        for (a, b, mat) in boundary {
            self.faces.push(BMFace {
                verts: vec![a, b, vmap[&b], vmap[&a]],
                sel: false,
                material: mat,
                smooth: false,
            });
        }
        self.compact();
    }

    /// Inset each selected face and optionally push the new inner face along
    /// the normal (a picture-frame or a raised panel).
    pub fn inset_selected_faces(&mut self, amount: f32, depth: f32) {
        let sel = self.selected_faces();
        if sel.is_empty() {
            return;
        }
        let originals: Vec<BMFace> = sel.iter().map(|&fi| self.faces[fi].clone()).collect();
        let normals: Vec<V3> = sel.iter().map(|&fi| self.face_normal(fi)).collect();
        let centers: Vec<V3> = sel.iter().map(|&fi| self.face_center(fi)).collect();
        let sel_set: HashSet<usize> = sel.iter().copied().collect();
        self.faces = self
            .faces
            .iter()
            .enumerate()
            .filter(|(i, _)| !sel_set.contains(i))
            .map(|(_, f)| f.clone())
            .collect();
        for (f, (center, normal)) in originals.iter().zip(centers.iter().zip(normals.iter())) {
            let mut inner = Vec::with_capacity(f.verts.len());
            for &v in &f.verts {
                let p = self.verts[v as usize].co;
                let d = *center - p;
                let dist = d.len();
                let t = if dist > 1e-6 {
                    amount.min(dist * 0.95)
                } else {
                    0.0
                };
                let co =
                    p + if dist > 1e-6 {
                        d * (t / dist)
                    } else {
                        V3::default()
                    } + *normal * depth;
                let id = self.verts.len() as u32;
                self.verts.push(BMVert { co, sel: true });
                inner.push(id);
            }
            self.faces.push(BMFace {
                verts: inner.clone(),
                sel: true,
                material: f.material,
                smooth: f.smooth,
            });
            let n = f.verts.len();
            for i in 0..n {
                let a = f.verts[i];
                let b = f.verts[(i + 1) % n];
                self.faces.push(BMFace {
                    verts: vec![a, b, inner[(i + 1) % n], inner[i]],
                    sel: false,
                    material: f.material,
                    smooth: false,
                });
            }
        }
        self.compact();
    }

    /// Split each selected face into one quad per corner, inserting a vertex
    /// at the midpoint of every edge that touches the selection. Unselected
    /// neighbours receive the midpoint too, so the surface stays manifold.
    pub fn subdivide_selected_faces(&mut self) {
        let sel: Vec<usize> = self.selected_faces();
        if sel.is_empty() {
            return;
        }
        let sel_set: HashSet<usize> = sel.iter().copied().collect();
        let face_edges = self.face_edges();
        let mut mid: HashMap<usize, u32> = HashMap::new();
        for &fi in &sel {
            for &ei in &face_edges[fi] {
                if ei == usize::MAX || mid.contains_key(&ei) {
                    continue;
                }
                let e = &self.edges[ei];
                let p = (self.verts[e.a as usize].co + self.verts[e.b as usize].co) * 0.5;
                let id = self.verts.len() as u32;
                self.verts.push(BMVert { co: p, sel: false });
                mid.insert(ei, id);
            }
        }
        let old_faces = std::mem::take(&mut self.faces);
        let mut out: Vec<BMFace> = Vec::with_capacity(old_faces.len() * 2);
        for (fi, f) in old_faces.iter().enumerate() {
            let n = f.verts.len();
            let mut corners: Vec<u32> = Vec::with_capacity(n);
            let mut mids: Vec<u32> = Vec::with_capacity(n);
            for i in 0..n {
                corners.push(f.verts[i]);
                let ei = face_edges[fi][i];
                mids.push(mid.get(&ei).copied().unwrap_or(u32::MAX));
            }
            if sel_set.contains(&fi) {
                let mut center = V3::default();
                for &v in &f.verts {
                    center += self.verts[v as usize].co;
                }
                center = center * (1.0 / n as f32);
                let c = self.verts.len() as u32;
                self.verts.push(BMVert {
                    co: center,
                    sel: false,
                });
                for i in 0..n {
                    let m0 = mids[i];
                    let m1 = mids[(i + n - 1) % n];
                    if m0 == u32::MAX || m1 == u32::MAX {
                        continue;
                    }
                    out.push(BMFace {
                        verts: vec![corners[i], m0, c, m1],
                        sel: true,
                        material: f.material,
                        smooth: f.smooth,
                    });
                }
            } else {
                let mut vs = Vec::with_capacity(n * 2);
                for i in 0..n {
                    vs.push(corners[i]);
                    if mids[i] != u32::MAX {
                        vs.push(mids[i]);
                    }
                }
                out.push(BMFace {
                    verts: vs,
                    sel: false,
                    material: f.material,
                    smooth: f.smooth,
                });
            }
        }
        self.faces = out;
        self.compact();
    }

    /// Cut a quad ring at its midpoints. Returns false when the starting edge
    /// is not part of a closed ring of quads.
    pub fn loop_cut(&mut self, start_edge: usize) -> bool {
        if start_edge >= self.edges.len() || self.faces.is_empty() {
            return false;
        }
        let edge_faces = self.edge_faces();
        let face_edges = self.face_edges();
        if edge_faces[start_edge].len() != 2 {
            return false;
        }
        let mut used: HashSet<usize> = HashSet::new();
        let mut ring_edges: Vec<usize> = vec![start_edge];
        let mut ring_faces: Vec<usize> = Vec::new();
        let mut cur = start_edge;
        let mut closed = false;
        for _ in 0..self.faces.len() + 4 {
            let next = edge_faces[cur]
                .iter()
                .copied()
                .find(|fi| !used.contains(fi) && self.faces[*fi].verts.len() == 4);
            let Some(fi) = next else { break };
            used.insert(fi);
            ring_faces.push(fi);
            let (a, b) = (self.edges[cur].a, self.edges[cur].b);
            let opp = face_edges[fi].iter().copied().find(|&ei| {
                let e = &self.edges[ei];
                !(e.a == a || e.b == a || e.a == b || e.b == b)
            });
            let Some(opp) = opp else { break };
            if opp == start_edge {
                closed = true;
                break;
            }
            ring_edges.push(opp);
            cur = opp;
        }
        if !closed || ring_faces.is_empty() {
            return false;
        }
        let mut mid: HashMap<usize, u32> = HashMap::new();
        for &ei in &ring_edges {
            let e = &self.edges[ei];
            let p = (self.verts[e.a as usize].co + self.verts[e.b as usize].co) * 0.5;
            let id = self.verts.len() as u32;
            self.verts.push(BMVert { co: p, sel: true });
            mid.insert(ei, id);
        }
        let ring_set: HashSet<usize> = ring_edges.iter().copied().collect();
        let face_set: HashSet<usize> = ring_faces.iter().copied().collect();
        let old_faces = self.faces.clone();
        let mut out: Vec<BMFace> = Vec::with_capacity(old_faces.len() + ring_faces.len() * 2);
        for (fi, f) in old_faces.iter().enumerate() {
            if !face_set.contains(&fi) {
                out.push(f.clone());
                continue;
            }
            // find the two ring edges of this quad
            let mut hit: Vec<(usize, usize)> = Vec::new(); // (loop position, edge index)
            for i in 0..4 {
                let ei = face_edges[fi][i];
                if ring_set.contains(&ei) {
                    hit.push((i, ei));
                }
            }
            if hit.len() != 2 || (hit[0].0 + 2) % 4 != hit[1].0 {
                out.push(f.clone());
                continue;
            }
            // rotate so the first hit is at position 0
            let off = hit[0].0;
            let v: Vec<u32> = (0..4).map(|i| f.verts[(i + off) % 4]).collect();
            let m0 = mid[&hit[0].1];
            let m2 = mid[&hit[1].1];
            out.push(BMFace {
                verts: vec![v[0], m0, m2, v[3]],
                sel: false,
                material: f.material,
                smooth: f.smooth,
            });
            out.push(BMFace {
                verts: vec![m0, v[1], v[2], m2],
                sel: false,
                material: f.material,
                smooth: f.smooth,
            });
        }
        self.faces = out;
        self.compact();
        // select the new loop's edges: both endpoints are ring midpoints
        let midset: HashSet<u32> = mid.values().copied().collect();
        for e in &mut self.edges {
            if midset.contains(&e.a) && midset.contains(&e.b) {
                e.sel = true;
            }
        }
        true
    }

    /// Cut the mesh with the plane through `point` with direction `normal`
    /// (knife/bisect style). Every edge whose endpoints lie strictly on
    /// opposite sides gets one new vertex at the intersection, shared by the
    /// two adjacent faces through an edge cache. Every face with corners on
    /// both sides is split in two, one per side, keeping loop winding,
    /// selection, material slot and smooth flag on both halves. Faces that
    /// only touch the plane (or lie entirely on one side) are kept untouched.
    ///
    /// Vertices within `1e-5` of the plane count as lying on it and are reused
    /// rather than duplicated. When the UV layer exists, new vertices get the
    /// linearly interpolated UV and `uvs.len() == verts.len()` is kept; without
    /// a UV layer `uvs` stays empty. Degenerate results (fewer than three
    /// unique corners) are discarded.
    ///
    /// New vertices and the edges lying on the plane (the cut path) are marked
    /// selected. Returns the number of faces that were split; `0` means no
    /// face crossed the plane and the mesh topology was left unchanged.
    pub fn bisect_plane(&mut self, point: V3, normal: V3) -> usize {
        const EPS: f32 = 1e-5;
        let n_len = normal.len();
        if n_len < 1e-9 || self.verts.is_empty() || self.faces.is_empty() {
            return 0;
        }
        let n = normal * (1.0 / n_len);
        let dist: Vec<f32> = self.verts.iter().map(|v| (v.co - point).dot(n)).collect();
        let sides: Vec<i8> = dist
            .iter()
            .map(|&d| {
                if d > EPS {
                    1
                } else if d < -EPS {
                    -1
                } else {
                    0
                }
            })
            .collect();
        let crosses = self.faces.iter().any(|f| {
            let mut pos = false;
            let mut neg = false;
            for &v in &f.verts {
                match sides.get(v as usize).copied().unwrap_or(0) {
                    1 => pos = true,
                    -1 => neg = true,
                    _ => {}
                }
            }
            pos && neg
        });
        if !crosses {
            return 0;
        }
        if !self.uvs.is_empty() {
            self.uvs.resize(self.verts.len(), [0.0, 0.0]);
        }
        let clean_loop = |mut vs: Vec<u32>| -> Vec<u32> {
            let mut out: Vec<u32> = Vec::with_capacity(vs.len());
            for v in vs.drain(..) {
                if out.last() != Some(&v) {
                    out.push(v);
                }
            }
            if out.len() > 2 && out.first() == out.last() {
                out.pop();
            }
            let uniq: HashSet<u32> = out.iter().copied().collect();
            if uniq.len() < 3 {
                out.clear();
            }
            out
        };
        let mut cut_verts: HashMap<(u32, u32), u32> = HashMap::new();
        let old_faces = std::mem::take(&mut self.faces);
        let mut out_faces: Vec<BMFace> = Vec::with_capacity(old_faces.len() + 8);
        let mut split = 0usize;
        for f in old_faces {
            let m = f.verts.len();
            let mut pos = false;
            let mut neg = false;
            for &v in &f.verts {
                match sides.get(v as usize).copied().unwrap_or(0) {
                    1 => pos = true,
                    -1 => neg = true,
                    _ => {}
                }
            }
            if !(pos && neg) || m < 3 {
                out_faces.push(f);
                continue;
            }
            // Walk the loop, inserting a crossing vertex between strict pos
            // and strict neg corners. Corners on the plane stay in both sides.
            let mut aug: Vec<(u32, i8)> = Vec::with_capacity(m * 2);
            for i in 0..m {
                let a = f.verts[i];
                let b = f.verts[(i + 1) % m];
                let sa = sides.get(a as usize).copied().unwrap_or(0);
                let sb = sides.get(b as usize).copied().unwrap_or(0);
                aug.push((a, sa));
                if sa * sb == -1 {
                    let k = key(a, b);
                    let id = match cut_verts.get(&k).copied() {
                        Some(id) => id,
                        None => {
                            let pa = self.verts[a as usize].co;
                            let pb = self.verts[b as usize].co;
                            let da = dist[a as usize];
                            let db = dist[b as usize];
                            let t = da / (da - db);
                            let co = pa + (pb - pa) * t;
                            let id = self.verts.len() as u32;
                            self.verts.push(BMVert { co, sel: true });
                            if !self.uvs.is_empty() {
                                let ua = self.uvs[a as usize];
                                let ub = self.uvs[b as usize];
                                self.uvs.push([
                                    ua[0] + (ub[0] - ua[0]) * t,
                                    ua[1] + (ub[1] - ua[1]) * t,
                                ]);
                            }
                            cut_verts.insert(k, id);
                            id
                        }
                    };
                    aug.push((id, 0));
                }
            }
            let mut pos_loop: Vec<u32> = Vec::new();
            let mut neg_loop: Vec<u32> = Vec::new();
            for &(v, s) in &aug {
                if s >= 0 && pos_loop.last() != Some(&v) {
                    pos_loop.push(v);
                }
                if s <= 0 && neg_loop.last() != Some(&v) {
                    neg_loop.push(v);
                }
            }
            let pos_loop = clean_loop(pos_loop);
            let neg_loop = clean_loop(neg_loop);
            if pos_loop.len() >= 3 {
                out_faces.push(BMFace {
                    verts: pos_loop,
                    sel: f.sel,
                    material: f.material,
                    smooth: f.smooth,
                });
            }
            if neg_loop.len() >= 3 {
                out_faces.push(BMFace {
                    verts: neg_loop,
                    sel: f.sel,
                    material: f.material,
                    smooth: f.smooth,
                });
            }
            split += 1;
        }
        self.faces = out_faces;
        self.compact();
        // The cut path is the set of edges whose two endpoints lie on the plane.
        for e in &mut self.edges {
            let da = (self.verts[e.a as usize].co - point).dot(n).abs();
            let db = (self.verts[e.b as usize].co - point).dot(n).abs();
            if da <= EPS && db <= EPS {
                e.sel = true;
            }
        }
        split
    }

    pub fn merge_selected_verts(&mut self) {
        let sel = self.selected_verts();
        if sel.len() < 2 {
            return;
        }
        let target = sel[0];
        let mut center = V3::default();
        for &v in &sel {
            center += self.verts[v as usize].co;
        }
        center = center * (1.0 / sel.len() as f32);
        self.verts[target as usize].co = center;
        let set: HashSet<u32> = sel.into_iter().collect();
        let mut faces: Vec<BMFace> = Vec::with_capacity(self.faces.len());
        for f in &self.faces {
            let mut vs = Vec::with_capacity(f.verts.len());
            for &v in &f.verts {
                let n = if set.contains(&v) { target } else { v };
                if vs.last() != Some(&n) {
                    vs.push(n);
                }
            }
            if vs.len() > 2 && vs.first() == vs.last() {
                vs.pop();
            }
            if vs.len() >= 3 {
                faces.push(BMFace {
                    verts: vs,
                    ..f.clone()
                });
            }
        }
        self.faces = faces;
        self.verts[target as usize].sel = true;
        self.compact();
        if let Some(v) = self.verts.get_mut(target as usize) {
            v.sel = true;
        }
    }

    /// Fill a closed loop of selected boundary edges with one n-gon.
    pub fn fill_selected_edges(&mut self) -> bool {
        let sel = self.selected_edges();
        if sel.len() < 3 {
            return false;
        }
        let edges: Vec<(u32, u32)> = sel
            .iter()
            .map(|&ei| (self.edges[ei].a, self.edges[ei].b))
            .collect();
        let mut adj: HashMap<u32, Vec<u32>> = HashMap::new();
        for &(a, b) in &edges {
            adj.entry(a).or_default().push(b);
            adj.entry(b).or_default().push(a);
        }
        if adj.values().any(|v| v.len() != 2) {
            return false;
        }
        let start = edges[0].0;
        let mut loop_v = vec![start];
        let mut prev = start;
        let mut cur = adj[&start][0];
        while cur != start && loop_v.len() <= edges.len() + 1 {
            loop_v.push(cur);
            let n = adj[&cur]
                .iter()
                .copied()
                .find(|&x| x != prev)
                .unwrap_or(start);
            prev = cur;
            cur = n;
        }
        if cur != start || loop_v.len() != edges.len() + 1 {
            return false;
        }
        loop_v.pop();
        if loop_v.len() < 3 {
            return false;
        }
        // Orientation: match the adjacent face's normal opposite, which is
        // what a hole needs. If there is no neighbour, keep the walk.
        let avg = self.average_normal_around(&loop_v);
        if avg.len() > 1e-6 {
            let n = self.ngon_normal(&loop_v);
            if n.dot(avg) > 0.0 {
                loop_v.reverse();
            }
        }
        self.faces.push(BMFace {
            verts: loop_v,
            sel: true,
            material: 0,
            smooth: false,
        });
        self.compact();
        true
    }

    fn ngon_normal(&self, vs: &[u32]) -> V3 {
        let mut nx = 0.0;
        let mut ny = 0.0;
        let mut nz = 0.0;
        for i in 0..vs.len() {
            let p = self.verts[vs[i] as usize].co;
            let q = self.verts[vs[(i + 1) % vs.len()] as usize].co;
            nx += (p.y - q.y) * (p.z + q.z);
            ny += (p.z - q.z) * (p.x + q.x);
            nz += (p.x - q.x) * (p.y + q.y);
        }
        v3(nx, ny, nz)
    }

    fn average_normal_around(&self, vs: &[u32]) -> V3 {
        let set: HashSet<u32> = vs.iter().copied().collect();
        let mut n = V3::default();
        for (fi, f) in self.faces.iter().enumerate() {
            if f.verts.iter().any(|v| set.contains(v)) {
                n += self.face_normal(fi);
            }
        }
        if n.len() > 1e-9 {
            n.norm()
        } else {
            V3::default()
        }
    }

    pub fn flip_selected_faces(&mut self) {
        for f in &mut self.faces {
            if f.sel {
                f.verts.reverse();
            }
        }
        self.rebuild_edges();
    }

    pub fn flip_all(&mut self) {
        for f in &mut self.faces {
            f.verts.reverse();
        }
        self.rebuild_edges();
    }

    /// Make a closed mesh's normals point out. The signed volume of the face
    /// triangles tells which way is out without trusting any one normal.
    pub fn recalc_normals(&mut self) {
        let mut vol = 0.0;
        for f in &self.faces {
            if f.verts.len() < 3 {
                continue;
            }
            let a = self.verts[f.verts[0] as usize].co;
            for i in 1..f.verts.len() - 1 {
                let b = self.verts[f.verts[i] as usize].co;
                let c = self.verts[f.verts[i + 1] as usize].co;
                vol += a.dot(b.cross(c)) / 6.0;
            }
        }
        if vol < 0.0 {
            self.flip_all();
        }
        self.rebuild_edges();
    }

    /// Orient every connected component consistently and, when it is closed,
    /// outward. Unlike [`BMesh::recalc_normals`], which trusts one global
    /// volume, this walks the face adjacency and fixes each island on its own;
    /// a mesh made of a head and a separate neck cannot end up with one of
    /// them inside out.
    pub fn orient_outward(&mut self) {
        let n = self.faces.len();
        let mut edge_faces: HashMap<(u32, u32), Vec<(usize, bool)>> = HashMap::new();
        for (fi, f) in self.faces.iter().enumerate() {
            let m = f.verts.len();
            for i in 0..m {
                let a = f.verts[i];
                let b = f.verts[(i + 1) % m];
                if a == b {
                    continue;
                }
                let k = key(a, b);
                edge_faces.entry(k).or_default().push((fi, a == k.0));
            }
        }
        let mut flip = vec![false; n];
        let mut seen = vec![false; n];
        let mut comps: Vec<Vec<usize>> = Vec::new();
        for start in 0..n {
            if seen[start] {
                continue;
            }
            seen[start] = true;
            let mut q = vec![start];
            let mut comp = Vec::new();
            while let Some(fi) = q.pop() {
                comp.push(fi);
                let f = &self.faces[fi];
                let m = f.verts.len();
                for i in 0..m {
                    let a = f.verts[i];
                    let b = f.verts[(i + 1) % m];
                    if a == b {
                        continue;
                    }
                    let k = key(a, b);
                    let Some(neigh) = edge_faces.get(&k) else {
                        continue;
                    };
                    if neigh.len() != 2 {
                        continue;
                    }
                    let fi_fwd = a == k.0;
                    let fi_eff = fi_fwd ^ flip[fi];
                    for &(fj, fj_fwd) in neigh {
                        if fj == fi || seen[fj] {
                            continue;
                        }
                        seen[fj] = true;
                        flip[fj] = fj_fwd ^ !fi_eff;
                        q.push(fj);
                    }
                }
            }
            comps.push(comp);
        }
        for (fi, fl) in flip.iter().enumerate() {
            if *fl {
                self.faces[fi].verts.reverse();
            }
        }
        for comp in comps {
            let mut vol = 0.0;
            let mut boundary = false;
            for &fi in &comp {
                let f = &self.faces[fi];
                if f.verts.len() < 3 {
                    continue;
                }
                let a = self.verts[f.verts[0] as usize].co;
                for i in 1..f.verts.len() - 1 {
                    let b = self.verts[f.verts[i] as usize].co;
                    let c = self.verts[f.verts[i + 1] as usize].co;
                    vol += a.dot(b.cross(c)) / 6.0;
                }
                let m = f.verts.len();
                for i in 0..m {
                    let k = key(f.verts[i], f.verts[(i + 1) % m]);
                    if edge_faces.get(&k).is_some_and(|v| v.len() == 1) {
                        boundary = true;
                    }
                }
            }
            if !boundary && vol < 0.0 {
                for &fi in &comp {
                    self.faces[fi].verts.reverse();
                }
            }
        }
        self.rebuild_edges();
    }

    /// Edges with two faces that traverse them in the same direction. Zero on
    /// a consistently oriented surface.
    pub fn inconsistent_edges(&self) -> usize {
        let mut map: HashMap<(u32, u32), Vec<bool>> = HashMap::new();
        for f in &self.faces {
            let m = f.verts.len();
            for i in 0..m {
                let a = f.verts[i];
                let b = f.verts[(i + 1) % m];
                if a == b {
                    continue;
                }
                let k = key(a, b);
                map.entry(k).or_default().push(a == k.0);
            }
        }
        map.values()
            .filter(|v| v.len() == 2 && v[0] == v[1])
            .count()
    }

    /// Signed volume of the closed mesh (positive when the normals point out).
    pub fn signed_volume(&self) -> f32 {
        let mut vol = 0.0;
        for f in &self.faces {
            if f.verts.len() < 3 {
                continue;
            }
            let a = self.verts[f.verts[0] as usize].co;
            for i in 1..f.verts.len() - 1 {
                let b = self.verts[f.verts[i] as usize].co;
                let c = self.verts[f.verts[i + 1] as usize].co;
                vol += a.dot(b.cross(c)) / 6.0;
            }
        }
        vol
    }

    /// Set a material slot on the selected faces.
    pub fn set_material_selected(&mut self, mat: u16) {
        for f in &mut self.faces {
            if f.sel {
                f.material = mat;
            }
        }
    }

    pub fn set_smooth_selected(&mut self, smooth: bool) {
        for f in &mut self.faces {
            if f.sel {
                f.smooth = smooth;
            }
        }
    }

    // ── IO ───────────────────────────────────────────────────────────────

    pub fn to_obj(&self, name: &str) -> String {
        use std::fmt::Write;
        let mut s = String::new();
        let _ = writeln!(s, "# techne — model");
        let _ = writeln!(s, "o {name}");
        for v in &self.verts {
            let _ = writeln!(s, "v {:.6} {:.6} {:.6}", v.co.x, v.co.y, v.co.z);
        }
        for f in &self.faces {
            s.push('f');
            for &v in &f.verts {
                let _ = write!(s, " {}", v + 1);
            }
            s.push('\n');
        }
        s
    }

    pub fn from_obj(text: &str) -> Result<BMesh, String> {
        let mut verts: Vec<V3> = Vec::new();
        let mut faces: Vec<Vec<u32>> = Vec::new();
        for (ln, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut it = line.split_whitespace();
            match it.next() {
                Some("v") => {
                    let x: f32 = it
                        .next()
                        .ok_or_else(|| format!("linha {}: v sem x", ln + 1))?
                        .parse()
                        .map_err(|_| format!("linha {}: x inválido", ln + 1))?;
                    let y: f32 = it
                        .next()
                        .ok_or_else(|| format!("linha {}: v sem y", ln + 1))?
                        .parse()
                        .map_err(|_| format!("linha {}: y inválido", ln + 1))?;
                    let z: f32 = it
                        .next()
                        .ok_or_else(|| format!("linha {}: v sem z", ln + 1))?
                        .parse()
                        .map_err(|_| format!("linha {}: z inválido", ln + 1))?;
                    verts.push(v3(x, y, z));
                }
                Some("f") => {
                    let mut f = Vec::new();
                    for tok in it {
                        let first = tok.split('/').next().unwrap_or("");
                        let idx: i64 = first
                            .parse()
                            .map_err(|_| format!("linha {}: índice inválido", ln + 1))?;
                        let n = verts.len() as i64;
                        let i = if idx < 0 { n + idx } else { idx - 1 };
                        if i < 0 || i >= n {
                            return Err(format!("linha {}: vértice {} fora da malha", ln + 1, idx));
                        }
                        f.push(i as u32);
                    }
                    if f.len() >= 3 {
                        faces.push(f);
                    }
                }
                _ => {}
            }
        }
        if verts.is_empty() || faces.is_empty() {
            return Err("OBJ sem vértices ou faces".into());
        }
        let mut m = BMesh::from_parts(verts, faces, None);
        m.recalc_normals();
        Ok(m)
    }

    // ── primitives ───────────────────────────────────────────────────────

    pub fn cube(size: f32) -> BMesh {
        let h = size.max(1e-4) * 0.5;
        let verts = vec![
            v3(-h, -h, -h),
            v3(h, -h, -h),
            v3(h, h, -h),
            v3(-h, h, -h),
            v3(-h, -h, h),
            v3(h, -h, h),
            v3(h, h, h),
            v3(-h, h, h),
        ];
        let faces = vec![
            vec![0, 3, 2, 1],
            vec![4, 5, 6, 7],
            vec![0, 1, 5, 4],
            vec![2, 3, 7, 6],
            vec![0, 4, 7, 3],
            vec![1, 2, 6, 5],
        ];
        BMesh::from_parts(verts, faces, None)
    }

    pub fn plane(size: f32) -> BMesh {
        let h = size.max(1e-4) * 0.5;
        BMesh::from_parts(
            vec![
                v3(-h, -h, 0.0),
                v3(h, -h, 0.0),
                v3(h, h, 0.0),
                v3(-h, h, 0.0),
            ],
            vec![vec![0, 1, 2, 3]],
            None,
        )
    }

    pub fn cylinder(segments: usize, radius: f32, height: f32) -> BMesh {
        let n = segments.clamp(3, 256);
        let h = height.max(1e-4) * 0.5;
        let r = radius.max(1e-4);
        let mut verts = Vec::with_capacity(n * 2);
        for i in 0..n {
            let a = std::f32::consts::TAU * i as f32 / n as f32;
            verts.push(v3(a.cos() * r, a.sin() * r, -h));
        }
        for i in 0..n {
            let a = std::f32::consts::TAU * i as f32 / n as f32;
            verts.push(v3(a.cos() * r, a.sin() * r, h));
        }
        let mut faces = Vec::new();
        for i in 0..n {
            let j = (i + 1) % n;
            faces.push(vec![i as u32, j as u32, (n + j) as u32, (n + i) as u32]);
        }
        let mut bottom: Vec<u32> = (0..n).rev().map(|i| i as u32).collect();
        let mut top: Vec<u32> = (0..n).map(|i| (n + i) as u32).collect();
        faces.push(std::mem::take(&mut bottom));
        faces.push(std::mem::take(&mut top));
        BMesh::from_parts(verts, faces, None)
    }

    pub fn cone(segments: usize, radius: f32, height: f32) -> BMesh {
        let n = segments.clamp(3, 256);
        let h = height.max(1e-4);
        let r = radius.max(1e-4);
        let mut verts = Vec::with_capacity(n + 1);
        for i in 0..n {
            let a = std::f32::consts::TAU * i as f32 / n as f32;
            verts.push(v3(a.cos() * r, a.sin() * r, 0.0));
        }
        verts.push(v3(0.0, 0.0, h));
        let mut faces = Vec::new();
        for i in 0..n {
            let j = (i + 1) % n;
            faces.push(vec![i as u32, j as u32, n as u32]);
        }
        faces.push((0..n).rev().map(|i| i as u32).collect());
        BMesh::from_parts(verts, faces, None)
    }

    pub fn uv_sphere(segments: usize, rings: usize, radius: f32) -> BMesh {
        let seg = segments.clamp(3, 128);
        let rng = rings.clamp(2, 64);
        let r = radius.max(1e-4);
        let mut verts = Vec::new();
        // top pole, then the rings, then the bottom pole
        verts.push(v3(0.0, 0.0, r));
        for j in 1..rng {
            let phi = std::f32::consts::PI * j as f32 / rng as f32;
            let z = phi.cos() * r;
            let rr = phi.sin() * r;
            for i in 0..seg {
                let a = std::f32::consts::TAU * i as f32 / seg as f32;
                verts.push(v3(a.cos() * rr, a.sin() * rr, z));
            }
        }
        verts.push(v3(0.0, 0.0, -r));
        let bot = verts.len() as u32 - 1;
        let mut faces = Vec::new();
        let ring = |j: usize, i: usize| 1 + (j as u32 - 1) * seg as u32 + i as u32;
        for i in 0..seg {
            let i2 = (i + 1) % seg;
            faces.push(vec![0, ring(1, i), ring(1, i2)]);
        }
        for j in 1..rng - 1 {
            for i in 0..seg {
                let i2 = (i + 1) % seg;
                faces.push(vec![
                    ring(j, i),
                    ring(j + 1, i),
                    ring(j + 1, i2),
                    ring(j, i2),
                ]);
            }
        }
        for i in 0..seg {
            let i2 = (i + 1) % seg;
            faces.push(vec![bot, ring(rng - 1, i2), ring(rng - 1, i)]);
        }
        let mut m = BMesh::from_parts(verts, faces, None);
        m.recalc_normals();
        m
    }

    pub fn torus(segments: usize, sides: usize, major: f32, minor: f32) -> BMesh {
        let seg = segments.clamp(3, 128);
        let sid = sides.clamp(3, 128);
        let mut verts = Vec::with_capacity(seg * sid);
        for i in 0..seg {
            let u = std::f32::consts::TAU * i as f32 / seg as f32;
            for j in 0..sid {
                let v = std::f32::consts::TAU * j as f32 / sid as f32;
                let rr = major + minor * v.cos();
                verts.push(v3(u.cos() * rr, u.sin() * rr, minor * v.sin()));
            }
        }
        let mut faces = Vec::new();
        for i in 0..seg {
            let i2 = (i + 1) % seg;
            for j in 0..sid {
                let j2 = (j + 1) % sid;
                faces.push(vec![
                    (i * sid + j) as u32,
                    (i2 * sid + j) as u32,
                    (i2 * sid + j2) as u32,
                    (i * sid + j2) as u32,
                ]);
            }
        }
        let mut m = BMesh::from_parts(verts, faces, None);
        m.recalc_normals();
        m
    }

    pub fn circle(segments: usize, radius: f32) -> BMesh {
        let n = segments.clamp(3, 256);
        let r = radius.max(1e-4);
        let verts = (0..n)
            .map(|i| {
                let a = std::f32::consts::TAU * i as f32 / n as f32;
                v3(a.cos() * r, a.sin() * r, 0.0)
            })
            .collect();
        BMesh::from_parts(verts, vec![(0..n as u32).collect()], None)
    }

    pub fn grid(x: usize, y: usize, size: f32) -> BMesh {
        let x = x.clamp(1, 64);
        let y = y.clamp(1, 64);
        let h = size.max(1e-4) * 0.5;
        let mut verts = Vec::with_capacity((x + 1) * (y + 1));
        for j in 0..=y {
            for i in 0..=x {
                let u = i as f32 / x as f32;
                let v = j as f32 / y as f32;
                verts.push(v3(-h + u * size, -h + v * size, 0.0));
            }
        }
        let idx = |i: usize, j: usize| (j * (x + 1) + i) as u32;
        let mut faces = Vec::new();
        for j in 0..y {
            for i in 0..x {
                faces.push(vec![
                    idx(i, j),
                    idx(i + 1, j),
                    idx(i + 1, j + 1),
                    idx(i, j + 1),
                ]);
            }
        }
        BMesh::from_parts(verts, faces, None)
    }

    /// The eight unit corners, used by the viewport to show a selection
    /// pivot or a light/camera object.
    pub fn gizmo_cross(size: f32) -> BMesh {
        let s = size.max(0.01);
        let verts = vec![
            v3(-s, 0.0, 0.0),
            v3(s, 0.0, 0.0),
            v3(0.0, -s, 0.0),
            v3(0.0, s, 0.0),
            v3(0.0, 0.0, -s),
            v3(0.0, 0.0, s),
        ];
        BMesh::from_parts(verts, vec![], None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn o_cubo_tem_oito_vertices_e_doze_arestas() {
        let m = BMesh::cube(2.0);
        assert_eq!(m.verts.len(), 8);
        assert_eq!(m.faces.len(), 6);
        assert_eq!(m.edges.len(), 12);
        assert!(m.bounds().0.x < -0.99);
    }

    #[test]
    fn extrudar_uma_face_cria_cinco_faces_e_quatro_vertices_novos() {
        let mut m = BMesh::cube(2.0);
        m.faces[1].sel = true; // top
        m.extrude_region(1.0);
        assert_eq!(m.verts.len(), 12);
        assert_eq!(m.faces.len(), 10);
        assert_eq!(m.edges.len(), 20);
        let (_, hi) = m.bounds();
        assert!((hi.z - 2.0).abs() < 1e-4, "the cap should rise: {hi:?}");
    }

    #[test]
    fn inset_uma_face_mantem_a_area_coberta() {
        let mut m = BMesh::cube(2.0);
        m.faces[1].sel = true;
        m.inset_selected_faces(0.3, 0.2);
        // original top is gone; four ring quads + one inner face replace it
        assert_eq!(m.faces.len(), 10);
        assert_eq!(m.verts.len(), 12);
        let zs: Vec<f32> = m.verts.iter().map(|v| v.co.z).collect();
        assert!(zs.iter().any(|z| (*z - 1.2).abs() < 1e-4));
    }

    #[test]
    fn subdividir_uma_face_vira_quatro_quads() {
        let mut m = BMesh::plane(2.0);
        m.faces[0].sel = true;
        m.subdivide_selected_faces();
        assert_eq!(m.faces.len(), 4);
        assert_eq!(m.verts.len(), 9);
        assert!(m.faces.iter().all(|f| f.verts.len() == 4));
    }

    #[test]
    fn loop_cut_atravessa_o_cubo_e_fecha() {
        let mut m = BMesh::cube(2.0);
        // pick the top-front edge; the ring is the four vertical faces? The
        // top edge belongs to the top and the front face, and the ring walks
        // around the cube through those faces.
        let e = m
            .edges
            .iter()
            .position(|e| {
                let (a, b) = (m.verts[e.a as usize].co, m.verts[e.b as usize].co);
                (a.y + 1.0).abs() < 1e-4
                    && (b.y + 1.0).abs() < 1e-4
                    && (a.z - 1.0).abs() < 1e-4
                    && (b.z - 1.0).abs() < 1e-4
            })
            .unwrap();
        assert!(m.loop_cut(e));
        // the ring crosses four quads; each becomes two, so 6 - 4 + 8 = 10
        assert_eq!(m.faces.len(), 10);
        assert_eq!(m.edges.len(), 20);
    }

    #[test]
    fn juntar_dois_vertices_fecha_a_face() {
        let mut m = BMesh::plane(2.0);
        m.verts[0].sel = true;
        m.verts[1].sel = true;
        m.merge_selected_verts();
        // a quad with two adjacent corners merged becomes a triangle
        assert_eq!(m.faces.len(), 1);
        assert_eq!(m.faces[0].verts.len(), 3);
        assert_eq!(m.verts.len(), 3);
    }

    #[test]
    fn bisect_corta_o_cubo_ao_meio() {
        let mut m = BMesh::cube(2.0);
        let n = m.bisect_plane(v3(0.0, 0.0, 0.0), v3(0.0, 0.0, 1.0));
        assert_eq!(n, 4);
        assert_eq!(m.verts.len(), 12);
        assert_eq!(m.faces.len(), 10);
        assert_eq!(m.edges.len(), 20);
        assert!(
            (m.signed_volume() - 8.0).abs() < 1e-4,
            "volume: {}",
            m.signed_volume()
        );
        assert_eq!(m.inconsistent_edges(), 0);
        assert!(m.uvs.is_empty());
        assert_eq!(m.verts.iter().filter(|v| v.sel).count(), 4);
        assert!(m
            .verts
            .iter()
            .filter(|v| v.sel)
            .all(|v| v.co.z.abs() < 1e-4));
        let edge_faces = m.edge_faces();
        assert!(
            edge_faces.iter().all(|fs| fs.len() == 2),
            "malha deve continuar fechada"
        );
        let face_edges = m.face_edges();
        assert!(face_edges
            .iter()
            .all(|es| es.iter().all(|&ei| ei != usize::MAX)));
        assert_eq!(
            m.edges.iter().filter(|e| e.sel).count(),
            4,
            "anel do corte selecionado"
        );
    }

    #[test]
    fn bisect_diagonal_vertical_mantem_volume() {
        let mut m = BMesh::cube(2.0);
        // x + y = 0.25 corta o canto (1, 1) na diagonal vertical
        let n = m.bisect_plane(v3(0.25, 0.0, 0.0), v3(1.0, 1.0, 0.0));
        assert_eq!(n, 4);
        assert_eq!(m.verts.len(), 12);
        assert_eq!(m.faces.len(), 10);
        assert_eq!(m.edges.len(), 20);
        assert!((m.signed_volume() - 8.0).abs() < 1e-4);
        assert_eq!(m.inconsistent_edges(), 0);
        assert!(m.edge_faces().iter().all(|fs| fs.len() == 2));
    }

    #[test]
    fn bisect_plano_que_nao_cruza_nao_altera() {
        let mut m = BMesh::cube(2.0);
        let faces_before: Vec<Vec<u32>> = m.faces.iter().map(|f| f.verts.clone()).collect();
        let n = m.bisect_plane(v3(0.0, 0.0, 5.0), v3(0.0, 0.0, 1.0));
        assert_eq!(n, 0);
        assert_eq!(m.verts.len(), 8);
        assert_eq!(m.faces.len(), 6);
        assert_eq!(m.edges.len(), 12);
        let faces_after: Vec<Vec<u32>> = m.faces.iter().map(|f| f.verts.clone()).collect();
        assert_eq!(faces_before, faces_after);
    }

    #[test]
    fn bisect_por_vertices_existentes_nao_duplica() {
        // y = 1 é tangente ao cubo: só encosta nos vértices do topo
        let mut m = BMesh::cube(2.0);
        let n = m.bisect_plane(v3(0.0, 1.0, 0.0), v3(0.0, 1.0, 0.0));
        assert_eq!(n, 0);
        assert_eq!(m.verts.len(), 8);
        assert_eq!(m.faces.len(), 6);
        assert_eq!(m.edges.len(), 12);

        // x + y = 0 passa por quatro vértices existentes e corta topo/base
        let mut m = BMesh::cube(2.0);
        let n = m.bisect_plane(v3(0.0, 0.0, 0.0), v3(1.0, 1.0, 0.0));
        assert_eq!(n, 2);
        assert_eq!(m.verts.len(), 8, "nenhum vértice novo deve ser criado");
        assert_eq!(m.faces.len(), 8);
        assert_eq!(m.edges.len(), 14);
        assert!((m.signed_volume() - 8.0).abs() < 1e-4);
        assert_eq!(m.inconsistent_edges(), 0);
        assert_eq!(m.faces.iter().filter(|f| f.verts.len() == 3).count(), 4);
    }

    #[test]
    fn bisect_preserva_material_e_smooth() {
        let mut m = BMesh::cube(2.0);
        for (i, f) in m.faces.iter_mut().enumerate() {
            f.material = i as u16;
            f.smooth = i % 2 == 0;
        }
        let n = m.bisect_plane(v3(0.0, 0.0, 0.0), v3(0.0, 0.0, 1.0));
        assert_eq!(n, 4);
        let mut counts: HashMap<u16, usize> = HashMap::new();
        for f in &m.faces {
            *counts.entry(f.material).or_insert(0) += 1;
            assert_eq!(
                f.smooth,
                (f.material as usize) % 2 == 0,
                "smooth da face {}",
                f.material
            );
        }
        for i in 0..6u16 {
            let expected = if (2..=5).contains(&i) { 2 } else { 1 };
            assert_eq!(
                counts.get(&i).copied().unwrap_or(0),
                expected,
                "material {i}"
            );
        }
    }

    #[test]
    fn bisect_interpola_uv() {
        let mut m = BMesh::plane(2.0);
        m.uvs = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let n = m.bisect_plane(v3(0.0, 0.0, 0.0), v3(1.0, 0.0, 0.0));
        assert_eq!(n, 1);
        assert_eq!(m.verts.len(), 6);
        assert_eq!(m.uvs.len(), m.verts.len());
        assert_eq!(m.faces.len(), 2);
        assert_eq!(m.edges.len(), 7);
        let mut got: Vec<[f32; 2]> = Vec::new();
        for (i, v) in m.verts.iter().enumerate() {
            if v.co.x.abs() < 1e-5 {
                assert!(v.sel);
                got.push(m.uvs[i]);
            }
        }
        got.sort_by(|a, b| a[1].partial_cmp(&b[1]).unwrap());
        assert_eq!(got.len(), 2);
        assert!((got[0][0] - 0.5).abs() < 1e-5 && got[0][1].abs() < 1e-5);
        assert!((got[1][0] - 0.5).abs() < 1e-5 && (got[1][1] - 1.0).abs() < 1e-5);
        assert!(m.faces.iter().all(|f| f.verts.len() == 4));
        assert_eq!(m.inconsistent_edges(), 0);
    }

    #[test]
    fn obj_ida_e_volta() {
        let m = BMesh::cube(2.0);
        let text = m.to_obj("cubo");
        let back = BMesh::from_obj(&text).unwrap();
        assert_eq!(back.verts.len(), 8);
        assert_eq!(back.faces.len(), 6);
        assert_eq!(back.edges.len(), 12);
    }
}
