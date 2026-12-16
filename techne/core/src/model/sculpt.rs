//! Basic sculpting: a small set of vertex brushes with a radius and strength.
//!
//! The brushes work on the base [`BMesh`] directly (like Blender's sculpt
//! mode, which edits the mesh cage instead of a modifier stack). Every brush
//! uses the same radial falloff — `(1 - (d / radius)^2)^2` — so a dab fades
//! smoothly to zero at the rim and never leaves a step:
//!
//! - **inflate** pushes the vertices along their normals;
//! - **smooth** relaxes each vertex toward the average of its edge neighbours;
//! - **grab** pulls the vertices with the pointer drag.
//!
//! A brush returns how many vertices it touched so the UI can say something
//! useful when the dab misses the mesh.

use super::bmesh::BMesh;
use motor::math::{v3, V3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SculptBrush {
    Inflate,
    Smooth,
    Grab,
}

impl SculptBrush {
    pub const ALL: [SculptBrush; 3] =
        [SculptBrush::Inflate, SculptBrush::Smooth, SculptBrush::Grab];

    pub fn label(self) -> &'static str {
        match self {
            SculptBrush::Inflate => "inflar",
            SculptBrush::Smooth => "suavizar",
            SculptBrush::Grab => "puxar",
        }
    }
}

#[derive(Clone, Debug)]
pub struct SculptSettings {
    pub brush: SculptBrush,
    /// World-space radius of the dab.
    pub radius: f32,
    /// 0..1; how strongly the falloff is applied.
    pub strength: f32,
}

impl Default for SculptSettings {
    fn default() -> Self {
        SculptSettings {
            brush: SculptBrush::Inflate,
            radius: 0.6,
            strength: 0.5,
        }
    }
}

/// Radial weight of a vertex at distance `d` from the brush centre.
pub fn falloff(d: f32, radius: f32) -> f32 {
    if radius <= 1e-6 || d >= radius {
        return 0.0;
    }
    let t = 1.0 - (d / radius) * (d / radius);
    t * t
}

/// Vertex neighbours through the edge table.
pub fn adjacency(bm: &BMesh) -> Vec<Vec<u32>> {
    let mut adj: Vec<Vec<u32>> = vec![Vec::new(); bm.verts.len()];
    for e in &bm.edges {
        let (a, b) = (e.a as usize, e.b as usize);
        if a < adj.len() && b < adj.len() {
            adj[a].push(e.b);
            adj[b].push(e.a);
        }
    }
    adj
}

/// Applies one brush dab centred at `center` (local mesh coordinates).
/// `drag` is the local displacement for [`SculptBrush::Grab`] and ignored by
/// the other two. Returns the number of vertices actually moved.
pub fn apply_brush(
    bm: &mut BMesh,
    brush: SculptBrush,
    center: V3,
    radius: f32,
    strength: f32,
    drag: V3,
) -> usize {
    if bm.verts.is_empty() || radius <= 1e-6 || strength <= 0.0 {
        return 0;
    }
    let strength = strength.clamp(0.0, 1.0);
    match brush {
        SculptBrush::Inflate => {
            let normals = bm.vert_normals();
            let mut moved = 0;
            for (i, v) in bm.verts.iter_mut().enumerate() {
                let w = falloff((v.co - center).len(), radius);
                if w <= 0.0 {
                    continue;
                }
                v.co += normals[i] * (radius * strength * 0.25 * w);
                moved += 1;
            }
            moved
        }
        SculptBrush::Smooth => {
            let adj = adjacency(bm);
            let old: Vec<V3> = bm.verts.iter().map(|v| v.co).collect();
            let mut moved = 0;
            for (i, v) in bm.verts.iter_mut().enumerate() {
                let w = falloff((old[i] - center).len(), radius);
                if w <= 0.0 || adj[i].is_empty() {
                    continue;
                }
                let mut avg = V3::default();
                for &nb in &adj[i] {
                    avg += old[nb as usize];
                }
                avg = avg * (1.0 / adj[i].len() as f32);
                v.co = old[i].lerp(avg, (strength * w).clamp(0.0, 1.0));
                moved += 1;
            }
            moved
        }
        SculptBrush::Grab => {
            let mut moved = 0;
            if drag.len() < 1e-9 {
                return 0;
            }
            for v in bm.verts.iter_mut() {
                let w = falloff((v.co - center).len(), radius);
                if w <= 0.0 {
                    continue;
                }
                v.co += drag * (strength * w);
                moved += 1;
            }
            moved
        }
    }
}

/// Applies the settings' brush in one call (the UI's favourite entry point).
pub fn apply_settings(bm: &mut BMesh, settings: &SculptSettings, center: V3, drag: V3) -> usize {
    apply_brush(
        bm,
        settings.brush,
        center,
        settings.radius,
        settings.strength,
        drag,
    )
}

/// The average distance of each vertex from its edge-neighbour average; a
/// roughness score the smooth brush is expected to lower.
pub fn roughness(bm: &BMesh) -> f32 {
    let adj = adjacency(bm);
    let mut total = 0.0;
    let mut count = 0;
    for (i, v) in bm.verts.iter().enumerate() {
        if adj[i].is_empty() {
            continue;
        }
        let mut avg = V3::default();
        for &nb in &adj[i] {
            avg += bm.verts[nb as usize].co;
        }
        avg = avg * (1.0 / adj[i].len() as f32);
        total += (v.co - avg).len();
        count += 1;
    }
    if count == 0 {
        0.0
    } else {
        total / count as f32
    }
}

/// A deterministic bumpy sphere used by the tests and as a sculpt starter
/// preset in the workspace.
pub fn bumpy_sphere(segments: usize, rings: usize, radius: f32, bump: f32) -> BMesh {
    let mut bm = BMesh::uv_sphere(segments, rings, radius);
    for (i, v) in bm.verts.iter_mut().enumerate() {
        if i % 3 == 0 {
            v.co += v3(0.0, 0.0, bump * if i % 2 == 0 { 1.0 } else { -1.0 });
        }
    }
    bm
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inflar_empurra_so_os_vertices_dentro_do_raio_e_para_fora() {
        let mut bm = BMesh::uv_sphere(16, 8, 1.0);
        let center = v3(1.0, 0.0, 0.0);
        let before: Vec<V3> = bm.verts.iter().map(|v| v.co).collect();
        let n = apply_brush(
            &mut bm,
            SculptBrush::Inflate,
            center,
            0.5,
            0.8,
            V3::default(),
        );
        assert!(n > 0, "the dab should hit the sphere");
        let mut any_moved = false;
        for (i, v) in bm.verts.iter().enumerate() {
            let d = (before[i] - center).len();
            if d < 0.5 {
                let moved = (v.co - before[i]).len();
                assert!(moved > 0.0, "vertex {i} inside the radius did not move");
                // inflate moves along the normal: the distance from the centre grows
                assert!(
                    (v.co - V3::default()).len() > (before[i]).len() - 1e-5,
                    "vertex {i} should move outward"
                );
                assert!(
                    moved <= 0.5 * 0.8 * 0.25 + 1e-5,
                    "displacement stays bounded by radius*strength"
                );
                any_moved = true;
            } else {
                assert_eq!(
                    v.co, before[i],
                    "vertex {i} outside the radius must not move"
                );
            }
        }
        assert!(any_moved);
    }

    #[test]
    fn suavizar_reduz_a_rugosidade_e_aproxima_do_vizinho() {
        let mut bm = BMesh::plane(2.0);
        // subdivide once so the interior has a centre vertex to smooth
        bm.faces[0].sel = true;
        bm.subdivide_selected_faces();
        // push the centre vertex up into a spike
        let spike = bm
            .verts
            .iter()
            .position(|v| v.co.x.abs() < 1e-4 && v.co.y.abs() < 1e-4)
            .unwrap();
        bm.verts[spike].co.z = 0.6;
        bm.rebuild_edges();
        let before = roughness(&bm);
        let center = bm.verts[spike].co;
        let n = apply_brush(
            &mut bm,
            SculptBrush::Smooth,
            center,
            0.9,
            0.5,
            V3::default(),
        );
        assert!(n >= 1);
        let after = roughness(&bm);
        assert!(
            after < before,
            "smooth should lower roughness: {before} -> {after}"
        );
        assert!(
            bm.verts[spike].co.z < 0.6 && bm.verts[spike].co.z >= 0.0,
            "spike came down: {}",
            bm.verts[spike].co.z
        );
        assert!(
            bm.verts[spike].co.z > 0.05,
            "and did not collapse to the plane in one pass: {}",
            bm.verts[spike].co.z
        );
    }

    #[test]
    fn puxar_move_a_regiao_pelo_drag_com_decaimento() {
        let mut bm = BMesh::grid(4, 4, 2.0);
        let center = V3::default();
        let before: Vec<V3> = bm.verts.iter().map(|v| v.co).collect();
        let mid = bm
            .verts
            .iter()
            .position(|v| (v.co - center).len() < 1e-4)
            .unwrap();
        let drag = v3(0.0, 0.0, 0.8);
        let n = apply_brush(&mut bm, SculptBrush::Grab, center, 0.9, 1.0, drag);
        assert!(n > 0);
        // the vertex exactly under the brush moves by the full drag
        assert!(
            (bm.verts[mid].co.z - drag.z).abs() < 1e-4,
            "{:?}",
            bm.verts[mid].co
        );
        // a vertex near the rim moves less than the centre one
        let rim = bm
            .verts
            .iter()
            .enumerate()
            .find(|(i, v)| (before[*i] - center).len() > 0.5 && (before[*i] - center).len() < 0.9)
            .map(|(i, _)| i)
            .unwrap();
        assert!(bm.verts[rim].co.z > 0.0 && bm.verts[rim].co.z < drag.z);
        // outside the radius nothing changes
        let out = bm
            .verts
            .iter()
            .enumerate()
            .find(|(i, _)| (before[*i] - center).len() > 0.9);
        if let Some((i, v)) = out {
            assert_eq!(v.co, before[i]);
        }
    }

    #[test]
    fn forca_zero_ou_raio_zero_nao_mexe_em_nada() {
        let mut bm = BMesh::cube(2.0);
        let before = bm.clone();
        assert_eq!(
            apply_brush(
                &mut bm,
                SculptBrush::Inflate,
                V3::default(),
                0.0,
                1.0,
                V3::default()
            ),
            0
        );
        assert_eq!(
            apply_brush(
                &mut bm,
                SculptBrush::Inflate,
                V3::default(),
                1.0,
                0.0,
                V3::default()
            ),
            0
        );
        assert_eq!(
            apply_brush(
                &mut bm,
                SculptBrush::Grab,
                V3::default(),
                1.0,
                1.0,
                V3::default()
            ),
            0
        );
        for (a, b) in bm.verts.iter().zip(before.verts.iter()) {
            assert_eq!(a.co, b.co);
        }
    }

    #[test]
    fn bolinha_com_volume_antes_depois_do_pincel() {
        let mut bm = bumpy_sphere(16, 8, 1.0, 0.12);
        let before = roughness(&bm);
        let n = apply_settings(
            &mut bm,
            &SculptSettings {
                brush: SculptBrush::Smooth,
                radius: 5.0,
                strength: 0.5,
            },
            V3::default(),
            V3::default(),
        );
        assert!(n > 0);
        let after = roughness(&bm);
        assert!(after < before, "{before} -> {after}");
    }
}
