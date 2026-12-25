//! Procedural mesh kernel. `Builder` is the port of the kit's `MB` class (`lib/core.py`): every
//! call adds one part with its own random number `rnd` in 0..1 and a material slot by name;
//! `build()` bakes box-mapped UVs into a [`Mesh`] (metres; walls run v up, so brick courses and
//! run-off follow the wall).
//!
//! OWNER: artista GEOMETRIA. Full port: `add`, `boxm` (with the `_chamfer` bevel path), `boxx`,
//! `cbox`, `beam`, `ibeam`, `angle`, `cyl` (UV along the axis + ngon caps), `ring`, `tube`
//! (rounded corners, `_round`), `prism` (CCW fix), `quad`, `grid` (optional displacement closure),
//! `stamp_mb` (exact `MB.stamp` over builder blocks), `stamp` (legacy baked-mesh stamp), `ntris`,
//! `mesh`, `obj`, `build`, plus `Collection`/`Placed`/`InstanceSet` and free functions
//! `collection`, `collection_with`, `place`, `place_collection`, `instances` for the kit's
//! linked duplicates / geometry-nodes instancing expanded into shared-`Arc<Mesh>` objects.

pub use crate::math::Mat4;
use crate::math::*;
use std::collections::HashMap;
use std::sync::Arc;

/// One polygon of a finished mesh. `uv` has one `[u, v]` per corner (metres for box-mapped parts).
#[derive(Clone, Debug)]
pub struct Face {
    pub v: Vec<u32>,
    pub uv: Vec<[f32; 2]>,
    /// material slot index (into `Mesh::slots`)
    pub mat: u16,
    /// per-part random number 0..1 (shifts tone, picks blinds/lights, offsets bricks by whole tiles)
    pub rnd: f32,
    pub smooth: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub verts: Vec<V3>,
    pub faces: Vec<Face>,
    /// material names, indexed by `Face::mat`
    pub slots: Vec<String>,
}

impl Mesh {
    pub fn ntris(&self) -> usize {
        self.faces.iter().map(|f| f.v.len().saturating_sub(2)).sum()
    }
    pub fn bounds(&self) -> (V3, V3) {
        if self.verts.is_empty() {
            return ([0.0; 3], [0.0; 3]);
        }
        let mut lo = self.verts[0];
        let mut hi = lo;
        for v in &self.verts {
            for i in 0..3 {
                lo[i] = lo[i].min(v[i]);
                hi[i] = hi[i].max(v[i]);
            }
        }
        (lo, hi)
    }
}

/// A named piece returned by the built-in generators and importers.
#[derive(Clone, Debug)]
pub struct Part {
    pub name: String,
    pub mesh: Mesh,
    pub rnd: f32,
}

/// One placed copy of a mesh at a world matrix — the engine's expanded equivalent of a Blender
/// linked duplicate / geometry-nodes instance. It shares the [`Mesh`] through [`Arc`], so the
/// source's per-face `rnd`, materials, UVs and smooth flags are preserved per copy while the
/// matrix and object-level random (`obj_rnd`, deterministic 0..1) vary. Maps 1:1 to
/// [`crate::scene::Object`].
#[derive(Clone, Debug)]
pub struct Placed {
    pub name: String,
    pub mesh: Arc<Mesh>,
    pub matrix: Mat4,
    pub obj_rnd: f32,
}

impl Placed {
    /// Bake this placement into a standalone [`Part`] (matrix applied to a copy of the mesh, a
    /// mirroring matrix reverses winding and explicit UV corner order like the kit). Useful for
    /// the current `Vec<Part>` generator contract; [`crate::scene::Scene::add_collection`] keeps
    /// the `Arc<Mesh>` shared instead.
    pub fn to_part(&self) -> Part {
        let mut mesh = (*self.mesh).clone();
        let flip = det3(self.matrix) < 0.0;
        for v in &mut mesh.verts {
            *v = self.matrix.point(*v);
        }
        if flip {
            for f in &mut mesh.faces {
                f.v.reverse();
                if f.uv.len() == f.v.len() {
                    f.uv.reverse();
                }
            }
        }
        Part {
            name: self.name.clone(),
            mesh,
            rnd: self.obj_rnd,
        }
    }
}

/// Batch of copies with one source mesh per copy, port of `instances()` in `lib/core.py`
/// (`sources`, per-copy 4×4 `mats`, per-copy source index `which`; `which = None` picks sources
/// deterministically from the RNG seeded with `name`). Kept compact in the collection and
/// expanded by [`InstanceSet::expand`] / [`Collection::flatten`] into [`Placed`] objects.
#[derive(Clone, Debug)]
pub struct InstanceSet {
    pub name: String,
    pub sources: Vec<Arc<Mesh>>,
    pub mats: Vec<Mat4>,
    pub which: Vec<usize>,
}

impl InstanceSet {
    pub fn len(&self) -> usize {
        self.mats.len()
    }
    pub fn is_empty(&self) -> bool {
        self.mats.is_empty()
    }
    /// Expand every copy into one [`Placed`] sharing its source mesh.
    pub fn expand(&self) -> Vec<Placed> {
        let mut out = Vec::with_capacity(self.mats.len());
        for (i, &matrix) in self.mats.iter().enumerate() {
            let idx = self.which.get(i).copied().unwrap_or(0);
            let Some(mesh) = self.sources.get(idx) else {
                continue;
            };
            let name = format!("{}_{:04}", self.name, i);
            let obj_rnd = frac(Rng::from_str(&format!("{name}#{i}")).f32());
            out.push(Placed {
                name,
                mesh: mesh.clone(),
                matrix,
                obj_rnd,
            });
        }
        out
    }
}

/// Item stored in a [`Collection`]: one placed object or a compact instance batch.
#[derive(Clone, Debug)]
pub enum CollectionItem {
    Placed(Placed),
    Instances(Arc<InstanceSet>),
}

/// Port of a Blender collection as used by the kit (`collection(name, parent=None, hide=False)`):
/// a named group holding placed objects and instance batches in insertion order. `hide` marks
/// library collections (sources for instances) that never go directly to the scene. Use
/// [`Collection::flatten`] to get all expanded [`Placed`] objects (render/scene order preserved).
#[derive(Clone, Debug, Default)]
pub struct Collection {
    pub name: String,
    pub parent: Option<String>,
    pub hide: bool,
    pub items: Vec<CollectionItem>,
}

impl Collection {
    pub fn new(name: &str) -> Self {
        Collection {
            name: name.to_string(),
            parent: None,
            hide: false,
            items: Vec::new(),
        }
    }
    pub fn with_parent(name: &str, parent: Option<&str>, hide: bool) -> Self {
        Collection {
            name: name.to_string(),
            parent: parent.map(str::to_string),
            hide,
            items: Vec::new(),
        }
    }
    /// Hidden library collection (`hide=True` in the kit).
    pub fn hidden(name: &str) -> Self {
        Collection::with_parent(name, None, true)
    }
    pub fn add_placed(&mut self, p: Placed) {
        self.items.push(CollectionItem::Placed(p));
    }
    /// Flatten `Placed` items and `Instances` batches in insertion order.
    pub fn flatten(&self) -> Vec<Placed> {
        let mut out = Vec::new();
        for item in &self.items {
            match item {
                CollectionItem::Placed(p) => out.push(p.clone()),
                CollectionItem::Instances(set) => out.extend(set.expand()),
            }
        }
        out
    }
    /// Bake every flattened placement into a standalone [`Part`] (see [`Placed::to_part`]).
    pub fn to_parts(&self) -> Vec<Part> {
        self.flatten().into_iter().map(|p| p.to_part()).collect()
    }
}

/// `collection(name)` from `lib/core.py`.
pub fn collection(name: &str) -> Collection {
    Collection::new(name)
}

/// `collection(name, parent, hide)` from `lib/core.py`.
pub fn collection_with(name: &str, parent: Option<&str>, hide: bool) -> Collection {
    Collection::with_parent(name, parent, hide)
}

/// Port of `place(source, matrix, coll, name=None)`: link one copy of `source` into `coll`.
/// The source mesh is shared (like a Blender linked duplicate), preserving materials, UVs,
/// smooth flags and per-face `rnd`; the placed object gets a deterministic `obj_rnd`.
pub fn place(
    source: &Arc<Mesh>,
    matrix: Mat4,
    coll: &mut Collection,
    name: Option<&str>,
) -> Placed {
    let idx = coll.items.len();
    let nm = name
        .map(str::to_string)
        .unwrap_or_else(|| format!("mesh_{idx}"));
    let obj_rnd = frac(Rng::from_str(&format!("{nm}#{idx}")).f32());
    let p = Placed {
        name: nm,
        mesh: source.clone(),
        matrix,
        obj_rnd,
    };
    coll.items.push(CollectionItem::Placed(p.clone()));
    p
}

/// `place(collection, matrix, coll, name)` equivalent: instantiate every object of a source
/// collection (including its instance batches) transformed by `matrix` into `coll`. Returns the
/// newly placed copies.
pub fn place_collection(
    source: &Collection,
    matrix: Mat4,
    coll: &mut Collection,
    name: Option<&str>,
) -> Vec<Placed> {
    let flat = source.flatten();
    let mut inserted = Vec::with_capacity(flat.len());
    for (i, mut p) in flat.into_iter().enumerate() {
        p.matrix = matrix.mul(p.matrix);
        if let Some(prefix) = name {
            p.name = format!("{prefix}_{}", p.name);
        }
        let seed = format!("{}#{}#{}", name.unwrap_or(source.name.as_str()), i, p.name);
        p.obj_rnd = frac(Rng::from_str(&seed).f32());
        coll.items.push(CollectionItem::Placed(p.clone()));
        inserted.push(p);
    }
    inserted
}

/// Port of `instances(name, sources, mats, coll, which=None)` in `lib/core.py`: thousands of
/// copies of a small set of source meshes, each copy with its own 4×4 and source index.
/// `which = None` picks sources with `Rng::from_str(name).integers(0, sources.len())` per copy.
/// Stored compactly as an [`InstanceSet`] in `coll`; [`Collection::flatten`] expands it into
/// shared-mesh [`Placed`] objects ready for [`Scene::add_collection`](crate::scene::Scene::add_collection)
/// / rendering. Returns `None` when `mats` is empty (like Python).
pub fn instances(
    name: &str,
    sources: &[Arc<Mesh>],
    mats: &[Mat4],
    coll: &mut Collection,
    which: Option<&[usize]>,
) -> Option<Arc<InstanceSet>> {
    if mats.is_empty() {
        return None;
    }
    assert!(
        !sources.is_empty(),
        "instances: precisa de ao menos uma fonte"
    );
    let which_vec: Vec<usize> = match which {
        Some(w) => {
            assert_eq!(
                w.len(),
                mats.len(),
                "instances: which precisa de uma entrada por matriz"
            );
            for &i in w {
                assert!(
                    i < sources.len(),
                    "instances: índice de fonte {i} fora de {}",
                    sources.len()
                );
            }
            w.to_vec()
        }
        None => {
            let mut r = Rng::from_str(name);
            (0..mats.len())
                .map(|_| r.integers(0, sources.len()))
                .collect()
        }
    };
    let set = Arc::new(InstanceSet {
        name: name.to_string(),
        sources: sources.to_vec(),
        mats: mats.to_vec(),
        which: which_vec,
    });
    coll.items.push(CollectionItem::Instances(set.clone()));
    Some(set)
}

/// Per-face material / tone override (used by `stamp`, where the source mesh carries faces of
/// several materials and tones in the same block).
#[derive(Clone, Debug)]
pub struct FaceMeta {
    pub mat: String,
    pub rnd: f32,
    pub smooth: bool,
}

/// One block of the procedural builder (`MB.b` in `lib/core.py`): raw vertices, polygon vertex
/// indices, optional explicit per-corner UVs (`None` = box-mapped metres at bake time), material
/// name, per-part random number and smooth flag. `meta` carries mixed-material faces produced by
/// [`Builder::stamp`] from a finished [`Mesh`].
#[derive(Clone, Debug)]
pub struct Block {
    pub v: Vec<V3>,
    pub f: Vec<Vec<u32>>,
    pub uv: Option<Vec<Vec<[f32; 2]>>>,
    pub mat: String,
    pub rnd: f32,
    pub smooth: bool,
    pub meta: Option<Vec<FaceMeta>>,
}

/// Accumulates geometry in blocks — the kit's `MB`. One builder emits one [`Mesh`].
pub struct Builder {
    pub blocks: Vec<Block>,
    pub rng: Rng,
    /// name used as the default seed of the generated stream (plumbing keeps the stream explicit)
    pub seed: String,
}

impl Builder {
    pub fn new(seed: &str) -> Builder {
        Builder {
            blocks: Vec::new(),
            rng: Rng::from_str(seed),
            seed: seed.to_string(),
        }
    }
    pub fn with_rng(seed: &str, rng: Rng) -> Builder {
        Builder {
            blocks: Vec::new(),
            rng,
            seed: seed.to_string(),
        }
    }
    /// next random number of the stream (parts draw from it in call order)
    pub fn rnd(&mut self) -> f32 {
        self.rng.random()
    }
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }
    /// Triangle count represented by the accumulated blocks (`MB.ntris` in `lib/core.py`).
    pub fn ntris(&self) -> usize {
        self.blocks
            .iter()
            .flat_map(|b| b.f.iter())
            .map(|f| f.len().saturating_sub(2))
            .sum()
    }

    /// Add one part: `verts`, polygon `faces` (each a list of vertex indices), a material name,
    /// optional per-face corner UVs (None = box-mapped metres at `build()`), a random number (None
    /// draws from the stream) and a smooth-shading flag.
    pub fn add(
        &mut self,
        verts: Vec<V3>,
        faces: Vec<Vec<u32>>,
        mat: &str,
        uv: Option<Vec<Vec<[f32; 2]>>>,
        rnd: Option<f32>,
        smooth: bool,
    ) -> &mut Self {
        if faces.is_empty() {
            return self;
        }
        let r = rnd.unwrap_or_else(|| self.rng.random());
        self.blocks.push(Block {
            v: verts,
            f: faces,
            uv,
            mat: mat.to_string(),
            rnd: r,
            smooth,
            meta: None,
        });
        self
    }

    /// Box between two corners, optionally transformed by a 4x4 and with a chamfer bevel in metres.
    /// `skip` may name any of the faces `"xXyYzZ"` (lower = min side) to leave out. With a bevel
    /// (and the smallest side > 2.2 × bevel) the kit's `_chamfer` path is used: 18 quads (6 faces +
    /// 12 edge chamfers) and 8 corner triangles, all wound outward; `skip` does not apply there.
    pub fn boxm(
        &mut self,
        lo: V3,
        hi: V3,
        mat: &str,
        bevel: f32,
        m: Option<Mat4>,
        rnd: Option<f32>,
        skip: &str,
    ) -> &mut Self {
        let l = [lo[0].min(hi[0]), lo[1].min(hi[1]), lo[2].min(hi[2])];
        let h = [lo[0].max(hi[0]), lo[1].max(hi[1]), lo[2].max(hi[2])];
        let min_dim = (h[0] - l[0]).min(h[1] - l[1]).min(h[2] - l[2]);
        if bevel > 0.0 && min_dim > 2.2 * bevel {
            let (mut v, f4, f3) = chamfer(l, h, bevel);
            if let Some(mm) = m {
                for p in &mut v {
                    *p = mm.point(*p);
                }
            }
            let r = rnd.unwrap_or_else(|| self.rng.random());
            self.add(v.clone(), f4, mat, None, Some(r), false);
            self.add(v, f3, mat, None, Some(r), false);
            return self;
        }
        let mut v = box_verts(l, h);
        if let Some(mm) = m {
            for p in &mut v {
                *p = mm.point(*p);
            }
        }
        self.add(v, box_faces(skip), mat, None, rnd, false)
    }
    /// Convenience: axis box with no bevel, no transform.
    pub fn boxx(&mut self, lo: V3, hi: V3, mat: &str) -> &mut Self {
        self.boxm(lo, hi, mat, 0.0, None, None, "")
    }
    /// Box by centre + size, rotated `rot` degrees about Z (kit `cbox`).
    pub fn cbox(
        &mut self,
        c: V3,
        size: V3,
        mat: &str,
        bevel: f32,
        rot: f32,
        rnd: Option<f32>,
        skip: &str,
    ) -> &mut Self {
        let h = mul(size, 0.5);
        let m = Mat4::tv(c).mul(Mat4::r(rot, 2));
        self.boxm(mul(h, -1.0), h, mat, bevel, Some(m), rnd, skip)
    }
    /// Box-section beam from `p0` to `p1`, width `w` across and height `h` toward `up`.
    pub fn beam(
        &mut self,
        p0: V3,
        p1: V3,
        w: f32,
        h: f32,
        mat: &str,
        up: V3,
        bevel: f32,
        rnd: Option<f32>,
    ) -> &mut Self {
        let (m, l) = frame(p0, p1, up);
        self.boxm(
            [-w / 2.0, -h / 2.0, 0.0],
            [w / 2.0, h / 2.0, l],
            mat,
            bevel,
            Some(m),
            rnd,
            "",
        )
    }
    /// I-section steel beam from `p0` to `p1`: two flanges and a web, thickness `t`. Default `up`
    /// in the kit is +Z; pass `[0.0, 0.0, 1.0]` explicitly.
    pub fn ibeam(
        &mut self,
        p0: V3,
        p1: V3,
        w: f32,
        h: f32,
        mat: &str,
        t: f32,
        up: V3,
        rnd: Option<f32>,
    ) -> &mut Self {
        let (m, l) = frame(p0, p1, up);
        let r = rnd.unwrap_or_else(|| self.rng.random());
        let parts = [
            ((-w / 2.0, h / 2.0 - t), (w / 2.0, h / 2.0)),
            ((-w / 2.0, -h / 2.0), (w / 2.0, -h / 2.0 + t)),
            ((-t / 2.0, -h / 2.0 + t), (t / 2.0, h / 2.0 - t)),
        ];
        for (a, b) in parts {
            self.boxm(
                [a.0, a.1, 0.0],
                [b.0, b.1, l],
                mat,
                0.0,
                Some(m),
                Some(r),
                "",
            );
        }
        self
    }
    /// L-section steel angle from `p0` to `p1`, legs `w` and thickness `t` (kit `angle`).
    pub fn angle(
        &mut self,
        p0: V3,
        p1: V3,
        w: f32,
        mat: &str,
        t: f32,
        up: V3,
        rnd: Option<f32>,
    ) -> &mut Self {
        let (m, l) = frame(p0, p1, up);
        let r = rnd.unwrap_or_else(|| self.rng.random());
        self.boxm([0.0, 0.0, 0.0], [w, t, l], mat, 0.0, Some(m), Some(r), "");
        self.boxm([0.0, t, 0.0], [t, w, l], mat, 0.0, Some(m), Some(r), "");
        self
    }
    /// Cylinder / cone from `p0` to `p1` (`r2 = Some(0.0)` for a point; `None` keeps the radius).
    /// Side UVs: u runs around (metres of circumference), v runs 0..slant length along the axis.
    /// Caps are flat ngons (box-mapped at `build`), smooth applies to the side only.
    pub fn cyl(
        &mut self,
        p0: V3,
        p1: V3,
        r: f32,
        mat: &str,
        seg: usize,
        r2: Option<f32>,
        caps: bool,
        rnd: Option<f32>,
        smooth: bool,
    ) -> &mut Self {
        let (m, l) = frame(p0, p1, [0.0, 0.0, 1.0]);
        let r2 = r2.unwrap_or(r);
        let rnd = rnd.unwrap_or_else(|| self.rng.random());
        let mut v = Vec::with_capacity(2 * seg);
        for (rad, z) in [(r, 0.0f32), (r2, l)] {
            for i in 0..seg {
                let a = i as f32 * 2.0 * std::f32::consts::PI / seg as f32;
                v.push(m.point([a.cos() * rad, a.sin() * rad, z]));
            }
        }
        let u_step = if seg > 0 {
            2.0 * std::f32::consts::PI * r.max(r2) / seg as f32
        } else {
            0.0
        };
        let sl = (l * l + (r - r2) * (r - r2)).sqrt();
        let mut faces = Vec::with_capacity(seg);
        let mut uvs = Vec::with_capacity(seg);
        for i in 0..seg {
            let j = (i + 1) % seg;
            faces.push(vec![i as u32, j as u32, (j + seg) as u32, (i + seg) as u32]);
            uvs.push(vec![
                [i as f32 * u_step, 0.0],
                [(i + 1) as f32 * u_step, 0.0],
                [(i + 1) as f32 * u_step, sl],
                [i as f32 * u_step, sl],
            ]);
        }
        if seg > 0 {
            self.add(v.clone(), faces, mat, Some(uvs), Some(rnd), smooth);
            if caps {
                if r > 1e-6 {
                    let cap: Vec<u32> = (0..seg as u32).rev().collect();
                    self.add(v.clone(), vec![cap], mat, None, Some(rnd), false);
                }
                if r2 > 1e-6 {
                    let cap: Vec<u32> = (0..seg as u32).map(|i| i + seg as u32).collect();
                    self.add(v, vec![cap], mat, None, Some(rnd), false);
                }
            }
        }
        self
    }
    /// Flat-topped annulus / pipe wall: base centre `c`, height `h` along +Z, optionally rotated
    /// by `m` about `c` (kit `ring`). Outer wall, top, inner wall and bottom strips; the outer
    /// and inner walls are smooth.
    pub fn ring(
        &mut self,
        c: V3,
        r_out: f32,
        r_in: f32,
        h: f32,
        mat: &str,
        seg: usize,
        m: Option<Mat4>,
        rnd: Option<f32>,
    ) -> &mut Self {
        let rnd = rnd.unwrap_or_else(|| self.rng.random());
        let mm = Mat4::tv(c).mul(m.unwrap_or(Mat4::IDENTITY));
        let mut v = Vec::with_capacity(4 * seg);
        let levels = [(r_out, 0.0f32), (r_out, h), (r_in, h), (r_in, 0.0f32)];
        for (rad, z) in levels {
            for i in 0..seg {
                let a = i as f32 * 2.0 * std::f32::consts::PI / seg as f32;
                v.push(mm.point([a.cos() * rad, a.sin() * rad, z]));
            }
        }
        for q in 0..4usize {
            let q2 = (q + 1) % 4;
            let mut faces = Vec::with_capacity(seg);
            for i in 0..seg {
                let j = (i + 1) % seg;
                faces.push(vec![
                    (i + q * seg) as u32,
                    (j + q * seg) as u32,
                    (j + q2 * seg) as u32,
                    (i + q2 * seg) as u32,
                ]);
            }
            self.add(v.clone(), faces, mat, None, Some(rnd), q == 0 || q == 2);
        }
        self
    }
    /// Pipe along a polyline whose corners are rounded with radius `bend` (default 2.5 × r).
    /// Side UVs: u around the circumference, v along the length; flat ngon caps at both ends.
    pub fn tube(
        &mut self,
        pts: &[V3],
        r: f32,
        mat: &str,
        seg: usize,
        bend: Option<f32>,
        caps: bool,
        rnd: Option<f32>,
    ) -> &mut Self {
        if pts.len() < 2 {
            return self;
        }
        let p = round_polyline(pts, bend.unwrap_or(2.5 * r), 5);
        let n = p.len();
        if n < 2 {
            return self;
        }
        let rnd = rnd.unwrap_or_else(|| self.rng.random());
        let mut d: Vec<V3> = Vec::with_capacity(n - 1);
        for i in 0..n - 1 {
            let v = sub(p[i + 1], p[i]);
            let l = len(v);
            d.push(mul(v, 1.0 / (l + 1e-12)));
        }
        let nt = |v: V3| -> V3 {
            let l = len(v);
            mul(v, 1.0 / (l + 1e-12))
        };
        let mut t: Vec<V3> = Vec::with_capacity(n);
        t.push(nt(d[0]));
        for k in 1..n - 1 {
            t.push(nt(add(d[k - 1], d[k])));
        }
        t.push(nt(d[n - 2]));
        let mut u = cross(t[0], [0.0, 0.0, 1.0]);
        if len(u) < 0.05 {
            u = cross(t[0], [1.0, 0.0, 0.0]);
        }
        let mut uu = Vec::with_capacity(n);
        let mut ww = Vec::with_capacity(n);
        for k in 0..n {
            u = sub(u, mul(t[k], dot(u, t[k])));
            if len(u) < 1e-6 {
                let alt = if t[k][2].abs() < 0.9 {
                    [0.0, 0.0, 1.0]
                } else {
                    [1.0, 0.0, 0.0]
                };
                u = cross(t[k], alt);
            }
            u = norm(u);
            uu.push(u);
            ww.push(cross(t[k], u));
        }
        let mut v = Vec::with_capacity(n * seg);
        for k in 0..n {
            for i in 0..seg {
                let a = i as f32 * 2.0 * std::f32::consts::PI / seg as f32;
                v.push(add(
                    p[k],
                    add(mul(uu[k], r * a.cos()), mul(ww[k], r * a.sin())),
                ));
            }
        }
        let mut s = vec![0.0f32; n];
        for k in 1..n {
            s[k] = s[k - 1] + len(sub(p[k], p[k - 1]));
        }
        let wstep = if seg > 0 {
            2.0 * std::f32::consts::PI * r / seg as f32
        } else {
            0.0
        };
        let mut faces = Vec::with_capacity((n - 1) * seg);
        let mut uvs = Vec::with_capacity((n - 1) * seg);
        for k in 0..n - 1 {
            for i in 0..seg {
                let j = (i + 1) % seg;
                faces.push(vec![
                    (i + k * seg) as u32,
                    (j + k * seg) as u32,
                    (j + (k + 1) * seg) as u32,
                    (i + (k + 1) * seg) as u32,
                ]);
                uvs.push(vec![
                    [i as f32 * wstep, s[k]],
                    [(i + 1) as f32 * wstep, s[k]],
                    [(i + 1) as f32 * wstep, s[k + 1]],
                    [i as f32 * wstep, s[k + 1]],
                ]);
            }
        }
        if seg > 0 {
            self.add(v.clone(), faces, mat, Some(uvs), Some(rnd), true);
            if caps {
                let c0: Vec<u32> = (0..seg as u32).rev().collect();
                self.add(v.clone(), vec![c0], mat, None, Some(rnd), false);
                let c1: Vec<u32> = (0..seg as u32)
                    .map(|i| i + ((n - 1) * seg) as u32)
                    .collect();
                self.add(v, vec![c1], mat, None, Some(rnd), false);
            }
        }
        self
    }
    /// Extrude a 2-D polygon (convex or concave; clockwise input is reversed) from `z0` to `z1`.
    pub fn prism(
        &mut self,
        poly: &[[f32; 2]],
        z0: f32,
        z1: f32,
        mat: &str,
        top: bool,
        bottom: bool,
        sides: bool,
        top_mat: Option<&str>,
        rnd: Option<f32>,
    ) -> &mut Self {
        if poly.is_empty() {
            return self;
        }
        let mut p: Vec<[f32; 2]> = poly.to_vec();
        let mut area2 = 0.0f32;
        for i in 0..p.len() {
            let j = (i + 1) % p.len();
            area2 += p[i][0] * p[j][1] - p[j][0] * p[i][1];
        }
        if area2 < 0.0 {
            p.reverse();
        }
        let n = p.len();
        let rnd = rnd.unwrap_or_else(|| self.rng.random());
        let mut v = Vec::with_capacity(2 * n);
        for q in &p {
            v.push([q[0], q[1], z0]);
        }
        for q in &p {
            v.push([q[0], q[1], z1]);
        }
        if sides {
            let mut faces = Vec::with_capacity(n);
            for i in 0..n {
                let j = (i + 1) % n;
                faces.push(vec![i as u32, j as u32, (j + n) as u32, (i + n) as u32]);
            }
            self.add(v.clone(), faces, mat, None, Some(rnd), false);
        }
        if top {
            let f: Vec<u32> = (0..n as u32).map(|i| i + n as u32).collect();
            self.add(
                v.clone(),
                vec![f],
                top_mat.filter(|s| !s.is_empty()).unwrap_or(mat),
                None,
                Some(rnd),
                false,
            );
        }
        if bottom {
            let f: Vec<u32> = (0..n as u32).rev().collect();
            self.add(v, vec![f], mat, None, Some(rnd), false);
        }
        self
    }
    /// Quad `a, b, c, d` (counter-clockwise seen from outside). `uv`: `None` = box-mapped metres at
    /// `build()`, or explicit corner UVs (see [`Builder::quad_unit`] for 0..1 UVs).
    pub fn quad(
        &mut self,
        a: V3,
        b: V3,
        c: V3,
        d: V3,
        mat: &str,
        uv: Option<[[f32; 2]; 4]>,
        rnd: Option<f32>,
    ) -> &mut Self {
        let u = uv.map(|u| vec![u.to_vec()]);
        self.add(vec![a, b, c, d], vec![vec![0, 1, 2, 3]], mat, u, rnd, false)
    }
    /// Quad mapping `a..d` to (0,0) (1,0) (1,1) (0,1) — signs, screens (kit `quad(..., uv='unit')`).
    pub fn quad_unit(
        &mut self,
        a: V3,
        b: V3,
        c: V3,
        d: V3,
        mat: &str,
        rnd: Option<f32>,
    ) -> &mut Self {
        self.quad(
            a,
            b,
            c,
            d,
            mat,
            Some([[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]),
            rnd,
        )
    }
    /// Grid patch `o + u*U + v*V` (`u, v` in 0..1), `nu × nv` cells. `disp(u, v)` optionally
    /// displaces each vertex (curvature, sag). `uv_unit`: 0..1 UVs instead of metres along U/V.
    pub fn grid(
        &mut self,
        o: V3,
        u: V3,
        v: V3,
        nu: usize,
        nv: usize,
        mat: &str,
        disp: Option<&dyn Fn(f32, f32) -> V3>,
        uv_unit: bool,
        smooth: bool,
        rnd: Option<f32>,
    ) -> &mut Self {
        let us: Vec<f32> = (0..=nu)
            .map(|i| if nu == 0 { 0.0 } else { i as f32 / nu as f32 })
            .collect();
        let vs: Vec<f32> = (0..=nv)
            .map(|j| if nv == 0 { 0.0 } else { j as f32 / nv as f32 })
            .collect();
        let mut verts = Vec::with_capacity((nu + 1) * (nv + 1));
        for j in 0..=nv {
            for i in 0..=nu {
                let (uu, vv) = (us[i], vs[j]);
                let mut p = add(o, add(mul(u, uu), mul(v, vv)));
                if let Some(f) = disp {
                    p = add(p, f(uu, vv));
                }
                verts.push(p);
            }
        }
        let (su, sv) = if uv_unit {
            (1.0, 1.0)
        } else {
            (len(u), len(v))
        };
        let mut faces = Vec::with_capacity(nu * nv);
        let mut uvs = Vec::with_capacity(nu * nv);
        for j in 0..nv {
            for i in 0..nu {
                let k = (j * (nu + 1) + i) as u32;
                faces.push(vec![k, k + 1, k + nu as u32 + 2, k + nu as u32 + 1]);
                let mut corner = Vec::with_capacity(4);
                for (di, dj) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
                    corner.push([us[i + di] * su, vs[j + dj] * sv]);
                }
                uvs.push(corner);
            }
        }
        self.add(verts, faces, mat, Some(uvs), rnd, smooth)
    }

    /// Bake copies of a finished mesh at each matrix (`mats`). Each copy gets its own random shift
    /// `k` added to every face `rnd` (mod 1); a mirroring matrix (negative determinant) reverses
    /// the face winding and its UVs so normals stay outward. Materials merge by name. Faces of
    /// `other` keep their UVs as baked; any face without a usable UV is box-mapped at `build()`.
    pub fn stamp(&mut self, other: &Mesh, mats: &[Mat4]) -> &mut Self {
        for &m in mats {
            let k = self.rng.random();
            if other.faces.is_empty() {
                continue;
            }
            let flip = det3(m) < 0.0;
            let v: Vec<V3> = other.verts.iter().map(|&p| m.point(p)).collect();
            let mut f = Vec::with_capacity(other.faces.len());
            let mut uv = Vec::with_capacity(other.faces.len());
            let mut meta = Vec::with_capacity(other.faces.len());
            for face in &other.faces {
                let mut idx = face.v.clone();
                let mut u = face.uv.clone();
                if flip {
                    idx.reverse();
                    if u.len() == idx.len() {
                        u.reverse();
                    }
                }
                f.push(idx);
                uv.push(u);
                let mat = other
                    .slots
                    .get(face.mat as usize)
                    .cloned()
                    .unwrap_or_else(|| "concrete_clean".into());
                meta.push(FaceMeta {
                    mat,
                    rnd: frac(face.rnd + k),
                    smooth: face.smooth,
                });
            }
            self.blocks.push(Block {
                v,
                f,
                uv: Some(uv),
                mat: String::new(),
                rnd: 0.0,
                smooth: false,
                meta: Some(meta),
            });
        }
        self
    }

    /// Port of `MB.stamp(other, mats, rnd_each=True)` for another builder: bakes copies of every
    /// block of `other` at each 4×4 matrix. Each copy draws `k` from this builder's stream (unless
    /// `rnd_each` is false, then `k = 0`) and shifts every face `rnd` by `(rnd + k) % 1`.
    /// Mirrored matrices (negative determinant) reverse face winding and explicit UVs. Blocks
    /// without explicit UVs stay without them, so [`Builder::build`] box-maps them on the
    /// transformed coordinates — exactly like the Python builder (unlike the legacy
    /// [`Builder::stamp`] overload that takes a finished [`Mesh`] and keeps its baked UVs).
    pub fn stamp_mb(&mut self, other: &Builder, mats: &[Mat4], rnd_each: bool) -> &mut Self {
        for &m in mats {
            let k = if rnd_each { self.rng.random() } else { 0.0 };
            let flip = det3(m) < 0.0;
            for b in &other.blocks {
                let v: Vec<V3> = b.v.iter().map(|&p| m.point(p)).collect();
                let f: Vec<Vec<u32>> =
                    b.f.iter()
                        .map(|face| {
                            if flip {
                                face.iter().rev().copied().collect()
                            } else {
                                face.clone()
                            }
                        })
                        .collect();
                let uv = b.uv.as_ref().map(|rows| {
                    rows.iter()
                        .map(|row| {
                            if flip {
                                row.iter().rev().copied().collect()
                            } else {
                                row.clone()
                            }
                        })
                        .collect()
                });
                let (mat, rnd, smooth, meta) = match &b.meta {
                    Some(mt) => (
                        String::new(),
                        0.0,
                        false,
                        Some(
                            mt.iter()
                                .map(|fm| FaceMeta {
                                    mat: fm.mat.clone(),
                                    rnd: frac(fm.rnd + k),
                                    smooth: fm.smooth,
                                })
                                .collect(),
                        ),
                    ),
                    None => (b.mat.clone(), frac(b.rnd + k), b.smooth, None),
                };
                self.blocks.push(Block {
                    v,
                    f,
                    uv,
                    mat,
                    rnd,
                    smooth,
                    meta,
                });
            }
        }
        self
    }

    /// Bake: box-map every face that came without UVs, number the material slots, flatten.
    pub fn build(&mut self) -> Mesh {
        let mesh = self.bake();
        self.blocks.clear();
        mesh
    }

    /// Non-consuming port of `MB.mesh(name)`: bakes the current blocks into a mesh and keeps
    /// them for later calls (`Builder::build` consumes the blocks as before).
    pub fn mesh(&self, _name: &str) -> Mesh {
        self.bake()
    }

    /// [`Builder::mesh`] wrapped in an [`Arc`] for `place` / `instances` sharing.
    pub fn mesh_arc(&self, name: &str) -> Arc<Mesh> {
        Arc::new(self.mesh(name))
    }

    /// Port of `MB.obj(name, coll, matrix=None)`: links this builder's mesh as an object in `coll`
    /// without clearing the builder's blocks (like the Python `mesh()` call inside `obj`).
    pub fn obj(&mut self, name: &str, coll: &mut Collection, matrix: Option<Mat4>) -> Placed {
        let mesh = Arc::new(self.mesh(name));
        place(&mesh, matrix.unwrap_or(Mat4::IDENTITY), coll, Some(name))
    }

    fn bake(&self) -> Mesh {
        let mut slots: Vec<String> = Vec::new();
        let mut idx: HashMap<String, u16> = HashMap::new();
        let mut mesh = Mesh::default();
        for b in self.blocks.iter() {
            let base = mesh.verts.len() as u32;
            mesh.verts.extend_from_slice(&b.v);
            let single = if b.meta.is_none() {
                Some(intern(&b.mat, &mut slots, &mut idx))
            } else {
                None
            };
            for (fi, f) in b.f.iter().enumerate() {
                let v: Vec<u32> = f.iter().map(|&i| base + i).collect();
                let uv = match &b.uv {
                    Some(u) => match u.get(fi) {
                        Some(x) if x.len() == f.len() => x.clone(),
                        _ => box_uv(&mesh.verts, &v),
                    },
                    None => box_uv(&mesh.verts, &v),
                };
                let (slot, rnd, smooth) = match (&b.meta, single) {
                    (Some(m), _) => {
                        let m = &m[fi];
                        (intern(&m.mat, &mut slots, &mut idx), m.rnd, m.smooth)
                    }
                    (None, Some(s)) => (s, b.rnd, b.smooth),
                    (None, None) => unreachable!(),
                };
                mesh.faces.push(Face {
                    v,
                    uv,
                    mat: slot,
                    rnd,
                    smooth,
                });
            }
        }
        mesh.slots = slots;
        mesh
    }
}

fn intern(name: &str, slots: &mut Vec<String>, idx: &mut HashMap<String, u16>) -> u16 {
    if let Some(&s) = idx.get(name) {
        return s;
    }
    let s = slots.len() as u16;
    slots.push(name.to_string());
    idx.insert(name.to_string(), s);
    s
}

/// Upper-left 3×3 determinant of a 4×4 (row-major) matrix.
pub fn det3(m: Mat4) -> f32 {
    let a = m.0;
    a[0] * (a[5] * a[10] - a[6] * a[9]) - a[1] * (a[4] * a[10] - a[6] * a[8])
        + a[2] * (a[4] * a[9] - a[5] * a[8])
}

/// 8 corners of an axis box, bit order x→y→z (the kit's order).
pub fn box_verts(lo: V3, hi: V3) -> Vec<V3> {
    let l = [lo[0].min(hi[0]), lo[1].min(hi[1]), lo[2].min(hi[2])];
    let h = [lo[0].max(hi[0]), lo[1].max(hi[1]), lo[2].max(hi[2])];
    (0..8)
        .map(|i| {
            [
                if i & 1 == 0 { l[0] } else { h[0] },
                if i & 2 == 0 { l[1] } else { h[1] },
                if i & 4 == 0 { l[2] } else { h[2] },
            ]
        })
        .collect()
}
/// 6 faces of the box in the kit's winding and order.
pub fn box_faces(skip: &str) -> Vec<Vec<u32>> {
    let f = [
        ('x', vec![0u32, 4, 6, 2]),
        ('X', vec![1, 3, 7, 5]),
        ('y', vec![0, 1, 5, 4]),
        ('Y', vec![2, 6, 7, 3]),
        ('z', vec![0, 2, 3, 1]),
        ('Z', vec![4, 5, 7, 6]),
    ];
    f.iter()
        .filter(|(k, _)| !skip.contains(*k))
        .map(|(_, v)| v.clone())
        .collect()
}

/// Port of `_chamfer(lo, hi, b)`: 24 vertices (3 per corner, one on each face), 18 outward-wound
/// quads (6 faces + 12 edge chamfers) and 8 outward-wound corner triangles.
pub fn chamfer(lo: V3, hi: V3, b: f32) -> (Vec<V3>, Vec<Vec<u32>>, Vec<Vec<u32>>) {
    let mut v = Vec::with_capacity(24);
    for s in 0..8u32 {
        for a in 0..3usize {
            let mut p = [0.0f32; 3];
            for k in 0..3 {
                let hb = (s >> k) & 1 == 1;
                p[k] = (if hb { hi[k] } else { lo[k] })
                    + if k == a {
                        0.0
                    } else if hb {
                        -b
                    } else {
                        b
                    };
            }
            v.push(p);
        }
    }
    let c = [
        (lo[0] + hi[0]) * 0.5,
        (lo[1] + hi[1]) * 0.5,
        (lo[2] + hi[2]) * 0.5,
    ];
    let idx = |s: u32, a: usize| -> u32 { s * 3 + a as u32 };
    let mut f4: Vec<Vec<u32>> = Vec::with_capacity(18);
    let mut f3: Vec<Vec<u32>> = Vec::with_capacity(8);
    for a in 0..3u32 {
        let i = if a == 0 { 1 } else { 0 };
        let j = if a == 2 { 1 } else { 2 };
        for sd in 0..2u32 {
            let f: Vec<u32> = [(0u32, 0u32), (1, 0), (1, 1), (0, 1)]
                .iter()
                .map(|&(p, q)| idx((sd << a) | (p << i) | (q << j), a as usize))
                .collect();
            f4.push(f);
        }
        for p in 0..2u32 {
            for q in 0..2u32 {
                let s0 = (p << i) | (q << j);
                let s1 = s0 | (1 << a);
                f4.push(vec![
                    idx(s0, i as usize),
                    idx(s1, i as usize),
                    idx(s1, j as usize),
                    idx(s0, j as usize),
                ]);
            }
        }
    }
    for s in 0..8u32 {
        f3.push(vec![idx(s, 0), idx(s, 1), idx(s, 2)]);
    }
    let fix = |faces: &mut Vec<Vec<u32>>| {
        for f in faces.iter_mut() {
            let p: Vec<V3> = f.iter().map(|&q| v[q as usize]).collect();
            let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
            let mut m = [0.0f32; 3];
            for q in &p {
                for k in 0..3 {
                    m[k] += q[k];
                }
            }
            for k in 0..3 {
                m[k] /= p.len() as f32;
            }
            if dot(sub(m, c), n) < 0.0 {
                f.reverse();
            }
        }
    };
    fix(&mut f4);
    fix(&mut f3);
    (v, f4, f3)
}

/// Port of `_round(P, b, n=5)`: replace every interior corner of a polyline by a quadratic Bézier
/// with `n + 1` points, the tangent points at distance `min(b, .49·adjacent lengths)`.
pub fn round_polyline(pts: &[V3], b: f32, n: usize) -> Vec<V3> {
    if pts.is_empty() {
        return Vec::new();
    }
    let mut out = vec![pts[0]];
    for k in 1..pts.len().saturating_sub(1) {
        let pk = pts[k];
        let a = sub(pts[k - 1], pk);
        let c = sub(pts[k + 1], pk);
        let (la, lc) = (len(a), len(c));
        if la < 1e-6 || lc < 1e-6 {
            continue;
        }
        let an = mul(a, 1.0 / la);
        let cn = mul(c, 1.0 / lc);
        let r = b.min(la * 0.49).min(lc * 0.49);
        let p0 = add(pk, mul(an, r));
        let p1 = add(pk, mul(cn, r));
        if len(cross(an, cn)) < 0.02 {
            out.push(pk);
            continue;
        }
        for i in 0..=n {
            let t = if n == 0 { 0.0 } else { i as f32 / n as f32 };
            let w0 = (1.0 - t) * (1.0 - t);
            let w1 = 2.0 * t * (1.0 - t);
            let w2 = t * t;
            out.push([
                w0 * p0[0] + w1 * pk[0] + w2 * p1[0],
                w0 * p0[1] + w1 * pk[1] + w2 * p1[1],
                w0 * p0[2] + w1 * pk[2] + w2 * p1[2],
            ]);
        }
    }
    out.push(pts[pts.len() - 1]);
    out
}

/// Box mapping: UV = the two world axes other than the face's dominant normal axis (metres).
/// Port of `_boxuv` in `lib/core.py` (ties keep the first axis, like `np.argmax`).
pub fn box_uv(verts: &[V3], face: &[u32]) -> Vec<[f32; 2]> {
    if face.len() < 3 {
        return Vec::new();
    }
    let p0 = verts[face[0] as usize];
    let p1 = verts[face[1] as usize];
    let p2 = verts[face[2] as usize];
    let n = cross(sub(p1, p0), sub(p2, p0));
    let mut k = 0usize;
    let mut best = n[0].abs();
    if n[1].abs() > best {
        best = n[1].abs();
        k = 1;
    }
    if n[2].abs() > best {
        k = 2;
    }
    let (i, j) = match k {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    };
    face.iter()
        .map(|&q| [verts[q as usize][i], verts[q as usize][j]])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    #[test]
    fn bevel_gera_mais_faces_e_mantem_normais_para_fora() {
        let mut a = Builder::new("t");
        a.boxm(
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            "brick_tan",
            0.0,
            None,
            Some(0.5),
            "",
        );
        let plain = a.build();
        assert_eq!(plain.faces.len(), 6);
        assert_eq!(plain.ntris(), 12);
        let mut b = Builder::new("t");
        b.boxm(
            [0.0, 0.0, 0.0],
            [2.0, 2.0, 2.0],
            "brick_tan",
            0.1,
            None,
            Some(0.5),
            "",
        );
        let bev = b.build();
        assert_eq!(bev.faces.len(), 26, "18 quads + 8 triângulos");
        assert_eq!(bev.ntris(), 18 * 2 + 8);
        assert_eq!(
            bev.verts.len(),
            48,
            "24 vértices por bloco (quads + triângulos), como no MB.mesh"
        );
        let c = [1.0f32, 1.0, 1.0];
        for f in &bev.faces {
            let p: Vec<V3> = f.v.iter().map(|&i| bev.verts[i as usize]).collect();
            let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
            let mut m = [0.0f32; 3];
            for q in &p {
                for k in 0..3 {
                    m[k] += q[k] / p.len() as f32;
                }
            }
            assert!(dot(sub(m, c), n) > 0.0, "face {f:?} com normal para dentro");
        }
        // bevel grande demais para a menor dimensão: continua caixa simples
        let mut d = Builder::new("t");
        d.boxm(
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 0.2],
            "brick_tan",
            0.1,
            None,
            Some(0.5),
            "",
        );
        assert_eq!(d.build().faces.len(), 6);
    }

    #[test]
    fn box_com_skip_e_transformacao() {
        let mut b = Builder::new("t");
        b.boxm(
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            "m",
            0.0,
            Some(Mat4::t(10.0, 0.0, 0.0)),
            Some(0.2),
            "z",
        );
        let m = b.build();
        assert_eq!(m.faces.len(), 5);
        assert!((m.bounds().0[0] - 10.0).abs() < 1e-5);
    }

    #[test]
    fn cyl_contagens_e_uv_ao_longo_do_eixo() {
        let mut b = Builder::new("t");
        b.cyl(
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 4.0],
            1.0,
            "metal_galv",
            8,
            None,
            true,
            Some(0.5),
            true,
        );
        let m = b.build();
        // 8 laterais + 2 tampas
        assert_eq!(m.faces.len(), 10);
        assert_eq!(m.ntris(), 8 * 2 + 2 * 6);
        let side = &m.faces[0];
        assert_eq!(side.v.len(), 4);
        assert!(side.smooth);
        assert_eq!(side.uv[0][1], 0.0);
        assert!(
            (side.uv[2][1] - 4.0).abs() < 1e-5,
            "v = comprimento do eixo"
        );
        assert!(
            (side.uv[1][0] - 2.0 * PI / 8.0).abs() < 1e-5,
            "u = circunferência"
        );
        // topo é ngon (8 vértices), base é ngon invertido (cada bloco repete os vértices, como no MB)
        assert_eq!(m.faces[8].v.len(), 8);
        assert!(
            m.faces[8].v.windows(2).all(|w| w[0] == w[1] + 1),
            "tampa de base em ordem inversa: {:?}",
            m.faces[8].v
        );
        assert_eq!(m.faces[9].v.len(), 8);
        assert!(
            m.faces[9].v.windows(2).all(|w| w[0] + 1 == w[1]),
            "tampa do topo em ordem: {:?}",
            m.faces[9].v
        );
        // cone com r2 = 0: só uma tampa
        let mut c = Builder::new("t");
        c.cyl(
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 2.0],
            1.0,
            "m",
            6,
            Some(0.0),
            true,
            Some(0.5),
            true,
        );
        let cm = c.build();
        assert_eq!(cm.faces.len(), 7);
        assert_eq!(
            cm.faces.iter().map(|f| f.v.len() - 2).sum::<usize>(),
            6 * 2 + 4
        );
        // tampas desligadas
        let mut d = Builder::new("t");
        d.cyl(
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            0.5,
            "m",
            5,
            None,
            false,
            Some(0.1),
            false,
        );
        let dm = d.build();
        assert_eq!(dm.faces.len(), 5);
        assert!(dm.faces.iter().all(|f| !f.smooth));
        let (lo, hi) = dm.bounds();
        assert!(
            lo[0].abs() < 1e-5 && (hi[0] - 1.0).abs() < 1e-5,
            "eixo em X"
        );
        assert!((hi[1] - 0.5).abs() < 0.02, "raio em Y");
    }

    #[test]
    fn prism_corrige_orientacao_e_contagens() {
        // polígono em sentido horário (área negativa): deve ser invertido
        let cw = [[0.0, 0.0], [0.0, 2.0], [2.0, 2.0], [2.0, 0.0]];
        let mut b = Builder::new("t");
        b.prism(&cw, 0.0, 3.0, "m", true, true, true, None, Some(0.3));
        let m = b.build();
        assert_eq!(m.faces.len(), 1 + 1 + 4);
        assert_eq!(m.ntris(), 2 * 2 + 4 * 2);
        // faces: 4 laterais, depois topo (faces[4]) e base (faces[5]); normal do topo = +Z
        let top = &m.faces[4];
        let p: Vec<V3> = top.v.iter().map(|&i| m.verts[i as usize]).collect();
        let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
        assert!(n[2] > 0.0, "topo deve olhar para +Z");
        // faces laterais (faces[0..4]): normal para fora (centro em (1,1))
        for f in &m.faces[0..4] {
            let q: Vec<V3> = f.v.iter().map(|&i| m.verts[i as usize]).collect();
            let nn = cross(sub(q[1], q[0]), sub(q[2], q[0]));
            let mid = [(q[0][0] + q[1][0]) * 0.5, (q[0][1] + q[1][1]) * 0.5, 1.5];
            assert!(nn[0] * (mid[0] - 1.0) + nn[1] * (mid[1] - 1.0) > 0.0);
        }
        // sem topo, com top_mat
        let mut c = Builder::new("t");
        c.prism(
            &[[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            0.0,
            1.0,
            "a",
            true,
            false,
            false,
            Some("b"),
            Some(0.1),
        );
        let cm = c.build();
        assert_eq!(cm.faces.len(), 1);
        assert_eq!(cm.slots, vec!["b".to_string()]);
    }

    #[test]
    fn tube_arredonda_cantos_e_conta_faces() {
        let pts = [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 4.0, 0.0]];
        let rounded = round_polyline(&pts, 0.5, 5);
        // 1 + (5+1) + 1 = 8 pontos
        assert_eq!(rounded.len(), 8);
        assert!((rounded[0][0] - 0.0).abs() < 1e-6);
        assert!((rounded[1][0] - 3.5).abs() < 1e-5);
        assert!(
            rounded[6][0] - 4.0 < 1e-5 && (rounded[6][1] - 0.5).abs() < 1e-5,
            "fim da curva: {:?}",
            rounded[6]
        );
        let mut b = Builder::new("t");
        b.tube(&pts, 0.1, "metal_rust", 8, None, true, Some(0.4));
        let m = b.build();
        let n = rounded.len();
        assert_eq!(m.faces.len(), 8 * (n - 1) + 2);
        let side = &m.faces[8 * (n - 1) - 1];
        assert!(side.smooth);
        assert!(
            (side.uv[3][1] - side.uv[0][1]) > 0.05,
            "v cresce ao longo do tubo"
        );
        assert!((side.uv[2][1] - side.uv[3][1]).abs() < 1e-5);
        // sem tampas
        let mut c = Builder::new("t");
        c.tube(&pts, 0.1, "m", 6, Some(0.2), false, Some(0.4));
        assert_eq!(c.build().faces.len(), 6 * (n - 1));
        // tubo reto de 2 pontos: 1 anel de segmentos por 2 pontos → 6 quads + 2 tampas
        let mut d = Builder::new("t");
        d.tube(
            &[[0.0, 0.0, 0.0], [0.0, 0.0, 2.0]],
            0.1,
            "m",
            6,
            None,
            true,
            Some(0.1),
        );
        assert_eq!(d.build().faces.len(), 6 + 2);
    }

    #[test]
    fn ring_ibeam_angle_contagens() {
        let mut b = Builder::new("t");
        b.ring([0.0, 0.0, 0.0], 2.0, 1.5, 0.5, "m", 12, None, Some(0.2));
        let m = b.build();
        assert_eq!(m.faces.len(), 48);
        assert_eq!(m.ntris(), 48 * 2);
        let (lo, hi) = m.bounds();
        assert!(
            (hi[0] - 2.0).abs() < 1e-5 && (lo[2] - 0.0).abs() < 1e-6 && (hi[2] - 0.5).abs() < 1e-5
        );
        assert!(m.faces[0].smooth, "parede externa lisa");
        assert!(!m.faces[12].smooth, "topo plano");
        assert!(m.faces[24].smooth, "parede interna lisa");
        assert!(!m.faces[36].smooth, "fundo plano");
        let mut c = Builder::new("t");
        c.ibeam(
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 2.0],
            0.2,
            0.3,
            "metal_rust",
            0.03,
            [0.0, 0.0, 1.0],
            Some(0.1),
        );
        assert_eq!(c.build().faces.len(), 18);
        let mut d = Builder::new("t");
        d.angle(
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            0.1,
            "metal_galv",
            0.012,
            [0.0, 0.0, 1.0],
            Some(0.1),
        );
        let dm = d.build();
        assert_eq!(dm.faces.len(), 12);
        let (lo, hi) = dm.bounds();
        assert!((hi[0] - 2.0).abs() < 1e-5 && (hi[2] - 0.1).abs() < 1e-5);
        assert!(lo[1] >= -1e-5);
    }

    #[test]
    fn grid_com_deslocamento_e_uv() {
        let mut b = Builder::new("t");
        let bump = |u: f32, v: f32| -> V3 { [0.0, 0.0, (u * PI).sin() * (v * PI).sin()] };
        b.grid(
            [0.0, 0.0, 0.0],
            [4.0, 0.0, 0.0],
            [0.0, 2.0, 0.0],
            4,
            2,
            "stucco_cream",
            Some(&bump),
            false,
            true,
            Some(0.5),
        );
        let m = b.build();
        assert_eq!(m.verts.len(), 5 * 3);
        assert_eq!(m.faces.len(), 8);
        assert_eq!(m.ntris(), 16);
        assert!(m.verts.iter().any(|v| v[2] > 0.5), "deslocamento aplicado");
        assert!(m.faces.iter().all(|f| f.smooth));
        let f = &m.faces[0];
        assert!((f.uv[2][0] - 1.0).abs() < 1e-4, "u em metros: 1/4 de 4 m");
        assert!((f.uv[2][1] - 1.0).abs() < 1e-4, "v em metros: 1/2 de 2 m");
        let g = &m.faces[7];
        assert!((g.uv[2][0] - 4.0).abs() < 1e-4, "uv em metros: {:?}", g.uv);
        assert!((g.uv[2][1] - 2.0).abs() < 1e-4);
        // uv unitário, sem deslocamento
        let mut c = Builder::new("t");
        c.grid(
            [0.0, 0.0, 0.0],
            [4.0, 0.0, 0.0],
            [0.0, 2.0, 0.0],
            1,
            1,
            "m",
            None,
            true,
            false,
            Some(0.5),
        );
        let cm = c.build();
        assert_eq!(
            cm.faces[0].uv,
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
        );
        assert!(!cm.faces[0].smooth);
    }

    #[test]
    fn quad_e_uv_opcional() {
        let mut b = Builder::new("t");
        b.quad(
            [0.0, 0.0, 1.0],
            [2.0, 0.0, 1.0],
            [2.0, 3.0, 1.0],
            [0.0, 3.0, 1.0],
            "m",
            None,
            Some(0.5),
        );
        b.quad_unit(
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            "n",
            Some(0.6),
        );
        b.quad(
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            "p",
            Some([[2.0, 0.0], [3.0, 0.0], [3.0, 1.0], [2.0, 1.0]]),
            Some(0.7),
        );
        let m = b.build();
        assert_eq!(
            m.faces[0].uv,
            vec![[0.0, 0.0], [2.0, 0.0], [2.0, 3.0], [0.0, 3.0]]
        );
        assert_eq!(
            m.faces[1].uv,
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
        );
        assert_eq!(m.faces[2].uv[0], [2.0, 0.0]);
        assert_eq!(
            m.slots,
            vec!["m".to_string(), "n".to_string(), "p".to_string()]
        );
    }

    #[test]
    fn box_uv_escolhe_eixos_pela_normal() {
        let v = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 2.0, 0.0],
            [0.0, 2.0, 0.0],
            [0.0, 0.0, 3.0],
            [1.0, 0.0, 3.0],
        ];
        // face +Z → (x, y)
        assert_eq!(
            box_uv(&v, &[0, 1, 2, 3]),
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 2.0], [0.0, 2.0]]
        );
        // face +Y (x=0, y=0, z 0..3) → (x, z)
        assert_eq!(
            box_uv(&v, &[0, 1, 5, 4]),
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 3.0], [0.0, 3.0]]
        );
        // face +X → (y, z)
        let w = [
            [0.0, 0.0, 0.0],
            [0.0, 2.0, 0.0],
            [0.0, 2.0, 3.0],
            [0.0, 0.0, 3.0],
        ];
        assert_eq!(
            box_uv(&w, &[0, 1, 2, 3]),
            vec![[0.0, 0.0], [2.0, 0.0], [2.0, 3.0], [0.0, 3.0]]
        );
    }

    #[test]
    fn stamp_assada_copias_com_uv_e_espelho() {
        let mut src = Builder::new("src");
        src.boxx([0.0, 0.0, 0.0], [1.0, 1.0, 1.0], "brick_tan");
        src.quad(
            [0.0, 0.0, 1.0],
            [2.0, 0.0, 1.0],
            [2.0, 3.0, 1.0],
            [0.0, 3.0, 1.0],
            "glass_window",
            None,
            Some(0.25),
        );
        let s = src.build();
        let mut dst = Builder::new("dst");
        dst.boxx([5.0, 5.0, 5.0], [6.0, 6.0, 6.0], "concrete_clean");
        dst.stamp(
            &s,
            &[
                Mat4::t(10.0, 0.0, 0.0),
                Mat4::tv([0.0, 0.0, 0.0]).mul(Mat4::s(-1.0, 1.0, 1.0)),
            ],
        );
        let m = dst.build();
        assert_eq!(m.faces.len(), 6 + 2 * s.faces.len());
        assert_eq!(m.ntris(), 12 + 2 * s.ntris());
        // slots fundidos por nome (sem duplicar brick_tan/glass_window)
        assert_eq!(
            m.slots,
            vec![
                "concrete_clean".to_string(),
                "brick_tan".to_string(),
                "glass_window".to_string()
            ]
        );
        // a cópia espelhada tem winding invertido: a normal da face de vidro aponta para +Z nos dois casos
        let glass: Vec<&Face> = m
            .faces
            .iter()
            .filter(|f| m.slots[f.mat as usize] == "glass_window")
            .collect();
        assert_eq!(glass.len(), 2);
        for f in &glass {
            let p: Vec<V3> = f.v.iter().map(|&i| m.verts[i as usize]).collect();
            let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
            assert!(
                n[2] > 0.0,
                "normal do vidro deveria continuar para +Z após o espelho"
            );
            assert_eq!(f.uv.len(), 4);
            assert!(!f.uv[0].is_empty(), "uv assada preservada");
        }
        // a primeira cópia foi transladada em +10 em X; a espelhada tem x ≤ 0
        let g0 = glass
            .iter()
            .find(|f| m.verts[f.v[0] as usize][0] > 5.0)
            .unwrap();
        assert!((m.verts[g0.v[0] as usize][0] - 10.0).abs() < 1e-5);
        let g1 = glass
            .iter()
            .find(|f| m.verts[f.v[0] as usize][0] < 5.0)
            .unwrap();
        assert!(m.verts[g1.v[0] as usize][0].abs() < 1e-5);
        // rnd deslocado por cópia (mod 1), diferente da origem
        assert_ne!(glass[0].rnd, 0.25);
        assert_ne!(glass[1].rnd, 0.25);
    }

    #[test]
    fn build_usa_box_uv_quando_falta_uv_e_preserva_slots() {
        let mut b = Builder::new("t");
        b.add(
            vec![
                [0.0, 0.0, 0.0],
                [2.0, 0.0, 0.0],
                [2.0, 4.0, 0.0],
                [0.0, 4.0, 0.0],
            ],
            vec![vec![0, 1, 2, 3]],
            "a",
            Some(vec![vec![[0.0, 0.0]]]),
            Some(0.3),
            false,
        );
        b.add(
            vec![[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0]],
            vec![vec![0, 1, 2]],
            "b",
            None,
            None,
            false,
        );
        b.add(
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]],
            vec![vec![0, 1, 2]],
            "a",
            None,
            None,
            false,
        );
        let m = b.build();
        assert_eq!(m.slots, vec!["a".to_string(), "b".to_string()]);
        assert_eq!(m.faces.len(), 3);
        // uv inválida (curta) → box_uv
        assert_eq!(
            m.faces[0].uv,
            vec![[0.0, 0.0], [2.0, 0.0], [2.0, 4.0], [0.0, 4.0]]
        );
        assert_eq!(m.faces[2].mat, 0);
        assert_eq!(m.faces[1].mat, 1);
        assert!(m.faces[2].rnd >= 0.0 && m.faces[2].rnd < 1.0);
    }

    #[test]
    fn cbox_beam_e_rnd_do_fluxo_sao_deterministicos() {
        let make = || {
            let mut b = Builder::new("seed");
            b.cbox([1.0, 2.0, 3.0], [2.0, 1.0, 0.5], "m", 0.05, 30.0, None, "");
            b.beam(
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 4.0],
                0.2,
                0.3,
                "n",
                [0.0, 1.0, 0.0],
                0.02,
                None,
            );
            b.build()
        };
        let a = make();
        let b = make();
        assert_eq!(a.faces.len(), b.faces.len());
        for (x, y) in a.faces.iter().zip(b.faces.iter()) {
            assert_eq!(x.rnd, y.rnd);
            assert_eq!(x.v, y.v);
        }
        assert_ne!(
            a.faces[0].rnd, a.faces[26].rnd,
            "cada primitiva tira o próprio rnd"
        );
    }

    fn vclose(a: V3, b: V3) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-4)
    }

    #[test]
    fn chamfer_fixture_numerica_conhecida_e_orientacao() {
        let (v, f4, f3) = chamfer([0.0, 0.0, 0.0], [2.0, 2.0, 2.0], 0.1);
        assert_eq!(v.len(), 24);
        assert_eq!(f4.len(), 18);
        assert_eq!(f3.len(), 8);
        let at = |s: usize, a: usize| v[s * 3 + a];
        // canto (0,0,0): um vértice em cada face, deslocado 0.1 para dentro nas outras
        assert!(vclose(at(0, 0), [0.0, 0.1, 0.1]));
        assert!(vclose(at(0, 1), [0.1, 0.0, 0.1]));
        assert!(vclose(at(0, 2), [0.1, 0.1, 0.0]));
        // canto (2,0,0)
        assert!(vclose(at(1, 0), [2.0, 0.1, 0.1]));
        assert!(vclose(at(1, 1), [1.9, 0.0, 0.1]));
        assert!(vclose(at(1, 2), [1.9, 0.1, 0.0]));
        // canto (2,2,2)
        assert!(vclose(at(7, 0), [2.0, 1.9, 1.9]));
        assert!(vclose(at(7, 1), [1.9, 2.0, 1.9]));
        assert!(vclose(at(7, 2), [1.9, 1.9, 2.0]));
        let c = [1.0f32, 1.0, 1.0];
        for faces in [&f4, &f3] {
            for f in faces {
                assert!(f.iter().all(|&q| (q as usize) < v.len()));
                let p: Vec<V3> = f.iter().map(|&q| v[q as usize]).collect();
                let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
                let mut m = [0.0f32; 3];
                for q in &p {
                    for k in 0..3 {
                        m[k] += q[k] / p.len() as f32;
                    }
                }
                assert!(dot(sub(m, c), n) > 0.0, "face {f:?} para dentro");
            }
        }
        // limiar estrito: min_dim > 2.2 * bevel
        let mut b0 = Builder::new("t");
        b0.boxm(
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 0.22],
            "m",
            0.1,
            None,
            Some(0.5),
            "",
        );
        assert_eq!(b0.build().faces.len(), 6);
        let mut b1 = Builder::new("t");
        b1.boxm(
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 0.221],
            "m",
            0.1,
            None,
            Some(0.5),
            "",
        );
        assert_eq!(b1.build().faces.len(), 26);
    }

    #[test]
    fn round_fixture_numerica_e_casos_de_borda() {
        let q = round_polyline(&[[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 2.0, 0.0]], 0.5, 2);
        assert_eq!(q.len(), 5);
        let expect = [
            [0.0, 0.0, 0.0],
            [1.5, 0.0, 0.0],
            [1.875, 0.125, 0.0],
            [2.0, 0.5, 0.0],
            [2.0, 2.0, 0.0],
        ];
        for (a, b) in q.iter().zip(expect.iter()) {
            assert!(vclose(*a, *b), "{a:?} != {b:?}");
        }
        // canto colinear: mantém o ponto do canto, sem curva
        let straight = round_polyline(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]], 0.5, 5);
        assert_eq!(straight.len(), 3);
        assert!(vclose(straight[1], [1.0, 0.0, 0.0]));
        // b = 0 não retorna cedo: curva degenerada com n+1 cópias do canto (como o numpy)
        let zero = round_polyline(&[[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 2.0, 0.0]], 0.0, 2);
        assert_eq!(zero.len(), 5);
        assert!(vclose(zero[0], [0.0, 0.0, 0.0]));
        for p in &zero[1..4] {
            assert!(vclose(*p, [2.0, 0.0, 0.0]));
        }
        assert!(vclose(zero[4], [2.0, 2.0, 0.0]));
        let zs = round_polyline(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]], 0.0, 3);
        assert_eq!(zs.len(), 3, "canto colinear com b=0 vira só o ponto");
        // n = 0: linspace(0,1,1) = [0] -> um ponto (t=0 = p0)
        let n0 = round_polyline(&[[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 2.0, 0.0]], 0.5, 0);
        assert_eq!(n0.len(), 3);
        assert!(vclose(n0[1], [1.5, 0.0, 0.0]));
        // segmento degenerado: canto pulado
        let deg = round_polyline(&[[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [2.0, 0.0, 0.0]], 0.5, 5);
        assert_eq!(deg.len(), 2);
        assert!(vclose(deg[0], [0.0, 0.0, 0.0]));
        assert!(vclose(deg[1], [2.0, 0.0, 0.0]));
        // 1 ponto: [P0, P0] como o kit
        let one = round_polyline(&[[1.0, 2.0, 3.0]], 0.5, 5);
        assert_eq!(one.len(), 2);
        assert!(vclose(one[0], [1.0, 2.0, 3.0]));
        assert!(vclose(one[1], [1.0, 2.0, 3.0]));
    }

    #[test]
    fn box_uv_fixtures_de_empate_negativo_e_poligono() {
        // normal (1,-1,0): empate em |x|=|y| → escolhe o primeiro eixo (k=0) → uv=(y,z)
        let tie = [[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        assert_eq!(
            box_uv(&tie, &[0, 1, 2]),
            vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]
        );
        // normal (0,0,-2): eixo dominante z negativo → uv=(x,y)
        let neg = [[0.0, 0.0, 0.0], [0.0, 2.0, 0.0], [1.0, 0.0, 0.0]];
        assert_eq!(
            box_uv(&neg, &[0, 1, 2]),
            vec![[0.0, 0.0], [0.0, 2.0], [1.0, 0.0]]
        );
        // polígono de 5 lados: uv por todos os cantos, normal dos 3 primeiros
        let pent = [
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [2.0, 1.0, 0.0],
            [1.0, 2.0, 0.0],
            [0.0, 1.0, 0.0],
        ];
        assert_eq!(
            box_uv(&pent, &[0, 1, 2, 3, 4]),
            vec![[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [1.0, 2.0], [0.0, 1.0]]
        );
    }

    #[test]
    fn mesh_nao_consome_e_build_consome_blocos() {
        let mut b = Builder::new("t");
        b.boxx([0.0, 0.0, 0.0], [1.0, 1.0, 1.0], "m");
        assert_eq!(b.ntris(), 12);
        let m1 = b.mesh("x");
        let m2 = b.mesh("x");
        assert_eq!(m1.faces.len(), 6);
        assert_eq!(m2.faces.len(), 6);
        assert_eq!(b.blocks.len(), 1);
        let m3 = b.build();
        assert_eq!(m3.ntris(), 12);
        assert!(b.is_empty());
        assert_eq!(b.ntris(), 0);
    }

    #[test]
    fn stamp_mb_corrige_uv_box_e_preserva_atributos() {
        let mut src = Builder::new("src");
        src.add(
            vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            vec![vec![0, 1, 2, 3]],
            "wall",
            None,
            Some(0.25),
            false,
        );
        src.add(
            vec![
                [0.0, 0.0, 1.0],
                [1.0, 0.0, 1.0],
                [1.0, 1.0, 1.0],
                [0.0, 1.0, 1.0],
            ],
            vec![vec![0, 1, 2, 3]],
            "glass",
            Some(vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]]),
            Some(0.5),
            true,
        );
        let mats = [
            Mat4::t(10.0, 0.0, 0.0),
            Mat4::t(0.0, 0.0, 0.0).mul(Mat4::s(-1.0, 1.0, 1.0)),
        ];
        let mut dst = Builder::new("dst");
        dst.stamp_mb(&src, &mats, true);
        let m = dst.build();
        assert_eq!(m.faces.len(), 4);
        assert_eq!(m.ntris(), 8);
        assert_eq!(m.slots, vec!["wall".to_string(), "glass".to_string()]);
        let mut r = Rng::from_str("dst");
        let k1 = r.random();
        let k2 = r.random();
        assert!((m.faces[0].rnd - frac(0.25 + k1)).abs() < 1e-6);
        assert!((m.faces[1].rnd - frac(0.5 + k1)).abs() < 1e-6);
        assert!((m.faces[2].rnd - frac(0.25 + k2)).abs() < 1e-6);
        assert!((m.faces[3].rnd - frac(0.5 + k2)).abs() < 1e-6);
        assert!(!m.faces[0].smooth);
        assert!(m.faces[1].smooth);
        // caixa sem UV no kit: _boxuv roda nas coordenadas já transformadas
        let wall1 = &m.faces[0];
        assert_eq!(
            wall1.uv,
            vec![[10.0, 0.0], [11.0, 0.0], [11.0, 1.0], [10.0, 1.0]]
        );
        // UV explícita preservada na cópia transladada
        let glass1 = &m.faces[1];
        assert_eq!(
            glass1.uv,
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
        );
        // cópia espelhada: winding e UV explícita invertidos; UV de caixa recalculada
        let wall2 = &m.faces[2];
        assert_eq!(wall2.v, vec![11, 10, 9, 8]);
        assert_eq!(
            wall2.uv,
            vec![[0.0, 1.0], [-1.0, 1.0], [-1.0, 0.0], [0.0, 0.0]]
        );
        let glass2 = &m.faces[3];
        assert_eq!(glass2.v, vec![15, 14, 13, 12]);
        assert_eq!(
            glass2.uv,
            vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]
        );

        // rnd_each = false: k = 0, não consome o fluxo rng
        let mut dst0 = Builder::new("dst0");
        dst0.stamp_mb(&src, &mats, false);
        let next = dst0.rnd();
        assert_eq!(next, Rng::from_str("dst0").random());
        let m0 = dst0.build();
        assert_eq!(m0.faces[0].rnd, 0.25);
        assert_eq!(m0.faces[1].rnd, 0.5);
        assert_eq!(m0.faces[2].rnd, 0.25);
        assert_eq!(m0.faces[3].rnd, 0.5);
    }

    #[test]
    fn place_collection_e_scene_preservam_malha_e_transformacao() {
        let mut src = Builder::new("src");
        src.add(
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            vec![vec![0, 1, 2]],
            "m",
            Some(vec![vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]]),
            Some(0.3),
            true,
        );
        let mesh = Arc::new(src.mesh("m"));
        let mut coll = collection("c");
        assert_eq!(coll.name, "c");
        assert!(!coll.hide);
        assert!(coll.parent.is_none());

        let p1 = place(&mesh, Mat4::t(1.0, 2.0, 3.0), &mut coll, Some("copia"));
        assert_eq!(p1.name, "copia");
        assert!(Arc::ptr_eq(&p1.mesh, &mesh));
        assert_eq!(p1.matrix, Mat4::t(1.0, 2.0, 3.0));
        assert!((0.0..1.0).contains(&p1.obj_rnd));
        let p2 = place(&mesh, Mat4::t(4.0, 5.0, 6.0), &mut coll, Some("copia"));
        assert_ne!(p1.obj_rnd, p2.obj_rnd);

        let flat = coll.flatten();
        assert_eq!(flat.len(), 2);
        assert!(Arc::ptr_eq(&flat[0].mesh, &mesh));
        assert_eq!(flat[0].matrix, p1.matrix);
        // material, uv, rnd por face e smooth preservados
        assert_eq!(flat[0].mesh.slots, vec!["m".to_string()]);
        assert_eq!(flat[0].mesh.faces[0].uv, mesh.faces[0].uv);
        assert_eq!(flat[0].mesh.faces[0].rnd, 0.3);
        assert!(flat[0].mesh.faces[0].smooth);

        // Builder::obj não limpa os blocos do builder (como MB.mesh/MB.obj)
        let mut ob = Builder::new("ob");
        ob.boxx([0.0, 0.0, 0.0], [1.0, 1.0, 1.0], "box");
        let before = ob.mesh("same");
        let placed = ob.obj("caixa", &mut coll, Some(Mat4::t(7.0, 8.0, 9.0)));
        assert!(!ob.is_empty());
        assert_eq!(ob.mesh("same").faces.len(), before.faces.len());
        assert_eq!(placed.mesh.ntris(), 12);
        assert_eq!(placed.matrix, Mat4::t(7.0, 8.0, 9.0));
        assert_eq!(coll.flatten().len(), 3);

        let h = collection_with("_lib", Some("root"), true);
        assert!(h.hide);
        assert_eq!(h.parent.as_deref(), Some("root"));
        assert_eq!(Collection::hidden("lib").hide, true);

        // place_collection: instancia a coleção inteira com matriz extra
        let src_flat = coll.flatten();
        let mut dst = collection("dst");
        let copies = place_collection(&coll, Mat4::t(100.0, 0.0, 0.0), &mut dst, Some("inst"));
        assert_eq!(copies.len(), 3);
        assert_eq!(dst.flatten().len(), 3);
        for (p, q) in copies.iter().zip(src_flat.iter()) {
            assert!(Arc::ptr_eq(&p.mesh, &q.mesh));
            assert_eq!(p.matrix, Mat4::t(100.0, 0.0, 0.0).mul(q.matrix));
            assert!(p.name.starts_with("inst_"));
        }

        // integração com Scene: Arc compartilhado, matriz e obj_rnd preservados
        let mut sc = crate::scene::Scene::default();
        sc.add_collection(&coll);
        assert_eq!(sc.objects.len(), 3);
        assert!(Arc::ptr_eq(&sc.objects[0].mesh, &mesh));
        assert_eq!(sc.objects[0].matrix, p1.matrix);
        assert_eq!(sc.objects[0].obj_rnd, p1.obj_rnd);
        let total: usize = src_flat.iter().map(|p| p.mesh.ntris()).sum();
        assert_eq!(sc.ntris(), total);
        // colheita em Vec<Part> para o contrato atual de geradores: matriz assada nos vértices
        let parts = coll.to_parts();
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0].name, "copia");
        assert_eq!(parts[0].rnd, p1.obj_rnd);
        let (slo, shi) = mesh.bounds();
        let (plo, phi) = parts[0].mesh.bounds();
        for k in 0..3 {
            let d = [1.0f32, 2.0, 3.0][k];
            assert!((plo[k] - (slo[k] + d)).abs() < 1e-5);
            assert!((phi[k] - (shi[k] + d)).abs() < 1e-5);
        }
    }

    #[test]
    fn instances_multiplas_fontes_which_e_atributos_preservados() {
        let mut a = Builder::new("a");
        a.add(
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            vec![vec![0, 1, 2]],
            "mat_a",
            Some(vec![vec![[0.0, 0.0], [2.0, 0.0], [0.0, 2.0]]]),
            Some(0.15),
            false,
        );
        let ma = Arc::new(a.mesh("a"));
        let mut b = Builder::new("b");
        b.add(
            vec![[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 2.0]],
            vec![vec![0, 1, 2]],
            "mat_b",
            Some(vec![vec![[0.0, 0.0], [0.0, 1.0], [0.0, 0.0]]]),
            Some(0.65),
            true,
        );
        b.boxx([0.0, 0.0, 0.0], [1.0, 1.0, 1.0], "mat_b");
        let mb = Arc::new(b.mesh("b"));

        let mats = vec![
            Mat4::t(1.0, 2.0, 3.0),
            Mat4::t(10.0, 0.0, 0.0).mul(Mat4::r(90.0, 2)),
            Mat4::t(0.0, 5.0, 0.0).mul(Mat4::s(2.0, 2.0, 2.0)),
            Mat4::tv([-3.0, 1.0, 4.0]),
        ];
        let which = [1usize, 0, 1, 0];
        let mut coll = collection("c");
        let set = instances(
            "copias",
            &[ma.clone(), mb.clone()],
            &mats,
            &mut coll,
            Some(&which),
        )
        .unwrap();
        assert_eq!(set.name, "copias");
        assert_eq!(set.mats, mats);
        assert_eq!(set.which, which.to_vec());
        assert_eq!(set.sources.len(), 2);

        let flat = coll.flatten();
        assert_eq!(flat.len(), 4);
        for i in 0..4 {
            assert_eq!(flat[i].name, format!("copias_{i:04}"));
            assert_eq!(flat[i].matrix, mats[i]);
            let src = if which[i] == 0 { &ma } else { &mb };
            assert!(Arc::ptr_eq(&flat[i].mesh, src));
            assert!((0.0..1.0).contains(&flat[i].obj_rnd));
            assert_eq!(flat[i].mesh.faces.len(), src.faces.len());
            assert_eq!(flat[i].mesh.slots, src.slots);
            assert_eq!(flat[i].mesh.faces[0].uv, src.faces[0].uv);
            assert_eq!(flat[i].mesh.faces[0].rnd, src.faces[0].rnd);
            assert_eq!(flat[i].mesh.faces[0].smooth, src.faces[0].smooth);
        }
        // fonte B tem face smooth e faces de caixa não-smooth; fonte A é flat
        assert!(flat[0].mesh.faces.iter().any(|f| !f.smooth));
        assert!(flat[0].mesh.faces.iter().any(|f| f.smooth));
        assert!(!flat[1].mesh.faces[0].smooth);
        assert_ne!(flat[0].mesh.faces[0].uv, flat[1].mesh.faces[0].uv);
        // expansão determinística
        let flat2 = coll.flatten();
        for (x, y) in flat.iter().zip(flat2.iter()) {
            assert_eq!(x.obj_rnd, y.obj_rnd);
            assert_eq!(x.name, y.name);
            assert_eq!(x.matrix, y.matrix);
        }

        // which=None: rng(name).integers(0, len(sources)) determinístico
        let mut c1 = collection("c1");
        let mut c2 = collection("c2");
        let s1 = instances("auto", &[ma.clone(), mb.clone()], &mats, &mut c1, None).unwrap();
        let s2 = instances("auto", &[ma.clone(), mb.clone()], &mats, &mut c2, None).unwrap();
        assert_eq!(s1.which, s2.which);
        let mut r = Rng::from_str("auto");
        let expect: Vec<usize> = (0..mats.len()).map(|_| r.integers(0, 2)).collect();
        assert_eq!(s1.which, expect);
        assert_eq!(c1.flatten().len(), 4);

        // lista vazia de matrizes → None, nada adicionado
        let mut ce = collection("e");
        assert!(instances("vazio", &[ma.clone()], &[], &mut ce, None).is_none());
        assert!(ce.items.is_empty());
    }

    #[test]
    fn expansao_de_instances_equivale_a_stamp_mb_em_contagens_e_transformacoes() {
        let mut sb = Builder::new("fonte");
        sb.add(
            vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            vec![vec![0, 1, 2, 3]],
            "m",
            Some(vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]]),
            Some(0.4),
            true,
        );
        sb.add(
            vec![[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0]],
            vec![vec![0, 1, 2]],
            "n",
            Some(vec![vec![[0.0, 0.0], [2.0, 0.0], [2.0, 3.0]]]),
            Some(0.6),
            false,
        );
        let src = Arc::new(sb.mesh("fonte"));
        let mats = [
            Mat4::t(2.0, 0.0, 0.0),
            Mat4::t(0.0, 3.0, 0.0).mul(Mat4::r(30.0, 2)),
            Mat4::t(-1.0, -2.0, 4.0).mul(Mat4::s(1.5, 1.5, 1.5)),
        ];
        let mut coll = collection("c");
        let _ = instances("g", &[src.clone()], &mats, &mut coll, None).unwrap();
        let flat = coll.flatten();
        assert_eq!(flat.len(), 3);
        let total_tris: usize = flat.iter().map(|p| p.mesh.ntris()).sum();
        let total_verts: usize = flat.iter().map(|p| p.mesh.verts.len()).sum();
        assert_eq!(total_tris, src.ntris() * 3);
        assert_eq!(total_verts, src.verts.len() * 3);

        let mut stamped = Builder::new("st");
        stamped.stamp_mb(&sb, &mats, false);
        let sm = stamped.build();
        assert_eq!(sm.ntris(), total_tris);
        assert_eq!(sm.verts.len(), total_verts);
        assert_eq!(sm.faces.len(), src.faces.len() * 3);
        for (i, &m) in mats.iter().enumerate() {
            for (v, &base) in src.verts.iter().enumerate() {
                let want = m.point(base);
                let got = sm.verts[i * src.verts.len() + v];
                assert!(vclose(want, got), "v{i} {want:?} != {got:?}");
            }
            for (fi, f) in src.faces.iter().enumerate() {
                let sf = &sm.faces[i * src.faces.len() + fi];
                assert_eq!(sf.uv, f.uv);
                assert_eq!(sf.rnd, f.rnd);
                assert_eq!(sf.smooth, f.smooth);
                assert_eq!(sm.slots[sf.mat as usize], src.slots[f.mat as usize]);
            }
        }
        // malhas fonte não são copiadas: todas as cópias apontam para o mesmo Arc
        assert!(flat.iter().all(|p| Arc::ptr_eq(&p.mesh, &src)));
    }

    #[test]
    fn grid_vazio_e_seg_pequeno_como_o_python() {
        // grid com nu=0 não gera bloco nem consome rnd
        let mut b = Builder::new("grid0");
        b.grid(
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [0.0, 2.0, 0.0],
            0,
            2,
            "m",
            None,
            false,
            true,
            None,
        );
        assert!(b.is_empty());
        assert_eq!(b.ntris(), 0);
        assert_eq!(b.rnd(), Rng::from_str("grid0").random());

        // cyl seg=2: sem clamp para 3 (mesma contagem do kit)
        let mut c = Builder::new("c");
        c.cyl(
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            1.0,
            "m",
            2,
            None,
            true,
            Some(0.5),
            true,
        );
        let cm = c.build();
        assert_eq!(cm.faces.len(), 4, "2 laterais + 2 tampas");
        // ring seg=2: 4 faixas × 2 segmentos = 8 quads
        let mut r = Builder::new("r");
        r.ring([0.0, 0.0, 0.0], 2.0, 1.0, 0.5, "m", 2, None, Some(0.5));
        assert_eq!(r.build().faces.len(), 8);
        // tube seg=2 com bend=0: mesma contagem de anéis do arredondamento normal
        let mut t = Builder::new("t");
        t.tube(
            &[[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 2.0, 0.0]],
            0.1,
            "m",
            2,
            Some(0.0),
            false,
            Some(0.5),
        );
        let tm = t.build();
        // 8 pontos => 7 anéis × 2 segmentos = 14 quads
        assert_eq!(tm.faces.len(), 14);
    }
}
