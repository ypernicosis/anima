//! Events in, regrown patch out.
//!
//! A game knows *where* something happened to the ground (a tyre slid, a boot stepped, a wave
//! splashed); MapSynth knows *what that does to the surface*. A [`Surface`] is a grown ground
//! material plus the physical state of every texel. [`Surface::apply`] changes that state the
//! way the event changes real soil, [`Surface::advance`] lets time pass, and
//! [`Surface::bake`] re-bakes only the texels whose state changed and returns the rectangles to
//! upload.
//!
//! # State per texel
//!
//! All state is a change relative to the grown material, so a fresh surface bakes to exactly
//! the material the preset grows.
//!
//! | field | meaning |
//! |---|---|
//! | `dz` | soil displaced up or down (m) |
//! | `moist` | extra water held in the top soil layer, 0 = as grown .. 1 = saturated |
//! | `water` | water standing above the soil (m) |
//! | `stand` | how upright living plants are, 0 flat .. 1 upright |
//! | `mud` | cover of a mud coat 0..1, `mud_wet` its wetness 0 dry .. 1 fresh |
//! | `compact` | compaction 0..1 (raised density, closed pores) |
//! | `disturb` | how much of the litter and plant cover was churned under or buried 0..1 |
//!
//! # The physics
//!
//! * **Sinkage** follows Bekker's pressure-sinkage law with exponent 1: `z = p / k`. The
//!   modulus `k` falls as the soil gets wetter (water films lubricate the grains) and rises
//!   as it is compacted, so a second pass sinks less than the first and mud takes deep prints.
//! * **Ruts** are plastic flow: soil under the tyre is pushed sideways and up into berms. The
//!   berm volume is set equal to the rut volume, so the sum of `dz` stays zero. A rolling tyre
//!   presses its tread lugs in; a sliding one smears them into streaks along the path, digs
//!   deeper and throws up lumpy clods.
//! * **Footprints**: dry soil has air in its pores, so most of the sole's volume is lost to
//!   compaction (density rises, mass is kept); saturated soil cannot compress, so the volume is
//!   pushed out into a rim. The share follows the moisture.
//! * **Water**: the top soil layer stores [`SoilParams::store_mm`] of water. Rain and splashes
//!   fill it first; compacted soil takes water in slowly, so the excess runs off over the
//!   surface (virtual-pipe flow) and gathers in the lowest spots: ruts and footprints.
//! * **Drying**: standing water and the soil surface lose water at a constant evaporation rate
//!   (stage-one drying). A splash or wet patch holds less water near its edge, so it dries from
//!   the edges inward, while capillary wicking spreads water sideways (a diffusion).
//! * **Recovery**: flattened grass stands back up with a time constant of hours unless it was
//!   torn or buried; steep rut walls slump towards the soil's angle of repose (lower when wet);
//!   mud coats dry, which makes them lighter and rougher. Compaction does not recover (that
//!   takes frost and roots, over seasons).
//!
//! # Baking and dirty rectangles
//!
//! The surface is split into 32-texel tiles. Every state change marks the tiles under the
//! changed texels plus a one-texel border (normals use the neighbours' heights). `bake`
//! recomputes only those tiles and returns them merged into rectangles in texel coordinates
//! (never crossing the tile edge: an event over the edge returns rectangles on both sides,
//! the material keeps tiling).
use crate::ab::Layers;
use crate::field::{par_rows, Field};
use crate::ground::{self, Top};
use crate::material::{to_srgb, Material};
use crate::noise::{fbm, lerp, lerp3, smooth};
use crate::preset::{Engine, Preset};
use crate::rng::{hashf, Rng};
use std::f32::consts::{PI, TAU};

/// Tile side used for dirty tracking (texels).
pub const TILE: usize = 32;

/// Gravity (m/s^2).
const G: f32 = 9.81;

/// Soil and weather numbers. Defaults describe a loamy topsoil on a mild, still day.
#[derive(Debug, Clone)]
pub struct SoilParams {
    /// Bekker sinkage modulus of dry soil, Pa per metre of sinkage.
    pub stiffness: f32,
    /// Share of the stiffness lost when saturated (0..1).
    pub wet_softening: f32,
    /// Stiffness gained when fully compacted (multiplier minus one).
    pub compact_stiffening: f32,
    /// Deepest sinkage of one event (m): below that the soil carries the load (hard pan).
    pub max_sink: f32,
    /// Water the top soil layer holds when saturated (mm): ~20 mm deep at 40% porosity.
    pub store_mm: f32,
    /// Saturation below which the layer no longer drains downwards (field capacity).
    pub field_capacity: f32,
    /// Downward drainage of a saturated layer into the subsoil (mm/h).
    pub drain_mm_h: f32,
    /// Infiltration from standing water into unsaturated, uncompacted soil (mm/h).
    pub infil_mm_h: f32,
    /// Evaporation from wet surfaces (mm/h).
    pub evap_mm_h: f32,
    /// Capillary wicking diffusivity along the surface (m^2/s).
    pub wick: f32,
    /// Angle of repose of dry soil (degrees); wet soil slumps at half the slope.
    pub repose_deg: f32,
    /// Time for flattened grass to recover 63% of the way (hours).
    pub grass_tau_h: f32,
    /// Time for a thin mud coat to dry 63% of the way on dry ground (hours).
    pub mud_tau_h: f32,
}

impl Default for SoilParams {
    fn default() -> Self {
        SoilParams {
            stiffness: 6.0e6,
            wet_softening: 0.8,
            compact_stiffening: 3.0,
            max_sink: 0.15,
            store_mm: 8.0,
            field_capacity: 0.55,
            drain_mm_h: 1.0,
            infil_mm_h: 6.0,
            evap_mm_h: 0.25,
            wick: 2.0e-8,
            repose_deg: 38.0,
            grass_tau_h: 3.0,
            mud_tau_h: 1.5,
        }
    }
}

/// Something that happened to the ground. Positions are metres in tile space (x right, y down
/// the texture rows, origin at the top-left texel corner); everything wraps around the tile.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// A tyre rolled or slid along `path`.
    TyreSlide {
        /// Centre line of the contact patch (m).
        path: Vec<[f32; 2]>,
        /// Tread width (m), e.g. 0.2 for a car.
        width: f32,
        /// Wheel load (N), e.g. 3500 for a car wheel.
        load: f32,
        /// 0 = pure rolling .. 1 = fully sliding (locked or skidding).
        slip: f32,
    },
    /// A boot stood on the ground.
    Footstep {
        /// Centre of the print (m).
        pos: [f32; 2],
        /// Direction the toes point (radians; 0 = +x, pi/2 = +y).
        heading: f32,
        /// Sole length (m), e.g. 0.28.
        size: f32,
        /// Body mass on this foot (kg).
        weight: f32,
    },
    /// Water thrown onto the ground (a wheel through a puddle, a wave).
    Splash {
        /// Centre (m).
        pos: [f32; 2],
        /// Radius of the main sheet (m); droplets reach ~1.7x further.
        radius: f32,
        /// Water depth delivered at the centre (mm).
        water: f32,
        /// Share of mud in the water 0 (clear) .. 1 (liquid mud).
        mud: f32,
    },
    /// Rain over the whole tile.
    Rain {
        /// Depth of rain (mm).
        mm: f32,
    },
    /// A bowl dug or blasted out (spade, hoof scrape, shell), spoil thrown around it.
    Dig {
        /// Centre (m).
        pos: [f32; 2],
        /// Crater radius (m).
        radius: f32,
        /// Crater depth (m).
        depth: f32,
    },
}

/// A rectangle of texels, `x..x + w` by `y..y + h`, inside the tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    /// Left texel.
    pub x: usize,
    /// Top texel.
    pub y: usize,
    /// Width in texels.
    pub w: usize,
    /// Height in texels.
    pub h: usize,
}

impl Rect {
    /// Does the rectangle hold texel (x, y)?
    pub fn contains(&self, x: usize, y: usize) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    /// Texel count.
    pub fn area(&self) -> usize {
        self.w * self.h
    }
}

/// Process state of every texel (row-major, `n * n` each). See the module docs.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    /// Soil displaced up (+) or down (-), metres.
    pub dz: Vec<f32>,
    /// Extra water in the top soil layer, 0..1 of its store.
    pub moist: Vec<f32>,
    /// Standing water depth, metres.
    pub water: Vec<f32>,
    /// Plants upright 1 .. flat 0.
    pub stand: Vec<f32>,
    /// Mud coat cover 0..1.
    pub mud: Vec<f32>,
    /// Mud coat wetness 0 dry .. 1 fresh.
    pub mud_wet: Vec<f32>,
    /// Compaction 0..1.
    pub compact: Vec<f32>,
    /// Litter and plants churned under or buried 0..1.
    pub disturb: Vec<f32>,
}

impl State {
    fn new(len: usize) -> State {
        let z = vec![0.0; len];
        State { dz: z.clone(), moist: z.clone(), water: z.clone(), stand: vec![1.0; len], mud: z.clone(), mud_wet: z.clone(), compact: z.clone(), disturb: z }
    }
    fn differs(&self, o: &State, i: usize) -> bool {
        self.dz[i] != o.dz[i]
            || self.moist[i] != o.moist[i]
            || self.water[i] != o.water[i]
            || self.stand[i] != o.stand[i]
            || self.mud[i] != o.mud[i]
            || self.mud_wet[i] != o.mud_wet[i]
            || self.compact[i] != o.compact[i]
            || self.disturb[i] != o.disturb[i]
    }
}

/// A grown material that events reshape. See the module docs.
#[derive(Debug, Clone)]
pub struct Surface {
    /// Side in texels.
    pub n: usize,
    /// Tile size in metres.
    pub size_m: f32,
    /// Soil and weather numbers (change them freely between events).
    pub params: SoilParams,
    base: Material,
    detail: Vec<f32>,
    hard: Vec<f32>,
    plant: Vec<bool>,
    soil_col: [f32; 3],
    st: State,
    albedo: Vec<[f32; 3]>,
    normal: Vec<[f32; 3]>,
    rough: Vec<f32>,
    height: Vec<f32>,
    tiles: usize,
    dirty: Vec<bool>,
    events: u64,
    clock: f64,
    /// Seconds of wicking not yet applied (small `advance` steps add up).
    wick_t: f32,
    /// Seconds since standing water was last routed downhill.
    flow_t: f32,
}

/// Thickness of a full mud coat (m).
const MUD_T: f32 = 0.0008;
/// Height of fresh clods on churned soil (m).
const CLOD: f32 = 0.0015;

/// Stable 32-bit hash of an event, so random details (droplets, clods) repeat exactly.
fn event_seed(e: &Event, count: u64) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ count;
    let mut eat = |v: f32| {
        h ^= v.to_bits() as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    };
    match e {
        Event::TyreSlide { path, width, load, slip } => {
            path.iter().flatten().for_each(|&v| eat(v));
            [*width, *load, *slip].into_iter().for_each(&mut eat);
        }
        Event::Footstep { pos, heading, size, weight } => [pos[0], pos[1], *heading, *size, *weight].into_iter().for_each(&mut eat),
        Event::Splash { pos, radius, water, mud } => [pos[0], pos[1], *radius, *water, *mud].into_iter().for_each(&mut eat),
        Event::Rain { mm } => eat(*mm),
        Event::Dig { pos, radius, depth } => [pos[0], pos[1], *radius, *depth].into_iter().for_each(&mut eat),
    }
    h
}

/// Perpendicular distance from p to a polyline and the arc length of the nearest point. The
/// first and last segments extend past the ends (s < 0 or s > length there), so a path has
/// flat ends and two paths that meet end to start cross-fade into one continuous rut.
fn nearest(pts: &[[f32; 2]], cum: &[f32], p: [f32; 2]) -> (f32, f32) {
    if pts.len() == 1 {
        return (((p[0] - pts[0][0]).powi(2) + (p[1] - pts[0][1]).powi(2)).sqrt(), 0.0);
    }
    let last = pts.len() - 2;
    let mut best = (f32::MAX, 0.0);
    for k in 0..=last {
        let (a, b) = (pts[k], pts[k + 1]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = (dx * dx + dy * dy).max(1e-12);
        let mut t = ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2;
        if k > 0 {
            t = t.max(0.0);
        }
        if k < last {
            t = t.min(1.0);
        }
        let (qx, qy) = (a[0] + t * dx - p[0], a[1] + t * dy - p[1]);
        let d = (qx * qx + qy * qy).sqrt();
        if d < best.0 {
            best = (d, cum[k] + t * l2.sqrt());
        }
    }
    best
}

/// A block of per-texel values over an unwrapped texel window.
struct Stamp<C> {
    x0: i32,
    y0: i32,
    w: usize,
    h: usize,
    c: Vec<C>,
}

/// Run `f(y, rows of a, b, c)` on all cores for three row-aligned buffers.
fn par_rows3<A: Send, B: Send, C: Send>(a: &mut [A], b: &mut [B], c: &mut [C], n: usize, f: impl Fn(usize, &mut [A], &mut [B], &mut [C]) + Sync) {
    let threads = std::thread::available_parallelism().map(|c| c.get()).unwrap_or(4);
    let rows = a.len() / n;
    let per = rows.div_ceil(threads).max(1);
    std::thread::scope(|s| {
        for (ci, ((ca, cb), cc)) in a.chunks_mut(per * n).zip(b.chunks_mut(per * n)).zip(c.chunks_mut(per * n)).enumerate() {
            let f = &f;
            s.spawn(move || {
                for (ri, ((ra, rb), rc)) in ca.chunks_mut(n).zip(cb.chunks_mut(n)).zip(cc.chunks_mut(n)).enumerate() {
                    f(ci * per + ri, ra, rb, rc);
                }
            });
        }
    });
}

impl Surface {
    /// Grow a shipped preset (e.g. `"muddy_tracks"`, `"park_dirt"`) at `n x n`.
    pub fn new(preset: &str, n: usize) -> Option<Surface> {
        crate::presets::get(preset).map(|p| Surface::from_preset(&p, n))
    }

    /// Grow a preset. Ground presets also report where living plants stand; other engines
    /// (rock, masonry) are treated as bare soil, so they take ruts and mud but have no grass.
    pub fn from_preset(p: &Preset, n: usize) -> Surface {
        let (m, top) = match &p.engine {
            Engine::Ground(g) => {
                let (mut m, top) = ground::grow_layers(g, n);
                p.finish.apply(&mut m, g.seed);
                if let Some(c) = &p.calib {
                    c.apply(&mut m);
                }
                (m, top)
            }
            _ => (p.grow(n), vec![Top::Soil; n * n]),
        };
        Surface::from_material(m, top)
    }

    /// Wrap an already grown material; `top` says what lies on each texel.
    pub fn from_material(m: Material, top: Vec<Top>) -> Surface {
        let n = m.n;
        assert_eq!(top.len(), n * n, "one Top per texel");
        let texel = m.size_m / n as f32;
        // The soil bed under the litter: the height blurred over ~1 cm. Detail above it is what
        // a tyre presses flat or churns under.
        let r = ((0.01 / texel).round() as usize).max(1);
        let low = m.height.blur(r, 3);
        let detail = m.height.d.iter().zip(&low.d).map(|(h, l)| h - l).collect();
        // Exposed soil colour, measured from the grown material: the bare soil texels, or if
        // the litter hides them, the darkest 30% (soil shows in the gaps).
        let soil: Vec<[f32; 3]> = m.albedo.iter().zip(&top).filter(|(_, t)| **t == Top::Soil).map(|(c, _)| *c).collect();
        let soil = if soil.len() >= n * n / 200 {
            soil
        } else {
            let mut v = m.albedo.clone();
            v.sort_by(|a, b| (a[0] + a[1] + a[2]).total_cmp(&(b[0] + b[1] + b[2])));
            v.truncate((v.len() * 3 / 10).max(1));
            v
        };
        let mut soil_col = [0.0f32; 3];
        for c in &soil {
            for k in 0..3 {
                soil_col[k] += c[k] / soil.len() as f32;
            }
        }
        // Real soil is not uniform: stones, roots and old compaction make its strength vary by
        // tens of percent over a few decimetres (log-normal).
        let nf = n as f32;
        let hard = Field::from_fn(n, |x, y| (0.3 * fbm(x as f32 / nf, y as f32 / nf, 6, 4, 0.6, 0x50_11)).exp()).d;
        let normal = m.normals();
        let tiles = n.div_ceil(TILE);
        Surface {
            n,
            size_m: m.size_m,
            params: SoilParams::default(),
            detail,
            hard,
            plant: top.iter().map(|t| t.is_plant()).collect(),
            soil_col,
            st: State::new(n * n),
            albedo: m.albedo.clone(),
            normal,
            rough: m.rough.d.clone(),
            height: m.height.d.clone(),
            base: m,
            tiles,
            dirty: vec![false; tiles * tiles],
            events: 0,
            clock: 0.0,
            wick_t: 0.0,
            flow_t: 0.0,
        }
    }

    /// Current state.
    pub fn state(&self) -> &State {
        &self.st
    }
    /// Seconds advanced so far.
    pub fn clock(&self) -> f64 {
        self.clock
    }
    /// The material as grown, before any event.
    pub fn base(&self) -> &Material {
        &self.base
    }
    /// Baked linear albedo (as of the last `bake`).
    pub fn albedo(&self) -> &[[f32; 3]] {
        &self.albedo
    }
    /// Baked unit OpenGL normals.
    pub fn normal(&self) -> &[[f32; 3]] {
        &self.normal
    }
    /// Baked roughness.
    pub fn rough(&self) -> &[f32] {
        &self.rough
    }
    /// Baked height in metres (top of the standing water where there is any).
    pub fn height(&self) -> &[f32] {
        &self.height
    }

    #[inline]
    fn idx(&self, x: i32, y: i32) -> usize {
        let n = self.n as i32;
        (y.rem_euclid(n) * n + x.rem_euclid(n)) as usize
    }

    #[inline]
    fn texel_m(&self) -> f32 {
        self.size_m / self.n as f32
    }

    /// Bekker sinkage (m) under `pressure` (Pa) at texel `i`.
    fn sink(&self, pressure: f32, i: usize) -> f32 {
        let p = &self.params;
        let k = p.stiffness * self.hard[i] * (1.0 - p.wet_softening * self.st.moist[i]) * (1.0 + p.compact_stiffening * self.st.compact[i]);
        (pressure / k.max(1.0)).min(p.max_sink)
    }

    /// Mark texels `x0..x1, y0..y1` (unwrapped) changed, plus a one-texel border.
    fn mark(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        let n = self.n as i32;
        let spans = |a: i32, b: i32| -> Vec<(i32, i32)> {
            let (a, b) = (a - 1, b + 1);
            if b - a >= n {
                return vec![(0, n)];
            }
            let s = a.rem_euclid(n);
            let e = s + (b - a);
            if e <= n { vec![(s, e)] } else { vec![(s, n), (0, e - n)] }
        };
        let t = TILE as i32;
        for (ya, yb) in spans(y0, y1) {
            for (xa, xb) in spans(x0, x1) {
                for ty in ya / t..=(yb - 1) / t {
                    for tx in xa / t..=(xb - 1) / t {
                        self.dirty[ty as usize * self.tiles + tx as usize] = true;
                    }
                }
            }
        }
    }

    /// Mark every texel changed (forces a full re-bake on the next `bake`).
    pub fn mark_all(&mut self) {
        self.dirty.iter_mut().for_each(|d| *d = true);
    }

    /// Fill a stamp over the unwrapped texel window, in parallel.
    fn stamp<C: Default + Clone + Send>(&self, x0: f32, y0: f32, x1: f32, y1: f32, f: impl Fn(f32, f32, usize) -> C + Sync) -> Stamp<C> {
        let (x0, y0) = (x0.floor() as i32, y0.floor() as i32);
        let w = ((x1.ceil() as i32 - x0).max(1) as usize).min(4 * self.n);
        let h = ((y1.ceil() as i32 - y0).max(1) as usize).min(4 * self.n);
        let mut c = vec![C::default(); w * h];
        par_rows(&mut c, w, |j, row| {
            for (i, cell) in row.iter_mut().enumerate() {
                let (x, y) = (x0 + i as i32, y0 + j as i32);
                *cell = f(x as f32 + 0.5, y as f32 + 0.5, self.idx(x, y));
            }
        });
        Stamp { x0, y0, w, h, c }
    }

    /// Visit every cell of a stamp with its wrapped texel index, then mark it dirty.
    fn commit<C>(&mut self, s: &Stamp<C>, mut f: impl FnMut(&mut State, usize, &C)) {
        for j in 0..s.h {
            for i in 0..s.w {
                let k = self.idx(s.x0 + i as i32, s.y0 + j as i32);
                f(&mut self.st, k, &s.c[j * s.w + i]);
            }
        }
        self.mark(s.x0, s.y0, s.x0 + s.w as i32, s.y0 + s.h as i32);
    }

    /// Apply an event to the state. Call [`Surface::bake`] to update the maps.
    pub fn apply(&mut self, e: &Event) {
        let seed = event_seed(e, self.events);
        self.events += 1;
        match e {
            Event::TyreSlide { path, width, load, slip } => self.tyre(path, *width, *load, slip.clamp(0.0, 1.0), seed),
            Event::Footstep { pos, heading, size, weight } => self.footstep(*pos, *heading, *size, *weight),
            Event::Splash { pos, radius, water, mud } => self.splash(*pos, *radius, *water * 0.001, mud.clamp(0.0, 1.0), seed),
            Event::Rain { mm } => self.rain(*mm * 0.001),
            Event::Dig { pos, radius, depth } => self.dig(*pos, *radius, *depth),
        }
    }

    /// A tyre ploughs a rut. Soil under the contact patch sinks by Bekker's law and flows
    /// sideways into berms that hold exactly the rut's volume. Tread lugs are pressed into
    /// the rut floor when rolling; sliding smears them into streaks along the path.
    fn tyre(&mut self, path: &[[f32; 2]], width: f32, load: f32, slip: f32, seed: u64) {
        if path.is_empty() || width <= 0.0 {
            return;
        }
        let tx = self.n as f32 / self.size_m;
        let pts: Vec<[f32; 2]> = path.iter().map(|p| [p[0] * tx, p[1] * tx]).collect();
        let mut cum = vec![0.0f32];
        for k in 1..pts.len() {
            let l = ((pts[k][0] - pts[k - 1][0]).powi(2) + (pts[k][1] - pts[k - 1][1]).powi(2)).sqrt();
            cum.push(cum[k - 1] + l);
        }
        let half = 0.5 * width * tx;
        const BERM: f32 = 0.9; // berm width in half-widths
        let reach = half * (1.0 + BERM) + 2.0;
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in &pts {
            x0 = x0.min(p[0] - reach);
            y0 = y0.min(p[1] - reach);
            x1 = x1.max(p[0] + reach);
            y1 = y1.max(p[1] + reach);
        }
        // Contact patch ~15 cm long: ground pressure under the tread.
        let pressure = load / (width * 0.15);
        let pitch = 0.03 * tx; // lug pitch
        let streak = 0.012 * tx; // width of slide streaks
        let s32 = seed as u32;
        // (rut displacement, contact 0..1, raw berm shape)
        let total = *cum.last().unwrap_or(&0.0);
        let nf = self.n as f32;
        let fade = 0.3 * half;
        let st = self.stamp(x0 - fade, y0 - fade, x1 + fade, y1 + fade, |px, py, i| {
            let (d, s) = nearest(&pts, &cum, [px, py]);
            // Flat ends that fade over 0.3 half-widths around the end point: two paths that
            // meet end to start sum to exactly one pass.
            let ends = if pts.len() > 1 { smooth(fade, -fade, (-s).max(s - total)) } else { 1.0 };
            // Rut walls crumble irregularly: the effective width wanders by a few percent.
            let u = d / (half * (1.0 + 0.07 * fbm(px / nf, py / nf, 48, 3, 0.6, s32 ^ 0xED6E)));
            if u >= 1.0 + BERM || ends <= 0.0 {
                return (0.0f32, 0.0f32, 0.0f32);
            }
            let depth = self.sink(pressure, i) * (1.0 + 0.6 * slip);
            // Flat tread, rounded shoulders.
            let contact = ends * if u < 0.75 { 1.0 } else if u < 1.0 { 0.5 + 0.5 * (PI * (u - 0.75) / 0.25).cos() } else { 0.0 };
            let lug = (0.3 * depth).min(0.005) * (1.0 - slip).powi(2) * (TAU * (s + 0.6 * d) / pitch).cos();
            let k = (d / streak).floor() as i32;
            let smear = 0.003 * slip * hashf(k, 0, s32) * (PI * (d / streak).fract()).sin();
            let rut = contact * (-depth + lug - smear);
            let berm = if u > 0.9 {
                let t = (u - 0.9) / (BERM + 0.1);
                let clod = (0.4 * (0.5 + slip) * fbm(px / nf, py / nf, 96, 3, 0.7, s32 ^ 0xC10D)).exp();
                ends * (PI * t).sin().powf(1.5) * clod * depth
            } else {
                0.0
            };
            (rut, contact, berm)
        });
        // Volume balance: berms hold exactly what left the rut (f64 sums).
        let (r, b) = st.c.iter().fold((0.0f64, 0.0f64), |(r, b), c| (r + c.0 as f64, b + c.2 as f64));
        let scale = if b > 0.0 { (-r / b) as f32 } else { 0.0 };
        self.commit(&st, |s, k, &(rut, contact, berm)| {
            let bt = scale * berm;
            s.dz[k] += rut + bt;
            if contact > 0.0 {
                let m = s.moist[k];
                // Wet soil compacts less: the pores are full of water.
                s.compact[k] += (1.0 - s.compact[k]) * 0.5 * contact * (1.0 - 0.6 * m);
                s.stand[k] *= 1.0 - contact;
                s.disturb[k] = s.disturb[k].max(contact * (0.35 + 0.65 * slip));
                // The rut floor exposes damper soil from below.
                s.moist[k] = s.moist[k].max(0.3 * contact);
                // A sliding tyre on wet ground smears a mud coat.
                let smear = contact * slip * smooth(0.4, 0.9, m);
                if smear > s.mud[k] {
                    s.mud[k] = smear;
                    s.mud_wet[k] = 1.0;
                }
                // Water in the rut is pushed out (the game sends the spray as a Splash).
                s.water[k] *= 1.0 - contact;
            }
            if bt > 0.0 {
                s.disturb[k] = s.disturb[k].max(smooth(0.0, 0.004, bt));
            }
        });
    }

    /// A boot sinks by Bekker's law. Dry soil loses most of the displaced volume to
    /// compaction; wet soil cannot compress and pushes it into a rim.
    fn footstep(&mut self, pos: [f32; 2], heading: f32, size: f32, weight: f32) {
        if size <= 0.0 {
            return;
        }
        let tx = self.n as f32 / self.size_m;
        let (c, s) = (heading.cos(), heading.sin());
        let len = size * tx;
        // Sole and heel ellipses: 0.277 L^2 of contact area.
        let pressure = weight * G / (0.277 * size * size);
        let p = [pos[0] * tx, pos[1] * tx];
        let reach = 0.6 * len * 1.35 + 2.0;
        let lug_pitch = 0.012 * tx;
        let st = self.stamp(p[0] - reach, p[1] - reach, p[0] + reach, p[1] + reach, |px, py, i| {
            let (dx, dy) = (px - p[0], py - p[1]);
            let a = (dx * c + dy * s) / len;
            let b = (-dx * s + dy * c) / len;
            let q1 = (((a - 0.15) / 0.33).powi(2) + (b / 0.19).powi(2)).sqrt();
            let q2 = (((a + 0.3) / 0.17).powi(2) + (b / 0.15).powi(2)).sqrt();
            let e = q1.min(q2);
            if e >= 1.3 {
                return (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            }
            let contact = smooth(1.0, 0.85, e);
            let depth = self.sink(pressure, i);
            // Bars across the sole and heel.
            let lug = (0.35 * depth).min(0.004) * (TAU * a * len / lug_pitch).cos();
            let rut = contact * (-depth + lug);
            let rim = if e > 1.0 { (PI * (e - 1.0) / 0.3).sin() } else { 0.0 };
            // Share of this texel's volume lost to compaction rather than displaced.
            let cf = 0.85 * (1.0 - self.st.moist[i]).clamp(0.0, 1.0);
            (rut, contact, rim, cf)
        });
        let (mut displaced, mut b) = (0.0f64, 0.0f64);
        for c in &st.c {
            displaced += (c.0 * (1.0 - c.3)) as f64;
            b += c.2 as f64;
        }
        let scale = if b > 0.0 { (-displaced / b) as f32 } else { 0.0 };
        self.commit(&st, |s, k, &(rut, contact, rim, _)| {
            let rt = scale * rim;
            s.dz[k] += rut + rt;
            if contact > 0.0 {
                s.compact[k] += (1.0 - s.compact[k]) * 0.35 * contact * (1.0 - 0.6 * s.moist[k]);
                s.stand[k] *= 1.0 - 0.9 * contact;
                s.disturb[k] = s.disturb[k].max(0.12 * contact);
                s.water[k] *= 1.0 - contact;
            }
            if rt > 0.0 {
                s.disturb[k] = s.disturb[k].max(smooth(0.0, 0.003, rt));
            }
        });
    }

    /// Water lands as a sheet that thins outwards plus a ring of droplets. The soil store
    /// soaks up what it can; the rest stands. Muddy water leaves a coat.
    fn splash(&mut self, pos: [f32; 2], radius: f32, water: f32, mud: f32, seed: u64) {
        if radius <= 0.0 || water <= 0.0 {
            return;
        }
        let tx = self.n as f32 / self.size_m;
        let r = radius * tx;
        let p = [pos[0] * tx, pos[1] * tx];
        let mut rng = Rng::new(seed);
        let count = ((40.0 * radius / 0.3) as usize).clamp(8, 240);
        // Droplets: (x, y, radius, depth).
        let drops: Vec<[f32; 4]> = (0..count)
            .map(|_| {
                let a = rng.f() * TAU;
                let d = r * rng.range(0.5, 1.7);
                [p[0] + a.cos() * d, p[1] + a.sin() * d, (r * rng.range(0.02, 0.07)).max(0.7), water * rng.range(0.3, 1.0)]
            })
            .collect();
        let reach = 1.8 * r + 2.0;
        let st = self.stamp(p[0] - reach, p[1] - reach, p[0] + reach, p[1] + reach, |px, py, _| {
            let d2 = ((px - p[0]).powi(2) + (py - p[1]).powi(2)) / (r * r);
            let mut w = water * (-2.0 * d2).exp();
            for dr in &drops {
                let q = ((px - dr[0]).powi(2) + (py - dr[1]).powi(2)) / (dr[2] * dr[2]);
                if q < 1.0 {
                    w += dr[3] * (1.0 - q).sqrt();
                }
            }
            if w < 1e-6 { 0.0f32 } else { w }
        });
        let store = self.params.store_mm * 0.001;
        self.commit(&st, |s, k, &w| {
            if w <= 0.0 {
                return;
            }
            let take = w.min((1.0 - s.moist[k]) * store);
            s.moist[k] += take / store;
            s.water[k] += w - take;
            if mud > 0.0 {
                // A 2 mm layer of liquid mud leaves a full coat.
                s.mud[k] = (s.mud[k] + mud * w / 0.002).min(1.0);
                s.mud_wet[k] = 1.0;
            }
        });
    }

    /// Rain over the whole tile. Each texel soaks up what its store and its compaction allow
    /// (compacted soil takes water slowly); the excess runs off downhill and pools in the
    /// lowest spots. Old mud coats are re-wetted and partly washed off.
    fn rain(&mut self, depth: f32) {
        if depth <= 0.0 {
            return;
        }
        let store = self.params.store_mm * 0.001;
        let s = &mut self.st;
        for k in 0..s.dz.len() {
            let intake = depth * (1.0 - 0.9 * s.compact[k]);
            let take = intake.min((1.0 - s.moist[k]) * store).max(0.0);
            s.moist[k] += take / store;
            s.water[k] += depth - take;
            if s.mud[k] > 0.0 {
                s.mud_wet[k] = s.mud_wet[k].max(smooth(0.0, 0.002, depth));
                s.mud[k] *= (-depth / 0.025).exp();
            }
        }
        self.route_water(96);
        self.mark_all();
    }

    /// A bowl crater with its spoil thrown out around it; ejecta thin as (r/d)^3, and their
    /// volume equals the crater's.
    fn dig(&mut self, pos: [f32; 2], radius: f32, depth: f32) {
        if radius <= 0.0 {
            return;
        }
        let tx = self.n as f32 / self.size_m;
        let r = radius * tx;
        let p = [pos[0] * tx, pos[1] * tx];
        let reach = 2.5 * r + 2.0;
        let st = self.stamp(p[0] - reach, p[1] - reach, p[0] + reach, p[1] + reach, |px, py, _| {
            let d = ((px - p[0]).powi(2) + (py - p[1]).powi(2)).sqrt() / r;
            if d < 1.0 {
                (-depth * (1.0 - d * d), 1.0 - d * d, 0.0f32)
            } else if d < 2.5 {
                (0.0, 0.0, d.powi(-3) * smooth(2.5, 2.0, d) * smooth(0.95, 1.1, d))
            } else {
                (0.0, 0.0, 0.0)
            }
        });
        let (rr, b) = st.c.iter().fold((0.0f64, 0.0f64), |(r, b), c| (r + c.0 as f64, b + c.2 as f64));
        let scale = if b > 0.0 { (-rr / b) as f32 } else { 0.0 };
        self.commit(&st, |s, k, &(cut, inside, ej)| {
            let et = scale * ej;
            s.dz[k] += cut + et;
            if inside > 0.0 {
                s.disturb[k] = 1.0;
                s.stand[k] = 0.0;
                s.compact[k] *= 1.0 - inside;
                s.moist[k] = s.moist[k].max(0.4 * inside);
                s.water[k] = 0.0;
            }
            if et > 0.0 {
                s.disturb[k] = s.disturb[k].max(smooth(0.0, 0.003, et));
            }
        });
    }

    /// Height of the top of the soil, litter and mud (no water) at texel (x, y).
    #[inline]
    fn soil_top(&self, x: usize, y: usize, i: usize) -> f32 {
        let s = &self.st;
        let keep = self.keep(i);
        let grain = s.disturb[i] * CLOD * (hashf(x as i32, y as i32, 0xD157) - 0.5);
        self.base.height.d[i] + self.detail[i] * (keep - 1.0) + s.dz[i] + grain + s.mud[i] * MUD_T
    }

    /// How much of the litter and plant relief survives: churned, compacted, flattened or
    /// mud-coated ground is smoother.
    #[inline]
    fn keep(&self, i: usize) -> f32 {
        let s = &self.st;
        let mut k = (1.0 - 0.8 * s.disturb[i]) * (1.0 - 0.4 * s.compact[i]) * (1.0 - 0.6 * s.mud[i]);
        if self.plant[i] {
            k *= 1.0 - 0.8 * (1.0 - s.stand[i]);
        }
        k
    }

    /// Bake one texel: (albedo, roughness, height).
    fn bake_texel(&self, x: usize, y: usize) -> ([f32; 3], f32, f32) {
        let i = y * self.n + x;
        let s = &self.st;
        let mut a = self.base.albedo[i];
        let mut r = self.base.rough.d[i];
        // Churned ground shows bare soil with fresh clods.
        let dist = s.disturb[i];
        if dist > 0.0 {
            let v = 1.0 + 0.35 * (hashf(x as i32, y as i32, 0xD158) - 0.5);
            a = lerp3(a, self.soil_col.map(|c| c * v), dist);
            r = lerp(r, 0.92, dist);
        }
        // Flattened blades turn their paler sides and backs up and line up into a sheen
        // (the light and dark stripes of a mown lawn).
        if self.plant[i] {
            let flat = 1.0 - s.stand[i];
            a = a.map(|c| c * (1.0 + 0.35 * flat));
            r -= 0.15 * flat;
        }
        // Compaction closes pores and smooths the surface: less self-shadowing, less rough.
        let c = s.compact[i];
        a = a.map(|v| v * (1.0 + 0.1 * c));
        r *= 1.0 - 0.2 * c;
        // Mud coat: dark and glossy wet, pale and matt dry.
        let m = s.mud[i];
        if m > 0.0 {
            let mw = s.mud_wet[i];
            let mc = lerp3(self.soil_col.map(|c| c * 1.3), self.soil_col.map(|c| c * 0.55), mw);
            a = lerp3(a, mc, m);
            r = lerp(r, lerp(0.85, 0.3, mw), m);
        }
        // Water in the pores: light is trapped by internal reflection (darker, more
        // saturated) and the surface films over (smoother).
        let w = s.moist[i];
        a = a.map(|v| v * (1.0 - 0.45 * w));
        r *= 1.0 - 0.35 * w;
        let wt = s.water[i];
        if wt > 0.0 {
            let cover = smooth(0.0, 0.001, wt);
            a = a.map(|v| v * (1.0 - 0.15 * smooth(0.0, 0.002, wt)));
            r = lerp(r, 0.05, cover);
        }
        let a = a.map(|v| v.clamp(0.0, 1.0));
        (a, r.clamp(0.02, 1.0), self.soil_top(x, y, i) + wt)
    }

    /// Water flows downhill over the surface until it pools (virtual pipes: every texel
    /// passes a quarter of each downhill water-surface step to that neighbour, limited by
    /// the water it has; mass is conserved).
    fn route_water(&mut self, iters: usize) {
        let n = self.n;
        if !self.st.water.iter().any(|&w| w > 0.0) {
            return;
        }
        let mut g = vec![0.0f32; n * n];
        par_rows(&mut g, n, |y, row| {
            for (x, v) in row.iter_mut().enumerate() {
                *v = self.soil_top(x, y, y * n + x);
            }
        });
        let ni = n as i32;
        let nb = move |x: usize, y: usize| -> [usize; 4] {
            let (x, y) = (x as i32, y as i32);
            let w = |a: i32, b: i32| (b.rem_euclid(ni) * ni + a.rem_euclid(ni)) as usize;
            [w(x + 1, y), w(x - 1, y), w(x, y + 1), w(x, y - 1)]
        };
        let mut out = vec![[0.0f32; 4]; n * n];
        let mut water = std::mem::take(&mut self.st.water);
        for _ in 0..iters {
            par_rows(&mut out, n, |y, row| {
                for (x, o) in row.iter_mut().enumerate() {
                    let i = y * n + x;
                    let w = water[i];
                    if w <= 0.0 {
                        *o = [0.0; 4];
                        continue;
                    }
                    let h = g[i] + w;
                    let mut f = nb(x, y).map(|j| 0.25 * (h - g[j] - water[j]).max(0.0));
                    let tot = f[0] + f[1] + f[2] + f[3];
                    if tot > w {
                        f = f.map(|v| v * w / tot);
                    }
                    *o = f;
                }
            });
            let prev = water.clone();
            par_rows(&mut water, n, |y, row| {
                for (x, v) in row.iter_mut().enumerate() {
                    let i = y * n + x;
                    let j = nb(x, y);
                    let o = out[i];
                    let inflow = out[j[0]][1] + out[j[1]][0] + out[j[2]][3] + out[j[3]][2];
                    *v = (prev[i] - (o[0] + o[1] + o[2] + o[3]) + inflow).max(0.0);
                    if *v < 1e-7 {
                        *v = 0.0;
                    }
                }
            });
        }
        self.st.water = water;
    }

    /// Let `dt` seconds pass: grass stands back up, mud coats dry, standing water evaporates
    /// and soaks in, the wet layer drains, wicks sideways and dries from its thin edges
    /// inward, and over-steep rut walls slump. Integrated in steps of at most 4 hours.
    /// Marks every texel whose state changed.
    pub fn advance(&mut self, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        let old = self.st.clone();
        let steps = (dt / (4.0 * 3600.0)).ceil().max(1.0) as usize;
        let h = dt / steps as f32;
        let p = self.params.clone();
        let store = p.store_mm * 0.001;
        let texel = self.texel_m();
        let deformed = self.st.dz.iter().any(|&v| v != 0.0);
        for _ in 0..steps {
            let s = &mut self.st;
            let hours = h / 3600.0;
            let grass = (-hours / p.grass_tau_h).exp();
            for i in 0..s.dz.len() {
                // Grass recovers unless torn or buried.
                let target = 1.0 - 0.7 * s.disturb[i];
                if s.stand[i] < target {
                    s.stand[i] = target + (s.stand[i] - target) * grass;
                    if target - s.stand[i] < 1e-3 {
                        s.stand[i] = target;
                    }
                }
                // Thin mud coats dry; slower on wet ground.
                if s.mud_wet[i] > 0.0 {
                    s.mud_wet[i] *= (-hours / (p.mud_tau_h * (1.0 + 2.0 * s.moist[i]))).exp();
                    if s.mud_wet[i] < 1e-3 {
                        s.mud_wet[i] = 0.0;
                    }
                }
                // Evaporation takes standing water first, then pore water.
                let mut evap = p.evap_mm_h * 0.001 * hours;
                let slow = 1.0 - 0.9 * s.compact[i];
                if s.water[i] > 0.0 {
                    let e = evap.min(s.water[i]);
                    s.water[i] -= e;
                    evap -= e;
                    let inf = s.water[i].min(p.infil_mm_h * 0.001 * hours * slow).min((1.0 - s.moist[i]) * store).max(0.0);
                    s.water[i] -= inf;
                    s.moist[i] += inf / store;
                    if s.water[i] < 1e-6 {
                        s.water[i] = 0.0;
                    }
                }
                if s.moist[i] > p.field_capacity {
                    let dr = ((s.moist[i] - p.field_capacity) * store).min(p.drain_mm_h * 0.001 * hours * slow);
                    s.moist[i] -= dr / store;
                }
                if s.moist[i] > 0.0 {
                    s.moist[i] = (s.moist[i] - evap / store).max(0.0);
                }
            }
            // Capillary wicking: diffusion for `h` seconds is a Gaussian of variance 2 D h; three
            // box passes of radius r have variance r (r + 1).
            // Small steps add up: time is banked until it is worth at least a 1-texel blur,
            // and only the time a blur actually covers is spent.
            self.wick_t += h;
            let sigma = (2.0 * p.wick * self.wick_t).sqrt() / texel;
            let r = ((0.25 + sigma * sigma).sqrt() - 0.5).round() as usize;
            if r >= 1 {
                if self.st.moist.iter().any(|&m| m > 0.0) {
                    let f = Field { n: self.n, d: std::mem::take(&mut self.st.moist) }.blur(r, 3);
                    self.st.moist = f.d.into_iter().map(|m| if m < 1e-4 { 0.0 } else { m.min(1.0) }).collect();
                }
                let used = (3 * r * (r + 1)) as f32 * texel * texel / (2.0 * p.wick.max(1e-12)) / 3.0;
                self.wick_t = (self.wick_t - used).max(0.0);
            }
            // Standing water keeps running downhill (into new ruts and prints, off slopes),
            // routed about once a minute of game time so frame-sized steps stay cheap.
            self.flow_t += h;
            if self.flow_t >= 60.0 && self.st.water.iter().any(|&w| w > 0.0) {
                self.flow_t = 0.0;
                self.route_water(24);
            }
            if deformed {
                self.slump(hours, texel);
            }
        }
        self.clock += dt as f64;
        self.mark_changed(&old);
    }

    /// Soil creep on over-steep slopes: each pair of neighbours moves soil downhill in
    /// proportion to how far their slope exceeds the angle of repose (lower when wet).
    /// Pairwise antisymmetric, so volume is conserved.
    fn slump(&mut self, hours: f32, texel: f32) {
        let n = self.n;
        let crit = self.params.repose_deg.to_radians().tan() * texel;
        let rate = 0.12 * (1.0 - (-hours / 0.5).exp());
        let ni = n as i32;
        for _ in 0..2 {
            let dz = self.st.dz.clone();
            let moist = &self.st.moist;
            let low: &Vec<f32> = &self.base.height.d;
            let detail = &self.detail;
            par_rows(&mut self.st.dz, n, |y, row| {
                for (x, v) in row.iter_mut().enumerate() {
                    let i = y * n + x;
                    let hi = low[i] - detail[i] + dz[i];
                    let mut acc = 0.0;
                    for (ax, ay) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let j = ((y as i32 + ay).rem_euclid(ni) * ni + (x as i32 + ax).rem_euclid(ni)) as usize;
                        let d = low[j] - detail[j] + dz[j] - hi;
                        let c = crit * (1.0 - 0.5 * 0.5 * (moist[i] + moist[j]));
                        let ex = d.abs() - c;
                        if ex > 0.0 {
                            acc += rate * ex * d.signum();
                        }
                    }
                    *v = dz[i] + acc;
                }
            });
        }
    }

    /// Mark the texels whose state differs from `old`, tile by tile (tight box + border).
    fn mark_changed(&mut self, old: &State) {
        let n = self.n;
        let t = self.tiles;
        for ty in 0..t {
            for tx in 0..t {
                let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
                for y in ty * TILE..((ty + 1) * TILE).min(n) {
                    for x in tx * TILE..((tx + 1) * TILE).min(n) {
                        if self.st.differs(old, y * n + x) {
                            x0 = x0.min(x);
                            y0 = y0.min(y);
                            x1 = x1.max(x + 1);
                            y1 = y1.max(y + 1);
                        }
                    }
                }
                if x1 > 0 {
                    self.mark(x0 as i32, y0 as i32, x1 as i32, y1 as i32);
                }
            }
        }
    }

    /// The rectangles that the next `bake` will rewrite.
    pub fn dirty_rects(&self) -> Vec<Rect> {
        let t = self.tiles;
        let n = self.n;
        let mut runs: Vec<(usize, usize, usize, usize)> = Vec::new(); // tx0, tx1, ty0, ty1
        for ty in 0..t {
            let mut tx = 0;
            while tx < t {
                if !self.dirty[ty * t + tx] {
                    tx += 1;
                    continue;
                }
                let s = tx;
                while tx < t && self.dirty[ty * t + tx] {
                    tx += 1;
                }
                // Extend a run of the row above with the same span.
                if let Some(r) = runs.iter_mut().find(|r| r.0 == s && r.1 == tx && r.3 == ty) {
                    r.3 = ty + 1;
                } else {
                    runs.push((s, tx, ty, ty + 1));
                }
            }
        }
        runs.into_iter()
            .map(|(a, b, c, d)| {
                let (x, y) = (a * TILE, c * TILE);
                Rect { x, y, w: (b * TILE).min(n) - x, h: (d * TILE).min(n) - y }
            })
            .collect()
    }

    /// Re-bake every changed texel into albedo, normal, roughness and height and return the
    /// rectangles that changed (the only texels a game needs to upload).
    pub fn bake(&mut self) -> Vec<Rect> {
        let rects = self.dirty_rects();
        if rects.is_empty() {
            return rects;
        }
        let n = self.n;
        // Dirty x spans per tile row.
        let mut spans: Vec<Vec<(usize, usize)>> = vec![Vec::new(); self.tiles];
        for r in &rects {
            for ty in r.y / TILE..(r.y + r.h).div_ceil(TILE) {
                spans[ty].push((r.x, r.x + r.w));
            }
        }
        let mut albedo = std::mem::take(&mut self.albedo);
        let mut rough = std::mem::take(&mut self.rough);
        let mut height = std::mem::take(&mut self.height);
        {
            let me = &*self;
            let spans = &spans;
            par_rows3(&mut albedo, &mut rough, &mut height, n, |y, a, r, h| {
                for &(x0, x1) in &spans[y / TILE] {
                    for x in x0..x1 {
                        let (ca, cr, ch) = me.bake_texel(x, y);
                        a[x] = ca;
                        r[x] = cr;
                        h[x] = ch;
                    }
                }
            });
        }
        self.albedo = albedo;
        self.rough = rough;
        self.height = height;
        // Normals: same stencil as `Material::normals`.
        let texel = self.texel_m();
        let ni = n as i32;
        let hh = &self.height;
        let at = |x: i32, y: i32| hh[(y.rem_euclid(ni) * ni + x.rem_euclid(ni)) as usize];
        par_rows(&mut self.normal, n, |y, row| {
            for &(x0, x1) in &spans[y / TILE] {
                for x in x0..x1 {
                    let (xi, yi) = (x as i32, y as i32);
                    let dx = (at(xi + 1, yi) - at(xi - 1, yi)) / (2.0 * texel);
                    let dy = (at(xi, yi - 1) - at(xi, yi + 1)) / (2.0 * texel);
                    let l = (dx * dx + dy * dy + 1.0).sqrt();
                    row[x] = [-dx / l, -dy / l, 1.0 / l];
                }
            }
        });
        self.dirty.iter_mut().for_each(|d| *d = false);
        rects
    }

    /// The current maps as a [`Material`].
    pub fn material(&self) -> Material {
        Material {
            n: self.n,
            size_m: self.size_m,
            albedo: self.albedo.clone(),
            height: Field { n: self.n, d: self.height.clone() },
            rough: Field { n: self.n, d: self.rough.clone() },
        }
    }

    /// The current maps as A/B layers (for `Layers::lit`).
    pub fn layers(&self) -> Layers {
        Layers { n: self.n, albedo: self.albedo.clone(), normal: self.normal.clone(), rough: Field { n: self.n, d: self.rough.clone() } }
    }

    /// One rectangle packed for upload, row-major: (sRGB albedo with linear roughness in
    /// alpha, OpenGL normal) RGBA8, the same layout as [`crate::flora_layers`].
    pub fn rgba8(&self, r: Rect) -> (Vec<u8>, Vec<u8>) {
        let mut a = Vec::with_capacity(r.area() * 4);
        let mut b = Vec::with_capacity(r.area() * 4);
        for y in r.y..r.y + r.h {
            for x in r.x..r.x + r.w {
                let i = y * self.n + x;
                let c = self.albedo[i];
                a.extend_from_slice(&[0, 1, 2].map(|k| (to_srgb(c[k]) * 255.0 + 0.5) as u8));
                a.push((self.rough[i].clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
                let v = self.normal[i];
                b.extend_from_slice(&[0, 1, 2].map(|k| ((v[k] * 0.5 + 0.5) * 255.0 + 0.5) as u8));
                b.push(255);
            }
        }
        (a, b)
    }

    /// One rectangle of the height map (metres), row-major.
    pub fn height_rect(&self, r: Rect) -> Vec<f32> {
        (r.y..r.y + r.h).flat_map(|y| self.height[y * self.n + r.x..y * self.n + r.x + r.w].iter().copied()).collect()
    }
}
