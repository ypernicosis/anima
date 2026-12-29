//! Snow and ice, from a powder day to a glacier.
//!
//! The colour is worked out, not painted. Ice takes a little red out of the light and almost no
//! blue (measured: Warren and Brandt 2008), and how much of that shows depends on how far the
//! light wanders before it comes out again, which is a matter of grain size, density and air
//! bubbles. So fresh powder is white, old wet snow is a little warmer in the sun and greener in
//! its depths, and ice with few bubbles is blue, all by the same two lines in [`optics`].
//!
//! [`look`] is a function of the point in the world: the wall of a ski track, a lump that was
//! thrown out and the untouched snow beside it agree. Its state comes from a snow simulation
//! (density, broken, wet), a groomer and the wind.
//!
//! ```
//! use mapsynth::snow::{At, look};
//! let powder = look(&At::powder());
//! let ice = look(&At::ice());
//! assert!(powder.albedo.iter().all(|c| *c > 0.93));
//! assert!(ice.albedo[2] > 1.2 * ice.albedo[0] && ice.rough < powder.rough);
//! ```

use crate::solid::{add, dot, fbm3, grains, hash, keep, lerp, mix, mul, noise, ss, three, unit3};

type V = [f32; 3];

/// The same snow for a graphics card, WGSL without bindings: `snow_look(SnowAt) -> SnowLook` and
/// `snow_glint(...)`. Paste it after [`crate::solid::TOOLS_WGSL`].
pub const SNOW_WGSL: &str = include_str!("shaders/snow.wgsl");

/// Pure ice (kg/m³).
pub const ICE: f32 = 917.0;
/// What pure ice swallows of red, green and blue light on its way, per metre: 4 pi k / wavelength
/// at 615, 545 and 465 nm, k from Warren and Brandt 2008 (measured).
pub const SWALLOWS: V = [0.158, 0.0472, 0.0043];
/// Light inside a grain is thrown back and forth and goes 1.6 times as far as straight through it
/// (Libois 2013), and 0.86 of what a grain scatters goes on ahead.
const ROUND: f32 = 1.6;
const AHEAD: f32 = 0.86;

/// A point on snow or ice. World metres, `y` up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct At {
    pub p: V,
    pub n: V,
    /// Width of a pixel there (m).
    pub px: f32,
    /// Density (kg/m³): 60 cold powder, 150 settled, 350 wind packed, 450 groomed, 550 firn, from
    /// 830 on it is ice with bubbles in it.
    pub rho: f32,
    /// Radius of a grain that is as large as it looks to light (m): 0.0001 powder, 0.0002 packed,
    /// 0.0005 to 0.001 old and thawed. In ice the radius of the bubbles.
    pub grain: f32,
    /// Lumps lying loose on it, 0..1: thrown out by skis, fallen from a wall, an avalanche's.
    pub broken: f32,
    /// Combed by a groomer, 0..1, and carved by the wind, 0..1; both run along `turn`.
    pub groomed: f32,
    pub wind: f32,
    /// Way the groomer or the wind went, seen from above: radians from +z to +x.
    pub turn: f32,
    /// Water between the grains or on the ice, 0..1.
    pub wet: f32,
    /// How deep it lies (m), and what is under it. A thin layer lets it through.
    pub thick: f32,
    pub under: V,
}

impl At {
    /// A cold night's snowfall.
    #[must_use]
    pub fn powder() -> Self {
        Self { p: [0.0; 3], n: [0.0, 1.0, 0.0], px: 0.0005, rho: 80.0, grain: 0.0001, broken: 0.0, groomed: 0.0, wind: 0.0, turn: 0.0, wet: 0.0, thick: 1.0, under: [0.12, 0.11, 0.10] }
    }
    /// A run in the morning, combed in the night.
    #[must_use]
    pub fn groomed() -> Self {
        Self { rho: 450.0, grain: 0.0002, groomed: 1.0, ..Self::powder() }
    }
    /// Hard and scaly, on a ridge.
    #[must_use]
    pub fn windpack() -> Self {
        Self { rho: 350.0, grain: 0.00015, wind: 1.0, ..Self::powder() }
    }
    /// An afternoon in April.
    #[must_use]
    pub fn slush() -> Self {
        Self { rho: 500.0, grain: 0.0008, wet: 0.8, ..Self::powder() }
    }
    /// A frozen waterfall or a glacier's face: half a percent of bubbles.
    #[must_use]
    pub fn ice() -> Self {
        Self { rho: 912.0, grain: 0.0003, thick: 3.0, ..Self::powder() }
    }
}

/// What the renderer needs to know about a point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// Linear.
    pub albedo: V,
    /// The normal with the fine relief in it, world space.
    pub normal: V,
    pub rough: f32,
    /// Height of the relief above the face (m).
    pub height: f32,
    /// How far light gets inside before a third of it is left (m), for each colour. Light that
    /// comes through a lip or out of a hole is dimmed by `exp(-way / reach)`: that is where the
    /// blue in a ski pole's hole comes from.
    pub reach: V,
    /// Share of the surface that is flat crystal faces, for [`glint`].
    pub glint: f32,
}

/// Colour of a deep layer, how far light gets in it, and how strongly it scatters (per metre).
#[must_use]
pub fn optics(rho: f32, grain: f32) -> (V, V, f32) {
    let full = (rho / ICE).clamp(0.01, 1.0);
    // Grains in air below, bubbles in ice above, and a soft change between them.
    let icy = ss(780.0, 880.0, rho);
    let r = grain.max(2e-5);
    let grainy = 1.5 * full / r;
    let bubbly = 1.5 * (1.0 - full).max(2e-4) / r;
    let turns = (1.0 - AHEAD) * (grainy.ln() * (1.0 - icy) + bubbly.ln() * icy).exp();
    let eats = mul(SWALLOWS, full * lerp(ROUND, 1.0, icy));
    // Diffusion: what comes back from a deep layer (Kokhanovsky and Zege 2004), and how fast it dies away inside.
    (eats.map(|a| (-4.0 * (a / (3.0 * turns)).sqrt()).exp()), eats.map(|a| 1.0 / (3.0 * a * (a + turns)).sqrt()), turns)
}

/// Lumps packed on lumps, of three sizes.
fn lumps(p: V, px: f32) -> (f32, f32) {
    let (mut h, mut shade) = (0.0, 1.0);
    for (k, size) in [0.045f32, 0.017, 0.006].into_iter().enumerate() {
        let w = keep(size, px);
        if w <= 0.0 {
            break;
        }
        let o = k as f32;
        let bend = 0.22 * noise(add(mul(p, 2.3 / size), [o * 7.0, 3.0, 1.0]));
        let g = grains(add(mul(p, 1.0 / size), [o * 5.3 + bend, o * 2.9 - bend, o * 7.1 + bend]));
        let dome = ss(0.0, 0.62, g[0]);
        h += w * size * 0.55 * (dome * (0.30 + 0.70 * g[1]) - 0.32);
        // Light gets round in snow, so gaps are hardly dark.
        shade *= lerp(1.0, lerp(0.95, 1.055, ss(0.0, 0.35, g[0])), w);
    }
    (h, shade)
}

struct Raw {
    c: V,
    r: f32,
    h: f32,
}

fn raw(a: &At, p: V) -> Raw {
    let icy = ss(780.0, 880.0, a.rho);
    let snow = 1.0 - icy;
    let fresh = ss(260.0, 80.0, a.rho) * (1.0 - a.wet);
    let up = ss(0.2, 0.6, a.n[1]);
    let (sin, cos) = a.turn.sin_cos();
    let (along, across) = (p[0] * sin + p[2] * cos, p[0] * cos - p[2] * sin);

    // Relief. Its measures are by eye from close-ups; the light in it is not.
    // Flakes lying loosely on each other.
    let n = |w: f32| noise(mul(p, 1.0 / w)) * keep(w, a.px);
    let mut h = fresh * (0.0016 * n(0.019) + 0.0010 * n(0.0062) + 0.0006 * n(0.0021));
    // The grains themselves.
    let bead = 7.0 * a.grain;
    let kb = keep(bead, a.px) * snow;
    if kb > 0.0 {
        let g = grains(mul(p, 1.0 / bead));
        h += kb * bead * 0.45 * (ss(0.0, 0.5, g[0]) * (0.4 + g[1]) - 0.4);
    }
    // Packed snow is never quite even.
    h += snow * (1.0 - fresh) * (0.0010 * n(0.060) + 0.0004 * n(0.011));

    // Scales the wind cut: steep where it came from, running out behind.
    let wind = a.wind * snow * up * (1.0 - a.groomed);
    if wind > 0.0 {
        let q = [across / 0.21, p[1] / 0.30, along / 0.11];
        let s = noise(add(q, [0.0, 0.0, 0.7 * noise([across / 0.35, 4.0, along / 0.5])]));
        let k = keep(0.10, a.px);
        h += wind * k * (0.0075 * ss(-0.10, 0.12, s) + 0.0045 * s) + wind * 0.0012 * noise([across / 0.012, 9.0, along / 0.10]) * keep(0.012, a.px);
    }
    // The comb of a groomer: rounded ribs an inch apart, crumbling here and there.
    let combed = a.groomed * snow * up;
    if combed > 0.0 {
        let k = keep(0.0254, a.px);
        let x = across + 0.0016 * noise([across / 0.05, 2.0, along / 0.22]);
        let u = x / 0.0254;
        let rib = (std::f32::consts::TAU * u).cos();
        let whole = ss(-0.75, -0.25, noise([across / 0.09, 6.0, along / 0.06]) + 0.5 * noise([across / 0.02, 8.0, along / 0.03]));
        h += combed * k * whole * 0.0048 * (0.5 + 0.5 * rib).powf(0.7);
    }
    let mut shade = 1.0;
    let broken = a.broken * snow;
    if broken > 0.0 {
        let (l, s) = lumps(p, a.px);
        // They lie in patches until they lie everywhere.
        let on = ss(1.02, 0.72, 1.35 * (1.0 - broken) + 0.30 * fbm3(mul(p, 7.0)));
        h = lerp(h, h * 0.3 + l + 0.010 * broken, on);
        shade = lerp(shade, s, on);
    }

    // Colour. Water between the grains makes them one large grain to light (Wiscombe and Warren
    // 1980); how much larger is a guess.
    let mut rho = a.rho;
    let mut veil = 0.0;
    if icy > 0.0 {
        // Bubbles come in clouds, and cracks are white sheets of them.
        let cloud = fbm3(add(mul(p, 3.1), [0.0, 5.0, 0.0]));
        rho = (a.rho - 14.0 * icy * ss(0.05, 0.9, cloud)).min(ICE);
        let sheet = |q: V, w: f32| ss(w, 0.3 * w, noise(q).abs()) * keep(0.012, a.px);
        let bend = 0.25 * noise(mul(p, 6.0));
        veil = icy * sheet([p[0] * 2.1 + bend, p[1] * 0.9, p[2] * 2.1], 0.020).max(0.7 * sheet([p[0] * 1.1, p[1] * 3.7 + bend, p[2] * 4.3 + 7.0], 0.014)) * ss(-0.2, 0.4, noise(mul(p, 1.7)));
        h += icy * (0.0040 * n(0.21) + 0.0009 * n(0.034)) - 0.0004 * veil;
    }
    let (deep, _, turns) = optics(rho, a.grain * (1.0 + 3.0 * a.wet * snow));
    // A layer over something else, light going to and fro between them.
    let tau = 0.75 * turns * (a.thick + h).max(0.0);
    let through = 1.0 / (1.0 + tau);
    let mut c: V = std::array::from_fn(|k| {
        let back = deep[k] * (1.0 - through);
        let pass = through * deep[k];
        back + pass * through * a.under[k] / (1.0 - back * a.under[k])
    });
    c = mix(c, [0.80, 0.86, 0.90], 0.65 * veil);
    c = mul(c, shade);
    let dull = lerp(0.95, 0.80, ss(250.0, 550.0, a.rho));
    let frost = lerp(0.10, 0.34, ss(-0.2, 0.7, noise(mul(p, 9.0)) + 0.5 * noise(mul(p, 31.0))));
    let r = lerp(lerp(dull, 0.38, a.wet), lerp(frost, 0.035, a.wet), icy);
    Raw { c, r: lerp(r, 0.5, 0.6 * veil), h }
}

/// What the snow looks like at a point.
#[must_use]
pub fn look(a: &At) -> Look {
    let w = raw(a, a.p);
    let s = a.px.max(0.000_25);
    let t = if a.n[0].abs() < 0.8 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let u = unit3(add(t, mul(a.n, -dot(t, a.n))));
    let v = [a.n[1] * u[2] - a.n[2] * u[1], a.n[2] * u[0] - a.n[0] * u[2], a.n[0] * u[1] - a.n[1] * u[0]];
    let hu = (raw(a, add(a.p, mul(u, s))).h - w.h) / s;
    let hv = (raw(a, add(a.p, mul(v, s))).h - w.h) / s;
    let (_, reach, _) = optics(a.rho, a.grain);
    // New crystals are flat and mirror the sun; packing, wind and thaw round them off.
    let glint = lerp(0.12, 1.0, ss(300.0, 70.0, a.rho)) * (1.0 - 0.8 * a.wet) * (1.0 - ss(780.0, 880.0, a.rho));
    Look { albedo: w.c.map(|v| v.clamp(0.003, 0.985)), normal: unit3(add(a.n, add(mul(u, -hu), mul(v, -hv)))), rough: w.r.clamp(0.03, 1.0), height: w.h, reach, glint }
}

/// The sparks: how much brighter than white the snow is where a crystal happens to mirror the sun.
/// `half` lies between the way to the eye and the way to the sun, `px` is a pixel's width. Few and
/// strong near by, many and faint far off; the light they send on the whole stays the same.
#[must_use]
pub fn glint(p: V, half: V, px: f32, share: f32) -> f32 {
    // Crystals of a millimetre or two; further off each spark stands for a patch.
    let cell = 0.0015 * (px / 0.0015).max(1.0).log2().ceil().exp2();
    let q = mul(p, 1.0 / cell);
    let i = q.map(|v| v.floor() as i32);
    let id = hash(i[0], i[1], i[2]);
    let (r, t) = (three(id), three(id.wrapping_mul(0x9e37_79b1) ^ (id >> 13)));
    // A crystal lies any way round.
    let z = 2.0 * r[0] - 1.0;
    let (sin, cos) = (std::f32::consts::TAU * r[1]).sin_cos();
    let flat = (1.0 - z * z).max(0.0).sqrt();
    let facing = dot([flat * cos, z, flat * sin], half).abs();
    // It is seen within some four degrees; patches of many crystals more widely and more faintly.
    let many = (cell / 0.0015).powi(2);
    let wide = (0.0025 * many).min(0.10);
    let c: V = std::array::from_fn(|k| q[k] - q[k].floor() - 0.3 - 0.4 * t[k]);
    let near = ss(0.45, 0.15, dot(c, c).sqrt());
    share * ss(1.0 - wide, 1.0 - 0.3 * wide, facing) * near * 0.055 / wide
}
