//! Stable Fluids (Jos Stam, 1999) on a 2-D grid, plus vorticity confinement.
//!
//! Semi-Lagrangian advection, implicit diffusion and pressure projection by
//! Gauss-Seidel. The grid is the footprint of the fog on the ground: the
//! raymarcher later extrudes it into a volume, which is what makes it read as
//! smoke instead of a carpet.

#![allow(clippy::too_many_arguments)]

#[inline]
fn ix(w: usize, h: usize, i: isize, j: isize) -> usize {
    let i = i.rem_euclid(w as isize) as usize;
    let j = j.clamp(0, h as isize - 1) as usize;
    j * w + i
}

fn set_bnd(w: usize, h: usize, b: usize, x: &mut [f32]) {
    for i in 0..w {
        x[i] = x[i + w];
        x[(h - 1) * w + i] = x[(h - 2) * w + i];
    }
    let neg = b == 1;
    for j in 0..h {
        x[j * w] = if neg { -x[j * w + 1] } else { x[j * w + 1] };
        x[j * w + w - 1] = if neg {
            -x[j * w + w - 2]
        } else {
            x[j * w + w - 2]
        };
    }
}

fn diffuse(
    w: usize,
    h: usize,
    dt: f32,
    b: usize,
    x: &mut [f32],
    x0: &[f32],
    diff: f32,
    iters: usize,
) {
    let a = dt * diff * (w * h) as f32;
    if a <= 1e-9 {
        x.copy_from_slice(x0);
        return;
    }
    let c = 1.0 + 4.0 * a;
    for _ in 0..iters {
        for j in 1..h - 1 {
            for i in 1..w - 1 {
                let k = j * w + i;
                x[k] = (x0[k] + a * (x[k - 1] + x[k + 1] + x[k - w] + x[k + w])) / c;
            }
        }
        set_bnd(w, h, b, x);
    }
}

fn advect(w: usize, h: usize, dt: f32, b: usize, d: &mut [f32], d0: &[f32], u: &[f32], v: &[f32]) {
    let adv = dt * w.max(h) as f32;
    for j in 1..h - 1 {
        for i in 1..w - 1 {
            let k = j * w + i;
            let x = i as f32 - adv * u[k];
            let y = j as f32 - adv * v[k];
            let i0 = x.floor() as isize;
            let j0 = y.floor() as isize;
            let s1 = x - i0 as f32;
            let s0 = 1.0 - s1;
            let t1 = y - j0 as f32;
            let t0 = 1.0 - t1;
            let a = ix(w, h, i0, j0);
            let bb = ix(w, h, i0 + 1, j0);
            let c = ix(w, h, i0, j0 + 1);
            let e = ix(w, h, i0 + 1, j0 + 1);
            d[k] = s0 * (t0 * d0[a] + t1 * d0[c]) + s1 * (t0 * d0[bb] + t1 * d0[e]);
        }
    }
    set_bnd(w, h, b, d);
}

fn project(w: usize, h: usize, u: &mut [f32], v: &mut [f32], p: &mut [f32], div: &mut [f32]) {
    let hx = 1.0 / w as f32;
    for j in 1..h - 1 {
        for i in 1..w - 1 {
            let k = j * w + i;
            div[k] = -0.5 * (u[k + 1] - u[k - 1] + v[k + w] - v[k - w]) * hx;
            p[k] = 0.0;
        }
    }
    for _ in 0..24 {
        for j in 1..h - 1 {
            for i in 1..w - 1 {
                let k = j * w + i;
                p[k] = (div[k] + p[k - 1] + p[k + 1] + p[k - w] + p[k + w]) * 0.25;
            }
        }
    }
    for j in 1..h - 1 {
        for i in 1..w - 1 {
            let k = j * w + i;
            u[k] -= 0.5 * (p[k + 1] - p[k - 1]) * w as f32;
            v[k] -= 0.5 * (p[k + w] - p[k - w]) * h as f32;
        }
    }
}

#[derive(Clone, Debug)]
pub struct Fluid {
    pub w: usize,
    pub h: usize,
    pub diff: f32,
    pub visc: f32,
    pub u: Vec<f32>,
    pub v: Vec<f32>,
    pub d: Vec<f32>,
    u0: Vec<f32>,
    v0: Vec<f32>,
    d0: Vec<f32>,
    p: Vec<f32>,
    div: Vec<f32>,
    curl: Vec<f32>,
}

impl Fluid {
    pub fn new(w: usize, h: usize) -> Fluid {
        let n = w * h;
        Fluid {
            w,
            h,
            diff: 0.0004,
            visc: 0.00002,
            u: vec![0.0; n],
            v: vec![0.0; n],
            d: vec![0.0; n],
            u0: vec![0.0; n],
            v0: vec![0.0; n],
            d0: vec![0.0; n],
            p: vec![0.0; n],
            div: vec![0.0; n],
            curl: vec![0.0; n],
        }
    }

    pub fn clear(&mut self) {
        for x in self
            .u
            .iter_mut()
            .chain(self.v.iter_mut())
            .chain(self.d.iter_mut())
        {
            *x = 0.0;
        }
        self.p.fill(0.0);
    }

    pub fn add_density(&mut self, cx: f32, cy: f32, r: f32, amount: f32) {
        let (fw, fh) = (self.w as f32, self.h as f32);
        let (px, py) = (cx * fw, cy * fh);
        let rr = (r * fh.min(fw)).max(1.0);
        let i0 = ((px - rr) as isize).max(0);
        let i1 = ((px + rr) as isize).min(self.w as isize - 1);
        let j0 = ((py - rr) as isize).max(0);
        let j1 = ((py + rr) as isize).min(self.h as isize - 1);
        for j in j0..=j1 {
            for i in i0..=i1 {
                let dx = i as f32 - px;
                let dy = j as f32 - py;
                let g = (-(dx * dx + dy * dy) / (rr * rr + 1e-6)).exp();
                self.d[j as usize * self.w + i as usize] += g * amount;
            }
        }
    }

    pub fn add_force(&mut self, cx: f32, cy: f32, fx: f32, fy: f32, r: f32) {
        let (fw, fh) = (self.w as f32, self.h as f32);
        let (px, py) = (cx * fw, cy * fh);
        let rr = (r * fh.min(fw)).max(1.0);
        for j in ((py - rr) as isize).max(0)..=((py + rr) as isize).min(self.h as isize - 1) {
            for i in ((px - rr) as isize).max(0)..=((px + rr) as isize).min(self.w as isize - 1) {
                let dx = i as f32 - px;
                let dy = j as f32 - py;
                let g = (-(dx * dx + dy * dy) / (rr * rr + 1e-6)).exp();
                self.u[j as usize * self.w + i as usize] += fx * g;
                self.v[j as usize * self.w + i as usize] += fy * g;
            }
        }
    }

    /// Bilinear density sample in normalised coordinates (0..1).
    pub fn density_at(&self, x: f32, y: f32) -> f32 {
        let fx = (x.clamp(0.0, 1.0) * (self.w - 1) as f32).max(0.0);
        let fy = (y.clamp(0.0, 1.0) * (self.h - 1) as f32).max(0.0);
        let i0 = fx.floor() as usize;
        let j0 = fy.floor() as usize;
        let i1 = (i0 + 1).min(self.w - 1);
        let j1 = (j0 + 1).min(self.h - 1);
        let tx = fx - i0 as f32;
        let ty = fy - j0 as f32;
        let d = |i: usize, j: usize| self.d[j * self.w + i];
        (d(i0, j0) * (1.0 - tx) + d(i1, j0) * tx) * (1.0 - ty)
            + (d(i0, j1) * (1.0 - tx) + d(i1, j1) * tx) * ty
    }

    fn vorticity(&mut self, strength: f32, dt: f32) {
        let (w, h) = (self.w, self.h);
        for j in 1..h - 1 {
            for i in 1..w - 1 {
                let k = j * w + i;
                self.curl[k] =
                    (self.v[k + 1] - self.v[k - 1] - self.u[k + w] + self.u[k - w]) * 0.5;
            }
        }
        for j in 2..h - 2 {
            for i in 2..w - 2 {
                let k = j * w + i;
                let mut nx = (self.curl[k + 1] - self.curl[k - 1]).abs();
                let mut ny = (self.curl[k + w] - self.curl[k - w]).abs();
                let mag = (nx * nx + ny * ny).sqrt() + 1e-5;
                nx /= mag;
                ny /= mag;
                let c = self.curl[k];
                self.u[k] += strength * dt * (ny * c);
                self.v[k] += strength * dt * (-nx * c);
            }
        }
    }

    pub fn step(&mut self) {
        let (w, h) = (self.w, self.h);
        let dt = 0.016f32;
        self.u0.copy_from_slice(&self.u);
        self.v0.copy_from_slice(&self.v);
        let mut u = std::mem::take(&mut self.u);
        let mut v = std::mem::take(&mut self.v);
        diffuse(w, h, dt, 1, &mut u, &self.u0, self.visc, 2);
        diffuse(w, h, dt, 2, &mut v, &self.v0, self.visc, 2);
        let mut p = std::mem::take(&mut self.p);
        let mut div = std::mem::take(&mut self.div);
        project(w, h, &mut u, &mut v, &mut p, &mut div);
        let (u2, v2) = (u.clone(), v.clone());
        advect(w, h, dt, 1, &mut u, &u2, &u2, &v2);
        advect(w, h, dt, 2, &mut v, &v2, &u2, &v2);
        project(w, h, &mut u, &mut v, &mut p, &mut div);
        self.u = u;
        self.v = v;
        self.p = p;
        self.div = div;
        self.vorticity(2.4, dt);
        self.d0.copy_from_slice(&self.d);
        let mut d = std::mem::take(&mut self.d);
        diffuse(w, h, dt, 0, &mut d, &self.d0, self.diff, 2);
        let d2 = d.clone();
        advect(w, h, dt, 0, &mut d, &d2, &self.u, &self.v);
        for x in d.iter_mut() {
            *x = x.clamp(0.0, 2.4);
        }
        self.d = d;
    }
}
