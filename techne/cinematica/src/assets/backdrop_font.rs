//! Letreiro extrudado de `backdrop.py` (`text()`).
//!
//! O script original converte curvas de texto do Blender (Arial Black no macOS, senão a fonte
//! embutida do Blender). Sem depender de Blender nem embutir contornos de fonte proprietária,
//! este módulo traz um grotesco pesado vetorial próprio (maiúsculas, `&`, `*`, `?`, espaço e
//! quebra de linha) com as MESMAS avanços/alturas métricas medidas no Arial Black (0.5149 de
//! altura de caixa alta por unidade de `size`, alinhamento central por avanço, entrelinha 1.0,
//! extrusão em ±extrude) — os bounds e a largura final (`width`) batem com os do script, e a
//! leitura tipográfica é de letreiro pesado. A substituição da fonte é a única diferença
//! geométrica assumida neste módulo (documentada no relatório).

use crate::mesh::{Builder, Mesh};

const H: f32 = 0.5149;
const T: f32 = 0.108;
const SPACE_ADV: f32 = 0.24;

fn advance(c: char) -> f32 {
    match c {
        'A' => 0.56,
        'B' => 0.56,
        'C' => 0.56,
        'D' => 0.56,
        'E' => 0.519,
        'F' => 0.48,
        'G' => 0.599,
        'H' => 0.599,
        'I' => 0.28,
        'J' => 0.48,
        'K' => 0.599,
        'L' => 0.48,
        'M' => 0.679,
        'N' => 0.599,
        'O' => 0.599,
        'P' => 0.519,
        'Q' => 0.599,
        'R' => 0.56,
        'S' => 0.519,
        'T' => 0.519,
        'U' => 0.599,
        'V' => 0.56,
        'W' => 0.719,
        'X' => 0.56,
        'Y' => 0.56,
        'Z' => 0.519,
        '&' => 0.64,
        '*' => 0.40,
        '?' => 0.439,
        ' ' => SPACE_ADV,
        _ => 0.5,
    }
}

fn bar(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<[f32; 2]> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

fn vbar(x: f32, y0: f32, y1: f32, t: f32) -> Vec<[f32; 2]> {
    bar(x, y0, x + t, y1)
}

fn hbar(x0: f32, x1: f32, y: f32, t: f32) -> Vec<[f32; 2]> {
    bar(x0, y, x1, y + t)
}

fn diag(x0: f32, y0: f32, x1: f32, y1: f32, t: f32) -> Vec<[f32; 2]> {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let l = (dx * dx + dy * dy).sqrt().max(1e-6);
    let nx = -dy / l * t * 0.5;
    let ny = dx / l * t * 0.5;
    vec![
        [x0 + nx, y0 + ny],
        [x1 + nx, y1 + ny],
        [x1 - nx, y1 - ny],
        [x0 - nx, y0 - ny],
    ]
}

fn ring(
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    t: f32,
    a0: f32,
    a1: f32,
    n: usize,
) -> Vec<Vec<[f32; 2]>> {
    let mut out = Vec::with_capacity(n);
    let irx = (rx - t).max(0.01);
    let iry = (ry - t).max(0.01);
    for i in 0..n {
        let u0 = a0.to_radians() + (a1 - a0).to_radians() * i as f32 / n as f32;
        let u1 = a0.to_radians() + (a1 - a0).to_radians() * (i + 1) as f32 / n as f32;
        let p = |u: f32, r_x: f32, r_y: f32| [cx + r_x * u.cos(), cy + r_y * u.sin()];
        out.push(vec![
            p(u0, rx, ry),
            p(u1, rx, ry),
            p(u1, irx, iry),
            p(u0, irx, iry),
        ]);
    }
    out
}

fn glyph(ch: char) -> (f32, Vec<Vec<[f32; 2]>>) {
    let a = advance(ch);
    let (x0, x1) = (0.035f32, a - 0.035);
    let w = x1 - x0;
    let cx = (x0 + x1) / 2.0;
    let cy = H / 2.0;
    let t = T;
    let mut p: Vec<Vec<[f32; 2]>> = Vec::new();
    match ch {
        ' ' => {}
        'A' => {
            p.push(diag(x0 + t * 0.45, 0.0, cx, H, t));
            p.push(diag(x1 - t * 0.45, 0.0, cx, H, t));
            p.push(hbar(x0 + w * 0.16, x1 - w * 0.16, H * 0.30, t * 0.9));
        }
        'B' => {
            p.push(vbar(x0, 0.0, H, t));
            p.push(hbar(x0, x1 - t * 0.1, H - t, w - t));
            p.push(hbar(x0, x1 - t * 0.15, cy - t * 0.45, w - t));
            p.push(hbar(x0, x1 - t * 0.1, 0.0, w - t));
            p.push(vbar(x1 - t * 1.05, cy, H - t, t * 0.88));
            p.push(vbar(x1 - t, 0.0, cy, t * 0.88));
        }
        'C' => {
            p.extend(ring(cx, cy, w / 2.0, H / 2.0, t, 48.0, 312.0, 12));
        }
        'D' => {
            p.push(vbar(x0, 0.0, H, t));
            p.push(hbar(x0, x1 - t * 0.7, H - t, w - t * 0.7));
            p.push(hbar(x0, x1 - t * 0.7, 0.0, w - t * 0.7));
            p.push(vbar(x1 - t, t * 0.35, H - t * 0.35, t * 0.95));
            p.push(diag(x1 - t * 2.2, H - t, x1 - t, H - t * 2.2, t * 0.9));
            p.push(diag(x1 - t * 2.2, 0.0, x1 - t, t * 1.2, t * 0.9));
        }
        'E' => {
            p.push(vbar(x0, 0.0, H, t));
            p.push(hbar(x0, x1, H - t, w));
            p.push(hbar(x0, x1 - w * 0.12, cy - t * 0.45, w - w * 0.12));
            p.push(hbar(x0, x1, 0.0, w));
        }
        'F' => {
            p.push(vbar(x0, 0.0, H, t));
            p.push(hbar(x0, x1, H - t, w));
            p.push(hbar(x0, x1 - w * 0.15, cy - t * 0.45, w - w * 0.15));
        }
        'G' => {
            p.extend(ring(cx, cy, w / 2.0, H / 2.0, t, 48.0, 312.0, 12));
            p.push(hbar(
                cx - t * 0.2,
                x1,
                cy - t * 0.55,
                cy + t * 0.55 - (cy - t * 0.55),
            ));
            p.push(vbar(x1 - t, cy - t * 0.6, cy + t * 1.8, t));
        }
        'H' => {
            p.push(vbar(x0, 0.0, H, t));
            p.push(vbar(x1 - t, 0.0, H, t));
            p.push(hbar(x0, x1, cy - t * 0.5, t));
        }
        'I' => {
            p.push(vbar(cx - t * 0.5, 0.0, H, t));
        }
        'J' => {
            p.push(vbar(x1 - t, 0.0, H, t));
            p.push(hbar(x0, x1, 0.0, t));
            p.push(vbar(x0, 0.0, H * 0.38, t * 0.9));
        }
        'K' => {
            p.push(vbar(x0, 0.0, H, t));
            p.push(diag(x0 + t * 0.8, cy, x1, H, t));
            p.push(diag(x0 + t * 0.8, cy, x1, 0.0, t));
        }
        'L' => {
            p.push(vbar(x0, 0.0, H, t));
            p.push(hbar(x0, x1, 0.0, t));
        }
        'M' => {
            p.push(vbar(x0, 0.0, H, t * 0.9));
            p.push(vbar(x1 - t * 0.9, 0.0, H, t * 0.9));
            p.push(diag(x0 + t * 0.4, H, cx, 0.16, t * 0.9));
            p.push(diag(x1 - t * 0.4, H, cx, 0.16, t * 0.9));
        }
        'N' => {
            p.push(vbar(x0, 0.0, H, t));
            p.push(vbar(x1 - t, 0.0, H, t));
            p.push(diag(x0 + t * 0.4, H, x1 - t * 0.4, 0.0, t * 0.9));
        }
        'O' => {
            p.extend(ring(cx, cy, w / 2.0, H / 2.0, t, 0.0, 360.0, 16));
        }
        'P' => {
            p.push(vbar(x0, 0.0, H, t));
            p.push(hbar(x0, x1, H - t, w));
            p.push(hbar(x0, x1, cy + t * 0.1, w));
            p.push(vbar(x1 - t, cy, H - t, t));
        }
        'Q' => {
            p.extend(ring(cx, cy, w / 2.0, H / 2.0, t, 0.0, 360.0, 16));
            p.push(diag(
                cx + w * 0.08,
                cy + H * 0.15,
                x1 + 0.035,
                -0.02,
                t * 0.95,
            ));
        }
        'R' => {
            p.push(vbar(x0, 0.0, H, t));
            p.push(hbar(x0, x1, H - t, w));
            p.push(hbar(x0, x1, cy + t * 0.05, w));
            p.push(vbar(x1 - t, cy, H - t, t));
            p.push(diag(cx - w * 0.05, cy + t * 0.25, x1, 0.0, t));
        }
        'S' => {
            p.push(hbar(x0, x1, H - t, w));
            p.push(hbar(x0, x1, cy - t * 0.5, w));
            p.push(hbar(x0, x1, 0.0, w));
            p.push(vbar(x0, cy, H - t, t));
            p.push(vbar(x1 - t, 0.0, cy, t));
        }
        'T' => {
            p.push(hbar(x0, x1, H - t, w));
            p.push(vbar(cx - t * 0.5, 0.0, H - t, t));
        }
        'U' => {
            p.push(vbar(x0, t * 0.7, H, t));
            p.push(vbar(x1 - t, t * 0.7, H, t));
            p.push(hbar(x0, x1, 0.0, t));
            p.push(hbar(x0 + w * 0.15, x1 - w * 0.15, 0.0, w * 0.7));
        }
        'V' => {
            p.push(diag(x0 + t * 0.42, H, cx, 0.0, t));
            p.push(diag(x1 - t * 0.42, H, cx, 0.0, t));
        }
        'W' => {
            p.push(diag(x0 + t * 0.35, H, x0 + w * 0.22, 0.0, t * 0.85));
            p.push(diag(x0 + w * 0.22, 0.0, cx, H * 0.75, t * 0.85));
            p.push(diag(cx, H * 0.75, x1 - w * 0.22, 0.0, t * 0.85));
            p.push(diag(x1 - w * 0.22, 0.0, x1 - t * 0.35, H, t * 0.85));
        }
        'X' => {
            p.push(diag(x0, H, x1, 0.0, t));
            p.push(diag(x1, H, x0, 0.0, t));
        }
        'Y' => {
            p.push(diag(x0, H, cx, cy * 0.95, t));
            p.push(diag(x1, H, cx, cy * 0.95, t));
            p.push(vbar(cx - t * 0.5, 0.0, cy, t));
        }
        'Z' => {
            p.push(hbar(x0, x1, H - t, w));
            p.push(hbar(x0, x1, 0.0, w));
            p.push(diag(x1 - t * 0.3, H - t * 0.4, x0 + t * 0.3, t * 0.4, t));
        }
        '&' => {
            // laço superior, laço inferior e perna diagonal
            p.extend(ring(
                cx - w * 0.08,
                H * 0.70,
                w * 0.26,
                H * 0.25,
                t * 0.78,
                0.0,
                360.0,
                10,
            ));
            p.extend(ring(
                cx - w * 0.02,
                H * 0.31,
                w * 0.30,
                H * 0.26,
                t * 0.78,
                20.0,
                300.0,
                10,
            ));
            p.push(diag(x1 - t * 0.6, H * 0.45, x0 + t * 0.5, 0.0, t * 0.72));
            p.push(diag(x0 + w * 0.3, H * 0.38, x1, H * 0.66, t * 0.72));
        }
        '*' => {
            for k in 0..3 {
                let ang = (k as f32 * 60.0 + 90.0).to_radians();
                let dx = ang.cos() * 0.15;
                let dy = ang.sin() * 0.15;
                p.push(diag(
                    cx - dx,
                    H * 0.74 - dy,
                    cx + dx,
                    H * 0.74 + dy,
                    t * 0.55,
                ));
            }
        }
        '?' => {
            p.push(hbar(x0 + w * 0.12, x1 - w * 0.12, H - t, w * 0.76));
            p.push(vbar(x1 - t * 1.05, cy, H - t, t));
            p.push(hbar(cx - t * 0.55, cx + t * 0.55, cy - t * 0.1, t * 1.1));
            p.push(vbar(cx - t * 0.5, t * 1.4, cy, t));
            p.push(bar(cx - t * 0.55, 0.0, cx + t * 0.55, t * 0.85));
        }
        _ => {
            // qualquer caractere fora do conjunto: caixa sólida
            p.push(bar(x0, 0.0, x1, H));
        }
    }
    (a, p)
}

fn line_advance(line: &str) -> f32 {
    line.chars().map(advance).sum()
}

/// Gera a malha de texto local (plano XY, frente +Z; depois `R(90,'x')` leva para XZ),
/// centralizada em X e com alinhamento central vertical do Blender (`align_y='CENTER'`).
/// Devolve `(mesh, min_x, max_x)` para o cálculo do `sx = width / (max_x - min_x)` do script.
pub fn text_mesh(s: &str, size: f32, mat: &str, extrude: f32) -> (Mesh, f32, f32) {
    let mut b = Builder::new("bd_txt");
    let lines: Vec<&str> = s.split('\n').collect();
    let n = lines.len();
    for (k, line) in lines.iter().enumerate() {
        let lw = line_advance(line);
        let mut pen = -lw / 2.0;
        // alinhamento vertical central do Blender: shift -0.2845 + (n-1)/2 - k
        let yshift = ((n as f32 - 1.0) / 2.0 - k as f32 - 0.2845) * size;
        for ch in line.chars() {
            let (adv, polys) = glyph(ch);
            if ch != ' ' {
                for poly in polys {
                    let scaled: Vec<[f32; 2]> = poly
                        .iter()
                        .map(|&[x, y]| [(pen + x) * size, y * size + yshift])
                        .collect();
                    if extrude > 0.0 {
                        b.prism(
                            &scaled,
                            -extrude,
                            extrude,
                            mat,
                            true,
                            true,
                            true,
                            None,
                            Some(0.0),
                        );
                    } else {
                        b.prism(&scaled, 0.0, 0.0, mat, true, false, false, None, Some(0.0));
                    }
                }
            }
            pen += adv;
        }
    }
    let mesh = b.mesh(&format!(
        "bd_txt_{}",
        &s.chars().take(12).collect::<String>()
    ));
    let mut minx = f32::MAX;
    let mut maxx = f32::MIN;
    for v in &mesh.verts {
        minx = minx.min(v[0]);
        maxx = maxx.max(v[0]);
    }
    if mesh.verts.is_empty() {
        minx = 0.0;
        maxx = 0.0;
    }
    (mesh, minx, maxx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texto_gera_malha_com_bounds_de_letreiro() {
        let (m, lo, hi) = text_mesh("FITNESS", 1.0, "bd_sign_white", 0.03);
        assert!(!m.faces.is_empty());
        assert_eq!(m.slots, vec!["bd_sign_white".to_string()]);
        let (blo, bhi) = m.bounds();
        assert!((bhi[2] - blo[2] - 0.06).abs() < 1e-4, "extrusão ±0.03");
        assert!(
            (hi - lo - 3.356).abs() < 0.05,
            "largura de FITNESS ~3.356 em: {}",
            hi - lo
        );
        assert!(blo[1] < -0.25 && bhi[1] > 0.2);
        // sem extrusão: plano em z=0
        let (m0, _, _) = text_mesh("STORAGE", 2.6, "bd_ghost", 0.0);
        let (lo0, hi0) = m0.bounds();
        assert!((hi0[2] - lo0[2]).abs() < 1e-6);
        // multilinha
        let (ml, _, _) = text_mesh("WALK\nTHE\nCITY", 1.0, "m", 0.0);
        let (a, c) = ml.bounds();
        assert!(c[1] - a[1] > 2.3, "três linhas: {}", c[1] - a[1]);
    }
}
