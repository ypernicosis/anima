//! Peel: extrai texturas de fotos para a engine 3D do techne.
//!
//! O fluxo é o da ferramenta de referência (Peel), mas em Rust puro e sem
//! rede: um quadrilátero de quatro cantos sobre a foto é retificado por
//! homografia (com proporções reais estimadas pela perspectiva), a emenda
//! vira costura repetível por sobreposição e mistura, e o brilho da textura
//! vira relevo (normal, rugosidade, oclusão e altura). O resultado é um
//! `Bitmap` RGBA que o estúdio dev grava em `assets/texturas/` e liga ao
//! material `.tmat` do modelo.
//!
//! Tudo aqui é função pura sobre pixels: sem janela, sem GPU, testável.

use std::path::Path;

/// Imagem RGBA8 simples (linha a linha, 4 bytes por pixel).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
}

impl Bitmap {
    pub fn new(w: usize, h: usize, fill: [u8; 4]) -> Bitmap {
        let mut rgba = Vec::with_capacity(w * h * 4);
        for _ in 0..w * h {
            rgba.extend_from_slice(&fill);
        }
        Bitmap { w, h, rgba }
    }

    pub fn from_rgba(w: usize, h: usize, rgba: Vec<u8>) -> Result<Bitmap, String> {
        if w == 0 || h == 0 {
            return Err("imagem vazia".into());
        }
        if rgba.len() != w * h * 4 {
            return Err(format!(
                "buffer RGBA com {} bytes para {}×{}",
                rgba.len(),
                w,
                h
            ));
        }
        Ok(Bitmap { w, h, rgba })
    }

    pub fn get(&self, x: usize, y: usize) -> [u8; 4] {
        if self.w == 0 || self.h == 0 {
            return [0, 0, 0, 0];
        }
        let x = x.min(self.w - 1);
        let y = y.min(self.h - 1);
        let i = (y * self.w + x) * 4;
        [
            self.rgba[i],
            self.rgba[i + 1],
            self.rgba[i + 2],
            self.rgba[i + 3],
        ]
    }

    pub fn set(&mut self, x: usize, y: usize, c: [u8; 4]) {
        if x >= self.w || y >= self.h {
            return;
        }
        let i = (y * self.w + x) * 4;
        self.rgba[i..i + 4].copy_from_slice(&c);
    }

    /// Lê um PNG/JPEG/WebP/GIF do disco como RGBA8.
    pub fn load(path: &Path) -> Result<Bitmap, String> {
        let img = image::open(path)
            .map_err(|e| format!("não consegui abrir a imagem {}: {e}", path.display()))?;
        let rgba = img.to_rgba8();
        let (w, h) = (rgba.width() as usize, rgba.height() as usize);
        Bitmap::from_rgba(w, h, rgba.into_raw())
    }

    /// Grava PNG RGBA8 (cria as pastas que faltarem).
    pub fn save_png(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("não consegui criar {}: {e}", dir.display()))?;
        }
        let img = image::RgbaImage::from_raw(self.w as u32, self.h as u32, self.rgba.clone())
            .ok_or_else(|| "buffer RGBA inválido para PNG".to_string())?;
        img.save(path)
            .map_err(|e| format!("não consegui gravar {}: {e}", path.display()))
    }
}

fn lum(c: [u8; 4]) -> f32 {
    (0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32) / 255.0
}

fn blend(a: [u8; 4], b: [u8; 4], t: f32) -> [u8; 4] {
    let t = t.clamp(0.0, 1.0);
    let mut out = [0u8; 4];
    for k in 0..4 {
        out[k] = (a[k] as f32 * (1.0 - t) + b[k] as f32 * t)
            .round()
            .clamp(0.0, 255.0) as u8;
    }
    out
}

// ── homografia e retificação em perspectiva ─────────────────────────────────

/// Resolve um sistema linear denso `n×n` com pivoteamento parcial.
fn solve_linear(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for col in 0..n {
        let mut pivot = col;
        let mut best = a[col][col].abs();
        for (row, line) in a.iter().enumerate().skip(col + 1) {
            let v = line[col].abs();
            if v > best {
                best = v;
                pivot = row;
            }
        }
        if best < 1e-12 || !best.is_finite() {
            return None;
        }
        if pivot != col {
            a.swap(col, pivot);
            b.swap(col, pivot);
        }
        let diag = a[col][col];
        for row in (col + 1)..n {
            let f = a[row][col] / diag;
            if f == 0.0 {
                continue;
            }
            for k in col..n {
                a[row][k] -= f * a[col][k];
            }
            b[row] -= f * b[col];
        }
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let mut sum = b[i];
        for k in (i + 1)..n {
            sum -= a[i][k] * x[k];
        }
        x[i] = sum / a[i][i];
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}

/// Homografia que leva `dst` (4 pontos) em `src` (4 pontos), na ordem
/// correspondente: `x = (a u + b v + c) / (g u + h v + 1)`, idem `y`.
pub fn homography(dst: [[f64; 2]; 4], src: [[f64; 2]; 4]) -> Option<[f64; 8]> {
    let mut a = vec![vec![0.0; 8]; 8];
    let mut b = vec![0.0; 8];
    for i in 0..4 {
        let (u, v) = (dst[i][0], dst[i][1]);
        let (x, y) = (src[i][0], src[i][1]);
        let r = i * 2;
        a[r] = vec![u, v, 1.0, 0.0, 0.0, 0.0, -u * x, -v * x];
        b[r] = x;
        a[r + 1] = vec![0.0, 0.0, 0.0, u, v, 1.0, -u * y, -v * y];
        b[r + 1] = y;
    }
    solve_linear(a, b).map(|v| [v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]])
}

fn apply_h(h: &[f64; 8], u: f64, v: f64) -> (f64, f64) {
    let den = h[6] * u + h[7] * v + 1.0;
    (
        (h[0] * u + h[1] * v + h[2]) / den,
        (h[3] * u + h[4] * v + h[5]) / den,
    )
}

fn line_intersect(p1: [f64; 2], p2: [f64; 2], p3: [f64; 2], p4: [f64; 2]) -> Option<[f64; 2]> {
    let d1 = [p2[0] - p1[0], p2[1] - p1[1]];
    let d2 = [p4[0] - p3[0], p4[1] - p3[1]];
    let det = d1[0] * d2[1] - d1[1] * d2[0];
    if det.abs() < 1e-9 {
        return None;
    }
    let dx = p3[0] - p1[0];
    let dy = p3[1] - p1[1];
    let t = (dx * d2[1] - dy * d2[0]) / det;
    let p = [p1[0] + d1[0] * t, p1[1] + d1[1] * t];
    (p[0].is_finite() && p[1].is_finite()).then_some(p)
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// Estima a proporção largura/altura real do retângulo fotografado a partir
/// dos quatro cantos, assumindo ponto principal no centro da foto e pixels
/// quadrados. Cai para a razão dos lados quando a perspectiva é fraca demais
/// (vanishing points no infinito, foto fronto-paralela).
pub fn estimate_aspect(quad: [[f64; 2]; 4], img_w: f64, img_h: f64) -> f64 {
    let fallback = || {
        let top = dist(quad[0], quad[1]);
        let bottom = dist(quad[3], quad[2]);
        let left = dist(quad[0], quad[3]);
        let right = dist(quad[1], quad[2]);
        let w = (top + bottom) * 0.5;
        let h = (left + right) * 0.5;
        if h > 1e-6 && w.is_finite() && h.is_finite() {
            (w / h).clamp(0.05, 20.0)
        } else {
            1.0
        }
    };
    let cx = img_w * 0.5;
    let cy = img_h * 0.5;
    let v1 = line_intersect(quad[0], quad[1], quad[3], quad[2]);
    let v2 = line_intersect(quad[0], quad[3], quad[1], quad[2]);
    let (Some(v1), Some(v2)) = (v1, v2) else {
        return fallback();
    };
    let dot = (v1[0] - cx) * (v2[0] - cx) + (v1[1] - cy) * (v2[1] - cy);
    let f2 = -dot;
    if !f2.is_finite() || f2 <= 1e-6 {
        return fallback();
    }
    let f = f2.sqrt();
    if !f.is_finite() || f <= 1e-6 {
        return fallback();
    }
    let unit = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let Some(h) = homography(unit, quad) else {
        return fallback();
    };
    // K^-1 * h1 e K^-1 * h2, com K = [[f,0,cx],[0,f,cy],[0,0,1]].
    let r1 = [(h[0] - cx * h[6]) / f, (h[3] - cy * h[6]) / f, h[6]];
    let r2 = [(h[1] - cx * h[7]) / f, (h[4] - cy * h[7]) / f, h[7]];
    let n1 = (r1[0] * r1[0] + r1[1] * r1[1] + r1[2] * r1[2]).sqrt();
    let n2 = (r2[0] * r2[0] + r2[1] * r2[1] + r2[2] * r2[2]).sqrt();
    if n1 < 1e-9 || n2 < 1e-9 || !n1.is_finite() || !n2.is_finite() {
        return fallback();
    }
    let aspect = n1 / n2;
    if aspect.is_finite() && (0.05..=20.0).contains(&aspect) {
        aspect
    } else {
        fallback()
    }
}

/// Tamanho de saída proposto: o maior lado vale `max_side` e o outro segue a
/// proporção real (ou quadrado, quando `real_proportions` é falso).
pub fn proposed_size(
    photo_w: usize,
    photo_h: usize,
    quad: [[f64; 2]; 4],
    max_side: usize,
    real_proportions: bool,
) -> (usize, usize) {
    let max_side = max_side.clamp(16, 8192);
    if !real_proportions {
        return (max_side, max_side);
    }
    let aspect = estimate_aspect(quad, photo_w as f64, photo_h as f64);
    let (w, h) = if aspect >= 1.0 {
        (max_side as f64, max_side as f64 / aspect)
    } else {
        (max_side as f64 * aspect, max_side as f64)
    };
    (
        (w.round() as usize).max(16).min(max_side),
        (h.round() as usize).max(16).min(max_side),
    )
}

fn sample_bilinear(img: &Bitmap, x: f64, y: f64) -> [u8; 4] {
    // centros de pixel em i+0.5, j+0.5
    let sx = x - 0.5;
    let sy = y - 0.5;
    let x0 = sx.floor();
    let y0 = sy.floor();
    let fx = (sx - x0) as f32;
    let fy = (sy - y0) as f32;
    let ix0 = x0 as i64;
    let iy0 = y0 as i64;
    let ix1 = ix0 + 1;
    let iy1 = iy0 + 1;
    let get = |ix: i64, iy: i64| -> [f32; 4] {
        let cx = ix.clamp(0, img.w as i64 - 1) as usize;
        let cy = iy.clamp(0, img.h as i64 - 1) as usize;
        let c = img.get(cx, cy);
        [c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32]
    };
    let c00 = get(ix0, iy0);
    let c10 = get(ix1, iy0);
    let c01 = get(ix0, iy1);
    let c11 = get(ix1, iy1);
    let mut out = [0u8; 4];
    for k in 0..4 {
        let a = c00[k] * (1.0 - fx) + c10[k] * fx;
        let b = c01[k] * (1.0 - fx) + c11[k] * fx;
        out[k] = (a * (1.0 - fy) + b * fy).round().clamp(0.0, 255.0) as u8;
    }
    out
}

/// Retifica o quadrilátero `quad` (TL, TR, BR, BL em pixels da foto) num
/// retângulo `out_w × out_h`, com filtragem bilinear.
pub fn warp_quad(
    photo: &Bitmap,
    quad: [[f32; 2]; 4],
    out_w: usize,
    out_h: usize,
) -> Result<Bitmap, String> {
    if photo.w == 0 || photo.h == 0 {
        return Err("foto vazia".into());
    }
    if out_w == 0 || out_h == 0 {
        return Err("tamanho de saída inválido".into());
    }
    // Muito grande demais para o preview em memória.
    if out_w.saturating_mul(out_h) > 8192 * 8192 {
        return Err("textura grande demais (máximo 8192×8192)".into());
    }
    let dst = [
        [0.0, 0.0],
        [out_w as f64, 0.0],
        [out_w as f64, out_h as f64],
        [0.0, out_h as f64],
    ];
    let src = quad.map(|p| [p[0] as f64, p[1] as f64]);
    let h = homography(dst, src).ok_or_else(|| "os quatro cantos estão degenerados".to_string())?;
    let mut out = Bitmap::new(out_w, out_h, [0, 0, 0, 255]);
    for y in 0..out_h {
        for x in 0..out_w {
            let (sx, sy) = apply_h(&h, x as f64 + 0.5, y as f64 + 0.5);
            if !sx.is_finite() || !sy.is_finite() {
                continue;
            }
            let c = sample_bilinear(photo, sx, sy);
            out.set(x, y, c);
        }
    }
    Ok(out)
}

// ── costura (emenda repetível) ──────────────────────────────────────────────

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StitchInfo {
    pub out_w: usize,
    pub out_h: usize,
    pub overlap_x: usize,
    pub overlap_y: usize,
}

/// Escolhe a sobreposição que melhor casa o fim do padrão com o começo.
/// Devolve `(overlap, custo_médio)`.
fn best_overlap(img: &Bitmap, horizontal: bool) -> (usize, f32) {
    let (len, other) = if horizontal {
        (img.w, img.h)
    } else {
        (img.h, img.w)
    };
    if len < 12 || other == 0 {
        return (0, 0.0);
    }
    let min_ov = ((len as f32 * 0.06).ceil() as usize).max(2);
    let max_ov = ((len as f32 * 0.40).floor() as usize).min((len - 1) / 2);
    if min_ov > max_ov {
        return (0, 0.0);
    }
    let step_other = (other / 96).max(1);
    let mut best = (min_ov, f32::MAX);
    for ov in min_ov..=max_ov {
        let target = len - ov;
        let step_x = (ov / 64).max(1);
        let mut sum = 0.0f32;
        let mut n = 0usize;
        let mut x = 0usize;
        while x < ov {
            let mut y = 0usize;
            while y < other {
                let (a, b) = if horizontal {
                    (img.get(x, y), img.get(target + x, y))
                } else {
                    (img.get(y, x), img.get(y, target + x))
                };
                sum += (a[0] as f32 - b[0] as f32).abs()
                    + (a[1] as f32 - b[1] as f32).abs()
                    + (a[2] as f32 - b[2] as f32).abs();
                n += 3;
                y += step_other;
            }
            x += step_x;
        }
        let cost = if n > 0 { sum / n as f32 / 255.0 } else { 0.0 };
        // Penaliza sobreposições grandes quando o ganho é empate.
        let score = cost + 0.02 * (ov as f32 / len as f32);
        if score < best.1 {
            best = (ov, score);
        }
    }
    (best.0, best.1)
}

fn stitch_horizontal(src: &Bitmap, ov: usize) -> Bitmap {
    if ov == 0 || src.w <= ov {
        return src.clone();
    }
    let w = src.w - ov;
    let mut out = Bitmap::new(w, src.h, [0, 0, 0, 255]);
    for y in 0..src.h {
        for x in 0..w {
            if x < ov {
                // x=0 usa a faixa da direita (vizinha do fim na foto);
                // x=ov já é a faixa da esquerda, e a costura some.
                let t = x as f32 / ov as f32;
                let right = src.get(w + x, y);
                let left = src.get(x, y);
                out.set(x, y, blend(right, left, t));
            } else {
                out.set(x, y, src.get(x, y));
            }
        }
    }
    out
}

fn stitch_vertical(src: &Bitmap, ov: usize) -> Bitmap {
    if ov == 0 || src.h <= ov {
        return src.clone();
    }
    let h = src.h - ov;
    let mut out = Bitmap::new(src.w, h, [0, 0, 0, 255]);
    for y in 0..h {
        for x in 0..src.w {
            if y < ov {
                let t = y as f32 / ov as f32;
                let bottom = src.get(x, h + y);
                let top = src.get(x, y);
                out.set(x, y, blend(bottom, top, t));
            } else {
                out.set(x, y, src.get(x, y));
            }
        }
    }
    out
}

/// Torna a textura repetível: procura onde o padrão se repete nas duas
/// direções, sobrepõe as bordas e mistura a faixa de encontro. A saída fica
/// um pouco menor que a entrada (o que sobrou de sobreposição é removido).
pub fn stitch_seamless(img: &Bitmap) -> (Bitmap, StitchInfo) {
    if img.w == 0 || img.h == 0 {
        return (img.clone(), StitchInfo::default());
    }
    let (ov_x, _) = best_overlap(img, true);
    let mid = stitch_horizontal(img, ov_x);
    let (ov_y, _) = best_overlap(&mid, false);
    let out = stitch_vertical(&mid, ov_y);
    let info = StitchInfo {
        out_w: out.w,
        out_h: out.h,
        overlap_x: ov_x,
        overlap_y: ov_y,
    };
    (out, info)
}

// ── relevo a partir do brilho ───────────────────────────────────────────────

/// Mapas de relevo derivados da luminância da textura.
#[derive(Clone, Debug)]
pub struct ReliefMaps {
    pub height: Bitmap,
    pub normal: Bitmap,
    pub roughness: Bitmap,
    pub ao: Bitmap,
}

fn blur_wrap(src: &[f32], w: usize, h: usize, radius: usize) -> Vec<f32> {
    if radius == 0 || w == 0 || h == 0 {
        return src.to_vec();
    }
    let r = radius as isize;
    let mut tmp = vec![0.0f32; w * h];
    let win = (2 * radius + 1) as f32;
    for y in 0..h {
        for x in 0..w {
            let mut sum = 0.0;
            for dx in -r..=r {
                let xx = (x as isize + dx).rem_euclid(w as isize) as usize;
                sum += src[y * w + xx];
            }
            tmp[y * w + x] = sum / win;
        }
    }
    let mut out = vec![0.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut sum = 0.0;
            for dy in -r..=r {
                let yy = (y as isize + dy).rem_euclid(h as isize) as usize;
                sum += tmp[yy * w + x];
            }
            out[y * w + x] = sum / win;
        }
    }
    out
}

fn gray_bitmap(w: usize, h: usize, values: &[f32]) -> Bitmap {
    let mut out = Bitmap::new(w, h, [0, 0, 0, 255]);
    for y in 0..h {
        for x in 0..w {
            let v = (values[y * w + x].clamp(0.0, 1.0) * 255.0).round() as u8;
            out.set(x, y, [v, v, v, 255]);
        }
    }
    out
}

/// Gera normal (OpenGL, verde para cima), rugosidade, oclusão e altura a
/// partir do brilho: claro = alto, escuro = fundo. `strength` vai de 0 a 1.
pub fn relief_maps(img: &Bitmap, strength: f32) -> ReliefMaps {
    let w = img.w;
    let h = img.h;
    let strength = if strength.is_finite() {
        strength.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if w == 0 || h == 0 {
        let empty = Bitmap::new(0, 0, [0, 0, 0, 255]);
        return ReliefMaps {
            height: empty.clone(),
            normal: empty.clone(),
            roughness: empty.clone(),
            ao: empty,
        };
    }
    let mut raw = vec![0.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            raw[y * w + x] = lum(img.get(x, y));
        }
    }
    // Suaviza o ruído de 1 px para a normal não virar areia.
    let smooth = blur_wrap(&raw, w, h, 1);
    let avg = blur_wrap(&smooth, w, h, (w.min(h) / 24).clamp(2, 6));

    let mut height_vals = vec![0.0f32; w * h];
    let mut rough_vals = vec![0.0f32; w * h];
    let mut ao_vals = vec![0.0f32; w * h];
    let k = strength * 6.0;
    let wrap = |v: isize, len: usize| -> usize { v.rem_euclid(len as isize) as usize };

    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let hv = smooth[idx];
            height_vals[idx] = hv;
            let rough = (0.95 - 0.62 * hv).clamp(0.05, 1.0);
            rough_vals[idx] = rough;
            let cavity = (avg[idx] - hv).max(0.0);
            let occ = (cavity * (2.0 + 9.0 * strength)).clamp(0.0, 0.85);
            ao_vals[idx] = 1.0 - occ;
        }
    }

    let mut normal = Bitmap::new(w, h, [128, 128, 255, 255]);
    for y in 0..h {
        for x in 0..w {
            let xl = wrap(x as isize - 1, w);
            let xr = wrap(x as isize + 1, w);
            let yu = wrap(y as isize - 1, h);
            let yd = wrap(y as isize + 1, h);
            let hx = (smooth[y * w + xr] - smooth[y * w + xl]) * 0.5;
            let hy = (smooth[yd * w + x] - smooth[yu * w + x]) * 0.5;
            // y da imagem cresce para baixo; em OpenGL o verde aponta para cima.
            let nx = -k * hx;
            let ny = k * hy;
            let nz = 1.0;
            let len = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-9);
            let r = ((nx / len) * 0.5 + 0.5).clamp(0.0, 1.0);
            let g = ((ny / len) * 0.5 + 0.5).clamp(0.0, 1.0);
            let b = ((nz / len) * 0.5 + 0.5).clamp(0.0, 1.0);
            normal.set(
                x,
                y,
                [
                    (r * 255.0).round() as u8,
                    (g * 255.0).round() as u8,
                    (b * 255.0).round() as u8,
                    255,
                ],
            );
        }
    }

    ReliefMaps {
        height: gray_bitmap(w, h, &height_vals),
        normal,
        roughness: gray_bitmap(w, h, &rough_vals),
        ao: gray_bitmap(w, h, &ao_vals),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn color_img(w: usize, h: usize, f: impl Fn(usize, usize) -> [u8; 4]) -> Bitmap {
        let mut b = Bitmap::new(w, h, [0, 0, 0, 255]);
        for y in 0..h {
            for x in 0..w {
                b.set(x, y, f(x, y));
            }
        }
        b
    }

    #[test]
    fn homografia_leva_cantos_do_destino_aos_da_fonte() {
        let dst = [[0.0, 0.0], [100.0, 0.0], [100.0, 50.0], [0.0, 50.0]];
        let src = [[12.0, 8.0], [88.0, 4.0], [96.0, 52.0], [4.0, 60.0]];
        let h = homography(dst, src).expect("homografia");
        for i in 0..4 {
            let (x, y) = apply_h(&h, dst[i][0], dst[i][1]);
            assert!((x - src[i][0]).abs() < 1e-6, "{i}: x={x}");
            assert!((y - src[i][1]).abs() < 1e-6, "{i}: y={y}");
        }
    }

    #[test]
    fn warp_retifica_um_retangulo_alinhado_sem_distorcer() {
        let photo = color_img(64, 64, |x, y| [x as u8 * 4, y as u8 * 4, 7, 255]);
        let quad = [[16.0, 16.0], [48.0, 16.0], [48.0, 48.0], [16.0, 48.0]];
        let out = warp_quad(&photo, quad, 32, 32).unwrap();
        assert_eq!((out.w, out.h), (32, 32));
        assert_eq!(out.get(0, 0), [64, 64, 7, 255]);
        assert_eq!(out.get(31, 31), [188, 188, 7, 255]);
        assert_eq!(out.get(16, 16), [128, 128, 7, 255]);
    }

    #[test]
    fn warp_respeita_os_quatro_cantos_em_perspectiva() {
        // Blocos de cor nos quatro cantos; o quadrilátero em trapézio
        // deve trazer cada bloco para o canto correspondente da saída.
        let photo = color_img(64, 64, |x, y| {
            let left = x < 32;
            let top = y < 32;
            match (left, top) {
                (true, true) => [255, 0, 0, 255],
                (false, true) => [0, 255, 0, 255],
                (false, false) => [0, 0, 255, 255],
                (true, false) => [255, 255, 0, 255],
            }
        });
        // Trapézio: topo mais estreito que a base, dentro dos blocos.
        let quad = [[10.0, 10.0], [54.0, 10.0], [60.0, 58.0], [4.0, 58.0]];
        let out = warp_quad(&photo, quad, 64, 64).unwrap();
        assert_eq!(out.get(1, 1), [255, 0, 0, 255]);
        assert_eq!(out.get(62, 1), [0, 255, 0, 255]);
        assert_eq!(out.get(62, 62), [0, 0, 255, 255]);
        assert_eq!(out.get(1, 62), [255, 255, 0, 255]);
    }

    #[test]
    fn cantos_degenerados_dao_erro_claro() {
        let photo = Bitmap::new(16, 16, [10, 20, 30, 255]);
        let quad = [[0.0, 0.0]; 4];
        let err = warp_quad(&photo, quad, 16, 16).unwrap_err();
        assert!(err.contains("degenerados"), "{err}");
    }

    #[test]
    fn proporcao_real_de_um_retangulo_frontal_dois_para_um() {
        let quad = [[10.0, 10.0], [170.0, 10.0], [170.0, 90.0], [10.0, 90.0]];
        let aspect = estimate_aspect(quad, 320.0, 200.0);
        assert!((aspect - 2.0).abs() < 0.05, "aspect={aspect}");
        let (w, h) = proposed_size(320, 200, quad, 1024, true);
        assert_eq!(w, 1024);
        assert!((h as i64 - 512).abs() <= 2, "h={h}");
        assert_eq!(proposed_size(320, 200, quad, 512, false), (512, 512));
    }

    #[test]
    fn stitch_encontra_o_periodo_e_fecha_a_emenda() {
        // Padrão periódico de 32 px nos dois eixos, cortado com 1,5 período
        // (96 px): a costura deve achar a sobreposição de 32 e devolver 64.
        let period = 32usize;
        let wave = |v: usize| {
            let t = (v % period) as f32 / period as f32 * std::f32::consts::TAU;
            ((t.sin() * 0.5 + 0.5) * 220.0) as u8
        };
        let img = color_img(96, 96, |x, y| {
            let a = wave(x);
            let b = wave(y);
            [a, b, ((a as u16 + b as u16) / 2) as u8, 255]
        });
        let (out, info) = stitch_seamless(&img);
        assert_eq!(info.overlap_x, 32, "info={info:?}");
        assert_eq!(info.overlap_y, 32, "info={info:?}");
        assert_eq!((out.w, out.h), (64, 64));

        let seam_x = (0..out.h)
            .map(|y| {
                let a = out.get(out.w - 1, y);
                let b = out.get(0, y);
                (a[0] as i32 - b[0] as i32).abs() + (a[1] as i32 - b[1] as i32).abs()
            })
            .sum::<i32>();
        let seam_y = (0..out.w)
            .map(|x| {
                let a = out.get(x, out.h - 1);
                let b = out.get(x, 0);
                (a[0] as i32 - b[0] as i32).abs() + (a[1] as i32 - b[1] as i32).abs()
            })
            .sum::<i32>();
        // Vizinhança de um padrão suave: a emenda não pode ter degrau grande.
        let max_step = 64 * 24;
        assert!(seam_x < max_step, "degrau na emenda x: {seam_x}");
        assert!(seam_y < max_step, "degrau na emenda y: {seam_y}");
    }

    #[test]
    fn stitch_em_imagem_pequena_nao_quebra() {
        let img = color_img(6, 5, |x, y| [x as u8 * 20, y as u8 * 30, 0, 255]);
        let (out, info) = stitch_seamless(&img);
        assert!(out.w > 0 && out.h > 0);
        assert!(info.out_w == out.w && info.out_h == out.h);
    }

    #[test]
    fn relevo_de_imagem_lisa_e_neutro() {
        let flat = Bitmap::new(16, 16, [128, 128, 128, 255]);
        let maps = relief_maps(&flat, 0.7);
        // Normal flat aponta para +Z: (128, 128, 255).
        assert_eq!(maps.normal.get(8, 8), [128, 128, 255, 255]);
        assert_eq!(maps.height.get(3, 3), [128, 128, 128, 255]);
        // Sem cavidade: oclusão total.
        assert_eq!(maps.ao.get(8, 8), [255, 255, 255, 255]);
        // Rugosidade é a mesma em todo lugar.
        assert_eq!(maps.roughness.get(0, 0), maps.roughness.get(15, 15));
    }

    #[test]
    fn relevo_de_uma_esfera_clara_aponta_para_fora() {
        let img = color_img(64, 64, |x, y| {
            let dx = x as f32 - 31.5;
            let dy = y as f32 - 31.5;
            let r = (dx * dx + dy * dy).sqrt();
            let v = (1.0 - (r / 22.0).min(1.0)).clamp(0.0, 1.0);
            let c = (40.0 + v * 200.0) as u8;
            [c, c, c, 255]
        });
        let maps = relief_maps(&img, 0.8);
        // À direita do alto (x≈42): o brilho cai com x → normal aponta para +X (R>128).
        let right = maps.normal.get(43, 32);
        assert!(right[0] > 140, "normal à direita: {right:?}");
        // Abaixo do alto (y≈42): o brilho cai com y → normal aponta para baixo (G<128).
        let below = maps.normal.get(32, 43);
        assert!(below[1] < 116, "normal abaixo: {below:?}");
        // Altura acompanha o brilho: centro mais alto que a borda.
        assert!(maps.height.get(32, 32)[0] > maps.height.get(2, 2)[0]);

        // Uma fenda escura num campo claro vira cavidade: oclusão cai,
        // rugosidade sobe e altura afunda.
        let groove = color_img(48, 48, |x, _| {
            if (22..26).contains(&x) {
                [40, 40, 40, 255]
            } else {
                [215, 215, 215, 255]
            }
        });
        let g = relief_maps(&groove, 0.7);
        assert!(
            g.ao.get(23, 24)[0] < g.ao.get(6, 24)[0],
            "fenda: {} vs campo {}",
            g.ao.get(23, 24)[0],
            g.ao.get(6, 24)[0]
        );
        assert!(g.roughness.get(23, 24)[0] > g.roughness.get(6, 24)[0]);
        assert!(g.height.get(23, 24)[0] < g.height.get(6, 24)[0]);
    }

    #[test]
    fn bitmap_png_ida_e_volta() {
        let img = color_img(8, 6, |x, y| [x as u8 * 30, y as u8 * 40, 9, 200]);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub/tex.png");
        img.save_png(&path).unwrap();
        let loaded = Bitmap::load(&path).unwrap();
        assert_eq!(loaded, img);
    }
}
