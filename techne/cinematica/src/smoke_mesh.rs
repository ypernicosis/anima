//! Malha de fumaça e domínio adaptativo (Mantaflow-Rust — **M7**).
//! OWNER: artista EFEITOS.
//!
//! Este módulo complementa [`crate::smoke`] (M1–M5) com o que faltava para levar a fumaça até a
//! cena e a exportação:
//!
//! - **Superfície iso** ([`extract_smoke_surface`], [`SurfaceOpts`], [`SmokeMesh`]): extração
//!   determinística por *marching tetrahedra* com decomposição de Kuhn fixa (6 tetraedros por
//!   célula em torno da diagonal principal). A malha é soldada por aresta de grade (sem
//!   `HashMap`: o cache de arestas é um `BTreeMap` e a ordem de vértices/triângulos segue a
//!   varredura `i, j, k`), fechada/limpa nas bordas graças à camada de zeros no contorno do
//!   domínio, com winding consistente orientado para fora (gradiente da densidade) e normais
//!   unitárias calculadas pelo gradiente da densidade (com fallback para a normal das faces).
//!   `step <= 0` usa uma amostra por célula; `step > 0` define o espaçamento em metros; `smooth`
//!   aplica duas passadas de suavização laplaciana (λ = 0,5) e recalcula posições/normais a
//!   partir do campo. Os vértices ficam sempre dentro da caixa do domínio e nenhum valor
//!   não finito sai daqui (entradas não finitas viram zero).
//! - **Conversão e exportação** ([`SmokeMesh::to_mesh`], [`SmokeMesh::to_part`],
//!   [`SmokeMesh::to_obj_string`], [`SmokeMesh::save_obj`]): converte para
//!   [`crate::mesh::Mesh`]/[`crate::mesh::Part`] com um slot de material (padrão
//!   [`DEFAULT_MATERIAL`] = `"smoke_volume"`) e escreve Wavefront `.obj` com `v`, `vn`, `usemtl`
//!   e faces triangulares `v//vn` em coordenadas de mundo (Z-up, metros).
//! - **Domínio adaptativo** ([`adaptive_bounds`], [`crop_config`], [`crop_frame`],
//!   [`crop_smoke`]): calcula a AABB (alinhada às células, com `padding_cells`) das células
//!   ativas (`densidade > threshold` ou `temperatura > threshold`), gera uma [`SmokeConfig`]
//!   recortada (mesmo tamanho de célula, `validate()` ok) e reamostra o frame por trilinear
//!   nos centros das células novas (para recortes alinhados às células, os valores são
//!   preservados exatamente). Campo vazio devolve `None` em [`adaptive_bounds`] e erro claro
//!   (`SmokeError::InvalidConfig`) em [`crop_config`]/[`crop_smoke`].
//!
//! Limitações honestas: a extração usa a densidade como campo escalar (a temperatura fica como
//! atributo opcional por vértice e como critério de atividade no crop); a superfície é fechada
//! no contorno do domínio (camada de zeros), então fumaça que encosta na borda é cortada na
//! borda da caixa; domínios com menos de 2 células por eixo são promovidos a 2 amostras por eixo
//! na extração. Não há VDB nem malha de fogo (fora do escopo desta entrega).

use crate::mesh::{Face, Mesh, Part};
use crate::smoke::{SmokeCache, SmokeConfig, SmokeError, SmokeFrame, MAX_CELLS};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

/// Valor iso padrão da superfície de fumaça.
pub const DEFAULT_ISO: f32 = 0.5;

/// Material padrão usado na conversão para [`Mesh`]/[`Part`] e na exportação OBJ.
pub const DEFAULT_MATERIAL: &str = "smoke_volume";

/// Nome padrão do objeto OBJ gerado.
pub const DEFAULT_OBJECT_NAME: &str = "smoke";

// ================================================================== opções e saída

/// Opções da extração da superfície iso de fumaça.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceOpts {
    /// Valor iso da densidade (padrão [`DEFAULT_ISO`] = `0.5`).
    pub iso: f32,
    /// Espaçamento entre amostras em metros. `0.0` (padrão) usa uma amostra por célula
    /// (espaçamento = tamanho da célula em cada eixo). Valores positivos reamostram o campo numa
    /// grade regular com esse passo (mínimo de 2 intervalos por eixo).
    pub step: f32,
    /// Aplica duas passadas de suavização laplaciana nos vértices (padrão `false`).
    pub smooth: bool,
    /// Preenche `density` e `temperature` por vértice (padrão `true`).
    pub vertex_fields: bool,
}

impl Default for SurfaceOpts {
    fn default() -> Self {
        SurfaceOpts {
            iso: DEFAULT_ISO,
            step: 0.0,
            smooth: false,
            vertex_fields: true,
        }
    }
}

impl SurfaceOpts {
    /// Ajusta o valor iso (construtor fluente).
    pub fn with_iso(mut self, iso: f32) -> Self {
        self.iso = iso;
        self
    }

    /// Ajusta o passo de amostragem em metros (`<= 0` = uma amostra por célula).
    pub fn with_step(mut self, step: f32) -> Self {
        self.step = step;
        self
    }

    /// Liga/desliga a suavização laplaciana.
    pub fn with_smooth(mut self, smooth: bool) -> Self {
        self.smooth = smooth;
        self
    }

    /// Valida as opções; devolve [`SmokeError::InvalidConfig`] se `iso`/`step` não forem finitos
    /// ou se `step` for negativo.
    pub fn validate(&self) -> Result<(), SmokeError> {
        if !self.iso.is_finite() {
            return Err(SmokeError::InvalidConfig(format!(
                "SurfaceOpts::iso precisa ser finito (recebido {})",
                self.iso
            )));
        }
        if !self.step.is_finite() || self.step < 0.0 {
            return Err(SmokeError::InvalidConfig(format!(
                "SurfaceOpts::step precisa ser finito e >= 0 (recebido {})",
                self.step
            )));
        }
        Ok(())
    }
}

/// Malha de superfície de fumaça extraída de um frame (coordenadas de mundo, Z-up, metros).
///
/// `positions`, `normals` (e opcionalmente `density`/`temperature`) têm o mesmo comprimento;
/// `indices` é uma lista plana de triângulos (3 índices por triângulo, winding anti-horário visto
/// de fora, normal geométrica alinhada com `normals`). `bounds` é `(min, max)` em metros, ou
/// `([0,0,0], [0,0,0])` se a malha estiver vazia.
#[derive(Clone, Debug, PartialEq)]
pub struct SmokeMesh {
    /// Posições dos vértices em coordenadas de mundo (`[x, y, z]`, metros).
    pub positions: Vec<[f32; 3]>,
    /// Normais unitárias orientadas para fora (gradiente da densidade invertido).
    pub normals: Vec<[f32; 3]>,
    /// Densidade amostrada em cada vértice (vazio se `SurfaceOpts::vertex_fields == false`).
    pub density: Vec<f32>,
    /// Temperatura amostrada em cada vértice (vazio se `vertex_fields == false` ou sem dados).
    pub temperature: Vec<f32>,
    /// Índices dos triângulos (`indices.len()` é múltiplo de 3).
    pub indices: Vec<u32>,
    /// AABB da malha em coordenadas de mundo `(min, max)`.
    pub bounds: ([f32; 3], [f32; 3]),
    /// Valor iso usado na extração.
    pub iso: f32,
}

/// Alias de compatibilidade para [`SmokeMesh`].
pub type SmokeSurface = SmokeMesh;

impl SmokeMesh {
    /// `true` se a malha não tem triângulos.
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// Número de vértices.
    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    /// Número de triângulos.
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Normal geométrica (não normalizada) do triângulo `tri`; zero se `tri` for inválido.
    pub fn triangle_normal(&self, tri: usize) -> [f32; 3] {
        let base = tri * 3;
        if base + 2 >= self.indices.len() {
            return [0.0; 3];
        }
        let a = self.indices[base] as usize;
        let b = self.indices[base + 1] as usize;
        let c = self.indices[base + 2] as usize;
        if a >= self.positions.len() || b >= self.positions.len() || c >= self.positions.len() {
            return [0.0; 3];
        }
        face_cross(self.positions[a], self.positions[b], self.positions[c])
    }

    /// Converte a superfície para [`crate::mesh::Mesh`] com um único slot de material. Faces
    /// triangulares, `smooth = true`, `rnd = 0.5` e UV planar normalizado pelas bounds.
    pub fn to_mesh(&self, material: &str) -> Mesh {
        let slot = material_name(material);
        let mut faces = Vec::with_capacity(self.triangle_count());
        let (lo, hi) = self.bounds;
        let span = [
            (hi[0] - lo[0]).max(1e-6),
            (hi[1] - lo[1]).max(1e-6),
            (hi[2] - lo[2]).max(1e-6),
        ];
        let uv_of = |p: [f32; 3]| -> [f32; 2] {
            [
                ((p[0] - lo[0]) / span[0]).clamp(0.0, 1.0),
                ((p[2] - lo[2]) / span[2]).clamp(0.0, 1.0),
            ]
        };
        for tri in self.indices.chunks_exact(3) {
            let (a, b, c) = (tri[0], tri[1], tri[2]);
            let (ai, bi, ci) = (a as usize, b as usize, c as usize);
            if ai >= self.positions.len()
                || bi >= self.positions.len()
                || ci >= self.positions.len()
            {
                continue;
            }
            faces.push(Face {
                v: vec![a, b, c],
                uv: vec![
                    uv_of(self.positions[ai]),
                    uv_of(self.positions[bi]),
                    uv_of(self.positions[ci]),
                ],
                mat: 0,
                rnd: 0.5,
                smooth: true,
            });
        }
        Mesh {
            verts: self.positions.clone(),
            faces,
            slots: vec![slot.to_string()],
        }
    }

    /// Converte a superfície para [`crate::mesh::Part`] com nome e material dados.
    pub fn to_part(&self, name: &str, material: &str) -> Part {
        Part {
            name: name.to_string(),
            mesh: self.to_mesh(material),
            rnd: 0.5,
        }
    }

    /// Exporta a superfície para Wavefront `.obj` como string (coordenadas de mundo, Z-up,
    /// metros; `v`, `vn`, `usemtl`, `s 1` e faces `v//vn`). Malha vazia gera um OBJ válido sem
    /// faces.
    pub fn to_obj_string(&self, material: &str) -> String {
        let slot = material_name(material);
        let mut out =
            String::with_capacity(128 + self.positions.len() * 56 + self.indices.len() * 18);
        let _ = writeln!(
            out,
            "# cinematica — malha de fumaça (iso {:.4}; eixos da engine: +Z para cima, metros)",
            self.iso
        );
        let _ = writeln!(out, "o {DEFAULT_OBJECT_NAME}");
        for p in &self.positions {
            let _ = writeln!(out, "v {:.6} {:.6} {:.6}", p[0], p[1], p[2]);
        }
        for n in &self.normals {
            let _ = writeln!(out, "vn {:.6} {:.6} {:.6}", n[0], n[1], n[2]);
        }
        let _ = writeln!(out, "usemtl {slot}");
        let _ = writeln!(out, "s 1");
        for tri in self.indices.chunks_exact(3) {
            let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if a >= self.positions.len() || b >= self.positions.len() || c >= self.positions.len() {
                continue;
            }
            let n_count = self.normals.len();
            if n_count == self.positions.len() {
                let _ = writeln!(
                    out,
                    "f {}//{} {}//{} {}//{}",
                    a + 1,
                    a + 1,
                    b + 1,
                    b + 1,
                    c + 1,
                    c + 1
                );
            } else {
                let _ = writeln!(out, "f {} {} {}", a + 1, b + 1, c + 1);
            }
        }
        out
    }

    /// Salva a superfície em `.obj` no caminho dado (helper de arquivo). Devolve
    /// [`SmokeError::Io`] com o caminho e a mensagem do sistema em caso de falha.
    pub fn save_obj(&self, path: impl AsRef<Path>, material: &str) -> Result<(), SmokeError> {
        save_smoke_obj(self, path, material)
    }
}

fn material_name(material: &str) -> &str {
    let m = material.trim();
    if m.is_empty() {
        DEFAULT_MATERIAL
    } else {
        m
    }
}

/// Exporta uma [`SmokeMesh`] para string Wavefront `.obj` (equivalente a
/// [`SmokeMesh::to_obj_string`]).
pub fn smoke_mesh_to_obj_string(mesh: &SmokeMesh, material: &str) -> String {
    mesh.to_obj_string(material)
}

/// Salva uma [`SmokeMesh`] em `.obj` (equivalente a [`SmokeMesh::save_obj`]).
pub fn save_smoke_obj(
    mesh: &SmokeMesh,
    path: impl AsRef<Path>,
    material: &str,
) -> Result<(), SmokeError> {
    let path = path.as_ref();
    let text = mesh.to_obj_string(material);
    fs::write(path, text.as_bytes()).map_err(|e| SmokeError::Io {
        path: path.display().to_string(),
        message: e.to_string(),
    })
}

// ================================================================== utilidades vetoriais

#[inline]
fn face_cross(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ]
}

#[inline]
fn normalize3(v: [f32; 3]) -> Option<[f32; 3]> {
    let l2 = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if !l2.is_finite() || l2 <= 1e-24 {
        return None;
    }
    let l = l2.sqrt();
    if !l.is_finite() || l <= 1e-12 {
        return None;
    }
    let n = [v[0] / l, v[1] / l, v[2] / l];
    if n.iter().all(|c| c.is_finite()) {
        Some(n)
    } else {
        None
    }
}

// ================================================================== amostragem do frame

/// Amostrador trilinear da densidade/temperatura no centro das células (mesma semântica de
/// `SmokeFields::sample_*`/`SmokeCache::frame_*`: fora da caixa vale zero).
#[derive(Clone, Copy)]
struct FieldGrid<'a> {
    density: &'a [f32],
    temperature: &'a [f32],
    nx: usize,
    ny: usize,
    nz: usize,
    origin: [f32; 3],
    size: [f32; 3],
    dx: f32,
    dy: f32,
    dz: f32,
}

impl<'a> FieldGrid<'a> {
    fn new(frame: &'a SmokeFrame, config: &SmokeConfig) -> Self {
        let nx = config.nx.max(1);
        let ny = config.ny.max(1);
        let nz = config.nz.max(1);
        FieldGrid {
            density: &frame.density,
            temperature: &frame.temperature,
            nx,
            ny,
            nz,
            origin: config.origin,
            size: config.size,
            dx: config.size[0] / nx as f32,
            dy: config.size[1] / ny as f32,
            dz: config.size[2] / nz as f32,
        }
    }

    #[inline]
    fn cell_coords(&self, x: f32, y: f32, z: f32) -> Option<[f32; 3]> {
        if !x.is_finite() || !y.is_finite() || !z.is_finite() {
            return None;
        }
        if x < self.origin[0]
            || x > self.origin[0] + self.size[0]
            || y < self.origin[1]
            || y > self.origin[1] + self.size[1]
            || z < self.origin[2]
            || z > self.origin[2] + self.size[2]
        {
            return None;
        }
        Some([
            ((x - self.origin[0]) / self.dx - 0.5).clamp(0.0, (self.nx - 1) as f32),
            ((y - self.origin[1]) / self.dy - 0.5).clamp(0.0, (self.ny - 1) as f32),
            ((z - self.origin[2]) / self.dz - 0.5).clamp(0.0, (self.nz - 1) as f32),
        ])
    }

    #[inline]
    fn sample(&self, values: &[f32], x: f32, y: f32, z: f32) -> f32 {
        let cells = self
            .nx
            .checked_mul(self.ny)
            .and_then(|v| v.checked_mul(self.nz))
            .unwrap_or(0);
        if cells == 0 || values.len() < cells {
            return 0.0;
        }
        let Some(g) = self.cell_coords(x, y, z) else {
            return 0.0;
        };
        trilinear(values, self.nx, self.ny, self.nz, g[0], g[1], g[2])
    }

    #[inline]
    fn density_at(&self, x: f32, y: f32, z: f32) -> f32 {
        self.sample(self.density, x, y, z)
    }

    #[inline]
    fn temperature_at(&self, x: f32, y: f32, z: f32) -> f32 {
        if self.temperature.is_empty() {
            0.0
        } else {
            self.sample(self.temperature, x, y, z)
        }
    }

    /// Gradiente da densidade por diferenças centrais (metros⁻¹); finito por construção.
    fn density_gradient(&self, p: [f32; 3], eps: f32) -> [f32; 3] {
        let e = eps.max(1e-6);
        let gx = (self.density_at(p[0] + e, p[1], p[2]) - self.density_at(p[0] - e, p[1], p[2]))
            / (2.0 * e);
        let gy = (self.density_at(p[0], p[1] + e, p[2]) - self.density_at(p[0], p[1] - e, p[2]))
            / (2.0 * e);
        let gz = (self.density_at(p[0], p[1], p[2] + e) - self.density_at(p[0], p[1], p[2] - e))
            / (2.0 * e);
        let g = [gx, gy, gz];
        if g.iter().all(|v| v.is_finite()) {
            g
        } else {
            [0.0; 3]
        }
    }
}

#[inline]
fn finite_or_zero(v: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

/// Interpolação trilinear em campo indexado `(i·d1 + j)·d2 + k`, com coordenadas limitadas.
fn trilinear(f: &[f32], d0: usize, d1: usize, d2: usize, g0: f32, g1: f32, g2: f32) -> f32 {
    let d0 = d0.max(1);
    let d1 = d1.max(1);
    let d2 = d2.max(1);
    if f.len() < d0 * d1 * d2 {
        return 0.0;
    }
    let x = g0.clamp(0.0, (d0 - 1) as f32);
    let y = g1.clamp(0.0, (d1 - 1) as f32);
    let z = g2.clamp(0.0, (d2 - 1) as f32);
    let x0 = (x.floor() as usize).min(d0 - 1);
    let y0 = (y.floor() as usize).min(d1 - 1);
    let z0 = (z.floor() as usize).min(d2 - 1);
    let x1 = (x0 + 1).min(d0 - 1);
    let y1 = (y0 + 1).min(d1 - 1);
    let z1 = (z0 + 1).min(d2 - 1);
    let tx = x - x0 as f32;
    let ty = y - y0 as f32;
    let tz = z - z0 as f32;
    let at = |i: usize, j: usize, k: usize| -> f32 { finite_or_zero(f[(i * d1 + j) * d2 + k]) };
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let c00 = lerp(at(x0, y0, z0), at(x1, y0, z0), tx);
    let c10 = lerp(at(x0, y1, z0), at(x1, y1, z0), tx);
    let c01 = lerp(at(x0, y0, z1), at(x1, y0, z1), tx);
    let c11 = lerp(at(x0, y1, z1), at(x1, y1, z1), tx);
    let out = lerp(lerp(c00, c10, ty), lerp(c01, c11, ty), tz);
    finite_or_zero(out)
}

// ================================================================== extração iso (marching tetrahedra)

/// Cache determinístico de vértices por aresta de grade (`BTreeMap`; ordem de inserção segue a
/// varredura determinística dos cubos/tetraedros).
struct EdgeCache {
    map: BTreeMap<u64, u32>,
    positions: Vec<[f32; 3]>,
}

impl EdgeCache {
    fn new() -> Self {
        EdgeCache {
            map: BTreeMap::new(),
            positions: Vec::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn vertex(
        &mut self,
        node_a: u32,
        node_b: u32,
        pa: [f32; 3],
        pb: [f32; 3],
        va: f32,
        vb: f32,
        iso: f32,
    ) -> u32 {
        let (lo, hi, plo, phi, vlo, vhi) = if node_a <= node_b {
            (node_a, node_b, pa, pb, va, vb)
        } else {
            (node_b, node_a, pb, pa, vb, va)
        };
        let key = ((lo as u64) << 32) | hi as u64;
        if let Some(&idx) = self.map.get(&key) {
            return idx;
        }
        let denom = vhi - vlo;
        let mut t = if denom.is_finite() && denom.abs() > 1e-20 {
            ((iso - vlo) / denom).clamp(0.0, 1.0)
        } else {
            0.5
        };
        if !t.is_finite() {
            t = 0.5;
        }
        let mut p = [
            plo[0] + (phi[0] - plo[0]) * t,
            plo[1] + (phi[1] - plo[1]) * t,
            plo[2] + (phi[2] - plo[2]) * t,
        ];
        for (c, fallback) in p.iter_mut().zip(plo.iter()) {
            if !c.is_finite() {
                *c = *fallback;
            }
        }
        let idx = self.positions.len() as u32;
        self.positions.push(p);
        self.map.insert(key, idx);
        idx
    }
}

#[inline]
fn crossing(
    cache: &mut EdgeCache,
    nodes: &[u32; 8],
    pos: &[[f32; 3]; 8],
    vals: &[f32; 8],
    a: usize,
    b: usize,
    iso: f32,
) -> u32 {
    cache.vertex(nodes[a], nodes[b], pos[a], pos[b], vals[a], vals[b], iso)
}

/// Extrai a superfície iso `opts.iso` da densidade de `frame` dentro do domínio de `config`.
///
/// - A grade de amostragem cobre `[origin, origin + size]`; nós no contorno do domínio valem
///   zero (camada de padding), garantindo superfície fechada e vértices dentro do domínio.
/// - `opts.step <= 0` usa `nx/ny/nz` intervalos (um por célula); `step > 0` usa
///   `ceil(size / step)` intervalos por eixo (mínimo 2), limitado por [`MAX_CELLS`].
/// - A saída é determinística e livre de NaN/Inf; campo vazio devolve [`SmokeMesh`] vazia
///   (sem erro).
///
/// Retorna [`SmokeError::InvalidConfig`] para `config`/`opts` inválidos ou grade absurda, e
/// [`SmokeError::InvalidCache`] se os vetores do frame não casarem com as dimensões.
pub fn extract_smoke_surface(
    frame: &SmokeFrame,
    config: &SmokeConfig,
    opts: &SurfaceOpts,
) -> Result<SmokeMesh, SmokeError> {
    config.validate()?;
    opts.validate()?;

    let cells = config
        .nx
        .checked_mul(config.ny)
        .and_then(|v| v.checked_mul(config.nz))
        .ok_or_else(|| {
            SmokeError::InvalidConfig("resolução nx·ny·nz estourou usize".to_string())
        })?;
    if frame.density.len() != cells {
        return Err(SmokeError::InvalidCache(format!(
            "frame {} tem {} valores de densidade, esperado {cells} ({}×{}×{})",
            frame.frame,
            frame.density.len(),
            config.nx,
            config.ny,
            config.nz
        )));
    }
    if !frame.temperature.is_empty() && frame.temperature.len() != cells {
        return Err(SmokeError::InvalidCache(format!(
            "frame {} tem {} valores de temperatura, esperado {cells} ou 0",
            frame.frame,
            frame.temperature.len()
        )));
    }
    for (nome, valores) in [("fuel", &frame.fuel), ("burn", &frame.burn)] {
        if !valores.is_empty() && valores.len() != cells {
            return Err(SmokeError::InvalidCache(format!(
                "frame {} tem {} valores de {nome}, esperado {cells} ou 0",
                frame.frame,
                valores.len()
            )));
        }
    }

    // Resolução da grade de amostragem (intervalos por eixo).
    let ns = |size: f32, dim: usize, step: f32| -> Result<usize, SmokeError> {
        if step > 0.0 {
            let raw = (size / step).ceil();
            if !raw.is_finite() || raw > (MAX_CELLS as f32) {
                return Err(SmokeError::InvalidConfig(format!(
                    "SurfaceOpts::step = {step} gera resolução absurda para tamanho {size}"
                )));
            }
            Ok((raw as usize).max(2))
        } else {
            Ok(dim.max(2))
        }
    };
    let nsx = ns(config.size[0], config.nx, opts.step)?;
    let nsy = ns(config.size[1], config.ny, opts.step)?;
    let nsz = ns(config.size[2], config.nz, opts.step)?;
    let cubes = nsx
        .checked_mul(nsy)
        .and_then(|v| v.checked_mul(nsz))
        .ok_or_else(|| SmokeError::InvalidConfig("grade de extração estourou usize".to_string()))?;
    if cubes > MAX_CELLS {
        return Err(SmokeError::InvalidConfig(format!(
            "grade de extração {nsx}×{nsy}×{nsz} = {cubes} células excede o máximo de {MAX_CELLS}"
        )));
    }
    let nx1 = nsx + 1;
    let ny1 = nsy + 1;
    let nz1 = nsz + 1;
    let node_count = nx1
        .checked_mul(ny1)
        .and_then(|v| v.checked_mul(nz1))
        .ok_or_else(|| {
            SmokeError::InvalidConfig("número de nós de extração estourou usize".to_string())
        })?;
    if node_count > u32::MAX as usize {
        return Err(SmokeError::InvalidConfig(
            "número de nós de extração excede u32".to_string(),
        ));
    }

    let hx = config.size[0] / nsx as f32;
    let hy = config.size[1] / nsy as f32;
    let hz = config.size[2] / nsz as f32;
    let [ox, oy, oz] = config.origin;
    let grid = FieldGrid::new(frame, config);
    let iso = opts.iso;

    let node_id = |i: usize, j: usize, k: usize| -> usize { (i * ny1 + j) * nz1 + k };
    let mut vals = vec![0.0f32; node_count];
    for i in 0..nx1 {
        for j in 0..ny1 {
            for k in 0..nz1 {
                let idx = node_id(i, j, k);
                // Camada de zeros no contorno do domínio: superfície sempre fechada.
                if i == 0 || i == nsx || j == 0 || j == nsy || k == 0 || k == nsz {
                    vals[idx] = 0.0;
                    continue;
                }
                let x = ox + i as f32 * hx;
                let y = oy + j as f32 * hy;
                let z = oz + k as f32 * hz;
                vals[idx] = finite_or_zero(grid.density_at(x, y, z));
            }
        }
    }

    // Kuhn: 6 tetraedros em torno da diagonal 000–111 (conforme em faces compartilhadas).
    const TETS: [[usize; 4]; 6] = [
        [0, 1, 3, 7],
        [0, 1, 5, 7],
        [0, 2, 3, 7],
        [0, 2, 6, 7],
        [0, 4, 5, 7],
        [0, 4, 6, 7],
    ];

    let mut ec = EdgeCache::new();
    let mut raw_tris: Vec<[u32; 3]> = Vec::new();

    for i in 0..nsx {
        for j in 0..nsy {
            for k in 0..nsz {
                let mut nodes = [0u32; 8];
                let mut cvals = [0.0f32; 8];
                let mut any_in = false;
                let mut any_out = false;
                for c in 0..8 {
                    let di = c & 1;
                    let dj = (c >> 1) & 1;
                    let dk = (c >> 2) & 1;
                    let nid = node_id(i + di, j + dj, k + dk);
                    nodes[c] = nid as u32;
                    let v = finite_or_zero(vals[nid]);
                    cvals[c] = v;
                    if v > iso {
                        any_in = true;
                    } else {
                        any_out = true;
                    }
                }
                if !(any_in && any_out) {
                    continue;
                }
                let x0 = ox + i as f32 * hx;
                let y0 = oy + j as f32 * hy;
                let z0 = oz + k as f32 * hz;
                let mut cpos = [[0.0f32; 3]; 8];
                for (c, p) in cpos.iter_mut().enumerate() {
                    *p = [
                        x0 + (c & 1) as f32 * hx,
                        y0 + ((c >> 1) & 1) as f32 * hy,
                        z0 + ((c >> 2) & 1) as f32 * hz,
                    ];
                }

                for tet in &TETS {
                    let tv = [cvals[tet[0]], cvals[tet[1]], cvals[tet[2]], cvals[tet[3]]];
                    let mut ins = [0usize; 4];
                    let mut outs = [0usize; 4];
                    let mut n_in = 0usize;
                    let mut n_out = 0usize;
                    for (m, &v) in tv.iter().enumerate() {
                        if v > iso {
                            ins[n_in] = m;
                            n_in += 1;
                        } else {
                            outs[n_out] = m;
                            n_out += 1;
                        }
                    }
                    match (n_in, n_out) {
                        (1, 3) => {
                            let a = ins[0];
                            let b = outs[0];
                            let c = outs[1];
                            let d = outs[2];
                            let ab = crossing(&mut ec, &nodes, &cpos, &cvals, tet[a], tet[b], iso);
                            let ac = crossing(&mut ec, &nodes, &cpos, &cvals, tet[a], tet[c], iso);
                            let ad = crossing(&mut ec, &nodes, &cpos, &cvals, tet[a], tet[d], iso);
                            raw_tris.push([ab, ac, ad]);
                        }
                        (3, 1) => {
                            let a = ins[0];
                            let b = ins[1];
                            let c = ins[2];
                            let d = outs[0];
                            let ad = crossing(&mut ec, &nodes, &cpos, &cvals, tet[a], tet[d], iso);
                            let bd = crossing(&mut ec, &nodes, &cpos, &cvals, tet[b], tet[d], iso);
                            let cd = crossing(&mut ec, &nodes, &cpos, &cvals, tet[c], tet[d], iso);
                            raw_tris.push([ad, bd, cd]);
                        }
                        (2, 2) => {
                            let a = ins[0];
                            let b = ins[1];
                            let c = outs[0];
                            let d = outs[1];
                            // Ciclo no grafo do tetraedro: ac -> ad -> bd -> bc.
                            let ac = crossing(&mut ec, &nodes, &cpos, &cvals, tet[a], tet[c], iso);
                            let ad = crossing(&mut ec, &nodes, &cpos, &cvals, tet[a], tet[d], iso);
                            let bd = crossing(&mut ec, &nodes, &cpos, &cvals, tet[b], tet[d], iso);
                            let bc = crossing(&mut ec, &nodes, &cpos, &cvals, tet[b], tet[c], iso);
                            raw_tris.push([ac, ad, bd]);
                            raw_tris.push([ac, bd, bc]);
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    let mut positions = ec.positions;
    let min_cell = grid.dx.min(grid.dy).min(grid.dz);
    let eps = (0.5 * min_cell).max(1e-6);
    let center = [
        config.origin[0] + config.size[0] * 0.5,
        config.origin[1] + config.size[1] * 0.5,
        config.origin[2] + config.size[2] * 0.5,
    ];

    // Orientação consistente: normal geométrica alinhada ao vetor oposto ao gradiente da
    // densidade (para fora da fumaça); fallback radial a partir do centro do domínio.
    let mut indices = Vec::with_capacity(raw_tris.len() * 3);
    for tri in raw_tris {
        let pa = positions[tri[0] as usize];
        let pb = positions[tri[1] as usize];
        let pc = positions[tri[2] as usize];
        let geo = face_cross(pa, pb, pc);
        let centroid = [
            (pa[0] + pb[0] + pc[0]) / 3.0,
            (pa[1] + pb[1] + pc[1]) / 3.0,
            (pa[2] + pb[2] + pc[2]) / 3.0,
        ];
        let grad = grid.density_gradient(centroid, eps);
        let outward = normalize3([-grad[0], -grad[1], -grad[2]]).or_else(|| {
            normalize3([
                centroid[0] - center[0],
                centroid[1] - center[1],
                centroid[2] - center[2],
            ])
        });
        let flip = match outward {
            Some(o) => geo[0] * o[0] + geo[1] * o[1] + geo[2] * o[2] < 0.0,
            None => false,
        };
        if flip {
            indices.push(tri[0]);
            indices.push(tri[2]);
            indices.push(tri[1]);
        } else {
            indices.push(tri[0]);
            indices.push(tri[1]);
            indices.push(tri[2]);
        }
    }

    // Suavização opcional (duas passadas de laplaciana, λ = 0,5).
    if opts.smooth && !positions.is_empty() {
        let n = positions.len();
        let mut adj: Vec<Vec<u32>> = vec![Vec::new(); n];
        for tri in indices.chunks_exact(3) {
            let (a, b, c) = (tri[0], tri[1], tri[2]);
            adj[a as usize].push(b);
            adj[a as usize].push(c);
            adj[b as usize].push(a);
            adj[b as usize].push(c);
            adj[c as usize].push(a);
            adj[c as usize].push(b);
        }
        for list in &mut adj {
            list.sort_unstable();
            list.dedup();
        }
        let lo = [ox, oy, oz];
        let hi = [
            ox + config.size[0],
            oy + config.size[1],
            oz + config.size[2],
        ];
        for _ in 0..2 {
            let mut next = positions.clone();
            for (vi, nbrs) in adj.iter().enumerate() {
                if nbrs.is_empty() {
                    continue;
                }
                let mut acc = [0.0f32; 3];
                for &nb in nbrs {
                    let p = positions[nb as usize];
                    acc[0] += p[0];
                    acc[1] += p[1];
                    acc[2] += p[2];
                }
                let inv = 1.0 / nbrs.len() as f32;
                let p = positions[vi];
                let mut np = [
                    p[0] * 0.5 + acc[0] * inv * 0.5,
                    p[1] * 0.5 + acc[1] * inv * 0.5,
                    p[2] * 0.5 + acc[2] * inv * 0.5,
                ];
                for a in 0..3 {
                    if !np[a].is_finite() {
                        np[a] = p[a];
                    }
                    np[a] = np[a].clamp(lo[a], hi[a]);
                }
                next[vi] = np;
            }
            positions = next;
        }
    }

    // Normais: oposto do gradiente da densidade, com fallback para a normal das faces.
    let n_verts = positions.len();
    let mut fallback_normals = vec![[0.0f32; 3]; n_verts];
    for tri in indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        let fnorm = face_cross(positions[a], positions[b], positions[c]);
        for idx in [a, b, c] {
            for axis in 0..3 {
                fallback_normals[idx][axis] += fnorm[axis];
            }
        }
    }
    let mut normals = Vec::with_capacity(n_verts);
    for (vi, p) in positions.iter().enumerate() {
        let grad = grid.density_gradient(*p, eps);
        let n = normalize3([-grad[0], -grad[1], -grad[2]])
            .or_else(|| normalize3(fallback_normals[vi]))
            .unwrap_or([0.0, 0.0, 1.0]);
        normals.push(n);
    }

    // Campos opcionais por vértice.
    let mut density = Vec::new();
    let mut temperature = Vec::new();
    if opts.vertex_fields {
        density.reserve(n_verts);
        temperature.reserve(n_verts);
        for p in &positions {
            density.push(finite_or_zero(grid.density_at(p[0], p[1], p[2])));
            temperature.push(finite_or_zero(grid.temperature_at(p[0], p[1], p[2])));
        }
    }

    // Bounds da malha (ou zeros se vazia).
    let bounds = if positions.is_empty() {
        ([0.0f32; 3], [0.0f32; 3])
    } else {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for p in &positions {
            for a in 0..3 {
                let v = finite_or_zero(p[a]);
                if v < lo[a] {
                    lo[a] = v;
                }
                if v > hi[a] {
                    hi[a] = v;
                }
            }
        }
        (lo, hi)
    };

    Ok(SmokeMesh {
        positions,
        normals,
        density,
        temperature,
        indices,
        bounds,
        iso,
    })
}

/// Extrai a superfície iso de um frame do [`SmokeCache`] (busca pelo número `frame`).
///
/// Devolve [`SmokeError::InvalidCache`] se o frame não existir no cache.
pub fn extract_smoke_surface_from_cache(
    cache: &SmokeCache,
    frame: u32,
    opts: &SurfaceOpts,
) -> Result<SmokeMesh, SmokeError> {
    let fr = cache.get(frame).ok_or_else(|| {
        SmokeError::InvalidCache(format!("frame {frame} não existe no cache de fumaça"))
    })?;
    extract_smoke_surface(fr, cache.config(), opts)
}

// ================================================================== domínio adaptativo

/// Calcula os índices (inclusivos) das células ativas com padding, já limitados à grade.
/// Célula ativa = `density > threshold` ou `temperature > threshold` (valores não finitos são
/// ignorados). Devolve `None` se a configuração/frame forem inválidos ou se não houver célula
/// ativa.
fn active_cell_bounds(
    frame: &SmokeFrame,
    config: &SmokeConfig,
    threshold: f32,
    padding_cells: usize,
) -> Option<([usize; 3], [usize; 3])> {
    if !threshold.is_finite() || config.validate().is_err() {
        return None;
    }
    let nx = config.nx;
    let ny = config.ny;
    let nz = config.nz;
    if nx == 0 || ny == 0 || nz == 0 {
        return None;
    }
    let cells = nx.checked_mul(ny).and_then(|v| v.checked_mul(nz))?;
    if frame.density.len() != cells {
        return None;
    }
    if !frame.temperature.is_empty() && frame.temperature.len() != cells {
        return None;
    }
    if !frame.fuel.is_empty() && frame.fuel.len() != cells {
        return None;
    }
    if !frame.burn.is_empty() && frame.burn.len() != cells {
        return None;
    }
    let has_temp = !frame.temperature.is_empty();
    let mut found = false;
    let mut min_i = nx;
    let mut max_i = 0usize;
    let mut min_j = ny;
    let mut max_j = 0usize;
    let mut min_k = nz;
    let mut max_k = 0usize;
    for i in 0..nx {
        for j in 0..ny {
            for k in 0..nz {
                let idx = (i * ny + j) * nz + k;
                let d = frame.density[idx];
                let t = if has_temp {
                    frame.temperature[idx]
                } else {
                    0.0
                };
                let active = (d.is_finite() && d > threshold) || (t.is_finite() && t > threshold);
                if active {
                    found = true;
                    if i < min_i {
                        min_i = i;
                    }
                    if i > max_i {
                        max_i = i;
                    }
                    if j < min_j {
                        min_j = j;
                    }
                    if j > max_j {
                        max_j = j;
                    }
                    if k < min_k {
                        min_k = k;
                    }
                    if k > max_k {
                        max_k = k;
                    }
                }
            }
        }
    }
    if !found {
        return None;
    }
    let lo = [
        min_i.saturating_sub(padding_cells),
        min_j.saturating_sub(padding_cells),
        min_k.saturating_sub(padding_cells),
    ];
    let hi = [
        max_i.saturating_add(padding_cells).min(nx - 1),
        max_j.saturating_add(padding_cells).min(ny - 1),
        max_k.saturating_add(padding_cells).min(nz - 1),
    ];
    Some((lo, hi))
}

/// AABB em coordenadas de mundo das células ativas de `frame` (`densidade > threshold` ou
/// `temperatura > threshold`), expandida por `padding_cells` células em cada direção e limitada
/// ao domínio de `config`.
///
/// Devolve `None` se o campo estiver vazio, se `threshold` não for finito ou se `frame`/`config`
/// forem inconsistentes.
pub fn adaptive_bounds(
    frame: &SmokeFrame,
    config: &SmokeConfig,
    threshold: f32,
    padding_cells: usize,
) -> Option<([f32; 3], [f32; 3])> {
    let (lo, hi) = active_cell_bounds(frame, config, threshold, padding_cells)?;
    let dx = config.size[0] / config.nx as f32;
    let dy = config.size[1] / config.ny as f32;
    let dz = config.size[2] / config.nz as f32;
    let bmin = [
        config.origin[0] + lo[0] as f32 * dx,
        config.origin[1] + lo[1] as f32 * dy,
        config.origin[2] + lo[2] as f32 * dz,
    ];
    let bmax = [
        config.origin[0] + (hi[0] + 1) as f32 * dx,
        config.origin[1] + (hi[1] + 1) as f32 * dy,
        config.origin[2] + (hi[2] + 1) as f32 * dz,
    ];
    Some((bmin, bmax))
}

/// Igual a [`adaptive_bounds`], mas buscando o frame pelo número no [`SmokeCache`].
pub fn adaptive_cache_bounds(
    cache: &SmokeCache,
    frame: u32,
    threshold: f32,
    padding_cells: usize,
) -> Option<([f32; 3], [f32; 3])> {
    let fr = cache.get(frame)?;
    adaptive_bounds(fr, cache.config(), threshold, padding_cells)
}

/// Cria uma [`SmokeConfig`] recortada para a AABB ativa de `frame` (com `padding_cells`),
/// preservando origem/tamanho em metros e o tamanho de célula original (dimensões reduzidas).
///
/// Se o bbox ativo cobrir todo o domínio, devolve uma cópia exata de `config`. Devolve
/// [`SmokeError::InvalidConfig`] com mensagem clara se o campo estiver vazio (ou parâmetros
/// inválidos) e [`SmokeError::InvalidCache`] se o frame não casar com `config`.
pub fn crop_config(
    config: &SmokeConfig,
    frame: &SmokeFrame,
    threshold: f32,
    padding_cells: usize,
) -> Result<SmokeConfig, SmokeError> {
    config.validate()?;
    let cells = config
        .nx
        .checked_mul(config.ny)
        .and_then(|v| v.checked_mul(config.nz))
        .ok_or_else(|| {
            SmokeError::InvalidConfig("resolução nx·ny·nz estourou usize".to_string())
        })?;
    if frame.density.len() != cells {
        return Err(SmokeError::InvalidCache(format!(
            "frame {} tem {} valores de densidade, esperado {cells}",
            frame.frame,
            frame.density.len()
        )));
    }
    if !frame.temperature.is_empty() && frame.temperature.len() != cells {
        return Err(SmokeError::InvalidCache(format!(
            "frame {} tem {} valores de temperatura, esperado {cells} ou 0",
            frame.frame,
            frame.temperature.len()
        )));
    }
    for (nome, valores) in [("fuel", &frame.fuel), ("burn", &frame.burn)] {
        if !valores.is_empty() && valores.len() != cells {
            return Err(SmokeError::InvalidCache(format!(
                "frame {} tem {} valores de {nome}, esperado {cells} ou 0",
                frame.frame,
                valores.len()
            )));
        }
    }
    if !threshold.is_finite() {
        return Err(SmokeError::InvalidConfig(format!(
            "threshold precisa ser finito (recebido {threshold})"
        )));
    }
    let (lo, hi) = active_cell_bounds(frame, config, threshold, padding_cells).ok_or_else(
        || {
            SmokeError::InvalidConfig(format!(
                "campo vazio: nenhuma célula com densidade ou temperatura > {threshold} para recortar"
            ))
        },
    )?;
    let nx = config.nx;
    let ny = config.ny;
    let nz = config.nz;
    if lo == [0, 0, 0] && hi == [nx - 1, ny - 1, nz - 1] {
        return Ok(config.clone());
    }
    let dx = config.size[0] / nx as f32;
    let dy = config.size[1] / ny as f32;
    let dz = config.size[2] / nz as f32;
    let count_x = hi[0] - lo[0] + 1;
    let count_y = hi[1] - lo[1] + 1;
    let count_z = hi[2] - lo[2] + 1;
    let mut out = config.clone();
    out.origin = [
        config.origin[0] + lo[0] as f32 * dx,
        config.origin[1] + lo[1] as f32 * dy,
        config.origin[2] + lo[2] as f32 * dz,
    ];
    out.size = [
        count_x as f32 * dx,
        count_y as f32 * dy,
        count_z as f32 * dz,
    ];
    out.nx = count_x;
    out.ny = count_y;
    out.nz = count_z;
    out.validate()?;
    Ok(out)
}

/// Reamostra `frame` (definido em `orig_config`) para a grade de `new_config` por interpolação
/// trilinear nos centros das células novas; fora do domínio original vale zero. Quando o recorte
/// está alinhado às células (caso de [`crop_config`]) os valores são preservados exatamente.
/// Mantém `frame`/`time` do frame de entrada e, se presentes, reamostra também `fuel`/`burn`
/// (vetores vazios continuam vazios).
pub fn crop_frame(
    frame: &SmokeFrame,
    orig_config: &SmokeConfig,
    new_config: &SmokeConfig,
) -> Result<SmokeFrame, SmokeError> {
    orig_config.validate()?;
    new_config.validate()?;
    let ocells = orig_config
        .nx
        .checked_mul(orig_config.ny)
        .and_then(|v| v.checked_mul(orig_config.nz))
        .ok_or_else(|| {
            SmokeError::InvalidConfig("resolução original estourou usize".to_string())
        })?;
    if frame.density.len() != ocells {
        return Err(SmokeError::InvalidCache(format!(
            "frame {} tem {} valores de densidade, esperado {ocells}",
            frame.frame,
            frame.density.len()
        )));
    }
    if !frame.temperature.is_empty() && frame.temperature.len() != ocells {
        return Err(SmokeError::InvalidCache(format!(
            "frame {} tem {} valores de temperatura, esperado {ocells} ou 0",
            frame.frame,
            frame.temperature.len()
        )));
    }
    for (nome, valores) in [("fuel", &frame.fuel), ("burn", &frame.burn)] {
        if !valores.is_empty() && valores.len() != ocells {
            return Err(SmokeError::InvalidCache(format!(
                "frame {} tem {} valores de {nome}, esperado {ocells} ou 0",
                frame.frame,
                valores.len()
            )));
        }
    }
    if orig_config == new_config {
        return Ok(frame.clone());
    }
    let ncells = new_config
        .nx
        .checked_mul(new_config.ny)
        .and_then(|v| v.checked_mul(new_config.nz))
        .ok_or_else(|| {
            SmokeError::InvalidConfig("resolução recortada estourou usize".to_string())
        })?;
    let grid = FieldGrid::new(frame, orig_config);
    let dx = new_config.size[0] / new_config.nx as f32;
    let dy = new_config.size[1] / new_config.ny as f32;
    let dz = new_config.size[2] / new_config.nz as f32;
    let mut density = vec![0.0f32; ncells];
    let mut temperature = vec![0.0f32; ncells];
    let mut fuel = if frame.fuel.is_empty() {
        Vec::new()
    } else {
        vec![0.0f32; ncells]
    };
    let mut burn = if frame.burn.is_empty() {
        Vec::new()
    } else {
        vec![0.0f32; ncells]
    };
    for i in 0..new_config.nx {
        for j in 0..new_config.ny {
            for k in 0..new_config.nz {
                let idx = (i * new_config.ny + j) * new_config.nz + k;
                let x = new_config.origin[0] + (i as f32 + 0.5) * dx;
                let y = new_config.origin[1] + (j as f32 + 0.5) * dy;
                let z = new_config.origin[2] + (k as f32 + 0.5) * dz;
                density[idx] = finite_or_zero(grid.density_at(x, y, z));
                temperature[idx] = finite_or_zero(grid.temperature_at(x, y, z));
                if !fuel.is_empty() {
                    fuel[idx] = finite_or_zero(grid.sample(&frame.fuel, x, y, z));
                }
                if !burn.is_empty() {
                    burn[idx] = finite_or_zero(grid.sample(&frame.burn, x, y, z));
                }
            }
        }
    }
    Ok(SmokeFrame {
        frame: frame.frame,
        time: frame.time,
        density,
        temperature,
        fuel,
        burn,
    })
}

/// Recorta `frame` para a AABB ativa (com `padding_cells`): devolve a [`SmokeConfig`] nova
/// (mesmo tamanho de célula) e o [`SmokeFrame`] reamostrado, prontos para simular/renderizar/
/// extrair superfície. Devolve erro claro se o campo estiver vazio.
pub fn crop_smoke(
    frame: &SmokeFrame,
    config: &SmokeConfig,
    threshold: f32,
    padding_cells: usize,
) -> Result<(SmokeConfig, SmokeFrame), SmokeError> {
    let new_config = crop_config(config, frame, threshold, padding_cells)?;
    let new_frame = crop_frame(frame, config, &new_config)?;
    Ok((new_config, new_frame))
}

// ================================================================== testes

#[cfg(test)]
mod tests {
    use super::*;
    use crate::smoke::{SmokeCache, SmokeSim};
    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    static CONTADOR_TEMP: AtomicU32 = AtomicU32::new(0);

    fn temp_obj_path(nome: &str) -> PathBuf {
        let n = CONTADOR_TEMP.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "cinematica_smoke_mesh_{}_{}_{}.obj",
            std::process::id(),
            nome,
            n
        ))
    }

    fn config_esfera() -> SmokeConfig {
        let mut c = SmokeConfig::default();
        c.origin = [-1.0, -1.0, -1.0];
        c.size = [2.0, 2.0, 2.0];
        c.nx = 16;
        c.ny = 16;
        c.nz = 16;
        c
    }

    fn centro_celula(cfg: &SmokeConfig, i: usize, j: usize, k: usize) -> [f32; 3] {
        let dx = cfg.size[0] / cfg.nx as f32;
        let dy = cfg.size[1] / cfg.ny as f32;
        let dz = cfg.size[2] / cfg.nz as f32;
        [
            cfg.origin[0] + (i as f32 + 0.5) * dx,
            cfg.origin[1] + (j as f32 + 0.5) * dy,
            cfg.origin[2] + (k as f32 + 0.5) * dz,
        ]
    }

    fn frame_esfera(cfg: &SmokeConfig, sigma: f32) -> SmokeFrame {
        let cells = cfg.nx * cfg.ny * cfg.nz;
        let mut density = vec![0.0f32; cells];
        let mut temperature = vec![0.0f32; cells];
        for i in 0..cfg.nx {
            for j in 0..cfg.ny {
                for k in 0..cfg.nz {
                    let p = centro_celula(cfg, i, j, k);
                    let r2 = p[0] * p[0] + p[1] * p[1] + p[2] * p[2];
                    let d = (-r2 / (sigma * sigma)).exp();
                    let idx = (i * cfg.ny + j) * cfg.nz + k;
                    density[idx] = d;
                    temperature[idx] = d * 0.8;
                }
            }
        }
        SmokeFrame {
            frame: 0,
            time: 0.0,
            density,
            temperature,
            fuel: Vec::new(),
            burn: Vec::new(),
        }
    }

    fn frame_vazio(cfg: &SmokeConfig) -> SmokeFrame {
        let cells = cfg.nx * cfg.ny * cfg.nz;
        SmokeFrame {
            frame: 0,
            time: 0.0,
            density: vec![0.0; cells],
            temperature: vec![0.0; cells],
            fuel: Vec::new(),
            burn: Vec::new(),
        }
    }

    /// Verifica que toda aresta não direcionada é compartilhada por exatamente 2 triângulos e
    /// que o winding é consistente (cada aresta dirigida a->b aparece o mesmo número de vezes
    /// que b->a).
    fn malha_fechada_e_consistente(mesh: &SmokeMesh) -> bool {
        if mesh.indices.len() % 3 != 0 || mesh.indices.is_empty() {
            return false;
        }
        let mut undirected: BTreeMap<(u32, u32), usize> = BTreeMap::new();
        let mut directed: BTreeMap<(u32, u32), usize> = BTreeMap::new();
        for tri in mesh.indices.chunks_exact(3) {
            let (a, b, c) = (tri[0], tri[1], tri[2]);
            if a == b || b == c || c == a {
                return false;
            }
            if a as usize >= mesh.positions.len()
                || b as usize >= mesh.positions.len()
                || c as usize >= mesh.positions.len()
            {
                return false;
            }
            for (u, v) in [(a, b), (b, c), (c, a)] {
                let key = if u < v { (u, v) } else { (v, u) };
                *undirected.entry(key).or_insert(0) += 1;
                *directed.entry((u, v)).or_insert(0) += 1;
            }
        }
        if undirected.values().any(|&n| n != 2) {
            return false;
        }
        for ((u, v), &n) in &directed {
            if directed.get(&(*v, *u)).copied().unwrap_or(0) != n {
                return false;
            }
        }
        true
    }

    fn tudo_finito(mesh: &SmokeMesh) -> bool {
        mesh.positions
            .iter()
            .all(|p| p.iter().all(|v| v.is_finite()))
            && mesh.normals.iter().all(|n| n.iter().all(|v| v.is_finite()))
            && mesh.density.iter().all(|v| v.is_finite())
            && mesh.temperature.iter().all(|v| v.is_finite())
            && mesh.bounds.0.iter().all(|v| v.is_finite())
            && mesh.bounds.1.iter().all(|v| v.is_finite())
    }

    #[test]
    fn esfera_sintetica_fechada_winding_e_normais_para_fora() {
        let cfg = config_esfera();
        let frame = frame_esfera(&cfg, 0.45);
        let opts = SurfaceOpts::default();
        let mesh = extract_smoke_surface(&frame, &cfg, &opts).unwrap();

        assert!(mesh.triangle_count() > 0, "esfera deve gerar triângulos");
        assert_eq!(mesh.vertex_count() > 0, true);
        assert_eq!(mesh.indices.len() % 3, 0);
        assert_eq!(mesh.positions.len(), mesh.normals.len());
        assert_eq!(mesh.positions.len(), mesh.density.len());
        assert_eq!(mesh.positions.len(), mesh.temperature.len());
        assert!(tudo_finito(&mesh));
        assert!(malha_fechada_e_consistente(&mesh));

        // Bounds dentro do domínio.
        let (dlo, dhi) = (
            [cfg.origin[0], cfg.origin[1], cfg.origin[2]],
            [
                cfg.origin[0] + cfg.size[0],
                cfg.origin[1] + cfg.size[1],
                cfg.origin[2] + cfg.size[2],
            ],
        );
        for p in &mesh.positions {
            for a in 0..3 {
                assert!(p[a] >= dlo[a] - 1e-5 && p[a] <= dhi[a] + 1e-5, "{p:?}");
            }
        }
        for a in 0..3 {
            assert!(mesh.bounds.0[a] >= dlo[a] - 1e-5);
            assert!(mesh.bounds.1[a] <= dhi[a] + 1e-5);
            assert!(mesh.bounds.0[a] < mesh.bounds.1[a]);
        }

        // Normais unitárias e para fora do centro (0,0,0); winding com normal geométrica
        // apontando para fora.
        for (p, n) in mesh.positions.iter().zip(mesh.normals.iter()) {
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            assert!(
                (l - 1.0).abs() < 1e-4,
                "normal não unitária: {n:?} (|n|={l})"
            );
            let radial = p[0] * n[0] + p[1] * n[1] + p[2] * n[2];
            assert!(radial > 0.0, "normal não aponta para fora em {p:?}: {n:?}");
            let r = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
            assert!(
                (radial / r.max(1e-9) - 1.0).abs() < 0.15,
                "normal fora do radial"
            );
        }
        for tri in 0..mesh.triangle_count() {
            let base = tri * 3;
            let pa = mesh.positions[mesh.indices[base] as usize];
            let pb = mesh.positions[mesh.indices[base + 1] as usize];
            let pc = mesh.positions[mesh.indices[base + 2] as usize];
            let geo = mesh.triangle_normal(tri);
            let c = [
                (pa[0] + pb[0] + pc[0]) / 3.0,
                (pa[1] + pb[1] + pc[1]) / 3.0,
                (pa[2] + pb[2] + pc[2]) / 3.0,
            ];
            let outward = c[0] * geo[0] + c[1] * geo[1] + c[2] * geo[2];
            assert!(outward > 0.0, "triângulo {tri} com winding invertido");
        }

        // Vértices próximos da superfície iso (densidade ~0.5).
        for &d in &mesh.density {
            assert!(
                (d - 0.5).abs() < 0.25,
                "densidade de vértice fora do iso: {d}"
            );
        }
    }

    #[test]
    fn campo_vazio_gera_malha_vazia_e_opcoes_invalidas_erram() {
        let cfg = config_esfera();
        let vazio = frame_vazio(&cfg);
        let mesh = extract_smoke_surface(&vazio, &cfg, &SurfaceOpts::default()).unwrap();
        assert!(mesh.is_empty());
        assert_eq!(mesh.triangle_count(), 0);
        assert_eq!(mesh.vertex_count(), 0);
        assert!(mesh.positions.is_empty());
        assert!(mesh.indices.is_empty());
        assert!(mesh.normals.is_empty());
        assert_eq!(mesh.bounds, ([0.0; 3], [0.0; 3]));

        let frame = frame_esfera(&cfg, 0.45);
        let iso_nan = SurfaceOpts {
            iso: f32::NAN,
            ..Default::default()
        };
        assert!(matches!(
            extract_smoke_surface(&frame, &cfg, &iso_nan),
            Err(SmokeError::InvalidConfig(_))
        ));
        let passo_neg = SurfaceOpts {
            step: -0.1,
            ..Default::default()
        };
        assert!(matches!(
            extract_smoke_surface(&frame, &cfg, &passo_neg),
            Err(SmokeError::InvalidConfig(_))
        ));
        let passo_nan = SurfaceOpts {
            step: f32::NAN,
            ..Default::default()
        };
        assert!(matches!(
            extract_smoke_surface(&frame, &cfg, &passo_nan),
            Err(SmokeError::InvalidConfig(_))
        ));

        // Frame com tamanho incompatível.
        let mut ruim = frame.clone();
        ruim.density.pop();
        assert!(matches!(
            extract_smoke_surface(&ruim, &cfg, &SurfaceOpts::default()),
            Err(SmokeError::InvalidCache(_))
        ));
        let mut cfg_ruim = cfg.clone();
        cfg_ruim.nx = 0;
        assert!(matches!(
            extract_smoke_surface(&frame, &cfg_ruim, &SurfaceOpts::default()),
            Err(SmokeError::InvalidConfig(_))
        ));

        // Iso muito alto não deixa nada.
        let opts = SurfaceOpts::default().with_iso(10.0);
        let mesh = extract_smoke_surface(&frame, &cfg, &opts).unwrap();
        assert!(mesh.is_empty());
    }

    #[test]
    fn extracao_deterministica_step_suavizacao_e_sem_campos() {
        let cfg = config_esfera();
        let frame = frame_esfera(&cfg, 0.45);
        let opts = SurfaceOpts::default();
        let a = extract_smoke_surface(&frame, &cfg, &opts).unwrap();
        let b = extract_smoke_surface(&frame, &cfg, &opts).unwrap();
        assert_eq!(a, b, "duas extrações devem ser idênticas");

        // Passo mais grosso gera menos triângulos, mas ainda superfície fechada.
        let grosso = extract_smoke_surface(
            &frame,
            &cfg,
            &SurfaceOpts {
                step: 0.25,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(grosso.triangle_count() > 0);
        assert!(grosso.triangle_count() < a.triangle_count());
        assert!(malha_fechada_e_consistente(&grosso));
        assert!(tudo_finito(&grosso));

        // Suavização: mesma topologia, posições mudam e continuam dentro do domínio.
        let suave = extract_smoke_surface(
            &frame,
            &cfg,
            &SurfaceOpts {
                smooth: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(suave.indices, a.indices);
        assert_ne!(suave.positions, a.positions);
        assert_eq!(suave.triangle_count(), a.triangle_count());
        assert!(tudo_finito(&suave));
        assert!(malha_fechada_e_consistente(&suave));
        for p in &suave.positions {
            for x in p {
                assert!(*x >= -1.0 - 1e-5 && *x <= 1.0 + 1e-5);
            }
        }
        // Determinismo também com suavização.
        let suave_b = extract_smoke_surface(
            &frame,
            &cfg,
            &SurfaceOpts {
                smooth: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(suave, suave_b);

        // Sem campos por vértice.
        let sem_campos = extract_smoke_surface(
            &frame,
            &cfg,
            &SurfaceOpts {
                vertex_fields: false,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(sem_campos.indices, a.indices);
        assert!(sem_campos.density.is_empty());
        assert!(sem_campos.temperature.is_empty());
        assert_eq!(sem_campos.positions, a.positions);
    }

    #[test]
    fn extracao_de_cache_e_frame_ausente() {
        let cfg = config_esfera();
        let sim = SmokeSim::new(cfg.clone()).unwrap();
        let mut cache = SmokeCache::new(&sim);
        let mut frame = frame_esfera(&cfg, 0.45);
        frame.frame = 7;
        cache.push(frame.clone()).unwrap();
        let opts = SurfaceOpts::default();
        let do_cache = extract_smoke_surface_from_cache(&cache, 7, &opts).unwrap();
        let direto = extract_smoke_surface(&frame, &cfg, &opts).unwrap();
        assert_eq!(do_cache, direto);
        assert!(matches!(
            extract_smoke_surface_from_cache(&cache, 99, &opts),
            Err(SmokeError::InvalidCache(_))
        ));
    }

    #[test]
    fn conversao_mesh_part_e_exportacao_obj() {
        let cfg = config_esfera();
        let frame = frame_esfera(&cfg, 0.45);
        let mesh = extract_smoke_surface(&frame, &cfg, &SurfaceOpts::default()).unwrap();
        assert!(!mesh.is_empty());

        let m = mesh.to_mesh("steam");
        assert_eq!(m.verts, mesh.positions);
        assert_eq!(m.faces.len(), mesh.triangle_count());
        assert_eq!(m.ntris(), mesh.triangle_count());
        assert_eq!(m.slots, vec!["steam".to_string()]);
        for f in &m.faces {
            assert_eq!(f.v.len(), 3);
            assert_eq!(f.uv.len(), 3);
            assert_eq!(f.mat, 0);
            assert!(f.smooth);
            assert!(f.v.iter().all(|&i| (i as usize) < m.verts.len()));
            assert!(f.uv.iter().all(|uv| uv.iter().all(|v| v.is_finite())));
        }
        // Material vazio cai no padrão.
        assert_eq!(mesh.to_mesh("  ").slots, vec![DEFAULT_MATERIAL.to_string()]);

        let part = mesh.to_part("fumaca_teste", "smoke_volume");
        assert_eq!(part.name, "fumaca_teste");
        assert_eq!(part.mesh.slots, vec!["smoke_volume".to_string()]);
        assert!(part.rnd.is_finite() && (0.0..=1.0).contains(&part.rnd));

        let obj = mesh.to_obj_string("smoke_volume");
        assert!(obj.contains("# cinematica"));
        assert!(obj.contains("o smoke"));
        assert!(obj.contains("usemtl smoke_volume"));
        let v_lines = obj.lines().filter(|l| l.starts_with("v ")).count();
        let vn_lines = obj.lines().filter(|l| l.starts_with("vn ")).count();
        let f_lines = obj.lines().filter(|l| l.starts_with("f ")).count();
        assert_eq!(v_lines, mesh.vertex_count());
        assert_eq!(vn_lines, mesh.vertex_count());
        assert_eq!(f_lines, mesh.triangle_count());
        for line in obj.lines() {
            assert!(!line.contains("NaN") && !line.contains("inf"));
        }
        assert_eq!(
            smoke_mesh_to_obj_string(&mesh, "x"),
            mesh.to_obj_string("x")
        );

        let path = temp_obj_path("export");
        let _ = fs::remove_file(&path);
        mesh.save_obj(&path, "smoke_volume").unwrap();
        let lido = fs::read_to_string(&path).unwrap();
        assert_eq!(lido, obj);
        let _ = fs::remove_file(&path);
        save_smoke_obj(&mesh, &path, "smoke_volume").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), obj);
        let _ = fs::remove_file(&path);

        // Caminho inválido vira SmokeError::Io claro.
        let bad = PathBuf::from("/dev/null/nao_pode_ser_diretorio/x.obj");
        assert!(matches!(
            mesh.save_obj(&bad, "smoke_volume"),
            Err(SmokeError::Io { .. })
        ));

        // Malha vazia exporta OBJ válido sem faces.
        let vazio = SmokeMesh {
            positions: Vec::new(),
            normals: Vec::new(),
            density: Vec::new(),
            temperature: Vec::new(),
            indices: Vec::new(),
            bounds: ([0.0; 3], [0.0; 3]),
            iso: 0.5,
        };
        let obj_vazio = vazio.to_obj_string(DEFAULT_MATERIAL);
        assert!(obj_vazio.contains("o smoke"));
        assert_eq!(obj_vazio.lines().filter(|l| l.starts_with("f ")).count(), 0);
        assert_eq!(vazio.to_mesh(DEFAULT_MATERIAL).faces.len(), 0);
    }

    #[test]
    fn adaptive_bounds_padding_e_crop_conservam_densidade() {
        let mut cfg = SmokeConfig::default();
        cfg.origin = [0.0, 0.0, 0.0];
        cfg.size = [10.0, 10.0, 10.0];
        cfg.nx = 20;
        cfg.ny = 20;
        cfg.nz = 20;
        assert!(cfg.validate().is_ok());
        let cells = cfg.nx * cfg.ny * cfg.nz;
        let mut density = vec![0.0f32; cells];
        let mut temperature = vec![0.0f32; cells];
        let mut fuel = vec![0.0f32; cells];
        let mut burn = vec![0.0f32; cells];
        // Nuvem só no canto: i 2..=5, j 3..=6, k 4..=7.
        for i in 2..=5 {
            for j in 3..=6 {
                for k in 4..=7 {
                    let idx = (i * cfg.ny + j) * cfg.nz + k;
                    density[idx] = 1.0;
                    temperature[idx] = 0.25;
                    fuel[idx] = 0.5;
                    burn[idx] = 0.25;
                }
            }
        }
        let frame = SmokeFrame {
            frame: 3,
            time: 0.125,
            density,
            temperature,
            fuel,
            burn,
        };

        let (lo0, hi0) = adaptive_bounds(&frame, &cfg, 0.1, 0).unwrap();
        // i=2..=5 -> x [1.0, 3.0]; j=3..=6 -> y [1.5, 3.5]; k=4..=7 -> z [2.0, 4.0].
        let esperado_lo = [1.0f32, 1.5, 2.0];
        let esperado_hi = [3.0f32, 3.5, 4.0];
        for a in 0..3 {
            assert!((lo0[a] - esperado_lo[a]).abs() < 1e-6, "{lo0:?}");
            assert!((hi0[a] - esperado_hi[a]).abs() < 1e-6, "{hi0:?}");
        }
        let (lo1, hi1) = adaptive_bounds(&frame, &cfg, 0.1, 1).unwrap();
        let esperado_lo1 = [0.5f32, 1.0, 1.5];
        let esperado_hi1 = [3.5f32, 4.0, 4.5];
        for a in 0..3 {
            assert!((lo1[a] - esperado_lo1[a]).abs() < 1e-6, "{lo1:?}");
            assert!((hi1[a] - esperado_hi1[a]).abs() < 1e-6, "{hi1:?}");
        }
        // Padding gigante limita ao domínio.
        let (lo_big, hi_big) = adaptive_bounds(&frame, &cfg, 0.1, 9999).unwrap();
        assert_eq!(lo_big, [0.0, 0.0, 0.0]);
        assert_eq!(hi_big, [10.0, 10.0, 10.0]);

        // Crop sem padding: 4×4×4 células, origem [1.0, 1.5, 2.0], tamanho [2,2,2].
        let new_cfg = crop_config(&cfg, &frame, 0.1, 0).unwrap();
        assert_eq!((new_cfg.nx, new_cfg.ny, new_cfg.nz), (4, 4, 4));
        assert!(new_cfg.validate().is_ok());
        for a in 0..3 {
            assert!((new_cfg.origin[a] - esperado_lo[a]).abs() < 1e-6);
            assert!((new_cfg.size[a] - (esperado_hi[a] - esperado_lo[a])).abs() < 1e-6);
        }
        let new_frame = crop_frame(&frame, &cfg, &new_cfg).unwrap();
        assert_eq!(new_frame.frame, frame.frame);
        assert_eq!(new_frame.time, frame.time);
        assert_eq!(new_frame.density.len(), 4 * 4 * 4);
        assert_eq!(new_frame.temperature.len(), 4 * 4 * 4);
        assert_eq!(new_frame.fuel.len(), 4 * 4 * 4);
        assert_eq!(new_frame.burn.len(), 4 * 4 * 4);
        // Todas as células recortadas são 1.0 (bbox exato da nuvem).
        assert!(new_frame.density.iter().all(|&d| (d - 1.0).abs() < 1e-5));
        assert!(new_frame
            .temperature
            .iter()
            .all(|&t| (t - 0.25).abs() < 1e-5));
        assert!(new_frame.fuel.iter().all(|&v| (v - 0.5).abs() < 1e-5));
        assert!(new_frame.burn.iter().all(|&v| (v - 0.25).abs() < 1e-5));

        // Conservação da massa (Σ densidade · volume da célula) e da soma de densidades.
        let sum_orig: f32 = frame.density.iter().sum();
        let sum_new: f32 = new_frame.density.iter().sum();
        assert!((sum_orig - sum_new).abs() < 1e-4, "{sum_orig} vs {sum_new}");
        let vol_orig = (10.0f32 / 20.0).powi(3);
        let vol_new = (new_cfg.size[0] / new_cfg.nx as f32)
            * (new_cfg.size[1] / new_cfg.ny as f32)
            * (new_cfg.size[2] / new_cfg.nz as f32);
        let mass_orig: f32 = frame.density.iter().map(|&d| d * vol_orig).sum();
        let mass_new: f32 = new_frame.density.iter().map(|&d| d * vol_new).sum();
        assert!(
            (mass_orig - mass_new).abs() < 1e-4,
            "{mass_orig} vs {mass_new}"
        );

        // Crop com padding=1: 6×6×6, borda zerada, interior conserva a nuvem.
        let new_cfg1 = crop_config(&cfg, &frame, 0.1, 1).unwrap();
        assert_eq!((new_cfg1.nx, new_cfg1.ny, new_cfg1.nz), (6, 6, 6));
        assert!(new_cfg1.validate().is_ok());
        let (cfg_pad, frame_pad) = crop_smoke(&frame, &cfg, 0.1, 1).unwrap();
        assert_eq!(cfg_pad, new_cfg1);
        assert_eq!(frame_pad.density.len(), 6 * 6 * 6);
        let sum_pad: f32 = frame_pad.density.iter().sum();
        assert!((sum_pad - sum_orig).abs() < 1e-4);
        // Camada externa do crop com padding é zero.
        for i in 0..6 {
            for j in 0..6 {
                for k in 0..6 {
                    let idx = (i * 6 + j) * 6 + k;
                    let borda = i == 0 || i == 5 || j == 0 || j == 5 || k == 0 || k == 5;
                    if borda {
                        assert_eq!(frame_pad.density[idx], 0.0, "borda {i},{j},{k}");
                        assert_eq!(frame_pad.temperature[idx], 0.0);
                        assert_eq!(frame_pad.fuel[idx], 0.0);
                        assert_eq!(frame_pad.burn[idx], 0.0);
                    } else {
                        assert!((frame_pad.density[idx] - 1.0).abs() < 1e-5);
                    }
                }
            }
        }

        // Cache: adaptive_cache_bounds busca pelo número do frame.
        let sim = SmokeSim::new(cfg.clone()).unwrap();
        let mut cache = SmokeCache::new(&sim);
        let mut frame_cache = frame.clone();
        frame_cache.frame = 3;
        cache.push(frame_cache).unwrap();
        let (clo, chi) = adaptive_cache_bounds(&cache, 3, 0.1, 0).unwrap();
        assert_eq!(clo, lo0);
        assert_eq!(chi, hi0);
        assert!(adaptive_cache_bounds(&cache, 42, 0.1, 0).is_none());
    }

    #[test]
    fn adaptive_campo_vazio_e_dominio_minimal_e_temperatura() {
        let cfg = config_esfera();
        let vazio = frame_vazio(&cfg);
        assert!(adaptive_bounds(&vazio, &cfg, 0.5, 1).is_none());
        assert!(matches!(
            crop_config(&cfg, &vazio, 0.5, 1),
            Err(SmokeError::InvalidConfig(_))
        ));
        assert!(matches!(
            crop_smoke(&vazio, &cfg, 0.5, 1),
            Err(SmokeError::InvalidConfig(_))
        ));
        let err = crop_config(&cfg, &vazio, 0.5, 1).unwrap_err();
        assert!(err.to_string().contains("vazio"), "{err}");
        assert!(adaptive_bounds(&vazio, &cfg, f32::NAN, 0).is_none());

        // Domínio já mínimo (todas as células ativas): crop devolve a config original.
        let cells = cfg.nx * cfg.ny * cfg.nz;
        let cheio = SmokeFrame {
            frame: 1,
            time: 0.5,
            density: vec![0.75; cells],
            temperature: vec![0.0; cells],
            fuel: Vec::new(),
            burn: Vec::new(),
        };
        let (blo, bhi) = adaptive_bounds(&cheio, &cfg, 0.5, 0).unwrap();
        assert_eq!(blo, cfg.origin);
        assert_eq!(bhi, [1.0, 1.0, 1.0]);
        let cfg_min = crop_config(&cfg, &cheio, 0.5, 0).unwrap();
        assert_eq!(cfg_min, cfg);
        let frame_min = crop_frame(&cheio, &cfg, &cfg_min).unwrap();
        assert_eq!(frame_min.density, cheio.density);
        assert_eq!(frame_min.temperature, cheio.temperature);
        // Padding num domínio cheio também não muda nada (clamp nas bordas).
        let cfg_min_pad = crop_config(&cfg, &cheio, 0.5, 3).unwrap();
        assert_eq!(cfg_min_pad, cfg);

        // Célula ativa só por temperatura também conta.
        let mut temp_apenas = vazio.clone();
        let idx = (5 * cfg.ny + 6) * cfg.nz + 7;
        temp_apenas.temperature[idx] = 2.0;
        let (tlo, thi) = adaptive_bounds(&temp_apenas, &cfg, 0.5, 0).unwrap();
        let p = centro_celula(&cfg, 5, 6, 7);
        let cell = cfg.size[0] / cfg.nx as f32;
        for a in 0..3 {
            assert!((thi[a] - tlo[a] - cell).abs() < 1e-5);
            assert!(tlo[a] < p[a] && p[a] < thi[a]);
        }

        // Frame com densidade incompatível: crop_frame reclama; adaptive_bounds devolve None.
        let mut ruim = cheio.clone();
        ruim.density.pop();
        assert!(adaptive_bounds(&ruim, &cfg, 0.5, 0).is_none());
        assert!(matches!(
            crop_config(&cfg, &ruim, 0.5, 0),
            Err(SmokeError::InvalidCache(_))
        ));
        assert!(matches!(
            crop_frame(&ruim, &cfg, &cfg),
            Err(SmokeError::InvalidCache(_))
        ));
    }

    #[test]
    fn superficie_extraida_do_crop_fica_dentro_do_novo_dominio() {
        let cfg = config_esfera();
        let frame = frame_esfera(&cfg, 0.45);
        let (new_cfg, new_frame) = crop_smoke(&frame, &cfg, 0.05, 2).unwrap();
        assert!(new_cfg.validate().is_ok());
        assert!(new_cfg.nx <= cfg.nx && new_cfg.ny <= cfg.ny && new_cfg.nz <= cfg.nz);
        let mesh = extract_smoke_surface(&new_frame, &new_cfg, &SurfaceOpts::default()).unwrap();
        assert!(mesh.triangle_count() > 0);
        assert!(tudo_finito(&mesh));
        assert!(malha_fechada_e_consistente(&mesh));
        let blo = new_cfg.origin;
        let bhi = [
            new_cfg.origin[0] + new_cfg.size[0],
            new_cfg.origin[1] + new_cfg.size[1],
            new_cfg.origin[2] + new_cfg.size[2],
        ];
        for p in &mesh.positions {
            for a in 0..3 {
                assert!(p[a] >= blo[a] - 1e-5 && p[a] <= bhi[a] + 1e-5);
            }
        }
    }
}
