//! Presets: a material as data. One small text file holds which engine grows it, every number
//! that shapes it, and the tone calibration fitted to its reference scan.
//!
//! ```text
//! mapsynth 1
//! name bark_brown_02
//! scan bark_brown_02
//! engine bark
//! align_grain 1
//! seed 7
//! size_m 1.2
//! crit_width 190
//! col_face 0.075 0.052 0.036
//! fall leaf_ellipse 5500 0.008 0.025 0.3 0.7 0.3 0.5 0.36 0.26 0.16 0.28 0.21 0.12
//! joint -0.72 0.06 4 0 1.8
//! score 2.31 3.10 14.2 0.04
//! calib
//! <three calibration lines>
//! ```
//!
//! `fall` lines (ground) are: kind per_m2 size_lo size_hi age_lo age_hi clump clump_m fresh(3)
//! dry(3). `joint` lines (rock) are: angle spread count length aperture.
use crate::bark::{self, BarkParams};
use crate::calib::Calib;
use crate::ground::{self, Fall, GroundParams, Kind, LeafShape};
use crate::masonry::{self, Bond, MasonryParams};
use crate::material::Material;
use crate::rock::{self, JointSet, RockParams};

/// Which process grows the material.
#[derive(Debug, Clone)]
pub enum Engine {
    /// Bark from girth growth.
    Bark(BarkParams),
    /// Ground from deposition and decay.
    Ground(GroundParams),
    /// Rock from joint fracture and weathering.
    Rock(RockParams),
    /// Built stone: laid, bedded, worn, plastered, wet.
    Masonry(MasonryParams),
}

/// Weathering laid over any engine: large patches of staining, moss or lichen, and fine
/// dust. Real scans carry brightness and colour variation at the scale of the whole tile
/// (a wet streak, a moss patch); the engines grow the structure, this adds the patina.
#[derive(Debug, Clone)]
pub struct Finish {
    /// Brightness variation of the broad patches (log amplitude).
    pub patina_amp: f32,
    /// Patches across the tile.
    pub patina_cells: f32,
    /// Share of the surface covered by the tint colour.
    pub patina_cover: f32,
    /// Tint colour (linear): moss, lichen or stain.
    pub patina_col: [f32; 3],
    /// Fine albedo grain (log amplitude).
    pub grit: f32,
}

impl Default for Finish {
    fn default() -> Self {
        Finish { patina_amp: 0.0, patina_cells: 3.0, patina_cover: 0.0, patina_col: [0.1, 0.12, 0.05], grit: 0.0 }
    }
}

impl Finish {
    /// Apply to a grown material.
    pub fn apply(&self, m: &mut Material, seed: u64) {
        use crate::noise::{fbm, smooth};
        let n = m.n;
        let nf = n as f32;
        let s = seed as u32 ^ 0xF1;
        let cells = self.patina_cells.round().max(1.0) as i32;
        let tl = 0.2126 * self.patina_col[0] + 0.7152 * self.patina_col[1] + 0.0722 * self.patina_col[2];
        let fine = (nf / 4.0).max(8.0) as i32;
        crate::field::par_rows(&mut m.albedo, n, |y, row| {
            for (x, c) in row.iter_mut().enumerate() {
                let (u, v) = (x as f32 / nf, y as f32 / nf);
                let mut k = 1.0;
                if self.patina_amp > 0.0 {
                    k *= (self.patina_amp * 1.6 * fbm(u, v, cells, 4, 0.6, s)).exp();
                }
                if self.grit > 0.0 {
                    k *= (self.grit * 1.6 * fbm(u, v, fine, 2, 0.7, s ^ 0x9)).exp();
                }
                for ch in c.iter_mut() {
                    *ch *= k;
                }
                if self.patina_cover > 0.0 {
                    let w = smooth(-0.1, 0.25, fbm(u, v, cells * 2, 4, 0.65, s ^ 0x5) + self.patina_cover - 0.5);
                    let l = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                    for i in 0..3 {
                        c[i] += w * (self.patina_col[i] * l / tl.max(1e-4) - c[i]);
                    }
                }
            }
        });
    }
}

/// A material as data.
#[derive(Debug, Clone)]
pub struct Preset {
    /// Short name.
    pub name: String,
    /// Poly Haven scan it is fitted to.
    pub scan: String,
    /// Rotate the scan so its grain runs along y before judging.
    pub align_grain: bool,
    /// The engine and its numbers.
    pub engine: Engine,
    /// Patina and grit over the engine's surface.
    pub finish: Finish,
    /// Fitted tone calibration.
    pub calib: Option<Calib>,
    /// Scores at the last fit: brightness spectrum dB, slope spectrum dB, tilt deg, grain.
    pub score: Option<[f32; 4]>,
}

/// A number the fitter may turn, with its allowed range.
#[derive(Debug)]
pub struct Knob<'a> {
    /// Name in the preset file.
    pub name: &'static str,
    /// The value.
    pub v: KnobRef<'a>,
    /// Lower bound.
    pub lo: f32,
    /// Upper bound.
    pub hi: f32,
}

/// Mutable reference to a float or a count.
#[derive(Debug)]
pub enum KnobRef<'a> {
    /// A float.
    F(&'a mut f32),
    /// A count.
    U(&'a mut usize),
}

impl KnobRef<'_> {
    /// Read as float.
    pub fn get(&self) -> f32 {
        match self {
            KnobRef::F(v) => **v,
            KnobRef::U(v) => **v as f32,
        }
    }
    /// Write from float (counts round, at least 1).
    pub fn set(&mut self, x: f32) {
        match self {
            KnobRef::F(v) => **v = x,
            KnobRef::U(v) => **v = x.round().max(1.0) as usize,
        }
    }
}

fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Crumb => "crumb",
        Kind::Pebble => "pebble",
        Kind::Twig => "twig",
        Kind::Straw => "straw",
        Kind::Tuft => "tuft",
        Kind::Rosette => "rosette",
        Kind::Leaf(LeafShape::Ellipse) => "leaf_ellipse",
        Kind::Leaf(LeafShape::Lobed) => "leaf_lobed",
        Kind::Leaf(LeafShape::Palmate) => "leaf_palmate",
        Kind::Leaf(LeafShape::Trefoil) => "leaf_trefoil",
    }
}

fn kind_parse(s: &str) -> Option<Kind> {
    Some(match s {
        "crumb" => Kind::Crumb,
        "pebble" => Kind::Pebble,
        "twig" => Kind::Twig,
        "straw" => Kind::Straw,
        "tuft" => Kind::Tuft,
        "rosette" => Kind::Rosette,
        "leaf_ellipse" => Kind::Leaf(LeafShape::Ellipse),
        "leaf_lobed" => Kind::Leaf(LeafShape::Lobed),
        "leaf_palmate" => Kind::Leaf(LeafShape::Palmate),
        "leaf_trefoil" => Kind::Leaf(LeafShape::Trefoil),
        _ => return None,
    })
}

macro_rules! scalars {
    ($p:expr; $($f:ident [$lo:expr, $hi:expr]),* $(,)?) => {
        vec![$(Knob { name: stringify!($f), v: KnobRef::F(&mut $p.$f), lo: $lo, hi: $hi }),*]
    };
}

fn fmt3(c: &[f32; 3]) -> String {
    format!("{:.5} {:.5} {:.5}", c[0], c[1], c[2])
}

impl Preset {
    /// A preset around an engine.
    pub fn new(name: &str, scan: &str, engine: Engine) -> Preset {
        let align_grain = matches!(engine, Engine::Bark(_));
        Preset { name: name.into(), scan: scan.into(), align_grain, engine, finish: Finish::default(), calib: None, score: None }
    }

    /// Engine name.
    pub fn engine_name(&self) -> &'static str {
        match self.engine {
            Engine::Bark(_) => "bark",
            Engine::Ground(_) => "ground",
            Engine::Rock(_) => "rock",
            Engine::Masonry(_) => "masonry",
        }
    }

    /// Tile size in metres.
    pub fn size_m(&mut self) -> &mut f32 {
        match &mut self.engine {
            Engine::Bark(p) => &mut p.size_m,
            Engine::Ground(p) => &mut p.size_m,
            Engine::Rock(p) => &mut p.size_m,
            Engine::Masonry(p) => &mut p.size_m,
        }
    }

    /// Seed.
    pub fn seed(&mut self) -> &mut u64 {
        match &mut self.engine {
            Engine::Bark(p) => &mut p.seed,
            Engine::Ground(p) => &mut p.seed,
            Engine::Rock(p) => &mut p.seed,
            Engine::Masonry(p) => &mut p.seed,
        }
    }

    /// Grow without calibration.
    pub fn grow_raw(&self, n: usize) -> Material {
        let (mut m, seed) = match &self.engine {
            Engine::Bark(p) => (bark::grow(p, n), p.seed),
            Engine::Ground(p) => (ground::grow(p, n), p.seed),
            Engine::Rock(p) => (rock::grow(p, n), p.seed),
            Engine::Masonry(p) => (masonry::grow(p, n), p.seed),
        };
        self.finish.apply(&mut m, seed);
        m
    }

    /// Grow with the fitted calibration.
    pub fn grow(&self, n: usize) -> Material {
        let mut m = self.grow_raw(n);
        if let Some(c) = &self.calib {
            c.apply(&mut m);
        }
        m
    }

    /// The shape numbers the fitter may turn. Colours are fitted separately.
    pub fn knobs(&mut self) -> Vec<Knob<'_>> {
        let fin = &mut self.finish;
        let mut k = match &mut self.engine {
            Engine::Bark(p) => scalars!(p;
                crit_width [40.0, 600.0], wander [0.0, 0.4], mean_len [100.0, 2500.0], lean [0.05, 1.2], tip [0.05, 0.5],
                open_max [4.0, 80.0], depth_max [0.001, 0.03], crown [0.0, 0.0005],
                flake_density [0.0, 8.0], flake_len [15.0, 250.0], flake_wid [4.0, 60.0],
                flake_lift [0.0, 0.008], scale_wid [8.0, 90.0], scale_len [20.0, 400.0],
                scale_lift [0.0, 0.015], shards [0.0, 8.0], shard_len [15.0, 300.0], shard_wid [4.0, 80.0], shard_lift [0.0, 0.012], ridge [0.0, 0.02], knots [0.0, 20.0], knot_r [4.0, 60.0], knot_h [0.0, 0.015], moss [0.0, 1.0], runoff [1.0, 6.0],
                bulge [0.0, 0.015], fibre [0.0, 0.003]),
            Engine::Masonry(p) => scalars!(p;
                courses [1.0, 60.0], aspect [0.4, 6.0], irregular [0.0, 1.0], joint_w [0.5, 20.0], corner [0.0, 60.0], wobble [0.0, 20.0],
                joint_d [0.0, 0.05], round_r [1.0, 60.0], dome [0.0, 0.05], tilt [0.0, 0.03],
                rough_amp [0.0005, 0.03], chip [0.0, 1.0], plaster [0.0, 1.0], plaster_d [0.0, 0.02], wet [0.0, 1.0]),
            Engine::Rock(p) => {
                let mut k = scalars!(p;
                    block_step [0.0, 0.1], facet_tilt [0.0, 0.0004], rough_amp [0.002, 0.08],
                    round_r [2.0, 60.0], round_d [0.0, 0.05], joint_d [0.0, 0.03], chips [0.0, 8000.0], stain_w [0.5, 20.0]);
                const NAMES: [(&str, &str); 4] = [("j0_count", "j0_aperture"), ("j1_count", "j1_aperture"), ("j2_count", "j2_aperture"), ("j3_count", "j3_aperture")];
                for (i, s) in p.sets.iter_mut().enumerate().take(4) {
                    k.push(Knob { name: NAMES[i].0, v: KnobRef::U(&mut s.count), lo: 1.0, hi: 60.0 });
                    k.push(Knob { name: NAMES[i].1, v: KnobRef::F(&mut s.aperture), lo: 0.3, hi: 6.0 });
                }
                k
            }
            Engine::Ground(p) => {
                let mut k = scalars!(p; bed_relief [0.0, 0.05]);
                const NAMES: [(&str, &str); 10] = [
                    ("f0_per_m2", "f0_size"), ("f1_per_m2", "f1_size"), ("f2_per_m2", "f2_size"), ("f3_per_m2", "f3_size"),
                    ("f4_per_m2", "f4_size"), ("f5_per_m2", "f5_size"), ("f6_per_m2", "f6_size"), ("f7_per_m2", "f7_size"),
                    ("f8_per_m2", "f8_size"), ("f9_per_m2", "f9_size"),
                ];
                for (i, f) in p.falls.iter_mut().enumerate().take(10) {
                    k.push(Knob { name: NAMES[i].0, v: KnobRef::F(&mut f.per_m2), lo: 0.0, hi: 120_000.0 });
                    // Size knob scales the upper end; the lower end follows in `fix_sizes`.
                    k.push(Knob { name: NAMES[i].1, v: KnobRef::F(&mut f.size.1), lo: 0.0005, hi: 0.4 });
                }
                k
            }
        };
        k.extend(scalars!(fin; patina_amp [0.0, 0.8], patina_cells [1.0, 16.0], patina_cover [0.0, 0.8], grit [0.0, 0.5]));
        k
    }

    /// Keep each fall's size range in proportion after its upper end moved.
    pub fn fix_sizes(&mut self, before: &[(f32, f32)]) {
        if let Engine::Ground(p) = &mut self.engine {
            for (f, b) in p.falls.iter_mut().zip(before) {
                if b.1 > 0.0 {
                    f.size.0 = b.0 * f.size.1 / b.1;
                }
            }
        }
    }

    /// Size ranges of the falls (ground only).
    pub fn sizes(&self) -> Vec<(f32, f32)> {
        match &self.engine {
            Engine::Ground(p) => p.falls.iter().map(|f| f.size).collect(),
            _ => Vec::new(),
        }
    }

    /// Every component colour (linear), for palette fitting.
    pub fn colours(&mut self) -> Vec<&mut [f32; 3]> {
        match &mut self.engine {
            Engine::Bark(p) => vec![&mut p.col_face, &mut p.col_furrow, &mut p.col_inner, &mut p.col_edge],
            Engine::Masonry(p) => {
                let [a, b, c] = &mut p.stone;
                vec![a, b, c, &mut p.mortar, &mut p.plaster_col]
            }
            Engine::Rock(p) => {
                let [a, b, c] = &mut p.rock;
                let [d, e] = &mut p.chip;
                vec![a, b, c, d, e]
            }
            Engine::Ground(p) => {
                let mut v: Vec<&mut [f32; 3]> = vec![&mut p.soil, &mut p.soil_damp];
                for f in p.falls.iter_mut() {
                    v.push(&mut f.fresh);
                    v.push(&mut f.dry);
                }
                v
            }
        }
    }

    /// Text form.
    pub fn to_text(&mut self) -> String {
        let mut t = format!("mapsynth 1\nname {}\nscan {}\nengine {}\nalign_grain {}\n", self.name, self.scan, self.engine_name(), self.align_grain as u8);
        let seed = *self.seed();
        let size = *self.size_m();
        t += &format!("seed {seed}\nsize_m {size}\n");
        if let Engine::Bark(p) = &self.engine {
            t += &format!("years {}\nr0 {}\nfollow {}\n", p.years, p.r0, p.follow);
        }
        if let Engine::Ground(p) = &self.engine {
            t += &format!("soil_rough {}\n", p.soil_rough);
        }
        if let Engine::Rock(p) = &self.engine {
            t += &format!("facets {}\n", p.facets);
        }
        if let Engine::Masonry(p) = &self.engine {
            t += &format!("bond {}\n", match p.bond { Bond::Ashlar => "ashlar", Bond::Setts => "setts", Bond::Cobble => "cobble" });
        }
        if !matches!(self.engine, Engine::Ground(_)) {
            for k in self.knobs() {
                if !(k.name.starts_with('j') && k.name.as_bytes().get(1).is_some_and(u8::is_ascii_digit)) && !matches!(k.name, "patina_amp" | "patina_cells" | "patina_cover" | "grit") {
                    t += &format!("{} {}\n", k.name, k.v.get());
                }
            }
        } else if let Engine::Ground(p) = &self.engine {
            t += &format!("bed_relief {}\n", p.bed_relief);
        }
        match &self.engine {
            Engine::Masonry(p) => {
                for (i, c) in p.stone.iter().enumerate() {
                    t += &format!("stone{i} {}\n", fmt3(c));
                }
                t += &format!("mortar {}\nplaster_col {}\n", fmt3(&p.mortar), fmt3(&p.plaster_col));
                if !p.swatches.is_empty() {
                    t += "swatches";
                    for (c, w) in &p.swatches {
                        t += &format!(" {} {:.4}", fmt3(c), w);
                    }
                    t += "\n";
                }
            }
            Engine::Bark(p) => {
                for (n, c) in [("col_face", &p.col_face), ("col_furrow", &p.col_furrow), ("col_inner", &p.col_inner), ("col_edge", &p.col_edge), ("col_wood", &p.col_wood), ("col_moss", &p.col_moss)] {
                    t += &format!("{n} {}\n", fmt3(c));
                }
            }
            Engine::Rock(p) => {
                for (i, c) in p.rock.iter().enumerate() {
                    t += &format!("rock{i} {}\n", fmt3(c));
                }
                for (i, c) in p.chip.iter().enumerate() {
                    t += &format!("chip{i} {}\n", fmt3(c));
                }
                for s in &p.sets {
                    t += &format!("joint {} {} {} {} {}\n", s.angle, s.spread, s.count, s.length, s.aperture);
                }
            }
            Engine::Ground(p) => {
                t += &format!("soil {}\nsoil_damp {}\n", fmt3(&p.soil), fmt3(&p.soil_damp));
                for f in &p.falls {
                    t += &format!(
                        "fall {} {} {} {} {} {} {} {} {} {}\n",
                        kind_name(f.kind),
                        f.per_m2,
                        f.size.0,
                        f.size.1,
                        f.age.0,
                        f.age.1,
                        f.clump,
                        f.clump_m,
                        fmt3(&f.fresh),
                        fmt3(&f.dry)
                    );
                }
            }
        }
        let f = &self.finish;
        t += &format!("finish {} {} {} {} {}\n", f.patina_amp, f.patina_cells, f.patina_cover, f.grit, fmt3(&f.patina_col));
        if let Some(s) = self.score {
            t += &format!("score {} {} {} {}\n", s[0], s[1], s[2], s[3]);
        }
        if let Some(c) = &self.calib {
            t += "calib\n";
            t += &c.to_text();
        }
        t
    }

    /// Parse the text form.
    pub fn from_text(s: &str) -> Option<Preset> {
        let mut lines = s.lines();
        // files from before the project was renamed start with its old name
        if !matches!(lines.next()?.trim(), "mapsynth 1" | "matsynth 1") {
            return None;
        }
        let mut kv: Vec<(String, Vec<String>)> = Vec::new();
        let mut calib = None;
        while let Some(l) = lines.next() {
            let l = l.trim();
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            if l == "calib" {
                let rest: Vec<&str> = lines.by_ref().take(3).collect();
                calib = Calib::from_text(&rest.join("\n"));
                break;
            }
            let mut w = l.split_whitespace();
            let k = w.next()?.to_string();
            kv.push((k, w.map(str::to_string).collect()));
        }
        let get = |k: &str| kv.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
        let f1 = |k: &str| get(k).and_then(|v| v.first().and_then(|x| x.parse::<f32>().ok()));
        let c3 = |v: &[String]| -> Option<[f32; 3]> { Some([v.first()?.parse().ok()?, v.get(1)?.parse().ok()?, v.get(2)?.parse().ok()?]) };
        let engine = match get("engine")?.first()?.as_str() {
            "bark" => Engine::Bark(BarkParams::default()),
            "rock" => Engine::Rock(RockParams { sets: Vec::new(), ..rock::rock_face(7) }),
            "ground" => Engine::Ground(GroundParams { falls: Vec::new(), ..ground::forest_floor(7) }),
            "masonry" => Engine::Masonry(masonry::ashlar(7)),
            _ => return None,
        };
        let mut p = Preset::new(&get("name")?.first()?.clone(), &get("scan")?.first()?.clone(), engine);
        p.align_grain = f1("align_grain").map(|v| v != 0.0).unwrap_or(p.align_grain);
        *p.seed() = get("seed").and_then(|v| v.first()?.parse().ok()).unwrap_or(7);
        *p.size_m() = f1("size_m")?;
        // Shape scalars.
        let names: Vec<&'static str> = p.knobs().iter().map(|k| k.name).collect();
        for n in names {
            if let Some(v) = f1(n) {
                for mut k in p.knobs() {
                    if k.name == n {
                        k.v.set(v);
                    }
                }
            }
        }
        match &mut p.engine {
            Engine::Masonry(m) => {
                m.bond = match get("bond")?.first()?.as_str() {
                    "setts" => Bond::Setts,
                    "cobble" => Bond::Cobble,
                    _ => Bond::Ashlar,
                };
                for i in 0..3 {
                    m.stone[i] = c3(&get(&format!("stone{i}"))?)?;
                }
                m.mortar = c3(&get("mortar")?)?;
                m.plaster_col = c3(&get("plaster_col")?)?;
                if let Some(v) = get("swatches") {
                    let f: Vec<f32> = v.iter().filter_map(|x| x.parse().ok()).collect();
                    m.swatches = f.chunks_exact(4).map(|c| ([c[0], c[1], c[2]], c[3])).collect();
                }
            }
            Engine::Bark(b) => {
                b.years = f1("years").map(|v| v as u32).unwrap_or(b.years);
                b.r0 = f1("r0").unwrap_or(b.r0);
                b.follow = f1("follow").unwrap_or(b.follow);
                b.col_face = c3(&get("col_face")?)?;
                b.col_furrow = c3(&get("col_furrow")?)?;
                b.col_inner = c3(&get("col_inner")?)?;
                b.col_edge = c3(&get("col_edge")?)?;
                if let Some(c) = get("col_wood").and_then(|v| c3(&v)) {
                    b.col_wood = c;
                }
                if let Some(c) = get("col_moss").and_then(|v| c3(&v)) {
                    b.col_moss = c;
                }
            }
            Engine::Rock(r) => {
                r.facets = f1("facets").map(|v| v as i32).unwrap_or(r.facets);
                for i in 0..3 {
                    r.rock[i] = c3(&get(&format!("rock{i}"))?)?;
                }
                for i in 0..2 {
                    r.chip[i] = c3(&get(&format!("chip{i}"))?)?;
                }
                for (k, v) in &kv {
                    if k == "joint" {
                        let f: Vec<f32> = v.iter().filter_map(|x| x.parse().ok()).collect();
                        if f.len() == 5 {
                            r.sets.push(JointSet { angle: f[0], spread: f[1], count: f[2] as usize, length: f[3], aperture: f[4] });
                        }
                    }
                }
            }
            Engine::Ground(g) => {
                g.soil_rough = f1("soil_rough").unwrap_or(g.soil_rough);
                g.bed_relief = f1("bed_relief").unwrap_or(g.bed_relief);
                g.soil = c3(&get("soil")?)?;
                g.soil_damp = c3(&get("soil_damp")?)?;
                for (k, v) in &kv {
                    if k == "fall" && v.len() == 14 {
                        let f: Vec<f32> = v[1..].iter().filter_map(|x| x.parse().ok()).collect();
                        if f.len() == 13 {
                            g.falls.push(Fall {
                                kind: kind_parse(&v[0])?,
                                per_m2: f[0],
                                size: (f[1], f[2]),
                                age: (f[3], f[4]),
                                clump: f[5],
                                clump_m: f[6],
                                fresh: [f[7], f[8], f[9]],
                                dry: [f[10], f[11], f[12]],
                            });
                        }
                    }
                }
            }
        }
        if let Some(v) = get("finish") {
            let f: Vec<f32> = v.iter().filter_map(|x| x.parse().ok()).collect();
            if f.len() == 7 {
                p.finish = Finish { patina_amp: f[0], patina_cells: f[1], patina_cover: f[2], grit: f[3], patina_col: [f[4], f[5], f[6]] };
            }
        }
        // Ground fall sizes are read above; the knob pass ran before falls existed.
        if let Some(sc) = get("score") {
            let f: Vec<f32> = sc.iter().filter_map(|x| x.parse().ok()).collect();
            if f.len() == 4 {
                p.score = Some([f[0], f[1], f[2], f[3]]);
            }
        }
        p.calib = calib;
        Some(p)
    }
}

/// Starting points the fitter tries for each engine.
pub fn templates(engine: &str) -> Vec<Preset> {
    match engine {
        "bark" => vec![
            Preset::new("bark", "", Engine::Bark(BarkParams::default())),
            // Old trunk with branch scars; moss is set from the scan's green by the fitter.
            Preset::new("scarred", "", Engine::Bark(BarkParams { knots: 4.0, ..BarkParams::default() })),
            // Shingled bark: lens-shaped shards along a leaning grain instead of round flakes.
            Preset::new("shingle", "", Engine::Bark(BarkParams { shards: 4.0, shard_len: 80.0, shard_wid: 16.0, shard_lift: 0.0025, flake_density: 0.0, scale_lift: 0.001, lean: 1.0, tip: 0.35, crit_width: 260.0, depth_max: 0.004, ..BarkParams::default() })),
        ],
        "rock" => vec![Preset::new("rock", "", Engine::Rock(rock::rock_face(7)))],
        "masonry" => vec![
            Preset::new("ashlar", "", Engine::Masonry(masonry::ashlar(7))),
            Preset::new("setts", "", Engine::Masonry(masonry::setts(7))),
            Preset::new("cobble", "", Engine::Masonry(masonry::cobble(7))),
            Preset::new("plastered", "", Engine::Masonry(masonry::plastered(7))),
            Preset::new("asphalt", "", Engine::Masonry(masonry::asphalt(7))),
        ],
        _ => vec![
            Preset::new("litter", "", Engine::Ground(ground::forest_floor(7))),
            Preset::new("mud", "", Engine::Ground(ground::mud_leaves(7))),
            Preset::new("gravel", "", Engine::Ground(ground::gravel(7))),
            Preset::new("grass", "", Engine::Ground(ground::grass(7))),
            Preset::new("sand", "", Engine::Ground(ground::sand(7))),
            Preset::new("leaves", "", Engine::Ground(ground::leaves(7))),
        ],
    }
}
