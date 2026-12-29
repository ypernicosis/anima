//! Square, tileable (wrap-around) scalar fields and the operations the growth sims need.

/// Run `f(y, row)` for every row of an `n`-wide buffer on all cores.
pub fn par_rows<T: Send>(data: &mut [T], n: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    let threads = std::thread::available_parallelism().map(|c| c.get()).unwrap_or(4);
    let rows = data.len() / n;
    let per = rows.div_ceil(threads).max(1);
    std::thread::scope(|s| {
        for (ci, chunk) in data.chunks_mut(per * n).enumerate() {
            let f = &f;
            s.spawn(move || {
                for (ri, row) in chunk.chunks_mut(n).enumerate() {
                    f(ci * per + ri, row);
                }
            });
        }
    });
}

/// An `n x n` tileable field of f32.
#[derive(Debug, Clone)]
pub struct Field {
    /// Side length in texels.
    pub n: usize,
    /// Row-major values.
    pub d: Vec<f32>,
}

impl Field {
    /// Field filled with `v`.
    pub fn new(n: usize, v: f32) -> Self {
        Field { n, d: vec![v; n * n] }
    }
    /// Field from a per-texel function (parallel). `f(x, y)` gets texel coords.
    pub fn from_fn(n: usize, f: impl Fn(usize, usize) -> f32 + Sync) -> Self {
        let mut d = vec![0.0; n * n];
        par_rows(&mut d, n, |y, row| {
            for (x, v) in row.iter_mut().enumerate() {
                *v = f(x, y);
            }
        });
        Field { n, d }
    }
    /// Value with wrap-around.
    #[inline]
    pub fn at(&self, x: i32, y: i32) -> f32 {
        let n = self.n as i32;
        self.d[(y.rem_euclid(n) * n + x.rem_euclid(n)) as usize]
    }
    /// Mutable texel with wrap-around.
    #[inline]
    pub fn at_mut(&mut self, x: i32, y: i32) -> &mut f32 {
        let n = self.n as i32;
        &mut self.d[(y.rem_euclid(n) * n + x.rem_euclid(n)) as usize]
    }
    /// Bilinear sample at texel coordinates (wraps).
    pub fn sample(&self, x: f32, y: f32) -> f32 {
        let x0 = x.floor();
        let y0 = y.floor();
        let fx = x - x0;
        let fy = y - y0;
        let (x0, y0) = (x0 as i32, y0 as i32);
        let a = self.at(x0, y0) + (self.at(x0 + 1, y0) - self.at(x0, y0)) * fx;
        let b = self.at(x0, y0 + 1) + (self.at(x0 + 1, y0 + 1) - self.at(x0, y0 + 1)) * fx;
        a + (b - a) * fy
    }
    /// Separable box blur of radius r, applied `passes` times (3 passes ~ Gaussian).
    pub fn blur(&self, r: usize, passes: usize) -> Field {
        let mut cur = self.clone();
        let n = self.n;
        for _ in 0..passes {
            for horizontal in [true, false] {
                let src = cur.clone();
                par_rows(&mut cur.d, n, |y, row| {
                    let w = (2 * r + 1) as f32;
                    for (x, v) in row.iter_mut().enumerate() {
                        let mut s = 0.0;
                        for k in -(r as i32)..=(r as i32) {
                            s += if horizontal { src.at(x as i32 + k, y as i32) } else { src.at(x as i32, y as i32 + k) };
                        }
                        *v = s / w;
                    }
                });
            }
        }
        cur
    }
    /// Min and max value.
    pub fn range(&self) -> (f32, f32) {
        self.d.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)))
    }
    /// Mean value.
    pub fn mean(&self) -> f32 {
        self.d.iter().sum::<f32>() / self.d.len() as f32
    }
    /// Rescaled copy in [0, 1].
    pub fn normalized(&self) -> Field {
        let (lo, hi) = self.range();
        let s = 1.0 / (hi - lo).max(1e-12);
        Field { n: self.n, d: self.d.iter().map(|v| (v - lo) * s).collect() }
    }
    /// Map every value.
    pub fn map(&self, f: impl Fn(f32) -> f32 + Sync) -> Field {
        Field { n: self.n, d: self.d.iter().map(|&v| f(v)).collect() }
    }
    /// Combine two fields texel by texel.
    pub fn zip(&self, o: &Field, f: impl Fn(f32, f32) -> f32) -> Field {
        Field { n: self.n, d: self.d.iter().zip(&o.d).map(|(&a, &b)| f(a, b)).collect() }
    }
    /// Box-downsampled copy at half resolution (keeps tiling).
    pub fn half(&self) -> Field {
        let m = self.n / 2;
        Field::from_fn(m, |x, y| {
            let (x, y) = (2 * x as i32, 2 * y as i32);
            0.25 * (self.at(x, y) + self.at(x + 1, y) + self.at(x, y + 1) + self.at(x + 1, y + 1))
        })
    }
    /// Cavity (local height minus blurred height): positive on bumps, negative in pits.
    pub fn cavity(&self, r: usize) -> Field {
        let b = self.blur(r, 2);
        self.zip(&b, |a, b| a - b)
    }
}
