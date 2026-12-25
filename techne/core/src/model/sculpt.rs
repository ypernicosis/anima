//! Basic sculpting: a small set of vertex brushes with a radius and strength.
//!
//! The brushes work on the base [`BMesh`] directly (like Blender's sculpt
//! mode, which edits the mesh cage instead of a modifier stack). Every brush
//! uses the same radial falloff — `(1 - (d / radius)^2)^2` — so a dab fades
//! smoothly to zero at the rim and never leaves a step:
//!
//! - **inflate** pushes the vertices along their own normals;
//! - **smooth** relaxes each vertex toward the average of its edge neighbours;
//! - **grab** pulls the vertices with the pointer drag;
//! - **draw** displaces the region along the average normal of the dab;
//! - **flatten** pulls the vertices toward the dab's weighted mean plane;
//! - **pinch** slides the vertices tangentially toward (or away from) the centre.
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
    Draw,
    Flatten,
    Pinch,
}

impl SculptBrush {
    pub const ALL: [SculptBrush; 6] = [
        SculptBrush::Inflate,
        SculptBrush::Smooth,
        SculptBrush::Grab,
        SculptBrush::Draw,
        SculptBrush::Flatten,
        SculptBrush::Pinch,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SculptBrush::Inflate => "inflar",
            SculptBrush::Smooth => "suavizar",
            SculptBrush::Grab => "puxar",
            SculptBrush::Draw => "desenhar",
            SculptBrush::Flatten => "achatar",
            SculptBrush::Pinch => "pinçar",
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

/// Falloff-weighted average normal of the vertices inside the dab, normalised.
/// Falls back to +Z when the normals cancel out.
fn region_average_normal(bm: &BMesh, normals: &[V3], center: V3, radius: f32) -> V3 {
    let mut acc = V3::default();
    for (i, v) in bm.verts.iter().enumerate() {
        let w = falloff((v.co - center).len(), radius);
        if w > 0.0 {
            if let Some(n) = normals.get(i) {
                acc += *n * w;
            }
        }
    }
    if acc.len() > 1e-12 {
        acc.norm()
    } else {
        v3(0.0, 0.0, 1.0)
    }
}

/// Applies one brush dab centred at `center` (local mesh coordinates).
/// `drag` is the local displacement for [`SculptBrush::Grab`] and ignored by
/// the other brushes. Returns the number of vertices actually moved.
pub fn apply_brush(
    bm: &mut BMesh,
    brush: SculptBrush,
    center: V3,
    radius: f32,
    strength: f32,
    drag: V3,
) -> usize {
    if bm.verts.is_empty() || radius <= 1e-6 || !strength.is_finite() {
        return 0;
    }
    if brush == SculptBrush::Pinch {
        if strength == 0.0 {
            return 0;
        }
    } else if strength <= 0.0 {
        return 0;
    }
    match brush {
        SculptBrush::Inflate => {
            let strength = strength.clamp(0.0, 1.0);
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
            let strength = strength.clamp(0.0, 1.0);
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
            let strength = strength.clamp(0.0, 1.0);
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
        SculptBrush::Draw => {
            let strength = strength.clamp(0.0, 1.0);
            let normals = bm.vert_normals();
            let normal = region_average_normal(bm, &normals, center, radius);
            let mut moved = 0;
            for v in bm.verts.iter_mut() {
                let w = falloff((v.co - center).len(), radius);
                if w <= 0.0 {
                    continue;
                }
                v.co += normal * (radius * strength * 0.25 * w);
                moved += 1;
            }
            moved
        }
        SculptBrush::Flatten => {
            let strength = strength.clamp(0.0, 1.0);
            let normals = bm.vert_normals();
            let normal = region_average_normal(bm, &normals, center, radius);
            let mut sum = V3::default();
            let mut wsum = 0.0f32;
            for v in &bm.verts {
                let w = falloff((v.co - center).len(), radius);
                if w <= 0.0 {
                    continue;
                }
                sum += v.co * w;
                wsum += w;
            }
            if wsum <= 0.0 {
                return 0;
            }
            let plane = sum * (1.0 / wsum);
            let mut moved = 0;
            for v in bm.verts.iter_mut() {
                let w = falloff((v.co - center).len(), radius);
                if w <= 0.0 {
                    continue;
                }
                let dist = (v.co - plane).dot(normal);
                let t = (strength * w).clamp(0.0, 1.0);
                v.co += normal * (-dist * t);
                moved += 1;
            }
            moved
        }
        SculptBrush::Pinch => {
            let strength = strength.clamp(-1.0, 1.0);
            let normals = bm.vert_normals();
            let normal = region_average_normal(bm, &normals, center, radius);
            let mut moved = 0;
            for v in bm.verts.iter_mut() {
                let w = falloff((v.co - center).len(), radius);
                if w <= 0.0 {
                    continue;
                }
                let to_center = center - v.co;
                // Remove the normal component so the pinch stays tangential.
                let tangent = to_center - normal * to_center.dot(normal);
                v.co += tangent * (strength * w * 0.5);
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
            .find(|(i, _)| (before[*i] - center).len() > 0.5 && (before[*i] - center).len() < 0.9)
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

    #[test]
    fn todos_os_pinceis_tem_rotulos_e_estao_em_all() {
        assert_eq!(SculptBrush::ALL.len(), 6);
        for brush in SculptBrush::ALL {
            assert!(!brush.label().is_empty());
        }
        assert_eq!(SculptBrush::Draw.label(), "desenhar");
        assert_eq!(SculptBrush::Flatten.label(), "achatar");
        assert_eq!(SculptBrush::Pinch.label(), "pinçar");
        assert!(SculptBrush::ALL.contains(&SculptBrush::Draw));
        assert!(SculptBrush::ALL.contains(&SculptBrush::Flatten));
        assert!(SculptBrush::ALL.contains(&SculptBrush::Pinch));
    }

    #[test]
    fn desenhar_move_a_regiao_na_normal_media() {
        let mut bm = BMesh::uv_sphere(16, 8, 1.0);
        let center = v3(1.0, 0.0, 0.0);
        let radius = 0.6;
        let strength = 0.8;
        let before: Vec<V3> = bm.verts.iter().map(|v| v.co).collect();
        let before_normals = bm.vert_normals();
        let n = apply_brush(
            &mut bm,
            SculptBrush::Draw,
            center,
            radius,
            strength,
            V3::default(),
        );
        assert!(n > 0, "o dab deveria acertar a esfera");
        let mut dir: Option<V3> = None;
        let mut moved_inside = 0;
        for (i, v) in bm.verts.iter().enumerate() {
            let w = falloff((before[i] - center).len(), radius);
            if w > 0.0 {
                let disp = v.co - before[i];
                assert!(disp.len() > 0.0, "vértice {i} dentro do raio não se moveu");
                let d = disp.norm();
                if let Some(first) = dir {
                    assert!(
                        first.dot(d) > 1.0 - 1e-4,
                        "todos os vértices deveriam seguir a direção média: {first:?} vs {d:?}"
                    );
                } else {
                    dir = Some(d);
                }
                let expected = radius * strength * 0.25 * w;
                assert!(
                    (disp.len() - expected).abs() < 1e-4,
                    "deslocamento {:.4} difere do esperado {expected:.4}",
                    disp.len()
                );
                moved_inside += 1;
            } else {
                assert_eq!(v.co, before[i], "vértice {i} fora do raio não deve mover");
            }
        }
        assert!(moved_inside > 0);
        let dir = dir.unwrap();
        assert!(
            dir.dot(center) > 0.5,
            "draw deve empurrar para fora da superfície: {dir:?}"
        );
        // Distinto de Inflate: ao menos um vértice não segue a própria normal.
        let differs = bm.verts.iter().enumerate().any(|(i, _)| {
            falloff((before[i] - center).len(), radius) > 0.0
                && 1.0 - before_normals[i].dot(dir) > 1e-4
        });
        assert!(differs, "draw deve usar a normal média, não a normal individual");
    }

    #[test]
    fn achatar_aproxima_a_regiao_do_plano_medio() {
        let mut bm = BMesh::grid(4, 4, 2.0);
        for v in bm.verts.iter_mut() {
            let r2 = v.co.x * v.co.x + v.co.y * v.co.y;
            v.co.z = 0.8 * (1.0 - r2).max(0.0);
        }
        bm.rebuild_edges();
        let center = V3::default();
        let radius = 1.2;
        let strength = 1.0;
        let before: Vec<V3> = bm.verts.iter().map(|v| v.co).collect();
        let normals = bm.vert_normals();
        let mut nacc = V3::default();
        let mut psum = V3::default();
        let mut wsum = 0.0f32;
        for (i, co) in before.iter().enumerate() {
            let w = falloff((*co - center).len(), radius);
            if w > 0.0 {
                nacc += normals[i] * w;
                psum += *co * w;
                wsum += w;
            }
        }
        let normal = nacc.norm();
        let plane = psum * (1.0 / wsum);
        let n = apply_settings(
            &mut bm,
            &SculptSettings {
                brush: SculptBrush::Flatten,
                radius,
                strength,
            },
            center,
            V3::default(),
        );
        assert!(n > 0, "o dab deveria acertar a grade");
        let mut before_sum = 0.0f32;
        let mut after_sum = 0.0f32;
        let mut moved = 0;
        for (i, v) in bm.verts.iter().enumerate() {
            let w = falloff((before[i] - center).len(), radius);
            if w <= 0.0 {
                assert_eq!(v.co, before[i], "vértice {i} fora do raio não deve mover");
                continue;
            }
            let d0 = (before[i] - plane).dot(normal).abs();
            let d1 = (v.co - plane).dot(normal).abs();
            assert!(
                d1 <= d0 + 1e-5,
                "vértice {i} deveria se aproximar do plano: {d0} -> {d1}"
            );
            if (v.co - before[i]).len() > 1e-5 {
                let disp = v.co - before[i];
                assert!(
                    disp.cross(normal).len() < 1e-4,
                    "flatten deve mover ao longo da normal: {disp:?}"
                );
                moved += 1;
            }
            before_sum += d0;
            after_sum += d1;
        }
        assert!(moved > 0, "achatar deveria mover vértices");
        assert!(
            after_sum < before_sum * 0.95,
            "a distância total ao plano deveria cair: {before_sum} -> {after_sum}"
        );
    }

    #[test]
    fn pinchar_puxa_tangencialmente_para_o_centro_com_forca_negativa_oposta() {
        for (strength, inward) in [(0.8f32, true), (-0.5f32, false)] {
            let mut bm = BMesh::grid(4, 4, 2.0);
            let center = V3::default();
            let radius = 0.9;
            let before: Vec<V3> = bm.verts.iter().map(|v| v.co).collect();
            let n = apply_brush(
                &mut bm,
                SculptBrush::Pinch,
                center,
                radius,
                strength,
                V3::default(),
            );
            assert!(n > 0, "strength {strength}");
            let mut changed = 0;
            for (i, v) in bm.verts.iter().enumerate() {
                let w = falloff((before[i] - center).len(), radius);
                if w <= 0.0 {
                    assert_eq!(v.co, before[i], "vértice {i} fora do raio não deve mover");
                    continue;
                }
                assert!(
                    (v.co.z - before[i].z).abs() < 1e-5,
                    "pinch não deve mudar a altura: {} -> {}",
                    before[i].z,
                    v.co.z
                );
                let r0 = (before[i] - center).len();
                let r1 = (v.co - center).len();
                if r0 > 1e-5 {
                    if inward {
                        assert!(
                            r1 < r0,
                            "vértice {i} deveria se aproximar do centro: {r0} -> {r1}"
                        );
                    } else {
                        assert!(
                            r1 > r0,
                            "vértice {i} deveria se afastar com força negativa: {r0} -> {r1}"
                        );
                    }
                    changed += 1;
                }
            }
            assert!(changed > 0);
        }
    }
}
