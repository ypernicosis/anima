//! Mantaflow-Rust **M6** — validação contra referências offline do Mantaflow, invariantes
//! físicas/númericas e benchmarks do solver/render de fumaça.
//!
//! # O que é referência real do Mantaflow
//!
//! As constantes [`MANTAFLOW_GAS_CONTROLADO`] e [`MANTAFLOW_VILLAGE`] foram extraídas **offline**
//! (fora do runtime e dos testes) em 25/12/2026 rodando o Blender **5.3.1** instalado na máquina
//! em modo headless (`blender --background --factory-startup`) com um domínio de gás
//! (`FluidDomainSettings.domain_type = 'GAS'`), emissor elipsoide (`FLOW`/`INFLOW` com
//! `density = 1.0`, `temperature = 1.6`) e cache `UNI` (arquivos `MNT3` comprimidos em gzip:
//! `density_####.uni`, `heat_####.uni`, `vel_####.uni`). O script temporário de captura (fora do
//! repositório) apenas criou a cena, chamou `bpy.ops.fluid.bake_all()`, descomprimiu os quadros e
//! somou os campos da grade:
//!
//! - `mass = Σ density · dx·dy·dz`;
//! - `centroid = Σ (posição · density · dx·dy·dz) / mass`, com `posição` derivada do índice da
//!   célula (`origem + (índice + 0,5)·dimensão/contagem`);
//! - `thermal_energy = Σ heat · dx·dy·dz` (o campo `heat` do cache é a temperatura do gás);
//! - `kinetic_energy` aproximada = `½·Σ |v|² · dx·dy·dz` (soma dos três componentes do cache
//!   `vel`, sem correção de faces MAC);
//! - `max_density` / `max_temperature` = máximos dos campos.
//!
//! Cenários das fixtures (os mesmos parâmetros de física dos presets `SmokeConfig::village`):
//!
//! - [`MANTAFLOW_GAS_CONTROLADO`]: caixa 2×2×2 m centrada na origem, grade 16×16×16, emissor
//!   elipsoide em `(0, 0, -0,4)` com raios `(0,5, 0,5, 0,25)` e velocidade inicial `(0, 0, 1,5)`,
//!   `alpha=0,35`, `beta=1,5`, `vorticity=0,18`, dissolve log `78` a 24 fps, fronteiras abertas,
//!   CFL 4 / máx. 4 subpassos, 6 quadros. É o cenário mais próximo do teste
//!   `referencia_mantaflow_gas_controlado` (que usa a mesma caixa, grade e emissor no solver
//!   Rust, sem ruído *boiling*/flicker/vento/turbulência para isolar o solver).
//! - [`MANTAFLOW_VILLAGE`]: os 3 presets do village (`size` 16×11×18, 13×9×15 e 17×11×14,
//!   `origin = (-2.6, -sy/2, -0.3)`, emissor elipsoide de raio `r` e achatamento Z `0.25` em
//!   `(0, 0, 0.35)`, velocidades `4,2 / 5,0 / 2,6` m/s), resolução máxima 20 no Blender
//!   (grades 18×12×20, 17×12×20 e 20×13×16), 4 quadros, mesmos `alpha/beta/vorticity/dissolve`
//!   e parâmetros de ruído do domínio.
//!
//! # Aproximações e limitações (documentadas, sem tolerância zero)
//!
//! - O solver Rust e o Mantaflow usam discretizações, passos de tempo, emissores e modelos de
//!   ruído diferentes: **não há igualdade bit a bit nem numérica exata** entre eles. As
//!   comparações de [`run_reference_checks`] são de **tendência e ordem de grandeza**, com
//!   tolerâncias multiplicativas/absolutas documentadas abaixo.
//! - O emissor do Rust aplica o portão de ruído *boiling* (`gate ≈ 0..1`, média ~0,2 com
//!   `noise_strength=1.6`), o `flicker` e a relaxação `stiffness`; o inflow do Mantaflow enche o
//!   elipsoide com densidade 1. Isso reduz sistematicamente a massa e a energia térmica do Rust
//!   por um fator de projeto (~4–15× nos presets), absorvido nas tolerâncias de ordem de grandeza
//!   ([`TOL_MASSA_VILLAGE`], [`TOL_TERMICA_VILLAGE`]).
//! - O cenário village do Mantaflow **não** inclui vento, turbulência, flicker nem o ruído
//!   *boiling* do emissor do Rust (o script só configurou os campos de domínio equivalentes).
//!   Por isso o centroide difere na direção do vento e o teste compara o centroide com
//!   tolerância absoluta de [`TOL_CENTROIDE_VILLAGE_M`] metros além da tendência de subida.
//! - A referência do Blender foi lida dos índices do cache `MNT3`; a camada de inflow perto da
//!   borda inferior pode deslocar a coordenada Z em cerca de uma célula (≈0,9 m nos presets),
//!   o que também está coberto pela tolerância de centroide. A energia cinética do Mantaflow é
//!   uma soma aproximada (não MAC) usada só como ordem de grandeza/tendência.
//! - Nenhum teste ou função deste módulo chama Blender, Python ou rede: as fixtures estão
//!   embutidas no código. Os testes rodam em poucos segundos em CPU.
//!
//! # API pública
//!
//! [`run_reference_checks`] devolve um [`ValidationSummary`] com verificações sem `panic`
//! (para UI/CLI); [`run_benchmarks`] mede `step`, `bake_frames` e `render_volume` em dimensões
//! pequenas e típicas sem limites rígidos de tempo; os testes de invariantes cobrem conservação
//! de massa, CFL/estabilidade, projeção de divergência, dissolve/resfriamento exponenciais,
//! determinismo bit a bit de snapshots/cache/render e monotonicidade do empuxo.

use crate::render::Camera;
use crate::smoke::{
    bake_frames, render_volume, Boundaries, SmokeConfig, SmokeError, SmokeFrame, SmokeSim,
    SmokeStats, VolumeRenderOpts,
};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

// ================================================================== fixtures Mantaflow (offline)

/// Versão do Blender usada na captura offline das referências Mantaflow.
pub const MANTAFLOW_BLENDER_VERSION: &str = "5.3.1";

/// Data (UTC) da captura offline das referências Mantaflow.
pub const MANTAFLOW_CAPTURE_DATE: &str = "2026-12-25";

/// Dimensões da grade do cenário Mantaflow controlado (caixa 2×2×2 m).
pub const MANTAFLOW_GAS_DIMS: [usize; 3] = [16, 16, 16];

/// Dimensões das grades dos cenários Mantaflow do village (presets 0, 1 e 2).
pub const MANTAFLOW_VILLAGE_DIMS: [[usize; 3]; 3] = [[18, 12, 20], [17, 12, 20], [20, 13, 16]];

/// Dimensões reduzidas usadas pelo solver Rust nos testes dos presets do village (moderadas,
/// escolhidas para alinhar a camada de células com o disco fino do emissor e manter o teste
/// rápido; ver doc do módulo).
pub const RUST_VILLAGE_DIMS: [[usize; 3]; 3] = [[24, 16, 42], [24, 16, 30], [24, 16, 24]];

/// Estatísticas de um quadro de referência extraído offline do Mantaflow/Blender.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MantaflowFrameRef {
    /// Número do quadro no cache do Blender (1-based).
    pub frame: u32,
    /// Massa total `Σ density · volume da célula`.
    pub mass: f32,
    /// Centroide ponderado pela densidade em metros (ver limitações no doc do módulo).
    pub centroid: [f32; 3],
    /// Energia térmica `Σ heat · volume da célula`.
    pub thermal_energy: f32,
    /// Energia cinética aproximada `½·Σ |v|² · volume da célula`.
    pub kinetic_energy: f32,
    /// Maior densidade no domínio.
    pub max_density: f32,
    /// Maior temperatura (`heat`) no domínio.
    pub max_temperature: f32,
}

/// Referência Mantaflow do gás controlado (2×2×2 m, 16³, 6 quadros, 24 fps).
///
/// Extraída offline do Blender 5.3.1 (cache `UNI`/`MNT3`); ver doc do módulo para o cenário e
/// as limitações. Não depende de Blender/rede em tempo de teste.
pub const MANTAFLOW_GAS_CONTROLADO: [MantaflowFrameRef; 6] = [
    MantaflowFrameRef {
        frame: 1,
        mass: 0.35224,
        centroid: [0.0, 0.0, -0.40168],
        thermal_energy: 0.86377,
        kinetic_energy: 3.28889,
        max_density: 0.98364,
        max_temperature: 1.57947,
    },
    MantaflowFrameRef {
        frame: 2,
        mass: 0.35553,
        centroid: [0.0, 0.0, -0.37624],
        thermal_energy: 0.85078,
        kinetic_energy: 6.82032,
        max_density: 0.95320,
        max_temperature: 1.57947,
    },
    MantaflowFrameRef {
        frame: 3,
        mass: 0.38374,
        centroid: [0.0, 0.0, -0.34980],
        thermal_energy: 0.88110,
        kinetic_energy: 10.79722,
        max_density: 0.94205,
        max_temperature: 1.57947,
    },
    MantaflowFrameRef {
        frame: 4,
        mass: 0.42124,
        centroid: [0.0, 0.0, -0.32258],
        thermal_energy: 0.94111,
        kinetic_energy: 16.49924,
        max_density: 0.94348,
        max_temperature: 1.57947,
    },
    MantaflowFrameRef {
        frame: 5,
        mass: 0.47357,
        centroid: [0.0, 0.0, -0.28964],
        thermal_energy: 1.03420,
        kinetic_energy: 22.83280,
        max_density: 0.93952,
        max_temperature: 1.57947,
    },
    MantaflowFrameRef {
        frame: 6,
        mass: 0.54222,
        centroid: [0.0, 0.0, -0.25675],
        thermal_energy: 1.15058,
        kinetic_energy: 30.68023,
        max_density: 0.95285,
        max_temperature: 1.57947,
    },
];

/// Referências Mantaflow dos 3 presets do village (4 quadros cada, 24 fps).
///
/// Extraídas offline do Blender 5.3.1 (cache `UNI`/`MNT3`) com emissor elipsoide, sem
/// vento/turbulência/flicker/ruído *boiling* (ver doc do módulo). Comparações são de tendência e
/// ordem de grandeza.
pub const MANTAFLOW_VILLAGE: [[MantaflowFrameRef; 4]; 3] = [
    [
        MantaflowFrameRef {
            frame: 1,
            mass: 5.15283,
            centroid: [0.04214, 0.0, 1.05000],
            thermal_energy: 13.89931,
            kinetic_energy: 14.06134,
            max_density: 0.71656,
            max_temperature: 1.57947,
        },
        MantaflowFrameRef {
            frame: 2,
            mass: 5.84117,
            centroid: [0.04219, 0.0, 1.07752],
            thermal_energy: 14.68169,
            kinetic_energy: 33.35575,
            max_density: 0.74137,
            max_temperature: 1.58184,
        },
        MantaflowFrameRef {
            frame: 3,
            mass: 6.68616,
            centroid: [0.04514, 0.0, 1.10953],
            thermal_energy: 15.73815,
            kinetic_energy: 31.61711,
            max_density: 0.76280,
            max_temperature: 1.58237,
        },
        MantaflowFrameRef {
            frame: 4,
            mass: 7.58189,
            centroid: [0.06125, 0.0, 1.14449],
            thermal_energy: 16.95796,
            kinetic_energy: 45.39984,
            max_density: 0.78478,
            max_temperature: 1.58277,
        },
    ],
    [
        MantaflowFrameRef {
            frame: 1,
            mass: 1.81916,
            centroid: [0.04700, 0.0, 0.82500],
            thermal_energy: 5.43523,
            kinetic_energy: 11.46756,
            max_density: 0.71888,
            max_temperature: 1.57947,
        },
        MantaflowFrameRef {
            frame: 2,
            mass: 2.14876,
            centroid: [0.04520, 0.0, 0.85650],
            thermal_energy: 5.86132,
            kinetic_energy: 23.29555,
            max_density: 0.74500,
            max_temperature: 1.58283,
        },
        MantaflowFrameRef {
            frame: 3,
            mass: 2.49113,
            centroid: [0.06087, 0.0, 0.89322],
            thermal_energy: 6.41009,
            kinetic_energy: 23.26856,
            max_density: 0.76594,
            max_temperature: 1.58370,
        },
        MantaflowFrameRef {
            frame: 4,
            mass: 2.87754,
            centroid: [0.07373, 0.0, 0.93295],
            thermal_energy: 7.04176,
            kinetic_energy: 30.72151,
            max_density: 0.78562,
            max_temperature: 1.58424,
        },
    ],
    [
        MantaflowFrameRef {
            frame: 1,
            mass: 7.34273,
            centroid: [0.06066, 0.0, 1.01250],
            thermal_energy: 18.88603,
            kinetic_energy: 7.58129,
            max_density: 0.81348,
            max_temperature: 1.57947,
        },
        MantaflowFrameRef {
            frame: 2,
            mass: 7.94040,
            centroid: [0.06397, 0.0, 1.03003],
            thermal_energy: 19.49112,
            kinetic_energy: 18.69882,
            max_density: 0.81840,
            max_temperature: 1.58098,
        },
        MantaflowFrameRef {
            frame: 3,
            mass: 8.59119,
            centroid: [0.07149, 0.0, 1.05205],
            thermal_energy: 20.31029,
            kinetic_energy: 17.99611,
            max_density: 0.82055,
            max_temperature: 1.58133,
        },
        MantaflowFrameRef {
            frame: 4,
            mass: 9.29633,
            centroid: [0.08201, 0.0, 1.07627],
            thermal_energy: 21.25173,
            kinetic_energy: 26.28177,
            max_density: 0.82162,
            max_temperature: 1.58159,
        },
    ],
];

// ================================================================== tolerâncias documentadas

/// Tolerância multiplicativa (para mais ou para menos) de massa no cenário controlado.
/// O solver Rust sem ruído/flicker fica ~1,3× do Mantaflow; 2,5× cobre diferenças de
/// discretização e arredondamentos sem aceitar zero/explosão.
pub const TOL_MASSA_GAS: f32 = 2.5;

/// Tolerância multiplicativa da energia térmica no cenário controlado (Rust ~0,5–0,6×).
pub const TOL_TERMICA_GAS: f32 = 3.0;

/// Tolerância multiplicativa da energia cinética aproximada no cenário controlado.
/// A soma de velocidade do Mantaflow difere do campo MAC projetado do Rust (~25–45×).
pub const TOL_CINETICA_GAS: f32 = 60.0;

/// Tolerância absoluta (m) do centroide Z no cenário controlado.
pub const TOL_CENTROIDE_GAS_Z: f32 = 0.15;

/// Tolerância absoluta (m) do centroide X/Y no cenário controlado (simetria em torno de 0).
pub const TOL_CENTROIDE_GAS_XY: f32 = 0.10;

/// Tolerância absoluta de temperatura máxima no cenário controlado.
pub const TOL_TEMP_ABS_GAS: f32 = 0.20;

/// Tolerância multiplicativa de densidade máxima no cenário controlado.
pub const TOL_DENSIDADE_GAS: f32 = 1.5;

/// Tolerância multiplicativa de massa nos presets do village. Cobre a ordem de grandeza
/// (fator de projeto do portão *boiling* + `flicker` + resolução; medido ~3,5–9,5×).
pub const TOL_MASSA_VILLAGE: f32 = 15.0;

/// Tolerância multiplicativa da energia térmica nos presets do village (inclui o alvo de
/// temperatura 1,6× sobre o portão; medido ~4–17×).
pub const TOL_TERMICA_VILLAGE: f32 = 30.0;

/// Tolerância multiplicativa da energia cinética aproximada nos presets do village.
pub const TOL_CINETICA_VILLAGE: f32 = 50.0;

/// Tolerância absoluta (m) por eixo do centroide nos presets do village (cobre vento ausente
/// na referência, resolução reduzida e deslocamento de ~1 célula da borda inferior).
pub const TOL_CENTROIDE_VILLAGE_M: f32 = 1.5;

/// Tolerância absoluta de temperatura máxima nos presets do village.
pub const TOL_TEMP_ABS_VILLAGE: f32 = 0.50;

/// Tolerância multiplicativa de densidade máxima nos presets do village.
pub const TOL_DENSIDADE_VILLAGE: f32 = 2.0;

/// RMS de divergência máximo aceito após os passos (`1/s`) nos testes de referência.
pub const TOL_DIVERGENCIA: f32 = 0.05;

// ================================================================== resumo público (UI/CLI)

/// Resultado de uma verificação de validação (sem `panic`).
#[derive(Clone, Debug, PartialEq)]
pub struct ValidationCheck {
    /// Identificador curto e estável da verificação.
    pub name: &'static str,
    /// `true` se a verificação passou.
    pub ok: bool,
    /// Detalhe legível (medições/resumo ou motivo da falha).
    pub detail: String,
}

/// Resumo agregado de [`run_reference_checks`] para a UI/CLI.
#[derive(Clone, Debug, PartialEq)]
pub struct ValidationSummary {
    /// Verificações executadas, na ordem de execução.
    pub checks: Vec<ValidationCheck>,
}

impl ValidationSummary {
    /// `true` se todas as verificações passaram (ou se não há verificações).
    pub fn ok(&self) -> bool {
        self.checks.iter().all(|c| c.ok)
    }

    /// Quantidade de verificações aprovadas.
    pub fn passed(&self) -> usize {
        self.checks.iter().filter(|c| c.ok).count()
    }

    /// Quantidade de verificações reprovadas.
    pub fn failed(&self) -> usize {
        self.checks.iter().filter(|c| !c.ok).count()
    }

    /// Referências às verificações reprovadas.
    pub fn failures(&self) -> Vec<&ValidationCheck> {
        self.checks.iter().filter(|c| !c.ok).collect()
    }
}

fn push_check(
    checks: &mut Vec<ValidationCheck>,
    name: &'static str,
    result: Result<String, String>,
) {
    match result {
        Ok(detail) => checks.push(ValidationCheck {
            name,
            ok: true,
            detail,
        }),
        Err(detail) => checks.push(ValidationCheck {
            name,
            ok: false,
            detail,
        }),
    }
}

/// `true` se `valor` está dentro de `referencia / fator ..= referencia * fator`, com ambos
/// positivos e finitos (tolerância multiplicativa simétrica em escala log).
fn razao_dentro(valor: f32, referencia: f32, fator: f32) -> bool {
    valor.is_finite()
        && referencia.is_finite()
        && valor > 0.0
        && referencia > 0.0
        && fator > 1.0
        && valor <= referencia * fator
        && valor >= referencia / fator
}

/// Configuração do gás controlado: mesma caixa/grade/emissor do cenário Mantaflow
/// [`MANTAFLOW_GAS_CONTROLADO`], porém com o emissor Rust uniforme (sem portão de ruído,
/// *flicker*, vento, turbulência ou resfriamento) para isolar o solver.
fn config_gas_controlado() -> Option<SmokeConfig> {
    let mut c = SmokeConfig::village(0)?;
    c.origin = [-1.0, -1.0, -1.0];
    c.size = [2.0, 2.0, 2.0];
    c.nx = MANTAFLOW_GAS_DIMS[0];
    c.ny = MANTAFLOW_GAS_DIMS[1];
    c.nz = MANTAFLOW_GAS_DIMS[2];
    c.alpha = 0.35;
    c.beta = 1.5;
    c.temperature_ambient = 0.0;
    c.vorticity = 0.18;
    c.cooling = 0.0;
    c.velocity_damping = 0.0;
    c.dissolve_smoke = true;
    c.dissolve_speed = 78.0;
    c.dissolve_log = true;
    c.boundaries = Boundaries::open();
    c.cfl_condition = 4.0;
    c.max_substeps = 4;
    c.pressure_max_iter = 80;
    c.pressure_tol = 1e-3;
    c.noise_scale = 2.0;
    // Com noise_strength = 0 o portão do emissor vira 1 (injeção uniforme no elipsoide) e a
    // turbulência (turbulence · noise_strength) também zera; aproxima o inflow do Mantaflow.
    c.noise_strength = 0.0;
    c.noise_pos_scale = 1.6;
    c.noise_time_anim = 0.25;
    c.wind = [0.0; 3];
    c.wind_coupling = 0.0;
    c.wind_variation = 0.0;
    c.turbulence = 0.0;
    c.seed = 3;
    let e = &mut c.emitter;
    e.enabled = true;
    e.center = [0.0, 0.0, -0.4];
    e.radius = 0.5;
    e.flatten = 0.5;
    e.density = 1.0;
    e.temperature = 1.6;
    e.velocity = [0.0, 0.0, 1.5];
    e.stiffness = 1.0e6;
    e.velocity_stiffness = 1.0e6;
    e.flicker = 0.0;
    e.flicker_interval = 0;
    e.boil_scale = 0.5 * 0.75;
    e.boil_rate = 0.0;
    e.texture_contrast = 2.4;
    Some(c)
}

/// Configuração de um preset do village com a grade reduzida de [`RUST_VILLAGE_DIMS`].
fn config_village_reduzido(variant: usize) -> Option<SmokeConfig> {
    let mut c = SmokeConfig::village(variant)?;
    let d = *RUST_VILLAGE_DIMS.get(variant)?;
    c.nx = d[0];
    c.ny = d[1];
    c.nz = d[2];
    Some(c)
}

fn rodar_frames(
    mut sim: SmokeSim,
    frames: u32,
    dt: f32,
) -> Result<Vec<(u32, SmokeStats)>, SmokeError> {
    let mut out = Vec::with_capacity(frames as usize);
    for _ in 0..frames {
        sim.step(dt)?;
        out.push((sim.frame(), sim.stats()));
    }
    Ok(out)
}

/// Verifica a coerência interna das fixtures Mantaflow embutidas (positividade, ordem de
/// quadros e tendências de subida/crescimento observadas na captura).
fn validar_fixtures() -> Result<String, String> {
    let mut total = 0usize;
    for (i, rf) in MANTAFLOW_GAS_CONTROLADO.iter().enumerate() {
        if rf.frame != (i as u32 + 1) {
            return Err(format!(
                "gas_controlado[{}]: frame {} fora de ordem",
                i, rf.frame
            ));
        }
        if !(rf.mass > 0.0 && rf.mass.is_finite())
            || !(rf.thermal_energy > 0.0 && rf.thermal_energy.is_finite())
            || !rf.kinetic_energy.is_finite()
            || !(rf.max_density > 0.0 && rf.max_temperature > 0.0)
            || !rf.centroid.iter().all(|v| v.is_finite())
        {
            return Err(format!(
                "gas_controlado[{}]: valores não finitos/não positivos",
                i
            ));
        }
        total += 1;
    }
    let g0 = &MANTAFLOW_GAS_CONTROLADO[0];
    let g5 = &MANTAFLOW_GAS_CONTROLADO[5];
    if !(g5.mass > g0.mass
        && g5.centroid[2] > g0.centroid[2]
        && g5.thermal_energy > g0.thermal_energy
        && g5.kinetic_energy > g0.kinetic_energy)
    {
        return Err("gas_controlado: tendências de crescimento/subida ausentes".to_string());
    }
    for (v, frames) in MANTAFLOW_VILLAGE.iter().enumerate() {
        for (i, rf) in frames.iter().enumerate() {
            if rf.frame != (i as u32 + 1) {
                return Err(format!(
                    "village_{v}[{i}]: frame {} fora de ordem",
                    rf.frame
                ));
            }
            if !(rf.mass > 0.0 && rf.mass.is_finite())
                || !(rf.thermal_energy > 0.0 && rf.thermal_energy.is_finite())
                || !rf.kinetic_energy.is_finite()
                || !(rf.max_density > 0.0 && rf.max_temperature > 0.0)
                || !rf.centroid.iter().all(|v| v.is_finite())
            {
                return Err(format!(
                    "village_{v}[{i}]: valores não finitos/não positivos"
                ));
            }
            total += 1;
        }
        let a = &frames[0];
        let b = &frames[3];
        if !(b.mass > a.mass
            && b.centroid[2] > a.centroid[2]
            && b.thermal_energy > a.thermal_energy
            && b.kinetic_energy > a.kinetic_energy)
        {
            return Err(format!(
                "village_{v}: tendências de crescimento/subida ausentes"
            ));
        }
    }
    Ok(format!(
        "{total} quadros de referência (Blender {MANTAFLOW_BLENDER_VERSION}, {MANTAFLOW_CAPTURE_DATE}) coerentes"
    ))
}

fn checar_gas_controlado() -> Result<String, String> {
    let cfg = config_gas_controlado().ok_or_else(|| "preset village(0) ausente".to_string())?;
    let sim = SmokeSim::new(cfg).map_err(|e| format!("SmokeSim::new: {e}"))?;
    let frames = rodar_frames(sim, MANTAFLOW_GAS_CONTROLADO.len() as u32, 1.0 / 24.0)
        .map_err(|e| format!("step: {e}"))?;

    let mut mass_ratio_max = 0.0f32;
    let mut z_diff_max = 0.0f32;
    for (i, (nframe, st)) in frames.iter().enumerate() {
        let rf = &MANTAFLOW_GAS_CONTROLADO[i];
        if *nframe != rf.frame {
            return Err(format!(
                "frame Rust {nframe} difere do frame de referência {}",
                rf.frame
            ));
        }
        let cen = st
            .centroid
            .ok_or_else(|| format!("frame {nframe}: centroide ausente (massa {})", st.mass))?;
        if !razao_dentro(st.mass, rf.mass, TOL_MASSA_GAS) {
            return Err(format!(
                "frame {nframe}: massa Rust {:.5} fora do fator {TOL_MASSA_GAS} da referência {:.5}",
                st.mass, rf.mass
            ));
        }
        mass_ratio_max = mass_ratio_max.max((st.mass / rf.mass).max(rf.mass / st.mass));
        let dz = (cen[2] - rf.centroid[2]).abs();
        z_diff_max = z_diff_max.max(dz);
        if dz > TOL_CENTROIDE_GAS_Z {
            return Err(format!(
                "frame {nframe}: centroide Z Rust {:.4} difere {:.4} m da referência {:.4} (tol {})",
                cen[2], dz, rf.centroid[2], TOL_CENTROIDE_GAS_Z
            ));
        }
        if cen[0].abs() > TOL_CENTROIDE_GAS_XY || cen[1].abs() > TOL_CENTROIDE_GAS_XY {
            return Err(format!(
                "frame {nframe}: centroide XY Rust {:?} fora da tolerância {}",
                [cen[0], cen[1]],
                TOL_CENTROIDE_GAS_XY
            ));
        }
        if !razao_dentro(st.thermal_energy, rf.thermal_energy, TOL_TERMICA_GAS) {
            return Err(format!(
                "frame {nframe}: energia térmica Rust {:.5} fora do fator {TOL_TERMICA_GAS} da referência {:.5}",
                st.thermal_energy, rf.thermal_energy
            ));
        }
        if !razao_dentro(st.kinetic_energy, rf.kinetic_energy, TOL_CINETICA_GAS) {
            return Err(format!(
                "frame {nframe}: energia cinética Rust {:.5} fora do fator {TOL_CINETICA_GAS} da referência aproximada {:.5}",
                st.kinetic_energy, rf.kinetic_energy
            ));
        }
        if (st.max_temperature - rf.max_temperature).abs() > TOL_TEMP_ABS_GAS {
            return Err(format!(
                "frame {nframe}: temperatura máxima Rust {:.4} difere da referência {:.4} (tol {})",
                st.max_temperature, rf.max_temperature, TOL_TEMP_ABS_GAS
            ));
        }
        if !razao_dentro(st.max_density, rf.max_density, TOL_DENSIDADE_GAS) {
            return Err(format!(
                "frame {nframe}: densidade máxima Rust {:.4} fora do fator {TOL_DENSIDADE_GAS} da referência {:.4}",
                st.max_density, rf.max_density
            ));
        }
        if !st.rms_divergence.is_finite() || st.rms_divergence > TOL_DIVERGENCIA {
            return Err(format!(
                "frame {nframe}: RMS de divergência {:.5} acima de {TOL_DIVERGENCIA}",
                st.rms_divergence
            ));
        }
        if !st.energy.is_finite() || st.energy <= 0.0 {
            return Err(format!("frame {nframe}: energia total não finita/positiva"));
        }
    }
    let first = &frames[0].1;
    let last = &frames[frames.len() - 1].1;
    let z0 = first.centroid.map(|c| c[2]).unwrap_or(0.0);
    let z1 = last.centroid.map(|c| c[2]).unwrap_or(0.0);
    if !(last.mass > first.mass * 1.05) {
        return Err(format!(
            "massa deveria crescer com o inflow: {:.4} -> {:.4}",
            first.mass, last.mass
        ));
    }
    if !(z1 > z0 + 0.05) {
        return Err(format!("centroide Z deveria subir: {z0:.4} -> {z1:.4}"));
    }
    if !(last.thermal_energy > first.thermal_energy * 1.05) {
        return Err(format!(
            "energia térmica deveria crescer: {:.4} -> {:.4}",
            first.thermal_energy, last.thermal_energy
        ));
    }
    if !(last.kinetic_energy > first.kinetic_energy * 1.2) {
        return Err(format!(
            "energia cinética deveria crescer: {:.4} -> {:.4}",
            first.kinetic_energy, last.kinetic_energy
        ));
    }
    Ok(format!(
        "6 quadros; razão máx. de massa {mass_ratio_max:.2}×; |Δz| máx. {z_diff_max:.3} m; \
         centroide Z {z0:.3}→{z1:.3} m; massa {:.3}→{:.3}; térmica {:.3}→{:.3}",
        first.mass, last.mass, first.thermal_energy, last.thermal_energy
    ))
}

fn checar_village(variant: usize) -> Result<String, String> {
    let cfg = config_village_reduzido(variant)
        .ok_or_else(|| format!("preset village({variant}) / dims ausentes"))?;
    let refs = MANTAFLOW_VILLAGE
        .get(variant)
        .ok_or_else(|| format!("fixtures Mantaflow ausentes para village({variant})"))?;
    let sim = SmokeSim::new(cfg).map_err(|e| format!("SmokeSim::new: {e}"))?;
    let frames =
        rodar_frames(sim, refs.len() as u32, 1.0 / 24.0).map_err(|e| format!("step: {e}"))?;
    if frames.len() != refs.len() {
        return Err(format!(
            "village({variant}): {} frames Rust vs {} referência",
            frames.len(),
            refs.len()
        ));
    }
    let mut mass_ratio_max = 0.0f32;
    let mut temp_diff_max = 0.0f32;
    let mut cen_diff_max = 0.0f32;
    let mut mass_first = 0.0f32;
    let mut mass_last = 0.0f32;
    let mut z_first = 0.0f32;
    let mut z_last = 0.0f32;
    let mut therm_first = 0.0f32;
    let mut therm_last = 0.0f32;
    let mut kin_first = 0.0f32;
    let mut kin_last = 0.0f32;

    for (i, (nframe, st)) in frames.iter().enumerate() {
        let rf = &refs[i];
        if *nframe != rf.frame {
            return Err(format!(
                "village({variant}): frame Rust {nframe} difere do frame de referência {}",
                rf.frame
            ));
        }
        let cen = st.centroid.ok_or_else(|| {
            format!(
                "village({variant}) frame {nframe}: centroide ausente (massa {})",
                st.mass
            )
        })?;
        if !razao_dentro(st.mass, rf.mass, TOL_MASSA_VILLAGE) {
            return Err(format!(
                "village({variant}) frame {nframe}: massa Rust {:.4} fora do fator {TOL_MASSA_VILLAGE} da referência {:.4}",
                st.mass, rf.mass
            ));
        }
        mass_ratio_max = mass_ratio_max.max((st.mass / rf.mass).max(rf.mass / st.mass));
        for eixo in 0..3 {
            let d = (cen[eixo] - rf.centroid[eixo]).abs();
            cen_diff_max = cen_diff_max.max(d);
            if d > TOL_CENTROIDE_VILLAGE_M {
                return Err(format!(
                    "village({variant}) frame {nframe}: centroide[{eixo}] Rust {:.3} difere {:.3} m da referência {:.3} (tol {})",
                    cen[eixo], d, rf.centroid[eixo], TOL_CENTROIDE_VILLAGE_M
                ));
            }
        }
        if !razao_dentro(st.thermal_energy, rf.thermal_energy, TOL_TERMICA_VILLAGE) {
            return Err(format!(
                "village({variant}) frame {nframe}: energia térmica Rust {:.4} fora do fator {TOL_TERMICA_VILLAGE} da referência {:.4}",
                st.thermal_energy, rf.thermal_energy
            ));
        }
        if !razao_dentro(st.kinetic_energy, rf.kinetic_energy, TOL_CINETICA_VILLAGE) {
            return Err(format!(
                "village({variant}) frame {nframe}: energia cinética Rust {:.4} fora do fator {TOL_CINETICA_VILLAGE} da referência aproximada {:.4}",
                st.kinetic_energy, rf.kinetic_energy
            ));
        }
        let dt = (st.max_temperature - rf.max_temperature).abs();
        temp_diff_max = temp_diff_max.max(dt);
        if dt > TOL_TEMP_ABS_VILLAGE {
            return Err(format!(
                "village({variant}) frame {nframe}: temperatura máxima Rust {:.3} difere {:.3} da referência {:.3} (tol {})",
                st.max_temperature, dt, rf.max_temperature, TOL_TEMP_ABS_VILLAGE
            ));
        }
        if !(st.max_density > 0.0 && st.max_density.is_finite())
            || !(st.max_temperature > 0.0 && st.max_temperature.is_finite())
            || !razao_dentro(st.max_density, rf.max_density, TOL_DENSIDADE_VILLAGE)
        {
            return Err(format!(
                "village({variant}) frame {nframe}: densidade máxima Rust {:.4} fora do fator {TOL_DENSIDADE_VILLAGE} da referência {:.4}",
                st.max_density, rf.max_density
            ));
        }
        if !st.rms_divergence.is_finite() || st.rms_divergence > TOL_DIVERGENCIA {
            return Err(format!(
                "village({variant}) frame {nframe}: RMS de divergência {:.5} acima de {TOL_DIVERGENCIA}",
                st.rms_divergence
            ));
        }
        if !st.energy.is_finite() || st.energy <= 0.0 {
            return Err(format!(
                "village({variant}) frame {nframe}: energia total não finita/positiva"
            ));
        }
        if i == 0 {
            mass_first = st.mass;
            z_first = cen[2];
            therm_first = st.thermal_energy;
            kin_first = st.kinetic_energy;
        }
        if i + 1 == frames.len() {
            mass_last = st.mass;
            z_last = cen[2];
            therm_last = st.thermal_energy;
            kin_last = st.kinetic_energy;
        }
    }
    if !(mass_last > mass_first * 1.05) {
        return Err(format!(
            "village({variant}): massa deveria crescer: {mass_first:.4} -> {mass_last:.4}"
        ));
    }
    if !(z_last > z_first + 0.005) {
        return Err(format!(
            "village({variant}): centroide Z deveria subir: {z_first:.4} -> {z_last:.4}"
        ));
    }
    if !(therm_last > therm_first * 1.05) {
        return Err(format!(
            "village({variant}): energia térmica deveria crescer: {therm_first:.4} -> {therm_last:.4}"
        ));
    }
    if !(kin_last > kin_first * 1.2) {
        return Err(format!(
            "village({variant}): energia cinética deveria crescer: {kin_first:.4} -> {kin_last:.4}"
        ));
    }
    Ok(format!(
        "4 quadros em {:?}; razão máx. de massa {mass_ratio_max:.2}×; |Δcentroide| máx. {cen_diff_max:.3} m; \
         ΔT máx. {temp_diff_max:.3}; centroide Z {z_first:.3}→{z_last:.3} m; massa {mass_first:.3}→{mass_last:.3}",
        RUST_VILLAGE_DIMS[variant]
    ))
}

/// Roda as verificações de referência M6 (gás controlado + 3 presets do village contra as
/// fixtures reais do Mantaflow embutidas) **sem `panic`** e devolve um [`ValidationSummary`].
///
/// Não chama Blender/Python/rede e não grava arquivos; é adequado para a UI/CLI. Cada
/// verificação compara tendências e ordens de grandeza com as tolerâncias documentadas neste
/// módulo; limitações da referência estão no doc do módulo.
pub fn run_reference_checks() -> ValidationSummary {
    let mut checks = Vec::new();
    push_check(&mut checks, "fixtures_mantaflow", validar_fixtures());
    push_check(&mut checks, "gas_controlado", checar_gas_controlado());
    for variant in 0..3 {
        let name: &'static str = match variant {
            0 => "village_0",
            1 => "village_1",
            _ => "village_2",
        };
        push_check(&mut checks, name, checar_village(variant));
    }
    ValidationSummary { checks }
}

// ================================================================== benchmarks

/// Amostra de benchmark leve (tempo medido com `std::time::Instant`, sem dependências extras).
#[derive(Clone, Debug, PartialEq)]
pub struct BenchmarkSample {
    /// Operação medida (`"step"`, `"bake_frames"` ou `"render_volume"`).
    pub operation: &'static str,
    /// Rótulo do cenário (`"pequena"`, `"tipica"`, ...).
    pub label: &'static str,
    /// Dimensões da grade `[nx, ny, nz]`.
    pub dims: [usize; 3],
    /// Número de quadros (para `step`/`bake_frames`; `0` para render).
    pub frames: u32,
    /// Dimensões da imagem renderizada (0 para step/bake).
    pub width: usize,
    /// Altura da imagem renderizada.
    pub height: usize,
    /// Amostras por pixel (0 para step/bake).
    pub spp: u32,
    /// Tempo total decorrido em milissegundos.
    pub elapsed_ms: f64,
    /// Custo normalizado: ms por frame (`step`/`bake_frames`) ou ms por megapixel
    /// (`render_volume`).
    pub unit_ms: f64,
    /// Unidade de [`BenchmarkSample::unit_ms`] (`"ms/frame"` ou `"ms/Mpx"`).
    pub unit: &'static str,
}

/// Configuração pequena, com emissor não vazio, vento/turbulência/vorticidade ligados, usada
/// nos benchmarks (mesma física do preset 0, caixa 4×3×3 m).
fn config_desempenho(dims: [usize; 3]) -> Result<SmokeConfig, SmokeError> {
    if dims[0] == 0 || dims[1] == 0 || dims[2] == 0 {
        return Err(SmokeError::InvalidConfig(
            "benchmark: dimensões precisam ser > 0".to_string(),
        ));
    }
    let mut c = SmokeConfig::village(0).ok_or_else(|| {
        SmokeError::InvalidConfig("benchmark: preset village(0) indisponível".to_string())
    })?;
    c.origin = [0.0, 0.0, 0.0];
    c.size = [4.0, 3.0, 3.0];
    c.nx = dims[0];
    c.ny = dims[1];
    c.nz = dims[2];
    c.emitter.center = [2.0, 1.5, 1.0];
    c.emitter.radius = 0.7;
    c.emitter.flatten = 0.5;
    c.emitter.velocity = [0.0, 0.0, 2.0];
    c.emitter.boil_scale = 0.7 * 0.75;
    c.wind = [0.5, 0.0, 0.1];
    c.wind_coupling = 0.5;
    c.wind_variation = 0.5;
    c.turbulence = 1.0;
    c.vorticity = 0.18;
    c.dissolve_smoke = true;
    c.cooling = 0.6;
    c.seed = 7;
    c.validate()?;
    Ok(c)
}

/// Mede o custo de `SmokeSim::step` em `frames` quadros para a grade `dims`.
///
/// Não impõe limite de tempo; devolve [`BenchmarkSample`] ou o erro do solver.
pub fn benchmark_step(dims: [usize; 3], frames: u32) -> Result<BenchmarkSample, SmokeError> {
    let cfg = config_desempenho(dims)?;
    let mut sim = SmokeSim::new(cfg)?;
    let dt = 1.0 / 24.0;
    let t0 = Instant::now();
    for _ in 0..frames.max(1) {
        sim.step(dt)?;
    }
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let nf = frames.max(1) as f64;
    Ok(BenchmarkSample {
        operation: "step",
        label: "bench",
        dims,
        frames: frames.max(1),
        width: 0,
        height: 0,
        spp: 0,
        elapsed_ms,
        unit_ms: elapsed_ms / nf,
        unit: "ms/frame",
    })
}

/// Mede o custo de `bake_frames` capturando `frames` quadros a `fps` (24) para a grade `dims`.
///
/// Não impõe limite de tempo; devolve [`BenchmarkSample`] ou o erro do bake.
pub fn benchmark_bake_frames(
    dims: [usize; 3],
    frames: u32,
    fps: f32,
) -> Result<BenchmarkSample, SmokeError> {
    let cfg = config_desempenho(dims)?;
    let nf = frames.max(1);
    let lista: Vec<u32> = (1..=nf).collect();
    let cancel = AtomicBool::new(false);
    let progress = |_: u32, _: u32| {};
    let t0 = Instant::now();
    let cache = bake_frames(&cfg, &lista, fps, &progress, &cancel)?;
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    if cache.len() != lista.len() {
        return Err(SmokeError::InvalidCache(format!(
            "benchmark bake_frames: cache com {} quadros, esperado {}",
            cache.len(),
            lista.len()
        )));
    }
    Ok(BenchmarkSample {
        operation: "bake_frames",
        label: "bench",
        dims,
        frames: nf,
        width: 0,
        height: 0,
        spp: 0,
        elapsed_ms,
        unit_ms: elapsed_ms / nf as f64,
        unit: "ms/frame",
    })
}

/// Mede o custo de `render_volume` em `width × height` com `spp` amostras por pixel usando uma
/// nuvem gaussiana carregada na grade `dims` (não inclui o custo do solver).
///
/// Não impõe limite de tempo; devolve [`BenchmarkSample`] ou erro de configuração/render.
pub fn benchmark_render_volume(
    dims: [usize; 3],
    width: usize,
    height: usize,
    spp: u32,
) -> Result<BenchmarkSample, SmokeError> {
    let cfg = config_desempenho(dims)?;
    let sim = SmokeSim::new(cfg.clone())?;
    let frame = frame_com_blob(&sim, [2.0, 1.5, 1.5], 0.5, 1.0, 1.0);
    let cam = Camera::from_pose(
        [2.0, -6.0, 1.5],
        [2.0, 1.5, 1.5],
        35.0,
        width.max(1) as f32 / height.max(1) as f32,
    );
    let mut opts = VolumeRenderOpts::from_config(&cfg);
    opts.width = width;
    opts.height = height;
    opts.spp = spp.max(1);
    opts.step = 0.9;
    opts.erode = 0.35;
    opts.emission = 0.25;
    opts.glow = 1.0;
    opts.sun_shadow = true;
    opts.max_steps = 512;
    let t0 = Instant::now();
    let img = render_volume(&frame, &cfg, &cam, &opts, None)?;
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let pixels = img.w.saturating_mul(img.h);
    if pixels == 0 || img.rgb.len() != pixels || img.alpha.len() != pixels {
        return Err(SmokeError::InvalidConfig(
            "benchmark render_volume: imagem retornada com dimensões inválidas".to_string(),
        ));
    }
    let mpx = pixels as f64 / 1_000_000.0;
    Ok(BenchmarkSample {
        operation: "render_volume",
        label: "bench",
        dims,
        frames: 0,
        width: img.w,
        height: img.h,
        spp: opts.spp,
        elapsed_ms,
        unit_ms: if mpx > 0.0 {
            elapsed_ms / mpx
        } else {
            elapsed_ms
        },
        unit: "ms/Mpx",
    })
}

/// Roda a bateria de benchmarks (pequena + típica) para `step`, `bake_frames` e
/// `render_volume`. Mede com `Instant` e **não** aplica limites de tempo; entradas com erro são
/// omitidas do resultado (sem `panic`).
pub fn run_benchmarks() -> Vec<BenchmarkSample> {
    let mut out = Vec::new();
    let mut push = |mut s: BenchmarkSample| {
        // Rótulos distinguem dimensões pequenas das típicas.
        s.label = if s.dims[0] >= 24 { "tipica" } else { "pequena" };
        out.push(s);
    };
    for (dims, frames) in [([16usize, 12, 12], 4u32), ([24, 16, 16], 4)] {
        if let Ok(s) = benchmark_step(dims, frames) {
            push(s);
        }
        if let Ok(s) = benchmark_bake_frames(dims, frames, 24.0) {
            push(s);
        }
    }
    for (dims, w, h, spp) in [
        ([16usize, 12, 12], 48usize, 27usize, 1u32),
        ([24, 16, 16], 160, 90, 2),
    ] {
        if let Ok(s) = benchmark_render_volume(dims, w, h, spp) {
            push(s);
        }
    }
    out
}

// ================================================================== helpers de invariantes

#[cfg(test)]
fn sim_finito(sim: &SmokeSim) -> bool {
    let f = sim.fields();
    let campos = [f.u, f.v, f.w, f.density, f.temperature];
    if !campos.iter().all(|arr| arr.iter().all(|v| v.is_finite())) {
        return false;
    }
    let st = sim.stats();
    st.mass.is_finite()
        && st.kinetic_energy.is_finite()
        && st.thermal_energy.is_finite()
        && st.energy.is_finite()
        && st.max_speed.is_finite()
        && st.max_density.is_finite()
        && st.max_temperature.is_finite()
        && st.rms_divergence.is_finite()
        && st.max_abs_divergence.is_finite()
        && st
            .centroid
            .map(|c| c.iter().all(|v| v.is_finite()))
            .unwrap_or(true)
}

/// Configuração base para invariantes: caixa 4×3×3 m fechada, sem emissor, sem forças,
/// dissolve/resfriamento desligados (cada teste liga só o que precisa).
#[cfg(test)]
fn config_invariantes(dims: [usize; 3]) -> SmokeConfig {
    let mut c = SmokeConfig::village(0).expect("preset village(0) sempre existe");
    c.origin = [0.0, 0.0, 0.0];
    c.size = [4.0, 3.0, 3.0];
    c.nx = dims[0];
    c.ny = dims[1];
    c.nz = dims[2];
    c.emitter.enabled = false;
    c.alpha = 0.0;
    c.beta = 0.0;
    c.temperature_ambient = 0.0;
    c.vorticity = 0.0;
    c.cooling = 0.0;
    c.velocity_damping = 0.0;
    c.dissolve_smoke = false;
    c.boundaries = Boundaries::closed();
    c.wind = [0.0; 3];
    c.wind_coupling = 0.0;
    c.wind_variation = 0.0;
    c.turbulence = 0.0;
    c.cfl_condition = 4.0;
    c.max_substeps = 4;
    c.pressure_max_iter = 120;
    c.pressure_tol = 1e-4;
    c
}

/// Constrói um [`SmokeFrame`] a partir de `sim.snapshot(0)` (evita construir o struct à mão,
/// preservando campos extras que o módulo smoke venha a ter) com um blob gaussiano de
/// densidade/temperatura no centro dado.
fn frame_com_blob(
    sim: &SmokeSim,
    centro: [f32; 3],
    sigma: f32,
    dens_max: f32,
    temp_max: f32,
) -> SmokeFrame {
    let mut fr = sim.snapshot(0);
    fr.frame = 0;
    fr.time = 0.0;
    let cfg = sim.config();
    let [nx, ny, nz] = sim.dims();
    let dx = cfg.size[0] / nx.max(1) as f32;
    let dy = cfg.size[1] / ny.max(1) as f32;
    let dz = cfg.size[2] / nz.max(1) as f32;
    let inv_s2 = 1.0 / (sigma * sigma).max(1e-12);
    for i in 0..nx {
        let x = cfg.origin[0] + (i as f32 + 0.5) * dx;
        for j in 0..ny {
            let y = cfg.origin[1] + (j as f32 + 0.5) * dy;
            for k in 0..nz {
                let z = cfg.origin[2] + (k as f32 + 0.5) * dz;
                let r2 =
                    (x - centro[0]).powi(2) + (y - centro[1]).powi(2) + (z - centro[2]).powi(2);
                let g = (-r2 * inv_s2).exp();
                let idx = (i * ny + j) * nz + k;
                if idx < fr.density.len() {
                    fr.density[idx] = dens_max * g;
                }
                if idx < fr.temperature.len() {
                    fr.temperature[idx] = temp_max * g;
                }
            }
        }
    }
    fr
}

#[cfg(test)]
fn soma_massa(sim: &SmokeSim) -> f32 {
    sim.stats().mass
}

// ================================================================== testes

#[cfg(test)]
mod tests {
    use super::*;
    use crate::smoke::SmokeCache;

    const DT: f32 = 1.0 / 24.0;

    #[test]
    fn referencias_mantaflow_batem_com_presets() {
        let summary = run_reference_checks();
        assert_eq!(summary.checks.len(), 5, "esperava 5 verificações");
        if !summary.ok() {
            let mut msg = String::from("verificações M6 reprovadas:\n");
            for c in summary.failures() {
                msg.push_str(&format!("- {}: {}\n", c.name, c.detail));
            }
            panic!("{msg}");
        }
        assert_eq!(summary.passed(), 5);
        assert_eq!(summary.failed(), 0);
        // Garante que as fixtures correspondem aos presets do village 0..=2 e que não há
        // variante 3.
        for variant in 0..3 {
            assert!(SmokeConfig::village(variant).is_some());
            assert!(config_village_reduzido(variant).is_some());
            assert_eq!(MANTAFLOW_VILLAGE_DIMS[variant].len(), 3);
        }
        assert!(SmokeConfig::village(3).is_none());
    }

    #[test]
    fn referencia_gas_controlado_confere_individualmente() {
        let detalhe = checar_gas_controlado().expect("gás controlado deveria passar");
        assert!(
            detalhe.contains("6 quadros"),
            "detalhe inesperado: {detalhe}"
        );
        // Sanidade dos valores extraídos (não triviais).
        let rf1 = &MANTAFLOW_GAS_CONTROLADO[0];
        let rf6 = &MANTAFLOW_GAS_CONTROLADO[5];
        assert!(rf1.mass > 0.2 && rf6.mass > rf1.mass * 1.3);
        assert!(rf6.centroid[2] > rf1.centroid[2] + 0.1);
    }

    #[test]
    fn invariante_conservacao_massa_sem_dissolve_emissor() {
        let mut cfg = config_invariantes([20, 14, 14]);
        cfg.alpha = 0.35;
        cfg.beta = 1.5;
        let mut sim = SmokeSim::new(cfg).unwrap();
        let fr = frame_com_blob(&sim, [2.0, 1.5, 1.2], 0.5, 1.0, 1.5);
        sim.load_frame(&fr).unwrap();
        let m0 = soma_massa(&sim);
        assert!(m0 > 0.05, "blob inicial deveria ter massa: {m0}");
        let c0 = sim.centroid().unwrap();

        sim.advance_to(8, DT).unwrap();
        assert!(sim_finito(&sim));
        let m1 = soma_massa(&sim);
        let rel = (m1 - m0).abs() / m0;
        assert!(
            rel < 0.03,
            "massa deveria se conservar sem dissolve/emissor: {m0} -> {m1} ({rel:.4})"
        );
        let c1 = sim.centroid().unwrap();
        assert!(
            c1[2] > c0[2] + 0.005,
            "com empuxo o centroide deveria subir mesmo conservando massa: {} -> {}",
            c0[2],
            c1[2]
        );
        let st = sim.stats();
        assert!(
            (st.energy - (st.kinetic_energy + st.thermal_energy)).abs() < 1e-4 * st.energy.max(1.0)
        );
    }

    #[test]
    fn invariante_cfl_estabilidade() {
        let cfg = config_village_reduzido(1).unwrap();
        let mut sim = SmokeSim::new(cfg).unwrap();
        let rep = sim.step(DT).unwrap();
        assert_eq!(rep.frame, 1);
        assert!((1..=4).contains(&rep.substeps));
        assert!(rep.cfl.is_finite() && rep.cfl >= 0.0);
        assert!(rep.pressure_iterations > 0);
        assert!(rep.pressure_residual.is_finite());
        assert!(sim_finito(&sim));

        // Passo grande força o teto de subpassos e ainda precisa permanecer finito/estável.
        let rep2 = sim.step(2.0).unwrap();
        assert_eq!(rep2.frame, 2);
        assert!((1..=4).contains(&rep2.substeps));
        assert_eq!(
            rep2.substeps, 4,
            "dt grande deveria saturar max_substeps: cfl {} substeps {}",
            rep2.cfl, rep2.substeps
        );
        assert!(rep2.cfl.is_finite() && rep2.cfl > 1.0);
        assert!(rep2.pressure_iterations > 0);
        assert!(rep2.pressure_residual.is_finite());
        assert!(sim_finito(&sim));
        let st = sim.stats();
        assert!(st.mass.is_finite() && st.mass >= 0.0);
        assert!(st.max_speed.is_finite() && st.max_speed >= 0.0);
        assert!(st.rms_divergence.is_finite() && st.rms_divergence < TOL_DIVERGENCIA);

        // Continuar depois do passo grande não gera NaN/Inf.
        sim.step(DT).unwrap();
        assert!(sim_finito(&sim));
    }

    #[test]
    fn invariante_projecao_reduz_divergencia() {
        // Campo zerado: projeção não itera e devolve métricas nulas.
        let mut zero = SmokeSim::new(config_invariantes([12, 9, 9])).unwrap();
        let info0 = zero.project_velocity().unwrap();
        assert_eq!(info0.iterations, 0);
        assert_eq!(info0.residual, 0.0);
        assert_eq!(info0.rms_divergence_before, 0.0);
        assert_eq!(info0.rms_divergence_after, 0.0);

        // Emissor + vento + turbulência geram divergência; a projeção deve reduzi-la.
        let mut cfg = SmokeConfig::village(0).unwrap();
        cfg.origin = [0.0, 0.0, 0.0];
        cfg.size = [4.0, 3.0, 3.0];
        cfg.nx = 16;
        cfg.ny = 12;
        cfg.nz = 12;
        cfg.emitter.center = [2.0, 1.5, 1.0];
        cfg.emitter.radius = 0.7;
        cfg.emitter.flatten = 0.5;
        cfg.emitter.velocity = [0.0, 0.0, 2.0];
        cfg.wind = [0.8, 0.0, 0.1];
        cfg.wind_coupling = 1.0;
        cfg.turbulence = 1.5;
        cfg.pressure_tol = 1e-5;
        cfg.pressure_max_iter = 200;
        cfg.boundaries = Boundaries::open();
        let mut sim = SmokeSim::new(cfg.clone()).unwrap();
        sim.advance_to(2, DT).unwrap();
        let antes = sim.rms_divergence();
        assert!(
            antes > 0.0 && antes.is_finite(),
            "divergência inicial deveria ser mensurável: {antes}"
        );
        let info = sim.project_velocity().unwrap();
        let depois = sim.rms_divergence();
        assert!(info.rms_divergence_before > 0.0);
        assert!(info.rms_divergence_before.is_finite());
        assert!(info.rms_divergence_after.is_finite());
        assert!(
            info.rms_divergence_after <= info.rms_divergence_before * 1.001,
            "projeção não deveria aumentar divergência: antes {} depois {} ({info:?})",
            info.rms_divergence_before,
            info.rms_divergence_after
        );
        assert!(
            depois < 1e-2 && depois.is_finite(),
            "divergência residual alta após projetar: {depois} ({info:?})"
        );
        assert!(
            depois <= antes * 1.001 + 1e-7,
            "divergência não caiu: antes {antes} depois {depois}"
        );
        assert!(info.iterations <= cfg.pressure_max_iter);
        assert!(info.residual.is_finite() && info.residual >= 0.0);
        assert!(sim_finito(&sim));
    }

    #[test]
    fn invariante_dissolve_exponencial_e_resfriamento() {
        let mut cfg = config_invariantes([12, 9, 9]);
        cfg.dissolve_smoke = true;
        cfg.dissolve_speed = 12.0; // tau = 12/24 = 0.5 s
        cfg.dissolve_log = true;
        cfg.cooling = 2.0;
        let mut sim = SmokeSim::new(cfg).unwrap();
        let fr = frame_com_blob(&sim, [2.0, 1.5, 1.5], 0.6, 1.0, 1.2);
        sim.load_frame(&fr).unwrap();
        let m0 = sim.mass();
        let th0 = sim.stats().thermal_energy;
        assert!(m0 > 0.0 && th0 > 0.0);

        let mut masses = vec![m0];
        let mut therms = vec![th0];
        for _ in 0..8 {
            sim.step(DT).unwrap();
            masses.push(sim.mass());
            therms.push(sim.stats().thermal_energy);
        }
        for i in 1..masses.len() {
            assert!(
                masses[i] < masses[i - 1],
                "dissolve deveria decair monotonicamente: {masss:?}",
                masss = masses
            );
            assert!(therms[i] < therms[i - 1], "resfriamento deveria decair");
        }
        let t = 8.0 * DT;
        let esp_d = (-t / 0.5f32).exp();
        let esp_t = (-2.0f32 * t).exp();
        let r_d = masses[8] / m0;
        let r_t = therms[8] / th0;
        assert!(
            (r_d - esp_d).abs() < 3e-3,
            "dissolve log deveria ser exp(-t/tau): obtido {r_d}, esperado {esp_d}"
        );
        assert!(
            (r_t - esp_t).abs() < 3e-3,
            "resfriamento deveria ser exp(-cooling·t): obtido {r_t}, esperado {esp_t}"
        );
        assert!(sim_finito(&sim));

        // Dissolve linear: fator por passo = max(0, 1 - dt/tau).
        let mut cfg_lin = config_invariantes([12, 9, 9]);
        cfg_lin.dissolve_smoke = true;
        cfg_lin.dissolve_speed = 12.0;
        cfg_lin.dissolve_log = false;
        let mut lin = SmokeSim::new(cfg_lin).unwrap();
        let fr2 = frame_com_blob(&lin, [2.0, 1.5, 1.5], 0.6, 1.0, 0.0);
        lin.load_frame(&fr2).unwrap();
        let lm0 = lin.mass();
        for _ in 0..8 {
            lin.step(DT).unwrap();
        }
        let esp_lin = (1.0 - DT / 0.5).max(0.0).powi(8);
        let r_lin = lin.mass() / lm0;
        assert!(
            (r_lin - esp_lin).abs() < 4e-3,
            "dissolve linear: obtido {r_lin}, esperado {esp_lin}"
        );
        assert!(sim_finito(&lin));
    }

    #[test]
    fn invariante_determinismo_snapshots_bit_a_bit() {
        let cfg = config_village_reduzido(2).unwrap();
        let mut a = SmokeSim::new(cfg.clone()).unwrap();
        let mut b = SmokeSim::new(cfg).unwrap();
        for frame in 1..=4u32 {
            a.step(DT).unwrap();
            b.step(DT).unwrap();
            assert_eq!(a.frame(), frame);
            assert_eq!(b.frame(), frame);
            let sa = a.snapshot(frame);
            let sb = b.snapshot(frame);
            assert_eq!(sa.frame, sb.frame);
            assert_eq!(sa.time.to_bits(), sb.time.to_bits());
            assert_eq!(sa.density.len(), sb.density.len());
            assert_eq!(sa.temperature.len(), sb.temperature.len());
            assert!(
                sa.density
                    .iter()
                    .zip(sb.density.iter())
                    .all(|(x, y)| x.to_bits() == y.to_bits()),
                "densidade diferiu no frame {frame}"
            );
            assert!(
                sa.temperature
                    .iter()
                    .zip(sb.temperature.iter())
                    .all(|(x, y)| x.to_bits() == y.to_bits()),
                "temperatura diferiu no frame {frame}"
            );
            assert_eq!(a.stats(), b.stats());
        }
        assert!(a.mass() > 0.0, "preset 2 deveria emitir massa");
        assert!(sim_finito(&a));
        let cacha = SmokeCache::new(&a);
        let cchb = SmokeCache::new(&b);
        let _ = (cacha, cchb);
    }

    #[test]
    fn invariante_empuxo_centroide_sobe_com_beta() {
        let betas = [0.0f32, 0.75, 1.5, 3.0];
        let mut z_finais = Vec::new();
        for beta in betas {
            let mut cfg = config_invariantes([16, 12, 12]);
            cfg.alpha = 0.0;
            cfg.beta = beta;
            let mut sim = SmokeSim::new(cfg).unwrap();
            let fr = frame_com_blob(&sim, [2.0, 1.5, 1.1], 0.45, 1.0, 2.0);
            sim.load_frame(&fr).unwrap();
            let z0 = sim.centroid().unwrap()[2];
            sim.advance_to(8, DT).unwrap();
            assert!(sim_finito(&sim));
            let z1 = sim.centroid().unwrap()[2];
            if beta == 0.0 {
                assert!(
                    (z1 - z0).abs() < 1e-4,
                    "sem empuxo o centroide Z não deveria subir: {z0} -> {z1}"
                );
            } else {
                assert!(
                    z1 > z0 + 0.002,
                    "beta={beta}: empuxo deveria subir o centroide: {z0} -> {z1}"
                );
            }
            z_finais.push(z1);
        }
        for i in 1..z_finais.len() {
            assert!(
                z_finais[i] > z_finais[i - 1],
                "subida monotônica com beta falhou: {z_finais:?}"
            );
        }
    }

    #[test]
    fn cache_roundtrip_e_render_volume_deterministico() {
        let mut cfg = config_invariantes([16, 12, 12]);
        cfg.dissolve_smoke = false;
        let mut sim = SmokeSim::new(cfg.clone()).unwrap();
        let fr = frame_com_blob(&sim, [2.0, 1.5, 1.5], 0.6, 1.0, 1.2);
        sim.load_frame(&fr).unwrap();

        // Cache: captura + bytes + roundtrip bit a bit.
        let mut cache = SmokeCache::new(&sim);
        cache.capture(&sim, 0).unwrap();
        let bytes = cache.to_bytes().unwrap();
        let loaded = SmokeCache::from_bytes(&bytes).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded.dims(), cache.dims());
        assert_eq!(loaded.config(), cache.config());
        let fa = &cache.frames()[0];
        let fb = &loaded.frames()[0];
        assert_eq!(fa.frame, fb.frame);
        assert_eq!(fa.time.to_bits(), fb.time.to_bits());
        assert!(fa
            .density
            .iter()
            .zip(fb.density.iter())
            .all(|(x, y)| x.to_bits() == y.to_bits()));
        assert!(fa
            .temperature
            .iter()
            .zip(fb.temperature.iter())
            .all(|(x, y)| x.to_bits() == y.to_bits()));
        assert_eq!(loaded.to_bytes().unwrap(), bytes);
        // Amostragem do cache coincide com o frame carregado.
        let centro = [2.0f32, 1.5, 1.5];
        let d_pt = loaded
            .frame_density_at(0, centro[0], centro[1], centro[2])
            .unwrap();
        assert!(d_pt > 0.0 && d_pt.is_finite());
        assert_eq!(loaded.frame_density_at(9, 2.0, 1.5, 1.5), None);
        assert_eq!(loaded.frame_density_at(0, -5.0, 0.0, 0.0), Some(0.0));

        // Render volumétrico: dimensões, finitude, alpha em [0,1] e determinismo bit a bit.
        let (w, h) = (40usize, 24usize);
        let cam = Camera::from_pose([2.0, -6.0, 1.5], [2.0, 1.5, 1.5], 35.0, w as f32 / h as f32);
        let mut opts = VolumeRenderOpts::from_config(&cfg);
        opts.width = w;
        opts.height = h;
        opts.spp = 1;
        opts.step = 0.75;
        opts.sigma = 1.0;
        // `config_invariantes` tem alpha=0 (para isolar a física); no render a opacidade precisa
        // ser explícita (como nos presets, alpha=0,35).
        opts.alpha = 0.35;
        opts.erode = 0.0;
        opts.sun_shadow = true;
        opts.max_steps = 512;

        let img1 = render_volume(&fr, &cfg, &cam, &opts, None).unwrap();
        let img2 = render_volume(&fr, &cfg, &cam, &opts, None).unwrap();
        let img_cache = loaded.render_frame(0, &cam, &opts, None).unwrap();
        assert_eq!(img1.w, w);
        assert_eq!(img1.h, h);
        assert_eq!(img1.rgb.len(), w * h);
        assert_eq!(img1.alpha.len(), w * h);
        assert_eq!(img1.depth.len(), w * h);
        assert!(img1
            .rgb
            .iter()
            .all(|p| p.iter().all(|v| v.is_finite() && *v >= 0.0)));
        assert!(img1
            .alpha
            .iter()
            .all(|a| a.is_finite() && (0.0..=1.0).contains(a)));
        assert!(img1.depth.iter().all(|d| d.is_finite() && *d >= 0.0));
        assert!(
            img1.alpha.iter().any(|a| *a > 0.0),
            "nuvem deveria ter opacidade em algum pixel"
        );
        let soma_rgb: f64 = img1
            .rgb
            .iter()
            .flat_map(|p| p.iter())
            .map(|v| *v as f64)
            .sum();
        assert!(soma_rgb.is_finite() && soma_rgb > 0.0);
        for (a, b) in img1.rgb.iter().zip(img2.rgb.iter()) {
            assert_eq!(a[0].to_bits(), b[0].to_bits());
            assert_eq!(a[1].to_bits(), b[1].to_bits());
            assert_eq!(a[2].to_bits(), b[2].to_bits());
        }
        assert!(img1
            .alpha
            .iter()
            .zip(img2.alpha.iter())
            .all(|(x, y)| x.to_bits() == y.to_bits()));
        assert!(img1
            .depth
            .iter()
            .zip(img2.depth.iter())
            .all(|(x, y)| x.to_bits() == y.to_bits()));
        assert_eq!(img1.rgb, img_cache.rgb);
        assert_eq!(img1.alpha, img_cache.alpha);
        assert_eq!(img1.depth, img_cache.depth);

        // Preview pelo estado vivo (`SmokeSim::render_volume`) também é determinístico.
        let img_sim = sim.render_volume(&cam, &opts, None).unwrap();
        let img_sim2 = sim.render_volume(&cam, &opts, None).unwrap();
        assert_eq!(img_sim.rgb, img_sim2.rgb);
        assert_eq!(img_sim.alpha, img_sim2.alpha);
        assert_eq!(img_sim.depth, img_sim2.depth);
        assert!(img_sim.rgb.iter().all(|p| p.iter().all(|v| v.is_finite())));
    }

    #[test]
    fn cache_bytes_identicos_em_duas_execucoes() {
        let cfg = config_village_reduzido(2).unwrap();
        let mut cache_a = None;
        let mut cache_b = None;
        for rodada in 0..2 {
            let mut sim = SmokeSim::new(cfg.clone()).unwrap();
            let mut cache = SmokeCache::new(&sim);
            for f in 0..=2u32 {
                if f > 0 {
                    sim.step(DT).unwrap();
                }
                cache.capture(&sim, f).unwrap();
            }
            let bytes = cache.to_bytes().unwrap();
            if rodada == 0 {
                cache_a = Some(bytes);
            } else {
                cache_b = Some(bytes);
            }
        }
        assert_eq!(cache_a, cache_b);
        assert!(cache_a.unwrap().starts_with(b"TSTEAM"));
    }

    #[test]
    fn benchmarks_limites_catastroficos() {
        // Limites generosos: só detectam regressões catastróficas (ordem de segundos), não são
        // asserts de desempenho rigorosos. Os números medidos são impressos em --nocapture.
        const LIMITE_POR_OP_MS: f64 = 5_000.0;
        const LIMITE_TOTAL_MS: f64 = 12_000.0;
        let amostras = [
            benchmark_step([16, 12, 12], 2).expect("benchmark step pequeno"),
            benchmark_bake_frames([16, 12, 12], 2, 24.0).expect("benchmark bake pequeno"),
            benchmark_render_volume([16, 12, 12], 48, 27, 1).expect("benchmark render pequeno"),
        ];
        let mut total = 0.0;
        for s in &amostras {
            println!(
                "BENCH {} {} dims={:?} frames={} pixels={}x{} spp={} elapsed={:.2} ms ({:.2} {})",
                s.operation,
                s.label,
                s.dims,
                s.frames,
                s.width,
                s.height,
                s.spp,
                s.elapsed_ms,
                s.unit_ms,
                s.unit
            );
            assert!(
                s.elapsed_ms.is_finite() && s.elapsed_ms >= 0.0,
                "tempo inválido em {:?}: {}",
                s.operation,
                s.elapsed_ms
            );
            assert!(
                s.elapsed_ms < LIMITE_POR_OP_MS,
                "regressão catastrófica em {}: {:.1} ms >= {LIMITE_POR_OP_MS} ms",
                s.operation,
                s.elapsed_ms
            );
            total += s.elapsed_ms;
        }
        assert!(
            total < LIMITE_TOTAL_MS,
            "regressão catastrófica no total dos benchmarks: {total:.1} ms >= {LIMITE_TOTAL_MS} ms"
        );
    }

    #[test]
    #[ignore = "benchmark manual: cargo test -p cinematica smoke_validate::benchmarks_relatorio -- --ignored --nocapture"]
    fn benchmarks_relatorio() {
        let amostras = run_benchmarks();
        assert!(!amostras.is_empty(), "nenhum benchmark pôde ser executado");
        for s in &amostras {
            println!(
                "BENCH {} {} dims={:?} frames={} pixels={}x{} spp={} elapsed={:.2} ms ({:.2} {})",
                s.operation,
                s.label,
                s.dims,
                s.frames,
                s.width,
                s.height,
                s.spp,
                s.elapsed_ms,
                s.unit_ms,
                s.unit
            );
        }
    }
}
