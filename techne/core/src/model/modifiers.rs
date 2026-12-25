//! Modifiers: the non-destructive stack Blender evaluates after the edit
//! mesh. A modifier takes a copy of the mesh, returns another copy, and the
//! dependency graph caches the result. The algorithms here are original Rust;
//! the design (a stack of named modifiers with a viewport toggle) follows the
//! Blender modifier system, not its code.

use super::bmesh::{BMesh, BMVert};
use super::boolean::{csg, BooleanOp};
use super::scene::Id;
use motor::math::{v3, V3};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Modifier {
    Subsurf { levels: u8 },
    Mirror { axis: u8, merge: f32 },
    Array { count: u32, offset: [f32; 3] },
    Solidify { thickness: f32 },
    Bevel { width: f32 },
    Boolean { op: BooleanOp, with: Id },
}

impl Modifier {
    pub fn label(&self) -> &'static str {
        match self {
            Modifier::Subsurf { .. } => "subdivisão de superfície",
            Modifier::Mirror { .. } => "espelho",
            Modifier::Array { .. } => "matriz",
            Modifier::Solidify { .. } => "espessura",
            Modifier::Bevel { .. } => "chanfro",
            Modifier::Boolean { .. } => "booleano",
        }
    }

    pub fn icon(&self) -> &'static str {
        match self {
            Modifier::Subsurf { .. } => "grid",
            Modifier::Mirror { .. } => "flip",
            Modifier::Array { .. } => "copy",
            Modifier::Solidify { .. } => "layers",
            Modifier::Bevel { .. } => "square",
            Modifier::Boolean { .. } => "boolean",
        }
    }

    pub fn apply(&self, m: &BMesh) -> BMesh {
        match self {
            Modifier::Subsurf { levels } => {
                let mut out = m.clone();
                for _ in 0..(*levels).clamp(0, 4) {
                    out = catmull_clark(&out);
                }
                out
            }
            Modifier::Mirror { axis, merge } => mirror(m, *axis, *merge),
            Modifier::Array { count, offset } => array(m, *count, v3(offset[0], offset[1], offset[2])),
            Modifier::Solidify { thickness } => solidify(m, *thickness),
            Modifier::Bevel { width } => bevel(m, *width),
            // Without a target object the boolean is a pass-through; scene
            // evaluation resolves `with` and calls `apply_with_target`.
            Modifier::Boolean { .. } => m.clone(),
        }
    }

    /// Apply the modifier using an explicit target mesh. Only the boolean
    /// modifier uses `target`; every other modifier behaves like [`apply`].
    pub fn apply_with_target(&self, m: &BMesh, target: &BMesh) -> BMesh {
        match self {
            Modifier::Boolean { op, .. } => csg(m, target, *op),
            _ => self.apply(m),
        }
    }
}

pub fn apply_stack(m: &BMesh, stack: &[Modifier]) -> BMesh {
    let mut out = m.clone();
    for md in stack {
        out = md.apply(&out);
    }
    out
}

/// Catmull-Clark subdivision. Works on any polygon mesh: every face becomes
/// one quad per corner, and the new positions use the face point, edge points
/// and the valence of each old vertex.
pub fn catmull_clark(m: &BMesh) -> BMesh {
    if m.faces.is_empty() {
        return m.clone();
    }
    let face_faces = m.edge_faces();
    let vert_faces = m.vert_faces();
    let face_edges = m.face_edges();
    let nv = m.verts.len();

    let face_pt: Vec<V3> = (0..m.faces.len()).map(|fi| m.face_center(fi)).collect();

    let mut edge_pt: Vec<V3> = Vec::with_capacity(m.edges.len());
    for (ei, e) in m.edges.iter().enumerate() {
        let a = m.verts[e.a as usize].co;
        let b = m.verts[e.b as usize].co;
        let adj = &face_faces[ei];
        if adj.len() == 2 {
            edge_pt.push((a + b + face_pt[adj[0]] + face_pt[adj[1]]) * 0.25);
        } else {
            edge_pt.push((a + b) * 0.5);
        }
    }

    let mut vert_pt: Vec<V3> = Vec::with_capacity(nv);
    for (vi, v) in m.verts.iter().enumerate() {
        let faces = &vert_faces[vi];
        let incident_edges: Vec<usize> = m
            .edges
            .iter()
            .enumerate()
            .filter(|(_, e)| e.a as usize == vi || e.b as usize == vi)
            .map(|(i, _)| i)
            .collect();
        let boundary: Vec<usize> = incident_edges.iter().copied().filter(|&ei| face_faces[ei].len() == 1).collect();
        if !boundary.is_empty() {
            // Boundary rule: 6/8 of the vertex and 1/8 of each of the two
            // neighbours along the boundary.
            let mut p = v.co * (6.0 / 8.0);
            let mut n = 1;
            for &ei in boundary.iter().take(2) {
                let e = &m.edges[ei];
                let other = if e.a as usize == vi { e.b } else { e.a };
                p += m.verts[other as usize].co * (1.0 / 8.0);
                n += 1;
            }
            let _ = n;
            vert_pt.push(p);
        } else {
            let valence = incident_edges.len().max(1) as f32;
            let mut f = V3::default();
            for &fi in faces {
                f += face_pt[fi];
            }
            if !faces.is_empty() {
                f = f * (1.0 / faces.len() as f32);
            }
            let mut r = V3::default();
            for &ei in &incident_edges {
                let e = &m.edges[ei];
                r += (m.verts[e.a as usize].co + m.verts[e.b as usize].co) * 0.5;
            }
            if !incident_edges.is_empty() {
                r = r * (1.0 / incident_edges.len() as f32);
            }
            let p = v.co;
            vert_pt.push((f + r * 2.0 + p * (valence - 3.0)) * (1.0 / valence));
        }
    }

    let mut verts: Vec<BMVert> = Vec::with_capacity(nv + m.edges.len() + m.faces.len());
    for (i, p) in vert_pt.iter().enumerate() {
        verts.push(BMVert { co: *p, sel: m.verts[i].sel });
    }
    let edge_base = verts.len() as u32;
    for (i, p) in edge_pt.iter().enumerate() {
        verts.push(BMVert { co: *p, sel: m.edges[i].sel });
    }
    let face_base = verts.len() as u32;
    for (i, p) in face_pt.iter().enumerate() {
        verts.push(BMVert { co: *p, sel: m.faces[i].sel });
    }

    let mut faces = Vec::with_capacity(m.faces.len() * 4);
    for (fi, f) in m.faces.iter().enumerate() {
        let n = f.verts.len();
        for i in 0..n {
            let v = f.verts[i];
            let e_next = face_edges[fi][i];
            let e_prev = face_edges[fi][(i + n - 1) % n];
            if e_next == usize::MAX || e_prev == usize::MAX {
                continue;
            }
            faces.push(super::bmesh::BMFace {
                verts: vec![v, edge_base + e_next as u32, face_base + fi as u32, edge_base + e_prev as u32],
                sel: false,
                material: f.material,
                smooth: true,
            });
        }
    }

    let mut out = BMesh { verts, edges: Vec::new(), faces, uvs: Vec::new() };
    out.rebuild_edges();
    out
}

pub fn mirror(m: &BMesh, axis: u8, merge: f32) -> BMesh {
    let axis = axis.min(2) as usize;
    let mut out = m.clone();
    let mut map: Vec<u32> = vec![u32::MAX; m.verts.len()];
    for (i, v) in m.verts.iter().enumerate() {
        let c = [v.co.x, v.co.y, v.co.z][axis];
        if c.abs() <= merge.max(0.0) {
            map[i] = i as u32;
        } else {
            let mut p = v.co;
            match axis {
                0 => p.x = -p.x,
                1 => p.y = -p.y,
                _ => p.z = -p.z,
            }
            map[i] = out.verts.len() as u32;
            out.verts.push(BMVert { co: p, sel: false });
        }
    }
    for f in &m.faces {
        let all_on_plane = f.verts.iter().all(|&v| [m.verts[v as usize].co.x, m.verts[v as usize].co.y, m.verts[v as usize].co.z][axis].abs() <= merge.max(0.0));
        if all_on_plane {
            continue;
        }
        let mut vs: Vec<u32> = f.verts.iter().map(|&v| map[v as usize]).collect();
        vs.reverse();
        out.faces.push(super::bmesh::BMFace { verts: vs, sel: f.sel, material: f.material, smooth: f.smooth });
    }
    out.compact();
    out
}

pub fn array(m: &BMesh, count: u32, offset: V3) -> BMesh {
    let count = count.clamp(1, 128);
    let mut out = m.clone();
    for k in 1..count {
        let base = out.verts.len() as u32;
        for v in &m.verts {
            out.verts.push(BMVert { co: v.co + offset * k as f32, sel: false });
        }
        for f in &m.faces {
            out.faces.push(super::bmesh::BMFace {
                verts: f.verts.iter().map(|v| v + base).collect(),
                sel: false,
                material: f.material,
                smooth: f.smooth,
            });
        }
    }
    out.rebuild_edges();
    out
}

pub fn solidify(m: &BMesh, thickness: f32) -> BMesh {
    let t = thickness.max(1e-5);
    let normals = m.vert_normals();
    let mut out = m.clone();
    let nv = m.verts.len();
    for (i, v) in m.verts.iter().enumerate() {
        out.verts.push(BMVert { co: v.co - normals[i] * t, sel: false });
    }
    for f in &m.faces {
        let vs: Vec<u32> = f.verts.iter().rev().map(|v| *v + nv as u32).collect();
        out.faces.push(super::bmesh::BMFace { verts: vs, sel: false, material: f.material, smooth: f.smooth });
    }
    let ef = m.edge_faces();
    for (ei, e) in m.edges.iter().enumerate() {
        if ef[ei].len() != 1 {
            continue;
        }
        let mat = m.faces[ef[ei][0]].material;
        // The rim points out: [outer a, inner a, inner b, outer b].
        out.faces.push(super::bmesh::BMFace {
            verts: vec![e.a, e.a + nv as u32, e.b + nv as u32, e.b],
            sel: false,
            material: mat,
            smooth: false,
        });
    }
    out.rebuild_edges();
    out
}

/// Chamfer every edge. Each face is shrunk toward its centre; a quad bridges
/// each edge, and a small polygon closes every original corner. One segment,
/// which is the useful default for a hard-surface blockout.
pub fn bevel(m: &BMesh, width: f32) -> BMesh {
    let width = width.max(1e-5);
    let mut inner: Vec<Vec<u32>> = Vec::with_capacity(m.faces.len());
    let mut out = BMesh { verts: m.verts.clone(), edges: Vec::new(), faces: Vec::new(), uvs: Vec::new() };
    for (fi, f) in m.faces.iter().enumerate() {
        let c = m.face_center(fi);
        let mut iv = Vec::with_capacity(f.verts.len());
        for &v in &f.verts {
            let p = m.verts[v as usize].co;
            let d = c - p;
            let len = d.len();
            let t = if len > 1e-6 { (width * 0.75).min(len * 0.45) / len } else { 0.0 };
            let q = p + d * t;
            iv.push(out.verts.len() as u32);
            out.verts.push(BMVert { co: q, sel: false });
        }
        out.faces.push(super::bmesh::BMFace { verts: iv.clone(), sel: false, material: f.material, smooth: false });
        inner.push(iv);
    }
    let ef = m.edge_faces();
    let fe = m.face_edges();
    // edge -> (face, loop position) for both sides
    let mut sides: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
    for (fi, edges) in fe.iter().enumerate() {
        for (i, &ei) in edges.iter().enumerate() {
            sides.entry(ei).or_default().push((fi, i));
        }
    }
    for (ei, e) in m.edges.iter().enumerate() {
        let adj = &ef[ei];
        if adj.len() == 2 {
            let (f1, i1) = sides[&ei][0];
            let (f2, i2) = sides[&ei][1];
            let a = m.faces[f1].verts[i1];
            let b = m.faces[f1].verts[(i1 + 1) % m.faces[f1].verts.len()];
            let ia = inner[f1][i1];
            let ib = inner[f1][(i1 + 1) % m.faces[f1].verts.len()];
            let ja = inner[f2][i2];
            let jb = inner[f2][(i2 + 1) % m.faces[f2].verts.len()];
            let _ = (a, b);
            out.faces.push(super::bmesh::BMFace { verts: vec![ia, ib, jb, ja], sel: false, material: m.faces[f1].material, smooth: false });
        } else if adj.len() == 1 {
            // an open border keeps a small flat rim instead of a gap
            let (f1, i1) = sides[&ei][0];
            let ia = inner[f1][i1];
            let ib = inner[f1][(i1 + 1) % m.faces[f1].verts.len()];
            out.faces.push(super::bmesh::BMFace { verts: vec![e.a, e.b, ib, ia], sel: false, material: m.faces[f1].material, smooth: false });
        }
    }
    // corner caps
    let vf = m.vert_faces();
    for (vi, faces) in vf.iter().enumerate() {
        if faces.len() < 3 {
            continue;
        }
        let mut n = V3::default();
        for &fi in faces {
            n += m.face_normal(fi);
        }
        if n.len() < 1e-9 {
            continue;
        }
        n = n.norm();
        let up = if n.z.abs() < 0.9 { v3(0.0, 0.0, 1.0) } else { v3(1.0, 0.0, 0.0) };
        let u = n.cross(up).norm();
        let v = n.cross(u).norm();
        let p = m.verts[vi].co;
        let mut pts: Vec<(f32, u32)> = faces
            .iter()
            .filter_map(|&fi| {
                let loop_pos = m.faces[fi].verts.iter().position(|&x| x as usize == vi)?;
                let id = inner[fi][loop_pos];
                let q = out.verts[id as usize].co - p;
                Some((q.dot(v).atan2(q.dot(u)), id))
            })
            .collect();
        pts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut vs: Vec<u32> = pts.into_iter().map(|(_, id)| id).collect();
        // remove duplicates while preserving order
        let mut seen = HashSet::new();
        vs.retain(|id| seen.insert(*id));
        if vs.len() >= 3 {
            out.faces.push(super::bmesh::BMFace { verts: vs, sel: false, material: 0, smooth: false });
        }
    }
    // the original corners are no longer used by any face; keeping them would
    // inflate the bounds and leave loose vertices in edit mode
    out.compact();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn o_espelho_duplica_e_inverte_a_face() {
        let mut m = BMesh::cube(2.0);
        m.verts.iter_mut().for_each(|v| v.co.x += 2.0);
        let r = mirror(&m, 0, 0.001);
        assert_eq!(r.verts.len(), 16);
        assert_eq!(r.faces.len(), 12);
    }

    #[test]
    fn a_matriz_repte_o_offset() {
        let m = BMesh::cube(1.0);
        let r = array(&m, 4, v3(2.0, 0.0, 0.0));
        assert_eq!(r.verts.len(), 32);
        assert_eq!(r.faces.len(), 24);
        let (lo, hi) = r.bounds();
        assert!(lo.x < -0.4 && hi.x > 6.4);
    }

    #[test]
    fn a_espessura_fecha_as_bordas() {
        let m = BMesh::plane(2.0);
        let r = solidify(&m, 0.2);
        assert_eq!(r.verts.len(), 8);
        assert_eq!(r.faces.len(), 6);
    }

    #[test]
    fn o_subsurf_de_um_cubo_vira_vinte_e_quatro_quads() {
        let m = BMesh::cube(2.0);
        let r = catmull_clark(&m);
        assert_eq!(r.verts.len(), 26);
        assert_eq!(r.faces.len(), 24);
        assert!(r.faces.iter().all(|f| f.verts.len() == 4));
        // the cube's old corners are gone; the extremes are now face/edge
        // points, not the original vertices
        assert!(r.verts.iter().all(|v| (v.co - v3(1.0, 1.0, 1.0)).len() > 1e-3));
        let (lo, hi) = r.bounds();
        assert!(lo.x >= -1.0 && hi.x <= 1.0);
    }

    #[test]
    fn o_chanfro_de_um_cubo_tem_faces_de_canto_e_de_aresta() {
        let m = BMesh::cube(2.0);
        let r = bevel(&m, 0.2);
        assert_eq!(r.verts.len(), 24);
        assert_eq!(r.faces.len(), 26);
        assert!(r.faces.iter().all(|f| f.verts.len() >= 3));
        assert!(r.edges.len() > 12);
    }

    #[test]
    fn a_pilha_aplica_em_ordem() {
        let m = BMesh::cube(2.0);
        let r = apply_stack(&m, &[Modifier::Subsurf { levels: 1 }, Modifier::Mirror { axis: 0, merge: 0.001 }]);
        assert_eq!(r.faces.len(), 48);
    }

    #[test]
    fn booleano_sem_alvo_ou_em_pilha_antiga_e_pass_through() {
        let m = BMesh::cube(2.0);
        let md = Modifier::Boolean { op: BooleanOp::Subtract, with: 42 };
        let r = md.apply(&m);
        assert_eq!(r.faces.len(), m.faces.len());
        assert!((r.signed_volume() - m.signed_volume()).abs() < 1e-5);
        assert_eq!(md.label(), "booleano");
        assert_eq!(md.icon(), "boolean");
        let stack = apply_stack(&m, &[md]);
        assert!((stack.signed_volume() - 8.0).abs() < 1e-4);
    }

    #[test]
    fn booleano_com_alvo_aplica_csg_e_serializa() {
        let a = BMesh::cube(2.0);
        let mut b = BMesh::cube(1.0);
        for v in &mut b.verts {
            v.co.x += 1.0;
        }
        let md = Modifier::Boolean { op: BooleanOp::Subtract, with: 7 };
        let r = md.apply_with_target(&a, &b);
        assert!((r.signed_volume() - 7.5).abs() < 0.05, "volume: {}", r.signed_volume());

        let json = serde_json::to_string(&md).unwrap();
        assert!(json.contains("Boolean") && json.contains("Subtract"), "{json}");
        let back: Modifier = serde_json::from_str(&json).unwrap();
        match back {
            Modifier::Boolean { op, with } => {
                assert_eq!(op, BooleanOp::Subtract);
                assert_eq!(with, 7);
            }
            other => panic!("esperava Boolean, veio {other:?}"),
        }
        for op in BooleanOp::ALL {
            let j = serde_json::to_string(&op).unwrap();
            let back: BooleanOp = serde_json::from_str(&j).unwrap();
            assert_eq!(op, back);
            assert!(!op.label().is_empty());
            assert!(!op.icon().is_empty());
        }
    }
}
