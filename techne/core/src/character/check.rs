//! What a low-poly character has to pass before it is worth texturing:
//! all-quad topology, a watertight surface, exact bilateral symmetry, a poly
//! budget, and proportions that match the reference sheet.

use crate::model::bmesh::BMesh;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MeshReport {
    pub verts: usize,
    pub edges: usize,
    pub faces: usize,
    pub quads: usize,
    pub tris: usize,
    pub ngons: usize,
    pub tris_equivalent: usize,
    pub quad_ratio: f32,
    pub boundary_edges: usize,
    pub non_manifold_edges: usize,
    pub normal_issues: usize,
    pub volume: f32,
    pub loose_verts: usize,
    pub watertight: bool,
    pub symmetry_error: f32,
    pub symmetry_pairs: usize,
    pub width: f32,
    pub height: f32,
    pub depth: f32,
    pub width_height: f32,
    pub depth_height: f32,
    /// A short, human verdict for the panel.
    pub verdict: String,
}

impl MeshReport {
    pub fn passes(&self, budget: usize) -> bool {
        self.quad_ratio >= 0.90
            && self.non_manifold_edges == 0
            && self.boundary_edges == 0
            && self.normal_issues == 0
            && self.loose_verts == 0
            && self.symmetry_error <= 1e-3
            && self.tris_equivalent <= budget
    }

    /// The same gate without the watertight requirement, for a hair shell or
    /// a card assembly, which is open by design.
    pub fn passes_open(&self, budget: usize) -> bool {
        self.quad_ratio >= 0.90
            && self.non_manifold_edges == 0
            && self.normal_issues == 0
            && self.loose_verts == 0
            && self.tris_equivalent <= budget
    }

    pub fn to_markdown(&self) -> String {
        let mut s = String::new();
        s.push_str("# malha\n\n");
        s.push_str(&format!(
            "- vértices: {}\n- arestas: {}\n- faces: {}\n",
            self.verts, self.edges, self.faces
        ));
        s.push_str(&format!(
            "- quads: {} ({:.1}%)\n- tris: {}\n- ngons: {}\n- tris equivalentes: {}\n",
            self.quads,
            self.quad_ratio * 100.0,
            self.tris,
            self.ngons,
            self.tris_equivalent
        ));
        s.push_str(&format!(
            "- bordas abertas: {}\n- arestas não-manifold: {}\n- normais inconsistentes: {}\n- volume assinado: {:.5}\n- vértices soltos: {}\n",
            self.boundary_edges, self.non_manifold_edges, self.normal_issues, self.volume, self.loose_verts
        ));
        s.push_str(&format!("- erro de simetria: {:.5}\n", self.symmetry_error));
        s.push_str(&format!(
            "- caixa: {:.3} × {:.3} × {:.3} (L × A × P)\n",
            self.width, self.height, self.depth
        ));
        s.push_str(&format!(
            "- proporção largura/altura: {:.3}\n",
            self.width_height
        ));
        s.push_str(&format!("\n**{}**\n", self.verdict));
        s
    }
}

/// Nearest mirrored vertex distance. Vertices on the centre line must be on
/// X=0; every other vertex must have a twin at -X with the same Y and Z.
pub fn symmetry_error(m: &BMesh) -> (f32, usize) {
    let mut buckets: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, v) in m.verts.iter().enumerate() {
        let key = (
            (v.co.y * 5000.0).round() as i64,
            (v.co.z * 5000.0).round() as i64,
        );
        buckets.entry(key).or_default().push(i);
    }
    let mut worst = 0.0f32;
    let mut pairs = 0;
    for v in &m.verts {
        if v.co.x.abs() < 1e-5 {
            worst = worst.max(v.co.x.abs());
            continue;
        }
        if v.co.x < 0.0 {
            continue;
        }
        let key = (
            (v.co.y * 5000.0).round() as i64,
            (v.co.z * 5000.0).round() as i64,
        );
        let mut best = f32::MAX;
        for dy in -1..=1 {
            for dz in -1..=1 {
                if let Some(cands) = buckets.get(&(key.0 + dy, key.1 + dz)) {
                    for &j in cands {
                        let w = m.verts[j].co;
                        if w.x >= -1e-5 {
                            continue;
                        }
                        let d = ((w.x + v.co.x).powi(2)
                            + (w.y - v.co.y).powi(2)
                            + (w.z - v.co.z).powi(2))
                        .sqrt();
                        best = best.min(d);
                    }
                }
            }
        }
        if best < f32::MAX {
            pairs += 1;
            worst = worst.max(best);
        } else {
            worst = worst.max(1.0);
        }
    }
    (worst, pairs)
}

pub fn report(m: &BMesh) -> MeshReport {
    let quads = m.faces.iter().filter(|f| f.verts.len() == 4).count();
    let tris = m.faces.iter().filter(|f| f.verts.len() == 3).count();
    let ngons = m.faces.iter().filter(|f| f.verts.len() > 4).count();
    let tris_equivalent = tris + quads * 2 + ngons * 2;
    let mut edge_faces: HashMap<(u32, u32), usize> = HashMap::new();
    for f in &m.faces {
        let n = f.verts.len();
        for i in 0..n {
            let a = f.verts[i];
            let b = f.verts[(i + 1) % n];
            if a == b {
                continue;
            }
            let key = (a.min(b), a.max(b));
            *edge_faces.entry(key).or_default() += 1;
        }
    }
    let boundary = edge_faces.values().filter(|&&n| n == 1).count();
    let non_manifold = edge_faces.values().filter(|&&n| n > 2).count();
    let normal_issues = m.inconsistent_edges();
    let volume = m.signed_volume();
    let used: std::collections::HashSet<u32> = m
        .faces
        .iter()
        .flat_map(|f| f.verts.iter().copied())
        .collect();
    let loose = m
        .verts
        .iter()
        .enumerate()
        .filter(|(i, _)| !used.contains(&(*i as u32)))
        .count();
    let (sym, pairs) = symmetry_error(m);
    let (lo, hi) = m.bounds();
    let width = hi.x - lo.x;
    let height = hi.z - lo.z;
    let depth = hi.y - lo.y;
    let quad_ratio = if m.faces.is_empty() {
        0.0
    } else {
        quads as f32 / m.faces.len() as f32
    };
    let watertight = boundary == 0 && non_manifold == 0;
    let mut verdict = String::new();
    if watertight && quad_ratio >= 0.9 {
        verdict.push_str("malha fechada e quase toda em quads. ");
    } else {
        if !watertight {
            verdict.push_str("há buracos ou arestas não-manifold. ");
        }
        if quad_ratio < 0.9 {
            verdict.push_str("há triângulos/ngons demais para subdividir. ");
        }
    }
    if sym > 1e-3 {
        verdict.push_str("a simetria está torta. ");
    }
    if tris <= 0 {
        verdict.push_str("sem triângulos (ótimo). ");
    }
    MeshReport {
        verts: m.verts.len(),
        edges: m.edges.len(),
        faces: m.faces.len(),
        quads,
        tris,
        ngons,
        tris_equivalent,
        quad_ratio,
        boundary_edges: boundary,
        non_manifold_edges: non_manifold,
        normal_issues,
        volume,
        loose_verts: loose,
        watertight,
        symmetry_error: sym,
        symmetry_pairs: pairs,
        width,
        height,
        depth,
        width_height: width / height.max(1e-6),
        depth_height: depth / height.max(1e-6),
        verdict: verdict.trim().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::character::head::{head, HeadSpec};
    use motor::math::v3;

    #[test]
    fn the_generated_head_passes_the_gate() {
        let m = head(&HeadSpec::default());
        let r = report(&m);
        assert!(r.quad_ratio > 0.9, "{}", r.quad_ratio);
        assert_eq!(r.non_manifold_edges, 0);
        assert!(r.symmetry_error < 1e-3, "{}", r.symmetry_error);
        assert!(r.passes(8000), "{r:?}");
    }

    #[test]
    fn a_cube_is_watertight_and_a_plane_is_not() {
        let c = BMesh::cube(2.0);
        let r = report(&c);
        assert!(r.watertight);
        assert_eq!(r.quads, 6);
        let mut p = BMesh::from_parts(
            vec![
                v3(0.0, 0.0, 0.0),
                v3(1.0, 0.0, 0.0),
                v3(1.0, 1.0, 0.0),
                v3(0.0, 1.0, 0.0),
            ],
            vec![vec![0, 1, 2, 3]],
            None,
        );
        p.recalc_normals();
        let r = report(&p);
        assert_eq!(r.boundary_edges, 4);
        assert!(!r.watertight);
    }
}
