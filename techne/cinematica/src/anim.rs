//! Animação de câmera da ferramenta de cidade/cenários: leitura fiel de `camera.json` do kit, amostragem da câmera
//! por quadro e timeline. OWNER: artista ESTÚDIO.
//!
//! Port nativo (CPU, sem Blender/Python) de `source/matchmove/camera.json` e de
//! `source/lib/shot.py` (`ref_frame` e `setup_camera`). Convenções:
//!
//! - Mundo Z-up: `+Z` para cima, `+X` direita e `+Y` longe — a mesma convenção de eixos do
//!   Blender. A câmera do Blender olha `-Z` local, com `+Y` local para cima e `+X` local para a
//!   direita; a rotação é Euler `XYZ` em graus, isto é `R = Rz @ Ry @ Rx`. O vetor `frente` é
//!   `R * (0, 0, -1)` e o alvo é `look = loc + frente * 100 m` ([`LOOK_DISTANCE`]).
//!   Em particular, Euler `[90°, 0, 0]` deixa a câmera de pé olhando na horizontal para `+Y`
//!   (com o `+Y` local apontando para `+Z` global), enquanto `[0, 0, 0]` olha para `-Z`.
//! - Os estados de `camera.json` têm o formato `{t, loc, euler_deg}`; o ajuste é um polinômio de
//!   grau 2 por componente, por mínimos quadrados em `t` (equivalentes às equações normais 3x3 de
//!   `numpy.polyfit(t, valores, 2)`), resolvido em `f64` com pivoteamento parcial. São necessários
//!   pelo menos 3 estados com `t` que permitam posto 3.
//! - A amostragem reproduz `setup_camera`: para o quadro `f` (1..=frames),
//!   `u = (f - 1) / (frames - 1)` (com denominador mínimo 1 quando `frames <= 1`),
//!   `t_ref = 1 + 6 * u`, posição/rotação dadas pelos polinômios em `t_ref` e, em seguida, o
//!   "helicopter float" do script multiplicado pelo parâmetro `float` do shot (1,0 no script;
//!   0 desliga o balanço). O deslocamento só afeta `loc[0]`, `loc[2]` e os três ângulos — a
//!   componente `loc[1]` permanece inalterada.
//! - `ref_frame(t_ref, frames) = 1 + (t_ref - 1) / 6 * (frames - 1)` mapeia o tempo de referência
//!   em segundos (1..=7 s) para o quadro correspondente (`t_ref = 4,0` → quadro 120,5 com 240
//!   quadros, o still `ungraded.png` do kit).

use crate::project::CameraKey;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// FPS padrão do kit (`source/lib/shot.py`: `FPS = 24`).
pub const DEFAULT_FPS: f32 = 24.0;

/// Distância em metros usada para transformar a direção da câmera em um ponto de alvo `look`
/// (`look = loc + frente * LOOK_DISTANCE`). Qualquer distância positiva ao longo da frente serve
/// para [`crate::Project::camera_at`]; 100 m mantém os alvos em uma escala confortável.
pub const LOOK_DISTANCE: f32 = 100.0;

/// Um estado de `camera.json`: tempo `t` em segundos, posição da câmera em metros (Z-up) e
/// rotação Euler `XYZ` em graus (ordem do Blender: `R = Rz @ Ry @ Rx`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraState {
    pub t: f32,
    pub loc: [f32; 3],
    pub euler_deg: [f32; 3],
}

/// Conteúdo de `matchmove/camera.json`: a lente (mm, sensor de 36 mm) e os estados resolvidos do
/// matchmove. Os campos são `f32` como o restante do documento de shot do crate.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraJson {
    pub lens: f32,
    pub states: Vec<CameraState>,
}

impl CameraJson {
    /// Lê e valida `camera.json` a partir do texto JSON.
    ///
    /// Devolve erros claros para JSON vazio, JSON inválido/campos ausentes, `lens <= 0` ou não
    /// finita, menos de 3 estados, valores não finitos em `t`/`loc`/`euler_deg` e estados cujos
    /// `t` não permitem um ajuste quadrático único (por exemplo, todos iguais).
    pub fn from_str(text: &str) -> Result<Self, String> {
        if text.trim().is_empty() {
            return Err(
                "camera.json vazio: esperava um objeto JSON com `lens` e `states`".to_string(),
            );
        }
        let cam: CameraJson =
            serde_json::from_str(text).map_err(|e| format!("camera.json inválido: {e}"))?;
        cam.validate()?;
        Ok(cam)
    }

    /// Lê e valida `camera.json` de um arquivo no disco. A mensagem de erro inclui o caminho.
    pub fn from_path<P: AsRef<Path>>(path: P) -> Result<Self, String> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("não consegui ler {}: {e}", path.display()))?;
        Self::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Valida os limites e a possibilidade de ajuste quadrático dos estados.
    pub fn validate(&self) -> Result<(), String> {
        if !self.lens.is_finite() {
            return Err(format!("lens não finito ({})", self.lens));
        }
        if self.lens <= 0.0 {
            return Err(format!(
                "lens deve ser maior que zero (recebido {})",
                self.lens
            ));
        }
        if self.states.len() < 3 {
            return Err(format!(
                "camera.json precisa de pelo menos 3 estados para o polyfit de grau 2 (recebidos {})",
                self.states.len()
            ));
        }
        for (i, s) in self.states.iter().enumerate() {
            if !s.t.is_finite() {
                return Err(format!("estado {i}: t não finito ({})", s.t));
            }
            for (axis, value) in s.loc.iter().enumerate() {
                if !value.is_finite() {
                    return Err(format!("estado {i}: loc[{axis}] não finito ({value})"));
                }
            }
            for (axis, value) in s.euler_deg.iter().enumerate() {
                if !value.is_finite() {
                    return Err(format!(
                        "estado {i}: euler_deg[{axis}] não finito ({value})"
                    ));
                }
            }
        }
        // A geometria dos t é a mesma para qualquer componente; y = 0 testa se a matriz normal é
        // invertível sem depender dos valores medidos.
        let t: Vec<f64> = self.states.iter().map(|s| s.t as f64).collect();
        let zeros = vec![0.0; t.len()];
        if let Err(e) = polyfit_quadratic(&t, &zeros) {
            return Err(format!("estados com t degenerados: {e}"));
        }
        Ok(())
    }

    /// Focal length em milímetros (sensor de 36 mm), como `CAM["lens"]` do kit.
    pub fn lens(&self) -> f32 {
        self.lens
    }

    /// Gera uma [`CameraKey`] por quadro, para os quadros `1..=frames` (na ordem), pronta para
    /// tocar com [`crate::Project::camera_at`].
    ///
    /// Cada chave tem `at = (f - 1) / max(frames - 1, 1)` (0 no primeiro quadro, 1 no último) e a
    /// pose de [`CameraJson::pose_at`] com `f`, `frames`, `fps` e `float`. `frames == 0` devolve
    /// um vetor vazio; `frames == 1` devolve uma única chave em `at = 0`. `float` é o parâmetro
    /// do shot (1,0 reproduz `setup_camera`; 0 desliga o balanço).
    pub fn keys(&self, frames: u32, fps: f32, float: f32) -> Vec<CameraKey> {
        if frames == 0 {
            return Vec::new();
        }
        let fits = Fits::new(self);
        let denom = frames.saturating_sub(1).max(1) as f32;
        let mut out = Vec::with_capacity(frames as usize);
        for f in 1..=frames {
            let frame = f as f32;
            let at = (frame - 1.0) / denom;
            let (loc, look) = match &fits {
                Ok(fit) => fit.pose(f64::from(frame), frames, fps, float),
                Err(_) => self.fallback_pose(),
            };
            out.push(CameraKey { at, loc, look });
        }
        out
    }

    /// Amostra a pose no número de quadro `frame` e devolve `(loc, look)` no mundo Z-up.
    ///
    /// Segue `setup_camera` sem limitar o quadro: `u = (frame - 1) / max(frames - 1, 1)` e
    /// `t_ref = 1 + 6 * u`; portanto `frame` pode ser fracionário (por exemplo 120,5) e até
    /// extrapolar (`frame = 0` ou `frames + 1`), como o script do kit faz ao gerar `0..=frames+1`.
    /// O "helicopter float" entra multiplicado por `float`; `loc[1]` não é alterado por ele.
    /// `fps <= 0` ou não finito cai em [`DEFAULT_FPS`]; `float` não finito cai em 0.
    ///
    /// Se a struct tiver sido construída diretamente (sem [`CameraJson::from_str`]/
    /// [`CameraJson::validate`]) com dados que não permitem o ajuste, devolve a pose do primeiro
    /// estado (ou uma câmera neutra, se não houver estados), sempre finita.
    pub fn pose_at(&self, frame: f32, frames: u32, fps: f32, float: f32) -> ([f32; 3], [f32; 3]) {
        match Fits::new(self) {
            Ok(fit) => fit.pose(f64::from(frame), frames, fps, float),
            Err(_) => self.fallback_pose(),
        }
    }

    fn fallback_pose(&self) -> ([f32; 3], [f32; 3]) {
        match self.states.first() {
            Some(s) => pose_from_loc_euler(s.loc, s.euler_deg),
            None => pose_from_loc_euler([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
        }
    }
}

/// Timeline do shot: quadros numerados `1..=frames` (a mesma convenção de
/// [`crate::Project::camera_at`]) e taxa `fps`.
///
/// O parâmetro normalizado `u ∈ [0, 1]` mapeia linearmente para `frame = 1 + u * (frames - 1)`;
/// um quadro `f` volta para `u = (f - 1) / (frames - 1)`. Com `frames <= 1`, `frame_at` devolve 1
/// e `u_at` devolve 0, sem divisão por zero.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timeline {
    pub frames: u32,
    pub fps: f32,
}

impl Default for Timeline {
    fn default() -> Self {
        Timeline {
            frames: 240,
            fps: DEFAULT_FPS,
        }
    }
}

impl Timeline {
    /// Cria uma timeline com `frames` quadros e `fps` quadros por segundo.
    pub fn new(frames: u32, fps: f32) -> Self {
        Timeline { frames, fps }
    }

    /// Limita `u` ao intervalo `0..=1` (segue [`f32::clamp`], então `NaN` continua `NaN`).
    pub fn clamp(&self, u: f32) -> f32 {
        u.clamp(0.0, 1.0)
    }

    /// Converte o parâmetro normalizado `u` (limitado a `0..=1`) no número do quadro em
    /// `1..=frames`: `1 + u * (frames - 1)`. Com `frames <= 1` devolve sempre 1.
    pub fn frame_at(&self, u: f32) -> f32 {
        let u = self.clamp(u);
        1.0 + u * self.frames.saturating_sub(1) as f32
    }

    /// Converte o número do quadro no parâmetro normalizado `u` em `0..=1`:
    /// `(frame - 1) / (frames - 1)`, limitado. Com `frames <= 1` devolve 0.
    pub fn u_at(&self, frame: f32) -> f32 {
        let n = self.frames.saturating_sub(1) as f32;
        if n <= 0.0 {
            0.0
        } else {
            self.clamp((frame - 1.0) / n)
        }
    }
}

/// Quadro (`1..=frames`) que mostra a mesma pose da câmera que o tempo de referência `t_ref`
/// (em segundos, `1..=7`) do kit: `1 + (t_ref - 1) / 6 * (frames - 1)`.
///
/// É o inverso de `t_ref = 1 + 6 * u` usado por [`CameraJson::pose_at`]: com 240 quadros,
/// `ref_frame(1.0, 240) = 1`, `ref_frame(4.0, 240) = 120.5` e `ref_frame(7.0, 240) = 240`.
/// Com `frames <= 1` (ou 0) devolve 1, sem divisão por zero.
pub fn ref_frame(t_ref: f32, frames: u32) -> f32 {
    let n = frames.saturating_sub(1) as f64;
    (1.0 + (t_ref as f64 - 1.0) / 6.0 * n) as f32
}

/// Ajusta `y(t) = a t² + b t + c` por mínimos quadrados (grau 2, como `numpy.polyfit(t, y, 2)`) e
/// devolve os coeficientes `[a, b, c]` em ordem decrescente de grau, para usar com [`polyval2`].
///
/// Monta e resolve as equações normais 3x3 em `f64` com eliminação de Gauss e pivoteamento
/// parcial. Precisa de pelo menos 3 pontos com `t` distintos o bastante para a matriz normal ser
/// invertível; caso contrário devolve um erro descritivo.
pub fn polyfit_quadratic(t: &[f64], y: &[f64]) -> Result<[f64; 3], String> {
    let n = t.len();
    if n < 3 {
        return Err(format!(
            "polyfit de grau 2 precisa de pelo menos 3 pontos (recebidos {n})"
        ));
    }
    if y.len() != n {
        return Err(format!("polyfit: t tem {n} pontos e y tem {}", y.len()));
    }
    let (mut s0, mut s1, mut s2, mut s3, mut s4) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let (mut r0, mut r1, mut r2) = (0.0f64, 0.0f64, 0.0f64);
    for (i, (&ti, &yi)) in t.iter().zip(y).enumerate() {
        if !ti.is_finite() || !yi.is_finite() {
            return Err(format!("polyfit: ponto {i} não finito"));
        }
        let t2 = ti * ti;
        let t3 = t2 * ti;
        let t4 = t2 * t2;
        s0 += 1.0;
        s1 += ti;
        s2 += t2;
        s3 += t3;
        s4 += t4;
        r0 += t2 * yi;
        r1 += ti * yi;
        r2 += yi;
    }
    // Equações normais para y = a t² + b t + c:
    // [Σt⁴ Σt³ Σt²] [a]   [Σ t² y]
    // [Σt³ Σt² Σt¹] [b] = [Σ t  y]
    // [Σt² Σt¹ Σt⁰] [c]   [Σ    y]
    let mat = [[s4, s3, s2], [s3, s2, s1], [s2, s1, s0]];
    solve_3x3(mat, [r0, r1, r2])
}

/// Avalia `a t² + b t + c` com os coeficientes `[a, b, c]` de [`polyfit_quadratic`] (ordem
/// decrescente, como `numpy.polyval`).
pub fn polyval2(coef: &[f64; 3], x: f64) -> f64 {
    (coef[0] * x + coef[1]) * x + coef[2]
}

fn solve_3x3(mut mat: [[f64; 3]; 3], mut rhs: [f64; 3]) -> Result<[f64; 3], String> {
    let mut scale = 0.0f64;
    for row in &mat {
        for &value in row {
            scale = scale.max(value.abs());
        }
    }
    if !scale.is_finite() || scale <= 0.0 {
        return Err("matriz normal singular ou não finita".to_string());
    }
    for col in 0..3 {
        let mut pivot = col;
        for row in (col + 1)..3 {
            if mat[row][col].abs() > mat[pivot][col].abs() {
                pivot = row;
            }
        }
        if mat[pivot][col].abs() <= 1e-14 * scale {
            return Err(
                "matriz normal singular (pontos t coincidentes ou degenerados)".to_string(),
            );
        }
        if pivot != col {
            mat.swap(pivot, col);
            rhs.swap(pivot, col);
        }
        let diag = mat[col][col];
        for row in (col + 1)..3 {
            let factor = mat[row][col] / diag;
            if factor != 0.0 {
                for k in col..3 {
                    mat[row][k] -= factor * mat[col][k];
                }
                rhs[row] -= factor * rhs[col];
            }
        }
    }
    let mut x = [0.0f64; 3];
    for row in (0..3).rev() {
        let mut sum = rhs[row];
        for k in (row + 1)..3 {
            sum -= mat[row][k] * x[k];
        }
        x[row] = sum / mat[row][row];
    }
    if x.iter().all(|v| v.is_finite()) {
        Ok(x)
    } else {
        Err("solução do polyfit não finita".to_string())
    }
}

/// Vetor unitário para onde a câmera aponta, a partir da rotação Euler `XYZ` em graus do Blender
/// (`R = Rz @ Ry @ Rx`, frente = `R * (0, 0, -1)`), no mundo Z-up do crate.
///
/// Por exemplo: `[90, 0, 0]` → `+Y` (de pé, horizontal); `[0, 0, 0]` → `-Z` (para baixo);
/// `[90, 0, 90]` → `-X`; `[90, 0, -90]` → `+X`.
pub fn forward_from_euler_deg(euler_deg: [f32; 3]) -> [f32; 3] {
    let f = forward_f64([
        f64::from(euler_deg[0]),
        f64::from(euler_deg[1]),
        f64::from(euler_deg[2]),
    ]);
    [f[0] as f32, f[1] as f32, f[2] as f32]
}

/// Converte posição + Euler `XYZ` (graus, convenção do Blender) em `(loc, look)`, com
/// `look = loc + frente * `[`LOOK_DISTANCE`]. O `loc` devolvido é o mesmo recebido.
pub fn pose_from_loc_euler(loc: [f32; 3], euler_deg: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    pose_from_loc_euler_f64(
        [f64::from(loc[0]), f64::from(loc[1]), f64::from(loc[2])],
        [
            f64::from(euler_deg[0]),
            f64::from(euler_deg[1]),
            f64::from(euler_deg[2]),
        ],
    )
}

fn forward_f64(euler_deg: [f64; 3]) -> [f64; 3] {
    let (sx, cx) = euler_deg[0].to_radians().sin_cos();
    let (sy, cy) = euler_deg[1].to_radians().sin_cos();
    let (sz, cz) = euler_deg[2].to_radians().sin_cos();
    // R = Rz @ Ry @ Rx aplicada a (0, 0, -1) (o -Z local da câmera do Blender).
    let fx = -(cz * sy * cx + sz * sx);
    let fy = -sz * sy * cx + cz * sx;
    let fz = -cy * cx;
    let len = (fx * fx + fy * fy + fz * fz).sqrt();
    if len > 1e-12 {
        [fx / len, fy / len, fz / len]
    } else {
        [0.0, 0.0, -1.0]
    }
}

fn pose_from_loc_euler_f64(loc: [f64; 3], euler_deg: [f64; 3]) -> ([f32; 3], [f32; 3]) {
    let fwd = forward_f64(euler_deg);
    let d = f64::from(LOOK_DISTANCE);
    let look = [
        loc[0] + fwd[0] * d,
        loc[1] + fwd[1] * d,
        loc[2] + fwd[2] * d,
    ];
    (
        [loc[0] as f32, loc[1] as f32, loc[2] as f32],
        [look[0] as f32, look[1] as f32, look[2] as f32],
    )
}

/// Polinômios de grau 2 já ajustados para os eixos de `loc` e `euler_deg`.
struct Fits {
    loc: [[f64; 3]; 3],
    euler: [[f64; 3]; 3],
}

impl Fits {
    fn new(cam: &CameraJson) -> Result<Self, String> {
        let n = cam.states.len();
        if n < 3 {
            return Err(format!(
                "camera.json precisa de pelo menos 3 estados (recebidos {n})"
            ));
        }
        let t: Vec<f64> = cam.states.iter().map(|s| f64::from(s.t)).collect();
        let mut loc = [[0.0f64; 3]; 3];
        let mut euler = [[0.0f64; 3]; 3];
        for axis in 0..3 {
            let y_loc: Vec<f64> = cam.states.iter().map(|s| f64::from(s.loc[axis])).collect();
            let y_euler: Vec<f64> = cam
                .states
                .iter()
                .map(|s| f64::from(s.euler_deg[axis]))
                .collect();
            loc[axis] = polyfit_quadratic(&t, &y_loc)?;
            euler[axis] = polyfit_quadratic(&t, &y_euler)?;
        }
        Ok(Fits { loc, euler })
    }

    fn pose(&self, frame: f64, frames: u32, fps: f32, float: f32) -> ([f32; 3], [f32; 3]) {
        let denom = frames.saturating_sub(1).max(1) as f64;
        let u = (frame - 1.0) / denom;
        let t_ref = 1.0 + 6.0 * u;
        let mut loc = [0.0f64; 3];
        let mut rot = [0.0f64; 3];
        for axis in 0..3 {
            loc[axis] = polyval2(&self.loc[axis], t_ref);
            rot[axis] = polyval2(&self.euler[axis], t_ref);
        }

        let fps = if fps.is_finite() && fps > 0.0 {
            f64::from(fps)
        } else {
            f64::from(DEFAULT_FPS)
        };
        let float = if float.is_finite() {
            f64::from(float)
        } else {
            0.0
        };
        // Helicopter float: centímetros em X/Z e centésimos de grau na rotação, como no script.
        let q = frame / fps;
        let dx = 0.10 * (q * 0.9 + 0.4).sin() + 0.03 * (q * 2.3).sin();
        let dz = 0.08 * (q * 0.7 + 1.1).sin() + 0.025 * (q * 1.9 + 2.0).sin();
        let drx = 0.030 * (q * 1.1 + 0.7).sin() + 0.008 * (q * 3.1).sin();
        let dry = 0.035 * (q * 0.8 + 2.0).sin();
        let drz = 0.030 * (q * 0.95 + 1.5).sin() + 0.007 * (q * 2.7 + 1.0).sin();
        loc[0] += float * dx;
        // loc[1] permanece inalterado (o balanço só desloca X e Z).
        loc[2] += float * dz;
        rot[0] += float * drx;
        rot[1] += float * dry;
        rot[2] += float * drz;

        pose_from_loc_euler_f64(loc, rot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cópia literal de `source/matchmove/camera.json` do kit oficial (MIT).
    const CAMERA_JSON_OFICIAL: &str = r#"{
 "lens": 31.880937100755652,
 "states": [
  {
   "t": 1.0,
   "loc": [
    -1.7203826127954764,
    -215.9696360757397,
    196.3844528719525
   ],
   "euler_deg": [
    50.408607658340244,
    0.9893918153025586,
    1.9599283279497257
   ]
  },
  {
   "t": 1.4,
   "loc": [
    -1.7311549984123085,
    -212.76607964562743,
    196.38724431050582
   ],
   "euler_deg": [
    49.76485990769905,
    0.9988957803514789,
    1.9587274795848997
   ]
  },
  {
   "t": 4.0,
   "loc": [
    -1.8024589386535306,
    -192.45937587999083,
    196.34904076894094
   ],
   "euler_deg": [
    45.68405939778454,
    1.0509716188911162,
    1.95881788607355
   ]
  },
  {
   "t": 6.6,
   "loc": [
    -1.8714859390315755,
    -171.85737405728239,
    196.31444477798127
   ],
   "euler_deg": [
    41.53093632037906,
    1.1146382071364231,
    1.9505401094780705
   ]
  },
  {
   "t": 7.2,
   "loc": [
    -1.8864297886143975,
    -166.8860396506941,
    196.32186963094063
   ],
   "euler_deg": [
    40.525200547003216,
    1.1348525014451118,
    1.9438028755916077
   ]
  }
 ]
}"#;

    fn cam_oficial() -> CameraJson {
        CameraJson::from_str(CAMERA_JSON_OFICIAL).unwrap()
    }

    fn approx(actual: f64, expected: f64, eps: f64, what: &str) {
        let diff = (actual - expected).abs();
        assert!(
            diff <= eps,
            "{what}: obtido {actual}, esperado {expected} (diff {diff:.3e}, tolerância {eps:.1e})"
        );
    }

    fn approx3(actual: [f32; 3], expected: [f64; 3], eps: f64, what: &str) {
        for i in 0..3 {
            approx(actual[i] as f64, expected[i], eps, &format!("{what}[{i}]"));
        }
    }

    /// Pose pura (sem helicopter float) calculada fora de `Fits`, para conferir `float = 0`.
    fn pose_sem_float(cam: &CameraJson, frame: f32, frames: u32) -> ([f32; 3], [f32; 3]) {
        let t: Vec<f64> = cam.states.iter().map(|s| f64::from(s.t)).collect();
        let denom = frames.saturating_sub(1).max(1) as f64;
        let t_ref = 1.0 + 6.0 * ((f64::from(frame) - 1.0) / denom);
        let mut loc = [0.0f64; 3];
        let mut rot = [0.0f64; 3];
        for axis in 0..3 {
            let y_loc: Vec<f64> = cam.states.iter().map(|s| f64::from(s.loc[axis])).collect();
            let y_euler: Vec<f64> = cam
                .states
                .iter()
                .map(|s| f64::from(s.euler_deg[axis]))
                .collect();
            let cl = polyfit_quadratic(&t, &y_loc).unwrap();
            let ce = polyfit_quadratic(&t, &y_euler).unwrap();
            loc[axis] = polyval2(&cl, t_ref);
            rot[axis] = polyval2(&ce, t_ref);
        }
        pose_from_loc_euler(
            [loc[0] as f32, loc[1] as f32, loc[2] as f32],
            [rot[0] as f32, rot[1] as f32, rot[2] as f32],
        )
    }

    #[test]
    fn le_camera_json_oficial() {
        let cam = cam_oficial();
        assert_eq!(cam.states.len(), 5);
        approx(cam.lens() as f64, 31.880937100755652, 1e-4, "lens");
        assert_eq!(cam.lens(), cam.lens);
        approx(cam.states[0].t as f64, 1.0, 0.0, "t0");
        approx(cam.states[4].t as f64, 7.2, 1e-6, "t4");
        approx3(
            cam.states[0].loc,
            [-1.7203826127954764, -215.9696360757397, 196.3844528719525],
            1e-4,
            "loc do estado 0",
        );
        approx3(
            cam.states[4].euler_deg,
            [40.525200547003216, 1.1348525014451118, 1.9438028755916077],
            1e-4,
            "euler_deg do estado 4",
        );
    }

    #[test]
    fn aceita_tres_estados_com_polyfit_grau_2() {
        let j = r#"{"lens": 35.0, "states": [
            {"t": 1.0, "loc": [0, 0, 10], "euler_deg": [90, 0, 0]},
            {"t": 4.0, "loc": [0, 5, 10], "euler_deg": [90, 0, 0]},
            {"t": 7.0, "loc": [0, 10, 10], "euler_deg": [90, 0, 0]}
        ]}"#;
        let cam = CameraJson::from_str(j).unwrap();
        assert_eq!(cam.states.len(), 3);
        assert_eq!(cam.lens(), 35.0);
        // Loc Y é linear em t (y = 5/3 (t - 1)), Euler constante [90, 0, 0] → frente +Y.
        // Quadro 120,5 de 240 → u = 0,5 → t_ref = 4,0 → y = 5.
        let (loc, look) = cam.pose_at(120.5, 240, 24.0, 0.0);
        approx3(loc, [0.0, 5.0, 10.0], 1e-4, "loc");
        approx3(look, [0.0, 105.0, 10.0], 1e-4, "look");
        let (loc1, look1) = cam.pose_at(120.5, 240, 24.0, 1.0);
        assert!(loc1.iter().chain(look1.iter()).all(|v| v.is_finite()));
    }

    #[test]
    fn erros_de_leitura_sao_claros() {
        let err = CameraJson::from_str("").unwrap_err();
        assert!(err.contains("vazio"), "{err}");
        let err = CameraJson::from_str(" \n\t ").unwrap_err();
        assert!(err.contains("vazio"), "{err}");
        let err = CameraJson::from_str("{").unwrap_err();
        assert!(err.contains("inválido"), "{err}");
        let err = CameraJson::from_str(r#"{"lens": 30.0, "states": []}"#).unwrap_err();
        assert!(err.contains("pelo menos 3"), "{err}");
        let dois = r#"{"lens": 30.0, "states": [
            {"t": 1.0, "loc": [0, 0, 0], "euler_deg": [0, 0, 0]},
            {"t": 2.0, "loc": [0, 0, 0], "euler_deg": [0, 0, 0]}
        ]}"#;
        let err = CameraJson::from_str(dois).unwrap_err();
        assert!(
            err.contains("pelo menos 3") && err.contains("recebidos 2"),
            "{err}"
        );
        let err = CameraJson::from_str(r#"{"lens": 0.0, "states": []}"#).unwrap_err();
        assert!(err.contains("lens"), "{err}");
        let err = CameraJson::from_str(r#"{"lens": -12.0, "states": []}"#).unwrap_err();
        assert!(err.contains("lens"), "{err}");
        let err = CameraJson::from_str(r#"{"lens": 30.0}"#).unwrap_err();
        assert!(err.contains("inválido"), "{err}");
        let degenerado = r#"{"lens": 30.0, "states": [
            {"t": 1.0, "loc": [0, 0, 0], "euler_deg": [0, 0, 0]},
            {"t": 1.0, "loc": [1, 0, 0], "euler_deg": [1, 0, 0]},
            {"t": 1.0, "loc": [2, 0, 0], "euler_deg": [2, 0, 0]}
        ]}"#;
        let err = CameraJson::from_str(degenerado).unwrap_err();
        assert!(
            err.contains("degenerados") && err.contains("singular"),
            "{err}"
        );
        // Números enormes no JSON (viram infinito em f32 ou são rejeitados pelo parser).
        let enorme = r#"{"lens": 1e39, "states": []}"#;
        assert!(CameraJson::from_str(enorme).is_err());

        // Validação de não finitos (construção direta; JSON padrão não aceita NaN/Infinity).
        let mut cam = cam_oficial();
        cam.lens = f32::NAN;
        assert!(cam.validate().unwrap_err().contains("lens"));
        cam.lens = f32::INFINITY;
        assert!(cam.validate().unwrap_err().contains("lens"));
        let mut cam = cam_oficial();
        cam.states[1].t = f32::NAN;
        assert!(cam.validate().unwrap_err().contains("não finito"));
        let mut cam = cam_oficial();
        cam.states[2].loc[1] = f32::INFINITY;
        assert!(cam.validate().unwrap_err().contains("não finito"));
        let mut cam = cam_oficial();
        cam.states[3].euler_deg[0] = f32::NEG_INFINITY;
        assert!(cam.validate().unwrap_err().contains("não finito"));
    }

    #[test]
    fn from_path_le_e_da_erro_claro() {
        let inexistente = std::env::temp_dir().join(format!(
            "cinematica_anim_inexistente_{}.json",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&inexistente);
        let err = CameraJson::from_path(&inexistente).unwrap_err();
        assert!(err.contains("não consegui ler"), "{err}");

        let dir = std::env::temp_dir().join(format!("cinematica_anim_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ok = dir.join("camera.json");
        std::fs::write(&ok, CAMERA_JSON_OFICIAL).unwrap();
        let cam = CameraJson::from_path(&ok).unwrap();
        assert_eq!(cam.states.len(), 5);
        approx(cam.lens() as f64, 31.880937100755652, 1e-4, "lens");
        let vazio = dir.join("vazio.json");
        std::fs::write(&vazio, "").unwrap();
        let err = CameraJson::from_path(&vazio).unwrap_err();
        assert!(err.contains("vazio"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ref_frame_bate_com_shot_py() {
        approx(ref_frame(1.0, 240) as f64, 1.0, 0.0, "t_ref=1");
        approx(ref_frame(4.0, 240) as f64, 120.5, 1e-6, "t_ref=4");
        approx(ref_frame(7.0, 240) as f64, 240.0, 1e-6, "t_ref=7");
        approx(ref_frame(4.0, 1) as f64, 1.0, 0.0, "frames=1");
        approx(ref_frame(4.0, 0) as f64, 1.0, 0.0, "frames=0");
        let tl = Timeline::new(240, 24.0);
        let f = ref_frame(4.0, 240);
        approx(tl.u_at(f) as f64, 0.5, 1e-6, "u(120,5)");
        approx(tl.frame_at(0.5) as f64, 120.5, 1e-6, "frame(0,5)");
        approx(1.0 + 6.0 * tl.u_at(f) as f64, 4.0, 1e-5, "t_ref de u");
    }

    #[test]
    fn timeline_converte_u_e_quadro_com_clamp() {
        let tl = Timeline::new(240, 24.0);
        assert_eq!(tl.frames, 240);
        assert_eq!(tl.fps, 24.0);
        approx(tl.frame_at(0.0) as f64, 1.0, 0.0, "u=0");
        approx(tl.frame_at(1.0) as f64, 240.0, 0.0, "u=1");
        approx(tl.frame_at(0.5) as f64, 120.5, 0.0, "u=0,5");
        approx(tl.frame_at(-3.0) as f64, 1.0, 0.0, "u<0 limitado");
        approx(tl.frame_at(9.0) as f64, 240.0, 0.0, "u>1 limitado");
        approx(tl.u_at(1.0) as f64, 0.0, 0.0, "frame=1");
        approx(tl.u_at(240.0) as f64, 1.0, 0.0, "frame=240");
        approx(tl.u_at(120.5) as f64, 0.5, 0.0, "frame=120,5");
        approx(tl.u_at(0.0) as f64, 0.0, 0.0, "frame=0 limitado");
        approx(tl.u_at(-50.0) as f64, 0.0, 0.0, "frame<1 limitado");
        approx(tl.u_at(9999.0) as f64, 1.0, 0.0, "frame>frames limitado");
        assert_eq!(tl.clamp(-0.25), 0.0);
        assert_eq!(tl.clamp(0.25), 0.25);
        assert_eq!(tl.clamp(2.0), 1.0);
        for &u in &[0.0f32, 0.1, 1.0 / 3.0, 0.5, 0.77, 1.0] {
            approx(
                tl.u_at(tl.frame_at(u)) as f64,
                u as f64,
                2e-6,
                "ida e volta de u",
            );
        }
        for f in [1.0f32, 2.0, 24.0, 120.5, 239.0, 240.0] {
            approx(
                tl.frame_at(tl.u_at(f)) as f64,
                f as f64,
                1e-3,
                "ida e volta de quadro",
            );
        }
        let um = Timeline::new(1, 24.0);
        assert_eq!(um.frame_at(0.3), 1.0);
        assert_eq!(um.frame_at(0.9), 1.0);
        assert_eq!(um.u_at(1.0), 0.0);
        assert_eq!(um.u_at(50.0), 0.0);
        let zero = Timeline::new(0, 24.0);
        assert_eq!(zero.frame_at(0.5), 1.0);
        assert_eq!(zero.u_at(1.0), 0.0);
        assert_eq!(
            Timeline::default(),
            Timeline {
                frames: 240,
                fps: 24.0
            }
        );
    }

    #[test]
    fn convencao_euler_xyz_do_blender() {
        let quase = |a: [f32; 3], b: [f32; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6);
        // [90,0,0]: de pé, olhando na horizontal para +Y.
        assert!(quase(
            forward_from_euler_deg([90.0, 0.0, 0.0]),
            [0.0, 1.0, 0.0]
        ));
        // [0,0,0]: olhando para baixo (-Z local).
        assert!(quase(
            forward_from_euler_deg([0.0, 0.0, 0.0]),
            [0.0, 0.0, -1.0]
        ));
        // Yaw de ±90° com pitch 90°.
        assert!(quase(
            forward_from_euler_deg([90.0, 0.0, 90.0]),
            [-1.0, 0.0, 0.0]
        ));
        assert!(quase(
            forward_from_euler_deg([90.0, 0.0, -90.0]),
            [1.0, 0.0, 0.0]
        ));
        let s = std::f32::consts::FRAC_1_SQRT_2;
        assert!(quase(
            forward_from_euler_deg([45.0, 0.0, 0.0]),
            [0.0, s, -s]
        ));
        // A matriz R = Rz @ Ry @ Rx do crate (a mesma do Blender) leva -Z local para a frente
        // e +Y local para o up global (+Z) quando Euler = [90, 0, 0].
        let r = crate::math::rot_xyz([90.0, 0.0, 0.0]);
        let frente = [-r[0][2], -r[1][2], -r[2][2]];
        let up = [r[0][1], r[1][1], r[2][1]];
        assert!(quase(frente, [0.0, 1.0, 0.0]));
        assert!(quase(up, [0.0, 0.0, 1.0]));
        // look = loc + frente * 100.
        let (loc, look) = pose_from_loc_euler([10.0, 20.0, 30.0], [90.0, 0.0, 0.0]);
        assert!(quase(loc, [10.0, 20.0, 30.0]));
        assert!(quase(look, [10.0, 120.0, 30.0]));
    }

    #[test]
    fn polyfit_reproduz_polinomio_quadratico_conhecido() {
        let t = [1.0, 1.4, 4.0, 6.6, 7.2];
        for &(a, b, c) in &[(2.5, -3.25, 7.75), (-0.75, 12.0, -1.5), (1.0, 0.0, 0.0)] {
            let y: Vec<f64> = t.iter().map(|&x| a * x * x + b * x + c).collect();
            let coef = polyfit_quadratic(&t, &y).unwrap();
            approx(coef[0], a, 1e-8, "coef a");
            approx(coef[1], b, 1e-8, "coef b");
            approx(coef[2], c, 1e-8, "coef c");
            for x in [0.0, 1.0, 3.3, 7.0, 10.0] {
                approx(polyval2(&coef, x), a * x * x + b * x + c, 1e-7, "polyval2");
            }
        }
        // Com exatamente 3 pontos o ajuste interpola o polinômio: (t - 1)² = t² - 2t + 1.
        let coef = polyfit_quadratic(&[0.0, 1.0, 2.0], &[1.0, 0.0, 1.0]).unwrap();
        approx(coef[0], 1.0, 1e-10, "a com 3 pontos");
        approx(coef[1], -2.0, 1e-10, "b com 3 pontos");
        approx(coef[2], 1.0, 1e-10, "c com 3 pontos");
        // E em pontos fora dos nós continua sendo o mesmo polinômio.
        approx(polyval2(&coef, 3.0), 4.0, 1e-10, "polyval2 além dos nós");
    }

    #[test]
    fn polyfit_rejeita_pontos_insuficientes_e_degenerados() {
        assert!(polyfit_quadratic(&[0.0, 1.0], &[0.0, 1.0]).is_err());
        assert!(polyfit_quadratic(&[0.0, 1.0, 2.0], &[0.0, 1.0]).is_err());
        assert!(polyfit_quadratic(&[0.0, f64::NAN, 2.0], &[0.0, 1.0, 2.0]).is_err());
        assert!(polyfit_quadratic(&[0.0, 1.0, 2.0], &[0.0, f64::INFINITY, 2.0]).is_err());
        assert!(polyfit_quadratic(&[1.0, 1.0, 1.0], &[0.0, 1.0, 2.0]).is_err());
        assert!(polyfit_quadratic(&[1.0, 1.0, 2.0], &[0.0, 1.0, 2.0]).is_err());
    }

    #[test]
    fn polyfit_aproxima_os_cinco_estados_reais() {
        let cam = cam_oficial();
        let t: Vec<f64> = cam.states.iter().map(|s| f64::from(s.t)).collect();
        for axis in 0..3 {
            let y_loc: Vec<f64> = cam.states.iter().map(|s| f64::from(s.loc[axis])).collect();
            let y_euler: Vec<f64> = cam
                .states
                .iter()
                .map(|s| f64::from(s.euler_deg[axis]))
                .collect();
            let cl = polyfit_quadratic(&t, &y_loc).unwrap();
            let ce = polyfit_quadratic(&t, &y_euler).unwrap();
            let mut max_loc = 0.0f64;
            let mut max_euler = 0.0f64;
            for s in &cam.states {
                let x = f64::from(s.t);
                max_loc = max_loc.max((polyval2(&cl, x) - f64::from(s.loc[axis])).abs());
                max_euler = max_euler.max((polyval2(&ce, x) - f64::from(s.euler_deg[axis])).abs());
            }
            // Resíduos máximos medidos nos dados oficiais: 0,082 m em loc (eixo Y) e 0,017° em
            // euler (eixo X); os demais eixos ficam bem abaixo disso.
            assert!(max_loc < 0.1, "loc[{axis}]: resíduo máximo {max_loc} m");
            assert!(
                max_euler < 0.02,
                "euler[{axis}]: resíduo máximo {max_euler}°"
            );
        }
    }

    #[test]
    fn float_zera_e_desloca_como_no_script() {
        let cam = cam_oficial();
        let frame = 120.0f32;
        let (loc0, look0) = cam.pose_at(frame, 240, 24.0, 0.0);
        let (loc1, look1) = cam.pose_at(frame, 240, 24.0, 1.0);
        let puro = pose_sem_float(&cam, frame, 240);
        approx3(
            loc0,
            [puro.0[0] as f64, puro.0[1] as f64, puro.0[2] as f64],
            1e-3,
            "loc com float=0",
        );
        approx3(
            look0,
            [puro.1[0] as f64, puro.1[1] as f64, puro.1[2] as f64],
            1e-3,
            "look com float=0",
        );
        let q = f64::from(frame) / 24.0;
        let dx = (0.10 * (q * 0.9 + 0.4).sin() + 0.03 * (q * 2.3).sin()) as f32;
        let dz = (0.08 * (q * 0.7 + 1.1).sin() + 0.025 * (q * 1.9 + 2.0).sin()) as f32;
        approx(
            (loc1[0] - loc0[0]) as f64,
            dx as f64,
            1e-4,
            "deslocamento loc X",
        );
        assert_eq!(loc1[1], loc0[1], "loc Y não pode mudar com o float");
        approx(
            (loc1[2] - loc0[2]) as f64,
            dz as f64,
            1e-4,
            "deslocamento loc Z",
        );
        assert!(
            dx.abs() > 1e-2,
            "o quadro 120 deve ter deslocamento visível em X (dx={dx})"
        );
        assert!(look1 != look0, "o float também muda a rotação/alvo");
        let dir = |p: ([f32; 3], [f32; 3])| {
            [
                (p.1[0] - p.0[0]) / LOOK_DISTANCE,
                (p.1[1] - p.0[1]) / LOOK_DISTANCE,
                (p.1[2] - p.0[2]) / LOOK_DISTANCE,
            ]
        };
        let d0 = dir((loc0, look0));
        let d1 = dir((loc1, look1));
        let dd =
            ((d0[0] - d1[0]).powi(2) + (d0[1] - d1[1]).powi(2) + (d0[2] - d1[2]).powi(2)).sqrt();
        assert!(
            (1e-5..1e-2).contains(&dd),
            "mudança de direção inesperada com float=1: {dd}"
        );
        // float=0 zera em qualquer quadro, inclusive nas pontas.
        for f in [1.0f32, 239.0, 240.0] {
            let (l0, k0) = cam.pose_at(f, 240, 24.0, 0.0);
            let p = pose_sem_float(&cam, f, 240);
            approx3(
                l0,
                [p.0[0] as f64, p.0[1] as f64, p.0[2] as f64],
                1e-3,
                "loc float=0 na ponta",
            );
            approx3(
                k0,
                [p.1[0] as f64, p.1[1] as f64, p.1[2] as f64],
                1e-3,
                "look float=0 na ponta",
            );
        }
    }

    #[test]
    fn keys_gera_um_quadro_por_chave_em_ordem() {
        let cam = cam_oficial();
        let keys = cam.keys(240, 24.0, 1.0);
        assert_eq!(keys.len(), 240);
        assert_eq!(keys[0].at, 0.0);
        assert_eq!(keys[239].at, 1.0);
        let mut prev = -1.0f32;
        for (i, k) in keys.iter().enumerate() {
            assert!(
                k.at.is_finite() && k.at > prev && (0.0..=1.0).contains(&k.at),
                "chave {i}: at={} fora de ordem",
                k.at
            );
            prev = k.at;
            approx(k.at as f64, i as f64 / 239.0, 1e-6, "at");
            for v in k.loc.iter().chain(k.look.iter()) {
                assert!(v.is_finite(), "chave {i}: valor não finito");
            }
        }
        // Cada chave é exatamente a pose do seu quadro, como em Project::camera_at.
        for &f in &[1u32, 2, 24, 60, 120, 240] {
            let (loc, look) = cam.pose_at(f as f32, 240, 24.0, 1.0);
            let k = &keys[(f - 1) as usize];
            assert_eq!(k.loc, loc, "loc no quadro {f}");
            assert_eq!(k.look, look, "look no quadro {f}");
        }
        // frames=1 não divide por zero e gera uma chave em at=0.
        let um = cam.keys(1, 24.0, 1.0);
        assert_eq!(um.len(), 1);
        assert_eq!(um[0].at, 0.0);
        assert!(um[0]
            .loc
            .iter()
            .chain(um[0].look.iter())
            .all(|v| v.is_finite()));
        assert!(cam.keys(0, 24.0, 1.0).is_empty());
        // O último at é exatamente 1 também com 2 quadros.
        let dois = cam.keys(2, 24.0, 1.0);
        assert_eq!(dois.len(), 2);
        assert_eq!(dois[0].at, 0.0);
        assert_eq!(dois[1].at, 1.0);
    }

    #[test]
    fn amostragem_e_deterministica() {
        let cam = cam_oficial();
        let a = cam.keys(240, 24.0, 1.0);
        let b = cam.keys(240, 24.0, 1.0);
        assert_eq!(a.len(), b.len());
        for (i, (ka, kb)) in a.iter().zip(&b).enumerate() {
            assert_eq!(ka.at.to_bits(), kb.at.to_bits(), "at {i}");
            for j in 0..3 {
                assert_eq!(ka.loc[j].to_bits(), kb.loc[j].to_bits(), "loc {i}[{j}]");
                assert_eq!(ka.look[j].to_bits(), kb.look[j].to_bits(), "look {i}[{j}]");
            }
        }
        let p1 = cam.pose_at(120.0, 240, 24.0, 1.0);
        let p2 = cam.pose_at(120.0, 240, 24.0, 1.0);
        for j in 0..3 {
            assert_eq!(p1.0[j].to_bits(), p2.0[j].to_bits());
            assert_eq!(p1.1[j].to_bits(), p2.1[j].to_bits());
        }
    }

    #[test]
    fn referencia_do_camera_json_oficial_com_blender() {
        // Valores esperados extraídos offline do kit oficial com Blender + numpy
        // (`source/matchmove/camera.json` + `setup_camera` de `source/lib/shot.py`,
        // FPS=24, FRAMES=240, float=1). `look = loc + 100 * frente` da câmera.
        // A pequena diferença em relação ao Python (float64) vem de CameraState usar f32:
        // no máximo 1,5e-5 m em loc e 7e-6 m em look nos quadros conferidos.
        let refs: [(u32, [f64; 3], [f64; 3]); 6] = [
            (
                1,
                [-1.6749524804792766, -215.9188877167769, 196.48293338513795],
                [-5.494014296217955, -138.9324317994185, 132.7765711376709],
            ),
            (
                60,
                [-1.7292983729706612, -204.40287456214088, 196.40132608124068],
                [-5.413675298200688, -130.07135257422584, 129.60873665520003],
            ),
            (
                120,
                [-1.92668878702287, -192.5739343021211, 196.24648970021414],
                [-5.64813905624513, -121.08237098196119, 126.42452400578665],
            ),
            (
                121,
                [-1.9250875852603846, -192.37577939205264, 196.24699025776079],
                [-5.648867651035302, -120.93254947834109, 126.3756897988527],
            ),
            (
                180,
                [-1.7960289510251244, -180.62626418487866, 196.3239898873275],
                [-5.590117538190003, -112.12705072777112, 123.5678067398971],
            ),
            (
                240,
                [-1.9044276411567056, -168.55986421041354, 196.4166076621525],
                [-5.556424715641531, -103.25332586698397, 120.77456431002543],
            ),
        ];
        let cam = cam_oficial();
        let keys = cam.keys(240, 24.0, 1.0);
        let tol = 1e-4;
        for (f, loc, look) in refs {
            let k = &keys[(f - 1) as usize];
            approx3(k.loc, loc, tol, &format!("frame {f} loc"));
            approx3(k.look, look, tol, &format!("frame {f} look"));
            let (l, k2) = cam.pose_at(f as f32, 240, 24.0, 1.0);
            assert_eq!(k.loc, l);
            assert_eq!(k.look, k2);
        }
    }
}
