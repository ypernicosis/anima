//! Líquido/FLIP 3D determinístico (Mantaflow-Rust **M7**): núcleo FLIP/líquido simplificado em
//! Rust puro (CPU, sem crates novos, sem Python/Blender/OpenVDB em runtime).
//!
//! Este módulo é o subconjunto **funcional e testável** de líquido/FLIP descrito no roadmap
//! Mantaflow-Rust. Ele **não** é um porte 1:1 do Mantaflow nem do FLIP do Blender: é um núcleo
//! próprio inspirado no algoritmo FLIP/PIC com grade MAC 3D e superfície livre. As
//! aproximações e ausências estão listadas explicitamente abaixo para não alegar paridade
//! 100% com o Mantaflow.
//!
//! ## O que está implementado
//!
//! - **Domínio e grade MAC 3D** ([`LiquidConfig`], [`LiquidSim`]): caixa `[origin, origin+size]`
//!   com `nx × ny × nz` células; velocidades nas faces (`u`, `v`, `w`) e pressão no centro das
//!   células. Convenção do crate: 1 unidade = 1 metro, **+Z para cima**.
//! - **Partículas determinísticas**: [`LiquidConfig::particle_count`] partículas distribuídas
//!   uniformemente na caixa `[liquid_min, liquid_max]` com [`crate::math::Rng`] (SplitMix64)
//!   semeado por [`LiquidConfig::seed`]; mesma seed + mesma config ⇒ mesma sequência de bits.
//! - **P2G trilinear para MAC** ([`LiquidSim::particle_to_grid`]): cada partícula deposita
//!   massa e momento nas faces `u`/`v`/`w` (pesos trilineares) e ocupa células para a máscara
//!   de fluido. A massa por partícula é uniforme (`volume_inicial / particle_count`, densidade
//!   1 em unidades arbitrárias), portanto a massa total é conservada.
//! - **Forças**: gravidade aplicada às faces MAC, amortecimento exponencial (`damping`, 1/s) e
//!   viscosidade explícita simples (`viscosity`, m²/s) por difusão nas faces com massa.
//! - **Projeção de pressão com superfície livre**: Poisson `∇²p = div(u)/dt` resolvido por
//!   gradiente conjugado (CG) pré-condicionado por Jacobi, com células vazias (ar) a `p = 0`
//!   (Dirichlet) e paredes do domínio com fluxo normal nulo (Neumann). A velocidade é corrigida
//!   por `u ← u − dt·∇p`.
//! - **G2P PIC/FLIP**: `PIC = v_grade_nova`; `FLIP = v_partícula + (v_grade_nova −
//!   v_grade_antiga)`; mistura `(1−flip_ratio)·PIC + flip_ratio·FLIP` (`0` = PIC puro,
//!   `1` = FLIP puro). A velocidade antiga da grade é a do P2G antes de gravidade/projeção.
//! - **Advecção e colisão**: partículas advectadas com RK2 usando a velocidade nova da grade
//!   (campos suaves e livres de divergência), com colisão inelástica nas seis faces do domínio
//!   (posição limitada a uma margem interna minúscula e componente normal da velocidade
//!   zerada).
//! - **Consulta**: [`LiquidSim::particles`], [`LiquidSim::fields`], [`LiquidSim::sample_velocity`],
//!   [`LiquidSim::stats`] (centroide, energia cinética, massa/volume, divergência RMS, velocidade
//!   máxima), [`LiquidSim::divergence_rms`], [`LiquidSim::snapshot`]/[`LiquidSim::restore_snapshot`]
//!   (cache simples com `serde`).
//!
//! ## Aproximações e limites (documentados de propósito)
//!
//! - **Sem tensão superficial**, sem coesão/curvatura, sem *spray*, *foam*, bolhas ou
//!   partículas secundárias, sem *droplets* destacados.
//! - **Sem obstáculos complexos/malhas** (paredes são apenas as seis faces da caixa do
//!   domínio); sem emissores internos, sem consumidores, sem adaptatividade/narrow band.
//! - **Sem VDB/OpenVDB** e **sem GPU**: tudo é grade regular densa em CPU, em thread única
//!   (sequencial), o que garante determinismo bit a bit sem reduções paralelas.
//! - **Sem paridade 100% com o Mantaflow/Blender**: a superfície livre é definida por uma
//!   máscara de ocupação trilinear (`occ > 1e-4`), a gravidade é aplicada em todas as faces
//!   MAC (o ar é ignorado pela projeção e pelo P2G), a viscosidade é uma difusão explícita
//!   limitada (`α ≤ 0,5`) e as paredes são inelásticas. O modo [`LiquidBoundary::Closed`]
//!   trata todas as células como fluido (útil para volume totalmente preenchido) e fixa uma
//!   célula de referência `p = 0` quando não há fronteira de ar para tornar o sistema
//!   invertível.
//! - **Densidade 1**: massa = volume inicial da caixa de líquido; a energia cinética usa essa
//!   massa. `fps` é metadado de taxa de quadros ([`LiquidSim::frame_dt`] = `1/fps`); o passo
//!   físico é sempre o `dt` passado a [`LiquidSim::step`].
//! - **Subpassos CFL**: `n = ceil((v_max·dt/h_min) / cfl)` limitado a
//!   [`LiquidConfig::substeps`] (teto). Como a advecção usa RK2 na velocidade projetada e a
//!   projeção é incondicionalmente estável, atingir o teto mantém o passo estável (apenas
//!   menos exato).
//! - **Cache**: [`LiquidSnapshot`] guarda partículas, campos MAC, pressão e máscara de fluido
//!   em memória/JSON via `serde`; não há formato binário próprio nem render/export VDB.

use crate::math::Rng;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Número máximo de células aceito na configuração (proteção contra alocações absurdas).
pub const MAX_CELLS: usize = 4_000_000;

/// Número máximo de partículas aceito na configuração.
pub const MAX_PARTICLES: usize = 2_000_000;

/// Limiar de ocupação trilinear para considerar uma célula como fluido (superfície livre).
const OCCUPANCY_EPS: f32 = 1e-4;

/// Densidade do líquido em unidades arbitrárias (massa = volume).
const LIQUID_DENSITY: f64 = 1.0;

// ================================================================== erros

/// Erros de configuração, passo ou snapshot do solver de líquido (M7).
#[derive(Debug, Clone, PartialEq)]
pub enum LiquidError {
    /// Configuração inválida (resolução, caixa, caixa de líquido, parâmetros não finitos etc.).
    InvalidConfig(String),
    /// Passo de tempo inválido (`dt` não finito ou `<= 0`).
    InvalidDt(f32),
    /// Snapshot incompatível com a configuração/dimensões do simulador.
    InvalidSnapshot(String),
}

impl fmt::Display for LiquidError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LiquidError::InvalidConfig(m) => write!(f, "configuração de líquido inválida: {m}"),
            LiquidError::InvalidDt(dt) => {
                write!(f, "dt inválido: {dt} (precisa ser finito e maior que zero)")
            }
            LiquidError::InvalidSnapshot(m) => write!(f, "snapshot de líquido inválido: {m}"),
        }
    }
}

impl std::error::Error for LiquidError {}

// ================================================================== configuração

/// Condição de fronteira do líquido na caixa do domínio.
///
/// Em ambos os modos as seis faces do domínio são paredes sólidas para as partículas (colisão
/// inelástica) e têm velocidade normal nula na grade MAC.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LiquidBoundary {
    /// **Superfície livre (padrão)**: células sem ocupação de partículas são ar com `p = 0`
    /// (Dirichlet) na projeção de pressão; é o modo FLIP/líquido usual.
    FreeSurface,
    /// **Caixa fechada sem ar**: todas as células do domínio participam da projeção como
    /// fluido, com paredes Neumann. Útil para validar um volume totalmente preenchido; quando
    /// todas as células estão ativas, uma célula de referência recebe `p = 0` para fixar o
    /// calibre do Poisson (sem fronteira de Dirichlet o sistema seria singular).
    Closed,
}

impl Default for LiquidBoundary {
    fn default() -> Self {
        LiquidBoundary::FreeSurface
    }
}

/// Configuração do solver de líquido/FLIP 3D.
///
/// Todos os campos são públicos e documentados; [`LiquidConfig::validate`] (também chamada por
/// [`LiquidSim::new`]) rejeita combinações inválidas com [`LiquidError::InvalidConfig`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LiquidConfig {
    // ----- domínio
    /// Canto mínimo da caixa do domínio em metros.
    pub origin: [f32; 3],
    /// Tamanho da caixa do domínio em metros (X, Y, Z).
    pub size: [f32; 3],
    /// Número de células em X (faces de `u`: `nx + 1`).
    pub nx: usize,
    /// Número de células em Y (faces de `v`: `ny + 1`).
    pub ny: usize,
    /// Número de células em Z (faces de `w`: `nz + 1`).
    pub nz: usize,
    /// Taxa de quadros por segundo (metadado; [`LiquidSim::frame_dt`] = `1/fps`).
    pub fps: f32,
    // ----- partículas iniciais
    /// Quantidade de partículas de líquido (conservada durante a simulação).
    pub particle_count: usize,
    /// Semente determinística do SplitMix64 ([`crate::math::Rng`]) para o sorteio inicial.
    pub seed: u64,
    /// Canto mínimo da caixa de origem do líquido (deve ficar dentro do domínio).
    pub liquid_min: [f32; 3],
    /// Canto máximo da caixa de origem do líquido (deve ficar dentro do domínio).
    pub liquid_max: [f32; 3],
    // ----- física
    /// Mistura PIC/FLIP em `[0, 1]`: `0` = PIC puro, `1` = FLIP puro, `0.95` ≈ FLIP com pouco
    /// amortecimento numérico (padrão).
    pub flip_ratio: f32,
    /// Aceleração da gravidade em m/s² (padrão `[0, 0, -9.81]`, +Z para cima).
    pub gravity: [f32; 3],
    /// Número máximo de subpassos CFL por chamada de [`LiquidSim::step`] (mínimo 1).
    pub substeps: u32,
    /// Coeficiente CFL: deslocamento máximo por subpasso em células (`v_max·dt_sub/h_min`).
    pub cfl: f32,
    /// Iterações máximas do gradiente conjugado por projeção de pressão.
    pub pressure_max_iter: u32,
    /// Tolerância relativa do resíduo do CG (`‖r‖/‖b‖`).
    pub pressure_tol: f32,
    /// Modo de fronteira/superfície livre ([`LiquidBoundary`]).
    pub boundary: LiquidBoundary,
    /// Amortecimento exponencial da velocidade das partículas (1/s; 0 desliga).
    pub damping: f32,
    /// Viscosidade cinemática simples (m²/s; 0 desliga) aplicada por difusão explícita nas
    /// faces com massa (coeficiente limitado a `0,5` por subpasso para estabilidade).
    pub viscosity: f32,
}

impl Default for LiquidConfig {
    fn default() -> Self {
        LiquidConfig {
            origin: [0.0, 0.0, 0.0],
            size: [2.0, 2.0, 2.0],
            nx: 16,
            ny: 16,
            nz: 16,
            fps: 24.0,
            particle_count: 800,
            seed: 7,
            liquid_min: [0.5, 0.5, 0.25],
            liquid_max: [1.5, 1.5, 1.0],
            flip_ratio: 0.95,
            gravity: [0.0, 0.0, -9.81],
            substeps: 4,
            cfl: 2.0,
            pressure_max_iter: 120,
            pressure_tol: 1e-4,
            boundary: LiquidBoundary::FreeSurface,
            damping: 0.0,
            viscosity: 0.0,
        }
    }
}

impl LiquidConfig {
    /// Valida a configuração; devolve [`LiquidError::InvalidConfig`] com o motivo.
    ///
    /// Regras principais: `nx,ny,nz >= 2` e `nx·ny·nz <= MAX_CELLS`; caixa com tamanhos
    /// finitos e positivos; `fps > 0`; `particle_count` em `1..=MAX_PARTICLES`; caixa de
    /// líquido finita, não degenerada e contida no domínio; `flip_ratio ∈ [0,1]`; gravidade
    /// finita; `substeps >= 1`; `cfl > 0`; `pressure_max_iter >= 1`; `pressure_tol > 0`;
    /// `damping >= 0` e `viscosity >= 0`.
    pub fn validate(&self) -> Result<(), LiquidError> {
        fn finite3(v: [f32; 3]) -> bool {
            v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
        }
        if !finite3(self.origin) {
            return Err(LiquidError::InvalidConfig(
                "origin contém valor não finito".into(),
            ));
        }
        if !finite3(self.size) {
            return Err(LiquidError::InvalidConfig(
                "size contém valor não finito".into(),
            ));
        }
        for (axis, name) in ["x", "y", "z"].iter().enumerate() {
            if !(self.size[axis] > 0.0) {
                return Err(LiquidError::InvalidConfig(format!(
                    "size.{name} precisa ser positivo (recebido {})",
                    self.size[axis]
                )));
            }
        }
        if self.nx < 2 || self.ny < 2 || self.nz < 2 {
            return Err(LiquidError::InvalidConfig(format!(
                "resolução precisa ser >= 2 em cada eixo (recebido {}×{}×{})",
                self.nx, self.ny, self.nz
            )));
        }
        let cells = self
            .nx
            .checked_mul(self.ny)
            .and_then(|v| v.checked_mul(self.nz));
        match cells {
            Some(c) if c <= MAX_CELLS => {}
            Some(c) => {
                return Err(LiquidError::InvalidConfig(format!(
                    "grade grande demais: {c} células (máximo {MAX_CELLS})"
                )))
            }
            None => {
                return Err(LiquidError::InvalidConfig(
                    "dimensões da grade causam overflow".into(),
                ))
            }
        }
        if !self.fps.is_finite() || self.fps <= 0.0 {
            return Err(LiquidError::InvalidConfig(format!(
                "fps precisa ser finito e positivo (recebido {})",
                self.fps
            )));
        }
        if self.particle_count == 0 {
            return Err(LiquidError::InvalidConfig(
                "particle_count precisa ser >= 1".into(),
            ));
        }
        if self.particle_count > MAX_PARTICLES {
            return Err(LiquidError::InvalidConfig(format!(
                "partículas demais: {} (máximo {MAX_PARTICLES})",
                self.particle_count
            )));
        }
        if !finite3(self.liquid_min) || !finite3(self.liquid_max) {
            return Err(LiquidError::InvalidConfig(
                "caixa de líquido contém valor não finito".into(),
            ));
        }
        for (axis, name) in ["x", "y", "z"].iter().enumerate() {
            let lo_domain = self.origin[axis];
            let hi_domain = self.origin[axis] + self.size[axis];
            let lo = self.liquid_min[axis];
            let hi = self.liquid_max[axis];
            if !(hi > lo) {
                return Err(LiquidError::InvalidConfig(format!(
                    "caixa de líquido degenerada em {name}: min {lo} >= max {hi}"
                )));
            }
            let tol = 1e-5 * self.size[axis];
            if lo < lo_domain - tol || hi > hi_domain + tol {
                return Err(LiquidError::InvalidConfig(format!(
                    "caixa de líquido fora do domínio em {name}: [{lo}, {hi}] vs [{lo_domain}, {hi_domain}]"
                )));
            }
        }
        if !self.flip_ratio.is_finite() || !(0.0..=1.0).contains(&self.flip_ratio) {
            return Err(LiquidError::InvalidConfig(format!(
                "flip_ratio precisa estar em [0,1] (recebido {})",
                self.flip_ratio
            )));
        }
        if !finite3(self.gravity) {
            return Err(LiquidError::InvalidConfig(
                "gravity contém valor não finito".into(),
            ));
        }
        if self.substeps == 0 {
            return Err(LiquidError::InvalidConfig(
                "substeps precisa ser >= 1".into(),
            ));
        }
        if !self.cfl.is_finite() || self.cfl <= 0.0 {
            return Err(LiquidError::InvalidConfig(format!(
                "cfl precisa ser finito e positivo (recebido {})",
                self.cfl
            )));
        }
        if self.pressure_max_iter == 0 {
            return Err(LiquidError::InvalidConfig(
                "pressure_max_iter precisa ser >= 1".into(),
            ));
        }
        if !self.pressure_tol.is_finite() || self.pressure_tol <= 0.0 {
            return Err(LiquidError::InvalidConfig(format!(
                "pressure_tol precisa ser finito e positivo (recebido {})",
                self.pressure_tol
            )));
        }
        if !self.damping.is_finite() || self.damping < 0.0 {
            return Err(LiquidError::InvalidConfig(format!(
                "damping precisa ser finito e >= 0 (recebido {})",
                self.damping
            )));
        }
        if !self.viscosity.is_finite() || self.viscosity < 0.0 {
            return Err(LiquidError::InvalidConfig(format!(
                "viscosity precisa ser finito e >= 0 (recebido {})",
                self.viscosity
            )));
        }
        Ok(())
    }
}

// ================================================================== partículas e relatórios

/// Partícula de líquido: posição e velocidade em metros e m/s (mundo, +Z para cima).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LiquidParticle {
    /// Posição no mundo em metros.
    pub position: [f32; 3],
    /// Velocidade no mundo em m/s.
    pub velocity: [f32; 3],
}

/// Relatório de uma chamada de [`LiquidSim::step`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiquidStepReport {
    /// Número do frame após o passo (começa em 1).
    pub frame: u32,
    /// Quantidade de subpassos CFL efetivamente executados.
    pub substeps: u32,
    /// Número CFL calculado antes do limite de subpassos (`v_max·dt/h_min`).
    pub cfl: f32,
    /// Total de iterações de CG somadas nos subpassos.
    pub pressure_iterations: u32,
    /// Maior resíduo relativo do CG entre os subpassos.
    pub pressure_residual: f32,
}

/// Informação de uma projeção de pressão isolada ([`LiquidSim::project_velocity`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiquidProjectionInfo {
    /// Iterações do gradiente conjugado.
    pub iterations: u32,
    /// Resíduo relativo final `‖r‖/‖b‖` (0 se o campo já era livre de divergência).
    pub residual: f32,
}

/// Estatísticas agregadas das partículas e da grade atual.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiquidStats {
    /// Número de partículas (conservado).
    pub particle_count: usize,
    /// Centroide das partículas em metros (média simples; massa uniforme).
    pub centroid: [f32; 3],
    /// Massa total (densidade 1 ⇒ igual ao volume inicial da caixa de líquido).
    pub mass: f64,
    /// Volume total (`mass / densidade`).
    pub volume: f64,
    /// Energia cinética total `Σ ½·m_p·|v_p|²` (joules em unidades SI).
    pub kinetic_energy: f64,
    /// RMS da divergência da grade nas células de fluido (1/s).
    pub divergence_rms: f32,
    /// Maior velocidade instantânea entre as partículas (m/s).
    pub max_speed: f32,
    /// Número de células marcadas como fluido na última transferência P2G.
    pub fluid_cells: usize,
}

/// Visão emprestada dos campos MAC atuais (após o último P2G/projeção).
#[derive(Clone, Copy, Debug)]
pub struct LiquidFields<'a> {
    /// Células em X.
    pub nx: usize,
    /// Células em Y.
    pub ny: usize,
    /// Células em Z.
    pub nz: usize,
    /// Canto mínimo do domínio (m).
    pub origin: [f32; 3],
    /// Tamanho do domínio (m).
    pub size: [f32; 3],
    /// Velocidade `u` nas faces X: layout `[nx+1][ny][nz]` (índice linear
    /// `(i*ny + j)*nz + k`).
    pub u: &'a [f32],
    /// Velocidade `v` nas faces Y: layout `[nx][ny+1][nz]`.
    pub v: &'a [f32],
    /// Velocidade `w` nas faces Z: layout `[nx][ny][nz+1]`.
    pub w: &'a [f32],
    /// Pressão no centro das células: layout `[nx][ny][nz]` (Pa em unidades SI simplificadas,
    /// `p/ρ`).
    pub pressure: &'a [f32],
    /// Máscara de fluido por célula (`1` = fluido, `0` = ar/vazio), layout `[nx][ny][nz]`.
    pub fluid: &'a [u8],
}

/// Snapshot simples do estado do simulador (compatível com `serde` para cache em JSON).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LiquidSnapshot {
    /// Frame atual.
    pub frame: u32,
    /// Tempo simulado acumulado em segundos.
    pub time: f32,
    /// Partículas (posições e velocidades).
    pub particles: Vec<LiquidParticle>,
    /// Campo MAC `u` (faces X).
    pub u: Vec<f32>,
    /// Campo MAC `v` (faces Y).
    pub v: Vec<f32>,
    /// Campo MAC `w` (faces Z).
    pub w: Vec<f32>,
    /// Pressão por célula.
    pub pressure: Vec<f32>,
    /// Máscara de fluido por célula.
    pub fluid: Vec<u8>,
}

// ================================================================== grade e helpers numéricos

#[derive(Clone, Copy)]
struct Grid {
    nx: usize,
    ny: usize,
    nz: usize,
    origin: [f32; 3],
    size: [f32; 3],
    dx: f32,
    dy: f32,
    dz: f32,
}

impl Grid {
    fn from_config(c: &LiquidConfig) -> Self {
        Grid {
            nx: c.nx,
            ny: c.ny,
            nz: c.nz,
            origin: c.origin,
            size: c.size,
            dx: c.size[0] / c.nx as f32,
            dy: c.size[1] / c.ny as f32,
            dz: c.size[2] / c.nz as f32,
        }
    }

    #[inline]
    fn cells(&self) -> usize {
        self.nx * self.ny * self.nz
    }

    #[inline]
    fn dims_c(&self) -> [usize; 3] {
        [self.nx, self.ny, self.nz]
    }

    #[inline]
    fn dims_u(&self) -> [usize; 3] {
        [self.nx + 1, self.ny, self.nz]
    }

    #[inline]
    fn dims_v(&self) -> [usize; 3] {
        [self.nx, self.ny + 1, self.nz]
    }

    #[inline]
    fn dims_w(&self) -> [usize; 3] {
        [self.nx, self.ny, self.nz + 1]
    }

    #[inline]
    fn idx_c(&self, i: usize, j: usize, k: usize) -> usize {
        (i * self.ny + j) * self.nz + k
    }

    #[inline]
    fn idx_u(&self, i: usize, j: usize, k: usize) -> usize {
        (i * self.ny + j) * self.nz + k
    }

    #[inline]
    fn idx_v(&self, i: usize, j: usize, k: usize) -> usize {
        (i * (self.ny + 1) + j) * self.nz + k
    }

    #[inline]
    fn idx_w(&self, i: usize, j: usize, k: usize) -> usize {
        (i * self.ny + j) * (self.nz + 1) + k
    }

    #[inline]
    fn h_min(&self) -> f32 {
        self.dx.min(self.dy).min(self.dz)
    }

    /// Margem interna minúscula para manter partículas estritamente dentro do domínio.
    #[inline]
    fn margin(&self) -> f32 {
        1e-5 * self.size[0].min(self.size[1]).min(self.size[2])
    }

    #[inline]
    fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        (
            self.origin,
            [
                self.origin[0] + self.size[0],
                self.origin[1] + self.size[1],
                self.origin[2] + self.size[2],
            ],
        )
    }

    fn clamp_inside(&self, p: [f32; 3]) -> [f32; 3] {
        let m = self.margin();
        [
            p[0].clamp(self.origin[0] + m, self.origin[0] + self.size[0] - m),
            p[1].clamp(self.origin[1] + m, self.origin[1] + self.size[1] - m),
            p[2].clamp(self.origin[2] + m, self.origin[2] + self.size[2] - m),
        ]
    }

    #[inline]
    fn cell_coords(&self, c: usize) -> (usize, usize, usize) {
        let i = c / (self.ny * self.nz);
        let rem = c % (self.ny * self.nz);
        let j = rem / self.nz;
        let k = rem % self.nz;
        (i, j, k)
    }

    #[inline]
    fn divergence_cell(
        &self,
        u: &[f32],
        v: &[f32],
        w: &[f32],
        i: usize,
        j: usize,
        k: usize,
    ) -> f64 {
        let du = (u[self.idx_u(i + 1, j, k)] - u[self.idx_u(i, j, k)]) as f64 / self.dx as f64;
        let dv = (v[self.idx_v(i, j + 1, k)] - v[self.idx_v(i, j, k)]) as f64 / self.dy as f64;
        let dw = (w[self.idx_w(i, j, k + 1)] - w[self.idx_w(i, j, k)]) as f64 / self.dz as f64;
        du + dv + dw
    }
}

/// Pesos trilineares para uma coordenada `c` em espaço de índices `0..n-1` (amostras nos
/// inteiros). Faz *clamp* para `[0, n-1]` se a coordenada sair da grade.
#[inline]
fn axis_weights(c: f32, n: usize) -> (usize, usize, f32, f32) {
    if n <= 1 {
        return (0, 0, 1.0, 0.0);
    }
    let maxc = (n - 1) as f32;
    let cc = if c.is_finite() {
        c.clamp(0.0, maxc)
    } else {
        0.0
    };
    let mut i0 = cc.floor() as usize;
    if i0 >= n - 1 {
        i0 = n - 2;
    }
    let f = (cc - i0 as f32).clamp(0.0, 1.0);
    (i0, i0 + 1, 1.0 - f, f)
}

/// Soma `amount * peso_trilinear` em `arr` (grade 3D densa com layout `[d0][d1][d2]`).
#[inline]
fn scatter_add(arr: &mut [f32], dims: [usize; 3], c: [f32; 3], amount: f32) {
    let (i0, i1, wx0, wx1) = axis_weights(c[0], dims[0]);
    let (j0, j1, wy0, wy1) = axis_weights(c[1], dims[1]);
    let (k0, k1, wz0, wz1) = axis_weights(c[2], dims[2]);
    let is = [i0, i1];
    let js = [j0, j1];
    let ks = [k0, k1];
    let wxs = [wx0, wx1];
    let wys = [wy0, wy1];
    let wzs = [wz0, wz1];
    let (_, d1, d2) = (dims[0], dims[1], dims[2]);
    for a in 0..2 {
        for b in 0..2 {
            for d in 0..2 {
                let w = wxs[a] * wys[b] * wzs[d];
                if w != 0.0 {
                    let idx = (is[a] * d1 + js[b]) * d2 + ks[d];
                    arr[idx] += amount * w;
                }
            }
        }
    }
}

/// Amostra trilinear de uma grade 3D densa com layout `[d0][d1][d2]`.
#[inline]
fn sample_grid(arr: &[f32], dims: [usize; 3], c: [f32; 3]) -> f32 {
    let (i0, i1, wx0, wx1) = axis_weights(c[0], dims[0]);
    let (j0, j1, wy0, wy1) = axis_weights(c[1], dims[1]);
    let (k0, k1, wz0, wz1) = axis_weights(c[2], dims[2]);
    let is = [i0, i1];
    let js = [j0, j1];
    let ks = [k0, k1];
    let wxs = [wx0, wx1];
    let wys = [wy0, wy1];
    let wzs = [wz0, wz1];
    let (_, d1, d2) = (dims[0], dims[1], dims[2]);
    let mut sum = 0.0f32;
    for a in 0..2 {
        for b in 0..2 {
            for d in 0..2 {
                let w = wxs[a] * wys[b] * wzs[d];
                if w != 0.0 {
                    let idx = (is[a] * d1 + js[b]) * d2 + ks[d];
                    sum += w * arr[idx];
                }
            }
        }
    }
    sum
}

/// Coordenadas de rede MAC de um ponto do mundo: `u` amostra em `(i, j+½, k+½)`, etc.
#[inline]
fn mac_coords(grid: &Grid, p: [f32; 3]) -> ([f32; 3], [f32; 3], [f32; 3], [f32; 3]) {
    let gx = (p[0] - grid.origin[0]) / grid.dx;
    let gy = (p[1] - grid.origin[1]) / grid.dy;
    let gz = (p[2] - grid.origin[2]) / grid.dz;
    let cu = [gx, gy - 0.5, gz - 0.5];
    let cv = [gx - 0.5, gy, gz - 0.5];
    let cw = [gx - 0.5, gy - 0.5, gz];
    let cc = [gx - 0.5, gy - 0.5, gz - 0.5];
    (cu, cv, cw, cc)
}

#[inline]
fn sample_mac_velocity(grid: &Grid, u: &[f32], v: &[f32], w: &[f32], p: [f32; 3]) -> [f32; 3] {
    let (cu, cv, cw, _) = mac_coords(grid, p);
    [
        sample_grid(u, grid.dims_u(), cu),
        sample_grid(v, grid.dims_v(), cv),
        sample_grid(w, grid.dims_w(), cw),
    ]
}

fn normalize_faces(vel: &mut [f32], mass: &[f32]) {
    for (v, m) in vel.iter_mut().zip(mass.iter()) {
        if *m > 0.0 {
            *v /= *m;
        } else {
            *v = 0.0;
        }
    }
}

fn zero_wall_faces(grid: &Grid, u: &mut [f32], v: &mut [f32], w: &mut [f32]) {
    let (nx, ny, nz) = (grid.nx, grid.ny, grid.nz);
    for j in 0..ny {
        for k in 0..nz {
            u[grid.idx_u(0, j, k)] = 0.0;
            u[grid.idx_u(nx, j, k)] = 0.0;
        }
    }
    for i in 0..nx {
        for k in 0..nz {
            v[grid.idx_v(i, 0, k)] = 0.0;
            v[grid.idx_v(i, ny, k)] = 0.0;
        }
    }
    for i in 0..nx {
        for j in 0..ny {
            w[grid.idx_w(i, j, 0)] = 0.0;
            w[grid.idx_w(i, j, nz)] = 0.0;
        }
    }
}

/// P2G trilinear: deposita massa e momento das partículas nas faces MAC e (opcionalmente) a
/// ocupação trilinear nas células.
fn deposit_particles(
    grid: &Grid,
    particles: &[LiquidParticle],
    particle_mass: f32,
    u: &mut [f32],
    v: &mut [f32],
    w: &mut [f32],
    mu: &mut [f32],
    mv: &mut [f32],
    mw: &mut [f32],
    mut occ: Option<&mut [f32]>,
) {
    let dims_u = grid.dims_u();
    let dims_v = grid.dims_v();
    let dims_w = grid.dims_w();
    let dims_c = grid.dims_c();
    for p in particles {
        let (cu, cv, cw, cc) = mac_coords(grid, p.position);
        let (vx, vy, vz) = (p.velocity[0], p.velocity[1], p.velocity[2]);
        scatter_add(u, dims_u, cu, particle_mass * vx);
        scatter_add(mu, dims_u, cu, particle_mass);
        scatter_add(v, dims_v, cv, particle_mass * vy);
        scatter_add(mv, dims_v, cv, particle_mass);
        scatter_add(w, dims_w, cw, particle_mass * vz);
        scatter_add(mw, dims_w, cw, particle_mass);
        if let Some(occ_arr) = occ.as_deref_mut() {
            scatter_add(occ_arr, dims_c, cc, 1.0);
        }
    }
}

fn mask_from_occupancy(grid: &Grid, occ: &[f32], boundary: LiquidBoundary) -> Vec<u8> {
    match boundary {
        LiquidBoundary::Closed => vec![1u8; grid.cells()],
        LiquidBoundary::FreeSurface => occ
            .iter()
            .map(|&o| if o > OCCUPANCY_EPS { 1u8 } else { 0u8 })
            .collect(),
    }
}

/// Difusão explícita simples em uma componente de face (viscosidade).
fn diffuse_faces(arr: &mut [f32], dims: [usize; 3], mass: &[f32], alpha: f32) {
    if alpha <= 0.0 {
        return;
    }
    let src = arr.to_vec();
    let (n0, n1, n2) = (dims[0], dims[1], dims[2]);
    let idx = |i: usize, j: usize, k: usize| (i * n1 + j) * n2 + k;
    for i in 0..n0 {
        for j in 0..n1 {
            for k in 0..n2 {
                let c = idx(i, j, k);
                if mass[c] <= 0.0 {
                    continue;
                }
                let mut sum = 0.0f32;
                let mut count = 0u32;
                if i > 0 {
                    let n = idx(i - 1, j, k);
                    if mass[n] > 0.0 {
                        sum += src[n];
                        count += 1;
                    }
                }
                if i + 1 < n0 {
                    let n = idx(i + 1, j, k);
                    if mass[n] > 0.0 {
                        sum += src[n];
                        count += 1;
                    }
                }
                if j > 0 {
                    let n = idx(i, j - 1, k);
                    if mass[n] > 0.0 {
                        sum += src[n];
                        count += 1;
                    }
                }
                if j + 1 < n1 {
                    let n = idx(i, j + 1, k);
                    if mass[n] > 0.0 {
                        sum += src[n];
                        count += 1;
                    }
                }
                if k > 0 {
                    let n = idx(i, j, k - 1);
                    if mass[n] > 0.0 {
                        sum += src[n];
                        count += 1;
                    }
                }
                if k + 1 < n2 {
                    let n = idx(i, j, k + 1);
                    if mass[n] > 0.0 {
                        sum += src[n];
                        count += 1;
                    }
                }
                if count > 0 {
                    let avg = sum / count as f32;
                    arr[c] = src[c] + alpha * (avg - src[c]);
                }
            }
        }
    }
}

// ================================================================== Poisson / CG

/// Sistema de Poisson alinhado apenas às células ativas (fluido), montado uma vez por
/// projeção. Coeficientes: `cx = 1/dx²`, `cy = 1/dy²`, `cz = 1/dz²`; vizinho inativo dentro do
/// domínio é ar com `p = 0` (entra só na diagonal); fora do domínio é parede Neumann (não
/// entra). Quando todas as células estão ativas, a célula 0 é fixada em `p = 0` para dar
/// calibre ao sistema (Neumann puro).
struct PoissonSystem {
    cells: Vec<usize>,
    diag: Vec<f64>,
    nbr: Vec<[i32; 6]>,
    cx: f64,
    cy: f64,
    cz: f64,
}

impl PoissonSystem {
    fn build(grid: &Grid, fluid: &[u8]) -> Self {
        let n = grid.cells();
        let active_count = fluid.iter().filter(|&&f| f != 0).count();
        let cx = 1.0 / (grid.dx as f64 * grid.dx as f64);
        let cy = 1.0 / (grid.dy as f64 * grid.dy as f64);
        let cz = 1.0 / (grid.dz as f64 * grid.dz as f64);
        if active_count == 0 {
            return PoissonSystem {
                cells: Vec::new(),
                diag: Vec::new(),
                nbr: Vec::new(),
                cx,
                cy,
                cz,
            };
        }
        let mut solve = fluid.to_vec();
        if active_count == n {
            // Sistema de Neumann puro (por exemplo Closed ou domínio todo cheio): fixa o
            // calibre p = 0 na célula 0 para torná-lo definido positivo.
            solve[0] = 0;
        }
        let mut map = vec![u32::MAX; n];
        let mut cells = Vec::with_capacity(active_count);
        for (c, &s) in solve.iter().enumerate() {
            if s != 0 {
                map[c] = cells.len() as u32;
                cells.push(c);
            }
        }
        let m_count = cells.len();
        let mut diag = vec![0.0f64; m_count];
        let mut nbr = vec![[-1i32; 6]; m_count];
        let (nx, ny, nz) = (grid.nx, grid.ny, grid.nz);
        for (m, &c) in cells.iter().enumerate() {
            let (i, j, k) = grid.cell_coords(c);
            let mut d = 0.0f64;
            // X-
            if i > 0 {
                d += cx;
                let nc = grid.idx_c(i - 1, j, k);
                if solve[nc] != 0 {
                    nbr[m][0] = map[nc] as i32;
                }
            }
            // X+
            if i + 1 < nx {
                d += cx;
                let nc = grid.idx_c(i + 1, j, k);
                if solve[nc] != 0 {
                    nbr[m][1] = map[nc] as i32;
                }
            }
            // Y-
            if j > 0 {
                d += cy;
                let nc = grid.idx_c(i, j - 1, k);
                if solve[nc] != 0 {
                    nbr[m][2] = map[nc] as i32;
                }
            }
            // Y+
            if j + 1 < ny {
                d += cy;
                let nc = grid.idx_c(i, j + 1, k);
                if solve[nc] != 0 {
                    nbr[m][3] = map[nc] as i32;
                }
            }
            // Z-
            if k > 0 {
                d += cz;
                let nc = grid.idx_c(i, j, k - 1);
                if solve[nc] != 0 {
                    nbr[m][4] = map[nc] as i32;
                }
            }
            // Z+
            if k + 1 < nz {
                d += cz;
                let nc = grid.idx_c(i, j, k + 1);
                if solve[nc] != 0 {
                    nbr[m][5] = map[nc] as i32;
                }
            }
            diag[m] = d;
        }
        PoissonSystem {
            cells,
            diag,
            nbr,
            cx,
            cy,
            cz,
        }
    }

    fn apply(&self, x: &[f64], out: &mut [f64]) {
        for m in 0..self.cells.len() {
            let mut sum = self.diag[m] * x[m];
            let nb = self.nbr[m];
            if nb[0] >= 0 {
                sum -= self.cx * x[nb[0] as usize];
            }
            if nb[1] >= 0 {
                sum -= self.cx * x[nb[1] as usize];
            }
            if nb[2] >= 0 {
                sum -= self.cy * x[nb[2] as usize];
            }
            if nb[3] >= 0 {
                sum -= self.cy * x[nb[3] as usize];
            }
            if nb[4] >= 0 {
                sum -= self.cz * x[nb[4] as usize];
            }
            if nb[5] >= 0 {
                sum -= self.cz * x[nb[5] as usize];
            }
            out[m] = sum;
        }
    }
}

#[inline]
fn dot_f64(a: &[f64], b: &[f64]) -> f64 {
    let mut s = 0.0f64;
    for i in 0..a.len() {
        s += a[i] * b[i];
    }
    s
}

#[inline]
fn norm_f64(a: &[f64]) -> f64 {
    dot_f64(a, a).sqrt()
}

/// Resolve `A x = b` por gradiente conjugado com pré-condicionador de Jacobi.
fn solve_cg(sys: &PoissonSystem, b: &[f64], max_iter: u32, tol: f32) -> (Vec<f64>, u32, f32) {
    let n = b.len();
    let mut x = vec![0.0f64; n];
    if n == 0 {
        return (x, 0, 0.0);
    }
    let bnorm = norm_f64(b);
    if !(bnorm > 0.0) || !bnorm.is_finite() {
        return (x, 0, 0.0);
    }
    let tol64 = tol as f64;
    let mut r = b.to_vec();
    let mut z = vec![0.0f64; n];
    let mut d = vec![0.0f64; n];
    let mut ap = vec![0.0f64; n];
    for m in 0..n {
        let dm = sys.diag[m];
        z[m] = if dm > 0.0 { r[m] / dm } else { 0.0 };
    }
    d.copy_from_slice(&z);
    let mut rz = dot_f64(&r, &z);
    let mut rnorm = bnorm;
    let mut iters = 0u32;
    let mut rel = 1.0f32;
    while iters < max_iter {
        if rnorm <= tol64 * bnorm {
            break;
        }
        sys.apply(&d, &mut ap);
        let denom = dot_f64(&d, &ap);
        if !(denom > 0.0) || !denom.is_finite() {
            break;
        }
        let alpha = rz / denom;
        if !alpha.is_finite() {
            break;
        }
        for m in 0..n {
            x[m] += alpha * d[m];
            r[m] -= alpha * ap[m];
        }
        iters += 1;
        rnorm = norm_f64(&r);
        rel = (rnorm / bnorm) as f32;
        if rnorm <= tol64 * bnorm || !rnorm.is_finite() {
            break;
        }
        for m in 0..n {
            let dm = sys.diag[m];
            z[m] = if dm > 0.0 { r[m] / dm } else { 0.0 };
        }
        let rz_new = dot_f64(&r, &z);
        if !(rz_new > 0.0) || !rz_new.is_finite() || !(rz > 0.0) {
            break;
        }
        let beta = rz_new / rz;
        for m in 0..n {
            d[m] = z[m] + beta * d[m];
        }
        rz = rz_new;
    }
    (x, iters, rel)
}

/// Projeta o campo MAC `(u,v,w)` dado a máscara de fluido, removendo divergência nas células
/// ativas por projeção de pressão (CG/Jacobi, superfície livre `p=0` no ar, paredes Neumann).
fn project_grid_velocity(
    grid: &Grid,
    fluid: &[u8],
    u: &mut [f32],
    v: &mut [f32],
    w: &mut [f32],
    pressure: &mut [f32],
    dt: f32,
    max_iter: u32,
    tol: f32,
) -> LiquidProjectionInfo {
    pressure.fill(0.0);
    zero_wall_faces(grid, u, v, w);
    let sys = PoissonSystem::build(grid, fluid);
    let n = sys.cells.len();
    if n == 0 {
        return LiquidProjectionInfo {
            iterations: 0,
            residual: 0.0,
        };
    }
    let dt64 = dt as f64;
    let mut b = vec![0.0f64; n];
    for (m, &c) in sys.cells.iter().enumerate() {
        let (i, j, k) = grid.cell_coords(c);
        let div = grid.divergence_cell(u, v, w, i, j, k);
        // A p = -div/dt, com A = -laplaciano discreto.
        b[m] = -div / dt64;
    }
    let (x, iters, rel) = solve_cg(&sys, &b, max_iter, tol);
    let mut p_full = vec![0.0f64; grid.cells()];
    for (m, &c) in sys.cells.iter().enumerate() {
        p_full[c] = x[m];
        pressure[c] = x[m] as f32;
    }
    let (nx, ny, nz) = (grid.nx, grid.ny, grid.nz);
    let dx = grid.dx as f64;
    let dy = grid.dy as f64;
    let dz = grid.dz as f64;
    let dtf = dt as f64;
    // u: faces interiores i = 1..nx-1; faces de parede i=0,nx permanecem 0.
    for i in 1..nx {
        for j in 0..ny {
            for k in 0..nz {
                let cl = grid.idx_c(i - 1, j, k);
                let cr = grid.idx_c(i, j, k);
                if fluid[cl] != 0 || fluid[cr] != 0 {
                    let dp = (p_full[cr] - p_full[cl]) / dx;
                    let f = grid.idx_u(i, j, k);
                    u[f] -= (dtf * dp) as f32;
                }
            }
        }
    }
    // v
    for i in 0..nx {
        for j in 1..ny {
            for k in 0..nz {
                let cl = grid.idx_c(i, j - 1, k);
                let cr = grid.idx_c(i, j, k);
                if fluid[cl] != 0 || fluid[cr] != 0 {
                    let dp = (p_full[cr] - p_full[cl]) / dy;
                    let f = grid.idx_v(i, j, k);
                    v[f] -= (dtf * dp) as f32;
                }
            }
        }
    }
    // w
    for i in 0..nx {
        for j in 0..ny {
            for k in 1..nz {
                let cl = grid.idx_c(i, j, k - 1);
                let cr = grid.idx_c(i, j, k);
                if fluid[cl] != 0 || fluid[cr] != 0 {
                    let dp = (p_full[cr] - p_full[cl]) / dz;
                    let f = grid.idx_w(i, j, k);
                    w[f] -= (dtf * dp) as f32;
                }
            }
        }
    }
    zero_wall_faces(grid, u, v, w);
    LiquidProjectionInfo {
        iterations: iters,
        residual: rel,
    }
}

fn divergence_rms_grid(grid: &Grid, u: &[f32], v: &[f32], w: &[f32], mask: &[u8]) -> f32 {
    let mut sum = 0.0f64;
    let mut count = 0usize;
    for c in 0..grid.cells() {
        if mask.get(c).copied().unwrap_or(0) == 0 {
            continue;
        }
        let (i, j, k) = grid.cell_coords(c);
        let div = grid.divergence_cell(u, v, w, i, j, k);
        sum += div * div;
        count += 1;
    }
    if count == 0 {
        return 0.0;
    }
    (sum / count as f64).sqrt() as f32
}

/// G2P PIC/FLIP e advecção RK2 das partículas com a velocidade nova da grade, seguida de
/// colisão inelástica com as paredes do domínio.
#[allow(clippy::too_many_arguments)]
fn g2p_advect_collide(
    grid: &Grid,
    particles: &mut [LiquidParticle],
    config: &LiquidConfig,
    u: &[f32],
    v: &[f32],
    w: &[f32],
    old_u: &[f32],
    old_v: &[f32],
    old_w: &[f32],
    use_old: bool,
    dt: f32,
) {
    let fr = config.flip_ratio;
    let damp = (-config.damping * dt).exp();
    let m = grid.margin();
    let lo = [grid.origin[0] + m, grid.origin[1] + m, grid.origin[2] + m];
    let hi = [
        grid.origin[0] + grid.size[0] - m,
        grid.origin[1] + grid.size[1] - m,
        grid.origin[2] + grid.size[2] - m,
    ];
    for p in particles.iter_mut() {
        let pos = p.position;
        let v_new = sample_mac_velocity(grid, u, v, w, pos);
        let mut vel = if fr > 0.0 && use_old {
            let v_old_grid = sample_mac_velocity(grid, old_u, old_v, old_w, pos);
            let mut out = [0.0f32; 3];
            for a in 0..3 {
                let v_flip = p.velocity[a] + (v_new[a] - v_old_grid[a]);
                out[a] = v_new[a] * (1.0 - fr) + v_flip * fr;
            }
            out
        } else {
            v_new
        };
        for a in 0..3 {
            vel[a] *= damp;
        }
        // Advecção RK2 (ponto médio) usando a velocidade nova da grade (campo suave e
        // projetado); a velocidade da partícula é usada no P2G/G2P do próximo subpasso.
        let mid_raw = [
            pos[0] + 0.5 * dt * v_new[0],
            pos[1] + 0.5 * dt * v_new[1],
            pos[2] + 0.5 * dt * v_new[2],
        ];
        let mid = grid.clamp_inside(mid_raw);
        let v_mid = sample_mac_velocity(grid, u, v, w, mid);
        let mut pn = [
            pos[0] + dt * v_mid[0],
            pos[1] + dt * v_mid[1],
            pos[2] + dt * v_mid[2],
        ];
        for a in 0..3 {
            if pn[a] <= lo[a] {
                pn[a] = lo[a];
                if vel[a] < 0.0 {
                    vel[a] = 0.0;
                }
            } else if pn[a] >= hi[a] {
                pn[a] = hi[a];
                if vel[a] > 0.0 {
                    vel[a] = 0.0;
                }
            }
        }
        p.position = pn;
        p.velocity = vel;
    }
}

// ================================================================== simulador

/// Solver de líquido/FLIP 3D determinístico em CPU.
///
/// Construa com [`LiquidSim::new`], avance com [`LiquidSim::step`] e consulte partículas,
/// campos MAC e estatísticas pelos métodos públicos. Toda a simulação é sequencial e usa
/// apenas aritmética `f32`/`f64` determinística e [`crate::math::Rng`] semeado: duas instâncias
/// com a mesma configuração produzem os mesmos bits.
pub struct LiquidSim {
    config: LiquidConfig,
    grid: Grid,
    particles: Vec<LiquidParticle>,
    particle_mass: f32,
    u: Vec<f32>,
    v: Vec<f32>,
    w: Vec<f32>,
    mu: Vec<f32>,
    mv: Vec<f32>,
    mw: Vec<f32>,
    pressure: Vec<f32>,
    fluid: Vec<u8>,
    frame: u32,
    time: f32,
}

impl LiquidSim {
    /// Cria o simulador a partir de `config`, validando-a e semeando as partículas
    /// determinísticamente dentro de `[liquid_min, liquid_max]`.
    ///
    /// Retorna [`LiquidError::InvalidConfig`] se a configuração não passar em
    /// [`LiquidConfig::validate`].
    pub fn new(config: LiquidConfig) -> Result<Self, LiquidError> {
        config.validate()?;
        let grid = Grid::from_config(&config);
        let cells = grid.cells();
        let liquid_volume = (config.liquid_max[0] - config.liquid_min[0]) as f64
            * (config.liquid_max[1] - config.liquid_min[1]) as f64
            * (config.liquid_max[2] - config.liquid_min[2]) as f64;
        let particle_mass = (liquid_volume / config.particle_count as f64 * LIQUID_DENSITY) as f32;
        let mut rng = Rng::new(config.seed);
        let mut particles = Vec::with_capacity(config.particle_count);
        let margin = grid.margin();
        for _ in 0..config.particle_count {
            let raw = [
                rng.range(config.liquid_min[0], config.liquid_max[0]),
                rng.range(config.liquid_min[1], config.liquid_max[1]),
                rng.range(config.liquid_min[2], config.liquid_max[2]),
            ];
            let pos = [
                raw[0].clamp(
                    config.origin[0] + margin,
                    config.origin[0] + config.size[0] - margin,
                ),
                raw[1].clamp(
                    config.origin[1] + margin,
                    config.origin[1] + config.size[1] - margin,
                ),
                raw[2].clamp(
                    config.origin[2] + margin,
                    config.origin[2] + config.size[2] - margin,
                ),
            ];
            particles.push(LiquidParticle {
                position: pos,
                velocity: [0.0; 3],
            });
        }
        let nu = (grid.nx + 1) * grid.ny * grid.nz;
        let nv = grid.nx * (grid.ny + 1) * grid.nz;
        let nw = grid.nx * grid.ny * (grid.nz + 1);
        Ok(LiquidSim {
            config,
            grid,
            particles,
            particle_mass,
            u: vec![0.0; nu],
            v: vec![0.0; nv],
            w: vec![0.0; nw],
            mu: vec![0.0; nu],
            mv: vec![0.0; nv],
            mw: vec![0.0; nw],
            pressure: vec![0.0; cells],
            fluid: vec![0u8; cells],
            frame: 0,
            time: 0.0,
        })
    }

    /// Configuração em uso.
    pub fn config(&self) -> &LiquidConfig {
        &self.config
    }

    /// Número de frames simulados (incrementado por [`LiquidSim::step`]).
    pub fn frame(&self) -> u32 {
        self.frame
    }

    /// Tempo simulado acumulado em segundos.
    pub fn time(&self) -> f32 {
        self.time
    }

    /// Passo de tempo nominal de um frame (`1/fps`), sem validar `dt`.
    pub fn frame_dt(&self) -> f32 {
        1.0 / self.config.fps
    }

    /// Dimensões da grade `[nx, ny, nz]`.
    pub fn dims(&self) -> [usize; 3] {
        [self.grid.nx, self.grid.ny, self.grid.nz]
    }

    /// Tamanho das células `[dx, dy, dz]` em metros.
    pub fn cell_size(&self) -> [f32; 3] {
        [self.grid.dx, self.grid.dy, self.grid.dz]
    }

    /// Limites do domínio `(min, max)` em metros.
    pub fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        self.grid.bounds()
    }

    /// Massa atribuída a cada partícula (uniforme, conservada).
    pub fn particle_mass(&self) -> f32 {
        self.particle_mass
    }

    /// Número de partículas (conservado).
    pub fn particle_count(&self) -> usize {
        self.particles.len()
    }

    /// Fatia pública das partículas (posições e velocidades).
    pub fn particles(&self) -> &[LiquidParticle] {
        &self.particles
    }

    /// Acesso mutável às partículas (útil para inicializar velocidades ou injetar testes).
    ///
    /// Alterar posições manualmente é responsabilidade do chamador: mantenha-as dentro do
    /// domínio para que o P2G/interpolação continuem bem definidos (coordenadas fora são
    /// limitadas aos limites da grade na amostragem).
    pub fn particles_mut(&mut self) -> &mut [LiquidParticle] {
        &mut self.particles
    }

    /// Visão dos campos MAC atuais (velocidades nas faces, pressão e máscara de fluido).
    pub fn fields(&self) -> LiquidFields<'_> {
        let g = self.grid;
        LiquidFields {
            nx: g.nx,
            ny: g.ny,
            nz: g.nz,
            origin: g.origin,
            size: g.size,
            u: &self.u,
            v: &self.v,
            w: &self.w,
            pressure: &self.pressure,
            fluid: &self.fluid,
        }
    }

    /// Velocidade interpolada trilinearmente em `(x, y, z)` (metros), com coordenadas
    /// limitadas ao domínio (fora da caixa vale a borda). Sempre finita para campos finitos.
    pub fn sample_velocity(&self, x: f32, y: f32, z: f32) -> [f32; 3] {
        let p = self.grid.clamp_inside([x, y, z]);
        sample_mac_velocity(&self.grid, &self.u, &self.v, &self.w, p)
    }

    /// RMS da divergência discreta (`1/s`) nas células marcadas como fluido na última
    /// transferência P2G (0 se não houver células de fluido).
    pub fn divergence_rms(&self) -> f32 {
        divergence_rms_grid(&self.grid, &self.u, &self.v, &self.w, &self.fluid)
    }

    /// Estatísticas agregadas atuais (centroide, energia cinética, massa/volume, divergência
    /// RMS, velocidade máxima e células de fluido).
    pub fn stats(&self) -> LiquidStats {
        let count = self.particles.len();
        let mut sum_p = [0.0f64; 3];
        let mut sum_v2 = 0.0f64;
        let mut max_speed = 0.0f32;
        for p in &self.particles {
            for a in 0..3 {
                sum_p[a] += p.position[a] as f64;
            }
            let v2 = p.velocity[0] as f64 * p.velocity[0] as f64
                + p.velocity[1] as f64 * p.velocity[1] as f64
                + p.velocity[2] as f64 * p.velocity[2] as f64;
            sum_v2 += v2;
            let s = v2.sqrt() as f32;
            if s > max_speed {
                max_speed = s;
            }
        }
        let centroid = if count > 0 {
            [
                (sum_p[0] / count as f64) as f32,
                (sum_p[1] / count as f64) as f32,
                (sum_p[2] / count as f64) as f32,
            ]
        } else {
            [0.0; 3]
        };
        let mass = count as f64 * self.particle_mass as f64;
        let volume = mass / LIQUID_DENSITY;
        let mp = self.particle_mass as f64;
        let kinetic_energy = 0.5 * mp * sum_v2;
        let fluid_cells = self.fluid.iter().filter(|&&f| f != 0).count();
        LiquidStats {
            particle_count: count,
            centroid,
            mass,
            volume,
            kinetic_energy,
            divergence_rms: self.divergence_rms(),
            max_speed,
            fluid_cells,
        }
    }

    /// Executa o P2G trilinear das partículas atuais para as faces MAC `(u,v,w)`, normaliza
    /// as velocidades pela massa das faces, zera as faces de parede e atualiza a máscara de
    /// fluido. Não aplica gravidade nem projeção (útil para inspeção e testes).
    pub fn particle_to_grid(&mut self) {
        let grid = self.grid;
        self.u.fill(0.0);
        self.v.fill(0.0);
        self.w.fill(0.0);
        self.mu.fill(0.0);
        self.mv.fill(0.0);
        self.mw.fill(0.0);
        let mut occ = vec![0.0f32; grid.cells()];
        deposit_particles(
            &grid,
            &self.particles,
            self.particle_mass,
            &mut self.u,
            &mut self.v,
            &mut self.w,
            &mut self.mu,
            &mut self.mv,
            &mut self.mw,
            Some(&mut occ),
        );
        normalize_faces(&mut self.u, &self.mu);
        normalize_faces(&mut self.v, &self.mv);
        normalize_faces(&mut self.w, &self.mw);
        zero_wall_faces(&grid, &mut self.u, &mut self.v, &mut self.w);
        self.fluid = mask_from_occupancy(&grid, &occ, self.config.boundary);
    }

    fn occupancy_mask(&self) -> Vec<u8> {
        let grid = self.grid;
        if self.config.boundary == LiquidBoundary::Closed {
            return vec![1u8; grid.cells()];
        }
        let mut occ = vec![0.0f32; grid.cells()];
        let dims_c = grid.dims_c();
        for p in &self.particles {
            let (_, _, _, cc) = mac_coords(&grid, p.position);
            scatter_add(&mut occ, dims_c, cc, 1.0);
        }
        occ.iter()
            .map(|&o| if o > OCCUPANCY_EPS { 1u8 } else { 0u8 })
            .collect()
    }

    /// Projeta o campo de velocidade MAC atual (sem avançar o tempo e sem mexer nas
    /// partículas), removendo a divergência nas células de fluido.
    ///
    /// A máscara de fluido é recalculada a partir das posições atuais das partículas (ou é
    /// tudo fluido em [`LiquidBoundary::Closed`]). `dt` é o passo usado no escalonamento da
    /// pressão (`u ← u − dt·∇p`).
    pub fn project_velocity(&mut self, dt: f32) -> Result<LiquidProjectionInfo, LiquidError> {
        if !dt.is_finite() || dt <= 0.0 {
            return Err(LiquidError::InvalidDt(dt));
        }
        let mask = self.occupancy_mask();
        self.fluid = mask;
        let grid = self.grid;
        let info = project_grid_velocity(
            &grid,
            &self.fluid,
            &mut self.u,
            &mut self.v,
            &mut self.w,
            &mut self.pressure,
            dt,
            self.config.pressure_max_iter,
            self.config.pressure_tol,
        );
        Ok(info)
    }

    /// Avança um frame de duração `dt` (segundos) com subpassos CFL automáticos.
    ///
    /// Retorna [`LiquidError::InvalidDt`] se `dt` não for finito ou for `<= 0`. O número de
    /// subpassos é `ceil((v_max·dt/h_min)/cfl)` limitado a [`LiquidConfig::substeps`].
    pub fn step(&mut self, dt: f32) -> Result<LiquidStepReport, LiquidError> {
        if !dt.is_finite() || dt <= 0.0 {
            return Err(LiquidError::InvalidDt(dt));
        }
        let grid = self.grid;
        let mut max_speed = 0.0f32;
        for p in &self.particles {
            let s2 = p.velocity[0] * p.velocity[0]
                + p.velocity[1] * p.velocity[1]
                + p.velocity[2] * p.velocity[2];
            let s = s2.sqrt();
            if s > max_speed {
                max_speed = s;
            }
        }
        let cfl = max_speed * dt / grid.h_min();
        let want = (cfl / self.config.cfl).ceil();
        let substeps = if want.is_finite() && want > 1.0 {
            (want as u32).clamp(1, self.config.substeps)
        } else {
            1
        };
        let dt_sub = dt / substeps as f32;
        let mut pressure_iterations = 0u32;
        let mut pressure_residual = 0.0f32;
        for _ in 0..substeps {
            let info = self.substep(dt_sub);
            pressure_iterations = pressure_iterations.saturating_add(info.iterations);
            if info.residual > pressure_residual {
                pressure_residual = info.residual;
            }
        }
        self.frame += 1;
        self.time += dt;
        Ok(LiquidStepReport {
            frame: self.frame,
            substeps,
            cfl,
            pressure_iterations,
            pressure_residual,
        })
    }

    fn substep(&mut self, dt: f32) -> LiquidProjectionInfo {
        let grid = self.grid;
        let config = self.config.clone();
        // 1) P2G + máscara de fluido; campo normalizado é a "grade antiga" do FLIP.
        self.particle_to_grid();
        let use_old = config.flip_ratio > 0.0;
        let old_u = if use_old { self.u.clone() } else { Vec::new() };
        let old_v = if use_old { self.v.clone() } else { Vec::new() };
        let old_w = if use_old { self.w.clone() } else { Vec::new() };
        // 2) Gravidade em todas as faces MAC (o ar é ignorado na projeção/G2P).
        let g = config.gravity;
        if g != [0.0; 3] {
            for x in &mut self.u {
                *x += g[0] * dt;
            }
            for x in &mut self.v {
                *x += g[1] * dt;
            }
            for x in &mut self.w {
                *x += g[2] * dt;
            }
        }
        // 3) Viscosidade explícita simples (opcional).
        if config.viscosity > 0.0 {
            let h = grid.h_min();
            let alpha = (config.viscosity * dt / (h * h)).min(0.5);
            diffuse_faces(&mut self.u, grid.dims_u(), &self.mu, alpha);
            diffuse_faces(&mut self.v, grid.dims_v(), &self.mv, alpha);
            diffuse_faces(&mut self.w, grid.dims_w(), &self.mw, alpha);
        }
        // 4) Projeção de pressão com superfície livre (ou domínio fechado).
        let info = project_grid_velocity(
            &grid,
            &self.fluid,
            &mut self.u,
            &mut self.v,
            &mut self.w,
            &mut self.pressure,
            dt,
            config.pressure_max_iter,
            config.pressure_tol,
        );
        // 5) G2P PIC/FLIP + advecção RK2 + colisão com paredes.
        g2p_advect_collide(
            &grid,
            &mut self.particles,
            &config,
            &self.u,
            &self.v,
            &self.w,
            &old_u,
            &old_v,
            &old_w,
            use_old,
            dt,
        );
        info
    }

    /// Captura o estado atual num [`LiquidSnapshot`] serializável (cache simples em memória).
    pub fn snapshot(&self) -> LiquidSnapshot {
        LiquidSnapshot {
            frame: self.frame,
            time: self.time,
            particles: self.particles.clone(),
            u: self.u.clone(),
            v: self.v.clone(),
            w: self.w.clone(),
            pressure: self.pressure.clone(),
            fluid: self.fluid.clone(),
        }
    }

    /// Restaura um snapshot previamente capturado, validando dimensões e finitude.
    ///
    /// Retorna [`LiquidError::InvalidSnapshot`] se as dimensões não baterem com a grade ou se
    /// houver valores não finitos.
    pub fn restore_snapshot(&mut self, snap: &LiquidSnapshot) -> Result<(), LiquidError> {
        let grid = self.grid;
        let nu = (grid.nx + 1) * grid.ny * grid.nz;
        let nv = grid.nx * (grid.ny + 1) * grid.nz;
        let nw = grid.nx * grid.ny * (grid.nz + 1);
        let nc = grid.cells();
        if snap.u.len() != nu || snap.v.len() != nv || snap.w.len() != nw {
            return Err(LiquidError::InvalidSnapshot(format!(
                "dimensões MAC incompatíveis: u={} (esperado {nu}), v={} ({nv}), w={} ({nw})",
                snap.u.len(),
                snap.v.len(),
                snap.w.len()
            )));
        }
        if snap.pressure.len() != nc || snap.fluid.len() != nc {
            return Err(LiquidError::InvalidSnapshot(format!(
                "campos de célula incompatíveis: pressure={} fluid={} (esperado {nc})",
                snap.pressure.len(),
                snap.fluid.len()
            )));
        }
        if snap.particles.is_empty() {
            return Err(LiquidError::InvalidSnapshot(
                "snapshot sem partículas".into(),
            ));
        }
        if !snap.time.is_finite() {
            return Err(LiquidError::InvalidSnapshot("time não finito".into()));
        }
        let mut finite_ok = true;
        for p in &snap.particles {
            finite_ok &= p.position.iter().all(|v| v.is_finite());
            finite_ok &= p.velocity.iter().all(|v| v.is_finite());
        }
        finite_ok &= snap.u.iter().all(|v| v.is_finite());
        finite_ok &= snap.v.iter().all(|v| v.is_finite());
        finite_ok &= snap.w.iter().all(|v| v.is_finite());
        finite_ok &= snap.pressure.iter().all(|v| v.is_finite());
        if !finite_ok {
            return Err(LiquidError::InvalidSnapshot(
                "snapshot contém NaN/Inf".into(),
            ));
        }
        self.frame = snap.frame;
        self.time = snap.time;
        self.particles = snap.particles.clone();
        self.u = snap.u.clone();
        self.v = snap.v.clone();
        self.w = snap.w.clone();
        self.pressure = snap.pressure.clone();
        self.fluid = snap.fluid.clone();
        // Massas de face são recomputadas no próximo P2G; zera para não deixar estado velho.
        self.mu.fill(0.0);
        self.mv.fill(0.0);
        self.mw.fill(0.0);
        Ok(())
    }
}

// ================================================================== testes

#[cfg(test)]
mod tests {
    use super::*;

    fn dt_padrao() -> f32 {
        1.0 / 24.0
    }

    /// Configuração pequena e rápida: 16×16×16, 800 partículas no terço inferior.
    fn cfg_teste() -> LiquidConfig {
        LiquidConfig {
            origin: [0.0, 0.0, 0.0],
            size: [2.0, 2.0, 2.0],
            nx: 16,
            ny: 16,
            nz: 16,
            fps: 24.0,
            particle_count: 800,
            seed: 42,
            liquid_min: [0.25, 0.25, 0.25],
            liquid_max: [1.75, 1.75, 0.9],
            flip_ratio: 0.95,
            gravity: [0.0, 0.0, -9.81],
            substeps: 4,
            cfl: 2.0,
            pressure_max_iter: 120,
            pressure_tol: 1e-4,
            boundary: LiquidBoundary::FreeSurface,
            damping: 0.0,
            viscosity: 0.0,
        }
    }

    fn tudo_finito(sim: &LiquidSim) -> bool {
        let f = sim.fields();
        f.u.iter().all(|v| v.is_finite())
            && f.v.iter().all(|v| v.is_finite())
            && f.w.iter().all(|v| v.is_finite())
            && f.pressure.iter().all(|v| v.is_finite())
            && sim.particles().iter().all(|p| {
                p.position.iter().all(|v| v.is_finite()) && p.velocity.iter().all(|v| v.is_finite())
            })
    }

    fn dentro_do_dominio(sim: &LiquidSim) -> bool {
        let (lo, hi) = sim.bounds();
        sim.particles()
            .iter()
            .all(|p| (0..3).all(|a| p.position[a] >= lo[a] && p.position[a] <= hi[a]))
    }

    fn bit_eq(a: f32, b: f32) -> bool {
        a.to_bits() == b.to_bits()
    }

    fn hashes_iguais(a: &LiquidSim, b: &LiquidSim) -> bool {
        let (pa, pb) = (a.particles(), b.particles());
        if pa.len() != pb.len() {
            return false;
        }
        for (x, y) in pa.iter().zip(pb.iter()) {
            for d in 0..3 {
                if !bit_eq(x.position[d], y.position[d]) || !bit_eq(x.velocity[d], y.velocity[d]) {
                    return false;
                }
            }
        }
        let (fa, fb) = (a.fields(), b.fields());
        fa.u.iter().zip(fb.u.iter()).all(|(x, y)| bit_eq(*x, *y))
            && fa.v.iter().zip(fb.v.iter()).all(|(x, y)| bit_eq(*x, *y))
            && fa.w.iter().zip(fb.w.iter()).all(|(x, y)| bit_eq(*x, *y))
            && fa
                .pressure
                .iter()
                .zip(fb.pressure.iter())
                .all(|(x, y)| bit_eq(*x, *y))
            && fa.fluid == fb.fluid
    }

    fn hash_estado(sim: &LiquidSim) -> u64 {
        // FNV-1a 64 sobre bits de posições/velocidades + campos MAC.
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let push = |h: &mut u64, bits: u32| {
            for byte in bits.to_le_bytes() {
                *h ^= byte as u64;
                *h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        for p in sim.particles() {
            for d in 0..3 {
                push(&mut h, p.position[d].to_bits());
                push(&mut h, p.velocity[d].to_bits());
            }
        }
        let f = sim.fields();
        for arr in [f.u, f.v, f.w, f.pressure] {
            for v in arr {
                push(&mut h, v.to_bits());
            }
        }
        for &m in f.fluid {
            push(&mut h, m as u32);
        }
        h
    }

    // ---------------------------------------------------------------- configuração

    #[test]
    fn config_padrao_e_validacao() {
        let c = LiquidConfig::default();
        assert!(c.validate().is_ok());
        assert!(LiquidSim::new(c.clone()).is_ok());
        assert_eq!(c.boundary, LiquidBoundary::FreeSurface);
        assert_eq!(c.flip_ratio, 0.95);
        assert_eq!(c.gravity, [0.0, 0.0, -9.81]);

        let invalidas: Vec<(&str, LiquidConfig)> = vec![
            ("nx zero", {
                let mut x = c.clone();
                x.nx = 0;
                x
            }),
            ("ny 1", {
                let mut x = c.clone();
                x.ny = 1;
                x
            }),
            ("size zero", {
                let mut x = c.clone();
                x.size[2] = 0.0;
                x
            }),
            ("size nan", {
                let mut x = c.clone();
                x.size[0] = f32::NAN;
                x
            }),
            ("fps zero", {
                let mut x = c.clone();
                x.fps = 0.0;
                x
            }),
            ("particle_count zero", {
                let mut x = c.clone();
                x.particle_count = 0;
                x
            }),
            ("flip_ratio > 1", {
                let mut x = c.clone();
                x.flip_ratio = 1.2;
                x
            }),
            ("flip_ratio nan", {
                let mut x = c.clone();
                x.flip_ratio = f32::NAN;
                x
            }),
            ("gravity nan", {
                let mut x = c.clone();
                x.gravity[2] = f32::NAN;
                x
            }),
            ("liquid_min >= liquid_max", {
                let mut x = c.clone();
                x.liquid_min[1] = x.liquid_max[1];
                x
            }),
            ("liquid fora do domínio", {
                let mut x = c.clone();
                x.liquid_max[0] = 3.0;
                x
            }),
            ("liquid abaixo do domínio", {
                let mut x = c.clone();
                x.liquid_min[2] = -0.5;
                x
            }),
            ("substeps zero", {
                let mut x = c.clone();
                x.substeps = 0;
                x
            }),
            ("cfl zero", {
                let mut x = c.clone();
                x.cfl = 0.0;
                x
            }),
            ("pressure_max_iter zero", {
                let mut x = c.clone();
                x.pressure_max_iter = 0;
                x
            }),
            ("pressure_tol zero", {
                let mut x = c.clone();
                x.pressure_tol = 0.0;
                x
            }),
            ("damping negativo", {
                let mut x = c.clone();
                x.damping = -0.1;
                x
            }),
            ("viscosity negativo", {
                let mut x = c.clone();
                x.viscosity = -1.0;
                x
            }),
        ];
        for (nome, cfg) in invalidas {
            assert!(
                matches!(cfg.validate(), Err(LiquidError::InvalidConfig(_))),
                "config inválida aceita: {nome}"
            );
            assert!(
                matches!(LiquidSim::new(cfg), Err(LiquidError::InvalidConfig(_))),
                "new aceitou config inválida: {nome}"
            );
        }
        assert_eq!(
            LiquidError::InvalidDt(0.0).to_string(),
            "dt inválido: 0 (precisa ser finito e maior que zero)"
        );
    }

    #[test]
    fn dt_invalido_e_rejeitado() {
        let mut sim = LiquidSim::new(cfg_teste()).unwrap();
        for bad in [0.0f32, -1.0, f32::NAN, f32::INFINITY] {
            assert!(matches!(sim.step(bad), Err(LiquidError::InvalidDt(_))));
            assert!(matches!(
                sim.project_velocity(bad),
                Err(LiquidError::InvalidDt(_))
            ));
        }
        assert_eq!(sim.frame(), 0);
        assert_eq!(sim.time(), 0.0);
    }

    // ---------------------------------------------------------------- partículas iniciais

    #[test]
    fn particulas_iniciais_dentro_do_dominio_e_deterministicas() {
        let cfg = cfg_teste();
        let a = LiquidSim::new(cfg.clone()).unwrap();
        let b = LiquidSim::new(cfg.clone()).unwrap();
        assert_eq!(a.particle_count(), cfg.particle_count);
        assert_eq!(a.particles().len(), cfg.particle_count);
        assert!(dentro_do_dominio(&a));
        let (lo, hi) = a.bounds();
        for p in a.particles() {
            assert!(p.position.iter().all(|v| v.is_finite()));
            assert_eq!(p.velocity, [0.0; 3]);
            for ax in 0..3 {
                assert!(p.position[ax] >= cfg.liquid_min[ax].min(lo[ax]));
                assert!(p.position[ax] <= cfg.liquid_max[ax].max(hi[ax]));
                // Como a caixa de líquido está dentro do domínio, a posição fica na caixa.
                assert!(p.position[ax] >= cfg.liquid_min[ax] - 1e-6);
                assert!(p.position[ax] <= cfg.liquid_max[ax] + 1e-6);
            }
        }
        assert!(hashes_iguais(&a, &b));

        // Sementes diferentes produzem posições diferentes.
        let mut cfg2 = cfg.clone();
        cfg2.seed = cfg.seed + 1;
        let c = LiquidSim::new(cfg2).unwrap();
        let alguma_diferenca = a
            .particles()
            .iter()
            .zip(c.particles().iter())
            .any(|(x, y)| x.position != y.position);
        assert!(alguma_diferenca);
    }

    #[test]
    fn contagem_conservada_e_sem_nan_apos_passos() {
        let mut sim = LiquidSim::new(cfg_teste()).unwrap();
        let n = sim.particle_count();
        for i in 0..12 {
            let r = sim.step(dt_padrao()).unwrap();
            assert_eq!(r.frame, i + 1);
            assert!(r.substeps >= 1);
            assert_eq!(sim.particle_count(), n);
            assert_eq!(sim.particles().len(), n);
            assert!(tudo_finito(&sim), "NaN/Inf no passo {i}");
            assert!(dentro_do_dominio(&sim), "partícula fora no passo {i}");
            let s = sim.stats();
            assert_eq!(s.particle_count, n);
            assert!(s.kinetic_energy.is_finite() && s.kinetic_energy >= 0.0);
            assert!(s.divergence_rms.is_finite());
            assert!(s.max_speed.is_finite());
        }
        assert!((sim.time() - 12.0 * dt_padrao()).abs() < 1e-5);
        assert_eq!(sim.frame(), 12);
        assert!((sim.frame_dt() - 1.0 / 24.0).abs() < 1e-7);
    }

    #[test]
    fn gravidade_acelera_para_baixo_quando_livre() {
        let mut cfg = cfg_teste();
        cfg.gravity = [0.0, 0.0, -9.81];
        cfg.liquid_min = [0.5, 0.5, 1.2];
        cfg.liquid_max = [1.5, 1.5, 1.8];
        cfg.particle_count = 400;
        cfg.flip_ratio = 0.95;
        cfg.damping = 0.0;
        cfg.boundary = LiquidBoundary::FreeSurface;
        let mut sim = LiquidSim::new(cfg).unwrap();
        let z0 = sim.stats().centroid[2];
        let dt = 1.0 / 60.0;
        for _ in 0..3 {
            sim.step(dt).unwrap();
        }
        let s3 = sim.stats();
        let vz3: f32 = sim.particles().iter().map(|p| p.velocity[2]).sum::<f32>()
            / sim.particle_count() as f32;
        assert!(s3.centroid[2] < z0, "centroide não desceu");
        assert!(vz3 < -0.2, "velocidade média z não ficou negativa: {vz3}");
        for _ in 0..3 {
            sim.step(dt).unwrap();
        }
        let s6 = sim.stats();
        let vz6: f32 = sim.particles().iter().map(|p| p.velocity[2]).sum::<f32>()
            / sim.particle_count() as f32;
        assert!(s6.centroid[2] < s3.centroid[2]);
        assert!(vz6 < vz3, "não acelerou: vz3={vz3}, vz6={vz6}");
        // Em queda livre aproximada: vz ≈ -g·t (t = 0,1 s ⇒ ≈ -0,98 m/s).
        assert!(vz6 < -0.5 && vz6 > -1.5, "vz fora do esperado: {vz6}");
        assert!(s6.kinetic_energy > s3.kinetic_energy);
        assert!(tudo_finito(&sim) && dentro_do_dominio(&sim));
    }

    #[test]
    fn caixa_fechada_liquido_em_repouso_nao_cai_nem_explode() {
        let mut cfg = cfg_teste();
        cfg.liquid_min = [0.15, 0.15, 0.1];
        cfg.liquid_max = [1.85, 1.85, 0.8];
        cfg.particle_count = 1200;
        cfg.boundary = LiquidBoundary::FreeSurface;
        cfg.flip_ratio = 0.95;
        cfg.damping = 0.05;
        let mut sim = LiquidSim::new(cfg).unwrap();
        let s0 = sim.stats();
        let mut max_ke = 0.0f64;
        let mut p_max_abs = 0.0f32;
        for _ in 0..20 {
            sim.step(dt_padrao()).unwrap();
            assert!(tudo_finito(&sim));
            let s = sim.stats();
            assert!(s.kinetic_energy.is_finite());
            max_ke = max_ke.max(s.kinetic_energy);
            for &p in sim.fields().pressure {
                p_max_abs = p_max_abs.max(p.abs());
            }
        }
        let s = sim.stats();
        assert!(dentro_do_dominio(&sim));
        assert!(
            s.centroid[2] > 0.15,
            "líquido caiu demais: {}",
            s.centroid[2]
        );
        assert!(
            (s.centroid[2] - s0.centroid[2]).abs() < 0.35,
            "centroide deslocou demais: {} -> {}",
            s0.centroid[2],
            s.centroid[2]
        );
        assert!(max_ke < 50.0, "energia explodiu: {max_ke}");
        assert!(s.max_speed < 5.0, "velocidade explodiu: {}", s.max_speed);
        assert!(
            p_max_abs > 1e-3,
            "pressão deveria ser não nula para sustentar o líquido"
        );
    }

    // ---------------------------------------------------------------- determinismo e projeção

    #[test]
    fn determinismo_bit_a_bit() {
        let cfg = cfg_teste();
        let mut a = LiquidSim::new(cfg.clone()).unwrap();
        let mut b = LiquidSim::new(cfg).unwrap();
        for _ in 0..8 {
            let ra = a.step(dt_padrao()).unwrap();
            let rb = b.step(dt_padrao()).unwrap();
            assert_eq!(ra, rb);
        }
        assert!(hashes_iguais(&a, &b));
    }

    #[test]
    fn divergencia_cai_apos_projecao() {
        let mut cfg = cfg_teste();
        cfg.pressure_max_iter = 200;
        cfg.pressure_tol = 1e-5;
        cfg.particle_count = 600;
        let mut sim = LiquidSim::new(cfg).unwrap();
        // Campo de expansão com divergência positiva: v = k·(x - c).
        let centro = [1.0f32, 1.0, 0.575];
        for p in sim.particles_mut() {
            p.velocity = [
                0.8 * (p.position[0] - centro[0]),
                0.8 * (p.position[1] - centro[1]),
                0.4 * (p.position[2] - centro[2]),
            ];
        }
        sim.particle_to_grid();
        assert!(sim.stats().fluid_cells > 0);
        let antes = sim.divergence_rms();
        assert!(antes > 0.05, "divergência inicial pequena demais: {antes}");
        let info = sim.project_velocity(dt_padrao()).unwrap();
        assert!(info.iterations > 0);
        assert!(
            info.residual <= 1e-3,
            "CG não convergiu o suficiente: {:?}",
            info
        );
        let depois = sim.divergence_rms();
        assert!(
            depois < antes * 0.05,
            "divergência não caiu: antes={antes}, depois={depois}"
        );
        assert!(tudo_finito(&sim));
        // Projetar de novo sobre um campo já projetado mantém divergência pequena.
        let antes2 = sim.divergence_rms();
        sim.project_velocity(dt_padrao()).unwrap();
        let depois2 = sim.divergence_rms();
        assert!(depois2 <= antes2 * 0.05 + 1e-4);
    }

    // ---------------------------------------------------------------- PIC vs FLIP, colisões

    #[test]
    fn pic_vs_flip_campos_diferentes_e_estaveis() {
        let mut cfg = cfg_teste();
        cfg.gravity = [0.0, 0.0, -9.81];
        cfg.particle_count = 600;
        cfg.pressure_max_iter = 80;
        cfg.pressure_tol = 1e-3;

        let mut pic = LiquidSim::new(LiquidConfig {
            flip_ratio: 0.0,
            ..cfg.clone()
        })
        .unwrap();
        let mut flip = LiquidSim::new(LiquidConfig {
            flip_ratio: 1.0,
            ..cfg.clone()
        })
        .unwrap();
        // Velocidade inicial espacialmente variável (vórtice suave) para evidenciar a
        // preservação de momento sub-grade do FLIP frente à suavização do PIC.
        for p in pic.particles_mut() {
            let (x, y) = (p.position[0], p.position[1]);
            p.velocity = [-0.6 * (y - 1.0).sin(), 0.6 * (x - 1.0).sin(), 0.2];
        }
        for p in flip.particles_mut() {
            let (x, y) = (p.position[0], p.position[1]);
            p.velocity = [-0.6 * (y - 1.0).sin(), 0.6 * (x - 1.0).sin(), 0.2];
        }
        for _ in 0..6 {
            pic.step(dt_padrao()).unwrap();
            flip.step(dt_padrao()).unwrap();
        }
        assert!(tudo_finito(&pic) && tudo_finito(&flip));
        assert!(dentro_do_dominio(&pic) && dentro_do_dominio(&flip));
        assert!(pic.stats().kinetic_energy.is_finite());
        assert!(flip.stats().kinetic_energy.is_finite());
        assert!(flip.stats().kinetic_energy <= 500.0);
        assert!(pic.stats().kinetic_energy <= 500.0);
        let diferente = !hashes_iguais(&pic, &flip);
        assert!(
            diferente,
            "PIC e FLIP deveriam divergir após passos com vórtice"
        );
        let maior_diff = pic
            .particles()
            .iter()
            .zip(flip.particles().iter())
            .map(|(a, b)| {
                (0..3)
                    .map(|d| {
                        (a.position[d] - b.position[d]).abs()
                            + (a.velocity[d] - b.velocity[d]).abs()
                    })
                    .fold(0.0f32, f32::max)
            })
            .fold(0.0f32, f32::max);
        assert!(
            maior_diff > 1e-4,
            "diferença PIC/FLIP pequena demais: {maior_diff}"
        );
    }

    #[test]
    fn colisao_com_fundo_e_paredes_mantem_posicoes_nos_bounds() {
        let mut cfg = cfg_teste();
        cfg.particle_count = 400;
        cfg.flip_ratio = 0.9;
        cfg.substeps = 8;
        cfg.gravity = [0.0, 0.0, -9.81];
        let mut sim = LiquidSim::new(cfg).unwrap();
        // Empurra todas as partículas para as paredes/bordas em todas as direções.
        for (i, p) in sim.particles_mut().iter_mut().enumerate() {
            let s = if i % 2 == 0 { 1.0 } else { -1.0 };
            p.velocity = [4.0 * s, -3.0 * s, -4.0];
        }
        let (lo, hi) = sim.bounds();
        let mut report = LiquidStepReport {
            frame: 0,
            substeps: 0,
            cfl: 0.0,
            pressure_iterations: 0,
            pressure_residual: 0.0,
        };
        for _ in 0..15 {
            report = sim.step(dt_padrao()).unwrap();
            assert!(tudo_finito(&sim));
            assert!(dentro_do_dominio(&sim));
            for p in sim.particles() {
                for a in 0..3 {
                    assert!(p.position[a] >= lo[a] && p.position[a] <= hi[a]);
                }
            }
        }
        assert!(report.substeps >= 1);
        // Com velocidade alta o CFL deve pedir mais de um subpasso.
        assert!(report.cfl > 0.0);
        assert!(sim.stats().max_speed.is_finite());
        // Pelo menos algumas partículas devem ter encostado perto de alguma parede.
        let perto = sim
            .particles()
            .iter()
            .any(|p| (0..3).any(|a| p.position[a] - lo[a] < 0.02 || hi[a] - p.position[a] < 0.02));
        assert!(perto, "nenhuma partícula chegou perto das paredes");
    }

    // ---------------------------------------------------------------- amostragem/estatísticas

    #[test]
    fn amostragem_de_velocidade_trilinear_finita() {
        let mut sim = LiquidSim::new(cfg_teste()).unwrap();
        // Campo uniforme: depois do P2G, a interpolação nos pontos das partículas reproduz a
        // velocidade constante (valida pesos trilineares casados entre P2G e amostragem).
        for p in sim.particles_mut() {
            p.velocity = [0.5, -0.25, 0.75];
        }
        sim.particle_to_grid();
        for p in sim.particles() {
            let v = sim.sample_velocity(p.position[0], p.position[1], p.position[2]);
            assert!(v.iter().all(|x| x.is_finite()));
            assert!((v[0] - 0.5).abs() < 2e-3, "u amostrado: {}", v[0]);
            assert!((v[1] + 0.25).abs() < 2e-3, "v amostrado: {}", v[1]);
            assert!((v[2] - 0.75).abs() < 2e-3, "w amostrado: {}", v[2]);
        }
        // Pontos dentro, na borda e fora do domínio devem ser finitos.
        let (lo, hi) = sim.bounds();
        for pt in [
            [lo[0], lo[1], lo[2]],
            [hi[0], hi[1], hi[2]],
            [
                0.5 * (lo[0] + hi[0]),
                0.5 * (lo[1] + hi[1]),
                0.5 * (lo[2] + hi[2]),
            ],
            [lo[0] - 5.0, hi[1] + 3.0, f32::NAN],
        ] {
            let v = sim.sample_velocity(pt[0], pt[1], pt[2]);
            assert!(
                v.iter().all(|x| x.is_finite()),
                "amostra não finita: {pt:?}"
            );
        }
        // Após um passo real, amostras em qualquer lugar continuam finitas.
        sim.step(dt_padrao()).unwrap();
        for p in sim.particles() {
            let v = sim.sample_velocity(p.position[0], p.position[1], p.position[2]);
            assert!(v.iter().all(|x| x.is_finite()));
        }
        assert!(tudo_finito(&sim));
    }

    #[test]
    fn estatisticas_basicas() {
        let mut cfg = cfg_teste();
        cfg.particle_count = 200;
        cfg.liquid_min = [0.4, 0.6, 0.2];
        cfg.liquid_max = [1.4, 1.6, 0.7];
        let mut sim = LiquidSim::new(cfg.clone()).unwrap();
        let s0 = sim.stats();
        assert_eq!(s0.particle_count, 200);
        assert!((s0.centroid[0] - 0.9).abs() < 0.1);
        assert!((s0.centroid[1] - 1.1).abs() < 0.1);
        assert!((s0.centroid[2] - 0.45).abs() < 0.1);
        let vol_esperado = 1.0 * 1.0 * 0.5;
        assert!((s0.mass - vol_esperado).abs() < 1e-4, "massa: {}", s0.mass);
        assert!((s0.volume - s0.mass).abs() < 1e-9);
        assert_eq!(s0.kinetic_energy, 0.0);
        assert_eq!(s0.max_speed, 0.0);

        // Energia cinética analítica para velocidade uniforme (1,2,2) ⇒ |v|² = 9.
        for p in sim.particles_mut() {
            p.velocity = [1.0, 2.0, 2.0];
        }
        let s1 = sim.stats();
        assert!((s1.max_speed - 3.0).abs() < 1e-5);
        let ke_esperado = 0.5 * s1.mass * 9.0;
        assert!(
            (s1.kinetic_energy - ke_esperado).abs() < 1e-3,
            "KE {} vs {}",
            s1.kinetic_energy,
            ke_esperado
        );
        sim.step(dt_padrao()).unwrap();
        let s2 = sim.stats();
        assert_eq!(s2.particle_count, 200);
        assert!((s2.mass - s0.mass).abs() < 1e-9);
        assert!(s2.kinetic_energy.is_finite() && s2.divergence_rms.is_finite());
    }

    // ---------------------------------------------------------------- snapshot e regressão

    #[test]
    fn snapshot_roundtrip_e_continuacao_deterministica() {
        let cfg = cfg_teste();
        let mut a = LiquidSim::new(cfg.clone()).unwrap();
        for _ in 0..3 {
            a.step(dt_padrao()).unwrap();
        }
        let snap = a.snapshot();
        // Serializa e desserializa em JSON para exercitar serde.
        let json = serde_json::to_string(&snap).unwrap();
        let snap2: LiquidSnapshot = serde_json::from_str(&json).unwrap();
        assert_eq!(snap, snap2);

        let mut b = LiquidSim::new(cfg).unwrap();
        b.restore_snapshot(&snap2).unwrap();
        assert_eq!(a.frame(), b.frame());
        assert!(hashes_iguais(&a, &b));

        // Continuação idêntica bit a bit após restaurar.
        for _ in 0..3 {
            a.step(dt_padrao()).unwrap();
            b.step(dt_padrao()).unwrap();
        }
        assert!(hashes_iguais(&a, &b));

        // Snapshot com dimensões erradas é rejeitado.
        let mut ruim = snap2.clone();
        ruim.u.pop();
        assert!(matches!(
            b.restore_snapshot(&ruim),
            Err(LiquidError::InvalidSnapshot(_))
        ));
        let mut ruim2 = snap2.clone();
        ruim2.pressure[0] = f32::NAN;
        assert!(matches!(
            b.restore_snapshot(&ruim2),
            Err(LiquidError::InvalidSnapshot(_))
        ));
    }

    #[test]
    fn modo_closed_e_viscosidade_rodam_estaveis() {
        let mut cfg = cfg_teste();
        cfg.boundary = LiquidBoundary::Closed;
        cfg.viscosity = 0.05;
        cfg.damping = 0.02;
        cfg.particle_count = 400;
        cfg.pressure_max_iter = 80;
        let mut sim = LiquidSim::new(cfg).unwrap();
        for p in sim.particles_mut() {
            p.velocity = [0.3, -0.2, 0.1];
        }
        for _ in 0..5 {
            sim.step(dt_padrao()).unwrap();
            assert!(tudo_finito(&sim));
            assert!(dentro_do_dominio(&sim));
        }
        let f = sim.fields();
        assert!(f.fluid.iter().all(|&m| m == 1));
        assert_eq!(sim.stats().fluid_cells, 16 * 16 * 16);
    }

    #[test]
    fn regressao_hash_estatistica() {
        let mut sim = LiquidSim::new(cfg_teste()).unwrap();
        for _ in 0..6 {
            sim.step(dt_padrao()).unwrap();
        }
        let s = sim.stats();
        assert!(s.centroid.iter().all(|v| v.is_finite()));
        assert!(s.kinetic_energy.is_finite() && s.divergence_rms.is_finite());
        // Valor de referência determinístico (bit a bit) para detectar regressões.
        assert_eq!(
            hash_estado(&sim),
            0x84b3_9570_a758_0ad8u64,
            "hash de regressão mudou"
        );
    }
}
