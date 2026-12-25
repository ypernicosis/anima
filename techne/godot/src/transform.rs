//! Conversão entre o `Transform3D` do texto Godot e posição/quaternion/escala.
//!
//! O texto do Godot escreve a base em **linhas** (row-major): os nove primeiros
//! números são as linhas da matriz 3x3 e os três últimos são a origem:
//! `Transform3D(m00, m01, m02, m10, m11, m12, m20, m21, m22, ox, oy, oz)`.
//! A rotação do Anima é um quaternion `[x, y, z, w]`.

/// Quaternion identidade `[x, y, z, w]`.
pub const QUATERNION_IDENTIDADE: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// Matriz de rotação 3x3 (linhas) a partir de um quaternion `xyzw`.
pub fn matriz_de_quaternion(q: [f32; 4]) -> [[f32; 3]; 3] {
    let norma = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    let (x, y, z, w) = if norma > 1e-12 {
        (q[0] / norma, q[1] / norma, q[2] / norma, q[3] / norma)
    } else {
        (0.0, 0.0, 0.0, 1.0)
    };
    let (xx, yy, zz) = (x * x, y * y, z * z);
    let (xy, xz, yz) = (x * y, x * z, y * z);
    let (wx, wy, wz) = (w * x, w * y, w * z);
    [
        [1.0 - 2.0 * (yy + zz), 2.0 * (xy - wz), 2.0 * (xz + wy)],
        [2.0 * (xy + wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz - wx)],
        [2.0 * (xz - wy), 2.0 * (yz + wx), 1.0 - 2.0 * (xx + yy)],
    ]
}

/// Quaternion `xyzw` a partir de uma matriz de rotação 3x3 em linhas.
pub fn quaternion_de_matriz(m: [[f32; 3]; 3]) -> [f32; 4] {
    let traco = m[0][0] + m[1][1] + m[2][2];
    let (x, y, z, w) = if traco > 0.0 {
        let s = (traco + 1.0).sqrt() * 2.0;
        (
            (m[2][1] - m[1][2]) / s,
            (m[0][2] - m[2][0]) / s,
            (m[1][0] - m[0][1]) / s,
            0.25 * s,
        )
    } else if m[0][0] > m[1][1] && m[0][0] > m[2][2] {
        let s = (1.0 + m[0][0] - m[1][1] - m[2][2]).sqrt() * 2.0;
        (
            0.25 * s,
            (m[0][1] + m[1][0]) / s,
            (m[0][2] + m[2][0]) / s,
            (m[2][1] - m[1][2]) / s,
        )
    } else if m[1][1] > m[2][2] {
        let s = (1.0 + m[1][1] - m[0][0] - m[2][2]).sqrt() * 2.0;
        (
            (m[0][1] + m[1][0]) / s,
            0.25 * s,
            (m[1][2] + m[2][1]) / s,
            (m[0][2] - m[2][0]) / s,
        )
    } else {
        let s = (1.0 + m[2][2] - m[0][0] - m[1][1]).sqrt() * 2.0;
        (
            (m[0][2] + m[2][0]) / s,
            (m[1][2] + m[2][1]) / s,
            0.25 * s,
            (m[1][0] - m[0][1]) / s,
        )
    };
    let mut q = [x, y, z, w];
    let norma = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if norma > 1e-12 {
        for v in &mut q {
            *v /= norma;
        }
    } else {
        q = QUATERNION_IDENTIDADE;
    }
    // Sinal canônico: w >= 0 (ou o primeiro componente não nulo positivo).
    let primeiro_nao_nulo = q.iter().copied().find(|v| v.abs() > 1e-9).unwrap_or(0.0);
    let negativo = q[3] < -1e-9 || (q[3].abs() <= 1e-9 && primeiro_nao_nulo < 0.0);
    if negativo {
        for v in &mut q {
            *v = -*v;
        }
    }
    q
}

/// Compõe `Transform3D` em texto (12 números: base em linhas + origem).
pub fn compor_transform3d(translacao: [f32; 3], rotacao: [f32; 4], escala: [f32; 3]) -> [f32; 12] {
    let r = matriz_de_quaternion(rotacao);
    [
        r[0][0] * escala[0],
        r[0][1] * escala[1],
        r[0][2] * escala[2],
        r[1][0] * escala[0],
        r[1][1] * escala[1],
        r[1][2] * escala[2],
        r[2][0] * escala[0],
        r[2][1] * escala[1],
        r[2][2] * escala[2],
        translacao[0],
        translacao[1],
        translacao[2],
    ]
}

/// Separa o `Transform3D` em translação, quaternion `xyzw` e escala.
pub fn decompor_transform3d(t: [f32; 12]) -> ([f32; 3], [f32; 4], [f32; 3]) {
    // Colunas da base (o texto guarda linhas).
    let mut c0 = [t[0], t[3], t[6]];
    let c1 = [t[1], t[4], t[7]];
    let c2 = [t[2], t[5], t[8]];

    let mut sx = norma3(c0);
    let sy = norma3(c1);
    let sz = norma3(c2);

    // Determinante = c0 . (c1 x c2); se negativo, há espelhamento: guardamos
    // o sinal em scale.x (convenção do Godot).
    let produto = produto_vetorial(c1, c2);
    let det = c0[0] * produto[0] + c0[1] * produto[1] + c0[2] * produto[2];
    if det < 0.0 {
        sx = -sx;
        c0 = [-c0[0], -c0[1], -c0[2]];
    }

    let c0n = normalizar3(c0, sx);
    let c1n = normalizar3(c1, sy);
    let c2n = normalizar3(c2, sz);

    // Matriz de rotação em linhas: coluna j vira m[i][j].
    let m = [
        [c0n[0], c1n[0], c2n[0]],
        [c0n[1], c1n[1], c2n[1]],
        [c0n[2], c1n[2], c2n[2]],
    ];
    let q = quaternion_de_matriz(m);
    let translacao = [t[9], t[10], t[11]];
    (translacao, q, [sx, sy, sz])
}

fn norma3(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

fn normalizar3(v: [f32; 3], escala_associada: f32) -> [f32; 3] {
    let n = norma3(v);
    let divisor = if n.abs() > 1e-12 {
        n * escala_associada.signum()
    } else {
        1.0
    };
    [v[0] / divisor, v[1] / divisor, v[2] / divisor]
}

fn produto_vetorial(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn perto(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() <= eps
    }

    #[test]
    fn identidade() {
        let t = compor_transform3d([0.0, 0.0, 0.0], QUATERNION_IDENTIDADE, [1.0, 1.0, 1.0]);
        assert_eq!(
            t,
            [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]
        );
        let (tr, q, es) = decompor_transform3d(t);
        assert_eq!(tr, [0.0, 0.0, 0.0]);
        assert_eq!(q, QUATERNION_IDENTIDADE);
        assert_eq!(es, [1.0, 1.0, 1.0]);
    }

    #[test]
    fn confere_com_serializacao_do_godot() {
        // Quaternion(0, 0.25, 0, 0.9682458), origem (1,2,3), escala 1.
        let q = [0.0, 0.25, 0.0, 0.9682458f32];
        let t = compor_transform3d([1.0, 2.0, 3.0], q, [1.0, 1.0, 1.0]);
        let esperado = [
            0.875,
            0.0,
            0.48412296,
            0.0,
            1.0,
            0.0,
            -0.48412296,
            0.0,
            0.875,
            1.0,
            2.0,
            3.0,
        ];
        for (a, b) in t.iter().zip(esperado.iter()) {
            assert!(perto(*a, *b, 1e-5), "{a} != {b} em {t:?}");
        }
        let (tr, q2, es) = decompor_transform3d(esperado);
        assert_eq!(tr, [1.0, 2.0, 3.0]);
        assert!(perto(es[0], 1.0, 1e-5) && perto(es[1], 1.0, 1e-5) && perto(es[2], 1.0, 1e-5));
        let qn = [0.0, 0.25, 0.0, 0.9682458];
        for (a, b) in q2.iter().zip(qn.iter()) {
            assert!(perto(*a, *b, 1e-5), "{q2:?} != {qn:?}");
        }
    }

    #[test]
    fn exemplo_do_parser_do_godot() {
        // Transform3D(0, 0, 1, 0, 1, 0, -1, 0, 0, ...) => x=(0,0,-1), y=(0,1,0), z=(1,0,0)
        let (tr, q, es) =
            decompor_transform3d([0.0, 0.0, 1.0, 0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 1.0, 2.0, 3.0]);
        assert_eq!(tr, [1.0, 2.0, 3.0]);
        assert_eq!(es, [1.0, 1.0, 1.0]);
        let m = matriz_de_quaternion(q);
        // coluna x = (m[0][0], m[1][0], m[2][0]) = (0,0,-1)
        assert!(perto(m[0][0], 0.0, 1e-5));
        assert!(perto(m[1][0], 0.0, 1e-5));
        assert!(perto(m[2][0], -1.0, 1e-5));
        // coluna z = (1,0,0)
        assert!(perto(m[0][2], 1.0, 1e-5));
        assert!(perto(m[1][2], 0.0, 1e-5));
        assert!(perto(m[2][2], 0.0, 1e-5));
    }

    #[test]
    fn rotacao_escala_e_espelho_ida_e_volta() {
        let translacao = [4.0, -2.5, 7.0];
        let rotacao = [0.1, 0.2, 0.3, 0.92736185];
        let escala = [2.0, 3.0, 4.0];
        let t = compor_transform3d(translacao, rotacao, escala);
        let (tr2, q2, es2) = decompor_transform3d(t);
        for i in 0..3 {
            assert!(perto(tr2[i], translacao[i], 1e-5));
            assert!(perto(es2[i], escala[i], 1e-5));
        }
        let qn = {
            let n = (rotacao[0] * rotacao[0]
                + rotacao[1] * rotacao[1]
                + rotacao[2] * rotacao[2]
                + rotacao[3] * rotacao[3])
                .sqrt();
            [
                rotacao[0] / n,
                rotacao[1] / n,
                rotacao[2] / n,
                rotacao[3] / n,
            ]
        };
        for i in 0..4 {
            assert!(perto(q2[i], qn[i], 1e-5), "{q2:?} != {qn:?}");
        }

        let espelhado =
            compor_transform3d([0.0, 0.0, 0.0], QUATERNION_IDENTIDADE, [-2.0, 1.0, 1.0]);
        let (_, _, es3) = decompor_transform3d(espelhado);
        assert!(perto(es3[0], -2.0, 1e-5));
    }
}
