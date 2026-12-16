//! UV coordinates on the edit mesh.
//!
//! A UV layer is one `[u, v]` per vertex, stored beside `verts` in
//! [`BMesh::uvs`]. Faces share their corners' UVs (there are no seams yet);
//! that is enough for the three projections and the 2D editor in the `uv`
//! workspace, and it keeps every topology operator untouched: `compact`
//! carries the layer along and new vertices come in at `(0, 0)`.
//!
//! - **planar** — projects along one axis onto the plane of the other two;
//! - **box**    — picks the dominant axis of each vertex normal, like a cube
//!   map collapsed to one UV per vertex;
//! - **sphere** — longitude around +z and latitude from the south pole up.
//!
//! The results are normalised into the 0..1 square so the editor always sees
//! the whole island.

use super::bmesh::BMesh;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UvProjection {
    PlanarX,
    PlanarY,
    PlanarZ,
    Box,
    Sphere,
}

impl UvProjection {
    pub const ALL: [UvProjection; 5] = [
        UvProjection::PlanarX,
        UvProjection::PlanarY,
        UvProjection::PlanarZ,
        UvProjection::Box,
        UvProjection::Sphere,
    ];

    pub fn label(self) -> &'static str {
        match self {
            UvProjection::PlanarX => "planar x",
            UvProjection::PlanarY => "planar y",
            UvProjection::PlanarZ => "planar z",
            UvProjection::Box => "caixa",
            UvProjection::Sphere => "esfera",
        }
    }
}

fn unit(v: f32, lo: f32, hi: f32) -> f32 {
    let span = hi - lo;
    if span.abs() < 1e-6 {
        0.5
    } else {
        ((v - lo) / span).clamp(0.0, 1.0)
    }
}

impl BMesh {
    pub fn has_uvs(&self) -> bool {
        !self.uvs.is_empty()
    }

    /// Makes sure the UV layer exists and matches the vertex count. Existing
    /// UVs are kept; missing ones become `(0, 0)`.
    pub fn ensure_uvs(&mut self) {
        self.uvs.resize(self.verts.len(), [0.0, 0.0]);
    }

    /// The UV of vertex `i`; `(0, 0)` when the vertex is out of range or the
    /// mesh has no UV layer.
    pub fn uv(&self, i: usize) -> [f32; 2] {
        self.uvs.get(i).copied().unwrap_or([0.0, 0.0])
    }

    /// Writes one vertex's UV, creating the layer when needed.
    pub fn set_uv(&mut self, i: usize, uv: [f32; 2]) -> bool {
        if i >= self.verts.len() {
            return false;
        }
        self.ensure_uvs();
        self.uvs[i] = [uv[0].clamp(-2.0, 3.0), uv[1].clamp(-2.0, 3.0)];
        true
    }

    /// Bounding box of the UV layer, or `None` when there is none.
    pub fn uv_bounds(&self) -> Option<([f32; 2], [f32; 2])> {
        if self.uvs.is_empty() {
            return None;
        }
        let mut lo = self.uvs[0];
        let mut hi = self.uvs[0];
        for uv in &self.uvs {
            lo = [lo[0].min(uv[0]), lo[1].min(uv[1])];
            hi = [hi[0].max(uv[0]), hi[1].max(uv[1])];
        }
        Some((lo, hi))
    }

    /// Planar projection onto the plane perpendicular to `axis` (0 = x,
    /// 1 = y, 2 = z), normalised to the mesh bounds. Returns the vertex count.
    pub fn uv_project_planar(&mut self, axis: usize) -> usize {
        let n = self.verts.len();
        if n == 0 {
            return 0;
        }
        self.ensure_uvs();
        let (lo, hi) = self.bounds();
        for (i, v) in self.verts.iter().enumerate() {
            let p = v.co;
            let (u, w) = match axis {
                0 => (p.y, p.z),
                1 => (p.x, p.z),
                _ => (p.x, p.y),
            };
            let (ulo, uhi, vlo, vhi) = match axis {
                0 => (lo.y, hi.y, lo.z, hi.z),
                1 => (lo.x, hi.x, lo.z, hi.z),
                _ => (lo.x, hi.x, lo.y, hi.y),
            };
            self.uvs[i] = [unit(u, ulo, uhi), unit(w, vlo, vhi)];
        }
        n
    }

    /// Box-like projection: each vertex is assigned to the axis its normal
    /// points at most, then projected onto the other two normalised axes.
    pub fn uv_project_box(&mut self) -> usize {
        let n = self.verts.len();
        if n == 0 {
            return 0;
        }
        self.ensure_uvs();
        let normals = self.vert_normals();
        let (lo, hi) = self.bounds();
        for (i, v) in self.verts.iter().enumerate() {
            let nrm = normals[i];
            let (ax, ay, az) = (nrm.x.abs(), nrm.y.abs(), nrm.z.abs());
            let p = v.co;
            self.uvs[i] = if ax >= ay && ax >= az {
                [unit(p.y, lo.y, hi.y), unit(p.z, lo.z, hi.z)]
            } else if ay >= az {
                [unit(p.x, lo.x, hi.x), unit(p.z, lo.z, hi.z)]
            } else {
                [unit(p.x, lo.x, hi.x), unit(p.y, lo.y, hi.y)]
            };
        }
        n
    }

    /// Spherical projection around +z: `u` is the longitude (0..1 around) and
    /// `v` the latitude from the south pole (0) to the north pole (1).
    pub fn uv_project_sphere(&mut self) -> usize {
        let n = self.verts.len();
        if n == 0 {
            return 0;
        }
        self.ensure_uvs();
        let c = self.center();
        let radius = self.radius().max(1e-6);
        for (i, v) in self.verts.iter().enumerate() {
            let d = v.co - c;
            let u = d.y.atan2(d.x) / std::f32::consts::TAU + 0.5;
            let vv = 0.5 + (d.z / radius).clamp(-1.0, 1.0).asin() / std::f32::consts::PI;
            self.uvs[i] = [u.clamp(0.0, 1.0), vv.clamp(0.0, 1.0)];
        }
        n
    }

    pub fn uv_project(&mut self, projection: UvProjection) -> usize {
        match projection {
            UvProjection::PlanarX => self.uv_project_planar(0),
            UvProjection::PlanarY => self.uv_project_planar(1),
            UvProjection::PlanarZ => self.uv_project_planar(2),
            UvProjection::Box => self.uv_project_box(),
            UvProjection::Sphere => self.uv_project_sphere(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn projecao_planar_z_mapeia_o_plano_para_o_quadrado_unitario() {
        let mut m = BMesh::plane(2.0);
        assert!(!m.has_uvs());
        assert_eq!(m.uv_project(UvProjection::PlanarZ), 4);
        assert!(m.has_uvs());
        assert_eq!(m.uvs.len(), m.verts.len());
        // plane vertex order: (-h,-h) (h,-h) (h,h) (-h,h)
        assert!(
            approx(m.uv(0)[0], 0.0) && approx(m.uv(0)[1], 0.0),
            "{:?}",
            m.uv(0)
        );
        assert!(
            approx(m.uv(2)[0], 1.0) && approx(m.uv(2)[1], 1.0),
            "{:?}",
            m.uv(2)
        );
        let (lo, hi) = m.uv_bounds().unwrap();
        assert!(
            approx(lo[0], 0.0) && approx(lo[1], 0.0) && approx(hi[0], 1.0) && approx(hi[1], 1.0)
        );
    }

    #[test]
    fn projecoes_planar_x_e_y_do_cubo_sao_distintas_e_unitarias() {
        let mut mx = BMesh::cube(2.0);
        mx.uv_project(UvProjection::PlanarX);
        let mut my = BMesh::cube(2.0);
        my.uv_project(UvProjection::PlanarY);
        let mut mz = BMesh::cube(2.0);
        mz.uv_project(UvProjection::PlanarZ);
        for m in [&mx, &my, &mz] {
            assert_eq!(m.uvs.len(), 8);
            let (lo, hi) = m.uv_bounds().unwrap();
            assert!(lo[0] >= 0.0 && lo[1] >= 0.0 && hi[0] <= 1.0 && hi[1] <= 1.0);
            assert!(approx(hi[0] - lo[0], 1.0) && approx(hi[1] - lo[1], 1.0));
        }
        // the same cube vertex has different UVs depending on the axis:
        // vertex 1 is (+x, -y, -z) and vertex 4 is (-x, -y, +z)
        assert_ne!(mx.uv(1), my.uv(1));
        assert_ne!(my.uv(4), mz.uv(4));
        // planar z: z is ignored, so vertices with the same (x, y) share a UV
        let same_xy = (0..8)
            .find(|&i| {
                approx(mz.verts[i].co.x, mz.verts[0].co.x)
                    && approx(mz.verts[i].co.y, mz.verts[0].co.y)
                    && approx(mz.verts[i].co.z, -mz.verts[0].co.z)
            })
            .unwrap();
        assert_eq!(mz.uv(0), mz.uv(same_xy));
    }

    #[test]
    fn projecao_caixa_do_cubo_usa_o_eixo_dominante_e_fica_em_0_1() {
        let mut m = BMesh::cube(2.0);
        m.uv_project(UvProjection::Box);
        assert_eq!(m.uvs.len(), 8);
        for uv in &m.uvs {
            assert!(
                uv[0] >= 0.0 && uv[0] <= 1.0 && uv[1] >= 0.0 && uv[1] <= 1.0,
                "{uv:?}"
            );
        }
        // normals of the cube diagonal point equally at x, y, z; the tie
        // picks x, so the UV follows (y, z) like planar x.
        let mut px = BMesh::cube(2.0);
        px.uv_project(UvProjection::PlanarX);
        assert_eq!(m.uvs, px.uvs);
    }

    #[test]
    fn projecao_esferica_poe_o_polo_norte_no_topo_e_espalha_a_longitude() {
        let mut m = BMesh::uv_sphere(16, 8, 1.0);
        m.uv_project(UvProjection::Sphere);
        assert_eq!(m.uvs.len(), m.verts.len());
        for uv in &m.uvs {
            assert!(
                uv[0] >= 0.0 && uv[0] <= 1.0 && uv[1] >= 0.0 && uv[1] <= 1.0,
                "{uv:?}"
            );
        }
        // vertex 0 is the north pole
        assert!(approx(m.uv(0)[1], 1.0), "{:?}", m.uv(0));
        // the last vertex is the south pole
        let last = m.verts.len() - 1;
        assert!(approx(m.uv(last)[1], 0.0), "{:?}", m.uv(last));
        // equator vertices cover most of the longitude range
        let (lo, hi) = m.uv_bounds().unwrap();
        assert!(hi[0] - lo[0] > 0.9, "{lo:?} {hi:?}");
    }

    #[test]
    fn compactar_preserva_o_uv_dos_vertices_que_ficam() {
        let mut m = BMesh::grid(2, 2, 2.0);
        m.uv_project(UvProjection::PlanarZ);
        // delete the first face; its exclusive corner goes away, the others stay
        m.faces[0].sel = true;
        m.delete_selected(super::super::bmesh::Element::Face);
        assert_eq!(m.uvs.len(), m.verts.len());
        for (i, v) in m.verts.iter().enumerate() {
            let expect = [(v.co.x + 1.0) * 0.5, (v.co.y + 1.0) * 0.5];
            assert!(
                approx(m.uv(i)[0], expect[0]) && approx(m.uv(i)[1], expect[1]),
                "v{i}: {:?} != {expect:?}",
                m.uv(i)
            );
        }
    }

    #[test]
    fn operadores_que_criam_vertices_mantem_a_camada_de_uv_do_tamanho_certo() {
        let mut m = BMesh::plane(2.0);
        m.uv_project(UvProjection::PlanarZ);
        m.faces[0].sel = true;
        m.extrude_region(0.5);
        assert_eq!(m.uvs.len(), m.verts.len());
        m.faces[0].sel = true;
        m.subdivide_selected_faces();
        assert_eq!(m.uvs.len(), m.verts.len());
        // the new vertices were zero-filled and the old corners kept their UV
        assert!(m.uvs.iter().all(|uv| uv[0] >= 0.0 && uv[0] <= 1.5));
        let mut c = BMesh::cube(2.0);
        c.uv_project(UvProjection::Box);
        c.faces[1].sel = true;
        c.inset_selected_faces(0.3, 0.2);
        assert_eq!(c.uvs.len(), c.verts.len());
    }

    #[test]
    fn sem_camada_uv_a_leitura_devolve_zero_e_nao_inventa_dados() {
        let m = BMesh::cube(2.0);
        assert!(!m.has_uvs());
        assert_eq!(m.uv(0), [0.0, 0.0]);
        assert!(m.uv_bounds().is_none());
    }
}
