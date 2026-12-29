//! Object baking: grow a MapSynth material over a whole object, using the object's shape, and
//! bake lighting-like terms into its textures so a cheap shader looks ray-traced.
//!
//! Old games baked light maps: light was traced once, offline, and stored per texel. That
//! freezes the sun. Here we bake what does *not* change when the sun moves, the geometry's
//! view of the sky:
//!
//! * **sky visibility** `V`: the cosine-weighted fraction of the hemisphere that sees sky.
//!   Under a sky of uniform radiance `L`, irradiance is exactly `pi L V`, so `V` is the sky
//!   term of the rendering equation with its occlusion already integrated;
//! * the **bent normal**: the mean unoccluded direction. Sky light arrives from around it, so
//!   shading a coloured sky with it instead of the surface normal picks the right part of the
//!   sky. A cone about it holding fraction `V` of the hemisphere (`cos a = sqrt(1 - V)`)
//!   gives a rough soft sun occlusion for *any* sun direction (the fallback);
//! * a **sun-time map**: the sun never leaves its path across the sky (declination between
//!   the solstices, hour angle through the day), so per texel and season row we bake the
//!   hour angles at which it comes out, is hidden behind something, and goes in (`SunPath`).
//!   The sun then moves at runtime with real cast shadows and contact shadows, soft edges
//!   that slide continuously, and no shadow map;
//! * **bounce**: what the blocked rays see instead of sky (mean albedo, normal, and how lit
//!   those occluders are), so first-bounce light can be added for any sun at shading time.
//!
//! The same per-texel geometry then *drives weathering*, as processes run in object space
//! (not paint): rain catch and runoff along the mesh, drying by sun hours, capillary damp
//! from the soil, dust settling and being washed off, soil splash, moss colonising and growing
//! logistically where it is damp and shaded, and edges worn bright where they stick out.
use crate::bvh::{Bvh, Hit, Ray};
use crate::field::par_rows;
use crate::material::Material;
use crate::mesh::{fbm3, v3, Mesh, V3};
use crate::noise::smooth;

/// Several meshes sharing one BVH: each keeps its own atlas, but all occlude one another.
#[derive(Debug, Clone)]
pub struct Scene {
    /// The objects.
    pub objects: Vec<Mesh>,
    /// First triangle of each object in the BVH's numbering.
    pub offsets: Vec<u32>,
    /// BVH over every triangle.
    pub bvh: Bvh,
}

/// A point on a surface found by a ray or a texel.
#[derive(Debug, Clone, Copy)]
pub struct SurfPt {
    /// Object index.
    pub obj: usize,
    /// Triangle in that object.
    pub tri: usize,
    /// Barycentric weights.
    pub bary: [f32; 3],
    /// Position.
    pub pos: V3,
    /// Smooth (interpolated) normal.
    pub n: V3,
    /// Geometric (face) normal.
    pub gn: V3,
    /// Atlas UV.
    pub uv: [f32; 2],
}

impl Scene {
    /// Build the shared BVH.
    pub fn new(objects: Vec<Mesh>) -> Scene {
        let mut all = Mesh::default();
        let mut offsets = Vec::new();
        for o in &objects {
            offsets.push(all.tris.len() as u32);
            all.append(o);
        }
        let bvh = Bvh::new(&all);
        Scene { objects, offsets, bvh }
    }

    /// Object and local triangle of a global triangle id.
    pub fn locate(&self, tri: u32) -> (usize, usize) {
        let o = self.offsets.partition_point(|&s| s <= tri) - 1;
        (o, (tri - self.offsets[o]) as usize)
    }

    /// Surface point at barycentrics on a local triangle.
    pub fn point(&self, obj: usize, tri: usize, bary: [f32; 3]) -> SurfPt {
        let m = &self.objects[obj];
        let t = m.tris[tri];
        let mut pos = V3::default();
        let mut n = V3::default();
        let mut uv = [0.0f32; 2];
        for k in 0..3 {
            let i = t[k] as usize;
            pos += m.pos[i] * bary[k];
            n += m.nrm[i] * bary[k];
            uv[0] += m.uv[i][0] * bary[k];
            uv[1] += m.uv[i][1] * bary[k];
        }
        SurfPt { obj, tri, bary, pos, n: n.norm(), gn: m.face_n(tri).norm(), uv }
    }

    /// Surface point of a ray hit.
    pub fn hit_point(&self, h: &Hit) -> SurfPt {
        let (o, t) = self.locate(h.tri);
        self.point(o, t, [1.0 - h.u - h.v, h.u, h.v])
    }

    /// Closest hit.
    pub fn trace(&self, r: &Ray, tmax: f32) -> Option<SurfPt> {
        self.bvh.hit(r, tmax).map(|h| self.hit_point(&h))
    }
}

/// Where each atlas texel lands on the object.
#[derive(Debug, Clone)]
pub struct Raster {
    /// Atlas side in texels.
    pub n: usize,
    /// Local triangle per texel (`u32::MAX` = empty).
    pub tri: Vec<u32>,
    /// Barycentrics per texel.
    pub bary: Vec<[f32; 3]>,
}

/// Rasterise an object's triangles into its UV atlas: every texel whose centre falls inside a
/// triangle records that triangle and its barycentrics (the GPU's rasteriser does exactly this
/// with UVs as screen positions).
pub fn raster(m: &Mesh, n: usize) -> Raster {
    let mut tri = vec![u32::MAX; n * n];
    let mut bary = vec![[0.0f32; 3]; n * n];
    let nf = n as f32;
    for (ti, t) in m.tris.iter().enumerate() {
        let p = t.map(|i| [m.uv[i as usize][0] * nf, m.uv[i as usize][1] * nf]);
        let area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
        if area.abs() < 1e-12 {
            continue;
        }
        let x0 = p.iter().map(|q| q[0]).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let x1 = (p.iter().map(|q| q[0]).fold(f32::MIN, f32::max).ceil() as usize).min(n);
        let y0 = p.iter().map(|q| q[1]).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let y1 = (p.iter().map(|q| q[1]).fold(f32::MIN, f32::max).ceil() as usize).min(n);
        let ef = |a: [f32; 2], b: [f32; 2], x: f32, y: f32| (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
        for y in y0..y1 {
            for x in x0..x1 {
                let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
                let w0 = ef(p[1], p[2], cx, cy) / area;
                let w1 = ef(p[2], p[0], cx, cy) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 >= -1e-5 && w1 >= -1e-5 && w2 >= -1e-5 {
                    tri[y * n + x] = ti as u32;
                    bary[y * n + x] = [w0, w1, w2];
                }
            }
        }
    }
    Raster { n, tri, bary }
}

impl Raster {
    /// True where a triangle covers the texel centre.
    #[inline]
    pub fn covered(&self, i: usize) -> bool {
        self.tri[i] != u32::MAX
    }
    /// Fraction of the atlas covered.
    pub fn fill(&self) -> f32 {
        self.tri.iter().filter(|&&t| t != u32::MAX).count() as f32 / self.tri.len() as f32
    }
}

/// Grow covered values into empty texels (`passes` rings), so bilinear filtering across a
/// chart edge reads the chart's own values instead of black.
pub fn dilate<T: Copy + Send + Sync>(data: &mut [T], r: &Raster, passes: usize) {
    let n = r.n;
    let mut valid: Vec<bool> = (0..n * n).map(|i| r.covered(i)).collect();
    for _ in 0..passes {
        let src: Vec<T> = data.to_vec();
        let ok = valid.clone();
        for y in 0..n {
            for x in 0..n {
                let i = y * n + x;
                if ok[i] {
                    continue;
                }
                for (dx, dy) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1), (1, -1), (-1, 1)] {
                    let (xx, yy) = (x as i32 + dx, y as i32 + dy);
                    if xx >= 0 && yy >= 0 && (xx as usize) < n && (yy as usize) < n {
                        let j = yy as usize * n + xx as usize;
                        if ok[j] {
                            data[i] = src[j];
                            valid[i] = true;
                            break;
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Sampling helpers.

/// Hammersley point `i` of `n` with a Cranley-Patterson rotation `(r0, r1)`.
#[inline]
pub fn hammersley(i: u32, n: u32, r0: f32, r1: f32) -> (f32, f32) {
    let a = (i as f32 + 0.5) / n as f32 + r0;
    let b = i.reverse_bits() as f32 / 4_294_967_296.0 + r1;
    (a.fract(), b.fract())
}

/// Cosine-weighted direction about unit `n` from two uniforms (Malley's method: uniform on
/// the disk, lifted to the hemisphere; the pdf is cos/pi, so the plain mean of a visibility
/// test is the cosine-weighted visibility).
#[inline]
pub fn cosine_dir(n: V3, u1: f32, u2: f32) -> V3 {
    let (t, b) = n.basis();
    let r = u1.sqrt();
    let phi = std::f32::consts::TAU * u2;
    (t * (r * phi.cos()) + b * (r * phi.sin()) + n * (1.0 - u1).max(0.0).sqrt()).norm()
}

#[inline]
fn texel_rot(i: usize, salt: u32) -> (f32, f32) {
    let h = crate::rng::hash2(i as i32, (i >> 16) as i32, salt);
    let g = crate::rng::hash2(i as i32 ^ 0x5bd1, (i >> 16) as i32, salt ^ 0x9e37);
    ((h >> 8) as f32 / 16_777_216.0, (g >> 8) as f32 / 16_777_216.0)
}

/// Per texel, for each `SunPath` season row, four hour angles (radians): the sun comes out
/// (`on`), is hidden by something in front between `gap_on` and `gap_off`, and goes in for
/// good (`off`): `[on, off, gap_on, gap_off]` per row. Never lit: `on > off`; no gap:
/// `gap_on > gap_off`.
pub type SunTimes = [f32; 4 * SunPath::SEASONS];

/// The sun's path over the sky at one site. The sun is only ever on this surface (declination
/// between the solstices, hour angle through the day), so the shadow a texel will ever get is
/// a function of two numbers. Over one day a point on an object is lit from when the sun
/// rises above whatever is behind it until it sets behind something else; a point on the
/// ground beside an object is also lit all day except while the object passes in front of
/// the sun. So four times per season row capture nearly every case: baking them (a
/// "sun-time map") lets the sun move at runtime with real cast shadows whose soft edges slide
/// continuously, and no shadow map: a few texture reads and comparisons.
#[derive(Debug, Clone, Copy)]
pub struct SunPath {
    /// Latitude (radians).
    pub lat: f32,
}

impl SunPath {
    /// Coarse hour samples per day (edges are then refined by bisection).
    pub const HOURS: usize = 32;
    /// Declination rows.
    pub const SEASONS: usize = 5;
    /// Declination of each row (radians): winter solstice to summer solstice.
    pub const DECS: [f32; 5] = [-0.408_407, -0.204_204, 0.0, 0.204_204, 0.408_407];
    /// Hour-angle span: -H_MAX ..= H_MAX (radians, 0 = noon).
    pub const H_MAX: f32 = 2.2;
    /// Bisection steps per shadow edge (edge error = span / (HOURS - 1) / 2^steps).
    pub const REFINE: usize = 5;
    /// Penumbra half-width in hour angle (radians): the sun's disk plus filtering.
    pub const SOFT: f32 = 0.012;

    /// Path at latitude `deg`.
    pub fn new(lat_deg: f32) -> SunPath {
        SunPath { lat: lat_deg.to_radians() }
    }

    /// Direction to the sun at declination `dec` and hour angle `h` (radians; north is -z,
    /// east +x; at noon the sun stands in the south, +z, in the northern hemisphere).
    pub fn dir(&self, dec: f32, h: f32) -> V3 {
        let l = self.lat;
        v3(-h.sin() * dec.cos(), l.cos() * h.cos() * dec.cos() + l.sin() * dec.sin(), l.sin() * h.cos() * dec.cos() - l.cos() * dec.sin())
    }

    /// Hour angle of coarse sample `k`.
    pub fn hour(k: usize) -> f32 {
        -Self::H_MAX + 2.0 * Self::H_MAX * k as f32 / (Self::HOURS - 1) as f32
    }

    /// The four times of one season row, given a visibility test; also returns the coarse
    /// samples (direction, lit) for callers that integrate sun exposure.
    pub fn times(&self, dec: f32, lit: &mut dyn FnMut(V3) -> bool) -> ([f32; 4], Vec<(V3, bool)>) {
        let samples: Vec<(V3, bool)> = (0..Self::HOURS)
            .map(|k| {
                let s = self.dir(dec, Self::hour(k));
                (s, s.y > 0.0 && lit(s))
            })
            .collect();
        let Some(first) = samples.iter().position(|x| x.1) else {
            return ([1e3, -1e3, 1e3, -1e3], samples);
        };
        let last = samples.iter().rposition(|x| x.1).unwrap_or(first);
        // Bisect between a dark and a lit hour.
        let edge = |dark: f32, light: f32, lit: &mut dyn FnMut(V3) -> bool| {
            let (mut d, mut l) = (dark, light);
            for _ in 0..Self::REFINE {
                let m = 0.5 * (d + l);
                let s = self.dir(dec, m);
                if s.y > 0.0 && lit(s) {
                    l = m;
                } else {
                    d = m;
                }
            }
            0.5 * (d + l)
        };
        let on = if first == 0 { -Self::H_MAX } else { edge(Self::hour(first - 1), Self::hour(first), lit) };
        let off = if last == Self::HOURS - 1 { Self::H_MAX } else { edge(Self::hour(last + 1), Self::hour(last), lit) };
        // The longest dark run strictly inside the lit span is the gap.
        let (mut best, mut run_start) = ((0usize, 0usize), None);
        for (k, sample) in samples.iter().enumerate().take(last + 1).skip(first) {
            match (sample.1, run_start) {
                (false, None) => run_start = Some(k),
                (true, Some(st)) => {
                    if k - st > best.1 - best.0 {
                        best = (st, k);
                    }
                    run_start = None;
                }
                _ => {}
            }
        }
        let (gon, goff) = if best.1 > best.0 {
            (edge(Self::hour(best.0), Self::hour(best.0 - 1), lit), edge(Self::hour(best.1 - 1), Self::hour(best.1), lit))
        } else {
            (1e3, -1e3)
        };
        ([on, off, gon, goff], samples)
    }

    /// Sun visibility at declination `dec`, hour angle `h` from a texel's times: the times are
    /// interpolated between the two nearest season rows (when both rows have the same shape),
    /// then the lit window minus the gap is evaluated with soft edges.
    pub fn lookup(t: &SunTimes, dec: f32, h: f32) -> f32 {
        let f = ((dec - Self::DECS[0]) / (Self::DECS[1] - Self::DECS[0])).clamp(0.0, (Self::SEASONS - 1) as f32);
        let s0 = (f as usize).min(Self::SEASONS - 2);
        let w = f - s0 as f32;
        let win = |a: f32, b: f32| ((h - a) / (2.0 * Self::SOFT) + 0.5).clamp(0.0, 1.0) * ((b - h) / (2.0 * Self::SOFT) + 0.5).clamp(0.0, 1.0);
        let eval = |r: [f32; 4]| if r[0] <= r[1] { win(r[0], r[1]) * (1.0 - if r[2] <= r[3] { win(r[2], r[3]) } else { 0.0 }) } else { 0.0 };
        let r0 = [t[4 * s0], t[4 * s0 + 1], t[4 * s0 + 2], t[4 * s0 + 3]];
        let r1 = [t[4 * s0 + 4], t[4 * s0 + 5], t[4 * s0 + 6], t[4 * s0 + 7]];
        let same = (r0[0] <= r0[1]) == (r1[0] <= r1[1]) && (r0[2] <= r0[3]) == (r1[2] <= r1[3]);
        if same && r0[0] <= r0[1] {
            eval([0, 1, 2, 3].map(|k| r0[k] + (r1[k] - r0[k]) * w))
        } else {
            eval(r0) * (1.0 - w) + eval(r1) * w
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Geometry terms.

/// Per-texel geometry terms of one object, all in object space.
#[derive(Debug, Clone)]
pub struct Terms {
    /// The raster they were computed on.
    pub raster: Raster,
    /// Position.
    pub pos: Vec<V3>,
    /// Smooth normal.
    pub n: Vec<V3>,
    /// Sky visibility, cosine-weighted, 0..1.
    pub vis: Vec<f32>,
    /// Bent normal (unit).
    pub bent: Vec<V3>,
    /// Mean curvature (1/m, positive convex), at the mesh scale smoothed over a few cm.
    pub curv: Vec<f32>,
    /// Mean distance through the object along inward rays (m).
    pub thick: Vec<f32>,
    /// Sun exposure over the year relative to open flat ground (cosine and shadow included).
    pub sun: Vec<f32>,
    /// Fraction of the year's sun positions that are not blocked (no cosine).
    pub sun_vis: Vec<f32>,
    /// Sun-time map (see `SunPath`).
    pub sun_times: Vec<SunTimes>,
    /// Rain runoff arriving from upslope, 0..1 (log scale).
    pub flow: Vec<f32>,
}

impl Terms {
    /// `n.y`: 1 facing up.
    pub fn up(&self, i: usize) -> f32 {
        self.n[i].y
    }
    /// `-n.z`: 1 facing north (shaded all day in the northern hemisphere).
    pub fn north(&self, i: usize) -> f32 {
        -self.n[i].z
    }
}

/// How the terms are sampled.
#[derive(Debug, Clone, Copy)]
pub struct TermParams {
    /// Atlas side.
    pub n: usize,
    /// Sky rays per texel.
    pub rays: u32,
    /// Inward rays per texel for thickness.
    pub thick_rays: u32,
    /// Latitude (degrees) for the sun path.
    pub lat_deg: f32,
    /// Curvature smoothing passes over the mesh (each ~ one edge length).
    pub curv_smooth: usize,
}

impl Default for TermParams {
    fn default() -> Self {
        TermParams { n: 1024, rays: 64, thick_rays: 16, lat_deg: 50.0, curv_smooth: 12 }
    }
}

/// Mesh-level quantities: welded topology, vertex curvature and rain runoff.
#[derive(Debug, Clone)]
struct VertexTerms {
    curv: Vec<f32>,
    flow: Vec<f32>,
}

fn vertex_terms(scene: &Scene, obj: usize, p: &TermParams) -> VertexTerms {
    let m = &scene.objects[obj];
    let w = m.weld();
    let nv = m.pos.len();
    // Welded adjacency and vertex areas.
    let mut nb: Vec<Vec<u32>> = vec![Vec::new(); nv];
    let mut area = vec![0.0f32; nv];
    for t in 0..m.tris.len() {
        let tr = m.tris[t].map(|i| w[i as usize]);
        let a = 0.5 * m.face_n(t).len() / 3.0;
        for k in 0..3 {
            let (a0, b0) = (tr[k], tr[(k + 1) % 3]);
            area[a0 as usize] += a;
            if !nb[a0 as usize].contains(&b0) {
                nb[a0 as usize].push(b0);
            }
            if !nb[b0 as usize].contains(&a0) {
                nb[b0 as usize].push(a0);
            }
        }
    }
    let roots: Vec<usize> = (0..nv).filter(|&i| w[i] as usize == i).collect();
    // Mean curvature from the umbrella Laplacian: on a sphere of radius R the neighbour
    // centroid sits e^2/(2R) inside the tangent plane, so H = -2 n.(c - p) / mean(e^2).
    let mut curv = vec![0.0f32; nv];
    for &i in &roots {
        if nb[i].is_empty() {
            continue;
        }
        let mut c = V3::default();
        let mut e2 = 0.0;
        for &j in &nb[i] {
            let d = m.pos[j as usize] - m.pos[i];
            c += d;
            e2 += d.dot(d);
        }
        let k = nb[i].len() as f32;
        curv[i] = -2.0 * m.nrm[i].dot(c / k) / (e2 / k).max(1e-12);
        // Open borders (ground edges, the trunk's cut) have one-sided rings: no curvature.
        if nb[i].len() < 4 {
            curv[i] = 0.0;
        }
    }
    // Diffuse it over the surface: weathering feels the shape at the scale of centimetres,
    // not of single triangles.
    for _ in 0..p.curv_smooth {
        let src = curv.clone();
        for &i in &roots {
            if nb[i].is_empty() {
                continue;
            }
            let s: f32 = nb[i].iter().map(|&j| src[j as usize]).sum();
            curv[i] = 0.5 * src[i] + 0.5 * s / nb[i].len() as f32;
        }
    }
    // Rain runoff. Each vertex catches rain on its area, scaled by how much sky it sees and how
    // upward it faces (rain falls mostly vertically, wind drives some onto the sides). Water
    // runs downhill: vertices are visited top-down and pass their water to lower neighbours in
    // proportion to slope^4 (multiple-flow-direction routing, concentrated). On an overhang
    // (normal pointing down) the film detaches and drips off, so flow stops there.
    let mut catch_ = vec![0.0f32; nv];
    let rays = 24u32;
    let vis: Vec<f32> = {
        let mut v = vec![0.0f32; nv];
        par_rows(&mut v, 1, |i, row| {
            if w[i] as usize != i {
                return;
            }
            let n = m.nrm[i];
            let o = m.pos[i] + n * 2e-3;
            let (r0, r1) = texel_rot(i, 0x77);
            let mut s = 0;
            for k in 0..rays {
                let (a, b) = hammersley(k, rays, r0, r1);
                if !scene.bvh.occluded(&Ray { o, d: cosine_dir(n, a, b) }, 1e3) {
                    s += 1;
                }
            }
            row[0] = s as f32 / rays as f32;
        });
        v
    };
    for &i in &roots {
        catch_[i] = area[i] * vis[i] * (0.3 + 0.7 * m.nrm[i].y.max(0.0));
    }
    let mut order = roots.clone();
    order.sort_by(|&a, &b| m.pos[b].y.total_cmp(&m.pos[a].y));
    let mut acc = catch_.clone();
    for &i in &order {
        if m.nrm[i].y < -0.25 {
            continue;
        }
        let mut wsum = 0.0;
        let mut ws: Vec<(u32, f32)> = Vec::new();
        for &j in &nb[i] {
            let d = m.pos[j as usize] - m.pos[i];
            let drop = -d.y;
            if drop > 0.0 {
                let s = (drop / d.len()).powi(4);
                ws.push((j, s));
                wsum += s;
            }
        }
        if wsum > 0.0 {
            for (j, s) in ws {
                acc[j as usize] += acc[i] * s / wsum;
            }
        }
    }
    // Specific flow: water per unit area relative to what the vertex catches itself on open
    // flat ground, on a log scale so a trickle and a stream both register.
    let flow: Vec<f32> = (0..nv)
        .map(|i| {
            let r = w[i] as usize;
            let extra = (acc[r] - catch_[r]).max(0.0) / area[r].max(1e-9);
            ((1.0 + extra).ln() / (1.0 + 400.0f32).ln()).clamp(0.0, 1.0)
        })
        .collect();
    let curv = (0..nv).map(|i| curv[w[i] as usize]).collect();
    VertexTerms { curv, flow }
}

/// Compute every geometry term for object `obj` (occluded by the whole scene).
pub fn terms(scene: &Scene, obj: usize, p: &TermParams) -> Terms {
    let m = &scene.objects[obj];
    let n = p.n;
    let r = raster(m, n);
    let vt = vertex_terms(scene, obj, p);
    let path = SunPath::new(p.lat_deg);
    let sun_norm: f32 = SunPath::DECS.iter().flat_map(|&d| (0..SunPath::HOURS).map(move |k| path.dir(d, SunPath::hour(k)).y.max(0.0))).sum();
    let (lo, hi) = m.bounds();
    let scale = (hi - lo).len().max(0.1);
    let eps = 1e-3 * scale;
    #[derive(Clone, Copy, Default)]
    struct T {
        pos: V3,
        n: V3,
        vis: f32,
        bent: V3,
        curv: f32,
        thick: f32,
        sun: f32,
        sun_vis: f32,
        sun_times: SunTimes,
        flow: f32,
    }
    let mut out = vec![T::default(); n * n];
    par_rows(&mut out, n, |y, row| {
        for (x, o) in row.iter_mut().enumerate() {
            let i = y * n + x;
            if !r.covered(i) {
                continue;
            }
            let ti = r.tri[i] as usize;
            let b = r.bary[i];
            let sp = scene.point(obj, ti, b);
            let tv = m.tris[ti];
            let lerp = |f: &[f32]| (0..3).map(|k| f[tv[k] as usize] * b[k]).sum::<f32>();
            o.pos = sp.pos;
            o.n = sp.n;
            o.curv = lerp(&vt.curv);
            o.flow = lerp(&vt.flow);
            // Offset off the true (flat) triangle, sample about the smooth normal.
            let org = sp.pos + sp.gn * eps;
            let (r0, r1) = texel_rot(i, 0x51);
            let mut seen = 0u32;
            let mut bent = V3::default();
            for k in 0..p.rays {
                let (a, c) = hammersley(k, p.rays, r0, r1);
                let d = cosine_dir(sp.n, a, c);
                if d.dot(sp.gn) <= 0.0 {
                    continue;
                }
                if !scene.bvh.occluded(&Ray { o: org, d }, 1e4) {
                    seen += 1;
                    bent += d;
                }
            }
            o.vis = seen as f32 / p.rays as f32;
            o.bent = if seen > 0 { bent.norm() } else { sp.n };
            // Thickness: walk inward. Rays start just inside and stop at the far wall.
            let inner = sp.pos - sp.gn * eps;
            let mut tsum = 0.0;
            for k in 0..p.thick_rays {
                let (a, c) = hammersley(k, p.thick_rays, r1, r0);
                let d = cosine_dir(-sp.n, a, c);
                tsum += scene.bvh.hit(&Ray { o: inner, d }, 4.0).map_or(4.0, |h| h.t);
            }
            o.thick = tsum / p.thick_rays as f32;
            let mut sun = 0.0;
            let mut sv = 0.0;
            let mut up_count = 0.0f32;
            for (si, &dec) in SunPath::DECS.iter().enumerate() {
                // A face turned away from the sun is in its own shadow: no ray needed.
                let mut lit = |s: V3| s.dot(sp.gn) > 0.0 && !scene.bvh.occluded(&Ray { o: org, d: s }, 1e4);
                let (tt, samples) = path.times(dec, &mut lit);
                o.sun_times[4 * si..4 * si + 4].copy_from_slice(&tt);
                for (s, l) in samples {
                    if s.y > 0.0 {
                        up_count += 1.0;
                        if l {
                            sv += 1.0;
                            sun += sp.n.dot(s).max(0.0);
                        }
                    }
                }
            }
            o.sun = sun / sun_norm.max(1e-6);
            o.sun_vis = sv / up_count.max(1.0);
        }
    });
    macro_rules! take {
        ($f:ident) => {{
            let mut v: Vec<_> = out.iter().map(|t| t.$f).collect();
            dilate(&mut v, &r, 4);
            v
        }};
    }
    Terms {
        pos: take!(pos),
        n: take!(n),
        vis: take!(vis),
        bent: take!(bent),
        curv: take!(curv),
        thick: take!(thick),
        sun: take!(sun),
        sun_vis: take!(sun_vis),
        sun_times: take!(sun_times),
        flow: take!(flow),
        raster: r,
    }
}

// ---------------------------------------------------------------------------------------------
// Triplanar material.

/// A grown MapSynth material ready to be wrapped around any object by triplanar projection:
/// the tile is projected along x, y and z and blended by how squarely the surface faces each
/// axis, so no UVs are needed and the material's real-world scale is kept everywhere.
#[derive(Debug, Clone)]
pub struct Surface {
    /// Texels per side.
    pub n: usize,
    /// Tile size (m).
    pub size_m: f32,
    /// Linear albedo.
    pub albedo: Vec<V3>,
    /// Height (m).
    pub height: Vec<f32>,
    /// Height minus its local mean (m): negative in joints and pits.
    pub cavity: Vec<f32>,
    /// Roughness.
    pub rough: Vec<f32>,
    /// Height gradient (dh/da, dh/db) along the tile axes, dimensionless.
    pub grad: Vec<[f32; 2]>,
}

/// One triplanar sample.
#[derive(Debug, Clone, Copy)]
pub struct Sample {
    /// Linear albedo.
    pub albedo: V3,
    /// Height (m).
    pub height: f32,
    /// Cavity (m).
    pub cavity: f32,
    /// Roughness.
    pub rough: f32,
    /// Bumped normal.
    pub n: V3,
}

impl Surface {
    /// From a grown material.
    pub fn new(m: &Material) -> Surface {
        let n = m.n;
        let texel = m.size_m / n as f32;
        let h = &m.height;
        let cav = h.cavity((n / 64).max(2));
        let grad = (0..n * n)
            .map(|i| {
                let (x, y) = ((i % n) as i32, (i / n) as i32);
                // a along +x of the image, b along -y (up the image).
                [(h.at(x + 1, y) - h.at(x - 1, y)) / (2.0 * texel), (h.at(x, y - 1) - h.at(x, y + 1)) / (2.0 * texel)]
            })
            .collect();
        Surface {
            n,
            size_m: m.size_m,
            albedo: m.albedo.iter().map(|&c| V3::from_arr(c)).collect(),
            height: h.d.clone(),
            cavity: cav.d,
            rough: m.rough.d.clone(),
            grad,
        }
    }

    #[inline]
    fn taps(&self, a: f32, b: f32) -> [(usize, f32); 4] {
        let nf = self.n as f32;
        let x = a / self.size_m * nf - 0.5;
        let y = -b / self.size_m * nf - 0.5;
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let n = self.n as i32;
        let (xi, yi) = (x0 as i32, y0 as i32);
        let id = |dx: i32, dy: i32| ((yi + dy).rem_euclid(n) * n + (xi + dx).rem_euclid(n)) as usize;
        [(id(0, 0), (1.0 - fx) * (1.0 - fy)), (id(1, 0), fx * (1.0 - fy)), (id(0, 1), (1.0 - fx) * fy), (id(1, 1), fx * fy)]
    }

    /// Triplanar sample at object-space `p` with smooth normal `n`.
    pub fn sample(&self, p: V3, n: V3) -> Sample {
        let mut w = [n.x.abs(), n.y.abs(), n.z.abs()].map(|v| v.powi(4));
        let s = w[0] + w[1] + w[2];
        w = w.map(|v| v / s);
        // Projection planes: (a, b) world axes per dominant axis. Offsets decorrelate tiles.
        let planes = [(p.z + 0.37, p.y, v3(0.0, 0.0, 1.0), v3(0.0, 1.0, 0.0)), (p.x, p.z + 0.61, v3(1.0, 0.0, 0.0), v3(0.0, 0.0, 1.0)), (p.x + 0.23, p.y + 0.11, v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0))];
        let mut albedo = V3::default();
        let (mut height, mut cavity, mut rough) = (0.0, 0.0, 0.0);
        let mut g = V3::default();
        for (k, &(a, b, ta, tb)) in planes.iter().enumerate() {
            if w[k] < 1e-3 {
                continue;
            }
            for (i, wt) in self.taps(a, b) {
                let ww = wt * w[k];
                albedo += self.albedo[i] * ww;
                height += self.height[i] * ww;
                cavity += self.cavity[i] * ww;
                rough += self.rough[i] * ww;
                g += (ta * self.grad[i][0] + tb * self.grad[i][1]) * ww;
            }
        }
        // Bump: the surface displaced by h along n tilts against the tangential height gradient.
        let gt = g - n * g.dot(n);
        Sample { albedo, height, cavity, rough, n: (n - gt).norm() }
    }
}

// ---------------------------------------------------------------------------------------------
// Weathering.

/// How strongly each weathering process acts. Rates are relative; each result is the
/// steady state or the logistic outcome after `years`.
#[derive(Debug, Clone)]
pub struct Weathering {
    /// Seed for colonisation and dust patchiness.
    pub seed: u64,
    /// Years of exposure (moss growth time).
    pub years: f32,
    /// Moss growth rate per year at ideal damp shade.
    pub moss_rate: f32,
    /// Moss colour (linear).
    pub moss_col: V3,
    /// Dirt / soil colour (linear).
    pub dirt_col: V3,
    /// Edge wear strength (0 turns it off, e.g. for bark).
    pub edge_wear: f32,
    /// Curvature (1/m) at which an edge counts as fully sharp.
    pub edge_curv: f32,
    /// How much a dark runoff film (minerals, algae) stains the streaks.
    pub streak: f32,
    /// Height (m) over which soil splash and capillary damp fade.
    pub splash_h: f32,
    /// How much runoff from upslope wets a texel, relative to direct rain.
    pub runoff: f32,
}

impl Weathering {
    /// Settings for a boulder in a temperate wood.
    pub fn rock(seed: u64) -> Weathering {
        Weathering {
            seed,
            years: 30.0,
            moss_rate: 0.45,
            moss_col: v3(0.050, 0.070, 0.022),
            dirt_col: v3(0.060, 0.045, 0.030),
            edge_wear: 1.0,
            edge_curv: 9.0,
            streak: 0.35,
            splash_h: 0.22,
            runoff: 1.6,
        }
    }
    /// Settings for a tree trunk (no edge wear; moss climbs the damp north foot).
    pub fn bark(seed: u64) -> Weathering {
        Weathering { edge_wear: 0.0, streak: 0.2, moss_rate: 0.5, splash_h: 0.3, runoff: 0.5, ..Weathering::rock(seed) }
    }
}

/// Process outputs per texel, kept for inspection.
#[derive(Debug, Clone)]
pub struct Cover {
    /// Moisture 0..1.
    pub damp: Vec<f32>,
    /// Dirt cover 0..1.
    pub dirt: Vec<f32>,
    /// Moss cover 0..1.
    pub moss: Vec<f32>,
    /// Edge wear 0..1.
    pub wear: Vec<f32>,
}

/// The baked object: every map shares the object's atlas.
#[derive(Debug, Clone)]
pub struct Baked {
    /// Atlas side.
    pub n: usize,
    /// Linear albedo.
    pub albedo: Vec<V3>,
    /// Object-space normal (unit).
    pub normal: Vec<V3>,
    /// Roughness.
    pub rough: Vec<f32>,
    /// Sky visibility.
    pub vis: Vec<f32>,
    /// Bent normal.
    pub bent: Vec<V3>,
    /// Bounce: mean albedo of what blocks the sky.
    pub occ_albedo: Vec<V3>,
    /// Bounce: mean (unnormalised) normal of what blocks the sky.
    pub occ_n: Vec<V3>,
    /// Bounce: mean sky visibility of the occluders.
    pub occ_vis: Vec<f32>,
    /// Bounce: mean fraction of the year's sun positions that reach the occluders.
    pub occ_sun: Vec<f32>,
    /// Sun-time map (see `SunPath`).
    pub sun_times: Vec<SunTimes>,
    /// The weathering covers.
    pub cover: Cover,
}

/// Run the weathering processes on an object and composite the material.
/// With `w = None` the plain material is baked (same maps, no weathering).
pub fn weather(t: &Terms, surf: &Surface, w: Option<&Weathering>) -> Baked {
    let n = t.raster.n;
    let len = n * n;
    #[derive(Clone, Copy, Default)]
    struct Px {
        albedo: V3,
        normal: V3,
        rough: f32,
        damp: f32,
        dirt: f32,
        moss: f32,
        wear: f32,
    }
    let mut px = vec![Px::default(); len];
    par_rows(&mut px, n, |y, row| {
        for (x, o) in row.iter_mut().enumerate() {
            if let Some(v) = weather_texel(t, surf, w, y * n + x) {
                *o = Px { albedo: v.0, normal: v.1, rough: v.2, damp: v.3, dirt: v.4, moss: v.5, wear: v.6 };
            }
        }
    });
    let mut albedo: Vec<V3> = px.iter().map(|p| p.albedo).collect();
    let mut normal: Vec<V3> = px.iter().map(|p| p.normal).collect();
    let mut rough: Vec<f32> = px.iter().map(|p| p.rough).collect();
    let mut damp: Vec<f32> = px.iter().map(|p| p.damp).collect();
    let mut dirt: Vec<f32> = px.iter().map(|p| p.dirt).collect();
    let mut moss: Vec<f32> = px.iter().map(|p| p.moss).collect();
    let mut wear: Vec<f32> = px.iter().map(|p| p.wear).collect();
    let r = &t.raster;
    for f in [&mut rough, &mut damp, &mut dirt, &mut moss, &mut wear] {
        dilate(f, r, 4);
    }
    dilate(&mut albedo, r, 4);
    dilate(&mut normal, r, 4);
    Baked {
        n,
        albedo,
        normal,
        rough,
        vis: t.vis.clone(),
        bent: t.bent.clone(),
        occ_albedo: vec![V3::default(); len],
        occ_n: vec![V3::default(); len],
        occ_vis: vec![0.0; len],
        occ_sun: vec![0.0; len],
        sun_times: t.sun_times.clone(),
        cover: Cover { damp, dirt, moss, wear },
    }
}

/// One texel of `weather`: (albedo, normal, roughness, damp, dirt, moss, wear).
#[allow(clippy::type_complexity)]
fn weather_texel(t: &Terms, surf: &Surface, w: Option<&Weathering>, i: usize) -> Option<(V3, V3, f32, f32, f32, f32, f32)> {
    if t.n[i] == V3::default() {
        return None;
    }
    let (p, nn) = (t.pos[i], t.n[i]);
    let s = surf.sample(p, nn);
    let Some(w) = w else {
        return Some((s.albedo, s.n, s.rough, 0.0, 0.0, 0.0, 0.0));
    };
    let seed = w.seed as u32;
    let up = nn.y;
    let north = -nn.z;
    let v = t.vis[i];
    let h = p.y.max(0.0);
    let concave = smooth(0.0, w.edge_curv, -t.curv[i]);
    let convex = smooth(0.25 * w.edge_curv, w.edge_curv, t.curv[i]);
    // Micro: the material's own joints and pits (cavity < 0) trap grit and hold water.
    let pit = smooth(0.0, 0.004, -s.cavity);
    let bump = smooth(0.0, 0.004, s.cavity);
    // Water balance. Wetting: rain caught (sky-exposed, upward), runoff arriving from
    // upslope, and capillary rise from damp soil near the ground. Drying: sun (the year's
    // sun hours on this texel) and air movement (open sky). Steady-state moisture is
    // wetting / (wetting + drying).
    let rain = v * (0.3 + 0.7 * up.max(0.0));
    let runoff = w.runoff * t.flow[i];
    let wick = 1.4 * (-h / (0.6 * w.splash_h)).exp();
    let wet = 2.0 * rain + runoff + wick + 0.25 * pit;
    let dry = 0.3 + 1.2 * t.sun[i] + 0.2 * v;
    let m = wet / (wet + dry);
    // Dirt: dust falls on upward faces, soil is splashed onto the foot by rain, sediment
    // drops where runoff slows in hollows; rain and runoff on open convex faces wash it
    // away. Steady state again.
    let dust = 0.25 * up.max(0.0) * (0.5 + 0.5 * (1.0 + fbm3(p, 3.0, 3, 0.6, seed ^ 0xD5)));
    let splash = 1.3 * (-h / w.splash_h).exp() * (0.3 + 0.7 * v);
    let sediment = 0.9 * t.flow[i] * concave + 0.6 * pit + 0.5 * (1.0 - v) * concave;
    let wash = 0.25 + 0.9 * rain * (1.0 - concave) + 0.8 * t.flow[i] * (1.0 - concave) + 0.6 * convex;
    let dep = dust + splash + sediment;
    let d = smooth(0.25, 0.85, dep / (dep + wash));
    // Edge wear: what sticks out gets knocked and abraded (and loses its weathering rind),
    // more so where the rock is thin (a ridge or a corner).
    let thin = smooth(0.6, 0.08, t.thick[i]);
    let e = w.edge_wear * smooth(0.25, 0.9, convex * (0.6 + 0.4 * thin) + 0.35 * bump * convex);
    // Moss: spores land everywhere but patchily; colonies grow logistically at a rate set
    // by moisture and by light (needs diffuse sky light, dries out in direct sun), and
    // faster on faces that hold water and debris. Worn edges are scraped clean.
    let light = smooth(0.08, 0.45, v) * (1.0 - 0.8 * smooth(0.25, 0.9, t.sun[i]));
    let rate = w.moss_rate * (0.6 + 0.8 * pit) * smooth(0.35, 0.65, m) * light * (0.45 + 0.55 * (up + 0.3).clamp(0.0, 1.0)) * (0.7 + 0.3 * north.max(0.0));
    let c0 = 0.004 * (2.8 * fbm3(p, 2.5, 5, 0.55, seed ^ 0x3055)).exp();
    let cover = 1.0 / (1.0 + (1.0 / c0 - 1.0) * (-rate * w.years).exp());
    // Cushions: the edge of a colony is ragged at the scale of single cushions.
    let rag = 0.15 * fbm3(p, 40.0, 2, 0.6, seed ^ 0x2A);
    let mo = smooth(0.2, 0.75, cover + rag) * (1.0 - e) * (1.0 - 0.5 * d);
    // Composite: weathering rind darkens and browns exposed rock, wear exposes fresh rock,
    // runoff films stain streaks, dirt and moss cover, damp darkens and glosses.
    let mut c = s.albedo;
    let rind = 0.12 * (1.0 - e);
    c = c * (1.0 - rind);
    c = c * (1.0 + 0.45 * e);
    c = c * (1.0 - w.streak * smooth(0.15, 0.7, t.flow[i]) * (1.0 - e));
    let dn = 0.8 + 0.4 * (0.5 + 0.5 * fbm3(p, 12.0, 3, 0.6, seed ^ 0xD1));
    c = c.lerp(w.dirt_col * dn, d * (1.0 - e));
    // Cushion shading and older, browner moss where it dries more often.
    let mtone = 0.55 + 0.9 * (0.5 + 0.5 * fbm3(p, 60.0, 3, 0.8, seed ^ 0x0E)) * (0.75 + 0.25 * fbm3(p, 8.0, 2, 0.5, seed ^ 0x0F));
    let mcol = w.moss_col.lerp(v3(0.085, 0.080, 0.035), smooth(0.2, 0.8, t.sun[i]) * 0.7 + 0.3 * smooth(0.6, 0.3, m)) * mtone;
    c = c.lerp(mcol, mo);
    let wetness = smooth(0.45, 0.8, m) * (1.0 - mo);
    c = c * (1.0 - 0.28 * wetness);
    let albedo = v3(c.x.clamp(0.0, 1.0), c.y.clamp(0.0, 1.0), c.z.clamp(0.0, 1.0));
    // Moss and dirt fill the relief: blend the bumped normal back toward the smooth one.
    let fill = (0.7 * mo + 0.4 * d).min(0.9);
    let normal = s.n.lerp(nn, fill).norm();
    let rough = (s.rough * (1.0 - 0.35 * wetness) * (1.0 - 0.15 * e)).lerp_f(0.92, mo).lerp_f(0.85, d * 0.6);
    Some((albedo, normal, rough, m, d, mo, e))
}

trait LerpF {
    fn lerp_f(self, b: f32, t: f32) -> f32;
}
impl LerpF for f32 {
    #[inline]
    fn lerp_f(self, b: f32, t: f32) -> f32 {
        self + (b - self) * t
    }
}

/// What a texel's blocked rays see, for first-bounce light: `look(obj, point)` returns the
/// occluder's (albedo, sky visibility, sun visibility). Fills the bounce maps of `b`.
pub fn bake_bounce(scene: &Scene, obj: usize, t: &Terms, b: &mut Baked, rays: u32, look: &(dyn Fn(&SurfPt) -> (V3, f32, f32) + Sync)) {
    let n = t.raster.n;
    #[derive(Clone, Copy, Default)]
    struct O {
        a: V3,
        nn: V3,
        v: f32,
        s: f32,
    }
    let mut out = vec![O::default(); n * n];
    let (lo, hi) = scene.objects[obj].bounds();
    let eps = 1e-3 * (hi - lo).len().max(0.1);
    par_rows(&mut out, n, |y, row| {
        for (x, o) in row.iter_mut().enumerate() {
            let i = y * n + x;
            if !t.raster.covered(i) {
                continue;
            }
            let sp = scene.point(obj, t.raster.tri[i] as usize, t.raster.bary[i]);
            let org = sp.pos + sp.gn * eps;
            let (r0, r1) = texel_rot(i, 0xB0);
            let mut cnt = 0.0;
            for k in 0..rays {
                let (a, c) = hammersley(k, rays, r0, r1);
                let d = cosine_dir(sp.n, a, c);
                if d.dot(sp.gn) <= 0.0 {
                    continue;
                }
                if let Some(h) = scene.bvh.hit(&Ray { o: org, d }, 1e4) {
                    let hp = scene.hit_point(&h);
                    // Back faces (inside a crack) reflect nothing useful: count them dark.
                    let facing = hp.gn.dot(d) < 0.0;
                    let (al, v, s) = if facing { look(&hp) } else { (V3::default(), 0.0, 0.0) };
                    o.a += al;
                    o.nn += hp.n;
                    o.v += v;
                    o.s += s;
                    cnt += 1.0;
                }
            }
            if cnt > 0.0 {
                o.a = o.a / cnt;
                o.nn = o.nn / cnt;
                o.v /= cnt;
                o.s /= cnt;
            }
        }
    });
    let r = &t.raster;
    let mut a: Vec<V3> = out.iter().map(|o| o.a).collect();
    let mut nn: Vec<V3> = out.iter().map(|o| o.nn).collect();
    let mut v: Vec<f32> = out.iter().map(|o| o.v).collect();
    let mut s: Vec<f32> = out.iter().map(|o| o.s).collect();
    dilate(&mut a, r, 4);
    dilate(&mut nn, r, 4);
    dilate(&mut v, r, 4);
    dilate(&mut s, r, 4);
    b.occ_albedo = a;
    b.occ_n = nn;
    b.occ_vis = v;
    b.occ_sun = s;
}

/// Bilinear lookup of an atlas map at `uv` (clamped).
pub fn sample_map<T: Copy + Default + std::ops::Add<Output = T> + std::ops::Mul<f32, Output = T>>(m: &[T], n: usize, uv: [f32; 2]) -> T {
    let x = (uv[0] * n as f32 - 0.5).clamp(0.0, n as f32 - 1.001);
    let y = (uv[1] * n as f32 - 0.5).clamp(0.0, n as f32 - 1.001);
    let (x0, y0) = (x as usize, y as usize);
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let (x1, y1) = ((x0 + 1).min(n - 1), (y0 + 1).min(n - 1));
    m[y0 * n + x0] * ((1.0 - fx) * (1.0 - fy)) + m[y0 * n + x1] * (fx * (1.0 - fy)) + m[y1 * n + x0] * ((1.0 - fx) * fy) + m[y1 * n + x1] * (fx * fy)
}

/// Sun visibility from the sun-time map at `uv` for a sun at declination `dec`, hour angle
/// `h`: each of the 4 nearest texels is evaluated, then blended bilinearly.
pub fn sample_sun(times: &[SunTimes], n: usize, uv: [f32; 2], dec: f32, h: f32) -> f32 {
    let x = (uv[0] * n as f32 - 0.5).clamp(0.0, n as f32 - 1.001);
    let y = (uv[1] * n as f32 - 0.5).clamp(0.0, n as f32 - 1.001);
    let (x0, y0) = (x as usize, y as usize);
    let (tx, ty) = (x - x0 as f32, y - y0 as f32);
    let (x1, y1) = ((x0 + 1).min(n - 1), (y0 + 1).min(n - 1));
    let v = |xx: usize, yy: usize| SunPath::lookup(&times[yy * n + xx], dec, h);
    (v(x0, y0) * (1.0 - tx) + v(x1, y0) * tx) * (1.0 - ty) + (v(x0, y1) * (1.0 - tx) + v(x1, y1) * tx) * ty
}

/// Encode helpers for writing maps.
pub mod png {
    use super::*;
    use crate::material::to_srgb;
    /// sRGB colour map.
    pub fn colour(m: &[V3], n: usize, path: &std::path::Path) -> image::ImageResult<()> {
        image::RgbImage::from_fn(n as u32, n as u32, |x, y| {
            let c = m[y as usize * n + x as usize];
            image::Rgb(c.arr().map(|v| (to_srgb(v) * 255.0 + 0.5) as u8))
        })
        .save(path)
    }
    /// Unit vectors as 0.5 n + 0.5.
    pub fn vector(m: &[V3], n: usize, path: &std::path::Path) -> image::ImageResult<()> {
        image::RgbImage::from_fn(n as u32, n as u32, |x, y| {
            let c = m[y as usize * n + x as usize];
            image::Rgb(c.arr().map(|v| ((v * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0 + 0.5) as u8))
        })
        .save(path)
    }
    /// Scalar 0..1.
    pub fn scalar(m: &[f32], n: usize, path: &std::path::Path) -> image::ImageResult<()> {
        image::GrayImage::from_fn(n as u32, n as u32, |x, y| image::Luma([(m[y as usize * n + x as usize].clamp(0.0, 1.0) * 255.0 + 0.5) as u8])).save(path)
    }
    /// Visibility map: RGB bent normal, A sky visibility.
    pub fn visibility(bent: &[V3], vis: &[f32], n: usize, path: &std::path::Path) -> image::ImageResult<()> {
        image::RgbaImage::from_fn(n as u32, n as u32, |x, y| {
            let i = y as usize * n + x as usize;
            let c = bent[i].arr().map(|v| ((v * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            image::Rgba([c[0], c[1], c[2], (vis[i].clamp(0.0, 1.0) * 255.0 + 0.5) as u8])
        })
        .save(path)
    }
}

impl Baked {
    /// Write the maps: `<stem>_albedo.png`, `_normal_os.png` (object space), `_rough.png`,
    /// `_vis.png` (RGB bent normal, A sky visibility), `_bounce.png` (RGB occluder albedo,
    /// A occluder sky visibility), `_suntimes0..4.png` (sun-time map), `_moss`, `_dirt`,
    /// `_damp`, `_wear` masks.
    pub fn write(&self, dir: &std::path::Path, stem: &str) -> image::ImageResult<()> {
        let n = self.n;
        let p = |s: &str| dir.join(format!("{stem}_{s}.png"));
        png::colour(&self.albedo, n, &p("albedo"))?;
        png::vector(&self.normal, n, &p("normal_os"))?;
        png::scalar(&self.rough, n, &p("rough"))?;
        png::visibility(&self.bent, &self.vis, n, &p("vis"))?;
        image::RgbaImage::from_fn(n as u32, n as u32, |x, y| {
            let i = y as usize * n + x as usize;
            let c = self.occ_albedo[i].arr().map(|v| (crate::material::to_srgb(v) * 255.0 + 0.5) as u8);
            image::Rgba([c[0], c[1], c[2], (self.occ_vis[i].clamp(0.0, 1.0) * 255.0 + 0.5) as u8])
        })
        .save(p("bounce"))?;
        png::scalar(&self.cover.moss, n, &p("moss"))?;
        // Sun-time map: one RGBA8 image per season row, (on, off, gap_on, gap_off) as hour
        // angles mapped to 0..255 over the path's span (never lit / no gap: 255, 0).
        let q = |v: f32| (((v + SunPath::H_MAX) / (2.0 * SunPath::H_MAX)).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        for row in 0..SunPath::SEASONS {
            image::RgbaImage::from_fn(n as u32, n as u32, |x, y| {
                let t = &self.sun_times[y as usize * n + x as usize];
                image::Rgba([0, 1, 2, 3].map(|k| q(t[4 * row + k])))
            })
            .save(p(&format!("suntimes{row}")))?;
        }
        png::scalar(&self.cover.dirt, n, &p("dirt"))?;
        png::scalar(&self.cover.damp, n, &p("damp"))?;
        png::scalar(&self.cover.wear, n, &p("wear"))?;
        Ok(())
    }
}
