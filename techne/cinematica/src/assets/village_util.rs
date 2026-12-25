//! Helpers privados do port fiel de `examples/village` (arrays, amostragem, gamma).
#![allow(dead_code)]

use crate::math::Rng;

/// `ss(a, b, x)` de `lib/valley.py` / `people.py`: smoothstep com `a` e `b` em qualquer ordem.
#[inline]
pub fn ss(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `np.arange(start, stop, step)` em f64 (como o numpy), resultado f32.
pub fn arange(start: f32, stop: f32, step: f32) -> Vec<f32> {
    if step == 0.0 {
        return Vec::new();
    }
    let (s, e, d) = (start as f64, stop as f64, step as f64);
    let n = ((e - s) / d).ceil();
    if !(n > 0.0) {
        return Vec::new();
    }
    (0..n as usize).map(|i| (s + i as f64 * d) as f32).collect()
}

/// `np.linspace(a, b, n)`.
pub fn linspace(a: f32, b: f32, n: usize) -> Vec<f32> {
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![a];
    }
    (0..n)
        .map(|i| {
            if i + 1 == n {
                b
            } else {
                a + (b - a) * i as f32 / (n - 1) as f32
            }
        })
        .collect()
}

/// `np.interp(x, xs, ys)` para listas ordenadas.
pub fn interp(x: f32, xs: &[f32], ys: &[f32]) -> f32 {
    if xs.is_empty() {
        return 0.0;
    }
    if x <= xs[0] {
        return ys[0];
    }
    let n = xs.len();
    if x >= xs[n - 1] {
        return ys[n - 1];
    }
    for i in 0..n - 1 {
        if x <= xs[i + 1] {
            let t = (x - xs[i]) / (xs[i + 1] - xs[i]).max(1e-12);
            return ys[i] + (ys[i + 1] - ys[i]) * t;
        }
    }
    ys[n - 1]
}

/// `round(x, n)` do Python (arredonda para o par); usado no `smoke_spots.py`.
pub fn round_to(x: f32, digits: i32) -> f32 {
    let m = 10f64.powi(digits) as f32;
    let v = x * m;
    let f = v.floor();
    let d = v - f;
    let r = if (d - 0.5).abs() < 1e-6 {
        if (f as i64) % 2 == 0 {
            f
        } else {
            f + 1.0
        }
    } else {
        v.round()
    };
    r / m
}

/// Escolha ponderada de `rng.choice(lista, p=pesos)`: consome um `random()`.
pub fn weighted_index(r: &mut Rng, weights: &[f32]) -> usize {
    let total: f32 = weights.iter().sum();
    let u = r.random() * total;
    let mut acc = 0.0f32;
    for (i, &w) in weights.iter().enumerate() {
        acc += w;
        if u < acc {
            return i;
        }
    }
    weights.len().saturating_sub(1)
}

/// `rng.choice(a, ..., replace=False)` determinístico (amostra por Fisher-Yates parcial).
pub fn choice_without_replacement(r: &mut Rng, n: usize, k: usize) -> Vec<usize> {
    let k = k.min(n);
    let mut idx: Vec<usize> = (0..n).collect();
    for i in 0..k {
        let j = i + r.usize(n - i);
        idx.swap(i, j);
    }
    idx.truncate(k);
    idx
}

/// `rng.gamma(shape, scale)` (Marsaglia-Tsang) para as pontas de gelo.
pub fn gamma(r: &mut Rng, shape: f32, scale: f32) -> f32 {
    if shape < 1.0 {
        let u = r.f32().max(1e-7);
        return gamma(r, shape + 1.0, scale) * u.powf(1.0 / shape);
    }
    let d = shape - 1.0 / 3.0;
    let c = 1.0 / (9.0 * d).sqrt();
    loop {
        let x = r.normal(1.0);
        let v = 1.0 + c * x;
        if v <= 0.0 {
            continue;
        }
        let v3 = v * v * v;
        let u = r.f32().max(1e-7);
        if u < 1.0 - 0.0331 * x * x * x * x || u.ln() < 0.5 * x * x + d * (1.0 - v3 + v3.ln()) {
            return d * v3 * scale;
        }
    }
}

/// `np.sign` para escalar (0 devolve 0).
#[inline]
pub fn sign(x: f32) -> f32 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    }
}
