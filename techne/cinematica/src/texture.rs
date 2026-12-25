//! Procedural surface maps — port of the kit's `lib/textures.py`. Fifteen seamless, channel-packed,
//! NON-colour maps; every map is `R` = tone, `G` = height (for bump), `B` = mask; colours are built
//! in the shaders (`material.rs`).
//!
//! OWNER: artista SUPERFÍCIES.
//! name       base px  tile     R                       G                   B
//! brick      1024     5.2 m    per-brick tone          relief              1 = brick face, 0 = mortar
//! stucco     1024     6.0 m    mottling, repairs       trowel, cracks      crack / peeled coat
//! roof       1024     10 m     patchy coating tone     seams, blisters     grime, ponding rings
//! asphalt    1024     8.0 m    aggregate tone          aggregate, cracks   cracks + tar sealant
//! sidewalk   1024     6.096 m  per-flag tone           joints, broom       gum, spills, dirty joints
//! gravel     512      2.0 m    per-stone tone          stone domes         gaps
//! asph_macro 512      40 m     utility cuts            long sealed cracks  oil / stains
//! pavers     512      3.2 m    per-paver tone          relief              1 = paver face
//! limestone  512      3.6 m    per-block tone, pits    joints, pits        soot crust
//! concrete   512      3.0 m    mottling, boards        boards, bug holes   pits, stains
//! galv       512      1.5 m    spangle                 dents, scratches    white rust / dirt
//! rust       512      2.0 m    dark to bright rust     flaking             threshold for paint loss
//! wood       512      2.4 m    per-plank tone, grain   grain, gaps         weather stains
//! streaks    512×1024 8x16 m   dark run-off            rust run-off        fine drips
//! grime      512      any      large blotches          mid stains          fine grit
//!
//! The kit's reference implementation lives in the skill repo's `library/lib/textures.py`
//! (numpy/scipy: spectral fbm, periodic Voronoi cells, box blur, warps). Here the same recipes are
//! rebuilt in pure Rust with the engine's own periodic noise (`math.rs`): every helper is periodic
//! with wrap — seeded value-noise fbm whose octaves double the lattice period (`pn2`), periodic
//! Voronoi in a 3×3 cell window, periodic bilinear warp/roll/zoom, wrap-around Gaussian / triple
//! box blur, wrapped splats and random-walk cracks.
//!
//! Resolutions follow `dims()` below (1024 for brick/stucco/roof/asphalt/sidewalk, 512 for the
//! rest; `streaks` is 512×1024 so its pixels stay square over 8×16 m). They are 4× (resp. 2×)
//! coarser than the kit's 4096/2048 PNGs, so pixel-space parameters (crack widths, noise cutoffs)
//! were kept as in the kit while walk lengths are scaled by tile fraction.

use crate::math::*;
use rayon::prelude::*;
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, OnceLock, RwLock};

/// All map names, in generation order.
pub const NAMES: [&str; 15] = [
    "grime",
    "streaks",
    "brick",
    "stucco",
    "roof",
    "asphalt",
    "sidewalk",
    "gravel",
    "asph_macro",
    "pavers",
    "limestone",
    "concrete",
    "galv",
    "rust",
    "wood",
];

/// Tile size in metres of each map (`TILE` in the kit).
pub fn tile(name: &str) -> f32 {
    match name {
        "brick" => 5.2,
        "stucco" => 6.0,
        "roof" => 10.0,
        "asphalt" => 8.0,
        "sidewalk" => 6.096,
        "gravel" => 2.0,
        "asph_macro" => 40.0,
        "pavers" => 3.2,
        "limestone" => 3.6,
        "concrete" => 3.0,
        "galv" => 1.5,
        "rust" => 2.0,
        "wood" => 2.4,
        "streaks" => 8.0,
        _ => 1.0,
    }
}

/// Resolution (px) of a map by name (first component; see [`dims`]).
pub fn size_of(name: &str) -> usize {
    dims(name).0
}

/// Pixel size `(w, h)` of a map by name. Row 0 is v = 0; `streaks` is 512×1024 (8 m × 16 m).
pub fn dims(name: &str) -> (usize, usize) {
    match name {
        "brick" | "stucco" | "roof" | "asphalt" | "sidewalk" => (1024, 1024),
        "streaks" => (512, 1024),
        _ => (512, 512),
    }
}

/// One channel-packed map: `px[row * w + col] = [tone, height, mask]`, row 0 = v 0, tileable.
#[derive(Clone, Debug)]
pub struct Map {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[f32; 3]>,
}
impl Map {
    pub fn flat(w: usize, h: usize, c: [f32; 3]) -> Map {
        Map {
            w: w.max(1),
            h: h.max(1),
            px: vec![c; w.max(1) * h.max(1)],
        }
    }
    /// Bilinear sample with wrap; `u, v` in tile units (1.0 = one tile).
    #[inline]
    pub fn sample(&self, u: f32, v: f32) -> [f32; 3] {
        let wf = self.w as f32;
        let hf = self.h as f32;
        let wi = self.w as i32;
        let hi = self.h as i32;
        // pixel centres sit at (i + 0.5) / n, so texel index i corresponds to u = (i + 0.5) / n
        let x = frac(u) * wf - 0.5;
        let y = frac(v) * hf - 0.5;
        let xf = x.floor();
        let yf = y.floor();
        let (fx, fy) = (x - xf, y - yf);
        let (x0, y0) = (xf as i32, yf as i32);
        let ix0 = x0.rem_euclid(wi) as usize;
        let ix1 = (x0 + 1).rem_euclid(wi) as usize;
        let iy0 = y0.rem_euclid(hi) as usize * self.w;
        let iy1 = (y0 + 1).rem_euclid(hi) as usize * self.w;
        let a = self.px[iy0 + ix0];
        let b = self.px[iy0 + ix1];
        let c = self.px[iy1 + ix0];
        let d = self.px[iy1 + ix1];
        let mut o = [0.0f32; 3];
        for k in 0..3 {
            let top = a[k] + (b[k] - a[k]) * fx;
            let bot = c[k] + (d[k] - c[k]) * fx;
            o[k] = top + (bot - top) * fy;
        }
        o
    }
    /// Write the map as an RGB PNG (16-bit) for the texture library in the vault.
    pub fn write_png(&self, path: &Path) -> Result<(), String> {
        if let Some(d) = path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let img = image::ImageBuffer::<image::Rgb<u16>, _>::from_fn(
            self.w as u32,
            self.h as u32,
            |x, y| {
                let p = self.px[y as usize * self.w + x as usize];
                image::Rgb([
                    (sat(p[0]) * 65535.0 + 0.5) as u16,
                    (sat(p[1]) * 65535.0 + 0.5) as u16,
                    (sat(p[2]) * 65535.0 + 0.5) as u16,
                ])
            },
        );
        img.save(path).map_err(|e| e.to_string())
    }
}

/// Position of a map name inside [`NAMES`] (hot path of `lookup`: a literal match, no hashing).
#[inline]
fn map_idx(name: &str) -> Option<usize> {
    Some(match name {
        "grime" => 0,
        "streaks" => 1,
        "brick" => 2,
        "stucco" => 3,
        "roof" => 4,
        "asphalt" => 5,
        "sidewalk" => 6,
        "gravel" => 7,
        "asph_macro" => 8,
        "pavers" => 9,
        "limestone" => 10,
        "concrete" => 11,
        "galv" => 12,
        "rust" => 13,
        "wood" => 14,
        _ => return None,
    })
}

/// The library of generated maps, built once and shared. A fixed 15-slot table indexed by name so
/// the shading hot path never touches a `HashMap`.
#[derive(Clone, Default)]
pub struct Maps {
    maps: [Option<Arc<Map>>; 15],
}
impl Maps {
    /// Generate every map in [`NAMES`] into memory (deterministic; maps are built in parallel).
    pub fn generate() -> Maps {
        let built: Vec<(usize, Arc<Map>)> = NAMES
            .par_iter()
            .map(|n| (map_idx(n).unwrap_or(0), Arc::new(generate(n))))
            .collect();
        let mut maps: [Option<Arc<Map>>; 15] = std::array::from_fn(|_| None);
        for (i, m) in built {
            maps[i] = Some(m);
        }
        Maps { maps }
    }
    pub fn get(&self, name: &str) -> Option<&Map> {
        map_idx(name).and_then(|i| self.maps[i].as_deref())
    }
    #[inline]
    pub fn get_idx(&self, i: usize) -> Option<&Map> {
        self.maps.get(i).and_then(|m| m.as_deref())
    }
    /// Material lookup: `p` in metres, scaled by `tile` (metres per repeat), `aspect`, rotated by
    /// `rot` radians and shifted by `shift` (tile units). Port of `G.img` in `lib/mats/base.py`.
    #[inline]
    pub fn lookup(
        &self,
        name: &str,
        p: [f32; 2],
        tile_m: f32,
        aspect: f32,
        shift: [f32; 2],
        rot: f32,
    ) -> [f32; 3] {
        let Some(m) = map_idx(name).and_then(|i| self.maps[i].as_deref()) else {
            return [0.5, 0.5, 0.5];
        };
        self.sample_map(m, p, tile_m, aspect, shift, rot)
    }
    #[inline]
    fn sample_map(
        &self,
        m: &Map,
        p: [f32; 2],
        tile_m: f32,
        aspect: f32,
        shift: [f32; 2],
        rot: f32,
    ) -> [f32; 3] {
        let s = 1.0 / tile_m.max(1e-6);
        let (mut x, mut y) = (p[0] * s, p[1] * s * aspect);
        if rot != 0.0 {
            let (sn, cs) = rot.sin_cos();
            let (nx, ny) = (x * cs - y * sn, x * sn + y * cs);
            x = nx;
            y = ny;
        }
        m.sample(x + shift[0], y + shift[1])
    }
    /// Write all maps as `<dir>/<name>.png`.
    pub fn write_pngs(&self, dir: &Path) -> Result<usize, String> {
        let mut n = 0;
        for name in NAMES {
            if let Some(m) = self.get(name) {
                m.write_png(&dir.join(format!("{name}.png")))?;
                n += 1;
            }
        }
        Ok(n)
    }
}

// =================================================================================================
// Image textures (PNG artwork of the sign / billboard / LED materials)
// =================================================================================================
//
// The kit's `source/lib/mats/signs.py` and `r2.py` sample PNG artwork from
// `<kit>/source/textures/...`. The crate ships those PNGs unmodified under
// `cinematica/assets/textures/...` (MIT, see `assets/textures/LEIA-ME.md`) and resolves the
// material paths (`textures/signs/bb1_art.png`, `textures/r2_billboard.png`, ...) relative to
// that assets root:
//   1. `CINEMATICA_ASSETS_DIR` (or `CINEMATICA_ASSETS`) when set to an existing directory;
//   2. the crate's `assets/` directory (`CARGO_MANIFEST_DIR/assets` at build time — works for
//      `cargo run`/`cargo test` and the workspace examples);
//   3. paths relative to the running executable (`assets`, `../assets`, `../share/cinematica`,
//      `cinematica/assets`, ...);
//   4. paths relative to the current working directory (`cinematica/assets`, `techne/cinematica/assets`,
//      `assets`).
// No path outside the workspace/crate (e.g. `~/Documents`) is required at runtime.
//
// PNGs are decoded with the `image` crate, converted from sRGB to scene-linear at sample time via
// a 256-entry lookup table (bilinear filtering in linear space), row 0 = top of the PNG and v = 0
// at the bottom (Blender UV convention). Sampling defaults to clamp-to-edge (`EXTEND` in Blender)
// and can wrap (`REPEAT`) for scrolling LED tickers. A missing/failed image yields `None`, so the
// material keeps its deterministic scene-linear average fallback (`Shade::col`/`emit`).

static SRGB_LUT: OnceLock<[f32; 256]> = OnceLock::new();

#[inline]
fn srgb_lut() -> &'static [f32; 256] {
    SRGB_LUT.get_or_init(|| {
        let mut t = [0.0f32; 256];
        for (i, v) in t.iter_mut().enumerate() {
            let c = i as f32 / 255.0;
            *v = srgb_to_linear(c);
        }
        t
    })
}

/// Convert one sRGB-encoded channel (0..1) to scene-linear.
#[inline]
pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Decoded PNG artwork, stored as RGBA8 (sRGB, PNG row order) plus its scene-linear mean colour.
/// Linearization happens in the 256-entry LUT when sampling, which keeps memory reasonable for
/// the kit's 2k–4k sign textures while filtering correctly in linear light.
#[derive(Clone, Debug)]
pub struct ImageTex {
    pub w: usize,
    pub h: usize,
    rgba: Vec<u8>,
    avg: [f32; 3],
}

impl ImageTex {
    /// Build from top-down RGBA8 (sRGB) pixels. `mean` is computed in scene-linear light.
    pub fn from_rgba8(w: usize, h: usize, rgba: Vec<u8>) -> Result<ImageTex, String> {
        if w == 0 || h == 0 {
            return Err(format!("imagem vazia ({w}x{h})"));
        }
        if rgba.len() != w * h * 4 {
            return Err(format!(
                "buffer RGBA inválido: {} bytes para {w}x{h}",
                rgba.len()
            ));
        }
        let lut = srgb_lut();
        let mut sum = [0.0f64; 3];
        for px in rgba.chunks_exact(4) {
            sum[0] += lut[px[0] as usize] as f64;
            sum[1] += lut[px[1] as usize] as f64;
            sum[2] += lut[px[2] as usize] as f64;
        }
        let inv = 1.0 / (w * h) as f64;
        let avg = [
            (sum[0] * inv) as f32,
            (sum[1] * inv) as f32,
            (sum[2] * inv) as f32,
        ];
        Ok(ImageTex { w, h, rgba, avg })
    }

    /// Decode a PNG byte buffer (uses the `image` crate; PNG feature only in this crate).
    pub fn from_png_bytes(bytes: &[u8]) -> Result<ImageTex, String> {
        let dynimg = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
            .map_err(|e| format!("PNG inválido: {e}"))?;
        let rgba = dynimg.to_rgba8();
        let (w, h) = (rgba.width() as usize, rgba.height() as usize);
        ImageTex::from_rgba8(w, h, rgba.into_raw())
    }

    /// Load a PNG from disk.
    pub fn load(path: &Path) -> Result<ImageTex, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        ImageTex::from_png_bytes(&bytes)
    }

    /// Scene-linear mean RGB (alpha ignored); also the fallback colour used by materials.
    pub fn mean(&self) -> [f32; 3] {
        self.avg
    }

    #[inline]
    fn texel(&self, ix: usize, iy: usize) -> [f32; 4] {
        let i = (iy * self.w + ix) * 4;
        let lut = srgb_lut();
        [
            lut[self.rgba[i] as usize],
            lut[self.rgba[i + 1] as usize],
            lut[self.rgba[i + 2] as usize],
            self.rgba[i + 3] as f32 / 255.0,
        ]
    }

    /// Bilinear RGBA sample (linear RGB + linear alpha). `uv` is bottom-left origin (v=0 bottom);
    /// `wrap = false` clamps to the edge (`EXTEND`), `wrap = true` repeats (`REPEAT`).
    #[inline]
    pub fn sample_rgba_wrap(&self, uv: [f32; 2], wrap: bool) -> [f32; 4] {
        let wf = self.w as f32;
        let hf = self.h as f32;
        let (u, v) = if wrap {
            (frac(uv[0]), frac(uv[1]))
        } else {
            (uv[0].clamp(0.0, 1.0), uv[1].clamp(0.0, 1.0))
        };
        let x = u * wf - 0.5;
        let y = (1.0 - v) * hf - 0.5;
        let xf = x.floor();
        let yf = y.floor();
        let (fx, fy) = (x - xf, y - yf);
        let (x0, y0) = (xf as i32, yf as i32);
        let iw = self.w as i32;
        let ih = self.h as i32;
        let map_x = |i: i32| -> usize {
            if wrap {
                i.rem_euclid(iw) as usize
            } else {
                i.clamp(0, iw - 1) as usize
            }
        };
        let map_y = |i: i32| -> usize {
            if wrap {
                i.rem_euclid(ih) as usize
            } else {
                i.clamp(0, ih - 1) as usize
            }
        };
        let (x0i, x1i) = (map_x(x0), map_x(x0 + 1));
        let (y0i, y1i) = (map_y(y0), map_y(y0 + 1));
        let a = self.texel(x0i, y0i);
        let b = self.texel(x1i, y0i);
        let c = self.texel(x0i, y1i);
        let d = self.texel(x1i, y1i);
        let mut o = [0.0f32; 4];
        for k in 0..4 {
            let top = a[k] + (b[k] - a[k]) * fx;
            let bot = c[k] + (d[k] - c[k]) * fx;
            o[k] = top + (bot - top) * fy;
        }
        o
    }

    /// Bilinear RGB sample, clamp-to-edge.
    #[inline]
    pub fn sample(&self, uv: [f32; 2]) -> [f32; 3] {
        let p = self.sample_rgba_wrap(uv, false);
        [p[0], p[1], p[2]]
    }

    /// Bilinear RGB sample with optional repeat.
    #[inline]
    pub fn sample_wrap(&self, uv: [f32; 2], wrap: bool) -> [f32; 3] {
        let p = self.sample_rgba_wrap(uv, wrap);
        [p[0], p[1], p[2]]
    }

    /// Bilinear RGBA sample, clamp-to-edge.
    #[inline]
    pub fn sample_rgba(&self, uv: [f32; 2]) -> [f32; 4] {
        self.sample_rgba_wrap(uv, false)
    }
}

/// Resolve the crate's assets directory without relying on user-home paths. See the section
/// comment above for the search order.
pub fn assets_root() -> PathBuf {
    for var in ["CINEMATICA_ASSETS_DIR", "CINEMATICA_ASSETS"] {
        if let Ok(v) = std::env::var(var) {
            let p = PathBuf::from(v);
            if p.is_dir() {
                return p;
            }
        }
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut cands: Vec<PathBuf> = vec![manifest.clone()];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for rel in [
                "assets",
                "../assets",
                "../share/cinematica/assets",
                "../../cinematica/assets",
                "../../../cinematica/assets",
                "../../../assets",
                "../../../../cinematica/assets",
                "../../../../assets",
            ] {
                cands.push(dir.join(rel));
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        for rel in [
            "assets",
            "cinematica/assets",
            "techne/cinematica/assets",
            "../cinematica/assets",
            "../assets",
        ] {
            cands.push(cwd.join(rel));
        }
    }
    for c in &cands {
        if c.is_dir() {
            return c.clone();
        }
    }
    manifest
}

/// Cache of decoded PNG artwork shared by the worker threads of one render (and reusable across
/// renders by callers of [`crate::render::render_with_textures`]).
pub struct TextureBank {
    root: PathBuf,
    cache: RwLock<HashMap<String, Option<Arc<ImageTex>>>>,
}

impl Default for TextureBank {
    fn default() -> Self {
        TextureBank::new()
    }
}

impl TextureBank {
    /// Bank rooted at [`assets_root`].
    pub fn new() -> TextureBank {
        TextureBank::with_root(assets_root())
    }

    /// Bank rooted at an explicit assets directory (e.g. a packaged resource folder, or a temp
    /// directory in tests). Material paths are resolved as `<root>/<material path>`.
    pub fn with_root(root: impl Into<PathBuf>) -> TextureBank {
        TextureBank {
            root: root.into(),
            cache: RwLock::new(HashMap::new()),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Full path of a kit-relative material image path (`textures/signs/...`). Rejects `..`.
    pub fn resolve(&self, rel: &str) -> Option<PathBuf> {
        let p = Path::new(rel);
        if p.is_absolute() {
            return Some(p.to_path_buf());
        }
        if p.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        }) {
            return None;
        }
        Some(self.root.join(p))
    }

    /// Load (or fetch from the cache) one image by its kit-relative path. Missing/broken files
    /// cache `None` so the material's average fallback stays in effect.
    pub fn load(&self, rel: &str) -> Option<Arc<ImageTex>> {
        if let Ok(g) = self.cache.read() {
            if let Some(v) = g.get(rel) {
                return v.clone();
            }
        }
        let loaded: Option<Arc<ImageTex>> = self
            .resolve(rel)
            .and_then(|p| ImageTex::load(&p).ok())
            .map(Arc::new);
        if let Ok(mut g) = self.cache.write() {
            g.insert(rel.to_string(), loaded.clone());
        }
        loaded
    }

    /// Preload a list of paths (used by the renderer to warm the cache before its parallel loop).
    pub fn preload(&self, rels: &[&str]) {
        for r in rels {
            let _ = self.load(r);
        }
    }

    /// Sample a cached image in scene-linear RGB. Returns `None` when the file is absent/invalid
    /// (callers keep the material's deterministic average fallback).
    pub fn sample(&self, rel: &str, uv: [f32; 2], wrap: bool) -> Option<[f32; 3]> {
        let img = self.load(rel)?;
        Some(img.sample_wrap(uv, wrap))
    }

    /// Sample RGBA (linear RGB + alpha) for callers that need a mask/alpha channel.
    pub fn sample_rgba(&self, rel: &str, uv: [f32; 2], wrap: bool) -> Option<[f32; 4]> {
        let img = self.load(rel)?;
        Some(img.sample_rgba_wrap(uv, wrap))
    }

    /// Mean scene-linear colour of an image, if loaded.
    pub fn mean(&self, rel: &str) -> Option<[f32; 3]> {
        Some(self.load(rel)?.mean())
    }

    /// Number of cache entries (loaded or failed).
    pub fn cached_len(&self) -> usize {
        self.cache.read().map(|g| g.len()).unwrap_or(0)
    }
}

// =================================================================================================
// Periodic noise toolkit (pure Rust replacement for the numpy/scipy helpers of lib/textures.py)
// =================================================================================================

/// One scalar field covering the tile, row 0 = v 0.
#[derive(Clone)]
struct Field {
    w: usize,
    h: usize,
    d: Vec<f32>,
}
impl Field {
    fn zeros(w: usize, h: usize) -> Field {
        Field {
            w,
            h,
            d: vec![0.0; w * h],
        }
    }
    #[inline]
    fn get_w(&self, x: i32, y: i32) -> f32 {
        let w = self.w as i32;
        let h = self.h as i32;
        self.d[y.rem_euclid(h) as usize * self.w + x.rem_euclid(w) as usize]
    }
    /// Build a field from a function of `(u, v, x, y)` (tile coordinates and pixel index); rows
    /// run in parallel.
    fn from_fn(w: usize, h: usize, f: impl Fn(f32, f32, usize, usize) -> f32 + Sync) -> Field {
        let mut d = vec![0.0f32; w * h];
        let fw = w as f32;
        let fh = h as f32;
        d.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            let v = (y as f32 + 0.5) / fh;
            for (x, o) in row.iter_mut().enumerate() {
                *o = f((x as f32 + 0.5) / fw, v, x, y);
            }
        });
        Field { w, h, d }
    }
    /// Zero mean, unit standard deviation (what the kit's spectral `fbm` returns).
    fn normalize(&mut self) {
        let n = self.d.len() as f64;
        if n == 0.0 {
            return;
        }
        let mut sum = 0.0f64;
        for &v in &self.d {
            sum += v as f64;
        }
        let mean = sum / n;
        let mut var = 0.0f64;
        for &v in &self.d {
            let t = v as f64 - mean;
            var += t * t;
        }
        let sd = (var / n).sqrt();
        if sd > 1e-12 {
            let (m, s) = (mean as f32, (1.0 / sd) as f32);
            for v in &mut self.d {
                *v = (*v - m) * s;
            }
        } else {
            for v in &mut self.d {
                *v = 0.0;
            }
        }
    }
    /// Bilinear sample with wrap at pixel-index coordinates (integer = pixel centre).
    #[inline]
    fn sample_px(&self, x: f32, y: f32) -> f32 {
        let xf = x.floor();
        let yf = y.floor();
        let (fx, fy) = (x - xf, y - yf);
        let (x0, y0) = (xf as i32, yf as i32);
        let a = self.get_w(x0, y0);
        let b = self.get_w(x0 + 1, y0);
        let c = self.get_w(x0, y0 + 1);
        let d = self.get_w(x0 + 1, y0 + 1);
        let top = a + (b - a) * fx;
        let bot = c + (d - c) * fx;
        top + (bot - top) * fy
    }
    fn max_assign(&mut self, o: &Field) {
        for (a, b) in self.d.iter_mut().zip(o.d.iter()) {
            if *b > *a {
                *a = *b;
            }
        }
    }
    fn clamp01(&mut self) {
        for v in &mut self.d {
            *v = sat(*v);
        }
    }
    fn scale(&mut self, k: f32) {
        for v in &mut self.d {
            *v *= k;
        }
    }
}

#[inline]
fn seed_of(s: &str) -> u32 {
    crc32(s.as_bytes()) ^ 0x5bd1_e995
}

/// Integer lattice hash (avalanche mix) used by the periodic noise, Voronoi jitter and splats.
#[inline]
fn h2u(ix: i32, iy: i32, seed: u32) -> u32 {
    let mut h = (ix as u32).wrapping_mul(0x9E37_79B1)
        ^ (iy as u32).wrapping_mul(0x85EB_CA77)
        ^ seed.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    h
}
/// Hash to [0, 1).
#[inline]
fn h2(ix: i32, iy: i32, seed: u32) -> f32 {
    ((h2u(ix, iy, seed) >> 8) as f32) * (1.0 / 16_777_216.0)
}

/// Periodic 2-D value noise in [-1, 1] with independent lattice periods `px`, `py`.
#[inline]
fn pn2(x: f32, y: f32, px: i32, py: i32, seed: u32) -> f32 {
    let xf = x.floor();
    let yf = y.floor();
    let fx = x - xf;
    let fy = y - yf;
    let (xi, yi) = (xf as i32, yf as i32);
    let x0 = xi.rem_euclid(px);
    let x1 = (xi + 1).rem_euclid(px);
    let y0 = yi.rem_euclid(py);
    let y1 = (yi + 1).rem_euclid(py);
    let a = h2(x0, y0, seed);
    let b = h2(x1, y0, seed);
    let c = h2(x0, y1, seed);
    let d = h2(x1, y1, seed);
    let u = fx * fx * fx * (fx * (fx * 6.0 - 15.0) + 10.0);
    let v = fy * fy * fy * (fy * (fy * 6.0 - 15.0) + 10.0);
    let top = a + (b - a) * u;
    let bot = c + (d - c) * u;
    (top + (bot - top) * v) * 2.0 - 1.0
}

/// fbm builder: periodic value-noise octaves with power-law amplitudes (`beta`), a band cut
/// `lo..hi` in cycles per tile and anisotropy `ax`, `ay` (`ax < 1` stretches along x). The result
/// is zero-mean, unit-std like the kit's spectral `fbm(n, seed, beta, lo, hi, ax, ay)`.
#[derive(Clone, Copy)]
struct Fb {
    seed: u32,
    beta: f32,
    lo: f32,
    hi: f32,
    ax: f32,
    ay: f32,
}
impl Fb {
    fn new(seed: &str) -> Fb {
        Fb {
            seed: seed_of(seed),
            beta: 2.0,
            lo: 1.0,
            hi: 0.0,
            ax: 1.0,
            ay: 1.0,
        }
    }
    fn from_seed(seed: u32) -> Fb {
        Fb {
            seed,
            beta: 2.0,
            lo: 1.0,
            hi: 0.0,
            ax: 1.0,
            ay: 1.0,
        }
    }
    fn beta(mut self, b: f32) -> Fb {
        self.beta = b;
        self
    }
    fn band(mut self, lo: f32, hi: f32) -> Fb {
        self.lo = lo;
        self.hi = hi;
        self
    }
    fn lo(mut self, lo: f32) -> Fb {
        self.lo = lo;
        self
    }
    fn an(mut self, ax: f32, ay: f32) -> Fb {
        self.ax = ax;
        self.ay = ay;
        self
    }
    fn f(&self, n: usize) -> Field {
        self.wh(n, n)
    }
    fn wh(&self, w: usize, h: usize) -> Field {
        let base = self.seed;
        let hi = if self.hi <= 0.0 {
            w as f32 * 0.5
        } else {
            self.hi
        };
        let lim_x = w as f32 * 0.55;
        let lim_y = h as f32 * 0.55;
        let gain = (-0.5 * self.beta).exp2(); // octave amplitude ratio = 2^(-beta/2)
        let p0x = (self.lo * self.ax).round().max(1.0) as i32;
        let p0y = (self.lo * self.ay).round().max(1.0) as i32;
        let mut octs: Vec<(i32, i32, f32, f32, f32, u32)> = Vec::with_capacity(8);
        let (mut px, mut py, mut amp) = (p0x, p0y, 1.0f32);
        for o in 0..8u32 {
            let f = ((px * px + py * py) as f32).sqrt();
            if o > 0 && ((px as f32) > lim_x || (py as f32) > lim_y || f > hi * 1.5 || amp < 0.025)
            {
                break;
            }
            let mut r = Rng::new(((base as u64) << 8) ^ (o as u64 * 0x9E37_79B9 + 17));
            let ox = r.f32() * px as f32;
            let oy = r.f32() * py as f32;
            octs.push((
                px,
                py,
                amp,
                ox,
                oy,
                base.wrapping_add(o.wrapping_mul(0x9E37_79B9)),
            ));
            px = px.saturating_mul(2).min(1 << 20);
            py = py.saturating_mul(2).min(1 << 20);
            amp *= gain;
        }
        let mut f = Field::from_fn(w, h, |u, v, _, _| {
            let mut s = 0.0f32;
            for &(px, py, amp, ox, oy, sd) in &octs {
                s += amp * pn2(u * px as f32 + ox, v * py as f32 + oy, px, py, sd);
            }
            s
        });
        f.normalize();
        f
    }
}

/// Periodic Voronoi (`cells` in the kit): jittered `pts × pts` grid, searched over the 3×3
/// neighbourhood with wrap. Returns F1, F2 (in units of the mean spacing) and cell ids.
struct Cells {
    f1: Field,
    f2: Field,
    id: Vec<u32>,
}
fn cells(w: usize, h: usize, pts: usize, seed: &str, wob: f32, wf: f32) -> Cells {
    let p = pts as i32;
    let base = seed_of(seed);
    let wobf = if wob != 0.0 {
        let fx = Fb::from_seed(base ^ 0x1111_2222).beta(1.6).lo(wf).wh(w, h);
        let fy = Fb::from_seed(base ^ 0x3333_4444).beta(1.6).lo(wf).wh(w, h);
        Some((fx, fy))
    } else {
        None
    };
    let inv_x = pts as f32 / w as f32;
    let inv_y = pts as f32 / h as f32;
    let mut f1v = vec![0.0f32; w * h];
    let mut f2v = vec![0.0f32; w * h];
    let mut idv = vec![0u32; w * h];
    let compute_row = |y: usize, f1r: &mut [f32], f2r: &mut [f32], idr: &mut [u32]| {
        let qy0 = (y as f32 + 0.5) * inv_y;
        for x in 0..w {
            let i = y * w + x;
            let mut qx = (x as f32 + 0.5) * inv_x;
            let mut qy = qy0;
            if let Some((fx, fy)) = &wobf {
                qx += fx.d[i] * wob;
                qy += fy.d[i] * wob;
            }
            let cx = qx.floor() as i32;
            let cy = qy.floor() as i32;
            let mut d1 = f32::MAX;
            let mut d2 = f32::MAX;
            let mut best = 0u32;
            for dy in -1..=1 {
                let ny = cy + dy;
                let wy = ny.rem_euclid(p);
                for dx in -1..=1 {
                    let nx = cx + dx;
                    let wx = nx.rem_euclid(p);
                    // point of wrapped cell (wx, wy), unwrapped next to (nx, ny): jitter in [0, .95)
                    let ox = wx as f32 + h2(wx, wy, base) * 0.95 + (nx - wx) as f32;
                    let oy = wy as f32 + h2(wx, wy, base ^ 0x7777_1111) * 0.95 + (ny - wy) as f32;
                    let ddx = ox - qx;
                    let ddy = oy - qy;
                    let dd = ddx * ddx + ddy * ddy;
                    if dd < d1 {
                        d2 = d1;
                        d1 = dd;
                        best = wy as u32 * pts as u32 + wx as u32;
                    } else if dd < d2 {
                        d2 = dd;
                    }
                }
            }
            f1r[x] = d1.sqrt();
            f2r[x] = d2.sqrt();
            idr[x] = best;
        }
    };
    // rows in parallel (the closure only captures shared references and plain integers)
    f1v.par_chunks_mut(w)
        .zip(f2v.par_chunks_mut(w))
        .zip(idv.par_chunks_mut(w))
        .enumerate()
        .for_each(|(y, ((f1r, f2r), idr))| compute_row(y, f1r, f2r, idr));
    Cells {
        f1: Field { w, h, d: f1v },
        f2: Field { w, h, d: f2v },
        id: idv,
    }
}

/// `warp(img, dx, dy)`: sample `img` at pixel `(x + kx*dx, y + ky*dy)`, periodic bilinear.
fn warp_k(f: &Field, dx: &Field, dy: &Field, kx: f32, ky: f32) -> Field {
    let w = f.w;
    let mut o = Field::zeros(w, f.h);
    o.d.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let mut i = y * w;
        for (x, v) in row.iter_mut().enumerate() {
            *v = f.sample_px(x as f32 + dx.d[i] * kx, y as f32 + dy.d[i] * ky);
            i += 1;
        }
    });
    o
}

/// `np.roll(a, s, axis)` expressed as a fraction of the tile: positive `fx` shifts content right.
fn roll_px(f: &Field, fx: f32, fy: f32) -> Field {
    let (sx, sy) = (fx * f.w as f32, fy * f.h as f32);
    Field::from_fn(f.w, f.h, |_, _, x, y| {
        f.sample_px(x as f32 - sx, y as f32 - sy)
    })
}

/// `ndi.zoom(a, z, order=1, grid_mode=True, mode='grid-wrap')` for an integer factor.
fn zoom(f: &Field, z: usize) -> Field {
    let (ow, oh) = (f.w * z, f.h * z);
    let zf = z as f32;
    Field::from_fn(ow, oh, |_, _, x, y| {
        f.sample_px((x as f32 + 0.5) / zf - 0.5, (y as f32 + 0.5) / zf - 0.5)
    })
}

fn box_h(f: &Field, r: usize) -> Field {
    let w = f.w;
    let wi = w as i32;
    let ri = r as i32;
    let inv = 1.0 / (2 * r + 1) as f32;
    let mut o = Field::zeros(w, f.h);
    o.d.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let src = &f.d[y * w..(y + 1) * w];
        let mut sum = 0.0f32;
        for k in -ri..=ri {
            sum += src[k.rem_euclid(wi) as usize];
        }
        for (x, o) in row.iter_mut().enumerate() {
            *o = sum * inv;
            let add = src[(x as i32 + ri + 1).rem_euclid(wi) as usize];
            let sub = src[(x as i32 - ri).rem_euclid(wi) as usize];
            sum += add - sub;
        }
    });
    o
}
fn box_v(f: &Field, r: usize) -> Field {
    let (w, h) = (f.w, f.h);
    let hi = h as i32;
    let ri = r as i32;
    let inv = 1.0 / (2 * r + 1) as f32;
    let mut o = Field::zeros(w, h);
    for x in 0..w {
        let mut sum = 0.0f32;
        for k in -ri..=ri {
            sum += f.d[k.rem_euclid(hi) as usize * w + x];
        }
        for y in 0..h {
            o.d[y * w + x] = sum * inv;
            let add = f.d[(y as i32 + ri + 1).rem_euclid(hi) as usize * w + x];
            let sub = f.d[(y as i32 - ri).rem_euclid(hi) as usize * w + x];
            sum += add - sub;
        }
    }
    o
}

/// Periodic Gaussian blur (`ndi.gaussian_filter(..., mode='wrap')`): exact separable Gaussian for
/// small sigma, three box passes of matched variance for large sigma.
fn blur(f: &Field, sigma: f32) -> Field {
    if sigma <= 0.05 {
        return f.clone();
    }
    if sigma < 2.5 {
        let r = (sigma * 3.5).ceil() as i32;
        let mut k = vec![0.0f32; (2 * r + 1) as usize];
        let mut ks = 0.0f32;
        for i in -r..=r {
            let v = (-0.5 * (i as f32 / sigma).powi(2)).exp();
            k[(i + r) as usize] = v;
            ks += v;
        }
        for v in &mut k {
            *v /= ks;
        }
        let w = f.w;
        let mut t = Field::zeros(w, f.h);
        t.d.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            for (x, o) in row.iter_mut().enumerate() {
                let mut acc = 0.0f32;
                for (j, &kv) in k.iter().enumerate() {
                    acc += kv * f.get_w(x as i32 + j as i32 - r, y as i32);
                }
                *o = acc;
            }
        });
        let mut o = Field::zeros(w, f.h);
        o.d.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            for (x, o) in row.iter_mut().enumerate() {
                let mut acc = 0.0f32;
                for (j, &kv) in k.iter().enumerate() {
                    acc += kv * t.get_w(x as i32, y as i32 + j as i32 - r);
                }
                *o = acc;
            }
        });
        o
    } else {
        // variance of one box of half-width r is r(r+1)/3; three of them give r(r+1) ~ sigma^2
        let r = (((1.0 + 4.0 * sigma * sigma).sqrt() - 1.0) * 0.5)
            .round()
            .max(1.0) as usize;
        let mut a = f.clone();
        for _ in 0..3 {
            a = box_v(&box_h(&a, r), r);
        }
        a
    }
}

/// `splat`: sum of point weights scattered on the tile, blurred with `sigma`, peak of an isolated
/// point = weight (`blur(a, sig) * 2*pi*sig^2`).
fn splat(w: usize, h: usize, pts: &[(f32, f32)], ws: &[f32], sigma: f32) -> Field {
    let mut a = Field::zeros(w, h);
    for (p, &wg) in pts.iter().zip(ws.iter()) {
        let x = (p.0.rem_euclid(w as f32) as usize).min(w - 1);
        let y = (p.1.rem_euclid(h as f32) as usize).min(h - 1);
        a.d[y * w + x] += wg;
    }
    let mut b = blur(&a, sigma);
    let k = 2.0 * std::f32::consts::PI * sigma * sigma;
    b.scale(k);
    b
}

/// `line`: soft line mask 0..1 through dense pixel points.
fn line(w: usize, h: usize, pts: &[(f32, f32)], width: f32) -> Field {
    let mut a = Field::zeros(w, h);
    for p in pts {
        let x = (p.0.rem_euclid(w as f32) as usize).min(w - 1);
        let y = (p.1.rem_euclid(h as f32) as usize).min(h - 1);
        a.d[y * w + x] = 1.0;
    }
    let mut b = blur(&a, width);
    b.scale(width * 2.6);
    b.clamp01();
    b
}

/// `walks`: periodic random-walk crack lines as dense pixel points. The kit's lengths/turning are
/// given in pixels of the reference 2048/4096 maps; `ref_n` converts them to this map's resolution
/// so a crack spans the same fraction of the tile (turning per step grows as 1/sqrt(scale)).
fn walks(
    n: usize,
    count: usize,
    length: f32,
    seed: &str,
    turn: f32,
    branch: f32,
    ref_n: f32,
) -> Vec<(f32, f32)> {
    let q = n as f32 / ref_n;
    let len = (length * q).max(4.0);
    let turn_eff = turn / q.sqrt();
    let win = ((161.0 * q).round() as usize).max(5);
    let half = win / 2;
    let nf = n as f32;
    let two_pi = std::f32::consts::TAU;
    let mut r = Rng::from_str(seed);
    let mut pts: Vec<(f32, f32)> = Vec::new();
    let mut todo: Vec<(f32, f32, f32, f32)> = Vec::with_capacity(count + 32);
    for _ in 0..count {
        let x = r.f32() * nf;
        let y = r.f32() * nf;
        let ang = r.f32() * two_pi;
        let l = len * r.range(0.4, 1.0);
        todo.push((x, y, ang, l));
    }
    let mut da: Vec<f32> = Vec::new();
    let mut pref: Vec<f32> = Vec::new();
    let mut qx: Vec<f32> = Vec::new();
    let mut qy: Vec<f32> = Vec::new();
    while let Some((px, py, a, l)) = todo.pop() {
        let m = l as usize;
        if m < 8 {
            continue;
        }
        da.clear();
        pref.clear();
        qx.clear();
        qy.clear();
        let mut acc = 0.0f32;
        pref.push(0.0);
        for _ in 0..m {
            acc += r.normal(turn_eff * 2.0); // Rng::normal(sd) has std sd/2
            da.push(acc);
            pref.push(acc + *pref.last().unwrap_or(&0.0));
        }
        // pref[i+1] = cumsum(da)[i]; moving average of da over ~161 ref px
        let mut x = px;
        let mut y = py;
        for i in 0..m {
            let lo = i.saturating_sub(half);
            let hi = (i + half + 1).min(m);
            let avg = (pref[hi] - pref[lo]) / (hi - lo) as f32;
            let ang = a + da[i] - 0.55 * avg;
            x += ang.cos();
            y += ang.sin();
            qx.push(x);
            qy.push(y);
            pts.push((x, y));
        }
        if r.f32() < branch {
            let k = m / 4 + r.usize(m - m / 4);
            let sgn = if r.f32() < 0.5 { -1.0 } else { 1.0 };
            let u = r.range(0.5, 1.2);
            todo.push((qx[k], qy[k], a + da[k] + sgn * u, l * 0.5));
        }
    }
    pts
}

#[inline]
fn sstep(a: f32, b: f32, x: f32) -> f32 {
    smoothstep(a, b, x)
}
#[inline]
fn fmix(a: f32, b: f32, t: f32) -> f32 {
    let t = sat(t);
    a + (b - a) * t
}
/// `u01`: zero-mean unit-std noise mapped to 0..1 with half-width `s`.
#[inline]
fn u01(x: f32, s: f32) -> f32 {
    sat(x / (2.0 * s) + 0.5)
}
/// Gaussian with the requested standard deviation on top of `Rng::normal` (which yields sd/2).
#[inline]
fn gauss(r: &mut Rng, sd: f32) -> f32 {
    r.normal(sd * 2.0)
}

// =================================================================================================
// the 15 generators
// =================================================================================================

/// Generate one map by name (flat mid-grey 512² for unknown names).
pub fn generate(name: &str) -> Map {
    match name {
        "brick" => gen_brick(),
        "stucco" => gen_stucco(),
        "roof" => gen_roof(),
        "asphalt" => gen_asphalt(),
        "sidewalk" => gen_sidewalk(),
        "gravel" => gen_gravel(),
        "asph_macro" => gen_asph_macro(),
        "pavers" => gen_pavers(),
        "limestone" => gen_limestone(),
        "concrete" => gen_concrete(),
        "galv" => gen_galv(),
        "rust" => gen_rust(),
        "wood" => gen_wood(),
        "streaks" => gen_streaks(),
        "grime" => gen_grime(),
        _ => Map::flat(512, 512, [0.5, 0.5, 0.5]),
    }
}

fn pack(w: usize, h: usize, r: &[f32], g: &[f32], b: &[f32]) -> Map {
    let mut px = vec![[0.0f32; 3]; w * h];
    for i in 0..w * h {
        px[i] = [sat(r[i]), sat(g[i]), sat(b[i])];
    }
    Map { w, h, px }
}

// ------------------------------------------------------------------ bricklike + brick + pavers
#[allow(clippy::too_many_arguments)]
fn bricklike(
    w: usize,
    h: usize,
    tile: f32,
    l: f32,
    hh: f32,
    joint: f32,
    seed: &str,
    header_every: usize,
    warp_m: f32,
    tone_sd: f32,
    dark: f32,
    light: f32,
    stagger: f32,
    chips: f32,
) -> (Field, Field, Field) {
    let n = w;
    let base = seed_of(seed);
    let nc = (tile / hh).round() as i32;
    let nb = (tile / l).round() as i32;
    let wx = Fb::from_seed(base ^ 0x1111_1111)
        .beta(1.5)
        .band(60.0, 900.0)
        .f(n);
    let wy = Fb::from_seed(base ^ 0x2222_2222)
        .beta(1.5)
        .band(60.0, 900.0)
        .f(n);
    let wy2 = Fb::from_seed(base ^ 0x3333_3333)
        .beta(2.0)
        .band(2.0, 14.0)
        .f(n);
    let chipf = Fb::from_seed(base ^ 0x4444_4444)
        .beta(1.2)
        .band(120.0, 1400.0)
        .f(n);
    let mut r = Rng::new((base as u64) ^ 0xABCD_1234);
    let off_jit: Vec<f32> = (0..nc).map(|_| gauss(&mut r, joint * 0.25)).collect();
    let m = 99991usize;
    let mut t_id = vec![0.0f32; m];
    for v in &mut t_id {
        *v = r.f32();
    }
    let mut tone: Vec<f32> = (0..m).map(|_| gauss(&mut r, tone_sd)).collect();
    let dk: Vec<f32> = (0..m).map(|_| r.range(0.12, 0.32)).collect();
    let lt: Vec<f32> = (0..m).map(|_| r.range(0.15, 0.32)).collect();
    let rel_jit: Vec<f32> = (0..m).map(|_| r.range(-0.1, 0.1)).collect();
    let lean: Vec<f32> = (0..m).map(|_| r.range(-1.0, 1.0)).collect();
    for i in 0..m {
        if t_id[i] < dark {
            tone[i] -= dk[i];
        }
        if t_id[i] > 1.0 - light {
            tone[i] += lt[i];
        }
    }
    drop(t_id);
    let mut ftone = vec![0.0f32; w * h];
    let mut fface = vec![0.0f32; w * h];
    let mut frel = vec![0.0f32; w * h];
    let pxx = tile / w as f32;
    let pxy = tile / h as f32;
    let he = header_every as i32;
    for y in 0..h {
        let ym = (y as f32 + 0.5) * pxy;
        for x in 0..w {
            let xm = (x as f32 + 0.5) * pxx;
            let i = y * w + x;
            let xw = xm + wx.d[i] * warp_m;
            let yw = ym + wy.d[i] * warp_m + wy2.d[i] * warp_m;
            let c = (yw / hh).floor() as i32;
            let cw = c.rem_euclid(nc);
            let hd = he > 0 && cw % he == he - 1;
            let off = (cw % 2) as f32 * stagger * l + off_jit[cw as usize];
            let lw = if hd { l * 0.5 } else { l };
            let xx = (if hd { xw + l * 0.25 } else { xw + off }).rem_euclid(tile);
            let k = (xx / lw).floor() as i32;
            let fx = xx - k as f32 * lw;
            let yt = yw.rem_euclid(tile);
            let fy = yt - (yt / hh).floor() * hh;
            let uid = ((cw * (2 * nb + 1) + k).rem_euclid(99991)) as usize;
            let mut d = fx.min(lw - fx).min(fy.min(hh - fy)) - joint * 0.5;
            d += (chipf.d[i] + 1.2).min(0.0) * 0.0012 * chips;
            let face = sstep(0.0, 0.0022, d);
            let rel =
                sstep(0.0, 0.006, d) * 0.8 + rel_jit[uid] + lean[uid] * (fx / lw - 0.5) * 0.10;
            ftone[i] = tone[uid];
            fface[i] = face;
            frel[i] = rel;
        }
    }
    (
        Field { w, h, d: ftone },
        Field { w, h, d: fface },
        Field { w, h, d: frel },
    )
}

fn gen_brick() -> Map {
    let n = 1024;
    let (tone, face, rel) = bricklike(
        n,
        n,
        tile("brick"),
        0.2,
        0.065,
        0.0095,
        "brick",
        8,
        0.0012,
        0.15,
        0.07,
        0.05,
        0.5,
        1.0,
    );
    let grain = Fb::new("bg").beta(0.7).lo(200.0).f(n);
    let spots = Fb::new("bs").beta(1.1).band(260.0, 1300.0).f(n);
    let region = Fb::new("br").beta(2.4).band(1.0, 10.0).f(n);
    let mortar = Fb::new("bm").beta(1.6).band(2.0, 600.0).f(n);
    let bh = Fb::new("bh").beta(1.2).band(60.0, 900.0).f(n);
    let mut rr = vec![0.0f32; n * n];
    let mut gg = vec![0.0f32; n * n];
    for i in 0..n * n {
        let f = face.d[i];
        let mut rv = 0.52 + tone.d[i] + region.d[i] * 0.045 + grain.d[i] * 0.035;
        if spots.d[i] > 2.1 {
            rv -= 0.22 * f;
        }
        let mv = 0.5 + mortar.d[i] * 0.13 + grain.d[i] * 0.05;
        rr[i] = fmix(mv, rv, f);
        let pit = sstep(1.9, 2.8, spots.d[i]) * 0.25;
        let g0 = 0.22 + grain.d[i] * 0.02 + bh.d[i] * 0.035;
        let g1 = 0.28 + rel.d[i] * 0.72 + grain.d[i] * 0.022 - pit;
        gg[i] = fmix(g0, g1, f);
    }
    pack(n, n, &rr, &gg, &face.d)
}

fn gen_pavers() -> Map {
    let n = 512;
    let (tone, face, rel) = bricklike(
        n,
        n,
        tile("pavers"),
        0.2,
        0.1,
        0.005,
        "pav",
        0,
        0.0008,
        0.15,
        0.08,
        0.07,
        0.5,
        0.7,
    );
    let g = Fb::new("pg").beta(0.7).lo(120.0).f(n);
    let mut rr = vec![0.0f32; n * n];
    let mut gg = vec![0.0f32; n * n];
    for i in 0..n * n {
        let f = face.d[i];
        rr[i] = fmix(0.35 + g.d[i] * 0.07, 0.5 + tone.d[i] + g.d[i] * 0.05, f);
        gg[i] = fmix(0.3, 0.35 + rel.d[i] * 0.6, f) + g.d[i] * 0.025;
    }
    pack(n, n, &rr, &gg, &face.d)
}

// ------------------------------------------------------------------ stucco
fn gen_stucco() -> Map {
    let n = 1024;
    let t = 6.0f32;
    let px_m = t / n as f32;
    let cloud = Fb::new("s1").beta(2.3).band(1.0, 200.0).f(n);
    let mid = Fb::new("s2").beta(1.7).band(12.0, 900.0).f(n);
    let sand = Fb::new("s3").beta(0.3).lo(500.0).f(n);
    let arcs = Fb::new("s4").beta(1.6).band(20.0, 500.0).an(0.45, 1.0).f(n);
    let mut rf = vec![0.0f32; n * n];
    let mut gf = vec![0.0f32; n * n];
    for i in 0..n * n {
        rf[i] = 0.55 + cloud.d[i] * 0.075 + mid.d[i] * 0.055 + sand.d[i] * 0.03;
        gf[i] = 0.62 + arcs.d[i] * 0.05 + mid.d[i] * 0.03 + sand.d[i] * 0.028;
    }
    // render repairs: 9 soft rectangles with roughness-warped edges
    let wb = Fb::new("srep_e").beta(1.8).lo(12.0).f(n);
    let mut r = Rng::from_str("srep");
    for _ in 0..9 {
        let cx = r.f32() * t;
        let cy = r.f32() * t;
        let hx = r.range(0.5, 1.9) * 0.5;
        let hy = r.range(0.3, 1.4) * 0.5;
        let dv = r.range(-0.14, 0.13);
        rf.par_chunks_mut(n)
            .zip(gf.par_chunks_mut(n))
            .enumerate()
            .for_each(|(y, (rrow, grow))| {
                let ym = (y as f32 + 0.5) * px_m;
                let dy = ((ym - cy + t * 0.5).rem_euclid(t) - t * 0.5).abs() - hy;
                for x in 0..n {
                    let xm = (x as f32 + 0.5) * px_m;
                    let i = y * n + x;
                    let dx = ((xm - cx + t * 0.5).rem_euclid(t) - t * 0.5).abs() - hx;
                    let d = dx.max(dy) + wb.d[i] * 0.03;
                    let k = 1.0 - sstep(-0.006, 0.006, d);
                    rrow[x] += k * dv;
                    grow[x] += k * 0.035;
                }
            });
    }
    drop(wb);
    // lost top coat (peel) and its rim
    let w = warp_k(
        &Fb::new("s5").beta(2.1).band(3.0, 400.0).f(n),
        &mid,
        &arcs,
        9.0,
        9.0,
    );
    let s6 = Fb::new("s6").beta(1.2).lo(60.0).f(n);
    let mut peel = vec![0.0f32; n * n];
    let mut rim = vec![0.0f32; n * n];
    for i in 0..n * n {
        let pe = sstep(1.62, 1.74, w.d[i] + s6.d[i] * 0.12);
        peel[i] = pe;
        rim[i] = (sstep(1.38, 1.62, w.d[i]) - pe).clamp(0.0, 1.0);
    }
    drop(w);
    drop(s6);
    // crack net from Voronoi borders at half resolution, bilinear ×2
    let hf = n / 2;
    let c = cells(hf, hf, 7, "sc", 0.22, 14.0);
    let diff = Field::from_fn(hf, hf, |_, _, x, y| c.f2.d[y * hf + x] - c.f1.d[y * hf + x]);
    let e = zoom(&diff, 2);
    let s7 = Fb::new("s7").beta(2.4).band(1.0, 12.0).f(n);
    let mut crack = vec![0.0f32; n * n];
    for i in 0..n * n {
        crack[i] = (1.0 - sstep(0.002, 0.009, e.d[i])) * sstep(0.2, 1.1, s7.d[i]);
    }
    drop(e);
    let hair = line(n, n, &walks(n, 42, 1500.0, "hair", 0.10, 0.5, 4096.0), 1.1);
    for i in 0..n * n {
        crack[i] = (crack[i] + hair.d[i] * 0.8).min(1.0);
    }
    let s8 = Fb::new("s8").beta(1.0).lo(80.0).f(n);
    let mut rr = vec![0.0f32; n * n];
    let mut gg = vec![0.0f32; n * n];
    let mut bb = vec![0.0f32; n * n];
    for i in 0..n * n {
        let pe = peel[i];
        let cr = crack[i];
        let rm = rim[i];
        rr[i] = rf[i] + rm * 0.10 - cr * 0.25;
        gg[i] = gf[i] - pe * 0.42 - cr * 0.3 + rm * 0.06 - pe * (s8.d[i] * 0.03);
        bb[i] = pe.max(cr * 0.75);
    }
    pack(n, n, &rr, &gg, &bb)
}

// ------------------------------------------------------------------ roof
fn gen_roof() -> Map {
    let n = 1024;
    let t = 10.0f32;
    let px_m = t / n as f32;
    let big = Fb::new("r1").beta(2.5).band(1.0, 60.0).f(n);
    let big_roll = roll_px(&big, 900.0 / 4096.0, 0.0);
    let r2 = Fb::new("r2").beta(1.8).band(6.0, 900.0).f(n);
    let mid = warp_k(&r2, &big, &big_roll, 22.0, 22.0);
    drop(r2);
    drop(big_roll);
    let fine = Fb::new("r3").beta(0.9).lo(160.0).f(n);
    let brush = {
        let r4 = Fb::new("r4").beta(1.5).band(30.0, 900.0).an(0.12, 1.0).f(n);
        let r5 = Fb::new("r5").beta(1.5).band(30.0, 900.0).an(1.0, 0.12).f(n);
        Field::from_fn(n, n, |_, _, x, y| {
            let i = y * n + x;
            r4.d[i] * 0.5 + r5.d[i] * 0.5
        })
    };
    let r6 = Fb::new("r6").beta(2.0).band(4.0, 120.0).f(n);
    let r7 = Fb::new("r7").beta(1.6).band(12.0, 200.0).f(n);
    let mut rs = Rng::from_str("rs");
    let offs: Vec<f32> = (0..10).map(|_| rs.f32() * t).collect();
    let mut rs2 = Rng::from_str("rs2");
    let rn2: Vec<f32> = (0..10).map(|_| gauss(&mut rs2, 0.055)).collect();
    let mut rfield = vec![0.0f32; n * n];
    let mut gfield = vec![0.0f32; n * n];
    let mut bfield = vec![0.0f32; n * n];
    for y in 0..n {
        let ym = (y as f32 + 0.5) * px_m;
        for x in 0..n {
            let xm = (x as f32 + 0.5) * px_m;
            let i = y * n + x;
            let mut rv =
                0.58 + big.d[i] * 0.075 + mid.d[i] * 0.085 + brush.d[i] * 0.018 + fine.d[i] * 0.035;
            let mut gv = 0.5 + mid.d[i] * 0.02 + fine.d[i] * 0.018;
            let wob = r6.d[i] * 0.012;
            let yw = ym + wob;
            let sy = yw.rem_euclid(1.0);
            let c = ((yw.rem_euclid(t)).floor() as usize).min(9);
            let off = offs[c];
            rv += rn2[c];
            gv += sstep(0.0, 0.012, sy - 0.5) * 0.10 - sstep(0.012, 0.6, sy - 0.5) * 0.10;
            let bleed0 = (-((sy - 0.488) / (0.013 + 0.006 * r7.d[i])).powi(2)).exp();
            let hx = ((xm + off + wob).rem_euclid(5.0) - 2.5).abs();
            let bleed = bleed0.max((-(hx / 0.014).powi(2)).exp());
            gv += bleed * 0.05;
            rfield[i] = rv;
            gfield[i] = gv;
            bfield[i] = bleed * 0.75;
        }
    }
    drop(r6);
    drop(r7);
    let mut rf = Field {
        w: n,
        h: n,
        d: rfield,
    };
    let mut gf = Field {
        w: n,
        h: n,
        d: gfield,
    };
    let mut bf = Field {
        w: n,
        h: n,
        d: bfield,
    };

    // patches with smeared edges (22)
    let wbp = Fb::new("rp_e").beta(1.8).lo(12.0).f(n);
    let mut r = Rng::from_str("rp");
    for _ in 0..22 {
        let cx = r.f32() * t;
        let cy = r.f32() * t;
        let hx = r.range(0.25, 1.6) * 0.5;
        let hy = r.range(0.2, 1.1) * 0.5;
        let sgn = if r.f32() < 0.45 { -1.0 } else { 1.0 };
        let v = sgn * r.range(0.08, 0.24);
        let rw = r.range(0.01, 0.03);
        let rwb = r.range(0.2, 0.75);
        rf.d.par_chunks_mut(n)
            .zip(gf.d.par_chunks_mut(n))
            .zip(bf.d.par_chunks_mut(n))
            .enumerate()
            .for_each(|(y, ((rrow, grow), brow))| {
                let ym = (y as f32 + 0.5) * px_m;
                let dy = ((ym - cy + t * 0.5).rem_euclid(t) - t * 0.5).abs() - hy;
                for x in 0..n {
                    let xm = (x as f32 + 0.5) * px_m;
                    let i = y * n + x;
                    let dx = ((xm - cx + t * 0.5).rem_euclid(t) - t * 0.5).abs() - hx;
                    let d = dx.max(dy) + wbp.d[i] * 0.012;
                    let k = 1.0 - sstep(-0.004, 0.004, d);
                    rrow[x] = fmix(rrow[x], rrow[x] * 0.55 + 0.26 + v, k);
                    grow[x] += k * 0.10;
                    let edge = (-(d / rw).powi(2)).exp() * rwb;
                    brow[x] = (brow[x] * (1.0 - k * 0.8)).max(edge);
                }
            });
    }
    drop(wbp);
    // tar drags (9)
    let wbd = Fb::new("rd_e").beta(1.8).lo(12.0).f(n);
    let mut r = Rng::from_str("rd");
    for _ in 0..9 {
        let cx = r.f32() * t;
        let cy = r.f32() * t;
        let hx = r.range(0.03, 0.12) * 0.5;
        let hy = r.range(1.0, 5.0) * 0.5;
        let rv = r.range(0.25, 0.7);
        bf.d.par_chunks_mut(n).enumerate().for_each(|(y, brow)| {
            let ym = (y as f32 + 0.5) * px_m;
            let dy = ((ym - cy + t * 0.5).rem_euclid(t) - t * 0.5).abs() - hy;
            for x in 0..n {
                let xm = (x as f32 + 0.5) * px_m;
                let i = y * n + x;
                let dx = ((xm - cx + t * 0.5).rem_euclid(t) - t * 0.5).abs() - hx;
                let d = dx.max(dy) + wbd.d[i] * 0.02;
                let v = (1.0 - sstep(-0.02, 0.03, d)) * rv;
                if v > brow[x] {
                    brow[x] = v;
                }
            }
        });
    }
    drop(wbd);
    // ponding rings, dirt, speckle, chips
    let pond = warp_k(
        &Fb::new("r8").beta(2.6).band(2.0, 160.0).f(n),
        &mid,
        &brush,
        6.0,
        6.0,
    );
    let r9 = Fb::new("r9").beta(0.5).band(250.0, 900.0).f(n);
    let chip = {
        let r10 = Fb::new("r10").beta(1.7).band(14.0, 600.0).f(n);
        let c = warp_k(&r10, &mid, &fine, 5.0, 3.0);
        Field::from_fn(n, n, |_, _, x, y| sstep(1.9, 2.1, c.d[y * n + x]))
    };
    for i in 0..n * n {
        let p = pond.d[i];
        let mut ring = 0.0f32;
        for (lv, w, a) in [
            (0.75f32, 0.035f32, 0.6f32),
            (0.92, 0.05, 0.35),
            (1.15, 0.03, 0.45),
            (1.45, 0.06, 0.3),
        ] {
            ring = ring.max((-((p - lv) / w).powi(2)).exp() * a);
        }
        let dirt = sstep(0.25, 1.7, mid.d[i] * 0.55 + p * 0.75 + fine.d[i] * 0.2) * 0.85;
        let b = (bf.d[i].max(ring * 0.8) + dirt).clamp(0.0, 1.0);
        let speck = sstep(2.3, 3.0, r9.d[i]) * 0.9;
        let ch = chip.d[i];
        bf.d[i] = b.max(speck).max(ch);
        gf.d[i] -= ch * 0.12;
    }
    drop(pond);
    drop(r9);
    drop(chip);
    // blisters: Voronoi domes at quarter resolution ×4
    let qf = n / 4;
    let c = cells(qf, qf, 9, "rb", 0.0, 24.0);
    let bl0 = Field::from_fn(qf, qf, |_, _, x, y| {
        sstep(0.0, 0.22, 0.22 - c.f1.d[y * qf + x])
    });
    let bl = zoom(&bl0, 4);
    let r11 = Fb::new("r11").beta(2.0).band(1.0, 8.0).f(n);
    for i in 0..n * n {
        gf.d[i] += bl.d[i] * sstep(0.4, 0.9, r11.d[i]) * 0.22;
    }
    drop(bl);
    drop(r11);
    // cracks
    let crack = line(n, n, &walks(n, 60, 500.0, "rcr", 0.12, 0.7, 4096.0), 1.2);
    for i in 0..n * n {
        bf.d[i] = bf.d[i].max(crack.d[i] * 0.8);
        gf.d[i] -= crack.d[i] * 0.12;
    }
    pack(n, n, &rf.d, &gf.d, &bf.d)
}

// ------------------------------------------------------------------ asphalt
fn gen_asphalt() -> Map {
    let n = 1024;
    let c = cells(n, n, 620, "as", 0.12, 300.0);
    let m = c.id.iter().copied().max().unwrap_or(0) as usize + 1;
    let mut r = Rng::from_str("ast");
    let s_arr: Vec<f32> = (0..m).map(|_| gauss(&mut r, 1.0)).collect();
    let inv_w = 0.75f32;
    let s = Field::from_fn(n, n, |_, _, x, y| s_arr[c.id[y * n + x] as usize]);
    let dome = Field::from_fn(n, n, |_, _, x, y| {
        (1.0 - c.f1.d[y * n + x] / inv_w).clamp(0.0, 1.0)
    });
    drop(c.id);
    let cl = Fb::new("a1").beta(2.2).band(1.0, 80.0).f(n);
    let fine = Fb::new("a2").beta(0.6).lo(500.0).f(n);
    let a3 = Fb::new("a3").beta(1.9).band(3.0, 200.0).f(n);
    let mut rf = Field::zeros(n, n);
    let mut gf = Field::zeros(n, n);
    for i in 0..n * n {
        let wear = sstep(-0.6, 1.4, a3.d[i]);
        let sv = s.d[i];
        let dv = dome.d[i];
        let mut rv = 0.42 + cl.d[i] * 0.05 + fine.d[i] * 0.05 + sv * dv * 0.10 * (0.4 + wear);
        if sv > 1.9 {
            rv += 0.22 * dv * wear;
        }
        rf.d[i] = rv;
        gf.d[i] =
            0.55 + dv * 0.22 * (0.5 + wear * 0.6) * (1.0 + sv * 0.25) + fine.d[i] * 0.03 - 0.12;
    }
    drop(s);
    drop(dome);
    drop(a3);
    // alligator cracking from a coarser Voronoi net
    let hf = n / 2;
    let g = cells(hf, hf, 34, "alli", 0.3, 40.0);
    let diff = Field::from_fn(hf, hf, |_, _, x, y| g.f2.d[y * hf + x] - g.f1.d[y * hf + x]);
    let e = zoom(&diff, 2);
    let a4 = Fb::new("a4").beta(2.4).band(1.0, 12.0).f(n);
    let lc = line(n, n, &walks(n, 16, 3400.0, "alc", 0.07, 0.7, 4096.0), 1.7);
    let mut crack = vec![0.0f32; n * n];
    for i in 0..n * n {
        let al = (1.0 - sstep(0.02, 0.085, e.d[i])) * sstep(1.15, 1.5, a4.d[i]);
        crack[i] = (al + lc.d[i]).min(1.0);
    }
    drop(e);
    let tl = line(n, n, &walks(n, 2, 2600.0, "atar", 0.045, 0.3, 4096.0), 7.0);
    let a5 = Fb::new("a5").beta(1.6).band(60.0, 500.0).f(n);
    let mut bb = vec![0.0f32; n * n];
    for i in 0..n * n {
        let tv = tl.d[i];
        let tar = if tv > 0.08 {
            (tv * 1.6 - 0.35 + a5.d[i] * 0.16).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let cr = crack[i];
        gf.d[i] = fmix(gf.d[i] - cr * 0.38, 0.68, tar);
        rf.d[i] = fmix(rf.d[i] - cr * 0.2, 0.12 + fine.d[i] * 0.02, tar * 0.9);
        bb[i] = (cr * 0.8).max(tar);
    }
    pack(n, n, &rf.d, &gf.d, &bb)
}

// ------------------------------------------------------------------ sidewalk
fn gen_sidewalk() -> Map {
    let n = 1024;
    let t = tile("sidewalk");
    let l = t / 4.0;
    let px_m = t / n as f32;
    let w0 = Fb::new("w0").beta(1.6).band(20.0, 600.0).f(n);
    let mut r = Rng::from_str("sw");
    let ts_arr: Vec<f32> = (0..16).map(|_| gauss(&mut r, 0.025)).collect();
    let gs_arr: Vec<f32> = (0..16).map(|_| gauss(&mut r, 0.035)).collect();
    let cl = Fb::new("w1").beta(2.1).band(2.0, 300.0).f(n);
    let mid = Fb::new("w2").beta(1.6).band(20.0, 900.0).f(n);
    let fine = Fb::new("w3").beta(0.4).lo(500.0).f(n);
    let broom = Fb::new("w4").beta(0.8).band(200.0, 0.0).an(0.03, 1.0).f(n);
    let mut rf = Field::zeros(n, n);
    let mut gf = Field::zeros(n, n);
    let mut df = Field::zeros(n, n);
    let mut jf = Field::zeros(n, n);
    for y in 0..n {
        let ym = (y as f32 + 0.5) * px_m;
        for x in 0..n {
            let xm = (x as f32 + 0.5) * px_m;
            let i = y * n + x;
            let wv = w0.d[i] * 0.0012;
            let ci = ((xm / l).floor() as i32).rem_euclid(4) as usize;
            let cj = ((ym / l).floor() as i32).rem_euclid(4) as usize;
            let dx = l * 0.5 - ((xm + wv).rem_euclid(l) - l * 0.5).abs();
            let dy = l * 0.5 - ((ym + wv).rem_euclid(l) - l * 0.5).abs();
            let d = dx.min(dy);
            let j = 1.0 - sstep(0.003, 0.0065, d);
            df.d[i] = d;
            jf.d[i] = j;
            rf.d[i] = 0.56
                + ts_arr[cj * 4 + ci]
                + cl.d[i] * 0.045
                + mid.d[i] * 0.045
                + fine.d[i] * 0.04
                + sstep(0.02, 0.0, (d - 0.035).abs()) * 0.05;
            gf.d[i] = 0.7
                + broom.d[i] * 0.035
                + fine.d[i] * 0.035
                + mid.d[i] * 0.015
                + gs_arr[cj * 4 + ci]
                - j * 0.45;
        }
    }
    drop(broom);
    let crack = line(n, n, &walks(n, 9, 1500.0, "swc", 0.09, 0.6, 4096.0), 1.5);
    // chewing gum: 620 blobs of three sizes
    let mut q = Rng::from_str("gum");
    let m = 620usize;
    let mut pts = Vec::with_capacity(m);
    for _ in 0..m {
        let x = q.f32() * n as f32;
        let y = q.f32() * n as f32;
        pts.push((x, y));
    }
    let sizes: Vec<f32> = (0..m)
        .map(|_| {
            let u = q.f32();
            if u < 0.45 {
                5.0
            } else if u < 0.85 {
                8.0
            } else {
                11.0
            }
        })
        .collect();
    let mut gum = Field::zeros(n, n);
    for sz in [5.0f32, 8.0, 11.0] {
        let sub: Vec<(f32, f32)> = pts
            .iter()
            .zip(sizes.iter())
            .filter(|(_, &s)| s == sz)
            .map(|(p, _)| *p)
            .collect();
        if sub.is_empty() {
            continue;
        }
        let ws = vec![1.0f32; sub.len()];
        let sp = splat(n, n, &sub, &ws, sz);
        let gm = Field::from_fn(n, n, |_, _, x, y| {
            let i = y * n + x;
            sstep(0.28, 0.5, sp.d[i] + fine.d[i] * 0.03) * 0.8
        });
        gum.max_assign(&gm);
    }
    // spills: 60 large splats at quarter resolution, bilinear ×4
    let mut q = Rng::from_str("spill");
    let qn = n / 4;
    let mut spts = Vec::with_capacity(60);
    for _ in 0..60 {
        let x = q.f32() * qn as f32;
        let y = q.f32() * qn as f32;
        spts.push((x, y));
    }
    let sw: Vec<f32> = (0..60).map(|_| q.range(0.3, 1.0)).collect();
    let sp0 = splat(qn, qn, &spts, &sw, 16.0);
    let sp = zoom(&sp0, 4);
    let mut rr = vec![0.0f32; n * n];
    let mut gg = vec![0.0f32; n * n];
    let mut bb = vec![0.0f32; n * n];
    for i in 0..n * n {
        let d = df.d[i];
        let j = jf.d[i];
        let cr = crack.d[i];
        let gm = gum.d[i];
        let spill = sstep(0.3, 0.45, sp.d[i] + mid.d[i] * 0.09) * 0.35;
        let dirt = (-d.max(0.0) / 0.03).exp() * 0.35;
        let big = sstep(0.8, 2.6, cl.d[i] + mid.d[i] * 0.5) * 0.4;
        rr[i] = rf.d[i];
        gg[i] = gf.d[i] - cr * 0.3 + gm * 0.05;
        bb[i] = (gm.max(j * 0.95).max(cr * 0.9) + spill + dirt + big).clamp(0.0, 1.0);
    }
    pack(n, n, &rr, &gg, &bb)
}

// ------------------------------------------------------------------ gravel
fn gen_gravel() -> Map {
    let n = 512;
    let c = cells(n, n, 105, "gv", 0.10, 60.0);
    let m = c.id.iter().copied().max().unwrap_or(0) as usize + 1;
    let mut r = Rng::from_str("gvt");
    let tone_arr: Vec<f32> = (0..m).map(|_| gauss(&mut r, 0.17)).collect();
    let rnd_arr: Vec<f32> = (0..m).map(|_| r.f32()).collect();
    let fine = Fb::new("gf").beta(0.8).lo(120.0).f(n);
    let gc = Fb::new("gc").beta(2.0).band(1.0, 12.0).f(n);
    let mut rr = vec![0.0f32; n * n];
    let mut gg = vec![0.0f32; n * n];
    let mut bb = vec![0.0f32; n * n];
    for i in 0..n * n {
        let id = c.id[i] as usize;
        let e = c.f2.d[i] - c.f1.d[i];
        let h = sstep(0.0, 0.55, e) * (0.55 + rnd_arr[id] * 0.45);
        rr[i] = 0.5 + tone_arr[id] + fine.d[i] * 0.05 + gc.d[i] * 0.05;
        gg[i] = h * 0.9 + fine.d[i] * 0.02;
        bb[i] = 1.0 - sstep(0.04, 0.22, e);
    }
    pack(n, n, &rr, &gg, &bb)
}

// ------------------------------------------------------------------ asph_macro
fn gen_asph_macro() -> Map {
    let n = 512;
    let t = 40.0f32;
    let px_m = t / n as f32;
    let cl = Fb::new("m1").beta(2.1).band(2.0, 400.0).f(n);
    let mut rf = Field::from_fn(n, n, |_, _, x, y| 0.5 + cl.d[y * n + x] * 0.05);
    let mut gf = Field::zeros(n, n);
    let mut bf = Field::zeros(n, n);
    // utility cuts (34)
    let wb1 = Fb::new("mcut_e").beta(1.8).lo(12.0).f(n);
    let mut r = Rng::from_str("mcut");
    for _ in 0..34 {
        let cx = r.f32() * t;
        let cy = r.f32() * t;
        let hx = r.range(0.8, 3.6) * 0.5;
        let hy = r.range(1.2, 7.0) * 0.5;
        let rv = r.range(-0.28, 0.26);
        let gv = r.range(0.2, 1.0);
        rf.d.par_chunks_mut(n)
            .zip(gf.d.par_chunks_mut(n))
            .enumerate()
            .for_each(|(y, (rrow, grow))| {
                let ym = (y as f32 + 0.5) * px_m;
                let dy = ((ym - cy + t * 0.5).rem_euclid(t) - t * 0.5).abs() - hy;
                for x in 0..n {
                    let xm = (x as f32 + 0.5) * px_m;
                    let i = y * n + x;
                    let dx = ((xm - cx + t * 0.5).rem_euclid(t) - t * 0.5).abs() - hx;
                    let d = dx.max(dy) + wb1.d[i] * 0.012;
                    let k = 1.0 - sstep(-0.02, 0.02, d);
                    rrow[x] = fmix(rrow[x], 0.5 + rv + cl.d[i] * 0.03, k);
                    let edge = (-(d / 0.045).powi(2)).exp() * gv;
                    grow[x] = (grow[x] * (1.0 - k * 0.8)).max(edge);
                }
            });
    }
    drop(wb1);
    // long trenches (6)
    let wb2 = Fb::new("mtr_e").beta(1.8).lo(12.0).f(n);
    let mut r = Rng::from_str("mtr");
    for _ in 0..6 {
        let cx = r.f32() * t;
        let cy = r.f32() * t;
        let hx = r.range(0.5, 0.9) * 0.5;
        let hy = r.range(14.0, 30.0) * 0.5;
        let rv = r.range(-0.25, 0.2);
        rf.d.par_chunks_mut(n)
            .zip(gf.d.par_chunks_mut(n))
            .enumerate()
            .for_each(|(y, (rrow, grow))| {
                let ym = (y as f32 + 0.5) * px_m;
                let dy = ((ym - cy + t * 0.5).rem_euclid(t) - t * 0.5).abs() - hy;
                for x in 0..n {
                    let xm = (x as f32 + 0.5) * px_m;
                    let i = y * n + x;
                    let dx = ((xm - cx + t * 0.5).rem_euclid(t) - t * 0.5).abs() - hx;
                    let d = dx.max(dy) + wb2.d[i] * 0.01;
                    let k = 1.0 - sstep(-0.02, 0.02, d);
                    rrow[x] = fmix(rrow[x], 0.5 + rv + cl.d[i] * 0.03, k);
                    let edge = (-(d / 0.04).powi(2)).exp() * 0.8;
                    grow[x] = (grow[x] * (1.0 - k)).max(edge);
                }
            });
    }
    drop(wb2);
    // long sealed cracks
    let lc = line(n, n, &walks(n, 26, 900.0, "mcr", 0.05, 0.7, 2048.0), 1.3);
    for i in 0..n * n {
        gf.d[i] = gf.d[i].max(lc.d[i] * 0.9);
    }
    // oil / stains: 900 splats of four sizes
    let mut r = Rng::from_str("moil");
    let mut pts = Vec::with_capacity(900);
    for _ in 0..900 {
        let x = r.f32() * n as f32;
        let y = r.f32() * n as f32;
        pts.push((x, y));
    }
    let mut sg = Vec::with_capacity(900);
    for _ in 0..900 {
        let u = r.f32();
        sg.push(if u < 0.40 {
            1.5f32
        } else if u < 0.75 {
            2.5
        } else if u < 0.93 {
            5.0
        } else {
            9.0
        });
    }
    for sz in [1.5f32, 2.5, 5.0, 9.0] {
        let sub: Vec<(f32, f32)> = pts
            .iter()
            .zip(sg.iter())
            .filter(|(_, &s)| s == sz)
            .map(|(p, _)| *p)
            .collect();
        let ws: Vec<f32> = (0..sub.len()).map(|_| r.range(0.2, 0.9)).collect();
        let sp = splat(n, n, &sub, &ws, sz);
        for i in 0..n * n {
            let v = sat(sp.d[i]);
            if v > bf.d[i] {
                bf.d[i] = v;
            }
        }
    }
    let mo = Fb::new("mo").beta(1.2).lo(80.0).f(n);
    let m3 = Fb::new("m3").beta(2.0).band(3.0, 300.0).f(n);
    for i in 0..n * n {
        bf.d[i] =
            (bf.d[i] * (1.0 + mo.d[i] * 0.25) + sstep(0.9, 2.4, m3.d[i]) * 0.45).clamp(0.0, 1.0);
    }
    pack(n, n, &rf.d, &gf.d, &bf.d)
}

// ------------------------------------------------------------------ limestone
fn gen_limestone() -> Map {
    let n = 512;
    let t = 3.6f32;
    let px_m = t / n as f32;
    let hh = 0.6f32;
    let offs = [0.0f32, 0.6, 0.3, 0.9, 0.15, 0.75];
    let mut r = Rng::from_str("lime");
    let n1: Vec<f32> = (0..18).map(|_| gauss(&mut r, 0.075)).collect();
    let n2: Vec<f32> = (0..18).map(|_| gauss(&mut r, 0.025)).collect();
    let l0 = Fb::new("l0").beta(1.5).band(30.0, 600.0).f(n);
    let bed = Fb::new("l1").beta(1.7).band(10.0, 500.0).an(1.0, 0.15).f(n);
    let cl = Fb::new("l2").beta(2.1).band(2.0, 200.0).f(n);
    let fine = Fb::new("l3").beta(0.6).lo(220.0).f(n);
    let l4 = Fb::new("l4").beta(0.9).band(90.0, 500.0).f(n);
    let l5 = Fb::new("l5").beta(2.0).band(3.0, 300.0).f(n);
    let soot0 = warp_k(&l5, &cl, &bed, 14.0, 14.0);
    let mut rr = vec![0.0f32; n * n];
    let mut gg = vec![0.0f32; n * n];
    let mut bb = vec![0.0f32; n * n];
    for y in 0..n {
        let ym = (y as f32 + 0.5) * px_m;
        for x in 0..n {
            let xm = (x as f32 + 0.5) * px_m;
            let i = y * n + x;
            let c = ((ym / hh).floor() as i32).rem_euclid(6) as usize;
            let xx = (xm + offs[c]).rem_euclid(t);
            let k = ((xx / 1.2).floor() as i32).clamp(0, 2) as usize;
            let fx = xx - k as f32 * 1.2;
            let fy = ym - (ym / hh).floor() * hh;
            let d = fx.min(1.2 - fx).min(fy.min(hh - fy)) + l0.d[i] * 0.0012;
            let j = 1.0 - sstep(0.003, 0.007, d);
            let pit = sstep(2.0, 2.7, l4.d[i]);
            rr[i] = 0.56 + n1[c * 3 + k] + bed.d[i] * 0.04 + cl.d[i] * 0.05 + fine.d[i] * 0.03
                - pit * 0.16
                - j * 0.18;
            gg[i] =
                0.65 + fine.d[i] * 0.035 + bed.d[i] * 0.03 - pit * 0.25 - j * 0.4 + n2[c * 3 + k];
            let soot = (sstep(0.3, 2.2, soot0.d[i]) * 0.9 + (-d.max(0.0) / 0.02).exp() * 0.25)
                .clamp(0.0, 1.0);
            bb[i] = soot.max(j * 0.6);
        }
    }
    pack(n, n, &rr, &gg, &bb)
}

// ------------------------------------------------------------------ concrete
fn gen_concrete() -> Map {
    let n = 512;
    let t = 3.0f32;
    let px_m = t / n as f32;
    let cl = Fb::new("c1").beta(2.2).band(1.0, 120.0).f(n);
    let mid = Fb::new("c2").beta(1.6).band(12.0, 700.0).f(n);
    let fine = Fb::new("c3").beta(0.5).lo(260.0).f(n);
    let vg = Fb::new("c4").beta(1.3).band(40.0, 900.0).an(0.06, 1.0).f(n);
    let c5 = Fb::new("c5").beta(2.0).band(2.0, 300.0).f(n);
    let c = cells(n, n, 70, "bug", 0.1, 60.0);
    let m = c.id.iter().copied().max().unwrap_or(0) as usize + 1;
    let mut r = Rng::from_str("conc");
    let rr_arr: Vec<f32> = (0..m).map(|_| r.f32()).collect();
    let n1: Vec<f32> = (0..20).map(|_| gauss(&mut r, 0.03)).collect();
    let n2: Vec<f32> = (0..20).map(|_| gauss(&mut r, 0.02)).collect();
    let bf0 = warp_k(&c5, &mid, &vg, 12.0, 8.0);
    let mut rr = vec![0.0f32; n * n];
    let mut gg = vec![0.0f32; n * n];
    let mut bb = vec![0.0f32; n * n];
    for y in 0..n {
        for x in 0..n {
            let xm = (x as f32 + 0.5) * px_m;
            let i = y * n + x;
            let b = ((xm / 0.15).floor() as i32).rem_euclid(20) as usize;
            let fx = (xm.rem_euclid(0.15) - 0.075).abs();
            let ln = sstep(0.0718, 0.0745, fx);
            let id = c.id[i] as usize;
            let rv = rr_arr[id];
            let hole = if rv < 0.16 {
                1.0 - sstep(0.10, 0.16, c.f1.d[i] / (0.5 + rv * 6.0))
            } else {
                0.0
            };
            rr[i] = 0.55
                + cl.d[i] * 0.06
                + mid.d[i] * 0.05
                + fine.d[i] * 0.03
                + n1[b]
                + vg.d[i] * 0.025
                - hole * 0.2
                - ln * 0.06;
            gg[i] = 0.65 + n2[b] + vg.d[i] * 0.025 + fine.d[i] * 0.03 - hole * 0.4
                + if mid.d[i] > -0.5 { ln * 0.06 } else { 0.0 };
            bb[i] = (hole * 0.9 + sstep(0.4, 2.4, bf0.d[i]) * 0.8).clamp(0.0, 1.0);
        }
    }
    pack(n, n, &rr, &gg, &bb)
}

// ------------------------------------------------------------------ galv
fn gen_galv() -> Map {
    let n = 512;
    let t = 1.5f32;
    let c = cells(n, n, 110, "gz", 0.18, 90.0);
    let m = c.id.iter().copied().max().unwrap_or(0) as usize + 1;
    let mut r = Rng::from_str("gzt");
    let a_arr: Vec<f32> = (0..m).map(|_| r.f32()).collect();
    let th_arr: Vec<f32> = (0..m).map(|_| r.f32() * std::f32::consts::PI).collect();
    let fine = Fb::new("z1").beta(0.8).lo(200.0).f(n);
    let cl = Fb::new("z2").beta(2.1).band(1.0, 200.0).f(n);
    let z3 = Fb::new("z3").beta(1.9).band(3.0, 500.0).f(n);
    let z4 = Fb::new("z4").beta(2.6).band(2.0, 16.0).f(n);
    let blot = warp_k(&z3, &cl, &fine, 16.0, 3.0);
    let mut sc = line(n, n, &walks(n, 60, 260.0, "zs", 0.004, 0.0, 2048.0), 0.75);
    sc.scale(0.5);
    let px_m = t / n as f32;
    let mut rr = vec![0.0f32; n * n];
    let mut gg = vec![0.0f32; n * n];
    let mut bb = vec![0.0f32; n * n];
    for y in 0..n {
        let ym = (y as f32 + 0.5) * px_m;
        for x in 0..n {
            let xm = (x as f32 + 0.5) * px_m;
            let i = y * n + x;
            let id = c.id[i] as usize;
            let th = th_arr[id];
            let fern = ((xm * th.cos() + ym * th.sin()) * 2600.0).sin() * 0.05;
            let mut rv = 0.5 + (a_arr[id] - 0.5) * 0.42 + fern + fine.d[i] * 0.03 + cl.d[i] * 0.05;
            rv += sc.d[i] * 0.2;
            rr[i] = rv;
            gg[i] = 0.55 + z4.d[i] * 0.10 + fine.d[i] * 0.015 - sc.d[i] * 0.2;
            bb[i] = (sstep(0.5, 2.0, blot.d[i]) * 0.85 + sstep(2.2, 3.0, fine.d[i]) * 0.4)
                .clamp(0.0, 1.0);
        }
    }
    pack(n, n, &rr, &gg, &bb)
}

// ------------------------------------------------------------------ rust
fn gen_rust() -> Map {
    let n = 512;
    let cl = Fb::new("u1").beta(2.0).band(2.0, 500.0).f(n);
    let cl_roll = roll_px(&cl, 0.0, 300.0 / 2048.0);
    let u2 = Fb::new("u2").beta(1.6).band(12.0, 0.0).f(n);
    let mid = warp_k(&u2, &cl, &cl_roll, 10.0, 10.0);
    let fine = Fb::new("u3").beta(0.7).lo(250.0).f(n);
    let u4 = Fb::new("u4").beta(1.0).band(90.0, 500.0).f(n);
    let u5 = Fb::new("u5").beta(1.7).band(4.0, 0.0).f(n);
    let loss = warp_k(&u5, &mid, &fine, 5.0, 3.0);
    let mut rr = vec![0.0f32; n * n];
    let mut gg = vec![0.0f32; n * n];
    let mut bb = vec![0.0f32; n * n];
    for i in 0..n * n {
        let pit = sstep(1.2, 2.2, u4.d[i]);
        let flake = sstep(0.6, 0.75, mid.d[i] + fine.d[i] * 0.15);
        rr[i] = 0.5 + cl.d[i] * 0.10 + mid.d[i] * 0.12 + fine.d[i] * 0.07 - pit * 0.2 + flake * 0.1;
        gg[i] = 0.5 + mid.d[i] * 0.08 + fine.d[i] * 0.06 - pit * 0.25 + flake * 0.18;
        bb[i] = u01(loss.d[i], 2.8);
    }
    pack(n, n, &rr, &gg, &bb)
}

// ------------------------------------------------------------------ wood
fn gen_wood() -> Map {
    let n = 512;
    let t = tile("wood");
    let pw = 0.15f32;
    let px_m = t / n as f32;
    let mut r = Rng::from_str("wood");
    let cut: Vec<f32> = (0..16).map(|_| r.f32() * t).collect();
    let sh: Vec<usize> = (0..16).map(|_| r.usize(n)).collect();
    let n1: Vec<f32> = (0..32).map(|_| gauss(&mut r, 0.12)).collect();
    let n2: Vec<f32> = (0..32).map(|_| gauss(&mut r, 0.04)).collect();
    let o1 = Fb::new("o1").beta(1.5).lo(40.0).an(0.05, 1.0).f(n);
    let o2 = Fb::new("o2").beta(1.1).lo(160.0).an(0.04, 1.0).f(n);
    let cl = Fb::new("o3").beta(2.2).band(2.0, 150.0).an(0.35, 1.0).f(n);
    let o4 = Fb::new("o4").beta(1.2).lo(120.0).an(0.02, 1.0).f(n);
    let mut q = Rng::from_str("knot");
    let mut pts = Vec::with_capacity(70);
    for _ in 0..70 {
        let x = q.f32() * n as f32;
        let y = q.f32() * n as f32;
        pts.push((x, y));
    }
    let ws: Vec<f32> = (0..70).map(|_| q.range(0.5, 1.0)).collect();
    let kn = splat(n, n, &pts, &ws, 7.0);
    let chk = Field::from_fn(n, n, |_, _, x, y| sstep(1.9, 2.4, o4.d[y * n + x]));
    let mut rr = vec![0.0f32; n * n];
    let mut gg = vec![0.0f32; n * n];
    let mut bb = vec![0.0f32; n * n];
    for y in 0..n {
        let ym = (y as f32 + 0.5) * px_m;
        for x in 0..n {
            let xm = (x as f32 + 0.5) * px_m;
            let i = y * n + x;
            let p = ((xm / pw).floor() as i32).rem_euclid(16) as usize;
            let fx = xm.rem_euclid(pw);
            let yy = (ym + cut[p]).rem_euclid(t);
            let pid = p * 2 + if yy > 1.35 { 1 } else { 0 };
            let gr = o1.d[((y + sh[p]) % n) * n + x];
            let gr2 = o2.d[i];
            let gap0 = 1.0 - sstep(0.0015, 0.006, fx.min(pw - fx) + gr2 * 0.0005);
            let butt = 1.0 - sstep(0.001, 0.004, (yy - 1.35).abs().min(yy.min(t - yy)));
            let gap = gap0.max(butt);
            let gshape = 1.0 - (fx / pw * 2.0 - 1.0).powi(2);
            rr[i] = 0.52 + n1[pid] + gr * 0.07 + gr2 * 0.05 + cl.d[i] * 0.05
                - gap * 0.4
                - sat(kn.d[i]) * 0.25
                - chk.d[i] * 0.2;
            gg[i] = 0.62 + gshape * 0.12 + gr * 0.03 + gr2 * 0.04 + n2[pid]
                - gap * 0.55
                - chk.d[i] * 0.15;
            bb[i] = (sstep(0.2, 2.2, cl.d[i] + gr * 0.4) * 0.8 + gap * 0.9).clamp(0.0, 1.0);
        }
    }
    pack(n, n, &rr, &gg, &bb)
}

// ------------------------------------------------------------------ streaks (512 × 1024, 8 m × 16 m)
fn streak_layer(
    w: usize,
    h: usize,
    seed: &str,
    count: usize,
    wr: (f32, f32),
    lr: (f32, f32),
    wob: f32,
) -> Field {
    let mut r = Rng::from_str(seed);
    let mut a = Field::zeros(w, h);
    let wf = w as f32;
    let hf = h as f32;
    let (wlo, whi) = (wr.0.ln(), wr.1.ln());
    let (llo, lhi) = (lr.0.ln(), lr.1.ln());
    let mut cum: Vec<f32> = Vec::new();
    for _ in 0..count {
        let x0 = r.f32() * wf;
        let y0 = r.f32() * hf;
        let w0 = r.range(wlo, whi).exp();
        let l = (r.range(llo, lhi).exp() as usize).max(1);
        let amp = r.range(0.25, 1.0);
        cum.clear();
        let mut acc = 0.0f32;
        for _ in 0..l {
            acc += r.normal(0.035 * wob * 2.0);
            cum.push(acc);
        }
        let pw = r.range(0.6, 1.8);
        if l < 2 {
            continue;
        }
        let k = (w0 * 3.0) as i64 + 2;
        let y0i = y0 as i64;
        for i in 0..l {
            let s = i as f32 / l as f32;
            let it = amp * (s * 30.0).min(1.0) * (1.0 - s).powf(pw);
            let ww = w0 * (1.0 - 0.55 * s);
            if it <= 1e-5 || ww <= 1e-4 {
                continue;
            }
            let sig = ww.max(0.45);
            let cxx = x0 + cum[i];
            let base_col = cxx.floor() as i64;
            let row = (y0i - i as i64).rem_euclid(h as i64) as usize;
            let mut sum = 0.0f32;
            for m in -k..=k {
                let dx = (base_col + m) as f32 + 0.5 - cxx;
                sum += (-(dx / sig) * (dx / sig)).exp();
            }
            // area-preserving across resolution: peak = it for ww >= 1, fades with ww for sub-pixel drips
            let sc = it * ww * 1.7725 / sum.max(1e-6);
            for m in -k..=k {
                let dx = (base_col + m) as f32 + 0.5 - cxx;
                let val = (-(dx / sig) * (dx / sig)).exp() * sc;
                let col = (base_col + m).rem_euclid(w as i64) as usize;
                let idx = row * w + col;
                if val > a.d[idx] {
                    a.d[idx] = val;
                }
            }
        }
    }
    a
}

fn gen_streaks() -> Map {
    let (w, h) = dims("streaks");
    let nz = Fb::new("k1").beta(1.4).lo(20.0).an(0.12, 1.0).wh(w, h);
    let mut wide = streak_layer(w, h, "kw", 170, (1.5, 8.5), (150.0, 750.0), 2.0);
    wide.scale(0.75);
    let kd = streak_layer(w, h, "kd", 1100, (0.3, 1.25), (60.0, 450.0), 1.6);
    let kr = streak_layer(w, h, "kr", 60, (0.75, 3.75), (100.0, 550.0), 1.6);
    let kr2 = streak_layer(w, h, "kr2", 220, (0.25, 1.0), (30.0, 300.0), 1.6);
    let kf = streak_layer(w, h, "kf", 2600, (0.2, 0.55), (25.0, 210.0), 1.6);
    let mut rr = vec![0.0f32; w * h];
    let mut gg = vec![0.0f32; w * h];
    let mut bb = vec![0.0f32; w * h];
    for i in 0..w * h {
        let nzv = nz.d[i];
        let m1 = (0.85 + nzv * 0.28).clamp(0.0, 1.2);
        let m2 = (0.85 + nzv * 0.30).clamp(0.0, 1.2);
        rr[i] = wide.d[i].max(kd.d[i]) * m1;
        gg[i] = kr.d[i].max(kr2.d[i]) * m2;
        bb[i] = (u01(nzv, 2.2) * 0.45).max(kf.d[i]);
    }
    pack(w, h, &rr, &gg, &bb)
}

// ------------------------------------------------------------------ grime
fn gen_grime() -> Map {
    let n = 512;
    let a = Fb::new("g1").beta(2.3).band(2.0, 500.0).f(n);
    let b = Fb::new("g2").beta(1.9).lo(5.0).f(n);
    let c = Fb::new("g3").beta(1.0).lo(60.0).f(n);
    let a_roll = roll_px(&a, 700.0 / 2048.0, 0.0);
    let d = warp_k(&b, &a, &a_roll, 40.0, 40.0);
    let g4 = Fb::new("g4").beta(0.4).lo(300.0).f(n);
    let mut rr = vec![0.0f32; n * n];
    let mut gg = vec![0.0f32; n * n];
    let mut bb = vec![0.0f32; n * n];
    for i in 0..n * n {
        rr[i] = u01(a.d[i], 2.6);
        gg[i] = u01(d.d[i] + c.d[i] * 0.12, 2.6);
        bb[i] = (u01(c.d[i] * 0.6 + g4.d[i] * 0.6, 3.0) + sstep(2.6, 3.3, c.d[i]) * 0.4)
            .clamp(0.0, 1.0);
    }
    pack(n, n, &rr, &gg, &bb)
}

// =================================================================================================
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    fn maps() -> &'static Maps {
        static M: OnceLock<Maps> = OnceLock::new();
        M.get_or_init(Maps::generate)
    }

    #[test]
    fn wrap_sample_and_roll() {
        let f = Field::from_fn(16, 16, |u, v, _, _| {
            (u * std::f32::consts::TAU).sin() + 0.5 * (v * std::f32::consts::TAU).cos()
        });
        for j in 0..16 {
            for i in 0..16 {
                let a = f.get_w(i, j);
                assert!((a - f.get_w(i + 16, j - 16)).abs() < 1e-6);
            }
        }
        // bilinear sample at integer indices returns the texel and wraps
        assert!((f.sample_px(3.0, 5.0) - f.get_w(3, 5)).abs() < 1e-6);
        assert!((f.sample_px(-13.0, 21.0) - f.get_w(3, 5)).abs() < 1e-6);
        // rolling by a full tile is the identity
        let r = roll_px(&f, 1.0, 0.0);
        for i in 0..f.d.len() {
            assert!((r.d[i] - f.d[i]).abs() < 1e-4);
        }
    }

    #[test]
    fn map_sample_wraps() {
        let m = Map {
            w: 4,
            h: 4,
            px: (0..16)
                .map(|i| [(i % 4) as f32, (i / 4) as f32, 0.5])
                .collect(),
        };
        // texel centres at (i+.5)/4
        let a = m.sample(0.125, 0.125);
        assert!((a[0] - 0.0).abs() < 1e-5 && (a[1] - 0.0).abs() < 1e-5);
        let b = m.sample(1.125, 0.125);
        assert!((b[0] - a[0]).abs() < 1e-5 && (b[1] - a[1]).abs() < 1e-5);
        let c = m.sample(-0.125, 0.875);
        assert!((c[0] - 3.0).abs() < 1e-5 && (c[1] - 3.0).abs() < 1e-5);
        let d = m.sample(0.125 + 1.0, 0.125 - 1.0);
        assert!((d[0] - 0.0).abs() < 1e-5 && (d[1] - 0.0).abs() < 1e-5);
    }

    #[test]
    fn maps_generated_bounded_and_deterministic() {
        let m = maps();
        for name in NAMES {
            let map = m
                .get(name)
                .unwrap_or_else(|| panic!("mapa ausente: {name}"));
            let (w, h) = dims(name);
            assert_eq!((map.w, map.h), (w, h), "{name}: dimensoes");
            assert_eq!(map.px.len(), w * h);
            let mut lo = [f32::MAX; 3];
            let mut hi = [f32::MIN; 3];
            for p in &map.px {
                for k in 0..3 {
                    assert!(p[k].is_finite(), "{name}: nao finito");
                    assert!(
                        p[k] >= 0.0 && p[k] <= 1.0,
                        "{name}: fora de [0,1]: {}",
                        p[k]
                    );
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
            // every channel carries some variation (not a flat placeholder)
            for k in 0..3 {
                assert!(
                    hi[k] - lo[k] > 0.08,
                    "{name}: canal {k} plano ({}..{})",
                    lo[k],
                    hi[k]
                );
            }
        }
        // determinism: regenerating a small and a big map gives identical pixels
        for name in ["grime", "gravel", "pavers"] {
            let a = generate(name);
            let b = generate(name);
            assert_eq!(a.px, b.px, "{name}: nao deterministico");
        }
    }

    #[test]
    fn borders_wrap_smoothly() {
        // left and right (top and bottom) edge columns/rows must be as close as neighbouring
        // interior columns/rows: the tile has no seam.
        let m = maps();
        for name in [
            "grime", "gravel", "rust", "wood", "brick", "roof", "streaks",
        ] {
            let map = m.get(name).unwrap();
            let (w, h) = (map.w, map.h);
            let col_diff = |x0: usize, x1: usize| -> f32 {
                let mut s = 0.0f32;
                for y in 0..h {
                    for k in 0..3 {
                        s += (map.px[y * w + x0][k] - map.px[y * w + x1][k]).abs();
                    }
                }
                s / (h * 3) as f32
            };
            let row_diff = |y0: usize, y1: usize| -> f32 {
                let mut s = 0.0f32;
                for x in 0..w {
                    for k in 0..3 {
                        s += (map.px[y0 * w + x][k] - map.px[y1 * w + x][k]).abs();
                    }
                }
                s / (w * 3) as f32
            };
            let seam_x = col_diff(0, w - 1);
            let inner_x = (1..w - 1)
                .map(|x| col_diff(x, x + 1))
                .fold(0.0f32, f32::max)
                .max(col_diff(w / 2, w / 2 + 1));
            let seam_y = row_diff(0, h - 1);
            let inner_y = row_diff(h / 2, h / 2 + 1).max(row_diff(1, 2));
            // seam difference must not exceed the local interior step by more than a small margin
            assert!(
                seam_x <= inner_x * 1.5 + 0.01,
                "{name}: emenda horizontal: seam {seam_x} vs interior {inner_x}"
            );
            assert!(
                seam_y <= inner_y * 1.5 + 0.01,
                "{name}: emenda vertical: seam {seam_y} vs interior {inner_y}"
            );
            // and bilinear sampling is periodic
            let a = map.sample(0.0, 0.37);
            let b = map.sample(1.0, 0.37);
            assert!(
                (a[0] - b[0]).abs() < 1e-4
                    && (a[1] - b[1]).abs() < 1e-4
                    && (a[2] - b[2]).abs() < 1e-4
            );
        }
    }

    #[test]
    fn lookup_matches_sample() {
        let m = maps();
        let p = [1.7f32, 2.3];
        let r = m.lookup("grime", p, 4.0, 1.0, [0.0, 0.0], 0.0);
        let s = m.get("grime").unwrap().sample(1.7 / 4.0, 2.3 / 4.0);
        for k in 0..3 {
            assert!((r[k] - s[k]).abs() < 1e-6);
        }
        // aspect .5 halves v scale (streaks 8×16 m)
        let r = m.lookup("streaks", p, 8.0, 0.5, [0.0, 0.0], 0.0);
        let s = m.get("streaks").unwrap().sample(1.7 / 8.0, 2.3 / 16.0);
        for k in 0..3 {
            assert!((r[k] - s[k]).abs() < 1e-6);
        }
        // unknown map is neutral grey
        assert_eq!(
            m.lookup("nao_existe", p, 1.0, 1.0, [0.0, 0.0], 0.0),
            [0.5, 0.5, 0.5]
        );
        assert!(Maps::default().get("brick").is_none());
        assert_eq!(
            Maps::default().lookup("brick", p, 1.0, 1.0, [0.0, 0.0], 0.0),
            [0.5, 0.5, 0.5]
        );
    }

    #[test]
    fn walk_cracks_are_periodic_points() {
        let p = walks(256, 6, 1500.0, "test", 0.1, 0.5, 4096.0);
        assert!(p.len() > 100);
        assert!(p.iter().all(|q| q.0.is_finite() && q.1.is_finite()));
        let p2 = walks(256, 6, 1500.0, "test", 0.1, 0.5, 4096.0);
        assert_eq!(p.len(), p2.len());
        assert_eq!(p[0], p2[0]);
    }

    #[test]
    fn srgb_lut_and_bilinear_image_sampling() {
        // sRGB → linear endpoints and mid grey
        assert!((srgb_to_linear(0.0)).abs() < 1e-9);
        assert!((srgb_to_linear(1.0) - 1.0).abs() < 1e-6);
        let gray_mid = srgb_to_linear(128.0 / 255.0);
        assert!(
            (gray_mid - 0.215_860_8).abs() < 1e-4,
            "mid grey linear: {gray_mid}"
        );

        // 2×2 top-down RGBA: top row red/green, bottom row blue/white
        let px = vec![
            255, 0, 0, 255, // top-left (u<0.5, v>0.5)
            0, 255, 0, 255, // top-right
            0, 0, 255, 255, // bottom-left (u<0.5, v<0.5)
            255, 255, 255, 255, // bottom-right
        ];
        let img = ImageTex::from_rgba8(2, 2, px).unwrap();
        assert_eq!(img.w, 2);
        assert_eq!(img.h, 2);
        let tl = img.sample([0.25, 0.75]);
        assert!(
            tl[0] > 0.99 && tl[1] < 1e-4 && tl[2] < 1e-4,
            "top-left red: {tl:?}"
        );
        let tr = img.sample([0.75, 0.75]);
        assert!(tr[1] > 0.99 && tr[0] < 1e-4, "top-right green: {tr:?}");
        let bl = img.sample([0.25, 0.25]);
        assert!(bl[2] > 0.99 && bl[0] < 1e-4, "bottom-left blue: {bl:?}");
        let br = img.sample([0.75, 0.25]);
        assert!(br.iter().all(|&c| c > 0.99), "bottom-right white: {br:?}");
        // bilinear halfway between red and green in the top row
        let mixed = img.sample([0.5, 0.75]);
        assert!(
            (mixed[0] - 0.5).abs() < 1e-4 && (mixed[1] - 0.5).abs() < 1e-4 && mixed[2] < 1e-4,
            "bilinear red/green: {mixed:?}"
        );
        // clamp-to-edge vs wrap at u = 1.0
        let edge = img.sample([1.0, 0.75]);
        assert!(
            edge[1] > 0.99 && edge[0] < 1e-4,
            "clamped edge stays green: {edge:?}"
        );
        let wrapped = img.sample_wrap([1.0, 0.75], true);
        assert!(
            (wrapped[0] - 0.5).abs() < 1e-4 && (wrapped[1] - 0.5).abs() < 1e-4,
            "repeat blends green with red across seam: {wrapped:?}"
        );
        let rgba = img.sample_rgba([0.5, 0.75]);
        assert!((rgba[3] - 1.0).abs() < 1e-6);
        // mean over the four pixels is (0.5, 0.5, 0.5) in scene-linear light
        let mean = img.mean();
        assert!(
            mean.iter().all(|&c| (c - 0.5).abs() < 1e-4),
            "mean RGB: {mean:?}"
        );

        // 128 grey test through a real PNG + TextureBank cache
        let dir = std::env::temp_dir().join(format!(
            "cinematica_tex_test_{}_{}",
            std::process::id(),
            line!()
        ));
        std::fs::create_dir_all(dir.join("textures")).unwrap();
        let png_path = dir.join("textures").join("gray.png");
        let buf = image::RgbaImage::from_raw(1, 1, vec![128, 128, 128, 255]).unwrap();
        buf.save(&png_path).unwrap();
        let img2 = ImageTex::load(&png_path).unwrap();
        let g = img2.sample([0.5, 0.5]);
        assert!(
            (g[0] - gray_mid).abs() < 1e-3,
            "PNG sRGB→linear: {g:?} vs {gray_mid}"
        );
        let bank = TextureBank::with_root(&dir);
        let s = bank.sample("textures/gray.png", [0.5, 0.5], false).unwrap();
        assert!((s[0] - gray_mid).abs() < 1e-3);
        assert_eq!(bank.cached_len(), 1);
        let _ = bank.sample("textures/gray.png", [0.25, 0.5], false);
        assert_eq!(bank.cached_len(), 1, "segunda amostra usa cache");
        // absent image: None, callers keep their average fallback; path traversal rejected
        assert!(bank
            .sample("textures/missing.png", [0.5, 0.5], false)
            .is_none());
        assert!(bank.resolve("../fora.png").is_none());
        let missing = TextureBank::with_root(dir.join("nao_existe"));
        assert!(missing
            .sample("textures/gray.png", [0.5, 0.5], false)
            .is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn assets_textures_are_bundled_and_loadable() {
        let root = assets_root();
        assert!(
            root.join("textures/r2_billboard.png").is_file(),
            "PNG do repo ausente em {}",
            root.display()
        );
        let bank = TextureBank::new();
        let rgba = bank
            .sample_rgba("textures/signs/bb2_strap_mask.png", [0.5, 0.5], false)
            .expect("máscara PNG de signs deve carregar de assets/textures");
        assert!(rgba.iter().all(|v| v.is_finite()));
        assert!(bank.mean("textures/signs/bb2_strap_mask.png").is_some());
        assert_eq!(bank.cached_len(), 1);
        // todos os arquivos referenciados pelos materiais estão presentes
        for rel in [
            "textures/signs/bb1_art.png",
            "textures/signs/bb1_mask.png",
            "textures/signs/bb1_side.png",
            "textures/signs/bb2_a.png",
            "textures/signs/bb2_b.png",
            "textures/signs/bb2_header.png",
            "textures/signs/bb2_strap.png",
            "textures/signs/bb2_strap_mask.png",
            "textures/signs/bb2_superdrip.png",
            "textures/signs/blade.png",
            "textures/signs/double_ad.png",
            "textures/signs/finance_blue.png",
            "textures/signs/kiosk_screen.png",
            "textures/signs/marquee.png",
            "textures/signs/red_sign.png",
            "textures/signs/shops.png",
            "textures/signs/superdrip_fascia.png",
            "textures/signs/ticker.png",
            "textures/signs/triple_ad.png",
            "textures/signs/vr.png",
            "textures/signs/wrap_ad.png",
            "textures/r2_billboard.png",
        ] {
            assert!(
                root.join(rel).is_file(),
                "faltando {}",
                root.join(rel).display()
            );
        }
    }

    #[test]
    #[ignore = "benchmark: cargo test --release -p cinematica map_generation_timing -- --ignored --nocapture"]
    fn map_generation_timing() {
        let t0 = std::time::Instant::now();
        let m = Maps::generate();
        let total = t0.elapsed();
        for n in NAMES {
            let t = std::time::Instant::now();
            let _ = generate(n);
            println!(
                "{:12} {:>6.0} ms  ({}x{})",
                n,
                t.elapsed().as_secs_f64() * 1000.0,
                m.get(n).unwrap().w,
                m.get(n).unwrap().h
            );
        }
        println!(
            "Maps::generate total: {:.0} ms",
            total.as_secs_f64() * 1000.0
        );
    }
}
