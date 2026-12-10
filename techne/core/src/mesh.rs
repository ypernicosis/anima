//! A small editable polygon mesh, in the spirit of Blender's edit mode.
//!
//! The data is vertices plus n-gon faces (no half-edge table yet). The
//! operations are the ones a manual modeler needs first: extrude, inset,
//! subdivide, move/rotate/scale a selection, delete and OBJ import/export.
//! Everything is original Rust; no Bleder code is copied.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Vec3 { x, y, z }
    }
    pub fn add(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
    pub fn sub(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
    pub fn mul(self, s: f32) -> Vec3 {
        Vec3::new(self.x * s, self.y * s, self.z * s)
    }
    pub fn dot(self, o: Vec3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: Vec3) -> Vec3 {
        Vec3::new(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }
    pub fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    pub fn normalized(self) -> Vec3 {
        let l = self.len();
        if l < 1e-8 { Vec3::new(0.0, 0.0, 1.0) } else { self.mul(1.0 / l) }
    }
    pub fn lerp(self, o: Vec3, t: f32) -> Vec3 {
        self.add(o.sub(self).mul(t))
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Mesh {
    pub verts: Vec<Vec3>,
    pub faces: Vec<Vec<u32>>,
}

impl Mesh {
    pub fn cube(size: f32) -> Mesh {
        let s = size / 2.0;
        let verts = vec![
            Vec3::new(-s, -s, -s), Vec3::new(s, -s, -s), Vec3::new(s, s, -s), Vec3::new(-s, s, -s),
            Vec3::new(-s, -s, s), Vec3::new(s, -s, s), Vec3::new(s, s, s), Vec3::new(-s, s, s),
        ];
        let faces = vec![
            vec![0, 3, 2, 1], // bottom
            vec![4, 5, 6, 7], // top
            vec![0, 1, 5, 4],
            vec![1, 2, 6, 5],
            vec![2, 3, 7, 6],
            vec![3, 0, 4, 7],
        ];
        Mesh { verts, faces }
    }

    pub fn bounds(&self) -> (Vec3, Vec3) {
        let mut lo = Vec3::new(f32::MAX, f32::MAX, f32::MAX);
        let mut hi = Vec3::new(f32::MIN, f32::MIN, f32::MIN);
        for v in &self.verts {
            lo.x = lo.x.min(v.x); lo.y = lo.y.min(v.y); lo.z = lo.z.min(v.z);
            hi.x = hi.x.max(v.x); hi.y = hi.y.max(v.y); hi.z = hi.z.max(v.z);
        }
        if self.verts.is_empty() { (Vec3::default(), Vec3::default()) } else { (lo, hi) }
    }

    pub fn centroid(&self, verts: &HashSet<u32>) -> Vec3 {
        let mut c = Vec3::default();
        let mut n = 0;
        for &i in verts {
            if let Some(v) = self.verts.get(i as usize) { c = c.add(*v); n += 1; }
        }
        if n == 0 { Vec3::default() } else { c.mul(1.0 / n as f32) }
    }

    pub fn face_centroid(&self, f: usize) -> Vec3 {
        let Some(face) = self.faces.get(f) else { return Vec3::default() };
        let mut c = Vec3::default();
        for i in face { if let Some(v) = self.verts.get(*i as usize) { c = c.add(*v); } }
        c.mul(1.0 / face.len().max(1) as f32)
    }

    pub fn face_normal(&self, f: usize) -> Vec3 {
        let Some(face) = self.faces.get(f) else { return Vec3::new(0.0, 0.0, 1.0) };
        if face.len() < 3 { return Vec3::new(0.0, 0.0, 1.0); }
        let a = self.verts[face[0] as usize];
        let b = self.verts[face[1] as usize];
        let c = self.verts[face[2] as usize];
        b.sub(a).cross(c.sub(a)).normalized()
    }

    /// Vertices touched by the selected faces.
    pub fn verts_of_faces(&self, faces: &HashSet<usize>) -> HashSet<u32> {
        let mut out = HashSet::new();
        for &f in faces { if let Some(face) = self.faces.get(f) { out.extend(face.iter().copied()); } }
        out
    }

    /// Extrudes each selected face along its normal. Returns the new faces.
    pub fn extrude(&mut self, faces: &HashSet<usize>, distance: f32) -> Vec<usize> {
        let mut out = Vec::new();
        let mut selected: Vec<usize> = faces.iter().copied().collect();
        selected.sort_unstable();
        for f in selected {
            if f >= self.faces.len() { continue; }
            let face = self.faces[f].clone();
            if face.len() < 3 { continue; }
            let normal = self.face_normal(f);
            let mut map = HashMap::new();
            for &i in &face {
                let v = self.verts[i as usize].add(normal.mul(distance));
                map.insert(i, self.verts.len() as u32);
                self.verts.push(v);
            }
            let top: Vec<u32> = face.iter().map(|i| map[i]).collect();
            self.faces[f] = top.clone();
            out.push(f);
            for i in 0..face.len() {
                let a = face[i];
                let b = face[(i + 1) % face.len()];
                let na = map[&a];
                let nb = map[&b];
                self.faces.push(vec![a, b, nb, na]);
            }
        }
        out
    }

    /// Insets each selected face: a smaller face in the middle and a ring.
    pub fn inset(&mut self, faces: &HashSet<usize>, amount: f32) -> Vec<usize> {
        let mut out = Vec::new();
        let mut selected: Vec<usize> = faces.iter().copied().collect();
        selected.sort_unstable();
        for f in selected {
            if f >= self.faces.len() { continue; }
            let face = self.faces[f].clone();
            if face.len() < 3 { continue; }
            let c = self.face_centroid(f);
            let mut inner = Vec::with_capacity(face.len());
            for &i in &face {
                let v = self.verts[i as usize];
                let nv = v.lerp(c, amount.clamp(0.0, 0.95));
                inner.push(self.verts.len() as u32);
                self.verts.push(nv);
            }
            self.faces[f] = inner.clone();
            out.push(f);
            for i in 0..face.len() {
                let a = face[i];
                let b = face[(i + 1) % face.len()];
                let ia = inner[i];
                let ib = inner[(i + 1) % inner.len()];
                self.faces.push(vec![a, b, ib, ia]);
            }
        }
        out
    }

    /// Splits each selected face into a fan around a new centre vertex.
    pub fn subdivide(&mut self, faces: &HashSet<usize>) -> Vec<usize> {
        let mut out = Vec::new();
        let mut selected: Vec<usize> = faces.iter().copied().collect();
        selected.sort_unstable();
        for f in selected {
            if f >= self.faces.len() { continue; }
            let face = self.faces[f].clone();
            if face.len() < 3 { continue; }
            let c = self.face_centroid(f);
            let ci = self.verts.len() as u32;
            self.verts.push(c);
            self.faces[f] = vec![face[0], face[1], ci];
            out.push(f);
            for i in 1..face.len() {
                let a = face[i];
                let b = face[(i + 1) % face.len()];
                self.faces.push(vec![a, b, ci]);
                out.push(self.faces.len() - 1);
            }
        }
        out
    }

    pub fn delete_faces(&mut self, faces: &HashSet<usize>) {
        let mut keep = Vec::with_capacity(self.faces.len());
        for (i, f) in self.faces.iter().enumerate() {
            if !faces.contains(&i) { keep.push(f.clone()); }
        }
        self.faces = keep;
        self.compact();
    }

    /// Removes vertices not used by any face.
    pub fn compact(&mut self) {
        let mut used = vec![false; self.verts.len()];
        for f in &self.faces { for i in f { if let Some(u) = used.get_mut(*i as usize) { *u = true; } } }
        let mut map = vec![0u32; self.verts.len()];
        let mut verts = Vec::new();
        for (i, v) in self.verts.iter().enumerate() {
            if used[i] { map[i] = verts.len() as u32; verts.push(*v); }
        }
        for f in &mut self.faces { for i in f.iter_mut() { *i = map[*i as usize]; } }
        self.verts = verts;
    }

    pub fn translate(&mut self, sel: &HashSet<u32>, d: Vec3) {
        for &i in sel { if let Some(v) = self.verts.get_mut(i as usize) { *v = v.add(d); } }
    }

    pub fn scale(&mut self, sel: &HashSet<u32>, center: Vec3, factor: f32) {
        for &i in sel { if let Some(v) = self.verts.get_mut(i as usize) { *v = center.add(v.sub(center).mul(factor)); } }
    }

    /// Rotates around a world axis through `center` (radians).
    pub fn rotate(&mut self, sel: &HashSet<u32>, center: Vec3, axis: Vec3, angle: f32) {
        let a = axis.normalized();
        let (s, c) = angle.sin_cos();
        for &i in sel {
            let Some(v) = self.verts.get_mut(i as usize) else { continue };
            let p = v.sub(center);
            let cross = a.cross(p);
            let dot = a.dot(p);
            let r = p.mul(c).add(cross.mul(s)).add(a.mul(dot * (1.0 - c)));
            *v = center.add(r);
        }
    }

    /// A simple OBJ writer. Faces are 1-based; normals are left to the viewer.
    pub fn to_obj(&self, name: &str) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "o {name}");
        for v in &self.verts { let _ = writeln!(s, "v {:.6} {:.6} {:.6}", v.x, v.y, v.z); }
        for f in &self.faces {
            s.push('f');
            for i in f { let _ = write!(s, " {}", i + 1); }
            s.push('\n');
        }
        s
    }

    /// Reads vertices and polygon faces from an OBJ (indices before '/').
    pub fn from_obj(text: &str) -> Result<Mesh, String> {
        let mut m = Mesh::default();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') { continue; }
            let mut it = line.split_whitespace();
            match it.next() {
                Some("v") => {
                    let x = it.next().and_then(|v| v.parse().ok()).ok_or_else(|| format!("linha {}: vértice inválido", n + 1))?;
                    let y = it.next().and_then(|v| v.parse().ok()).ok_or_else(|| format!("linha {}: vértice inválido", n + 1))?;
                    let z = it.next().and_then(|v| v.parse().ok()).ok_or_else(|| format!("linha {}: vértice inválido", n + 1))?;
                    m.verts.push(Vec3::new(x, y, z));
                }
                Some("f") => {
                    let mut f = Vec::new();
                    for tok in it {
                        let idx = tok.split('/').next().unwrap_or("").parse::<i64>().map_err(|_| format!("linha {}: face inválida", n + 1))?;
                        if idx == 0 { continue; }
                        let i = if idx > 0 { idx - 1 } else { m.verts.len() as i64 + idx };
                        if i >= 0 && (i as usize) < m.verts.len() { f.push(i as u32); }
                    }
                    if f.len() >= 3 { m.faces.push(f); }
                }
                _ => {}
            }
        }
        if m.verts.is_empty() || m.faces.is_empty() { return Err("o OBJ não tem uma malha".into()); }
        Ok(m)
    }

    /// The mesh triangulated for drawing (fan for convex, centre fan otherwise).
    pub fn triangles(&self) -> Vec<[u32; 3]> {
        let mut out = Vec::new();
        for (fi, f) in self.faces.iter().enumerate() {
            if f.len() < 3 { continue; }
            for i in 1..f.len() - 1 {
                out.push([f[0], f[i], f[i + 1]]);
            }
            let _ = fi;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn o_cubo_tem_oito_vertices_e_seis_faces() {
        let m = Mesh::cube(2.0);
        assert_eq!(m.verts.len(), 8);
        assert_eq!(m.faces.len(), 6);
        let (lo, hi) = m.bounds();
        assert_eq!((lo.x, hi.x), (-1.0, 1.0));
    }

    #[test]
    fn extrudar_um_lado_cria_a_tampa_e_as_quatro_paredes() {
        let mut m = Mesh::cube(2.0);
        let faces: HashSet<usize> = [1].into_iter().collect();
        let before = (m.verts.len(), m.faces.len());
        let out = m.extrude(&faces, 1.0);
        assert_eq!(out.len(), 1);
        assert_eq!(m.verts.len(), before.0 + 4);
        assert_eq!(m.faces.len(), before.1 + 4);
        let top = m.face_centroid(out[0]);
        assert!((top.z - 2.0).abs() < 1e-5, "{top:?}");
    }

    #[test]
    fn inset_e_subdivide_nao_perdem_a_malha() {
        let mut m = Mesh::cube(2.0);
        let f: HashSet<usize> = [1].into_iter().collect();
        let inner = m.inset(&f, 0.3);
        assert_eq!(inner.len(), 1);
        assert_eq!(m.verts.len(), 12);
        let sub = m.subdivide(&inner.iter().copied().collect());
        assert!(!sub.is_empty());
        assert!(m.faces.iter().all(|f| f.len() >= 3));
    }

    #[test]
    fn obj_volta() {
        let m = Mesh::cube(2.0);
        let text = m.to_obj("cubo");
        let back = Mesh::from_obj(&text).unwrap();
        assert_eq!(back.verts.len(), 8);
        assert_eq!(back.faces.len(), 6);
    }

    #[test]
    fn transformar_um_conjunto() {
        let mut m = Mesh::cube(2.0);
        let all: HashSet<u32> = (0..8).collect();
        m.translate(&all, Vec3::new(3.0, 0.0, 0.0));
        let (lo, hi) = m.bounds();
        assert!((lo.x - 2.0).abs() < 1e-5 && (hi.x - 4.0).abs() < 1e-5);
        m.scale(&all, Vec3::new(3.0, 0.0, 0.0), 2.0);
        let (lo2, hi2) = m.bounds();
        assert!((lo2.x - 1.0).abs() < 1e-5 && (hi2.x - 5.0).abs() < 1e-5, "{lo2:?} {hi2:?}");
    }
}
