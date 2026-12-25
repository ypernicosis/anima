//! Fumaça/vapor (Mantaflow-Rust — fases **M1–M5** + extensão opcional **M7** de
//! fogo/combustão): solver de grade MAC 3D, cache `.tsteam` (v1/v2), render volumétrico CPU e
//! orquestração de bake/preview para o steam.
//! OWNER: artista EFEITOS.
//!
//! Este módulo é o início do "Mantaflow-Rust" descrito em `docs/CINEMATICA_PARIDADE.md` §5:
//! reproduz nativamente em Rust (CPU, sem Python/Blender/OpenVDB em runtime) o subconjunto de
//! gás/fumaça usado por `source/fx/steam_sim.py` do kit. O que está aqui:
//!
//! - **M1 — solver de grade MAC 3D** ([`SmokeSim`]): velocidade `u`/`v`/`w` nas faces,
//!   densidade e temperatura no centro das células; advecção semi-Lagrangiana com RK2
//!   (opcionalmente MacCormack com limitador para os escalares), projeção de pressão com
//!   gradiente conjugado pré-condicionado (Jacobi), empuxo (`alpha`·densidade + `beta`·temperatura),
//!   confinamento de vorticidade (`curl` + gradiente normalizado de `|curl|`), dissipação/dissolve
//!   e resfriamento, fronteiras abertas/fechadas por face, subpassos adaptativos por CFL e
//!   paralelismo com `rayon` **determinístico** (reduções em ordem fixa de fatias; sem `rand`
//!   global nem relógio).
//! - **M2 — emissor e forças** ([`EmitterConfig`]): esfera achatada em elipsoide (centro, raio,
//!   achatamento em Z, densidade/temperatura/velocidade inicial), ruído 3D animado *boiling*
//!   determinístico via [`crate::math::noise3`], `flicker` de densidade por frame, campo de vento
//!   com rajadas chaveadas e turbulência por `curl` de ruído.
//! - **M3 — cache `.tsteam`** ([`SmokeCache`], [`SmokeFrame`]): formato binário próprio com
//!   cabeçalho mágico `TSTEAM`, versão, metadados JSON (dimensões/caixa/configuração/lista de
//!   frames), payload de densidade e temperatura em `f32` little-endian por frame e checksum
//!   FNV-1a 64; escrita/leitura com erros claros e roundtrip bit a bit determinístico.
//! - **M4 — render volumétrico CPU** ([`VolumeRenderOpts`], [`VolumeImage`], [`render_volume`]):
//!   ray marching com amostragem trilinear de densidade/temperatura, passo baseado no tamanho da
//!   célula, jitter determinístico por pixel/amostra/passo, transmittância Beer-Lambert,
//!   espalhamento single-scattering com fase Henyey-Greenstein (`g=0.45`), luz solar direta com
//!   sombra marchada até a saída do domínio, luz ambiente do céu (`render::sky`/`Shot`) ou
//!   fallback, erode por ruído procedural (`math::noise3`) e glow térmico de corpo negro
//!   aproximado; composição alpha-over sobre RGB HDR e preview PNG (`grade::save_png`).
//! - **M5 — bake/preview** ([`bake_frames`], [`SmokeCache::render_frame`],
//!   [`SmokeSim::render_volume`]): bake determinístico de uma lista de quadros para
//!   [`SmokeCache`] com progresso e cancelamento (`AtomicBool`) e render de preview por quadro
//!   do cache ou do estado vivo do simulador, pronto para a UI consumir.
//! - **M7 — fogo/combustão opcional** ([`FireConfig`], campos `fuel`/`burn` de [`SmokeSim`],
//!   [`Fields::fuel`]/[`Fields::burn`], [`SmokeStats::fuel`]/[`SmokeStats::heat_release`]):
//!   desligado por padrão (`FireConfig::enabled = false`), preservando M1–M5 bit a bit. O
//!   combustível é injetado pelo emissor (`EmitterConfig::fuel` ou `FireConfig::fuel_emission`),
//!   advectado com o mesmo esquema dos escalares e queimado quando `T > ignition_temperature`;
//!   a reação consome combustível (`burn_rate`), libera calor (`heat_release`, com teto
//!   `max_temperature`, temperatura sempre >= 0), gera fuligem (`soot`), consome densidade
//!   (`density_consumption`), registra a taxa em `burn`, dissipa combustível
//!   (`fuel_dissipation`) e aplica resfriamento extra (`cooling_extra`). É uma **aproximação
//!   inspirada** no fogo do Mantaflow/Blender (sem oxigênio/estequiometria nem frente de
//!   chama resolvida) — paridade exata/tuning ficam para a validação M6. O cache `.tsteam`
//!   grava v1 (compatível com o legado) com fogo desligado e v2 com `fuel`/`burn` quando
//!   habilitado; o render M4 ganha emissão/glow de chama por
//!   [`VolumeRenderOpts::fire_emission`]/[`VolumeRenderOpts::fire_glow`] alimentada por
//!   temperatura/combustível/queima, sem alterar nada com fogo desligado.
//!
//! ## Parâmetros derivados do village
//!
//! [`SmokeConfig::default`] / [`SmokeConfig::village`] usam os valores de
//! `steam_sim.py` (variantes 0, 1 e 2): domínio em caixa com origem `(-2.6, -sy/2, -0.3)` e
//! tamanhos `(16,11,18)`, `(13,9,15)`, `(17,11,14)`; `alpha=0.35`, `beta=1.5`,
//! `vorticity=0.18`; dissolve ligado com velocidade `78` e curva logarítmica; `noise_scale=2`,
//! `noise_strength=1.6`, `noise_pos_scale=1.6`, `noise_time_anim=0.25`; todas as fronteiras
//! abertas (`use_collision_border_* = False`), `cfl_condition=4`, no máximo 4 subpassos; emissor
//! em `(0, 0, 0.35)` com raio `r`, achatamento Z `0.25`, densidade `1`, temperatura `1.6`,
//! velocidade `(0, 0, vel)`; textura *Clouds* de escala `r·0.75` com contraste `2.4`; `flicker`
//! de densidade (`max(0.12, 1 - flick·rnd)` chaveado a cada 8 frames); vento com direção
//! `(sin 84°, 0, cos 84°)`, força/velocidade e rajada chaveada a cada 30 frames; turbulência
//! `1.5` com tamanho `2.2`.
//!
//! ### Decisões numéricas e mapeamentos próprios (documentados, sem simplificação muda)
//!
//! - **Unidades**: 1 unidade = 1 metro; **+Z para cima** (convenção do crate). O domínio é
//!   `[origin, origin + size]`; células podem não ser cúbicas (o Poisson usa coeficientes de
//!   volume/área reais: `c_x = dy·dz/dx`, etc.).
//! - **Empuxo**: aceleração vertical `+Z` igual a `alpha·densidade + beta·(temperatura −
//!   temperatura_ambiental)` (em `m/s²`), aplicada nas faces `w`. `alpha`/`beta` são adimensionais
//!   como no Blender; a escala de tempo fica por conta do `dt` (1/24 s por frame).
//! - **Dissolve**: `dissolve_speed` é a vida característica em frames na taxa `fps`
//!   (`tau = dissolve_speed / fps` segundos; `78` a 24 fps ⇒ `tau = 3.25 s`). Com
//!   `dissolve_log = true` a densidade decai exponencialmente (`exp(-dt/tau)`); com
//!   `false`, linear por subpasso (`max(0, 1 - dt/tau)`). A temperatura esfria
//!   exponencialmente a `cooling` (1/s).
//! - **Confinamento de vorticidade**: `f = vorticity · h · (N × ω)`, com `ω = curl(u)` no centro
//!   das células, `N = ∇|ω| / (|∇|ω|| + ε)` e `h = (dx·dy·dz)^(1/3)`; a força é repartida nas
//!   faces e integrada com `dt`.
//! - **Turbulência**: `curl` discreto de três potenciais de ruído 3D (`noise3`) amostrados em
//!   `p / escala_eddy`, com `escala_eddy = turbulence_scale · noise_scale / noise_pos_scale`
//!   (≈ 2.75 m no preset 0), amplitude `turbulence · noise_strength` e deslocamento temporal
//!   `t · noise_time_anim`. O resultado é um campo de aceleração praticamente livre de divergência.
//! - **Ruído *boiling* do emissor**: `n = noise3(p · noise_pos_scale / (noise_scale ·
//!   boil_scale) + off(seed, tempo))`, contraste `texture_contrast=2.4`, portão
//!   `clamp(1 − noise_strength + noise_strength·n_contraste, 0, 1)`; a injeção relaxa densidade,
//!   temperatura e velocidade em direção aos alvos dentro do elipsoide (taxa `stiffness` /
//!   `velocity_stiffness`, integrada de forma exata `1 − exp(-k·dt)`), sem remover fumaça já
//!   existente. `flicker` e rajadas de vento usam um hash determinístico (`splitmix64`) derivado
//!   de `seed` e do número do frame — nada de `rand` global.
//! - **Vento**: arrasto exponencial das faces em direção a `wind · rajada(frame)` com taxa
//!   `wind_coupling`; no preset, a força `.62` do Blender é convertida em velocidade-alvo
//!   `0.62 · 3 ≈ 1.86 m/s` (fator de escala próprio, documentado).
//! - **Advecção**: velocidade com semi-Lagrangiano RK2 (incondicionalmente estável); escalares
//!   com o mesmo backtrace e, por padrão (`Advection::MacCormack`), correção de MacCormack com
//!   limitador `min/max` nos 8 cantos do estêncil de origem. Em fronteira aberta, amostras fora
//!   do domínio valem zero (saída livre/vácuo); em fronteira fechada, extrapolação de gradiente
//!   nulo e velocidade normal zero na parede.
//! - **Projeção**: Poisson discreto `A p = -θ·div/dt` (forma integral, `θ = dx·dy·dz`), com
//!   Dirichlet `p=0` nas faces abertas (face fantasma a `d/2`, coeficiente `2·c`) e Neumann nas
//!   fechadas; resolvido por CG pré-condicionado pela diagonal até `pressure_tol` relativo ou
//!   `pressure_max_iter`. O campo entra sem pressão acumulada (palpite inicial zero).
//! - **CFL**: `n = clamp(ceil(CFL / cfl_condition), 1, max_substeps)` subpassos de `dt/n`;
//!   `CFL = v_max·dt / min(dx,dy,dz)`. Como o esquema é semi-Lagrangiano com limitador, mesmo
//!   que o teto de subpassos seja atingido o passo continua estável (apenas menos exato).
//! - **Cache `.tsteam`**: guarda densidade e temperatura (não velocidade), `f32` exato por frame;
//!   `frame` e `time` ficam nos metadados JSON. É o suficiente para o render volumétrico M4;
//!   restaurar um frame zera as velocidades (documentado em [`SmokeSim::load_frame`]). Com o
//!   fogo M7 ligado grava v2 com `fuel`/`burn` por frame; o leitor continua aceitando v1.
//! - **Render M4 (modelo de transporte, aproximação documentada do `steam.py`)**: o shader
//!   clássico é uma aproximação explícita inspirada no material Principled Volume + erode/glow
//!   do plano §5; para a fórmula lida diretamente de `source/fx/steam.py`, use
//!   [`VolumeRenderOpts::steam_style`] (ver a seção de paridade dirigida abaixo):
//!   - densidade bruta `d0 = clamp(trilinear(densidade), 0, 8)`; fora da caixa é zero (mesmo em
//!     fronteiras fechadas, pois o volume renderizado é limitado à caixa);
//!   - ruído `n = noise3(u·noise_scale·1.6 + off)` com `u` normalizado pela caixa e `off`
//!     determinístico de `seed`/`frame`; portão `gate = clamp((n−0.5)·noise_strength + 0.5, 0,
//!     1)`; erode `d = clamp((d0 − erode·(1−gate)) / (1 − erode·(1−gate)), 0, d0)` (com
//!     `erode=0` a densidade não é alterada);
//!   - extinção `σ_e = sigma·alpha·d` (1/m), albedo de espalhamento `albedo` (σ_s = albedo·σ_e),
//!     transmittância de Beer-Lambert `T = exp(−∫σ_e ds)`;
//!   - fase Henyey-Greenstein normalizada `p(μ) = (1−g²)/(4π·(1+g²−2gμ)^{3/2})`, `g=0.45`
//!     (μ = direção do raio · direção do sol);
//!   - luz solar direta `sun_rad = cor_do_sol · força·0.55` (mesma calibração de `render.rs`;
//!     desligada com sol abaixo do horizonte/força zero) multiplicada pela visibilidade
//!     `S = exp(−∫σ_e ds)` ao longo da direção do sol até sair da caixa (marcha curta,
//!     `shadow_steps` passos, sem sombra quando `sun_shadow=false`); ambiente do céu
//!     isotrópico aproximado pela média de `SkyModel::radiance` em 5 direções (ou
//!     `opts.sky_ambient` sem `Shot`);
//!   - emissão térmica `t_eff = temperatura·beta`, `I(t) = t²/(1+t²/4)` (limitada, monótona) e
//!     rampa de corpo negro (âmbar → laranja → branco quente → branco azulado), coeficiente
//!     `j_e = emission·glow·I(t_eff)·d·blackbody(t_eff)` integrado exatamente no segmento
//!     homogêneo (`j_e/σ_e·(1−T)`);
//!   - integração front-to-back por segmento: `rgb += T·(albedo·(1−T_seg)·(p·S·sun_rad +
//!     sky_amb) + emissão)` e `T *= T_seg`, com `alpha = 1 − T_final`; `rgb` é **pré-multiplicado**
//!     (radiação acumulada, composição `rgb + fundo·(1−alpha)`); `depth` é a profundidade média
//!     ponderada pela extinção (0 se não houver opacidade). Jitter determinístico de pixel e de
//!     passo (`splitmix64`) e `spp` amostras por pixel em `rayon` por linhas.
//!   - Limitações honestas (M6/M7): ORDEM 1 (single scattering + ambiente do céu; sem bounces
//!     múltiplos além do ambiente), sem sombras de geometria da cena, sem VDB; o fogo opcional
//!     M7 (ver [`FireConfig`]) é uma aproximação de chama por temperatura/combustível/queima;
//!     a fidelidade visual ao `steam.py`/Mantaflow fica para a validação offline M6.
//!
//! ## Paridade dirigida com `steam_sim.py` e `steam.py` (além de `village`)
//!
//! - **Preset com resolução real**: [`SmokeConfig::steam_sim`] (NF padrão
//!   [`STEAM_SIM_DEFAULT_FRAMES`] = 430, o do `bake_all.sh`) e
//!   [`SmokeConfig::steam_sim_frames`] (`NF` exato do script) reproduzem os parâmetros de
//!   `steam_sim.py` e calculam a grade do domínio de gás pela regra do Blender/Mantaflow
//!   confirmada offline contra `smoke_validate::MANTAFLOW_VILLAGE_DIMS`: o maior lado recebe
//!   `resolution_max` voxels e os demais são proporcionais ao tamanho em metros,
//!   arredondados (`round`), com mínimo de 8 por eixo (`resolution_max=20` → `18×12×20`,
//!   `17×12×20`, `20×13×16`). `domain_type='GAS'`, `use_adaptive_domain=False`,
//!   cache OPENVDB/BLOSC e `cache_frame_start/end` são metadados de pipeline do Blender; o
//!   solver é sempre gás e o cache é `.tsteam`. `wind` segue a convenção já usada por
//!   [`SmokeConfig::village`]: direção `(sin 84°, 0, cos 84°)` (rotação de 84° em Y do +Z do
//!   WIND) e magnitude `P.wind·3`. No modo Python o vento/turbulência usam a conversão do
//!   Mantaflow: a força do WIND/TURBULENCE do Blender é `0.2·(strength·dir − flow·v)`
//!   adicionada à velocidade MAC por subpasso, convertida de grid-time para m/s por
//!   `2,5·max(size)/res_max`, e aplicada só em células com densidade > 0 (como o
//!   `update_effectors`); a turbulência usa um curl-noise determinístico normalizado RMS 1
//!   com arrasto `flow`. O empuxo segue o `smoke_script.h`: `9.81·(alpha·densidade +
//!   beta·temperatura)/max(size)` (em m/s²), e não `alpha/beta` adimensionais diretos.
//!   O `cooling` fica em 0 no preset (o gás do Mantaflow não resfria a fumaça; o dissolve
//!   logarítmico escala densidade e temperatura por `1 − 1/78` por passo). A energia cinética
//!   física assim obtida fica em ~0,75–1,20× a referência convertida para m/s (ver teste de
//!   paridade; as fixtures gravam a velocidade do VDB em unidades de grade).
//! - **RNG e keyframes Python**: [`PyRandom`] porta bit a bit o MT19937 do CPython 3
//!   (`random.seed(int)` via `init_by_array` + `genrand_res53` de 53 bits), testado contra
//!   saídas geradas offline do Python 3 para as seeds 3/11/29 (e 0 e 2³²). Os loops de
//!   keyframes do script são reproduzidos na ordem exata: `texture_offset=k·.11` e
//!   `density=max(.12, 1 - flick·random())` em `k=1,9,... < NF+8`; depois, no mesmo stream,
//!   `wind_factor=.7+.7·random()` em `k=1,31,... < NF+30`. O `NF` desloca o stream do vento
//!   porque conta as chaves de flicker — por isso `steam_frames` faz parte da config.
//!   **Interpolação**: port fiel das F-curves Bézier `AUTO_CLAMPED` do Blender com
//!   `auto_smoothing=CONT_ACCEL` (handles auto-clamped + passe de aceleração contínua
//!   resolvido por sistema tridiagonal com limites, `calchandleNurb_intern` +
//!   `bezier_handle_calc_smooth_fcurve`), extrapolação constante; validado contra os valores
//!   frame a frame das 3 variantes em `steam_ref` com erro < 1e-4.
//! - **Emissor em modo Python**: porta a textura CLOUDS real do Blender
//!   (`BLENDER_ORIGINAL`/`SOFT_NOISE`, `orgBlenderNoise`, `noise_depth=2` = 3 octaves,
//!   `contrast=2.4`, `use_clamp=False`) e o inflow `flow_source='MESH'` do
//!   `steam_sim.py`: mesh UV-sphere achatada (24 segmentos × 12 anéis, escala Z 0,25) em
//!   coordenadas de célula, distância geométrica do centro de cada célula ao mesh,
//!   `strength=sqrt(1−dist/1.0)` para `dist<1` (`surface_distance=1.0`), `tin` amostrado em
//!   `((i−fcx)/nx, (j−fcy)/ny, (k−fcz)/nz − texture_offset)/texture_size`, `emissão =
//!   strength·tin·density_key`. `subframes=2` é reproduzido pelo máximo do mapa de emissão
//!   em 3 sub-tempos do frame (`f−1+1/3`, `f−1+2/3`, `f`) como no `bb_combineMaps`; a
//!   densidade sobe para `max(atual, emissão)` (modo absoluto do `apply_inflow_fields`), a
//!   temperatura para `1.6` onde a emissão é positiva, e a velocidade inicial é interpolada
//!   do centro das células para as faces MAC com o limitador `KnAddForceIfLower` do
//!   Mantaflow. A camada de índice 0 por eixo não recebe inflow (observado nas fixtures).
//!   No modo clássico (`KeyframeRng::SplitMix64`) todo o código antigo é preservado (testes
//!   antigos bit a bit). `time_scale` multiplica o `dt` do passo (1.0 no script).
//! - **`density_noise` (`use_noise=True`)**: o Mantaflow mantém uma segunda grade 2×
//!   advectada com wavelet noise e a exporta como atributo `density_noise`; **isso não é
//!   implementado fielmente nesta rodada** (custaria 8× células por frame e mudaria o
//!   payload do cache v1/v2). Em vez de fingir paridade, há uma aproximação procedural
//!   determinística: densidade base trilinear × detalhe `fbm3`/`noise3` de 3 octaves em
//!   frequência 2×, animado por `time·noise_time_anim`, com ganho global 2,15 para aproximar
//!   a mediana da grade fina (`mass_noise ≈ 2,0–2,2× mass`, `max_density_noise ≈ 1,5–2,1×
//!   max_density` nas fixtures; medido ~0,67–1,01× e ~0,83–1,24× após o ganho), exposta em
//!   [`SmokeFrame::sample_density_noise`]/[`SmokeFrame::density_noise_field`],
//!   [`SmokeSim::sample_density_noise`]/[`SmokeSim::density_noise_field`] e
//!   [`Fields::sample_density_noise`]/[`Fields::density_noise_field`] (2× resolução). O
//!   cache `.tsteam` v1/v2 continua legível e com o mesmo layout; `SmokeFrame` manteve a
//!   estrutura (outros módulos a constroem literalmente), sem campo novo.
//! - **Render `steam_style`**: [`VolumeRenderOpts::steam_style`] aplica a fórmula real de
//!   `steam.py`: `erode=max(noise3D(coord+offset(frame))-.39,0)·.84`,
//!   `densidade=max(densidade_noise-erode,0)·3.4·steam_density_user/steam_scale`, cor de
//!   espalhamento `(.96,.965,.975)`, anisotropia `.45`, emissão
//!   `(.82,.88,1)·densidade·steam_glow` (padrão `.045`) e offset
//!   `(-1.5·frame/24, 0, -1.7·frame/24)` (frames 0→241 lineares do Mapping). A Noise 3D
//!   do Blender (`scale=1.15`, `detail=5`, `roughness=.62`, `distortion=.9`) é aproximada
//!   por `blender_noise3_approx`: 5 octaves de `math::noise3` com distorção de domínio
//!   (não é o Perlin nativo). `densidade_noise` no render usa a densidade base (× detalhe
//!   procedural quando `config.use_noise`). O transporte é single-scattering + ambiente do
//!   céu + glow (sem os 2 bounces do Cycles); com `steam_style=false` o render clássico é
//!   preservado bit a bit.
//!
//! ## O que ainda **não** está implementado (M6–M7 restantes)
//!
//! - **M6 — validação**: captura offline de estatísticas do Mantaflow/Blender, comparação de
//!   massa/centroide/energia/sequência e validação visual por frame + benchmarks; paridade
//!   visual do render M4 (múltiplos bounces, shader fiel ao `steam.py`, integração atmos/grade)
//!   e calibração do fogo M7 contra referências.
//! - **M7 restante**: FLIP/líquido, malhas de fumaça, domínio adaptativo e exportação VDB
//!   (subconjunto de densidade para interoperar com o pipeline original), além de refinamentos
//!   de fogo (oxigênio/estequiometria, frente de chama, chama como campo separado).
//! - **UI (M5)**: este módulo entrega só a API de bake/preview (sem card nem widgets); o card de
//!   steam no estúdio, timeline/play e a combinação com `steam.json`/`smoke_spots` ficam na UI.
//!
//! Nada aqui depende de UI; o módulo é somente biblioteca.

use crate::grade;
use crate::math::{fbm3, noise3, smoothstep};
use crate::project::Shot;
use crate::render::{Camera, SkyModel};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Número máximo de células aceito na configuração (proteção contra alocações absurdas).
pub const MAX_CELLS: usize = 16_000_000;

/// Extensão convencional dos caches de fumaça (formato [`SmokeCache`]).
pub const CACHE_EXTENSION: &str = "tsteam";

const CACHE_MAGIC: &[u8; 6] = b"TSTEAM";
const CACHE_VERSION_V1: u32 = 1;
const CACHE_VERSION_V2: u32 = 2;
/// Campos escalares por célula e por frame no payload de cache (`densidade, temperatura`
/// na v1; `+ combustível, queima` na v2).
const CACHE_FIELDS_V1: usize = 2;
const CACHE_FIELDS_V2: usize = 4;

// ================================================================== erros

/// Erros do solver, do cache, do render e do bake de fumaça (M1–M5).
#[derive(Debug, Clone, PartialEq)]
pub enum SmokeError {
    /// Configuração inválida (resolução zero, caixa degenerada, parâmetro não finito etc.).
    InvalidConfig(String),
    /// Passo de tempo inválido (`dt` não finito ou `<= 0`).
    InvalidDt(f32),
    /// Cache `.tsteam` inválido, truncado, corrompido ou com versão/dimensões incompatíveis.
    InvalidCache(String),
    /// Falha de leitura/escrita em disco.
    Io {
        /// Caminho do arquivo envolvido.
        path: String,
        /// Mensagem do sistema operacional.
        message: String,
    },
    /// Bake cancelado pelo chamador via `AtomicBool` (nenhum cache parcial é devolvido).
    Cancelled,
}

impl fmt::Display for SmokeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SmokeError::InvalidConfig(m) => write!(f, "configuração de fumaça inválida: {m}"),
            SmokeError::InvalidDt(dt) => {
                write!(f, "dt inválido: {dt} (precisa ser finito e maior que zero)")
            }
            SmokeError::InvalidCache(m) => write!(f, "cache .tsteam inválido: {m}"),
            SmokeError::Io { path, message } => {
                write!(f, "erro de E/S em '{path}': {message}")
            }
            SmokeError::Cancelled => write!(f, "bake de fumaça cancelado"),
        }
    }
}

impl std::error::Error for SmokeError {}

// ================================================================== configuração

/// Condição de fronteira de uma face do domínio.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Boundary {
    /// Fronteira aberta: `p=0` (Dirichlet) na face, saída livre de massa/energia; amostras fora
    /// do domínio através desta face valem zero.
    Open,
    /// Fronteira fechada: parede (velocidade normal zero, `∂p/∂n = 0`, gradiente nulo para
    /// escalares) — equivale a `use_collision_border_* = True` no Blender.
    Closed,
}

/// Fronteiras por face da caixa (ordem `x_min, x_max, y_min, y_max, z_min, z_max`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Boundaries {
    /// Face `x = origin.x`.
    pub x_min: Boundary,
    /// Face `x = origin.x + size.x`.
    pub x_max: Boundary,
    /// Face `y = origin.y`.
    pub y_min: Boundary,
    /// Face `y = origin.y + size.y`.
    pub y_max: Boundary,
    /// Face `z = origin.z`.
    pub z_min: Boundary,
    /// Face `z = origin.z + size.z`.
    pub z_max: Boundary,
}

impl Boundaries {
    /// Todas as faces abertas (padrão do village: `use_collision_border_* = False`).
    pub const fn open() -> Self {
        Self::all(Boundary::Open)
    }

    /// Todas as faces fechadas (caixa com paredes).
    pub const fn closed() -> Self {
        Self::all(Boundary::Closed)
    }

    /// Aplica a mesma condição às seis faces.
    pub const fn all(b: Boundary) -> Self {
        Boundaries {
            x_min: b,
            x_max: b,
            y_min: b,
            y_max: b,
            z_min: b,
            z_max: b,
        }
    }
}

impl Default for Boundaries {
    fn default() -> Self {
        Self::open()
    }
}

/// Esquema de advecção dos escalares (densidade e temperatura).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Advection {
    /// Semi-Lagrangiano puro com backtrace RK2 (estável, mais difusivo).
    SemiLagrangian,
    /// Semi-Lagrangiano + correção de MacCormack com limitador `min/max` no estêncil de origem
    /// (menos difusivo; a velocidade continua com semi-Lagrangiano RK2).
    MacCormack,
}

/// Configuração do modelo opcional de fogo/combustão (Mantaflow-Rust **M7**).
///
/// **Desligado por padrão** (`enabled = false`): quando desligado, o solver não executa
/// advecção, injeção, reação nem dissipação de combustível, e o render M4 não avalia chama —
/// o comportamento e os bytes de cache v1 de M1–M5 permanecem idênticos bit a bit.
///
/// Modelo (aproximação inspirada no fogo do Mantaflow/Blender, **não** uma paridade exata;
/// a validação/tuning contra referências fica para o M6):
/// - o combustível `fuel` é um escalar no centro das células, advectado pelo mesmo esquema
///   semi-Lagrangiano/MacCormack da densidade e da temperatura;
/// - em cada subpasso, se `T > ignition_temperature` e `fuel > 0`, uma fração exponencial
///   `1 − exp(−burn_rate·dt)` do combustível é consumida (taxa `burn_rate` em 1/s);
/// - cada unidade queimada libera `heat_release` de temperatura (`T += queimado·heat_release`,
///   limitada a `max_temperature` se for > 0), produz fuligem/densidade `queimado·soot`,
///   consome densidade de fumaça `queimado·density_consumption` (limitada a zero) e registra
///   a taxa instantânea em [`Fields::burn`] (unidades de combustível por segundo);
/// - `cooling_extra` (1/s) soma-se ao resfriamento exponencial da temperatura e
///   `fuel_dissipation` (1/s) dissipa o combustível não queimado.
///
/// Aproximações declaradas: sem campo separado de oxigênio/estequiometria, sem frente de
/// chama resolvida (ignição por limiar de temperatura, com o emissor servindo de fonte
/// quente), sem radiação de chama acoplada ao solver; o render M4 aproxima a chama a partir
/// de temperatura/combustível/taxa de queima ([`VolumeRenderOpts::fire_emission`]).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FireConfig {
    /// Liga/desliga fogo e combustão (padrão `false`; desligado preserva M1–M5 bit a bit).
    pub enabled: bool,
    /// Temperatura mínima (unidades do solver) para o combustível queimar;
    /// o consumo só ocorre com `temperatura > ignition_temperature`.
    pub ignition_temperature: f32,
    /// Alvo de combustível injetado pelo emissor quando `EmitterConfig::fuel == 0`
    /// (densidade de combustível; 0 desliga a injeção de fuel).
    pub fuel_emission: f32,
    /// Taxa de queima do combustível acima da ignição (1/s); 0 desliga a reação.
    pub burn_rate: f32,
    /// Calor liberado por unidade de combustível queimada (acréscimo de temperatura).
    pub heat_release: f32,
    /// Densidade de fuligem/fumaça produzida por unidade de combustível queimada.
    pub soot: f32,
    /// Densidade de fumaça consumida por unidade de combustível queimada.
    pub density_consumption: f32,
    /// Resfriamento extra exponencial da temperatura quando o fogo está ligado (1/s; 0 desliga).
    pub cooling_extra: f32,
    /// Dissipação exponencial do combustível não queimado (1/s; 0 desliga).
    pub fuel_dissipation: f32,
    /// Teto de temperatura após a liberação de calor (`0` = sem teto).
    pub max_temperature: f32,
}

impl Default for FireConfig {
    fn default() -> Self {
        FireConfig {
            enabled: false,
            ignition_temperature: 1.0,
            fuel_emission: 0.0,
            burn_rate: 2.0,
            heat_release: 2.0,
            soot: 0.25,
            density_consumption: 0.0,
            cooling_extra: 0.0,
            fuel_dissipation: 0.0,
            max_temperature: 16.0,
        }
    }
}

#[inline]
fn f32_e_zero(v: &f32) -> bool {
    *v == 0.0
}

#[inline]
fn f32_e_um(v: &f32) -> bool {
    *v == 1.0
}

#[inline]
fn bool_e_falso(v: &bool) -> bool {
    !*v
}

#[inline]
fn u32_e_zero(v: &u32) -> bool {
    *v == 0
}

fn um_f32() -> f32 {
    1.0
}

fn subframes_padrao() -> u32 {
    2
}

fn subframes_e_padrao(v: &u32) -> bool {
    *v == 2
}

fn wind_flow_padrao() -> f32 {
    0.6
}

fn wind_flow_e_padrao(v: &f32) -> bool {
    *v == 0.6
}

fn wind_noise_padrao() -> f32 {
    1.2
}

fn wind_noise_e_padrao(v: &f32) -> bool {
    *v == 1.2
}

fn turbulence_flow_padrao() -> f32 {
    0.4
}

fn turbulence_flow_e_padrao(v: &f32) -> bool {
    *v == 0.4
}

#[inline]
fn fire_e_padrao(f: &FireConfig) -> bool {
    *f == FireConfig::default()
}

/// Fonte de RNG e keyframes do emissor/vento.
///
/// - [`KeyframeRng::SplitMix64`] (padrão): comportamento clássico M1–M7 com hash
///   `splitmix64` e interpolação linear entre chaves em `1 + m·intervalo`.
/// - [`KeyframeRng::PythonMt19937`]: paridade dirigida ao `steam_sim.py`, com MT19937 fiel ao
///   CPython 3 (`random.seed(int)`/`random.random()`), keyframes de `texture_offset`, densidade
///   do emissor a cada 8 frames e força do vento a cada 30 frames, na ordem exata do script.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum KeyframeRng {
    /// Hash determinístico `splitmix64` (comportamento anterior; inalterado).
    #[default]
    SplitMix64,
    /// MT19937 do CPython 3 com o stream de keyframes do `steam_sim.py`.
    PythonMt19937,
}

fn keyframe_rng_e_padrao(k: &KeyframeRng) -> bool {
    *k == KeyframeRng::SplitMix64
}

/// Parâmetros do emissor de vapor (esfera achatada em elipsoide + ruído *boiling*).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct EmitterConfig {
    /// Liga/desliga a injeção (densidade, temperatura e velocidade).
    pub enabled: bool,
    /// Centro do elipsoide, em metros no mundo.
    pub center: [f32; 3],
    /// Raio horizontal (X e Y) em metros.
    pub radius: f32,
    /// Achatamento em Z: o semieixo vertical é `radius * flatten` (0.25 = disco achatado).
    pub flatten: f32,
    /// Densidade alvo dentro do emissor (× `flicker` × portão de ruído).
    pub density: f32,
    /// Temperatura alvo dentro do emissor.
    pub temperature: f32,
    /// Velocidade inicial imposta às faces dentro do emissor (direção e módulo, m/s).
    pub velocity: [f32; 3],
    /// Taxa de relaxação de densidade/temperatura na injeção (1/s).
    pub stiffness: f32,
    /// Taxa de relaxação de velocidade na injeção (1/s).
    pub velocity_stiffness: f32,
    /// Profundidade do `flicker` de densidade (0 desliga; 0.5 = preset 0 do village).
    pub flicker: f32,
    /// Intervalo em frames entre chaves do `flicker` (0 desliga o flicker).
    pub flicker_interval: u32,
    /// Tamanho característico do grumo de ruído *boiling* em metros (`r·0.75` no script).
    pub boil_scale: f32,
    /// Velocidade de deslocamento do ruído *boiling* no modo clássico (células de ruído por
    /// segundo; no script `0.11` a cada 8 frames a 24 fps ≈ `0.33/s`). No modo
    /// [`KeyframeRng::PythonMt19937`] o deslocamento vem das keyframes reais de
    /// `texture_offset` (a cada 8 frames).
    pub boil_rate: f32,
    /// Contraste aplicado ao ruído *boiling* antes do portão (2.4 no script).
    pub texture_contrast: f32,
    /// Alvo de combustível injetado pelo emissor quando o fogo está ligado (com a mesma
    /// relaxação `stiffness` da densidade/temperatura). `0` desliga a injeção direta e usa
    /// [`FireConfig::fuel_emission`] como alvo (se houver).
    #[serde(default, skip_serializing_if = "f32_e_zero")]
    pub fuel: f32,
    /// Subpassos de inflow por frame (`subframes=2` no `steam_sim.py`). No modo
    /// [`KeyframeRng::PythonMt19937`] a taxa de relaxação de densidade/temperatura/velocidade
    /// é multiplicada por `subframes` (aproximação de duas injeções por frame); no modo
    /// clássico o campo é ignorado e o comportamento anterior fica intacto.
    #[serde(
        default = "subframes_padrao",
        skip_serializing_if = "subframes_e_padrao"
    )]
    pub subframes: u32,
    /// Escala da textura procedural do emissor (`texture_size=1.0` no script); multiplica o
    /// tamanho do grumo de ruído no modo Python.
    #[serde(default = "um_f32", skip_serializing_if = "f32_e_um")]
    pub texture_size: f32,
}

impl EmitterConfig {
    /// Emissor padrão derivado da variante 0 do village.
    fn base() -> Self {
        EmitterConfig {
            enabled: true,
            center: [0.0, 0.0, 0.35],
            radius: 1.25,
            flatten: 0.25,
            density: 1.0,
            temperature: 1.6,
            velocity: [0.0, 0.0, 4.2],
            stiffness: 40.0,
            velocity_stiffness: 40.0,
            flicker: 0.5,
            flicker_interval: 8,
            boil_scale: 1.25 * 0.75,
            boil_rate: 0.33,
            texture_contrast: 2.4,
            fuel: 0.0,
            subframes: 2,
            texture_size: 1.0,
        }
    }
}

/// Número de frames padrão (`NF=430`, o valor de `fx/bake_all.sh`) usado por
/// [`SmokeConfig::steam_sim`] ao gerar as keyframes Python/MT19937.
pub const STEAM_SIM_DEFAULT_FRAMES: u32 = 430;

/// Presets de `steam_sim.py` (variante → `(sx, sy, sz, r, vel, wind, flick, seed)`).
fn steam_preset(variant: usize) -> Option<&'static (f32, f32, f32, f32, f32, f32, f32, u32)> {
    const PRESETS: [(f32, f32, f32, f32, f32, f32, f32, u32); 3] = [
        (16.0, 11.0, 18.0, 1.25, 4.2, 0.62, 0.5, 3),
        (13.0, 9.0, 15.0, 0.62, 5.0, 0.50, 0.7, 11),
        (17.0, 11.0, 14.0, 1.6, 2.6, 0.55, 0.55, 29),
    ];
    PRESETS.get(variant)
}

/// Configuração completa do solver de fumaça/vapor (M1 + M2 + cache).
///
/// Todos os campos são públicos e serializáveis; use [`SmokeConfig::village`] para obter os
/// presets derivados de `steam_sim.py` ou [`SmokeConfig::default`] (variante 0).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmokeConfig {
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
    /// Taxa de frames por segundo usada para converter `dissolve_speed` e animar o ruído.
    pub fps: f32,
    /// Escala temporal da simulação (`time_scale=1.0` no script; multiplica o `dt` do passo).
    #[serde(default = "um_f32", skip_serializing_if = "f32_e_um")]
    pub time_scale: f32,
    // ----- física do gás
    /// Empuxo por densidade (`alpha` do Blender; 0.35 no village).
    pub alpha: f32,
    /// Empuxo por temperatura (`beta` do Blender; 1.5 no village).
    pub beta: f32,
    /// Temperatura ambiente subtraída no empuxo (0 nos presets).
    pub temperature_ambient: f32,
    /// Força do confinamento de vorticidade (`vorticity`; 0.18 no village; 0 desliga).
    pub vorticity: f32,
    /// Resfriamento exponencial da temperatura (1/s; 0 desliga).
    pub cooling: f32,
    /// Amortecimento exponencial da velocidade (1/s; 0 desliga).
    pub velocity_damping: f32,
    /// Liga/desliga o dissolve da densidade.
    pub dissolve_smoke: bool,
    /// Vida característica do dissolve em frames na taxa `fps` (`78` no village).
    pub dissolve_speed: f32,
    /// Curva do dissolve: exponencial (`true`, modo log do Mantaflow) ou linear (`false`).
    pub dissolve_log: bool,
    /// Esquema de advecção dos escalares.
    pub advection: Advection,
    /// Condições de fronteira por face (village: todas abertas).
    pub boundaries: Boundaries,
    // ----- CFL e projeção
    /// CFL máximo por subpasso (`cfl_condition=4` no village).
    pub cfl_condition: f32,
    /// Número máximo de subpassos por frame (`timesteps_max=4` no village).
    pub max_substeps: u32,
    /// Iterações máximas do gradiente conjugado por projeção.
    pub pressure_max_iter: u32,
    /// Tolerância relativa do resíduo do CG (residual final / resíduo inicial).
    pub pressure_tol: f32,
    // ----- ruído (parâmetros `noise_*` do village)
    /// Escala base do ruído (2.0 no village).
    pub noise_scale: f32,
    /// Intensidade/contraste do ruído (1.6 no village; também modula a turbulência e o emissor).
    pub noise_strength: f32,
    /// Multiplicador de frequência espacial do ruído (1.6 no village).
    pub noise_pos_scale: f32,
    /// Velocidade de animação temporal do ruído de turbulência (0.25 no village).
    pub noise_time_anim: f32,
    /// Liga o campo fino `density_noise` (`use_noise=True` no script; aproximação procedural
    /// 2× documentada em [`SmokeFrame::density_noise_field`] — não é um campo advectado nem
    /// faz parte do payload do cache `.tsteam`).
    #[serde(default, skip_serializing_if = "bool_e_falso")]
    pub use_noise: bool,
    // ----- vento e turbulência
    /// Velocidade-alvo do vento em m/s (preset 0: `0.62·3` na direção `(sin 84°,0,cos 84°)`).
    pub wind: [f32; 3],
    /// Taxa de arrasto em direção ao vento (1/s; 0 desliga).
    pub wind_coupling: f32,
    /// Intervalo em frames das chaves de rajada de vento (30 no village; 0 desliga).
    pub wind_keyframe_interval: u32,
    /// Amplitude da variação de rajada (1.0 reproduz `0.7 + 0.7·rnd` do script; 0 desliga).
    pub wind_variation: f32,
    /// `flow` do campo WIND no script (0.6; metadado de paridade — o acoplamento do solver
    /// continua em [`SmokeConfig::wind_coupling`], que também é 0.6 no preset).
    #[serde(
        default = "wind_flow_padrao",
        skip_serializing_if = "wind_flow_e_padrao"
    )]
    pub wind_flow: f32,
    /// `noise` do campo WIND no script (1.2; metadado de paridade — o ruído do vento é
    /// representado pela turbulência curl-noise separada, não como campo somado ao arrasto).
    #[serde(
        default = "wind_noise_padrao",
        skip_serializing_if = "wind_noise_e_padrao"
    )]
    pub wind_noise: f32,
    /// Aceleração característica da turbulência (1.5 no village; 0 desliga).
    pub turbulence: f32,
    /// Tamanho base dos redemoinhos de turbulência em metros (2.2 no village).
    pub turbulence_scale: f32,
    /// `flow` do campo TURBULENCE no script (0.4; metadado de paridade, aproximado pelo curl
    /// de ruído do solver).
    #[serde(
        default = "turbulence_flow_padrao",
        skip_serializing_if = "turbulence_flow_e_padrao"
    )]
    pub turbulence_flow: f32,
    /// Semente determinística de emissor, flicker, vento e turbulência.
    pub seed: u32,
    /// Fonte de RNG/keyframes (clássico splitmix ou MT19937 Python fiel ao script).
    #[serde(default, skip_serializing_if = "keyframe_rng_e_padrao")]
    pub keyframe_rng: KeyframeRng,
    /// Número de frames (`NF`) do bake usados para gerar as keyframes do script (quantas
    /// chaves de flicker são sorteadas antes das chaves de vento); 0 no modo clássico.
    #[serde(default, skip_serializing_if = "u32_e_zero")]
    pub steam_frames: u32,
    /// Modelo opcional de fogo/combustão (M7; desligado por padrão).
    #[serde(default, skip_serializing_if = "fire_e_padrao")]
    pub fire: FireConfig,
    /// Parâmetros do emissor de vapor.
    pub emitter: EmitterConfig,
}

impl SmokeConfig {
    fn base() -> Self {
        let ang = 84.0f32.to_radians();
        let wind_speed = 0.62 * 3.0;
        SmokeConfig {
            origin: [-2.6, -5.5, -0.3],
            size: [16.0, 11.0, 18.0],
            nx: 32,
            ny: 24,
            nz: 36,
            fps: 24.0,
            time_scale: 1.0,
            alpha: 0.35,
            beta: 1.5,
            temperature_ambient: 0.0,
            vorticity: 0.18,
            cooling: 0.6,
            velocity_damping: 0.0,
            dissolve_smoke: true,
            dissolve_speed: 78.0,
            dissolve_log: true,
            advection: Advection::MacCormack,
            boundaries: Boundaries::open(),
            cfl_condition: 4.0,
            max_substeps: 4,
            pressure_max_iter: 80,
            pressure_tol: 1e-3,
            noise_scale: 2.0,
            noise_strength: 1.6,
            noise_pos_scale: 1.6,
            noise_time_anim: 0.25,
            use_noise: false,
            wind: [wind_speed * ang.sin(), 0.0, wind_speed * ang.cos()],
            wind_coupling: 0.6,
            wind_keyframe_interval: 30,
            wind_variation: 1.0,
            wind_flow: 0.6,
            wind_noise: 1.2,
            turbulence: 1.5,
            turbulence_scale: 2.2,
            turbulence_flow: 0.4,
            seed: 3,
            keyframe_rng: KeyframeRng::SplitMix64,
            steam_frames: 0,
            fire: FireConfig::default(),
            emitter: EmitterConfig::base(),
        }
    }

    /// Preset do village correspondente a `steam_sim.py` (`variant` 0, 1 ou 2).
    ///
    /// | variante | caixa (m) | raio | vel. (m/s) | vento | flicker | seed |
    /// |---|---|---|---|---|---|---|
    /// | 0 — exaustor grande | 16×11×18 | 1.25 | 4.2 | 0.62 | 0.5 | 3 |
    /// | 1 — chaminé/vent | 13×9×15 | 0.62 | 5.0 | 0.50 | 0.7 | 11 |
    /// | 2 — vazamento largo | 17×11×14 | 1.6 | 2.6 | 0.55 | 0.55 | 29 |
    ///
    /// Devolve `None` para variantes fora de `0..=2`.
    pub fn village(variant: usize) -> Option<Self> {
        let &(sx, sy, sz, r, vel, wind, flick, seed) = steam_preset(variant)?;
        let mut c = SmokeConfig::base();
        let ang = 84.0f32.to_radians();
        let wind_speed = wind * 3.0;
        c.origin = [-2.6, -sy * 0.5, -0.3];
        c.size = [sx, sy, sz];
        c.seed = seed;
        c.wind = [wind_speed * ang.sin(), 0.0, wind_speed * ang.cos()];
        c.emitter.radius = r;
        c.emitter.velocity = [0.0, 0.0, vel];
        c.emitter.flicker = flick;
        c.emitter.boil_scale = r * 0.75;
        Some(c)
    }

    /// Preset fiel ao `steam_sim.py` variante `0..=2` com resolução de domínio
    /// `resolution_max` (caminho antigo fixava 32×24×36).
    ///
    /// # Regra de resolução (confirmada offline contra o Blender 5.3.1/Mantaflow)
    ///
    /// `resolution_max` é o número de voxels do **maior lado** da caixa; os outros eixos são
    /// proporcionais ao tamanho em metros, arredondados para o inteiro mais próximo
    /// (`round(resolution_max · size_i / max(size))`). A captura offline de
    /// `smoke_validate::MANTAFLOW_VILLAGE_DIMS` com `resolution_max = 20` produz
    /// `18×12×20`, `17×12×20` e `20×13×16` para as variantes 0, 1 e 2 — exatamente o que esta
    /// fórmula reproduz (16/18·20=17,78→18; 11/18·20=12,22→12; 13/15·20=17,33→17; 9/15·20=12;
    /// 11/17·20=12,94→13; 14/17·20=16,47→16). O mínimo do Blender para `resolution_max` é 8
    /// (e cada eixo é limitado a pelo menos 8 células aqui, para nunca gerar grade degenerada).
    ///
    /// # Parâmetros do script
    ///
    /// - domínio `GAS` (este solver é sempre gás), caixa `size` e origem `(-2.6, -sy/2, -0.3)`;
    /// - `alpha=.35`, `beta=1.5`, `vorticity=.18`, dissolve `78` log, fronteiras todas abertas
    ///   (`use_collision_border_* = False`), CFL 4, teto 4 subpassos, `time_scale=1`;
    /// - `use_noise=True`, `noise_scale=2`, `noise_strength=1.6`, `noise_pos_scale=1.6`,
    ///   `noise_time_anim=.25`;
    /// - emissor em `(0,0,.35)`, raio `r`, achatamento `.25`, densidade `1.0`, temperatura
    ///   `1.6`, velocidade `(0,0,vel)`, `subframes=2`, textura CLOUDS real do Blender
    ///   (`BLENDER_ORIGINAL`, `SOFT_NOISE`, `noise_depth=2`, `contrast=2.4`, sem clamp) em
    ///   `boil_scale=r·.75`, `texture_contrast=2.4`, `texture_size=1`, flicker a cada 8
    ///   frames; no modo Python o inflow usa o mesh UV-sphere achatado (24×12) em coordenadas
    ///   de célula, `surface_distance=1.0` célula, máxima emissão dos sub-tempos
    ///   (`f−1+1/3, f−1+2/3, f`), T=1.6 onde emite, `max(atual, emissão·density)` e velocidade
    ///   inicial `KnAddForceIfLower` nas faces MAC;
    /// - vento `strength=P.wind` no script; `wind` guarda `P.wind·3` na direção
    ///   `(sin 84°, 0, cos 84°)` (rotação de 84° em Y do +Z do objeto WIND no Blender); no
    ///   modo Python a força é `0.2·(strength·dir·falloff − flow·v)` por subpasso (escalada
    ///   de grid-time para m/s por `2,5·max(size)/res_max`), só em células com densidade > 0,
    ///   com `wind_flow=.6`, `wind_noise=1.2`, rajada chaveada a cada 30 frames; `cooling=0`
    ///   (o gás do Mantaflow não resfria a fumaça);
    /// - turbulência `strength=1.5`, `size=2.2`, `flow=.4`, `seed=P.seed`; `seed` do script nas
    ///   keyframes Python (MT19937) e no ruído; no modo Python o curl-noise é normalizado
    ///   (RMS 1) e aplicado com a mesma conversão de força (arrasto `flow`) só em células
    ///   com densidade > 0; o empuxo usa `9,81·(alpha·d+beta·T)/max(size)`.
    ///
    /// `steam_frames` (NF do script) precisa ser conhecido para o stream do RNG das rajadas:
    /// esta função usa [`STEAM_SIM_DEFAULT_FRAMES`] (`430`, o NF do `bake_all.sh`). Para um NF
    /// exato use [`SmokeConfig::steam_sim_frames`].
    pub fn steam_sim(variant: usize, resolution_max: usize) -> Option<Self> {
        Self::steam_sim_frames(variant, resolution_max, STEAM_SIM_DEFAULT_FRAMES)
    }

    /// Igual a [`SmokeConfig::steam_sim`], com o número exato de frames `NF` do script
    /// (`steam_sim.py -- <variant> <res> <NF>`). `NF` determina quantas chaves de flicker são
    /// sorteadas (k=1,9,... < NF+8) antes das chaves de vento (k=1,31,... < NF+30).
    pub fn steam_sim_frames(variant: usize, resolution_max: usize, frames: u32) -> Option<Self> {
        let &(sx, sy, sz, r, vel, _wind, flick, seed) = steam_preset(variant)?;
        let mut c = Self::village(variant)?;
        let max_side = sx.max(sy).max(sz);
        let res = resolution_max.max(8) as f32;
        c.nx = ((res * sx / max_side).round() as usize).max(8);
        c.ny = ((res * sy / max_side).round() as usize).max(8);
        c.nz = ((res * sz / max_side).round() as usize).max(8);
        c.origin = [-2.6, -sy * 0.5, -0.3];
        c.size = [sx, sy, sz];
        c.fps = 24.0;
        c.time_scale = 1.0;
        c.alpha = 0.35;
        c.beta = 1.5;
        c.vorticity = 0.18;
        // O gás do Mantaflow/Blender não aplica resfriamento na fumaça (não há `cooling` no
        // `steam_sim.py`); `max_temp` da referência fica estável em ~1,58 em todos os frames.
        c.cooling = 0.0;
        c.dissolve_smoke = true;
        c.dissolve_speed = 78.0;
        c.dissolve_log = true;
        c.boundaries = Boundaries::open();
        c.cfl_condition = 4.0;
        c.max_substeps = 4;
        c.noise_scale = 2.0;
        c.noise_strength = 1.6;
        c.noise_pos_scale = 1.6;
        c.noise_time_anim = 0.25;
        c.use_noise = true;
        c.wind_flow = 0.6;
        c.wind_noise = 1.2;
        c.wind_coupling = 0.6;
        c.wind_keyframe_interval = 30;
        c.wind_variation = 1.0;
        c.turbulence = 1.5;
        c.turbulence_scale = 2.2;
        c.turbulence_flow = 0.4;
        c.seed = seed;
        c.keyframe_rng = KeyframeRng::PythonMt19937;
        c.steam_frames = frames;
        c.emitter.enabled = true;
        c.emitter.center = [0.0, 0.0, 0.35];
        c.emitter.radius = r;
        c.emitter.flatten = 0.25;
        c.emitter.density = 1.0;
        c.emitter.temperature = 1.6;
        c.emitter.velocity = [0.0, 0.0, vel];
        c.emitter.flicker = flick;
        c.emitter.flicker_interval = 8;
        c.emitter.boil_scale = r * 0.75;
        c.emitter.boil_rate = 0.33;
        c.emitter.texture_contrast = 2.4;
        c.emitter.subframes = 2;
        c.emitter.texture_size = 1.0;
        c.emitter.fuel = 0.0;
        Some(c)
    }

    /// Tabela de keyframes Python/MT19937 gerada a partir dos campos deste config.
    pub fn steam_keyframes(&self) -> SteamKeyframeTable {
        SteamKeyframeTable::from_params(self.seed, self.emitter.flicker, self.steam_frames)
    }

    /// Valores chaveados do emissor no frame Blender `frame` (1-based): devolve
    /// `(texture_offset, densidade_normalizada)` pela F-curve Bézier auto-clamped do Blender
    /// (`CONT_ACCEL`, extremidades constantes).
    pub fn steam_emitter_at(&self, frame: u32) -> (f32, f32) {
        self.steam_keyframes().emitter_at(frame)
    }

    /// Fator de rajada do vento no frame Blender `frame` (1-based): `0.7 + 0.7·random()`
    /// pela F-curve Bézier auto-clamped do Blender (extremidades constantes).
    pub fn steam_wind_factor_at(&self, frame: u32) -> f32 {
        self.steam_keyframes().wind_factor_at(frame)
    }

    /// Alvo de velocidade do vento no frame (1-based), `wind · fator` (m/s no solver).
    pub fn steam_wind_velocity_at(&self, frame: u32) -> [f32; 3] {
        let f = self.steam_wind_factor_at(frame);
        [self.wind[0] * f, self.wind[1] * f, self.wind[2] * f]
    }

    /// Valida a configuração; devolve [`SmokeError::InvalidConfig`] com mensagem clara.
    pub fn validate(&self) -> Result<(), SmokeError> {
        validate_config(self)
    }
}

impl Default for SmokeConfig {
    fn default() -> Self {
        Self::base()
    }
}

fn finito(v: f32, nome: &str) -> Result<(), SmokeError> {
    if v.is_finite() {
        Ok(())
    } else {
        Err(SmokeError::InvalidConfig(format!(
            "{nome} precisa ser finito (recebido {v})"
        )))
    }
}

fn nao_negativo(v: f32, nome: &str) -> Result<(), SmokeError> {
    if v.is_finite() && v >= 0.0 {
        Ok(())
    } else {
        Err(SmokeError::InvalidConfig(format!(
            "{nome} precisa ser finito e >= 0 (recebido {v})"
        )))
    }
}

fn positivo(v: f32, nome: &str) -> Result<(), SmokeError> {
    if v.is_finite() && v > 0.0 {
        Ok(())
    } else {
        Err(SmokeError::InvalidConfig(format!(
            "{nome} precisa ser finito e > 0 (recebido {v})"
        )))
    }
}

fn validate_config(c: &SmokeConfig) -> Result<(), SmokeError> {
    if c.nx == 0 {
        return Err(SmokeError::InvalidConfig(
            "nx precisa ser maior que zero".to_string(),
        ));
    }
    if c.ny == 0 {
        return Err(SmokeError::InvalidConfig(
            "ny precisa ser maior que zero".to_string(),
        ));
    }
    if c.nz == 0 {
        return Err(SmokeError::InvalidConfig(
            "nz precisa ser maior que zero".to_string(),
        ));
    }
    let cells =
        c.nx.checked_mul(c.ny)
            .and_then(|v| v.checked_mul(c.nz))
            .ok_or_else(|| {
                SmokeError::InvalidConfig("resolução enorme: nx·ny·nz estourou usize".to_string())
            })?;
    if cells > MAX_CELLS {
        return Err(SmokeError::InvalidConfig(format!(
            "resolução {nx}×{ny}×{nz} = {cells} células excede o máximo de {MAX_CELLS}",
            nx = c.nx,
            ny = c.ny,
            nz = c.nz
        )));
    }
    for (eixo, &s) in c.size.iter().enumerate() {
        positivo(s, &format!("size[{eixo}]"))?;
    }
    for (eixo, &o) in c.origin.iter().enumerate() {
        finito(o, &format!("origin[{eixo}]"))?;
    }
    positivo(c.fps, "fps")?;
    positivo(c.time_scale, "time_scale")?;
    nao_negativo(c.alpha, "alpha")?;
    nao_negativo(c.beta, "beta")?;
    finito(c.temperature_ambient, "temperature_ambient")?;
    nao_negativo(c.vorticity, "vorticity")?;
    nao_negativo(c.cooling, "cooling")?;
    nao_negativo(c.velocity_damping, "velocity_damping")?;
    positivo(c.dissolve_speed, "dissolve_speed")?;
    positivo(c.cfl_condition, "cfl_condition")?;
    if c.max_substeps == 0 {
        return Err(SmokeError::InvalidConfig(
            "max_substeps precisa ser >= 1".to_string(),
        ));
    }
    if c.pressure_max_iter == 0 {
        return Err(SmokeError::InvalidConfig(
            "pressure_max_iter precisa ser >= 1".to_string(),
        ));
    }
    positivo(c.pressure_tol, "pressure_tol")?;
    positivo(c.noise_scale, "noise_scale")?;
    nao_negativo(c.noise_strength, "noise_strength")?;
    positivo(c.noise_pos_scale, "noise_pos_scale")?;
    nao_negativo(c.noise_time_anim, "noise_time_anim")?;
    for (eixo, &w) in c.wind.iter().enumerate() {
        finito(w, &format!("wind[{eixo}]"))?;
    }
    nao_negativo(c.wind_coupling, "wind_coupling")?;
    nao_negativo(c.wind_variation, "wind_variation")?;
    nao_negativo(c.wind_flow, "wind_flow")?;
    nao_negativo(c.wind_noise, "wind_noise")?;
    nao_negativo(c.turbulence, "turbulence")?;
    positivo(c.turbulence_scale, "turbulence_scale")?;
    nao_negativo(c.turbulence_flow, "turbulence_flow")?;

    let e = &c.emitter;
    for (eixo, &v) in e.center.iter().enumerate() {
        finito(v, &format!("emitter.center[{eixo}]"))?;
    }
    positivo(e.radius, "emitter.radius")?;
    positivo(e.flatten, "emitter.flatten")?;
    nao_negativo(e.density, "emitter.density")?;
    nao_negativo(e.temperature, "emitter.temperature")?;
    for (eixo, &v) in e.velocity.iter().enumerate() {
        finito(v, &format!("emitter.velocity[{eixo}]"))?;
    }
    nao_negativo(e.stiffness, "emitter.stiffness")?;
    nao_negativo(e.velocity_stiffness, "emitter.velocity_stiffness")?;
    nao_negativo(e.flicker, "emitter.flicker")?;
    positivo(e.boil_scale, "emitter.boil_scale")?;
    nao_negativo(e.boil_rate, "emitter.boil_rate")?;
    nao_negativo(e.texture_contrast, "emitter.texture_contrast")?;
    nao_negativo(e.fuel, "emitter.fuel")?;
    if e.subframes == 0 {
        return Err(SmokeError::InvalidConfig(
            "emitter.subframes precisa ser >= 1".to_string(),
        ));
    }
    positivo(e.texture_size, "emitter.texture_size")?;

    let f = &c.fire;
    nao_negativo(f.ignition_temperature, "fire.ignition_temperature")?;
    nao_negativo(f.fuel_emission, "fire.fuel_emission")?;
    nao_negativo(f.burn_rate, "fire.burn_rate")?;
    nao_negativo(f.heat_release, "fire.heat_release")?;
    nao_negativo(f.soot, "fire.soot")?;
    nao_negativo(f.density_consumption, "fire.density_consumption")?;
    nao_negativo(f.cooling_extra, "fire.cooling_extra")?;
    nao_negativo(f.fuel_dissipation, "fire.fuel_dissipation")?;
    nao_negativo(f.max_temperature, "fire.max_temperature")?;
    Ok(())
}

// ================================================================== aleatoriedade determinística

/// Hash `splitmix64` usado para flicker/rajadas/offsets determinísticos (sem estado global).
#[inline]
fn splitmix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut x = z;
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Número pseudoaleatório determinístico em `[0, 1)` a partir de `(seed, salt, idx)`.
#[inline]
fn rand01(seed: u32, salt: u32, idx: u32) -> f32 {
    let key = ((seed as u64) << 32) ^ ((salt as u64) << 16) ^ (idx as u64);
    let h = splitmix64(key);
    ((h >> 40) as f32) / ((1u64 << 24) as f32)
}

/// Offset espacial determinístico em `[0, 64)` para decorrelacionar campos de ruído.
#[inline]
fn seed_offset(seed: u32, salt: u32) -> f32 {
    rand01(seed, salt, 0xABCD) * 64.0
}

/// Interpola linearmente entre chaves determinísticas a cada `interval` frames
/// (chaves em `frame = 1 + m·interval`, como no script).
fn keyed_value(seed: u32, salt: u32, frame: u32, interval: u32) -> f32 {
    if interval == 0 {
        return 0.0;
    }
    let interval_f = interval as f32;
    let u = ((frame as f32) - 1.0) / interval_f;
    let u = if u < 0.0 { 0.0 } else { u };
    let k = u.floor() as u32;
    let frac = u - k as f32;
    let r0 = rand01(seed, salt, k);
    let r1 = rand01(seed, salt, k.wrapping_add(1));
    r0 + (r1 - r0) * frac
}

/// Fator de flicker de densidade no frame (`max(0.12, 1 - flicker·rnd)` do script).
fn flicker_factor(e: &EmitterConfig, seed: u32, frame: u32) -> f32 {
    if e.flicker <= 0.0 || e.flicker_interval == 0 {
        return 1.0;
    }
    let r = keyed_value(seed, 0x51ED, frame, e.flicker_interval);
    (1.0 - e.flicker * r).max(0.12)
}

/// Fator de rajada do vento no frame (`1 + variation·(0.7·rnd - 0.3)`; 1.0 ⇒ `0.7 + 0.7·rnd`).
fn wind_gust(cfg: &SmokeConfig, frame: u32) -> f32 {
    if cfg.wind_variation <= 0.0 || cfg.wind_keyframe_interval == 0 {
        return 1.0;
    }
    let r = keyed_value(cfg.seed, 0x3E4D, frame, cfg.wind_keyframe_interval);
    1.0 + cfg.wind_variation * (0.7 * r - 0.3)
}

// ================================================================== RNG Python (CPython 3) + keyframes do script

/// MT19937 idêntico ao `random` do CPython 3 para `random.seed(int)` e `random.random()`.
///
/// O CPython não usa `init_genrand` para sementes inteiras: converte `abs(seed)` em palavras
/// `u32` little-endian (aqui `u64` cobre as seeds do script e mais) e chama `init_by_array`
/// (`Modules/_randommodule.c`). `random()` é `genrand_res53`: dois `genrand_uint32` com
/// `>> 5` e `>> 6`, combinados em `a·67108864 + b` e multiplicados por `2^-53`. Reproduz
/// exatamente a sequência do Python 3 (testes contra valores gerados offline).
#[derive(Clone, Debug)]
pub struct PyRandom {
    mt: [u32; 624],
    index: usize,
}

impl PyRandom {
    const N: usize = 624;
    const M: usize = 397;

    /// Cria o gerador como `random.seed(int)` do CPython 3 (estado inicializado).
    pub fn new(seed: u64) -> Self {
        let mut key = [0u32; 2];
        let mut key_len = 1usize;
        key[0] = seed as u32;
        let hi = (seed >> 32) as u32;
        if hi != 0 {
            key[1] = hi;
            key_len = 2;
        }
        let mut r = PyRandom {
            mt: [0; 624],
            index: Self::N,
        };
        r.init_by_array(&key[..key_len]);
        r
    }

    fn init_genrand(&mut self, s: u32) {
        self.mt[0] = s;
        for i in 1..Self::N {
            let prev = self.mt[i - 1];
            self.mt[i] = 1_812_433_253u32
                .wrapping_mul(prev ^ (prev >> 30))
                .wrapping_add(i as u32);
        }
        self.index = Self::N;
    }

    fn init_by_array(&mut self, key: &[u32]) {
        const N: usize = PyRandom::N;
        self.init_genrand(19650218u32);
        let mut i = 1usize;
        let mut j = 0usize;
        let mut k = N.max(key.len());
        while k > 0 {
            let prev = self.mt[i - 1];
            self.mt[i] = (self.mt[i] ^ (prev ^ (prev >> 30)).wrapping_mul(1_664_525u32))
                .wrapping_add(key[j])
                .wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= N {
                self.mt[0] = self.mt[N - 1];
                i = 1;
            }
            if j >= key.len() {
                j = 0;
            }
            k -= 1;
        }
        let mut k = N - 1;
        while k > 0 {
            let prev = self.mt[i - 1];
            self.mt[i] = (self.mt[i] ^ (prev ^ (prev >> 30)).wrapping_mul(1_566_083_941u32))
                .wrapping_sub(i as u32);
            i += 1;
            if i >= N {
                self.mt[0] = self.mt[N - 1];
                i = 1;
            }
            k -= 1;
        }
        self.mt[0] = 0x8000_0000;
        self.index = N;
    }

    /// `genrand_uint32` do MT19937 (torção + temperização), bit a bit igual ao CPython.
    pub fn genrand_u32(&mut self) -> u32 {
        const N: usize = PyRandom::N;
        const M: usize = PyRandom::M;
        const MAG01: [u32; 2] = [0, 0x9908_b0df];
        if self.index >= N {
            for kk in 0..N - M {
                let y = (self.mt[kk] & 0x8000_0000) | (self.mt[kk + 1] & 0x7fff_ffff);
                self.mt[kk] = self.mt[kk + M] ^ (y >> 1) ^ MAG01[(y & 1) as usize];
            }
            for kk in N - M..N - 1 {
                let y = (self.mt[kk] & 0x8000_0000) | (self.mt[kk + 1] & 0x7fff_ffff);
                self.mt[kk] = self.mt[kk + M - N] ^ (y >> 1) ^ MAG01[(y & 1) as usize];
            }
            let y = (self.mt[N - 1] & 0x8000_0000) | (self.mt[0] & 0x7fff_ffff);
            self.mt[N - 1] = self.mt[M - 1] ^ (y >> 1) ^ MAG01[(y & 1) as usize];
            self.index = 0;
        }
        let mut y = self.mt[self.index];
        self.index += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^= y >> 18;
        y
    }

    /// `random.random()` do CPython 3 (`genrand_res53`), em `[0, 1)` com 53 bits.
    pub fn random(&mut self) -> f64 {
        let a = (self.genrand_u32() >> 5) as u64;
        let b = (self.genrand_u32() >> 6) as u64;
        ((a as f64) * 67_108_864.0 + b as f64) * (1.0 / 9_007_199_254_740_992.0)
    }
}

/// Chave do emissor gerada pelo script: `texture_offset` e densidade de entrada.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SteamEmitterKey {
    /// Frame Blender (1-based) da chave: `1, 9, 17, ...`.
    pub frame: u32,
    /// `f.texture_offset = k·0.11` (float32 do Blender).
    pub texture_offset: f32,
    /// `f.density = max(.12, 1 - flick·random())` (float32 do Blender).
    pub density: f32,
}

/// Chave de rajada do vento gerada pelo script.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SteamWindKey {
    /// Frame Blender (1-based) da chave: `1, 31, 61, ...`.
    pub frame: u32,
    /// Fator multiplicativo `0.7 + 0.7·random()` sobre a força/velocidade base do vento.
    pub factor: f32,
}

/// Tabela de keyframes do `steam_sim.py` gerada com MT19937 do CPython 3.
///
/// Ordem exata do script: primeiro o loop de flicker/textura
/// (`for k in range(1, NF+8, 8)`), consumindo um `random.random()` por chave; em seguida o
/// loop de vento (`for k in range(1, NF+30, 30)`), continuando o mesmo stream. Por isso o
/// número de chaves de flicker (`ceil((NF+7)/8) = floor((NF+6)/8)+1`) desloca o stream do
/// vento quando `NF` muda.
///
/// **Interpolação**: o `keyframe_insert` do script deixa as fcurves padrão do Blender
/// (`BEZIER`, handles `AUTO_CLAMPED`, `auto_smoothing = CONT_ACCEL`, extrapolação
/// constante). Esta tabela reproduz esse avaliador (port de `calchandleNurb_intern` +
/// `bezier_handle_calc_smooth_fcurve` + solve tridiagonal com limites) e valida os valores
/// frame a frame contra as fixtures reais em `steam_ref.rs`.
#[derive(Clone, Debug, PartialEq)]
pub struct SteamKeyframeTable {
    /// Semente do script.
    pub seed: u32,
    /// `NF` usado para gerar as chaves.
    pub frames: u32,
    /// `flick` do preset.
    pub flicker: f32,
    /// Chaves do emissor (frames 1,9,17,...).
    pub emitter: Vec<SteamEmitterKey>,
    /// Chaves de vento (frames 1,31,61,...).
    pub wind: Vec<SteamWindKey>,
}

impl SteamKeyframeTable {
    /// Número de chaves do loop `range(1, NF+8, 8)` (sempre >= 1, inclusive NF=0).
    pub fn flicker_key_count(frames: u32) -> usize {
        (((frames as u64) + 6) / 8 + 1) as usize
    }

    /// Número de chaves do loop `range(1, NF+30, 30)` (sempre >= 1, inclusive NF=0).
    pub fn wind_key_count(frames: u32) -> usize {
        (((frames as u64) + 28) / 30 + 1) as usize
    }

    /// Gera as chaves exatas para `(seed, flick, frames)` usando [`PyRandom`].
    pub fn from_params(seed: u32, flicker: f32, frames: u32) -> Self {
        let mut rng = PyRandom::new(seed as u64);
        let flicker_d = flicker as f64;
        let mut emitter = Vec::with_capacity(Self::flicker_key_count(frames));
        for m in 0..Self::flicker_key_count(frames) {
            let k = 1u32 + 8 * m as u32;
            let r = rng.random();
            let density = (1.0 - flicker_d * r).max(0.12) as f32;
            let texture_offset = (k as f64 * 0.11) as f32;
            emitter.push(SteamEmitterKey {
                frame: k,
                texture_offset,
                density,
            });
        }
        let mut wind = Vec::with_capacity(Self::wind_key_count(frames));
        for m in 0..Self::wind_key_count(frames) {
            let k = 1u32 + 30 * m as u32;
            let r = rng.random();
            let factor = (0.7 + 0.7 * r) as f32;
            wind.push(SteamWindKey { frame: k, factor });
        }
        SteamKeyframeTable {
            seed,
            frames,
            flicker,
            emitter,
            wind,
        }
    }

    /// `(texture_offset, densidade)` do emissor no frame `frame` (fcurves Bézier
    /// auto-clamped do Blender, extrapolação constante).
    pub fn emitter_at(&self, frame: u32) -> (f32, f32) {
        self.emitter_at_time(frame as f32)
    }

    /// Igual a [`Self::emitter_at`], aceitando tempo fracionário (subframes do Blender).
    fn emitter_at_time(&self, frame: f32) -> (f32, f32) {
        if self.emitter.is_empty() {
            return (0.0, 1.0);
        }
        let off_pts: Vec<(f32, f32)> = self
            .emitter
            .iter()
            .map(|k| (k.frame as f32, k.texture_offset))
            .collect();
        let den_pts: Vec<(f32, f32)> = self
            .emitter
            .iter()
            .map(|k| (k.frame as f32, k.density))
            .collect();
        let off = fcurve_eval(&fcurve_build(&off_pts), frame);
        let den = fcurve_eval(&fcurve_build(&den_pts), frame);
        (off, den)
    }

    /// Fator de rajada do vento no frame `frame` (fcurve Bézier auto-clamped do Blender,
    /// extrapolação constante).
    pub fn wind_factor_at(&self, frame: u32) -> f32 {
        if self.wind.is_empty() {
            return 1.0;
        }
        let pts: Vec<(f32, f32)> = self
            .wind
            .iter()
            .map(|k| (k.frame as f32, k.factor))
            .collect();
        fcurve_eval(&fcurve_build(&pts), frame as f32)
    }
}

/// Ponto de uma F-curve com handles Bézier em espaço `(frame, valor)` e flag de handle
/// auto-clamped travado (`HD_AUTOTYPE_LOCKED_FINAL`: extremo local ou extremidade da curva).
#[derive(Clone, Copy, Debug)]
struct FcurveKey {
    x: f32,
    y: f32,
    hl: [f32; 2],
    hr: [f32; 2],
    locked: bool,
}

/// Aplica o clamp de auto-handle do Blender (`bezier_clamp`) para chaves `AUTO_CLAMPED`
/// (`no_reverse = no_overshoot = true`).
fn fcurve_clamp_range(hmax: &mut [f32], hmin: &mut [f32], i: usize, dy: f32) {
    if dy > 0.0 {
        hmax[i] = hmax[i].min(dy);
        hmin[i] = 0.0;
    } else if dy < 0.0 {
        hmax[i] = 0.0;
        hmin[i] = hmin[i].max(dy);
    } else {
        hmax[i] = 0.0;
        hmin[i] = 0.0;
    }
}

/// Port de `bezier_calc_handle_adj` (ajuste de X de handle manual nas pontas).
fn fcurve_handle_adj(hsize: &mut [f32; 2], dx: f32) -> f32 {
    let fac = dx / (hsize[0] + dx / 3.0);
    if fac < 1.0 {
        hsize[0] *= fac;
        hsize[1] *= fac;
    }
    1.0 - 3.0 * hsize[0] / dx
}

/// Port de `BLI_tridiagonal_solve_cyclic` para o caso não cíclico (Thomas).
fn fcurve_tridiag_solve(a: &[f32], b: &[f32], c: &[f32], d: &[f32], h: &mut [f32]) -> bool {
    let n = a.len();
    if n == 0 {
        return false;
    }
    if n == 1 {
        if b[0] == 0.0 {
            return false;
        }
        h[0] = d[0] / b[0];
        return h[0].is_finite();
    }
    let mut cp = vec![0.0f32; n];
    let mut dp = vec![0.0f32; n];
    if b[0] == 0.0 {
        return false;
    }
    cp[0] = c[0] / b[0];
    dp[0] = d[0] / b[0];
    for i in 1..n {
        let denom = b[i] - a[i] * cp[i - 1];
        if denom == 0.0 || !denom.is_finite() {
            return false;
        }
        cp[i] = if i + 1 < n { c[i] / denom } else { 0.0 };
        dp[i] = (d[i] - a[i] * dp[i - 1]) / denom;
    }
    h[n - 1] = dp[n - 1];
    for i in (0..n - 1).rev() {
        h[i] = dp[i] - cp[i] * h[i + 1];
    }
    true
}

/// Port fiel de `bezier_handle_calc_smooth_fcurve` (segundo passe do `CONT_ACCEL` do Blender)
/// para uma sub-sequência `[start, start+count)` de chaves.
fn fcurve_smooth_subsequence(keys: &mut [FcurveKey], start: usize, count: usize) {
    let n = keys.len();
    if count < 2 || start + count > n {
        return;
    }
    let solve_first = start == 0 && !keys[start].locked;
    let solve_last = start + count == n && !keys[start + count - 1].locked;
    if count == 2 && solve_first == solve_last {
        return;
    }
    let mut dx = vec![0.0f32; count];
    let mut dy = vec![0.0f32; count];
    let mut l = vec![1.0f32; count];
    for i in 1..count {
        let j = start + i;
        dx[i] = keys[j].x - keys[j - 1].x;
        dy[i] = keys[j].y - keys[j - 1].y;
    }
    l[0] = 1.0;
    l[count - 1] = 1.0;
    for i in 1..count - 1 {
        l[i] = dx[i + 1] / dx[i];
    }
    // Limites de overshoot dos handles (todas as chaves do script são AUTO_CLAMPED).
    let mut hmax = vec![f32::MAX; count];
    let mut hmin = vec![-f32::MAX; count];
    // Todas as chaves do script são AUTO_CLAMPED (`clamped_prev = clamped_cur = true` no
    // port de `bezier_clamp`).
    for i in 1..count {
        fcurve_clamp_range(&mut hmax, &mut hmin, i - 1, dy[i]);
        fcurve_clamp_range(&mut hmax, &mut hmin, i, dy[i] * l[i]);
    }
    let mut a = vec![0.0f32; count];
    let mut b = vec![0.0f32; count];
    let mut c = vec![0.0f32; count];
    let mut d = vec![0.0f32; count];
    let mut first_adj = 0.0f32;
    let mut last_adj = 0.0f32;
    if !solve_first {
        let k = keys[start];
        let mut tmp = [k.hr[0] - k.x, k.hr[1] - k.y];
        first_adj = fcurve_handle_adj(&mut tmp, dx[1]);
        b[0] = 1.0;
        d[0] = tmp[1];
    } else {
        a[0] = 0.0;
        b[0] = 2.0;
        c[0] = 1.0 / l[1];
        d[0] = dy[1];
    }
    let last_i = count - 1;
    if !solve_last {
        let k = keys[start + last_i];
        let mut tmp = [k.x - k.hl[0], k.y - k.hl[1]];
        last_adj = fcurve_handle_adj(&mut tmp, dx[last_i]);
        b[last_i] = 1.0;
        d[last_i] = tmp[1];
    } else {
        a[last_i] = l[last_i] * l[last_i];
        b[last_i] = 2.0 * l[last_i];
        c[last_i] = 0.0;
        d[last_i] = dy[last_i] * l[last_i] * l[last_i];
    }
    for i in 1..count - 1 {
        a[i] = l[i] * l[i];
        b[i] = 2.0 * (l[i] + 1.0);
        c[i] = 1.0 / l[i + 1];
        d[i] = dy[i] * l[i] * l[i] + dy[i + 1];
    }
    if count > 2 || solve_last {
        b[1] += l[1] * first_adj;
    }
    if count > 2 || solve_first {
        b[count - 2] += last_adj;
    }
    let a0 = a.clone();
    let b0 = b.clone();
    let c0 = c.clone();
    let d0 = d.clone();
    let mut locked_u = vec![false; count];
    let mut unlocks = vec![0u8; count];
    let mut h = vec![0.0f32; count];
    loop {
        if !fcurve_tridiag_solve(&a, &b, &c, &d, &mut h) {
            return;
        }
        let mut all = false;
        let mut locked_any = false;
        let mut overshoot;
        loop {
            overshoot = false;
            for i in 0..count {
                if h[i] >= hmin[i] && h[i] <= hmax[i] {
                    continue;
                }
                overshoot = true;
                let target = if h[i] > hmax[i] { hmax[i] } else { hmin[i] };
                if target != 0.0 || all {
                    locked_u[i] = true;
                    a[i] = 0.0;
                    c[i] = 0.0;
                    b[i] = 1.0;
                    d[i] = target;
                    locked_any = true;
                }
            }
            all = true;
            if !(overshoot && !locked_any) {
                break;
            }
        }
        if locked_any {
            continue;
        }
        let mut unlocked = false;
        for i in 0..count {
            if !locked_u[i] || unlocks[i] >= 2 {
                continue;
            }
            let prev = (i + count - 1) % count;
            let next = (i + 1) % count;
            let state = a0[i] * h[prev] + b0[i] * h[i] + c0[i] * h[next] - d0[i];
            let relax = -state * b0[i];
            if (relax > 0.0 && h[i] < hmax[i]) || (relax < 0.0 && h[i] > hmin[i]) {
                a[i] = a0[i];
                b[i] = b0[i];
                c[i] = c0[i];
                d[i] = d0[i];
                locked_u[i] = false;
                unlocks[i] += 1;
                unlocked = true;
            }
        }
        if !unlocked {
            break;
        }
    }
    for i in 1..count - 1 {
        let j = start + i;
        keys[j].hl[1] = keys[j].y - h[i] / l[i];
        keys[j].hr[1] = keys[j].y + h[i];
    }
    if solve_first {
        keys[start].hr[1] = keys[start].y + h[0];
    }
    if solve_last {
        let j = start + count - 1;
        keys[j].hl[1] = keys[j].y - h[count - 1] / l[count - 1];
    }
}

/// Port da avaliação de fcurve Bézier auto-clamped do Blender (16 frames do script de vapor).
fn fcurve_build(points: &[(f32, f32)]) -> Vec<FcurveKey> {
    let n = points.len();
    if n == 0 {
        return Vec::new();
    }
    let mut keys: Vec<FcurveKey> = points
        .iter()
        .map(|&(x, y)| FcurveKey {
            x,
            y,
            hl: [x, y],
            hr: [x, y],
            locked: false,
        })
        .collect();
    if n == 1 {
        keys[0].locked = true;
        return keys;
    }
    const LEN_SCALE: f32 = 2.5614;
    for i in 0..n {
        let (px, py) = if i > 0 {
            (keys[i - 1].x, keys[i - 1].y)
        } else {
            (
                2.0 * keys[i].x - keys[i + 1].x,
                2.0 * keys[i].y - keys[i + 1].y,
            )
        };
        let (nx, ny) = if i + 1 < n {
            (keys[i + 1].x, keys[i + 1].y)
        } else {
            (
                2.0 * keys[i].x - keys[i - 1].x,
                2.0 * keys[i].y - keys[i - 1].y,
            )
        };
        let cx = keys[i].x;
        let cy = keys[i].y;
        let dax = cx - px;
        let day = cy - py;
        let dbx = nx - cx;
        let dby = ny - cy;
        let len_a = if dax != 0.0 { dax } else { 1.0 };
        let len_b = if dbx != 0.0 { dbx } else { 1.0 };
        let tvec = [dbx / len_b + dax / len_a, dby / len_b + day / len_a];
        let mut len = 6.0f32 / LEN_SCALE;
        len *= LEN_SCALE;
        let la = len_a / len;
        let lb = len_b / len;
        let mut hl = [cx - tvec[0] * la, cy - tvec[1] * la];
        let mut hr = [cx + tvec[0] * lb, cy + tvec[1] * lb];
        let mut leftviol = false;
        let mut rightviol = false;
        if i > 0 && i + 1 < n {
            let yd1 = py - cy;
            let yd2 = ny - cy;
            if (yd1 <= 0.0 && yd2 <= 0.0) || (yd1 >= 0.0 && yd2 >= 0.0) {
                hl[1] = cy;
                hr[1] = cy;
                keys[i].locked = true;
            } else {
                if yd1 <= 0.0 {
                    if py > hl[1] {
                        hl[1] = py;
                        leftviol = true;
                    }
                } else if py < hl[1] {
                    hl[1] = py;
                    leftviol = true;
                }
                if yd1 <= 0.0 {
                    if ny < hr[1] {
                        hr[1] = ny;
                        rightviol = true;
                    }
                } else if ny > hr[1] {
                    hr[1] = ny;
                    rightviol = true;
                }
            }
        }
        if leftviol || rightviol {
            let h1x = hl[0] - cx;
            let h2x = cx - hr[0];
            if leftviol {
                if h1x != 0.0 {
                    hr[1] = cy + ((cy - hl[1]) / h1x) * h2x;
                }
            } else if h2x != 0.0 {
                hl[1] = cy + ((cy - hr[1]) / h2x) * h1x;
            }
        }
        keys[i].hl = hl;
        keys[i].hr = hr;
    }
    let last = n - 1;
    // Extremidades com extrapolação constante: handles horizontais e travados.
    keys[0].hl[1] = keys[0].y;
    keys[0].hr[1] = keys[0].y;
    keys[0].locked = true;
    keys[last].hl[1] = keys[last].y;
    keys[last].hr[1] = keys[last].y;
    keys[last].locked = true;
    // Segundo passe: suavização de aceleração contínua (CONT_ACCEL).
    let mut start = 0usize;
    let mut count = 1usize;
    for i in 1..n {
        if keys[i].locked {
            fcurve_smooth_subsequence(&mut keys, start, count + 1);
            start = i;
            count = 1;
        } else {
            count += 1;
        }
    }
    if count > 1 {
        fcurve_smooth_subsequence(&mut keys, start, count);
    }
    keys
}

#[inline]
fn fcurve_cubic(p0: f32, p1: f32, p2: f32, p3: f32, u: f32) -> f32 {
    let v = 1.0 - u;
    v * v * v * p0 + 3.0 * v * v * u * p1 + 3.0 * v * u * u * p2 + u * u * u * p3
}

/// Avalia uma F-curve Bézier (extrapolação constante). Com handles `AUTO_CLAMPED` do
/// Blender os controles em X ficam em 1/3 do intervalo, então x(u) é linear; o solver genérico
/// cobre handles deslocados por arredondamento.
fn fcurve_eval(keys: &[FcurveKey], frame: f32) -> f32 {
    if keys.is_empty() {
        return 0.0;
    }
    if frame <= keys[0].x {
        return keys[0].y;
    }
    let last = keys.len() - 1;
    if frame >= keys[last].x {
        return keys[last].y;
    }
    for i in 0..last {
        let a = keys[i];
        let b = keys[i + 1];
        if frame <= b.x {
            let dx = b.x - a.x;
            if dx <= 0.0 {
                return b.y;
            }
            let mut u = (frame - a.x) / dx;
            let tol = 1e-4 * dx.max(1.0);
            if (a.hr[0] - (a.x + dx / 3.0)).abs() > tol || (b.hl[0] - (b.x - dx / 3.0)).abs() > tol
            {
                let mut lo = 0.0f32;
                let mut hi = 1.0f32;
                for _ in 0..60 {
                    let m = 0.5 * (lo + hi);
                    let x = fcurve_cubic(a.x, a.hr[0], b.hl[0], b.x, m);
                    if x < frame {
                        lo = m;
                    } else {
                        hi = m;
                    }
                }
                u = 0.5 * (lo + hi);
            }
            return fcurve_cubic(a.y, a.hr[1], b.hl[1], b.y, u);
        }
    }
    keys[last].y
}

// ================================================================== aproximação do density_noise

/// Parâmetros da aproximação procedural de `density_noise` (2× resolução, `use_noise`).
#[derive(Clone, Copy)]
struct DensityNoiseParams {
    enabled: bool,
    origin: [f32; 3],
    size: [f32; 3],
    noise_scale: f32,
    noise_strength: f32,
    noise_pos_scale: f32,
    noise_time_anim: f32,
    seed: u32,
    frame: u32,
    time: f32,
}

impl DensityNoiseParams {
    fn from_config(c: &SmokeConfig, frame: u32, time: f32) -> Self {
        DensityNoiseParams {
            enabled: c.use_noise,
            origin: c.origin,
            size: c.size,
            noise_scale: c.noise_scale,
            noise_strength: c.noise_strength,
            noise_pos_scale: c.noise_pos_scale,
            noise_time_anim: c.noise_time_anim,
            seed: c.seed,
            frame,
            time,
        }
    }
}

/// Ganho global da aproximação `density_noise`: nas fixtures reais do Mantaflow a massa da
/// grade fina (voxel `dx/2`) é ~2,0–2,2× a massa da densidade coarse no regime (mediana
/// ~2,1×; a V0 f1 chega a 2,62× e a V2 f8 a 2,68×) e o pico `max_density_noise` é
/// ~1,5–2,1× `max_density`; o fator de detalhe abaixo tem média ~1 e o ganho 2,15 aproxima
/// essa mediana (medido ~0,67–1,03× na massa e ~0,83–1,24× no pico). A grade fina real do
/// Mantaflow não é só densidade coarse × fator: é um campo 2× advectado com wavelet noise.
const DENSITY_NOISE_GAIN: f32 = 2.15;

/// Fator de detalhe fino (média ~2,15 por causa do ganho da grade upres) que modula a
/// densidade base para aproximar o campo `density_noise` do Mantaflow (`use_noise`): 3
/// octaves de `noise3` em frequência 2× a do ruído de domínio, animado por
/// `time·noise_time_anim`. É uma **aproximação procedural**, não o campo wavelet advectado
/// do Mantaflow (ver doc de [`SmokeFrame::density_noise_field`]).
fn density_noise_factor(p: [f32; 3], q: &DensityNoiseParams) -> f32 {
    if !q.enabled {
        return 1.0;
    }
    let sx = q.size[0].max(1e-6);
    let sy = q.size[1].max(1e-6);
    let sz = q.size[2].max(1e-6);
    let tx = (p[0] - q.origin[0]) / sx;
    let ty = (p[1] - q.origin[1]) / sy;
    let tz = (p[2] - q.origin[2]) / sz;
    let freq = q.noise_scale * q.noise_pos_scale * NOISE_DOMAIN_SCALE * 2.0;
    let t = q.time * q.noise_time_anim;
    let o = seed_offset(q.seed, 0xD1A0) + q.frame as f32 * 0.07;
    let n = fbm3(
        tx * freq + o + t,
        ty * freq + o * 0.37 - t * 0.61,
        tz * freq + o * 0.19 + t * 0.43,
        3,
    );
    let s = (q.noise_strength / 1.6).clamp(0.0, 8.0);
    (DENSITY_NOISE_GAIN * (1.0 + 0.5 * s * (n * 2.0 - 1.0))).max(0.0)
}

fn density_noise_sample_grid(
    g: &Grid,
    density: &[f32],
    p: [f32; 3],
    q: &DensityNoiseParams,
) -> f32 {
    let raw = g.sample_cell_adv(density, p[0], p[1], p[2]);
    if !raw.is_finite() || raw <= 0.0 {
        return 0.0;
    }
    (raw * density_noise_factor(p, q)).max(0.0)
}

fn density_noise_field_grid(g: &Grid, density: &[f32], q: &DensityNoiseParams) -> Option<Vec<f32>> {
    if !q.enabled || density.len() != g.cells() {
        return None;
    }
    let fnx = g.nx.checked_mul(2)?;
    let fny = g.ny.checked_mul(2)?;
    let fnz = g.nz.checked_mul(2)?;
    let cells = fnx.checked_mul(fny)?.checked_mul(fnz)?;
    if cells > MAX_CELLS.saturating_mul(8) {
        return None;
    }
    let dx = g.dx * 0.5;
    let dy = g.dy * 0.5;
    let dz = g.dz * 0.5;
    let mut out = Vec::with_capacity(cells);
    for i in 0..fnx {
        let x = g.ox + (i as f32 + 0.5) * dx;
        for j in 0..fny {
            let y = g.oy + (j as f32 + 0.5) * dy;
            for k in 0..fnz {
                let z = g.oz + (k as f32 + 0.5) * dz;
                out.push(density_noise_sample_grid(g, density, [x, y, z], q));
            }
        }
    }
    Some(out)
}

// ================================================================== textura CLOUDS do Blender (port fiel)

/// Tabela de hash do ruído "Blender original" (`BLI_noise_hash_uchar_512` de `noise_c.cc`).
const BLENDER_NOISE_HASH: [u8; 512] = [
    162, 160, 25, 59, 248, 235, 170, 238, 243, 28, 103, 40, 29, 237, 0, 222, 149, 46, 220, 63, 58,
    130, 53, 77, 108, 186, 54, 208, 246, 12, 121, 50, 209, 89, 244, 8, 139, 99, 137, 47, 184, 180,
    151, 131, 242, 143, 24, 199, 81, 20, 101, 135, 72, 32, 66, 168, 128, 181, 64, 19, 178, 34, 126,
    87, 188, 127, 107, 157, 134, 76, 200, 219, 124, 213, 37, 78, 90, 85, 116, 80, 205, 179, 122,
    187, 195, 203, 182, 226, 228, 236, 253, 152, 11, 150, 211, 158, 92, 161, 100, 241, 129, 97,
    225, 196, 36, 114, 73, 140, 144, 75, 132, 52, 56, 171, 120, 202, 31, 1, 215, 147, 17, 193, 88,
    169, 49, 249, 68, 109, 191, 51, 156, 95, 9, 148, 163, 133, 6, 198, 154, 30, 123, 70, 21, 48,
    39, 43, 27, 113, 60, 91, 214, 111, 98, 172, 79, 194, 192, 14, 177, 35, 167, 223, 71, 176, 119,
    105, 5, 233, 230, 231, 118, 115, 15, 254, 110, 155, 86, 239, 18, 165, 55, 252, 174, 217, 3,
    142, 221, 16, 185, 206, 201, 141, 218, 42, 189, 104, 23, 159, 190, 212, 10, 204, 210, 232, 67,
    61, 112, 183, 2, 125, 153, 216, 13, 96, 138, 4, 44, 62, 146, 229, 175, 83, 7, 224, 41, 166,
    197, 227, 245, 247, 74, 65, 38, 106, 22, 94, 82, 45, 33, 173, 240, 145, 255, 234, 84, 250, 102,
    26, 69, 57, 207, 117, 164, 136, 251, 93, 162, 160, 25, 59, 248, 235, 170, 238, 243, 28, 103,
    40, 29, 237, 0, 222, 149, 46, 220, 63, 58, 130, 53, 77, 108, 186, 54, 208, 246, 12, 121, 50,
    209, 89, 244, 8, 139, 99, 137, 47, 184, 180, 151, 131, 242, 143, 24, 199, 81, 20, 101, 135, 72,
    32, 66, 168, 128, 181, 64, 19, 178, 34, 126, 87, 188, 127, 107, 157, 134, 76, 200, 219, 124,
    213, 37, 78, 90, 85, 116, 80, 205, 179, 122, 187, 195, 203, 182, 226, 228, 236, 253, 152, 11,
    150, 211, 158, 92, 161, 100, 241, 129, 97, 225, 196, 36, 114, 73, 140, 144, 75, 132, 52, 56,
    171, 120, 202, 31, 1, 215, 147, 17, 193, 88, 169, 49, 249, 68, 109, 191, 51, 156, 95, 9, 148,
    163, 133, 6, 198, 154, 30, 123, 70, 21, 48, 39, 43, 27, 113, 60, 91, 214, 111, 98, 172, 79,
    194, 192, 14, 177, 35, 167, 223, 71, 176, 119, 105, 5, 233, 230, 231, 118, 115, 15, 254, 110,
    155, 86, 239, 18, 165, 55, 252, 174, 217, 3, 142, 221, 16, 185, 206, 201, 141, 218, 42, 189,
    104, 23, 159, 190, 212, 10, 204, 210, 232, 67, 61, 112, 183, 2, 125, 153, 216, 13, 96, 138, 4,
    44, 62, 146, 229, 175, 83, 7, 224, 41, 166, 197, 227, 245, 247, 74, 65, 38, 106, 22, 94, 82,
    45, 33, 173, 240, 145, 255, 234, 84, 250, 102, 26, 69, 57, 207, 117, 164, 136, 251, 93,
];
/// Vetores de gradiente do ruído "Blender original" (`hashvectf` de `noise_c.cc`).
const BLENDER_NOISE_HASHVECTF: [f32; 768] = [
    0.33783f32,
    0.715698f32,
    -0.611206f32,
    -0.944031f32,
    -0.326599f32,
    -0.045624f32,
    -0.101074f32,
    -0.416443f32,
    -0.903503f32,
    0.799286f32,
    0.49411f32,
    -0.341949f32,
    -0.854645f32,
    0.518036f32,
    0.033936f32,
    0.42514f32,
    -0.437866f32,
    -0.792114f32,
    -0.358948f32,
    0.597046f32,
    0.717377f32,
    -0.985413f32,
    0.144714f32,
    0.089294f32,
    -0.601776f32,
    -0.33728f32,
    -0.723907f32,
    -0.449921f32,
    0.594513f32,
    0.666382f32,
    0.208313f32,
    -0.10791f32,
    0.972076f32,
    0.575317f32,
    0.060425f32,
    0.815643f32,
    0.293365f32,
    -0.875702f32,
    -0.383453f32,
    0.293762f32,
    0.465759f32,
    0.834686f32,
    -0.846008f32,
    -0.233398f32,
    -0.47934f32,
    -0.115814f32,
    0.143036f32,
    -0.98291f32,
    0.204681f32,
    -0.949036f32,
    -0.239532f32,
    0.946716f32,
    -0.263947f32,
    0.184326f32,
    -0.235596f32,
    0.573822f32,
    0.784332f32,
    0.203705f32,
    -0.372253f32,
    -0.905487f32,
    0.756989f32,
    -0.651031f32,
    0.055298f32,
    0.497803f32,
    0.814697f32,
    -0.297363f32,
    -0.16214f32,
    0.063995f32,
    -0.98468f32,
    -0.329254f32,
    0.834381f32,
    0.441925f32,
    0.703827f32,
    -0.527039f32,
    -0.476227f32,
    0.956421f32,
    0.266113f32,
    0.119781f32,
    0.480133f32,
    0.482849f32,
    0.7323f32,
    -0.18631f32,
    0.961212f32,
    -0.203125f32,
    -0.748474f32,
    -0.656921f32,
    -0.090393f32,
    -0.085052f32,
    -0.165253f32,
    0.982544f32,
    -0.76947f32,
    0.628174f32,
    -0.115234f32,
    0.383148f32,
    0.537659f32,
    0.751068f32,
    0.616486f32,
    -0.668488f32,
    -0.415924f32,
    -0.259979f32,
    -0.630005f32,
    0.73175f32,
    0.570953f32,
    -0.087952f32,
    0.816223f32,
    -0.458008f32,
    0.023254f32,
    0.888611f32,
    -0.196167f32,
    0.976563f32,
    -0.088287f32,
    -0.263885f32,
    -0.69812f32,
    -0.665527f32,
    0.437134f32,
    -0.892273f32,
    -0.112793f32,
    -0.621674f32,
    -0.230438f32,
    0.748566f32,
    0.232422f32,
    0.900574f32,
    -0.367249f32,
    0.22229f32,
    -0.796143f32,
    0.562744f32,
    -0.665497f32,
    -0.73764f32,
    0.11377f32,
    0.670135f32,
    0.704803f32,
    0.232605f32,
    0.895599f32,
    0.429749f32,
    -0.114655f32,
    -0.11557f32,
    -0.474243f32,
    0.872742f32,
    0.621826f32,
    0.604004f32,
    -0.498444f32,
    -0.832214f32,
    0.012756f32,
    0.55426f32,
    -0.702484f32,
    0.705994f32,
    -0.089661f32,
    -0.692017f32,
    0.649292f32,
    0.315399f32,
    -0.175995f32,
    -0.977997f32,
    0.111877f32,
    0.096954f32,
    -0.04953f32,
    0.994019f32,
    0.635284f32,
    -0.606689f32,
    -0.477783f32,
    -0.261261f32,
    -0.607422f32,
    -0.750153f32,
    0.983276f32,
    0.165436f32,
    0.075958f32,
    -0.29837f32,
    0.404083f32,
    -0.864655f32,
    -0.638672f32,
    0.507721f32,
    0.578156f32,
    0.388214f32,
    0.412079f32,
    0.824249f32,
    0.556183f32,
    -0.208832f32,
    0.804352f32,
    0.778442f32,
    0.562012f32,
    0.27951f32,
    -0.616577f32,
    0.781921f32,
    -0.091522f32,
    0.196289f32,
    0.051056f32,
    0.979187f32,
    -0.121216f32,
    0.207153f32,
    -0.970734f32,
    -0.173401f32,
    -0.384735f32,
    0.906555f32,
    0.161499f32,
    -0.723236f32,
    -0.671387f32,
    0.178497f32,
    -0.006226f32,
    -0.983887f32,
    -0.126038f32,
    0.15799f32,
    0.97934f32,
    0.830475f32,
    -0.024811f32,
    0.556458f32,
    -0.510132f32,
    -0.76944f32,
    0.384247f32,
    0.81424f32,
    0.200104f32,
    -0.544891f32,
    -0.112549f32,
    -0.393311f32,
    -0.912445f32,
    0.56189f32,
    0.152222f32,
    -0.813049f32,
    0.198914f32,
    -0.254517f32,
    -0.946381f32,
    -0.41217f32,
    0.690979f32,
    -0.593811f32,
    -0.407257f32,
    0.324524f32,
    0.853668f32,
    -0.690186f32,
    0.366119f32,
    -0.624115f32,
    -0.428345f32,
    0.844147f32,
    -0.322296f32,
    -0.21228f32,
    -0.297546f32,
    -0.930756f32,
    -0.273071f32,
    0.516113f32,
    0.811798f32,
    0.928314f32,
    0.371643f32,
    0.007233f32,
    0.785828f32,
    -0.479218f32,
    -0.390778f32,
    -0.704895f32,
    0.058929f32,
    0.706818f32,
    0.173248f32,
    0.203583f32,
    0.963562f32,
    0.422211f32,
    -0.904297f32,
    -0.062469f32,
    -0.363312f32,
    -0.182465f32,
    0.913605f32,
    0.254028f32,
    -0.552307f32,
    -0.793945f32,
    -0.28891f32,
    -0.765747f32,
    -0.574554f32,
    0.058319f32,
    0.291382f32,
    0.954803f32,
    0.946136f32,
    -0.303925f32,
    0.111267f32,
    -0.078156f32,
    0.443695f32,
    -0.892731f32,
    0.182098f32,
    0.89389f32,
    0.409515f32,
    -0.680298f32,
    -0.213318f32,
    0.701141f32,
    0.062469f32,
    0.848389f32,
    -0.525635f32,
    -0.72879f32,
    -0.641846f32,
    0.238342f32,
    -0.88089f32,
    0.427673f32,
    0.202637f32,
    -0.532501f32,
    -0.21405f32,
    0.818878f32,
    0.948975f32,
    -0.305084f32,
    0.07962f32,
    0.925446f32,
    0.374664f32,
    0.055817f32,
    0.820923f32,
    0.565491f32,
    0.079102f32,
    0.25882f32,
    0.099792f32,
    -0.960724f32,
    -0.294617f32,
    0.910522f32,
    0.289978f32,
    0.137115f32,
    0.320038f32,
    -0.937408f32,
    -0.908386f32,
    0.345276f32,
    -0.235718f32,
    -0.936218f32,
    0.138763f32,
    0.322754f32,
    0.366577f32,
    0.925934f32,
    -0.090637f32,
    0.309296f32,
    -0.686829f32,
    -0.657684f32,
    0.66983f32,
    0.024445f32,
    0.742065f32,
    -0.917999f32,
    -0.059113f32,
    -0.392059f32,
    0.365509f32,
    0.462158f32,
    -0.807922f32,
    0.083374f32,
    0.996399f32,
    -0.014801f32,
    0.593842f32,
    0.253143f32,
    -0.763672f32,
    0.974976f32,
    -0.165466f32,
    0.148285f32,
    0.918976f32,
    0.137299f32,
    0.369537f32,
    0.294952f32,
    0.694977f32,
    0.655731f32,
    0.943085f32,
    0.152618f32,
    -0.295319f32,
    0.58783f32,
    -0.598236f32,
    0.544495f32,
    0.203796f32,
    0.678223f32,
    0.705994f32,
    -0.478821f32,
    -0.661011f32,
    0.577667f32,
    0.719055f32,
    -0.1698f32,
    -0.673828f32,
    -0.132172f32,
    -0.965332f32,
    0.225006f32,
    -0.981873f32,
    -0.14502f32,
    0.121979f32,
    0.763458f32,
    0.579742f32,
    0.284546f32,
    -0.893188f32,
    0.079681f32,
    0.442474f32,
    -0.795776f32,
    -0.523804f32,
    0.303802f32,
    0.734955f32,
    0.67804f32,
    -0.007446f32,
    0.15506f32,
    0.986267f32,
    -0.056183f32,
    0.258026f32,
    0.571503f32,
    -0.778931f32,
    -0.681549f32,
    -0.702087f32,
    -0.206116f32,
    -0.96286f32,
    -0.177185f32,
    0.203613f32,
    -0.470978f32,
    -0.515106f32,
    0.716095f32,
    -0.740326f32,
    0.57135f32,
    0.354095f32,
    -0.56012f32,
    -0.824982f32,
    -0.074982f32,
    -0.507874f32,
    0.753204f32,
    0.417969f32,
    -0.503113f32,
    0.038147f32,
    0.863342f32,
    0.594025f32,
    0.673553f32,
    -0.439758f32,
    -0.119873f32,
    -0.005524f32,
    -0.992737f32,
    0.098267f32,
    -0.213776f32,
    0.971893f32,
    -0.615631f32,
    0.643951f32,
    0.454163f32,
    0.896851f32,
    -0.441071f32,
    0.032166f32,
    -0.555023f32,
    0.750763f32,
    -0.358093f32,
    0.398773f32,
    0.304688f32,
    0.864929f32,
    -0.722961f32,
    0.303589f32,
    0.620544f32,
    -0.63559f32,
    -0.621948f32,
    -0.457306f32,
    -0.293243f32,
    0.072327f32,
    0.953278f32,
    -0.491638f32,
    0.661041f32,
    -0.566772f32,
    -0.304199f32,
    -0.572083f32,
    -0.761688f32,
    0.908081f32,
    -0.398956f32,
    0.127014f32,
    -0.523621f32,
    -0.549683f32,
    -0.650848f32,
    -0.932922f32,
    -0.19986f32,
    0.299408f32,
    0.099426f32,
    0.140869f32,
    0.984985f32,
    -0.020325f32,
    -0.999756f32,
    -0.002319f32,
    0.952667f32,
    0.280853f32,
    -0.11615f32,
    -0.971893f32,
    0.082581f32,
    0.220337f32,
    0.65921f32,
    0.705292f32,
    -0.260651f32,
    0.733063f32,
    -0.175537f32,
    0.657043f32,
    -0.555206f32,
    0.429504f32,
    -0.712189f32,
    0.400421f32,
    -0.89859f32,
    0.179352f32,
    0.750885f32,
    -0.19696f32,
    0.630341f32,
    0.785675f32,
    -0.569336f32,
    0.241821f32,
    -0.058899f32,
    -0.464111f32,
    0.883789f32,
    0.129608f32,
    -0.94519f32,
    0.299622f32,
    -0.357819f32,
    0.907654f32,
    0.219238f32,
    -0.842133f32,
    -0.439117f32,
    -0.312927f32,
    -0.313477f32,
    0.84433f32,
    0.434479f32,
    -0.241211f32,
    0.053253f32,
    0.968994f32,
    0.063873f32,
    0.823273f32,
    0.563965f32,
    0.476288f32,
    0.862152f32,
    -0.172516f32,
    0.620941f32,
    -0.298126f32,
    0.724915f32,
    0.25238f32,
    -0.749359f32,
    -0.612122f32,
    -0.577545f32,
    0.386566f32,
    0.718994f32,
    -0.406342f32,
    -0.737976f32,
    0.538696f32,
    0.04718f32,
    0.556305f32,
    0.82959f32,
    -0.802856f32,
    0.587463f32,
    0.101166f32,
    -0.707733f32,
    -0.705963f32,
    0.026428f32,
    0.374908f32,
    0.68457f32,
    0.625092f32,
    0.472137f32,
    0.208405f32,
    -0.856506f32,
    -0.703064f32,
    -0.581085f32,
    -0.409821f32,
    -0.417206f32,
    -0.736328f32,
    0.532623f32,
    -0.447876f32,
    -0.20285f32,
    -0.870728f32,
    0.086945f32,
    -0.990417f32,
    0.107086f32,
    0.183685f32,
    0.018341f32,
    -0.982788f32,
    0.560638f32,
    -0.428864f32,
    0.708282f32,
    0.296722f32,
    -0.952576f32,
    -0.0672f32,
    0.135773f32,
    0.990265f32,
    0.030243f32,
    -0.068787f32,
    0.654724f32,
    0.752686f32,
    0.762604f32,
    -0.551758f32,
    0.337585f32,
    -0.819611f32,
    -0.407684f32,
    0.402466f32,
    -0.727844f32,
    -0.55072f32,
    -0.408539f32,
    -0.855774f32,
    -0.480011f32,
    0.19281f32,
    0.693176f32,
    -0.079285f32,
    0.716339f32,
    0.226013f32,
    0.650116f32,
    -0.725433f32,
    0.246704f32,
    0.953369f32,
    -0.173553f32,
    -0.970398f32,
    -0.239227f32,
    -0.03244f32,
    0.136383f32,
    -0.394318f32,
    0.908752f32,
    0.813232f32,
    0.558167f32,
    0.164368f32,
    0.40451f32,
    0.549042f32,
    -0.731323f32,
    -0.380249f32,
    -0.566711f32,
    0.730865f32,
    0.022156f32,
    0.932739f32,
    0.359741f32,
    0.00824f32,
    0.996552f32,
    -0.082306f32,
    0.956635f32,
    -0.065338f32,
    -0.283722f32,
    -0.743561f32,
    0.008209f32,
    0.668579f32,
    -0.859589f32,
    -0.509674f32,
    0.035767f32,
    -0.852234f32,
    0.363678f32,
    -0.375977f32,
    -0.201965f32,
    -0.970795f32,
    -0.12915f32,
    0.313477f32,
    0.947327f32,
    0.06546f32,
    -0.254028f32,
    -0.528259f32,
    0.81015f32,
    0.628052f32,
    0.601105f32,
    0.49411f32,
    -0.494385f32,
    0.868378f32,
    0.037933f32,
    0.275635f32,
    -0.086426f32,
    0.957336f32,
    -0.197937f32,
    0.468903f32,
    -0.860748f32,
    0.895599f32,
    0.399384f32,
    0.195801f32,
    0.560791f32,
    0.825012f32,
    -0.069214f32,
    0.304199f32,
    -0.849487f32,
    0.43103f32,
    0.096375f32,
    0.93576f32,
    0.339111f32,
    -0.051422f32,
    0.408966f32,
    -0.911072f32,
    0.330444f32,
    0.942841f32,
    -0.042389f32,
    -0.452362f32,
    -0.786407f32,
    0.420563f32,
    0.134308f32,
    -0.933472f32,
    -0.332489f32,
    0.80191f32,
    -0.566711f32,
    -0.188934f32,
    -0.987946f32,
    -0.105988f32,
    0.112518f32,
    -0.24408f32,
    0.892242f32,
    -0.379791f32,
    -0.920502f32,
    0.229095f32,
    -0.316376f32,
    0.7789f32,
    0.325958f32,
    0.535706f32,
    -0.912872f32,
    0.185211f32,
    -0.36377f32,
    -0.184784f32,
    0.565369f32,
    -0.803833f32,
    -0.018463f32,
    0.119537f32,
    0.992615f32,
    -0.259247f32,
    -0.935608f32,
    0.239532f32,
    -0.82373f32,
    -0.449127f32,
    -0.345947f32,
    -0.433105f32,
    0.659515f32,
    0.614349f32,
    -0.822754f32,
    0.378845f32,
    -0.423676f32,
    0.687195f32,
    -0.674835f32,
    -0.26889f32,
    -0.246582f32,
    -0.800842f32,
    0.545715f32,
    -0.729187f32,
    -0.207794f32,
    0.651978f32,
    0.653534f32,
    -0.610443f32,
    -0.447388f32,
    0.492584f32,
    -0.023346f32,
    0.869934f32,
    0.609039f32,
    0.009094f32,
    -0.79306f32,
    0.962494f32,
    -0.271088f32,
    -0.00885f32,
    0.2659f32,
    -0.004913f32,
    0.963959f32,
    0.651245f32,
    0.553619f32,
    -0.518951f32,
    0.280548f32,
    -0.84314f32,
    0.458618f32,
    -0.175293f32,
    -0.983215f32,
    0.049805f32,
    0.035339f32,
    -0.979919f32,
    0.196045f32,
    -0.982941f32,
    0.164307f32,
    -0.082245f32,
    0.233734f32,
    -0.97226f32,
    -0.005005f32,
    -0.747253f32,
    -0.611328f32,
    0.260437f32,
    0.645599f32,
    0.592773f32,
    0.481384f32,
    0.117706f32,
    -0.949524f32,
    -0.29068f32,
    -0.535004f32,
    -0.791901f32,
    -0.294312f32,
    -0.627167f32,
    -0.214447f32,
    0.748718f32,
    -0.047974f32,
    -0.813477f32,
    -0.57959f32,
    -0.175537f32,
    0.477264f32,
    -0.860992f32,
    0.738556f32,
    -0.414246f32,
    -0.53183f32,
    0.562561f32,
    -0.704071f32,
    0.433289f32,
    -0.754944f32,
    0.64801f32,
    -0.100586f32,
    0.114716f32,
    0.044525f32,
    -0.992371f32,
    0.966003f32,
    0.244873f32,
    -0.082764f32,
];

#[inline]
fn blender_hash_vec(idx: usize) -> [f32; 3] {
    let b = 3 * idx;
    [
        BLENDER_NOISE_HASHVECTF[b],
        BLENDER_NOISE_HASHVECTF[b + 1],
        BLENDER_NOISE_HASHVECTF[b + 2],
    ]
}

/// Port fiel de `orgBlenderNoise` (`BLENDER_ORIGINAL`, o padrão da textura CLOUDS do script:
/// `noise_basis='BLENDER_ORIGINAL'`, `noise_type='SOFT_NOISE'`, `noise_depth=2`,
/// `use_clamp=False`). Devolve ruído [0,1] em coordenadas já pré-escaladas.
fn org_blender_noise(x: f32, y: f32, z: f32) -> f32 {
    let fx = x.floor();
    let fy = y.floor();
    let fz = z.floor();
    let ox = x - fx;
    let oy = y - fy;
    let oz = z - fz;
    let ix = fx as i32;
    let iy = fy as i32;
    let iz = fz as i32;
    let jx = ox - 1.0;
    let jy = oy - 1.0;
    let jz = oz - 1.0;
    let mut cn1 = ox * ox;
    let mut cn2 = oy * oy;
    let mut cn3 = oz * oz;
    let mut cn4 = jx * jx;
    let mut cn5 = jy * jy;
    let mut cn6 = jz * jz;
    cn1 = 1.0 - 3.0 * cn1 + 2.0 * cn1 * ox;
    cn2 = 1.0 - 3.0 * cn2 + 2.0 * cn2 * oy;
    cn3 = 1.0 - 3.0 * cn3 + 2.0 * cn3 * oz;
    cn4 = 1.0 - 3.0 * cn4 - 2.0 * cn4 * jx;
    cn5 = 1.0 - 3.0 * cn5 - 2.0 * cn5 * jy;
    cn6 = 1.0 - 3.0 * cn6 - 2.0 * cn6 * jz;
    let hsh = |i: i32| -> usize { BLENDER_NOISE_HASH[(i & 255) as usize] as usize };
    let h_ix = hsh(ix) as i32;
    let h_ix1 = hsh(ix + 1) as i32;
    let b00 = hsh(h_ix + (iy & 255)) as i32;
    let b10 = hsh(h_ix1 + (iy & 255)) as i32;
    let b01 = hsh(h_ix + ((iy + 1) & 255)) as i32;
    let b11 = hsh(h_ix1 + ((iy + 1) & 255)) as i32;
    let b20 = iz & 255;
    let b21 = (iz + 1) & 255;
    let hashv = |idx: i32| -> usize { BLENDER_NOISE_HASH[idx as usize] as usize };
    let mut n = 0.5f32;
    let mut i;
    let mut h;
    i = cn1 * cn2 * cn3;
    h = blender_hash_vec(hashv(b20 + b00));
    n += i * (h[0] * ox + h[1] * oy + h[2] * oz);
    i = cn1 * cn2 * cn6;
    h = blender_hash_vec(hashv(b21 + b00));
    n += i * (h[0] * ox + h[1] * oy + h[2] * jz);
    i = cn1 * cn5 * cn3;
    h = blender_hash_vec(hashv(b20 + b01));
    n += i * (h[0] * ox + h[1] * jy + h[2] * oz);
    i = cn1 * cn5 * cn6;
    h = blender_hash_vec(hashv(b21 + b01));
    n += i * (h[0] * ox + h[1] * jy + h[2] * jz);
    i = cn4 * cn2 * cn3;
    h = blender_hash_vec(hashv(b20 + b10));
    n += i * (h[0] * jx + h[1] * oy + h[2] * oz);
    i = cn4 * cn2 * cn6;
    h = blender_hash_vec(hashv(b21 + b10));
    n += i * (h[0] * jx + h[1] * oy + h[2] * jz);
    i = cn4 * cn5 * cn3;
    h = blender_hash_vec(hashv(b20 + b11));
    n += i * (h[0] * jx + h[1] * jy + h[2] * oz);
    i = cn4 * cn5 * cn6;
    h = blender_hash_vec(hashv(b21 + b11));
    n += i * (h[0] * jx + h[1] * jy + h[2] * jz);
    if n < 0.0 {
        0.0
    } else if n > 1.0 {
        1.0
    } else {
        n
    }
}

/// Port de `BLI_noise_generic_turbulence` para a textura CLOUDS do script:
/// `noise_scale = r·0.75` (dividindo as coordenadas), `noise_depth = 2` (3 octaves),
/// `noise_type = SOFT_NOISE` (`hard = false`), `noise_basis = BLENDER_ORIGINAL` (offset +1 nas
/// coordenadas e `orgBlenderNoise`). Retorna `tin` após `BRICONT` com `use_clamp=False`
/// (padrão do Blender: sem clamp, valores negativos são possíveis).
fn blender_clouds_tin(
    noise_scale: f32,
    x: f32,
    y: f32,
    z: f32,
    contrast: f32,
    intensity: f32,
) -> f32 {
    let mut sx = x + 1.0;
    let mut sy = y + 1.0;
    let mut sz = z + 1.0;
    if noise_scale != 0.0 {
        let inv = 1.0 / noise_scale;
        sx *= inv;
        sy *= inv;
        sz *= inv;
    }
    let mut sum = 0.0f32;
    let mut amp = 1.0f32;
    let mut fscale = 1.0f32;
    for _ in 0..=2 {
        let t = org_blender_noise(fscale * sx, fscale * sy, fscale * sz);
        sum += t * amp;
        amp *= 0.5;
        fscale *= 2.0;
    }
    sum *= 4.0 / 7.0;
    (sum - 0.5) * contrast + intensity - 0.5
}

/// Mesh do emissor (esfera UV achatada de `steam_sim.py`: 24 segmentos, 12 anéis, raio `r` e
/// escala Z 0.25) em coordenadas de célula, para distância geométrica do inflow do Mantaflow.
fn steam_emitter_triangles(radii: [f32; 3]) -> Vec<[[f32; 3]; 3]> {
    const SEG: usize = 24;
    const INTERIOR_RINGS: usize = 11;
    let mut verts: Vec<[f32; 3]> = Vec::with_capacity(INTERIOR_RINGS * SEG + 2);
    for r in 0..INTERIOR_RINGS {
        let j = (r + 1) as f32;
        let phi =
            -std::f32::consts::FRAC_PI_2 + j * std::f32::consts::PI / (INTERIOR_RINGS + 1) as f32;
        let cp = phi.cos();
        let sp = phi.sin();
        for k in 0..SEG {
            let theta = 2.0 * std::f32::consts::PI * k as f32 / SEG as f32;
            verts.push([
                radii[0] * cp * theta.cos(),
                radii[1] * cp * theta.sin(),
                radii[2] * sp,
            ]);
        }
    }
    let south = verts.len();
    verts.push([0.0, 0.0, -radii[2]]);
    let north = verts.len();
    verts.push([0.0, 0.0, radii[2]]);
    let ring = |r: usize, k: usize| r * SEG + (k % SEG);
    let mut tris = Vec::with_capacity(528);
    for k in 0..SEG {
        tris.push([verts[south], verts[ring(0, k)], verts[ring(0, k + 1)]]);
        tris.push([
            verts[north],
            verts[ring(INTERIOR_RINGS - 1, k + 1)],
            verts[ring(INTERIOR_RINGS - 1, k)],
        ]);
    }
    for r in 0..INTERIOR_RINGS - 1 {
        for k in 0..SEG {
            let a = verts[ring(r, k)];
            let b = verts[ring(r, k + 1)];
            let c = verts[ring(r + 1, k + 1)];
            let d = verts[ring(r + 1, k)];
            tris.push([a, b, c]);
            tris.push([a, c, d]);
        }
    }
    tris
}

#[inline]
fn dist2_point_triangle(p: [f32; 3], a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> f32 {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let ap = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    let dot = |u: [f32; 3], v: [f32; 3]| u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return dot(ap, ap);
    }
    let bp = [p[0] - b[0], p[1] - b[1], p[2] - b[2]];
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return dot(bp, bp);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        let q = [a[0] + ab[0] * v, a[1] + ab[1] * v, a[2] + ab[2] * v];
        let r = [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
        return dot(r, r);
    }
    let cp = [p[0] - c[0], p[1] - c[1], p[2] - c[2]];
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return dot(cp, cp);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        let q = [a[0] + ac[0] * w, a[1] + ac[1] * w, a[2] + ac[2] * w];
        let r = [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
        return dot(r, r);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        let bc = [c[0] - b[0], c[1] - b[1], c[2] - b[2]];
        let q = [b[0] + bc[0] * w, b[1] + bc[1] * w, b[2] + bc[2] * w];
        let r = [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
        return dot(r, r);
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    let q = [
        a[0] + ab[0] * v + ac[0] * w,
        a[1] + ab[1] * v + ac[1] * w,
        a[2] + ab[2] * v + ac[2] * w,
    ];
    let r = [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
    dot(r, r)
}

fn steam_emitter_dist2(p: [f32; 3], tris: &[[[f32; 3]; 3]]) -> f32 {
    let mut best = f32::INFINITY;
    for t in tris {
        let d2 = dist2_point_triangle(p, t[0], t[1], t[2]);
        if d2 < best {
            best = d2;
            if best <= 1e-12 {
                break;
            }
        }
    }
    best
}

// ================================================================== grade MAC 3D

/// Geometria imutável da grade MAC (dimensões, espaçamentos e fronteiras).
#[derive(Clone, Copy, Debug)]
struct Grid {
    nx: usize,
    ny: usize,
    nz: usize,
    dx: f32,
    dy: f32,
    dz: f32,
    ox: f32,
    oy: f32,
    oz: f32,
    bounds: Boundaries,
}

impl Grid {
    fn from_config(c: &SmokeConfig) -> Self {
        let nx = c.nx.max(1);
        let ny = c.ny.max(1);
        let nz = c.nz.max(1);
        Grid {
            nx,
            ny,
            nz,
            dx: c.size[0] / nx as f32,
            dy: c.size[1] / ny as f32,
            dz: c.size[2] / nz as f32,
            ox: c.origin[0],
            oy: c.origin[1],
            oz: c.origin[2],
            bounds: c.boundaries,
        }
    }

    #[inline]
    fn cells(&self) -> usize {
        self.nx * self.ny * self.nz
    }

    /// Índice de célula (densidade/temperatura/pressão), layout `i` mais lento, `k` mais rápido.
    #[inline]
    fn ci(&self, i: usize, j: usize, k: usize) -> usize {
        (i * self.ny + j) * self.nz + k
    }

    /// Índice de face `u` em `(i, j, k)`, `i ∈ 0..=nx`, `j ∈ 0..ny`, `k ∈ 0..nz`.
    #[inline]
    fn ui(&self, i: usize, j: usize, k: usize) -> usize {
        (i * self.ny + j) * self.nz + k
    }

    /// Índice de face `v` em `(i, j, k)`, `i ∈ 0..nx`, `j ∈ 0..=ny`, `k ∈ 0..nz`.
    #[inline]
    fn vi(&self, i: usize, j: usize, k: usize) -> usize {
        (i * (self.ny + 1) + j) * self.nz + k
    }

    /// Índice de face `w` em `(i, j, k)`, `i ∈ 0..nx`, `j ∈ 0..ny`, `k ∈ 0..=nz`.
    #[inline]
    fn wi(&self, i: usize, j: usize, k: usize) -> usize {
        (i * self.ny + j) * (self.nz + 1) + k
    }

    #[inline]
    fn cell_center(&self, i: usize, j: usize, k: usize) -> [f32; 3] {
        [
            self.ox + (i as f32 + 0.5) * self.dx,
            self.oy + (j as f32 + 0.5) * self.dy,
            self.oz + (k as f32 + 0.5) * self.dz,
        ]
    }

    /// Coordenadas contínuas de célula para amostragem em `p`.
    ///
    /// Devolve `None` se `p` estiver fora da caixa através de alguma face **aberta** (vácuo);
    /// caso contrário (dentro ou fora apenas por faces fechadas) devolve coordenadas já
    /// limitadas a `[0, n-1]` (gradiente nulo nas paredes fechadas).
    #[inline]
    fn cell_coords_open(&self, x: f32, y: f32, z: f32) -> Option<[f32; 3]> {
        let ex = self.nx as f32 * self.dx;
        let ey = self.ny as f32 * self.dy;
        let ez = self.nz as f32 * self.dz;
        let x_lo = x < self.ox;
        let x_hi = x > self.ox + ex;
        let y_lo = y < self.oy;
        let y_hi = y > self.oy + ey;
        let z_lo = z < self.oz;
        let z_hi = z > self.oz + ez;
        if (x_lo && self.bounds.x_min == Boundary::Open)
            || (x_hi && self.bounds.x_max == Boundary::Open)
            || (y_lo && self.bounds.y_min == Boundary::Open)
            || (y_hi && self.bounds.y_max == Boundary::Open)
            || (z_lo && self.bounds.z_min == Boundary::Open)
            || (z_hi && self.bounds.z_max == Boundary::Open)
        {
            return None;
        }
        let gx = ((x - self.ox) / self.dx - 0.5).clamp(0.0, (self.nx - 1) as f32);
        let gy = ((y - self.oy) / self.dy - 0.5).clamp(0.0, (self.ny - 1) as f32);
        let gz = ((z - self.oz) / self.dz - 0.5).clamp(0.0, (self.nz - 1) as f32);
        Some([gx, gy, gz])
    }

    /// Amostra trilinear de campo no centro das células, com semântica de fronteira (open ⇒ 0).
    #[inline]
    fn sample_cell_adv(&self, f: &[f32], x: f32, y: f32, z: f32) -> f32 {
        match self.cell_coords_open(x, y, z) {
            Some([gx, gy, gz]) => trilinear(f, self.nx, self.ny, self.nz, gx, gy, gz),
            None => 0.0,
        }
    }

    #[inline]
    fn sample_u(&self, u: &[f32], x: f32, y: f32, z: f32) -> f32 {
        let gx = ((x - self.ox) / self.dx).clamp(0.0, self.nx as f32);
        let gy = ((y - self.oy) / self.dy - 0.5).clamp(0.0, (self.ny - 1) as f32);
        let gz = ((z - self.oz) / self.dz - 0.5).clamp(0.0, (self.nz - 1) as f32);
        trilinear(u, self.nx + 1, self.ny, self.nz, gx, gy, gz)
    }

    #[inline]
    fn sample_v(&self, v: &[f32], x: f32, y: f32, z: f32) -> f32 {
        let gx = ((x - self.ox) / self.dx - 0.5).clamp(0.0, (self.nx - 1) as f32);
        let gy = ((y - self.oy) / self.dy).clamp(0.0, self.ny as f32);
        let gz = ((z - self.oz) / self.dz - 0.5).clamp(0.0, (self.nz - 1) as f32);
        trilinear(v, self.nx, self.ny + 1, self.nz, gx, gy, gz)
    }

    #[inline]
    fn sample_w(&self, w: &[f32], x: f32, y: f32, z: f32) -> f32 {
        let gx = ((x - self.ox) / self.dx - 0.5).clamp(0.0, (self.nx - 1) as f32);
        let gy = ((y - self.oy) / self.dy - 0.5).clamp(0.0, (self.ny - 1) as f32);
        let gz = ((z - self.oz) / self.dz).clamp(0.0, self.nz as f32);
        trilinear(w, self.nx, self.ny, self.nz + 1, gx, gy, gz)
    }

    /// Velocidade interpolada (trilinear) em qualquer ponto físico; fora da caixa limita à borda.
    #[inline]
    fn sample_vel(&self, u: &[f32], v: &[f32], w: &[f32], x: f32, y: f32, z: f32) -> [f32; 3] {
        [
            self.sample_u(u, x, y, z),
            self.sample_v(v, x, y, z),
            self.sample_w(w, x, y, z),
        ]
    }

    /// Velocidade no centro da célula `(i, j, k)` (média das faces opostas).
    #[inline]
    fn cell_vel(&self, u: &[f32], v: &[f32], w: &[f32], i: usize, j: usize, k: usize) -> [f32; 3] {
        let uc = 0.5 * (u[self.ui(i, j, k)] + u[self.ui(i + 1, j, k)]);
        let vc = 0.5 * (v[self.vi(i, j, k)] + v[self.vi(i, j + 1, k)]);
        let wc = 0.5 * (w[self.wi(i, j, k)] + w[self.wi(i, j, k + 1)]);
        [uc, vc, wc]
    }
}

/// Interpolação trilinear em campo indexado `(i·d1 + j)·d2 + k`, com coordenadas limitadas.
#[inline]
fn trilinear(f: &[f32], d0: usize, d1: usize, d2: usize, g0: f32, g1: f32, g2: f32) -> f32 {
    let d0 = d0.max(1);
    let d1 = d1.max(1);
    let d2 = d2.max(1);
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
    let at = |i: usize, j: usize, k: usize| -> f32 { f[(i * d1 + j) * d2 + k] };
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let c00 = lerp(at(x0, y0, z0), at(x1, y0, z0), tx);
    let c10 = lerp(at(x0, y1, z0), at(x1, y1, z0), tx);
    let c01 = lerp(at(x0, y0, z1), at(x1, y0, z1), tx);
    let c11 = lerp(at(x0, y1, z1), at(x1, y1, z1), tx);
    lerp(lerp(c00, c10, ty), lerp(c01, c11, ty), tz)
}

// ================================================================== saída/consulta pública

/// Visão emprestada dos campos da simulação (para UI, render M4 e testes).
#[derive(Clone, Copy, Debug)]
pub struct Fields<'a> {
    /// Dimensão X da grade.
    pub nx: usize,
    /// Dimensão Y da grade.
    pub ny: usize,
    /// Dimensão Z da grade.
    pub nz: usize,
    /// Canto mínimo da caixa em metros.
    pub origin: [f32; 3],
    /// Tamanho da caixa em metros.
    pub size: [f32; 3],
    /// Faces `u`: `(nx+1)·ny·nz`, layout `(i·ny + j)·nz + k`.
    pub u: &'a [f32],
    /// Faces `v`: `nx·(ny+1)·nz`, layout `(i·(ny+1) + j)·nz + k`.
    pub v: &'a [f32],
    /// Faces `w`: `nx·ny·(nz+1)`, layout `(i·ny + j)·(nz+1) + k`.
    pub w: &'a [f32],
    /// Densidade no centro das células: `nx·ny·nz`, layout `(i·ny + j)·nz + k`.
    pub density: &'a [f32],
    /// Temperatura no centro das células (mesmo layout de `density`).
    pub temperature: &'a [f32],
    /// Combustível no centro das células (M7; mesmo layout de `density`). Fica zerado quando o
    /// fogo está desligado.
    pub fuel: &'a [f32],
    /// Taxa instantânea de queima por célula (M7; combustível consumido por segundo, mesmo
    /// layout de `density`). Zerada quando não há combustão no último subpasso.
    pub burn: &'a [f32],
    /// Configuração ativa (parâmetros de `use_noise`/`density_noise`).
    pub config: &'a SmokeConfig,
    /// Número do frame corrente do simulador.
    pub frame: u32,
    /// Tempo simulado corrente em segundos.
    pub time: f32,
}

impl<'a> Fields<'a> {
    fn grid(&self) -> Grid {
        let nx = self.nx.max(1);
        let ny = self.ny.max(1);
        let nz = self.nz.max(1);
        Grid {
            nx,
            ny,
            nz,
            dx: self.size[0] / nx as f32,
            dy: self.size[1] / ny as f32,
            dz: self.size[2] / nz as f32,
            ox: self.origin[0],
            oy: self.origin[1],
            oz: self.origin[2],
            bounds: Boundaries::open(),
        }
    }

    /// Tamanho das células `[dx, dy, dz]` em metros.
    pub fn cell_size(&self) -> [f32; 3] {
        let g = self.grid();
        [g.dx, g.dy, g.dz]
    }

    /// Número total de células.
    pub fn cell_count(&self) -> usize {
        self.nx.saturating_mul(self.ny).saturating_mul(self.nz)
    }

    /// Limites da caixa: `(min, max)` em metros.
    pub fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        (
            self.origin,
            [
                self.origin[0] + self.size[0],
                self.origin[1] + self.size[1],
                self.origin[2] + self.size[2],
            ],
        )
    }

    /// Densidade na célula `(i, j, k)`; `0.0` fora dos limites.
    pub fn density_at(&self, i: usize, j: usize, k: usize) -> f32 {
        if i < self.nx && j < self.ny && k < self.nz {
            self.density[(i * self.ny + j) * self.nz + k]
        } else {
            0.0
        }
    }

    /// Temperatura na célula `(i, j, k)`; `0.0` fora dos limites.
    pub fn temperature_at(&self, i: usize, j: usize, k: usize) -> f32 {
        if i < self.nx && j < self.ny && k < self.nz {
            self.temperature[(i * self.ny + j) * self.nz + k]
        } else {
            0.0
        }
    }

    /// Componente `u` na face `(i, j, k)` (`i ≤ nx`); `0.0` fora dos limites.
    pub fn u_at(&self, i: usize, j: usize, k: usize) -> f32 {
        if i <= self.nx && j < self.ny && k < self.nz {
            self.u[(i * self.ny + j) * self.nz + k]
        } else {
            0.0
        }
    }

    /// Componente `v` na face `(i, j, k)` (`j ≤ ny`); `0.0` fora dos limites.
    pub fn v_at(&self, i: usize, j: usize, k: usize) -> f32 {
        if i < self.nx && j <= self.ny && k < self.nz {
            self.v[(i * (self.ny + 1) + j) * self.nz + k]
        } else {
            0.0
        }
    }

    /// Componente `w` na face `(i, j, k)` (`k ≤ nz`); `0.0` fora dos limites.
    pub fn w_at(&self, i: usize, j: usize, k: usize) -> f32 {
        if i < self.nx && j < self.ny && k <= self.nz {
            self.w[(i * self.ny + j) * (self.nz + 1) + k]
        } else {
            0.0
        }
    }

    /// Densidade interpolada trilinearmente em `(x, y, z)` (metros); `0.0` fora da caixa.
    pub fn sample_density(&self, x: f32, y: f32, z: f32) -> f32 {
        self.grid().sample_cell_adv(self.density, x, y, z)
    }

    /// Temperatura interpolada trilinearmente em `(x, y, z)`; `0.0` fora da caixa.
    pub fn sample_temperature(&self, x: f32, y: f32, z: f32) -> f32 {
        self.grid().sample_cell_adv(self.temperature, x, y, z)
    }

    /// Velocidade interpolada trilinearmente em `(x, y, z)` (limitada à borda da caixa).
    pub fn sample_velocity(&self, x: f32, y: f32, z: f32) -> [f32; 3] {
        self.grid().sample_vel(self.u, self.v, self.w, x, y, z)
    }

    /// Combustível na célula `(i, j, k)` (M7); `0.0` fora dos limites.
    pub fn fuel_at(&self, i: usize, j: usize, k: usize) -> f32 {
        if i < self.nx && j < self.ny && k < self.nz {
            self.fuel[(i * self.ny + j) * self.nz + k]
        } else {
            0.0
        }
    }

    /// Taxa de queima diagnóstica na célula `(i, j, k)` (M7); `0.0` fora dos limites.
    pub fn burn_at(&self, i: usize, j: usize, k: usize) -> f32 {
        if i < self.nx && j < self.ny && k < self.nz {
            self.burn[(i * self.ny + j) * self.nz + k]
        } else {
            0.0
        }
    }

    /// Combustível interpolado trilinearmente em `(x, y, z)` (metros); `0.0` fora da caixa.
    pub fn sample_fuel(&self, x: f32, y: f32, z: f32) -> f32 {
        self.grid().sample_cell_adv(self.fuel, x, y, z)
    }

    /// Taxa de queima diagnóstica interpolada trilinearmente em `(x, y, z)`; `0.0` fora da caixa.
    pub fn sample_burn(&self, x: f32, y: f32, z: f32) -> f32 {
        self.grid().sample_cell_adv(self.burn, x, y, z)
    }

    /// Aproximação do campo `density_noise` em `(x, y, z)`: densidade base advectada
    /// amostrada trilinearmente e modulada pelo detalhe procedural 2× quando
    /// `config.use_noise` está ligado (ver [`SmokeFrame::density_noise_field`]).
    pub fn sample_density_noise(&self, x: f32, y: f32, z: f32) -> f32 {
        let q = DensityNoiseParams::from_config(self.config, self.frame, self.time);
        density_noise_sample_grid(&self.grid(), self.density, [x, y, z], &q)
    }

    /// Campo `density_noise` aproximado em 2× resolução (layout `i` lento, `k` rápido):
    /// `None` quando `config.use_noise` está desligado. Ver
    /// [`SmokeFrame::density_noise_field`] para as limitações desta aproximação.
    pub fn density_noise_field(&self) -> Option<Vec<f32>> {
        let q = DensityNoiseParams::from_config(self.config, self.frame, self.time);
        density_noise_field_grid(&self.grid(), self.density, &q)
    }
}

/// Estatísticas agregadas dos campos (para testes, UI e validação M6).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmokeStats {
    /// Massa total: `Σ densidade · θ` (θ = volume da célula).
    pub mass: f32,
    /// Centroide ponderado pela densidade em metros; `None` se a massa for desprezível.
    pub centroid: Option<[f32; 3]>,
    /// Energia cinética: `Σ ½·|v_célula|²·θ`.
    pub kinetic_energy: f32,
    /// Energia térmica: `Σ temperatura·θ`.
    pub thermal_energy: f32,
    /// Combustível não queimado total: `Σ fuel·θ` (M7; 0 com fogo desligado).
    pub fuel: f32,
    /// Taxa instantânea total de queima: `Σ burn·θ` (M7; combustível por segundo).
    pub burn_rate: f32,
    /// Calor acumulado liberado pela combustão: `Σ queimado·heat_release·θ` desde o início
    /// (M7; 0 com fogo desligado; não desconta resfriamento).
    pub heat_release: f32,
    /// Energia total: `kinetic_energy + thermal_energy`.
    pub energy: f32,
    /// Maior módulo de velocidade nas faces (m/s).
    pub max_speed: f32,
    /// Maior densidade.
    pub max_density: f32,
    /// Maior temperatura.
    pub max_temperature: f32,
    /// Raiz da média quadrática da divergência (`1/s`).
    pub rms_divergence: f32,
    /// Maior divergência absoluta (`1/s`).
    pub max_abs_divergence: f32,
}

/// Resultado de um passo de frame ([`SmokeSim::step`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepReport {
    /// Número do frame após o passo (começa em 0 e incrementa a cada `step`).
    pub frame: u32,
    /// Quantos subpassos CFL foram executados dentro do frame.
    pub substeps: u32,
    /// CFL estimado antes dos subpassos (`v_max·dt/min(dx,dy,dz)`).
    pub cfl: f32,
    /// Soma das iterações de CG em todos os subpassos.
    pub pressure_iterations: u32,
    /// Pior resíduo relativo do CG entre os subpassos.
    pub pressure_residual: f32,
}

/// Informação de uma projeção de pressão ([`SmokeSim::project_velocity`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ProjectionInfo {
    /// Iterações do gradiente conjugado.
    pub iterations: u32,
    /// Resíduo relativo final `||r||/||b||` (0 se não havia divergência).
    pub residual: f32,
    /// RMS da divergência antes da projeção (`1/s`).
    pub rms_divergence_before: f32,
    /// RMS da divergência depois da projeção (`1/s`).
    pub rms_divergence_after: f32,
}

// ================================================================== simulação

/// Simulador de fumaça/vapor em grade MAC 3D (M1 + M2), com cache `.tsteam` (M3).
///
/// Criação: [`SmokeSim::new`] valida a configuração; avance com [`SmokeSim::step`] (um frame de
/// tempo `dt` em segundos, com subpassos CFL internos) ou [`SmokeSim::advance_to`] (até um
/// número de frame). Consulte [`SmokeSim::fields`], [`SmokeSim::sample_density`],
/// [`SmokeSim::stats`] e grave/leia [`SmokeCache`].
#[derive(Clone, Debug)]
pub struct SmokeSim {
    config: SmokeConfig,
    grid: Grid,
    u: Vec<f32>,
    v: Vec<f32>,
    w: Vec<f32>,
    density: Vec<f32>,
    temperature: Vec<f32>,
    fuel: Vec<f32>,
    burn: Vec<f32>,
    pressure: Vec<f32>,
    frame: u32,
    time: f32,
    heat_released: f64,
    steam_keys: Option<SteamKeyframeTable>,
}

impl SmokeSim {
    /// Cria o simulador zerado a partir de `config`.
    ///
    /// Retorna [`SmokeError::InvalidConfig`] para resolução zero, caixa degenerada, parâmetros
    /// não finitos/negativos onde não faz sentido, ou grade acima de [`MAX_CELLS`].
    pub fn new(config: SmokeConfig) -> Result<Self, SmokeError> {
        validate_config(&config)?;
        let grid = Grid::from_config(&config);
        let cells = grid.cells();
        let nu = (grid.nx + 1) * grid.ny * grid.nz;
        let nv = grid.nx * (grid.ny + 1) * grid.nz;
        let nw = grid.nx * grid.ny * (grid.nz + 1);
        let steam_keys = if config.keyframe_rng == KeyframeRng::PythonMt19937 {
            Some(SteamKeyframeTable::from_params(
                config.seed,
                config.emitter.flicker,
                config.steam_frames,
            ))
        } else {
            None
        };
        Ok(SmokeSim {
            config,
            grid,
            u: vec![0.0; nu],
            v: vec![0.0; nv],
            w: vec![0.0; nw],
            density: vec![0.0; cells],
            temperature: vec![0.0; cells],
            fuel: vec![0.0; cells],
            burn: vec![0.0; cells],
            pressure: vec![0.0; cells],
            frame: 0,
            time: 0.0,
            heat_released: 0.0,
            steam_keys,
        })
    }

    /// Configuração em uso.
    pub fn config(&self) -> &SmokeConfig {
        &self.config
    }

    /// Número de frames já simulados (inicia em 0).
    pub fn frame(&self) -> u32 {
        self.frame
    }

    /// Tempo simulado acumulado em segundos.
    pub fn time(&self) -> f32 {
        self.time
    }

    /// Dimensões da grade `[nx, ny, nz]`.
    pub fn dims(&self) -> [usize; 3] {
        [self.grid.nx, self.grid.ny, self.grid.nz]
    }

    /// Tamanho das células `[dx, dy, dz]` em metros.
    pub fn cell_size(&self) -> [f32; 3] {
        [self.grid.dx, self.grid.dy, self.grid.dz]
    }

    /// Limites do volume: `(min, max)` em metros.
    pub fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        let g = self.grid;
        (
            [g.ox, g.oy, g.oz],
            [
                g.ox + g.nx as f32 * g.dx,
                g.oy + g.ny as f32 * g.dy,
                g.oz + g.nz as f32 * g.dz,
            ],
        )
    }

    /// Visão dos campos atuais (velocidades nas faces, densidade e temperatura no centro).
    pub fn fields(&self) -> Fields<'_> {
        let g = self.grid;
        Fields {
            nx: g.nx,
            ny: g.ny,
            nz: g.nz,
            origin: [g.ox, g.oy, g.oz],
            size: [g.nx as f32 * g.dx, g.ny as f32 * g.dy, g.nz as f32 * g.dz],
            u: &self.u,
            v: &self.v,
            w: &self.w,
            density: &self.density,
            temperature: &self.temperature,
            fuel: &self.fuel,
            burn: &self.burn,
            config: &self.config,
            frame: self.frame,
            time: self.time,
        }
    }

    /// Tabela de keyframes Python/MT19937 em uso (ou `None` no modo clássico `SplitMix64`).
    pub fn steam_keyframes(&self) -> Option<&SteamKeyframeTable> {
        self.steam_keys.as_ref()
    }

    /// Aproximação do campo `density_noise` em `(x, y, z)` (ver
    /// [`SmokeFrame::density_noise_field`]).
    pub fn sample_density_noise(&self, x: f32, y: f32, z: f32) -> f32 {
        let q = DensityNoiseParams::from_config(&self.config, self.frame, self.time);
        density_noise_sample_grid(&self.grid, &self.density, [x, y, z], &q)
    }

    /// Aproximação do campo `density_noise` em 2× resolução (layout `i` lento, `k` rápido):
    /// `None` quando `use_noise` está desligado. Ver [`SmokeFrame::density_noise_field`].
    pub fn density_noise_field(&self) -> Option<Vec<f32>> {
        let q = DensityNoiseParams::from_config(&self.config, self.frame, self.time);
        density_noise_field_grid(&self.grid, &self.density, &q)
    }

    /// Densidade interpolada trilinearmente em `(x, y, z)` (metros); `0.0` fora da caixa.
    pub fn sample_density(&self, x: f32, y: f32, z: f32) -> f32 {
        self.grid.sample_cell_adv(&self.density, x, y, z)
    }

    /// Temperatura interpolada trilinearmente em `(x, y, z)`; `0.0` fora da caixa.
    pub fn sample_temperature(&self, x: f32, y: f32, z: f32) -> f32 {
        self.grid.sample_cell_adv(&self.temperature, x, y, z)
    }

    /// Combustível interpolado trilinearmente em `(x, y, z)` (M7); `0.0` fora da caixa.
    pub fn sample_fuel(&self, x: f32, y: f32, z: f32) -> f32 {
        self.grid.sample_cell_adv(&self.fuel, x, y, z)
    }

    /// Taxa de queima diagnóstica interpolada trilinearmente em `(x, y, z)` (M7).
    pub fn sample_burn(&self, x: f32, y: f32, z: f32) -> f32 {
        self.grid.sample_cell_adv(&self.burn, x, y, z)
    }

    /// Velocidade interpolada trilinearmente em `(x, y, z)` (limitada à borda da caixa).
    pub fn sample_velocity(&self, x: f32, y: f32, z: f32) -> [f32; 3] {
        self.grid.sample_vel(&self.u, &self.v, &self.w, x, y, z)
    }

    /// RMS da divergência atual do campo de velocidade (`1/s`).
    pub fn rms_divergence(&self) -> f32 {
        let g = self.grid;
        divergence_rms_max(&g, &self.u, &self.v, &self.w).0
    }

    /// Estatísticas agregadas (massa, centroide, energias, máximos e divergência).
    pub fn stats(&self) -> SmokeStats {
        let g = self.grid;
        let theta = (g.dx * g.dy * g.dz) as f64;

        #[derive(Clone, Copy, Default)]
        struct Part {
            mass: f64,
            mx: f64,
            my: f64,
            mz: f64,
            kin: f64,
            therm: f64,
            fuel: f64,
            burn: f64,
            max_d: f32,
            max_t: f32,
        }

        let parts: Vec<Part> = (0..g.nx)
            .into_par_iter()
            .map(|i| {
                let mut p = Part::default();
                for j in 0..g.ny {
                    for k in 0..g.nz {
                        let c = g.ci(i, j, k);
                        let d = self.density[c];
                        if d > p.max_d {
                            p.max_d = d;
                        }
                        let t = self.temperature[c];
                        if t > p.max_t {
                            p.max_t = t;
                        }
                        let pos = g.cell_center(i, j, k);
                        let wgt = d as f64 * theta;
                        p.mass += wgt;
                        p.mx += wgt * pos[0] as f64;
                        p.my += wgt * pos[1] as f64;
                        p.mz += wgt * pos[2] as f64;
                        let vel = g.cell_vel(&self.u, &self.v, &self.w, i, j, k);
                        let v2 = (vel[0] * vel[0] + vel[1] * vel[1] + vel[2] * vel[2]) as f64;
                        p.kin += 0.5 * v2 * theta;
                        p.therm += t as f64 * theta;
                        p.fuel += self.fuel[c] as f64 * theta;
                        p.burn += self.burn[c] as f64 * theta;
                    }
                }
                p
            })
            .collect();

        let mut total = Part::default();
        for p in parts {
            total.mass += p.mass;
            total.mx += p.mx;
            total.my += p.my;
            total.mz += p.mz;
            total.kin += p.kin;
            total.therm += p.therm;
            total.fuel += p.fuel;
            total.burn += p.burn;
            total.max_d = total.max_d.max(p.max_d);
            total.max_t = total.max_t.max(p.max_t);
        }

        let centroid = if total.mass > 1e-12 {
            Some([
                (total.mx / total.mass) as f32,
                (total.my / total.mass) as f32,
                (total.mz / total.mass) as f32,
            ])
        } else {
            None
        };

        let mut max_speed = 0.0f32;
        for arr in [&self.u, &self.v, &self.w] {
            for &val in arr.iter() {
                let a = val.abs();
                if a > max_speed {
                    max_speed = a;
                }
            }
        }
        let (rms_div, max_div) = divergence_rms_max(&g, &self.u, &self.v, &self.w);
        SmokeStats {
            mass: total.mass as f32,
            centroid,
            kinetic_energy: total.kin as f32,
            thermal_energy: total.therm as f32,
            fuel: total.fuel as f32,
            burn_rate: total.burn as f32,
            heat_release: self.heat_released as f32,
            energy: (total.kin + total.therm) as f32,
            max_speed,
            max_density: total.max_d,
            max_temperature: total.max_t,
            rms_divergence: rms_div,
            max_abs_divergence: max_div,
        }
    }

    /// Massa total (`Σ densidade · θ`).
    pub fn mass(&self) -> f32 {
        self.stats().mass
    }

    /// Centroide ponderado pela densidade em metros (`None` se vazio).
    pub fn centroid(&self) -> Option<[f32; 3]> {
        self.stats().centroid
    }

    /// Energia total: cinética (`Σ ½|v|²θ`) + térmica (`Σ T·θ`).
    pub fn energy(&self) -> f32 {
        self.stats().energy
    }

    /// Combustível não queimado total (`Σ fuel·θ`; M7).
    pub fn fuel_total(&self) -> f32 {
        self.stats().fuel
    }

    /// Taxa instantânea total de queima (`Σ burn·θ`; M7).
    pub fn burn_rate(&self) -> f32 {
        self.stats().burn_rate
    }

    /// Calor total acumulado liberado pela combustão (M7).
    pub fn heat_release(&self) -> f32 {
        self.stats().heat_release
    }

    /// Combustível no centro da célula `(i, j, k)` (M7); `0.0` fora dos limites.
    pub fn fuel_at(&self, i: usize, j: usize, k: usize) -> f32 {
        let g = self.grid;
        if i < g.nx && j < g.ny && k < g.nz {
            self.fuel[g.ci(i, j, k)]
        } else {
            0.0
        }
    }

    /// Taxa de queima diagnóstica na célula `(i, j, k)` (M7); `0.0` fora dos limites.
    pub fn burn_at(&self, i: usize, j: usize, k: usize) -> f32 {
        let g = self.grid;
        if i < g.nx && j < g.ny && k < g.nz {
            self.burn[g.ci(i, j, k)]
        } else {
            0.0
        }
    }

    /// Avança exatamente um frame de tempo `dt` (segundos), com subpassos CFL internos.
    ///
    /// Retorna [`SmokeError::InvalidDt`] se `dt` não for finito ou for `<= 0`.
    pub fn step(&mut self, dt: f32) -> Result<StepReport, SmokeError> {
        if !dt.is_finite() || dt <= 0.0 {
            return Err(SmokeError::InvalidDt(dt));
        }
        let dt = dt * self.config.time_scale;
        let g = self.grid;
        let max_speed = self.max_speed_estimate();
        let h_min = g.dx.min(g.dy).min(g.dz);
        let cfl = max_speed * dt / h_min;
        let want = (cfl / self.config.cfl_condition).ceil();
        let substeps = if want.is_finite() && want > 1.0 {
            (want as u32).clamp(1, self.config.max_substeps)
        } else {
            1
        };
        let dt_sub = dt / substeps as f32;
        let mut pressure_iterations = 0u32;
        let mut pressure_residual = 0f32;
        for s in 0..substeps {
            let t0 = self.time + dt_sub * s as f32;
            let info = self.substep(dt_sub, t0);
            pressure_iterations += info.iterations;
            if info.residual > pressure_residual {
                pressure_residual = info.residual;
            }
        }
        self.frame += 1;
        self.time += dt;
        Ok(StepReport {
            frame: self.frame,
            substeps,
            cfl,
            pressure_iterations,
            pressure_residual,
        })
    }

    /// Avança com passos de `dt` até `self.frame() >= frame`; devolve quantos frames avançou.
    ///
    /// Se o simulador já estiver em `frame` ou além, não faz nada e devolve `0`.
    /// Retorna [`SmokeError::InvalidDt`] se `dt` for inválido (mesmo que já esteja no alvo).
    pub fn advance_to(&mut self, frame: u32, dt: f32) -> Result<u32, SmokeError> {
        if !dt.is_finite() || dt <= 0.0 {
            return Err(SmokeError::InvalidDt(dt));
        }
        let mut n = 0u32;
        while self.frame < frame {
            self.step(dt)?;
            n += 1;
        }
        Ok(n)
    }

    /// Projeta o campo de velocidade atual (remove a divergência) sem avançar o tempo.
    ///
    /// Útil para validação (mede divergência antes/depois) e para preparar campos injetados
    /// manualmente. O `dt` da projeção é 1.0 (a correção de velocidade independe dele).
    pub fn project_velocity(&mut self) -> Result<ProjectionInfo, SmokeError> {
        let g = self.grid;
        let info = project_velocity_fields(
            &g,
            &mut self.u,
            &mut self.v,
            &mut self.w,
            &mut self.pressure,
            &self.config,
            1.0,
        );
        Ok(info)
    }

    /// Renderiza o estado atual (densidade/temperatura no frame corrente) com o render
    /// volumétrico M4 ([`render_volume`]) — atalho para o preview ao vivo da UI, sem cache.
    ///
    /// `shot` fornece sol/céu (ver [`render_volume`]); `None` usa os valores de fallback de
    /// [`VolumeRenderOpts`]. O frame usado como rótulo/semente de ruído é `self.frame`.
    pub fn render_volume(
        &self,
        camera: &Camera,
        opts: &VolumeRenderOpts,
        shot: Option<&Shot>,
    ) -> Result<VolumeImage, SmokeError> {
        let fr = self.snapshot(self.frame);
        render_volume(&fr, &self.config, camera, opts, shot)
    }

    /// Captura densidade, temperatura e (com fogo ligado) combustível/diagnóstico de queima
    /// atuais num [`SmokeFrame`] rotulado com `frame`. Com fogo desligado os vetores `fuel` e
    /// `burn` ficam vazios (cache v1, compatível com o formato legado).
    pub fn snapshot(&self, frame: u32) -> SmokeFrame {
        let (fuel, burn) = if self.config.fire.enabled {
            (self.fuel.clone(), self.burn.clone())
        } else {
            (Vec::new(), Vec::new())
        };
        SmokeFrame {
            frame,
            time: self.time,
            density: self.density.clone(),
            temperature: self.temperature.clone(),
            fuel,
            burn,
        }
    }

    /// Grava um cache `.tsteam` de um frame com o estado atual (atalho para
    /// [`SmokeCache::new`] + [`SmokeCache::capture`] + [`SmokeCache::write`]).
    pub fn write_cache(&self, path: impl AsRef<Path>) -> Result<(), SmokeError> {
        let mut cache = SmokeCache::new(self);
        cache.capture(self, self.frame)?;
        cache.write(path)
    }

    /// Lê um cache `.tsteam` do disco (atalho para [`SmokeCache::read`]).
    pub fn read_cache(path: impl AsRef<Path>) -> Result<SmokeCache, SmokeError> {
        SmokeCache::read(path)
    }

    /// Restaura densidade/temperatura (e combustível/diagnóstico, se presentes) de um
    /// [`SmokeFrame`] no simulador. Frames v1 sem `fuel`/`burn` restauram ambos como zero.
    ///
    /// O cache M3 não guarda velocidade: as faces de velocidade e a pressão são zeradas e o
    /// contador `frame`/`time` passa a ser o do frame restaurado. O acumulador de calor
    /// liberado ([`SmokeStats::heat_release`]) é reiniciado. Valores não finitos ou negativos
    /// de densidade/temperatura/combustível são saneados para zero.
    pub fn load_frame(&mut self, frame: &SmokeFrame) -> Result<(), SmokeError> {
        let cells = self.grid.cells();
        if frame.density.len() != cells || frame.temperature.len() != cells {
            return Err(SmokeError::InvalidCache(format!(
                "frame {} tem {}×densidade e {}×temperatura, esperado {cells} células para a grade {}×{}×{}",
                frame.frame,
                frame.density.len(),
                frame.temperature.len(),
                self.grid.nx,
                self.grid.ny,
                self.grid.nz
            )));
        }
        if (!frame.fuel.is_empty() && frame.fuel.len() != cells)
            || (!frame.burn.is_empty() && frame.burn.len() != cells)
        {
            return Err(SmokeError::InvalidCache(format!(
                "frame {} tem {}×combustível e {}×queima, esperado 0 ou {cells} células",
                frame.frame,
                frame.fuel.len(),
                frame.burn.len()
            )));
        }
        self.density.copy_from_slice(&frame.density);
        self.temperature.copy_from_slice(&frame.temperature);
        if frame.fuel.len() == cells {
            self.fuel.copy_from_slice(&frame.fuel);
        } else {
            self.fuel.fill(0.0);
        }
        if frame.burn.len() == cells {
            self.burn.copy_from_slice(&frame.burn);
        } else {
            self.burn.fill(0.0);
        }
        self.u.fill(0.0);
        self.v.fill(0.0);
        self.w.fill(0.0);
        self.pressure.fill(0.0);
        self.frame = frame.frame;
        self.time = frame.time;
        self.heat_released = 0.0;
        self.sanitize();
        Ok(())
    }

    // ---------------------------------------------------------------- passos internos

    fn max_speed_estimate(&self) -> f32 {
        let mut m = 0.0f32;
        for arr in [&self.u, &self.v, &self.w] {
            for &val in arr.iter() {
                let a = val.abs();
                if a > m {
                    m = a;
                }
            }
        }
        let e = &self.config.emitter;
        if e.enabled {
            let v = (e.velocity[0] * e.velocity[0]
                + e.velocity[1] * e.velocity[1]
                + e.velocity[2] * e.velocity[2])
                .sqrt();
            if v.is_finite() && v > m {
                m = v;
            }
        }
        let w = &self.config.wind;
        let wm = (w[0] * w[0] + w[1] * w[1] + w[2] * w[2]).sqrt();
        if wm.is_finite() && wm > m {
            m = wm * (1.0 + self.config.wind_variation);
        }
        m
    }

    fn substep(&mut self, dt: f32, time_start: f32) -> ProjectionInfo {
        let g = self.grid;
        let steam_mode = self.config.keyframe_rng == KeyframeRng::PythonMt19937;
        if steam_mode {
            // Ordem do `smoke_step` do Mantaflow/Blender: inflow → dissolve → advecta escalares
            // com a velocidade antiga → advecta velocidade → vorticidade → empuxo → forças
            // (vento/turbulência) → velocidade inicial do inflow → projeção de pressão.
            let mask = self.emit_steam();
            self.apply_dissipation(dt);
            let (dn, tn) = advect_scalars(
                &g,
                self.config.advection,
                &self.u,
                &self.v,
                &self.w,
                &self.density,
                &self.temperature,
                dt,
            );
            self.density = dn;
            self.temperature = tn;
            if self.config.fire.enabled {
                self.fuel = advect_scalar_field(
                    &g,
                    self.config.advection,
                    &self.u,
                    &self.v,
                    &self.w,
                    &self.fuel,
                    dt,
                );
            }
            let (un, vn, wn) = advect_velocity_fields(&g, &self.u, &self.v, &self.w, dt);
            self.u = un;
            self.v = vn;
            self.w = wn;
            self.apply_vorticity_confinement(dt);
            self.apply_buoyancy(dt);
            self.apply_wind(dt);
            self.apply_turbulence(dt, time_start);
            self.apply_steam_initial_velocity(&mask);
            enforce_velocity_bc(&g, &mut self.u, &mut self.v, &mut self.w);
            let info = project_velocity_fields(
                &g,
                &mut self.u,
                &mut self.v,
                &mut self.w,
                &mut self.pressure,
                &self.config,
                dt,
            );
            if self.config.fire.enabled {
                self.apply_combustion(dt);
            }
            self.sanitize();
            return info;
        }
        self.emit(dt, time_start);
        self.apply_wind(dt);
        self.apply_turbulence(dt, time_start);
        self.apply_buoyancy(dt);
        self.apply_vorticity_confinement(dt);
        enforce_velocity_bc(&g, &mut self.u, &mut self.v, &mut self.w);

        let (un, vn, wn) = advect_velocity_fields(&g, &self.u, &self.v, &self.w, dt);
        self.u = un;
        self.v = vn;
        self.w = wn;

        let (dn, tn) = advect_scalars(
            &g,
            self.config.advection,
            &self.u,
            &self.v,
            &self.w,
            &self.density,
            &self.temperature,
            dt,
        );
        self.density = dn;
        self.temperature = tn;
        if self.config.fire.enabled {
            let fuel_n = advect_scalar_field(
                &g,
                self.config.advection,
                &self.u,
                &self.v,
                &self.w,
                &self.fuel,
                dt,
            );
            self.fuel = fuel_n;
        }

        enforce_velocity_bc(&g, &mut self.u, &mut self.v, &mut self.w);
        let info = project_velocity_fields(
            &g,
            &mut self.u,
            &mut self.v,
            &mut self.w,
            &mut self.pressure,
            &self.config,
            dt,
        );
        if self.config.fire.enabled {
            self.apply_combustion(dt);
        }
        self.apply_dissipation(dt);
        self.sanitize();
        info
    }

    /// Soma a força por célula (já em Δvelocidade por subpasso) às faces MAC como média de
    /// 0,5 entre células vizinhas (célula ausente = 0, como no `KnApplyForceField` do
    /// Mantaflow para a grade de força esparsa).
    fn add_steam_cell_force(&mut self, fx: &[f32], fy: &[f32], fz: &[f32]) {
        let g = self.grid;
        for i in 0..=g.nx {
            for j in 0..g.ny {
                for k in 0..g.nz {
                    let mut a = 0.0f32;
                    if i > 0 {
                        a += fx[g.ci(i - 1, j, k)];
                    }
                    if i < g.nx {
                        a += fx[g.ci(i, j, k)];
                    }
                    let idx = g.ui(i, j, k);
                    self.u[idx] += 0.5 * a;
                }
            }
        }
        for j in 0..=g.ny {
            for i in 0..g.nx {
                for k in 0..g.nz {
                    let mut a = 0.0f32;
                    if j > 0 {
                        a += fy[g.ci(i, j - 1, k)];
                    }
                    if j < g.ny {
                        a += fy[g.ci(i, j, k)];
                    }
                    let idx = g.vi(i, j, k);
                    self.v[idx] += 0.5 * a;
                }
            }
        }
        for k in 0..=g.nz {
            for i in 0..g.nx {
                for j in 0..g.ny {
                    let mut a = 0.0f32;
                    if k > 0 {
                        a += fz[g.ci(i, j, k - 1)];
                    }
                    if k < g.nz {
                        a += fz[g.ci(i, j, k)];
                    }
                    let idx = g.wi(i, j, k);
                    self.w[idx] += 0.5 * a;
                }
            }
        }
    }

    /// Inflow fiel ao Mantaflow/Blender no modo Python (`KeyframeRng::PythonMt19937`):
    ///
    /// O `steam_sim.py` usa um emissor UV-sphere achatado (raio `r`, escala Z 0,25) com
    /// `flow_source='MESH'`, `surface_distance=1.0` (em células), `texture_size=1.0` e textura
    /// CLOUDS `noise_scale=r·0.75`, `contrast=2.4`, `use_clamp=False`. Para cada centro de
    /// célula, o Blender calcula a distância ao mesh do emissor (em coordenadas de célula),
    /// `strength = sqrt(1 - dist/1.0)`, multiplica pelo `tin` da textura em coordenadas
    /// `((i - fcx)/nx, (j - fcy)/ny, (k - fcz)/nz - texture_offset)` e pelo `density` chaveado
    /// da fcurve; a densidade sobe para `emission·density` e a temperatura para 1,6 onde a
    /// emissão é positiva. Células da camada de fronteira inferior (`índice 0` por eixo) não
    /// recebem inflow (o loop de emissão do Blender/Mantaflow não as amostra nas fixtures).
    fn emit_steam(&mut self) -> Vec<u8> {
        let g = self.grid;
        let cells = g.cells();
        let mut mask = vec![0u8; cells];
        let cfg = self.config.clone();
        let e = cfg.emitter;
        if !e.enabled || e.radius <= 0.0 {
            return mask;
        }
        let blender_frame = self.frame.wrapping_add(1);
        let table = match self.steam_keys.as_ref() {
            Some(t) => t.clone(),
            None => SteamKeyframeTable::from_params(cfg.seed, e.flicker, cfg.steam_frames),
        };
        let (tex_offset, density_key) = table.emitter_at(blender_frame);
        // `flow_settings.subframes = 2`: a partir do frame 2 o Blender amostra o emissor em 3
        // sub-tempos do frame (`f-1+1/3`, `f-1+2/3`, `f`) e combina os mapas de emissão por
        // máximo (`bb_combineMaps` com `additive=false`). O `density` escalar usado depois em
        // `apply_inflow_fields` é o valor do frame final.
        let sub_offsets: Vec<f32> = if blender_frame <= 1 {
            vec![tex_offset]
        } else {
            let base = blender_frame as f32 - 1.0;
            (1..=3)
                .map(|s| table.emitter_at_time(base + s as f32 / 3.0).0)
                .collect()
        };
        if e.texture_size <= 0.0 {
            return mask;
        }
        let fcx = (e.center[0] - g.ox) / g.dx;
        let fcy = (e.center[1] - g.oy) / g.dy;
        let fcz = (e.center[2] - g.oz) / g.dz;
        let rx = e.radius / g.dx;
        let ry = e.radius / g.dy;
        let rz = e.radius * e.flatten / g.dz;
        let tris = steam_emitter_triangles([rx, ry, rz]);
        // Células candidatas: bbox do elipsoide expandido em 1 célula (surface_distance=1).
        let i_lo = (fcx - rx - 1.0).floor().max(1.0) as isize;
        let i_hi = (fcx + rx + 1.0).ceil().min((g.nx - 1) as f32) as isize;
        let j_lo = (fcy - ry - 1.0).floor().max(1.0) as isize;
        let j_hi = (fcy + ry + 1.0).ceil().min((g.ny - 1) as f32) as isize;
        let k_lo = (fcz - rz - 1.0).floor().max(1.0) as isize;
        let k_hi = (fcz + rz + 1.0).ceil().min((g.nz - 1) as f32) as isize;
        if i_lo > i_hi || j_lo > j_hi || k_lo > k_hi {
            return mask;
        }
        for i in i_lo..=i_hi {
            for j in j_lo..=j_hi {
                for k in k_lo..=k_hi {
                    let p = [
                        i as f32 + 0.5 - fcx,
                        j as f32 + 0.5 - fcy,
                        k as f32 + 0.5 - fcz,
                    ];
                    let d2 = steam_emitter_dist2(p, &tris);
                    if d2 >= 1.0 {
                        continue;
                    }
                    let strength = (1.0 - d2.sqrt()).max(0.0).sqrt();
                    if strength <= 0.0 {
                        continue;
                    }
                    let tx = ((i as f32 - fcx) / g.nx as f32) / e.texture_size;
                    let ty = ((j as f32 - fcy) / g.ny as f32) / e.texture_size;
                    let tz_base = ((k as f32 - fcz) / g.nz as f32) / e.texture_size;
                    let mut tin = f32::NEG_INFINITY;
                    for &off in &sub_offsets {
                        let tz = tz_base - off / e.texture_size;
                        let t =
                            blender_clouds_tin(e.boil_scale, tx, ty, tz, e.texture_contrast, 1.0);
                        if t > tin {
                            tin = t;
                        }
                    }
                    let emission = strength * tin;
                    if emission <= 0.0 || !emission.is_finite() {
                        continue;
                    }
                    let idx = g.ci(i as usize, j as usize, k as usize);
                    let dens_flow = emission * e.density * density_key;
                    if dens_flow > self.density[idx] {
                        self.density[idx] = dens_flow;
                    }
                    if e.temperature > self.temperature[idx] {
                        self.temperature[idx] = e.temperature;
                    }
                    mask[idx] = 1;
                }
            }
        }
        mask
    }

    /// `setInitialVelocity` do Mantaflow (`KnAddForceIfLower`): a velocidade inicial
    /// centrada nas células de emissão é interpolada para as faces MAC (média de 0,5 entre
    /// células vizinhas) e adicionada com o limitador `vel -> min(vel+f, max(vel,f))` (ou o
    /// análogo para `f < 0`).
    fn apply_steam_initial_velocity(&mut self, mask: &[u8]) {
        let g = self.grid;
        let e = self.config.emitter;
        if !e.enabled {
            return;
        }
        let apply = |v: f32, f: f32| -> f32 {
            if f > 0.0 {
                (v + f).min(v.max(f))
            } else if f < 0.0 {
                (v + f).max(v.min(f))
            } else {
                v
            }
        };
        for i in 0..=g.nx {
            for j in 0..g.ny {
                for k in 0..g.nz {
                    let mut m = 0.0f32;
                    if i > 0 {
                        m += mask[g.ci(i - 1, j, k)] as f32;
                    }
                    if i < g.nx {
                        m += mask[g.ci(i, j, k)] as f32;
                    }
                    let f = 0.5 * m * e.velocity[0];
                    let idx = g.ui(i, j, k);
                    self.u[idx] = apply(self.u[idx], f);
                }
            }
        }
        for i in 0..g.nx {
            for j in 0..=g.ny {
                for k in 0..g.nz {
                    let mut m = 0.0f32;
                    if j > 0 {
                        m += mask[g.ci(i, j - 1, k)] as f32;
                    }
                    if j < g.ny {
                        m += mask[g.ci(i, j, k)] as f32;
                    }
                    let f = 0.5 * m * e.velocity[1];
                    let idx = g.vi(i, j, k);
                    self.v[idx] = apply(self.v[idx], f);
                }
            }
        }
        for i in 0..g.nx {
            for j in 0..g.ny {
                for k in 0..=g.nz {
                    let mut m = 0.0f32;
                    if k > 0 {
                        m += mask[g.ci(i, j, k - 1)] as f32;
                    }
                    if k < g.nz {
                        m += mask[g.ci(i, j, k)] as f32;
                    }
                    let f = 0.5 * m * e.velocity[2];
                    let idx = g.wi(i, j, k);
                    self.w[idx] = apply(self.w[idx], f);
                }
            }
        }
    }

    /// M2: injeção no elipsoide achatado com ruído *boiling* animado e flicker determinístico.
    fn emit(&mut self, dt: f32, time_start: f32) {
        let cfg = self.config.clone();
        let e = &cfg.emitter;
        if !e.enabled || e.radius <= 0.0 || (e.stiffness <= 0.0 && e.velocity_stiffness <= 0.0) {
            return;
        }
        let g = self.grid;
        let max_x = g.ox + g.nx as f32 * g.dx;
        let max_y = g.oy + g.ny as f32 * g.dy;
        let max_z = g.oz + g.nz as f32 * g.dz;
        let c = e.center;
        let rx = e.radius;
        let ry = e.radius;
        let rz = e.radius * e.flatten;
        if c[0] + rx < g.ox
            || c[0] - rx > max_x
            || c[1] + ry < g.oy
            || c[1] - ry > max_y
            || c[2] + rz < g.oz
            || c[2] - rz > max_z
        {
            return;
        }
        let density_key = flicker_factor(e, cfg.seed, self.frame);
        let dens_rate = 1.0 - (-e.stiffness * dt).exp();
        let vel_rate = 1.0 - (-e.velocity_stiffness * dt).exp();
        let fuel_target = if cfg.fire.enabled {
            if e.fuel > 0.0 {
                e.fuel
            } else {
                cfg.fire.fuel_emission
            }
        } else {
            0.0
        };
        let seed = cfg.seed;
        let freq = cfg.noise_pos_scale / (cfg.noise_scale * e.boil_scale);
        let tb = time_start * e.boil_rate;
        let off = [
            seed_offset(seed, 101) + tb,
            seed_offset(seed, 102) + tb * 0.53,
            seed_offset(seed, 103) + tb * 0.31,
        ];
        let idx_lo = |v: f32, o: f32, d: f32, n: usize| -> usize {
            let raw = ((v - o) / d - 0.5).floor();
            raw.clamp(0.0, (n - 1) as f32) as usize
        };
        let idx_hi = |v: f32, o: f32, d: f32, n: usize| -> usize {
            let raw = ((v - o) / d - 0.5).ceil();
            raw.clamp(0.0, (n - 1) as f32) as usize
        };
        let i0 = idx_lo(c[0] - rx, g.ox, g.dx, g.nx);
        let i1 = idx_hi(c[0] + rx, g.ox, g.dx, g.nx);
        let j0 = idx_lo(c[1] - ry, g.oy, g.dy, g.ny);
        let j1 = idx_hi(c[1] + ry, g.oy, g.dy, g.ny);
        let k0 = idx_lo(c[2] - rz, g.oz, g.dz, g.nz);
        let k1 = idx_hi(c[2] + rz, g.oz, g.dz, g.nz);

        let mut gate = vec![0.0f32; g.cells()];
        for i in i0..=i1 {
            for j in j0..=j1 {
                for k in k0..=k1 {
                    let p = g.cell_center(i, j, k);
                    let ex = (p[0] - c[0]) / rx;
                    let ey = (p[1] - c[1]) / ry;
                    let ez = (p[2] - c[2]) / rz;
                    if ex * ex + ey * ey + ez * ez > 1.0 {
                        continue;
                    }
                    let qx = p[0] * freq + off[0];
                    let qy = p[1] * freq + off[1];
                    let qz = p[2] * freq + off[2];
                    let n = noise3(qx, qy, qz);
                    let nc = ((n - 0.5) * e.texture_contrast + 0.5).clamp(0.0, 1.0);
                    let gt = (1.0 - cfg.noise_strength + cfg.noise_strength * nc).clamp(0.0, 1.0);
                    if gt <= 0.0 {
                        continue;
                    }
                    let idx = g.ci(i, j, k);
                    gate[idx] = gt;
                    if dens_rate > 0.0 {
                        let target_d = e.density * density_key * gt;
                        if target_d > self.density[idx] {
                            self.density[idx] += (target_d - self.density[idx]) * dens_rate;
                        }
                        let target_t = e.temperature * gt;
                        if target_t > self.temperature[idx] {
                            self.temperature[idx] += (target_t - self.temperature[idx]) * dens_rate;
                        }
                        if fuel_target > 0.0 {
                            let target_f = fuel_target * gt;
                            if target_f > self.fuel[idx] {
                                self.fuel[idx] += (target_f - self.fuel[idx]) * dens_rate;
                            }
                        }
                    }
                }
            }
        }
        if vel_rate <= 0.0 {
            return;
        }

        // Faces u dentro da caixa delimitadora do emissor.
        for i in i0..=(i1 + 1).min(g.nx) {
            for j in j0..=j1 {
                for k in k0..=k1 {
                    let mut sum = 0.0;
                    let mut cnt = 0.0;
                    if i > 0 {
                        sum += gate[g.ci(i - 1, j, k)];
                        cnt += 1.0;
                    }
                    if i < g.nx {
                        sum += gate[g.ci(i, j, k)];
                        cnt += 1.0;
                    }
                    let gt = if cnt > 0.0 { sum / cnt } else { 0.0 };
                    if gt > 0.0 {
                        let idx = g.ui(i, j, k);
                        self.u[idx] += (e.velocity[0] - self.u[idx]) * vel_rate * gt;
                    }
                }
            }
        }
        // Faces v.
        for j in j0..=(j1 + 1).min(g.ny) {
            for i in i0..=i1 {
                for k in k0..=k1 {
                    let mut sum = 0.0;
                    let mut cnt = 0.0;
                    if j > 0 {
                        sum += gate[g.ci(i, j - 1, k)];
                        cnt += 1.0;
                    }
                    if j < g.ny {
                        sum += gate[g.ci(i, j, k)];
                        cnt += 1.0;
                    }
                    let gt = if cnt > 0.0 { sum / cnt } else { 0.0 };
                    if gt > 0.0 {
                        let idx = g.vi(i, j, k);
                        self.v[idx] += (e.velocity[1] - self.v[idx]) * vel_rate * gt;
                    }
                }
            }
        }
        // Faces w.
        for k in k0..=(k1 + 1).min(g.nz) {
            for i in i0..=i1 {
                for j in j0..=j1 {
                    let mut sum = 0.0;
                    let mut cnt = 0.0;
                    if k > 0 {
                        sum += gate[g.ci(i, j, k - 1)];
                        cnt += 1.0;
                    }
                    if k < g.nz {
                        sum += gate[g.ci(i, j, k)];
                        cnt += 1.0;
                    }
                    let gt = if cnt > 0.0 { sum / cnt } else { 0.0 };
                    if gt > 0.0 {
                        let idx = g.wi(i, j, k);
                        self.w[idx] += (e.velocity[2] - self.w[idx]) * vel_rate * gt;
                    }
                }
            }
        }
    }

    /// M2: força do campo WIND (modo Python) ou arrasto exponencial em direção ao vento com
    /// rajadas chaveadas por frame (modo clássico).
    ///
    /// No modo Python (`steam_sim.py`/Mantaflow), o Blender calcula a força do campo WIND
    /// como `força = strength·direção·falloff − flow·v` (`strength = P.wind·gust` da fcurve
    /// Bézier; `config.wind` guarda `P.wind·3·direção`), multiplica por 0,2 e o Mantaflow soma
    /// isso à velocidade MAC em unidades de grade; convertendo para m/s do solver por
    /// `2,5·max(size)/res_max`, a força por subpasso é
    /// `0,2·(strength·dir)·inv_scale − 0,2·wind_flow·v` (o termo `flow` é arrasto). Só
    /// células com densidade > 0 recebem força (o `update_effectors` do Blender ignora
    /// células vazias) e a força é interpolada para as faces como média de 0,5. O modo
    /// clássico mantém o arrasto exponencial anterior bit a bit.
    fn apply_wind(&mut self, dt: f32) {
        let coupling = self.config.wind_coupling;
        if coupling <= 0.0 {
            return;
        }
        let steam_mode = self.config.keyframe_rng == KeyframeRng::PythonMt19937;
        if !steam_mode {
            let blend = 1.0 - (-coupling * dt).exp();
            if blend <= 0.0 {
                return;
            }
        }
        let gust = if steam_mode {
            let frame = self.frame.wrapping_add(1);
            match self.steam_keys.as_ref() {
                Some(t) => t.wind_factor_at(frame),
                None => SteamKeyframeTable::from_params(
                    self.config.seed,
                    self.config.emitter.flicker,
                    self.config.steam_frames,
                )
                .wind_factor_at(frame),
            }
        } else {
            wind_gust(&self.config, self.frame)
        };
        if steam_mode {
            // Força do campo WIND do Blender/Mantaflow: o Blender calcula
            // `força = strength·dir·falloff − flow·v` (direção `(sin84°,0,cos84°)`),
            // multiplica por 0.2, limita a ±1 e o Mantaflow soma isso à velocidade MAC
            // (células/grid-time); a conversão para m/s do solver é `max_size/res · 2.5`.
            // Só células com densidade > 0 recebem força (update_effectors ignora células
            // vazias), e a força é interpolada para as faces como média de 0.5.
            let g = self.grid;
            let domain_size = self.config.size[0]
                .max(self.config.size[1])
                .max(self.config.size[2]);
            let res_max = g.nx.max(g.ny).max(g.nz) as f32;
            let inv_scale = 2.5 * domain_size / res_max.max(1.0);
            let sx = self.config.wind[0] / 3.0 * gust;
            let sy = self.config.wind[1] / 3.0 * gust;
            let sz = self.config.wind[2] / 3.0 * gust;
            let drag = 0.2 * self.config.wind_flow;
            let n = g.cells();
            let mut fx = vec![0.0f32; n];
            let mut fy = vec![0.0f32; n];
            let mut fz = vec![0.0f32; n];
            for i in 0..g.nx {
                for j in 0..g.ny {
                    for k in 0..g.nz {
                        let c = g.ci(i, j, k);
                        if self.density[c] <= 1e-6 {
                            continue;
                        }
                        let v = g.cell_vel(&self.u, &self.v, &self.w, i, j, k);
                        fx[c] = 0.2 * inv_scale * sx - drag * v[0];
                        fy[c] = 0.2 * inv_scale * sy - drag * v[1];
                        fz[c] = 0.2 * inv_scale * sz - drag * v[2];
                    }
                }
            }
            self.add_steam_cell_force(&fx, &fy, &fz);
            return;
        }
        let blend = 1.0 - (-coupling * dt).exp();
        let tx = self.config.wind[0] * gust;
        let ty = self.config.wind[1] * gust;
        let tz = self.config.wind[2] * gust;
        self.u
            .par_iter_mut()
            .for_each(|val| *val += (tx - *val) * blend);
        self.v
            .par_iter_mut()
            .for_each(|val| *val += (ty - *val) * blend);
        self.w
            .par_iter_mut()
            .for_each(|val| *val += (tz - *val) * blend);
    }

    /// M2: turbulência como `curl` discreto de três potenciais de ruído 3D animados.
    ///
    /// No modo Python (Mantaflow), o campo TURBULENCE é normalizado para RMS 1 e aplicado como
    /// força do Blender (`0.2·strength·noise − 0.2·turbulence_flow·v` por subpasso, com
    /// `noise` normalizado a RMS 1 e conversão de grid-time para m/s por
    /// `2,5·max(size)/res_max`), só em células com densidade > 0, com a mesma interpolação de
    /// faces do vento. O modo clássico preserva a fórmula anterior bit a bit.
    fn apply_turbulence(&mut self, dt: f32, time_start: f32) {
        let cfg = &self.config;
        let steam_mode = cfg.keyframe_rng == KeyframeRng::PythonMt19937;
        let amp = cfg.turbulence * cfg.noise_strength;
        if amp <= 0.0 {
            return;
        }
        let g = self.grid;
        let eddy = cfg.turbulence_scale * cfg.noise_scale / cfg.noise_pos_scale;
        let freq = 1.0 / eddy;
        let seed = cfg.seed;
        let toff = time_start * cfg.noise_time_anim;
        let tb = [toff, toff * 0.83, toff * 0.61];
        let s = |salt: u32| seed_offset(seed, salt);

        let n = g.cells();
        let slab = g.ny * g.nz;
        let mut px = vec![0.0f32; n];
        let mut py = vec![0.0f32; n];
        let mut pz = vec![0.0f32; n];
        px.par_chunks_exact_mut(slab)
            .zip(py.par_chunks_exact_mut(slab))
            .zip(pz.par_chunks_exact_mut(slab))
            .enumerate()
            .for_each(|(i, ((pxs, pys), pzs))| {
                for j in 0..g.ny {
                    for k in 0..g.nz {
                        let c = g.cell_center(i, j, k);
                        let qx = c[0] * freq;
                        let qy = c[1] * freq;
                        let qz = c[2] * freq;
                        let idx = j * g.nz + k;
                        pxs[idx] = noise3(qx + s(101) + tb[0], qy + s(111), qz + s(121));
                        pys[idx] = noise3(qx + s(102), qy + s(112) + tb[1], qz + s(122));
                        pzs[idx] = noise3(qx + s(103), qy + s(113), qz + s(123) + tb[2]);
                    }
                }
            });

        let scale = amp * eddy;
        let mut fx = vec![0.0f32; n];
        let mut fy = vec![0.0f32; n];
        let mut fz = vec![0.0f32; n];
        for i in 0..g.nx {
            for j in 0..g.ny {
                for k in 0..g.nz {
                    let c = g.ci(i, j, k);
                    fx[c] = scale * (cell_dy(&g, &pz, i, j, k) - cell_dz(&g, &py, i, j, k));
                    fy[c] = scale * (cell_dz(&g, &px, i, j, k) - cell_dx(&g, &pz, i, j, k));
                    fz[c] = scale * (cell_dx(&g, &py, i, j, k) - cell_dy(&g, &px, i, j, k));
                }
            }
        }
        if steam_mode {
            // Normaliza o campo de curl-noise para RMS 1 e aplica o campo TURBULENCE do
            // Blender/Mantaflow: `0.2·strength·noise − 0.2·flow·v` por subpasso (força de
            // ruído + arrasto), escalado de grid-time para m/s por `max_size/res·2.5`, só em
            // células com densidade > 0 (o `update_effectors` do Blender ignora células vazias).
            let mut sum_sq = 0.0f64;
            for c in 0..n {
                sum_sq += (fx[c] * fx[c] + fy[c] * fy[c] + fz[c] * fz[c]) as f64;
            }
            let rms = (sum_sq / n as f64).sqrt() as f32;
            if rms <= 1e-12 {
                return;
            }
            let inv_rms = 1.0 / rms;
            let g = self.grid;
            let domain_size = self.config.size[0]
                .max(self.config.size[1])
                .max(self.config.size[2]);
            let res_max = g.nx.max(g.ny).max(g.nz) as f32;
            let inv_scale = 2.5 * domain_size / res_max.max(1.0);
            let turb = self.config.turbulence;
            let drag = 0.2 * self.config.turbulence_flow;
            let force_amp = 0.2 * inv_scale * turb * inv_rms;
            for i in 0..g.nx {
                for j in 0..g.ny {
                    for k in 0..g.nz {
                        let c = g.ci(i, j, k);
                        if self.density[c] <= 1e-6 {
                            fx[c] = 0.0;
                            fy[c] = 0.0;
                            fz[c] = 0.0;
                            continue;
                        }
                        let v = g.cell_vel(&self.u, &self.v, &self.w, i, j, k);
                        fx[c] = force_amp * fx[c] - drag * v[0];
                        fy[c] = force_amp * fy[c] - drag * v[1];
                        fz[c] = force_amp * fz[c] - drag * v[2];
                    }
                }
            }
            self.add_steam_cell_force(&fx, &fy, &fz);
            return;
        }
        add_cell_accel_to_faces(&g, &fx, &fy, &fz, &mut self.u, &mut self.v, &mut self.w, dt);
    }

    /// M1: empuxo vertical. No modo clássico `alpha·densidade + beta·(temperatura − ambiente)`
    /// em m/s². No modo Python (`steam_sim.py`/Mantaflow) usa a escala do script real:
    /// `9.81·(alpha·densidade + beta·temperatura)/domínio` (o script divide alpha/beta pelo
    /// lado maior do domínio e multiplica pela gravidade; ver `fluid_script.h`/`smoke_script.h`).
    fn apply_buoyancy(&mut self, dt: f32) {
        let cfg = &self.config;
        let (alpha, beta, amb) = (cfg.alpha, cfg.beta, cfg.temperature_ambient);
        if alpha == 0.0 && beta == 0.0 {
            return;
        }
        let steam_mode = cfg.keyframe_rng == KeyframeRng::PythonMt19937;
        let domain_size = cfg.size[0].max(cfg.size[1]).max(cfg.size[2]).max(1e-6);
        let g = self.grid;
        for i in 0..g.nx {
            for j in 0..g.ny {
                for k in 0..=g.nz {
                    let (d_face, t_face) = if k == 0 {
                        let c = g.ci(i, j, 0);
                        (self.density[c], self.temperature[c])
                    } else if k == g.nz {
                        let c = g.ci(i, j, g.nz - 1);
                        (self.density[c], self.temperature[c])
                    } else {
                        let c0 = g.ci(i, j, k - 1);
                        let c1 = g.ci(i, j, k);
                        (
                            0.5 * (self.density[c0] + self.density[c1]),
                            0.5 * (self.temperature[c0] + self.temperature[c1]),
                        )
                    };
                    let acc = if steam_mode {
                        9.81 * (alpha * d_face + beta * t_face) / domain_size
                    } else {
                        alpha * d_face + beta * (t_face - amb)
                    };
                    let idx = g.wi(i, j, k);
                    self.w[idx] += dt * acc;
                }
            }
        }
    }

    /// M1: confinamento de vorticidade `f = vorticity · h · (N × ω)`.
    fn apply_vorticity_confinement(&mut self, dt: f32) {
        let eps = self.config.vorticity;
        if eps <= 0.0 {
            return;
        }
        let g = self.grid;
        let (fx, fy, fz) = vorticity_forces(&g, &self.u, &self.v, &self.w, eps);
        add_cell_accel_to_faces(&g, &fx, &fy, &fz, &mut self.u, &mut self.v, &mut self.w, dt);
    }

    /// M7: queima combustível acima da temperatura de ignição, liberando calor e fuligem.
    ///
    /// Aproximação por célula (sem frente de chama resolvida): para `T > ignition_temperature`
    /// e `fuel > 0`, consome a fração exponencial `1 − exp(−burn_rate·dt)` do combustível,
    /// soma `queimado·heat_release` à temperatura (limitada a `max_temperature` se > 0),
    /// adiciona `queimado·soot` à densidade, subtrai `queimado·density_consumption` (piso 0)
    /// e grava `queimado/dt` em `burn`. Um resíduo `<= 1e-7` é consumido por inteiro para a
    /// chama apagar de forma limpa em `f32`. O calor acumulado
    /// `Σ queimado·heat_release·θ` é somado em `heat_released` em ordem fixa de células
    /// (determinístico) e saturado em `f32::MAX` para as estatísticas permanecerem finitas.
    fn apply_combustion(&mut self, dt: f32) {
        let fcfg = self.config.fire;
        if !fcfg.enabled {
            return;
        }
        let g = self.grid;
        let theta = (g.dx * g.dy * g.dz) as f64;
        let cells = g.cells();
        let burn_frac = (1.0 - (-fcfg.burn_rate * dt).exp()).clamp(0.0, 1.0);
        let mut heat_acc = 0.0f64;
        for c in 0..cells {
            self.burn[c] = 0.0;
            let fuel = if self.fuel[c].is_finite() {
                self.fuel[c].max(0.0)
            } else {
                0.0
            };
            let temp = if self.temperature[c].is_finite() {
                self.temperature[c].max(0.0)
            } else {
                0.0
            };
            if fuel <= 0.0 || temp <= fcfg.ignition_temperature || fcfg.burn_rate <= 0.0 {
                continue;
            }
            let mut burned = fuel * burn_frac;
            if !burned.is_finite() || burned <= 0.0 {
                continue;
            }
            // Resíduo desprezível (<= 1e-7) é consumido por inteiro para a chama apagar de
            // forma limpa no `f32` (sem combustível fantasma que nunca termina).
            let remaining = fuel - burned;
            let remaining = if remaining <= 1e-7 {
                burned = fuel;
                0.0f32
            } else {
                remaining
            };
            self.fuel[c] = remaining.max(0.0);
            let raw_heat = burned * fcfg.heat_release;
            let heat = if raw_heat.is_finite() {
                raw_heat.max(0.0)
            } else if fcfg.max_temperature > 0.0 {
                fcfg.max_temperature
            } else {
                0.0
            };
            let mut t_new = temp + heat;
            if !t_new.is_finite() {
                t_new = if fcfg.max_temperature > 0.0 {
                    fcfg.max_temperature
                } else {
                    f32::MAX / 4.0
                };
            }
            if fcfg.max_temperature > 0.0 && t_new > fcfg.max_temperature {
                t_new = fcfg.max_temperature;
            }
            self.temperature[c] = t_new.max(0.0);
            let d = if self.density[c].is_finite() {
                self.density[c].max(0.0)
            } else {
                0.0
            };
            let d_new = d + burned * fcfg.soot - burned * fcfg.density_consumption;
            self.density[c] = if d_new.is_finite() {
                d_new.max(0.0)
            } else if d_new > 0.0 {
                f32::MAX
            } else {
                0.0
            };
            self.burn[c] = if dt > 0.0 && dt.is_finite() {
                (burned / dt).max(0.0)
            } else {
                0.0
            };
            let add = heat as f64 * theta;
            if add.is_finite() {
                heat_acc += add;
            }
            let f32_sat = f32::MAX as f64;
            if !heat_acc.is_finite() || heat_acc > f32_sat {
                heat_acc = f32_sat;
            }
        }
        let f32_sat = f32::MAX as f64;
        self.heat_released += heat_acc;
        if !self.heat_released.is_finite() || self.heat_released > f32_sat {
            self.heat_released = f32_sat;
        }
        if self.heat_released < 0.0 {
            self.heat_released = 0.0;
        }
    }

    /// M1/M7: dissolve da densidade, resfriamento (com `cooling_extra` do fogo), dissipação do
    /// combustível e amortecimento da velocidade.
    ///
    /// No modo Python (`steam_sim.py`/Mantaflow) o dissolve logarítmico usa o fator do
    /// `dissolveSmoke` do script, `1 − dissolveScale/speed` com
    /// `dissolveScale = dt·fps` (1 por frame de 1/24 s) e escala densidade **e temperatura**
    /// (o grid `heat` do Mantaflow); o modo clássico mantém `exp(−dt/tau)` só na densidade.
    fn apply_dissipation(&mut self, dt: f32) {
        let cfg = &self.config;
        let steam_mode = cfg.keyframe_rng == KeyframeRng::PythonMt19937;
        if cfg.dissolve_smoke {
            let tau = (cfg.dissolve_speed / cfg.fps).max(1e-6);
            let factor = if cfg.dissolve_log {
                if steam_mode {
                    // dissolveSmoke(logFalloff=true) do Mantaflow: multiplica por
                    // `1 - dissolveScale/speed` (dissolveScale = dt·fps = timestep/frameLength).
                    (1.0 - (dt * cfg.fps) / cfg.dissolve_speed.max(1e-6)).max(0.0)
                } else {
                    (-dt / tau).exp()
                }
            } else {
                (1.0 - dt / tau).max(0.0)
            };
            if factor < 1.0 {
                self.density.par_iter_mut().for_each(|d| *d *= factor);
                if steam_mode {
                    // dissolveSmoke também escala o grid heat (temperatura) por `fac`.
                    self.temperature.par_iter_mut().for_each(|t| *t *= factor);
                }
            }
        }
        if cfg.fire.enabled && cfg.fire.fuel_dissipation > 0.0 {
            let factor = (-cfg.fire.fuel_dissipation * dt).exp();
            if factor < 1.0 {
                self.fuel.par_iter_mut().for_each(|f| *f *= factor);
            }
        }
        let cooling = if cfg.fire.enabled {
            cfg.cooling + cfg.fire.cooling_extra
        } else {
            cfg.cooling
        };
        if cooling > 0.0 {
            let factor = (-cooling * dt).exp();
            self.temperature.par_iter_mut().for_each(|t| *t *= factor);
        }
        if cfg.velocity_damping > 0.0 {
            let factor = (-cfg.velocity_damping * dt).exp();
            self.u.par_iter_mut().for_each(|v| *v *= factor);
            self.v.par_iter_mut().for_each(|v| *v *= factor);
            self.w.par_iter_mut().for_each(|v| *v *= factor);
        }
    }

    /// Garante invariantes: sem NaN/Inf e sem densidade/temperatura/combustível negativos.
    fn sanitize(&mut self) {
        for arr in [&mut self.u, &mut self.v, &mut self.w, &mut self.pressure] {
            for val in arr.iter_mut() {
                if !val.is_finite() {
                    *val = 0.0;
                }
            }
        }
        for arr in [&mut self.density, &mut self.temperature] {
            for val in arr.iter_mut() {
                if !val.is_finite() || *val < 0.0 {
                    *val = 0.0;
                }
            }
        }
        for arr in [&mut self.fuel, &mut self.burn] {
            for val in arr.iter_mut() {
                if !val.is_finite() || *val < 0.0 {
                    *val = 0.0;
                }
            }
        }
        if !self.heat_released.is_finite() || self.heat_released < 0.0 {
            self.heat_released = 0.0;
        }
    }
}

// ================================================================== operadores de grade

/// Impõe velocidade normal nula nas faces fechadas.
fn enforce_velocity_bc(g: &Grid, u: &mut [f32], v: &mut [f32], w: &mut [f32]) {
    let b = g.bounds;
    if b.x_min == Boundary::Closed {
        for j in 0..g.ny {
            for k in 0..g.nz {
                u[g.ui(0, j, k)] = 0.0;
            }
        }
    }
    if b.x_max == Boundary::Closed {
        for j in 0..g.ny {
            for k in 0..g.nz {
                u[g.ui(g.nx, j, k)] = 0.0;
            }
        }
    }
    if b.y_min == Boundary::Closed {
        for i in 0..g.nx {
            for k in 0..g.nz {
                v[g.vi(i, 0, k)] = 0.0;
            }
        }
    }
    if b.y_max == Boundary::Closed {
        for i in 0..g.nx {
            for k in 0..g.nz {
                v[g.vi(i, g.ny, k)] = 0.0;
            }
        }
    }
    if b.z_min == Boundary::Closed {
        for i in 0..g.nx {
            for j in 0..g.ny {
                w[g.wi(i, j, 0)] = 0.0;
            }
        }
    }
    if b.z_max == Boundary::Closed {
        for i in 0..g.nx {
            for j in 0..g.ny {
                w[g.wi(i, j, g.nz)] = 0.0;
            }
        }
    }
}

/// Backtrace RK2 de um ponto `p` por `dt` no campo de velocidade.
#[inline]
fn trace_back(g: &Grid, u: &[f32], v: &[f32], w: &[f32], p: [f32; 3], dt: f32) -> [f32; 3] {
    let v0 = g.sample_vel(u, v, w, p[0], p[1], p[2]);
    let mid = [
        p[0] - 0.5 * dt * v0[0],
        p[1] - 0.5 * dt * v0[1],
        p[2] - 0.5 * dt * v0[2],
    ];
    let v1 = g.sample_vel(u, v, w, mid[0], mid[1], mid[2]);
    [p[0] - dt * v1[0], p[1] - dt * v1[1], p[2] - dt * v1[2]]
}

/// Advecção semi-Lagrangiana RK2 das três componentes de velocidade nas faces.
fn advect_velocity_fields(
    g: &Grid,
    u: &[f32],
    v: &[f32],
    w: &[f32],
    dt: f32,
) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    // u: fatias de ny·nz, nx+1 fatias.
    let slab_u = g.ny * g.nz;
    let mut un = vec![0.0f32; u.len()];
    un.par_chunks_exact_mut(slab_u)
        .enumerate()
        .for_each(|(i, out)| {
            let x = g.ox + i as f32 * g.dx;
            for j in 0..g.ny {
                let y = g.oy + (j as f32 + 0.5) * g.dy;
                for k in 0..g.nz {
                    let z = g.oz + (k as f32 + 0.5) * g.dz;
                    let pb = trace_back(g, u, v, w, [x, y, z], dt);
                    out[j * g.nz + k] = g.sample_u(u, pb[0], pb[1], pb[2]);
                }
            }
        });

    // v: fatias de (ny+1)·nz, nx fatias.
    let slab_v = (g.ny + 1) * g.nz;
    let mut vn = vec![0.0f32; v.len()];
    vn.par_chunks_exact_mut(slab_v)
        .enumerate()
        .for_each(|(i, out)| {
            let x = g.ox + (i as f32 + 0.5) * g.dx;
            for j in 0..=g.ny {
                let y = g.oy + j as f32 * g.dy;
                for k in 0..g.nz {
                    let z = g.oz + (k as f32 + 0.5) * g.dz;
                    let pb = trace_back(g, u, v, w, [x, y, z], dt);
                    out[j * g.nz + k] = g.sample_v(v, pb[0], pb[1], pb[2]);
                }
            }
        });

    // w: fatias de ny·(nz+1), nx fatias.
    let slab_w = g.ny * (g.nz + 1);
    let mut wn = vec![0.0f32; w.len()];
    wn.par_chunks_exact_mut(slab_w)
        .enumerate()
        .for_each(|(i, out)| {
            let x = g.ox + (i as f32 + 0.5) * g.dx;
            for j in 0..g.ny {
                let y = g.oy + (j as f32 + 0.5) * g.dy;
                for k in 0..=g.nz {
                    let z = g.oz + k as f32 * g.dz;
                    let pb = trace_back(g, u, v, w, [x, y, z], dt);
                    out[j * (g.nz + 1) + k] = g.sample_w(w, pb[0], pb[1], pb[2]);
                }
            }
        });

    (un, vn, wn)
}

/// Advecção dos escalares (densidade e temperatura) — semi-Lagrangiano ou MacCormack limitado.
fn advect_scalars(
    g: &Grid,
    scheme: Advection,
    u: &[f32],
    v: &[f32],
    w: &[f32],
    old_d: &[f32],
    old_t: &[f32],
    dt: f32,
) -> (Vec<f32>, Vec<f32>) {
    let n = g.cells();
    let slab = g.ny * g.nz;
    let mut sl_d = vec![0.0f32; n];
    let mut sl_t = vec![0.0f32; n];
    sl_d.par_chunks_exact_mut(slab)
        .zip(sl_t.par_chunks_exact_mut(slab))
        .enumerate()
        .for_each(|(i, (sd, st))| {
            for j in 0..g.ny {
                for k in 0..g.nz {
                    let p = g.cell_center(i, j, k);
                    let pb = trace_back(g, u, v, w, p, dt);
                    let idx = j * g.nz + k;
                    sd[idx] = g.sample_cell_adv(old_d, pb[0], pb[1], pb[2]);
                    st[idx] = g.sample_cell_adv(old_t, pb[0], pb[1], pb[2]);
                }
            }
        });
    if scheme == Advection::SemiLagrangian {
        return (sl_d, sl_t);
    }

    let mut out_d = vec![0.0f32; n];
    let mut out_t = vec![0.0f32; n];
    out_d
        .par_chunks_exact_mut(slab)
        .zip(out_t.par_chunks_exact_mut(slab))
        .enumerate()
        .for_each(|(i, (od, ot))| {
            for j in 0..g.ny {
                for k in 0..g.nz {
                    let c = g.ci(i, j, k);
                    let local = j * g.nz + k;
                    let p = g.cell_center(i, j, k);
                    let pb = trace_back(g, u, v, w, p, dt);
                    let coords = g.cell_coords_open(pb[0], pb[1], pb[2]);
                    let mut nd = sl_d[c];
                    let mut nt = sl_t[c];
                    if let Some([gx, gy, gz]) = coords {
                        let vp = g.sample_vel(u, v, w, p[0], p[1], p[2]);
                        let pf = [p[0] + dt * vp[0], p[1] + dt * vp[1], p[2] + dt * vp[2]];
                        let fwd_d = g.sample_cell_adv(&sl_d, pf[0], pf[1], pf[2]);
                        let fwd_t = g.sample_cell_adv(&sl_t, pf[0], pf[1], pf[2]);
                        let i0 = (gx.floor() as usize).min(g.nx - 1);
                        let j0 = (gy.floor() as usize).min(g.ny - 1);
                        let k0 = (gz.floor() as usize).min(g.nz - 1);
                        let i1 = (i0 + 1).min(g.nx - 1);
                        let j1 = (j0 + 1).min(g.ny - 1);
                        let k1 = (k0 + 1).min(g.nz - 1);
                        let mut lo_d = f32::INFINITY;
                        let mut hi_d = f32::NEG_INFINITY;
                        let mut lo_t = f32::INFINITY;
                        let mut hi_t = f32::NEG_INFINITY;
                        for ii in [i0, i1] {
                            for jj in [j0, j1] {
                                for kk in [k0, k1] {
                                    let q = g.ci(ii, jj, kk);
                                    lo_d = lo_d.min(old_d[q]);
                                    hi_d = hi_d.max(old_d[q]);
                                    lo_t = lo_t.min(old_t[q]);
                                    hi_t = hi_t.max(old_t[q]);
                                }
                            }
                        }
                        let corr_d = sl_d[c] + 0.5 * (old_d[c] - fwd_d);
                        let corr_t = sl_t[c] + 0.5 * (old_t[c] - fwd_t);
                        if corr_d.is_finite() && lo_d <= hi_d {
                            nd = corr_d.clamp(lo_d, hi_d);
                        }
                        if corr_t.is_finite() && lo_t <= hi_t {
                            nt = corr_t.clamp(lo_t, hi_t);
                        }
                    }
                    od[local] = nd;
                    ot[local] = nt;
                }
            }
        });
    (out_d, out_t)
}

/// Advecção de um escalar único (M7: combustível) com o mesmo esquema/limitador de
/// [`advect_scalars`]. Mantida separada para não alterar o caminho de densidade/temperatura
/// quando o fogo está desligado.
fn advect_scalar_field(
    g: &Grid,
    scheme: Advection,
    u: &[f32],
    v: &[f32],
    w: &[f32],
    old: &[f32],
    dt: f32,
) -> Vec<f32> {
    let n = g.cells();
    let slab = g.ny * g.nz;
    let mut sl = vec![0.0f32; n];
    sl.par_chunks_exact_mut(slab)
        .enumerate()
        .for_each(|(i, slice)| {
            for j in 0..g.ny {
                for k in 0..g.nz {
                    let p = g.cell_center(i, j, k);
                    let pb = trace_back(g, u, v, w, p, dt);
                    slice[j * g.nz + k] = g.sample_cell_adv(old, pb[0], pb[1], pb[2]);
                }
            }
        });
    if scheme == Advection::SemiLagrangian {
        return sl;
    }

    let mut out = vec![0.0f32; n];
    out.par_chunks_exact_mut(slab)
        .enumerate()
        .for_each(|(i, os)| {
            for j in 0..g.ny {
                for k in 0..g.nz {
                    let c = g.ci(i, j, k);
                    let local = j * g.nz + k;
                    let p = g.cell_center(i, j, k);
                    let pb = trace_back(g, u, v, w, p, dt);
                    let coords = g.cell_coords_open(pb[0], pb[1], pb[2]);
                    let mut nv = sl[c];
                    if let Some([gx, gy, gz]) = coords {
                        let vp = g.sample_vel(u, v, w, p[0], p[1], p[2]);
                        let pf = [p[0] + dt * vp[0], p[1] + dt * vp[1], p[2] + dt * vp[2]];
                        let fwd = g.sample_cell_adv(&sl, pf[0], pf[1], pf[2]);
                        let i0 = (gx.floor() as usize).min(g.nx - 1);
                        let j0 = (gy.floor() as usize).min(g.ny - 1);
                        let k0 = (gz.floor() as usize).min(g.nz - 1);
                        let i1 = (i0 + 1).min(g.nx - 1);
                        let j1 = (j0 + 1).min(g.ny - 1);
                        let k1 = (k0 + 1).min(g.nz - 1);
                        let mut lo = f32::INFINITY;
                        let mut hi = f32::NEG_INFINITY;
                        for ii in [i0, i1] {
                            for jj in [j0, j1] {
                                for kk in [k0, k1] {
                                    let val = old[g.ci(ii, jj, kk)];
                                    lo = lo.min(val);
                                    hi = hi.max(val);
                                }
                            }
                        }
                        let corr = sl[c] + 0.5 * (old[c] - fwd);
                        if corr.is_finite() && lo <= hi {
                            nv = corr.clamp(lo, hi);
                        }
                    }
                    os[local] = nv;
                }
            }
        });
    out
}

/// Derivada central (ou unilateral na borda) em X de um campo no centro das células.
#[inline]
fn cell_dx(g: &Grid, f: &[f32], i: usize, j: usize, k: usize) -> f32 {
    if g.nx < 2 {
        return 0.0;
    }
    if i == 0 {
        (f[g.ci(1, j, k)] - f[g.ci(0, j, k)]) / g.dx
    } else if i + 1 == g.nx {
        (f[g.ci(i, j, k)] - f[g.ci(i - 1, j, k)]) / g.dx
    } else {
        (f[g.ci(i + 1, j, k)] - f[g.ci(i - 1, j, k)]) / (2.0 * g.dx)
    }
}

/// Derivada central (ou unilateral na borda) em Y de um campo no centro das células.
#[inline]
fn cell_dy(g: &Grid, f: &[f32], i: usize, j: usize, k: usize) -> f32 {
    if g.ny < 2 {
        return 0.0;
    }
    if j == 0 {
        (f[g.ci(i, 1, k)] - f[g.ci(i, 0, k)]) / g.dy
    } else if j + 1 == g.ny {
        (f[g.ci(i, j, k)] - f[g.ci(i, j - 1, k)]) / g.dy
    } else {
        (f[g.ci(i, j + 1, k)] - f[g.ci(i, j - 1, k)]) / (2.0 * g.dy)
    }
}

/// Derivada central (ou unilateral na borda) em Z de um campo no centro das células.
#[inline]
fn cell_dz(g: &Grid, f: &[f32], i: usize, j: usize, k: usize) -> f32 {
    if g.nz < 2 {
        return 0.0;
    }
    if k == 0 {
        (f[g.ci(i, j, 1)] - f[g.ci(i, j, 0)]) / g.dz
    } else if k + 1 == g.nz {
        (f[g.ci(i, j, k)] - f[g.ci(i, j, k - 1)]) / g.dz
    } else {
        (f[g.ci(i, j, k + 1)] - f[g.ci(i, j, k - 1)]) / (2.0 * g.dz)
    }
}

/// Velocidades no centro das células `(uc, vc, wc)` a partir das faces.
fn cell_velocities(g: &Grid, u: &[f32], v: &[f32], w: &[f32]) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let n = g.cells();
    let slab = g.ny * g.nz;
    let mut uc = vec![0.0f32; n];
    let mut vc = vec![0.0f32; n];
    let mut wc = vec![0.0f32; n];
    uc.par_chunks_exact_mut(slab)
        .zip(vc.par_chunks_exact_mut(slab))
        .zip(wc.par_chunks_exact_mut(slab))
        .enumerate()
        .for_each(|(i, ((ucs, vcs), wcs))| {
            for j in 0..g.ny {
                for k in 0..g.nz {
                    let local = j * g.nz + k;
                    ucs[local] = 0.5 * (u[g.ui(i, j, k)] + u[g.ui(i + 1, j, k)]);
                    vcs[local] = 0.5 * (v[g.vi(i, j, k)] + v[g.vi(i, j + 1, k)]);
                    wcs[local] = 0.5 * (w[g.wi(i, j, k)] + w[g.wi(i, j, k + 1)]);
                }
            }
        });
    (uc, vc, wc)
}

/// `curl` de um campo vetorial definido no centro das células: `ω = ∇ × u`.
fn curl_components(g: &Grid, uc: &[f32], vc: &[f32], wc: &[f32]) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let n = g.cells();
    let mut wx = vec![0.0f32; n];
    let mut wy = vec![0.0f32; n];
    let mut wz = vec![0.0f32; n];
    for i in 0..g.nx {
        for j in 0..g.ny {
            for k in 0..g.nz {
                let c = g.ci(i, j, k);
                wx[c] = cell_dy(g, wc, i, j, k) - cell_dz(g, vc, i, j, k);
                wy[c] = cell_dz(g, uc, i, j, k) - cell_dx(g, wc, i, j, k);
                wz[c] = cell_dx(g, vc, i, j, k) - cell_dy(g, uc, i, j, k);
            }
        }
    }
    (wx, wy, wz)
}

/// Forças de confinamento de vorticidade no centro das células: `eps · h · (N × ω)`.
fn vorticity_forces(
    g: &Grid,
    u: &[f32],
    v: &[f32],
    w: &[f32],
    eps: f32,
) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let (uc, vc, wc) = cell_velocities(g, u, v, w);
    let (wx, wy, wz) = curl_components(g, &uc, &vc, &wc);
    let n = g.cells();
    let mut mag = vec![0.0f32; n];
    for c in 0..n {
        mag[c] = (wx[c] * wx[c] + wy[c] * wy[c] + wz[c] * wz[c]).sqrt();
    }
    let h = (g.dx * g.dy * g.dz).cbrt();
    let mut fx = vec![0.0f32; n];
    let mut fy = vec![0.0f32; n];
    let mut fz = vec![0.0f32; n];
    for i in 0..g.nx {
        for j in 0..g.ny {
            for k in 0..g.nz {
                let c = g.ci(i, j, k);
                let gx = cell_dx(g, &mag, i, j, k);
                let gy = cell_dy(g, &mag, i, j, k);
                let gz = cell_dz(g, &mag, i, j, k);
                let glen = (gx * gx + gy * gy + gz * gz).sqrt();
                if glen > 1e-8 {
                    let nx = gx / glen;
                    let ny = gy / glen;
                    let nz = gz / glen;
                    let (ox, oy, oz) = (wx[c], wy[c], wz[c]);
                    let cx = ny * oz - nz * oy;
                    let cy = nz * ox - nx * oz;
                    let cz = nx * oy - ny * ox;
                    let s = eps * h;
                    fx[c] = s * cx;
                    fy[c] = s * cy;
                    fz[c] = s * cz;
                }
            }
        }
    }
    (fx, fy, fz)
}

/// Reparte acelerações definidas no centro das células para as faces (média dos vizinhos).
fn add_cell_accel_to_faces(
    g: &Grid,
    fx: &[f32],
    fy: &[f32],
    fz: &[f32],
    u: &mut [f32],
    v: &mut [f32],
    w: &mut [f32],
    dt: f32,
) {
    for i in 0..=g.nx {
        for j in 0..g.ny {
            for k in 0..g.nz {
                let ax = if i == 0 {
                    fx[g.ci(0, j, k)]
                } else if i == g.nx {
                    fx[g.ci(g.nx - 1, j, k)]
                } else {
                    0.5 * (fx[g.ci(i - 1, j, k)] + fx[g.ci(i, j, k)])
                };
                u[g.ui(i, j, k)] += dt * ax;
            }
        }
    }
    for j in 0..=g.ny {
        for i in 0..g.nx {
            for k in 0..g.nz {
                let ay = if j == 0 {
                    fy[g.ci(i, 0, k)]
                } else if j == g.ny {
                    fy[g.ci(i, g.ny - 1, k)]
                } else {
                    0.5 * (fy[g.ci(i, j - 1, k)] + fy[g.ci(i, j, k)])
                };
                v[g.vi(i, j, k)] += dt * ay;
            }
        }
    }
    for k in 0..=g.nz {
        for i in 0..g.nx {
            for j in 0..g.ny {
                let az = if k == 0 {
                    fz[g.ci(i, j, 0)]
                } else if k == g.nz {
                    fz[g.ci(i, j, g.nz - 1)]
                } else {
                    0.5 * (fz[g.ci(i, j, k - 1)] + fz[g.ci(i, j, k)])
                };
                w[g.wi(i, j, k)] += dt * az;
            }
        }
    }
}

// ================================================================== projeção de pressão (CG)

/// Produto interno determinístico `Σ a·b` em `f64` (parciais por fatia somadas em ordem fixa).
fn par_dot(a: &[f32], b: &[f32], slab: usize) -> f64 {
    if slab == 0 || a.len() != b.len() {
        return 0.0;
    }
    let chunks = a.len() / slab;
    let parts: Vec<f64> = (0..chunks)
        .into_par_iter()
        .map(|s| {
            let lo = s * slab;
            let hi = lo + slab;
            let mut acc = 0.0f64;
            for idx in lo..hi {
                acc += a[idx] as f64 * b[idx] as f64;
            }
            acc
        })
        .collect();
    parts.into_iter().sum()
}

#[inline]
fn div_at(g: &Grid, u: &[f32], v: &[f32], w: &[f32], i: usize, j: usize, k: usize) -> f32 {
    (u[g.ui(i + 1, j, k)] - u[g.ui(i, j, k)]) / g.dx
        + (v[g.vi(i, j + 1, k)] - v[g.vi(i, j, k)]) / g.dy
        + (w[g.wi(i, j, k + 1)] - w[g.wi(i, j, k)]) / g.dz
}

/// RMS e máximo módulo da divergência (redução determinística por fatias).
fn divergence_rms_max(g: &Grid, u: &[f32], v: &[f32], w: &[f32]) -> (f32, f32) {
    let parts: Vec<(f64, f32)> = (0..g.nx)
        .into_par_iter()
        .map(|i| {
            let mut sumsq = 0.0f64;
            let mut mx = 0.0f32;
            for j in 0..g.ny {
                for k in 0..g.nz {
                    let d = div_at(g, u, v, w, i, j, k);
                    sumsq += d as f64 * d as f64;
                    let a = d.abs();
                    if a > mx {
                        mx = a;
                    }
                }
            }
            (sumsq, mx)
        })
        .collect();
    let mut sumsq = 0.0f64;
    let mut mx = 0.0f32;
    for (s, m) in parts {
        sumsq += s;
        mx = mx.max(m);
    }
    let n = g.cells().max(1) as f64;
    ((sumsq / n).sqrt() as f32, mx)
}

/// Aplica o laplaciano discreto `(A p)_c = Σ_faces c_f·(p_c − p_vizinho)` (Dirichlet `p=0`).
fn apply_a(g: &Grid, cx: f32, cy: f32, cz: f32, p: &[f32], out: &mut [f32]) {
    let slab = g.ny * g.nz;
    let b = g.bounds;
    out.par_chunks_exact_mut(slab)
        .enumerate()
        .for_each(|(i, os)| {
            for j in 0..g.ny {
                for k in 0..g.nz {
                    let pc = p[g.ci(i, j, k)];
                    let mut s = 0.0f32;
                    if i > 0 {
                        s += cx * (pc - p[g.ci(i - 1, j, k)]);
                    } else if b.x_min == Boundary::Open {
                        s += 2.0 * cx * pc;
                    }
                    if i + 1 < g.nx {
                        s += cx * (pc - p[g.ci(i + 1, j, k)]);
                    } else if b.x_max == Boundary::Open {
                        s += 2.0 * cx * pc;
                    }
                    if j > 0 {
                        s += cy * (pc - p[g.ci(i, j - 1, k)]);
                    } else if b.y_min == Boundary::Open {
                        s += 2.0 * cy * pc;
                    }
                    if j + 1 < g.ny {
                        s += cy * (pc - p[g.ci(i, j + 1, k)]);
                    } else if b.y_max == Boundary::Open {
                        s += 2.0 * cy * pc;
                    }
                    if k > 0 {
                        s += cz * (pc - p[g.ci(i, j, k - 1)]);
                    } else if b.z_min == Boundary::Open {
                        s += 2.0 * cz * pc;
                    }
                    if k + 1 < g.nz {
                        s += cz * (pc - p[g.ci(i, j, k + 1)]);
                    } else if b.z_max == Boundary::Open {
                        s += 2.0 * cz * pc;
                    }
                    os[j * g.nz + k] = s;
                }
            }
        });
}

fn vec_axpy(y: &mut [f32], x: &[f32], a: f32, slab: usize) {
    y.par_chunks_exact_mut(slab)
        .zip(x.par_chunks_exact(slab))
        .for_each(|(ys, xs)| {
            for (yv, xv) in ys.iter_mut().zip(xs.iter()) {
                *yv += a * *xv;
            }
        });
}

/// Remove a média (componente constante) de um vetor — fixa o gauge do Poisson puramente
/// Neumann e evita deriva da pressão em precisão `f32` durante o CG.
fn subtract_mean(v: &mut [f32]) {
    if v.is_empty() {
        return;
    }
    let sum: f64 = v.iter().map(|&x| x as f64).sum();
    let mean = (sum / v.len() as f64) as f32;
    if mean != 0.0 {
        v.par_iter_mut().for_each(|x| *x -= mean);
    }
}

fn vec_scaled_div(r: &[f32], diag: &[f32], out: &mut [f32], slab: usize) {
    out.par_chunks_exact_mut(slab)
        .zip(r.par_chunks_exact(slab))
        .zip(diag.par_chunks_exact(slab))
        .for_each(|((os, rs), ds)| {
            for idx in 0..os.len() {
                let d = ds[idx];
                os[idx] = if d > 0.0 { rs[idx] / d } else { 0.0 };
            }
        });
}

/// Projeta `(u, v, w)` removendo a divergência via CG pré-condicionado (Jacobi).
///
/// Resolve `A p = -θ·div/dt`, subtrai `dt·∇p` das faces (Dirichlet `p=0` a `d/2` nas faces
/// abertas; paredes fechadas com velocidade normal nula) e devolve as métricas da projeção.
fn project_velocity_fields(
    g: &Grid,
    u: &mut [f32],
    v: &mut [f32],
    w: &mut [f32],
    pressure: &mut Vec<f32>,
    cfg: &SmokeConfig,
    dt: f32,
) -> ProjectionInfo {
    enforce_velocity_bc(g, u, v, w);
    let n = g.cells();
    let slab = g.ny * g.nz;
    let cx = g.dy * g.dz / g.dx;
    let cy = g.dx * g.dz / g.dy;
    let cz = g.dx * g.dy / g.dz;
    let theta = g.dx * g.dy * g.dz;
    let bnd = g.bounds;
    let has_open = bnd.x_min == Boundary::Open
        || bnd.x_max == Boundary::Open
        || bnd.y_min == Boundary::Open
        || bnd.y_max == Boundary::Open
        || bnd.z_min == Boundary::Open
        || bnd.z_max == Boundary::Open;

    let (rms_before, _) = divergence_rms_max(g, u, v, w);

    // b = -θ·div/dt
    let mut b = vec![0.0f32; n];
    b.par_chunks_exact_mut(slab)
        .enumerate()
        .for_each(|(i, bs)| {
            for j in 0..g.ny {
                for k in 0..g.nz {
                    let d = div_at(g, u, v, w, i, j, k);
                    bs[j * g.nz + k] = -theta * d / dt;
                }
            }
        });
    if !has_open {
        // Sistema puramente Neumann: compatível (média nula do RHS) e gauge fixado em zero.
        subtract_mean(&mut b);
    }

    // Diagonal de A.
    let mut diag = vec![0.0f32; n];
    for i in 0..g.nx {
        for j in 0..g.ny {
            for k in 0..g.nz {
                let mut dg = 0.0f32;
                if i > 0 {
                    dg += cx;
                } else if bnd.x_min == Boundary::Open {
                    dg += 2.0 * cx;
                }
                if i + 1 < g.nx {
                    dg += cx;
                } else if bnd.x_max == Boundary::Open {
                    dg += 2.0 * cx;
                }
                if j > 0 {
                    dg += cy;
                } else if bnd.y_min == Boundary::Open {
                    dg += 2.0 * cy;
                }
                if j + 1 < g.ny {
                    dg += cy;
                } else if bnd.y_max == Boundary::Open {
                    dg += 2.0 * cy;
                }
                if k > 0 {
                    dg += cz;
                } else if bnd.z_min == Boundary::Open {
                    dg += 2.0 * cz;
                }
                if k + 1 < g.nz {
                    dg += cz;
                } else if bnd.z_max == Boundary::Open {
                    dg += 2.0 * cz;
                }
                diag[g.ci(i, j, k)] = dg;
            }
        }
    }

    // Gradiente conjugado pré-condicionado (palpite inicial p = 0).
    let mut p = vec![0.0f32; n];
    let mut iters = 0u32;
    let mut residual = 0.0f32;
    let bnorm = par_dot(&b, &b, slab).sqrt();
    if bnorm > 1e-24 && bnorm.is_finite() {
        let mut r = b.clone();
        let mut z = vec![0.0f32; n];
        let mut d = vec![0.0f32; n];
        let mut ad = vec![0.0f32; n];
        vec_scaled_div(&r, &diag, &mut z, slab);
        if !has_open {
            subtract_mean(&mut z);
        }
        d.copy_from_slice(&z);
        let mut rz = par_dot(&r, &z, slab);
        while iters < cfg.pressure_max_iter {
            apply_a(g, cx, cy, cz, &d, &mut ad);
            let dad = par_dot(&d, &ad, slab);
            if !(dad > 1e-30) || !dad.is_finite() {
                break;
            }
            let alpha = (rz / dad) as f32;
            vec_axpy(&mut p, &d, alpha, slab);
            vec_axpy(&mut r, &ad, -alpha, slab);
            iters += 1;
            let rnorm = par_dot(&r, &r, slab).sqrt();
            residual = (rnorm / bnorm) as f32;
            if residual <= cfg.pressure_tol || rnorm == 0.0 {
                break;
            }
            vec_scaled_div(&r, &diag, &mut z, slab);
            if !has_open {
                subtract_mean(&mut z);
            }
            let rz_new = par_dot(&r, &z, slab);
            if rz == 0.0 || !rz_new.is_finite() {
                break;
            }
            let beta = (rz_new / rz) as f32;
            d.par_chunks_exact_mut(slab)
                .zip(z.par_chunks_exact(slab))
                .for_each(|(ds, zs)| {
                    for (dv, zv) in ds.iter_mut().zip(zs.iter()) {
                        *dv = *zv + beta * *dv;
                    }
                });
            rz = rz_new;
        }
        if !has_open {
            subtract_mean(&mut p);
        }
    }
    *pressure = p;
    let p = &pressure[..];

    // Subtrai dt·∇p das faces e aplica as condições de fronteira.
    let uslab = g.ny * g.nz;
    u.par_chunks_exact_mut(uslab)
        .enumerate()
        .for_each(|(i, os)| {
            for j in 0..g.ny {
                for k in 0..g.nz {
                    let idx = j * g.nz + k;
                    let val = if i == 0 {
                        if bnd.x_min == Boundary::Open {
                            os[idx] - 2.0 * dt * p[g.ci(0, j, k)] / g.dx
                        } else {
                            0.0
                        }
                    } else if i == g.nx {
                        if bnd.x_max == Boundary::Open {
                            os[idx] + 2.0 * dt * p[g.ci(g.nx - 1, j, k)] / g.dx
                        } else {
                            0.0
                        }
                    } else {
                        os[idx] - dt * (p[g.ci(i, j, k)] - p[g.ci(i - 1, j, k)]) / g.dx
                    };
                    os[idx] = val;
                }
            }
        });

    let vslab = (g.ny + 1) * g.nz;
    v.par_chunks_exact_mut(vslab)
        .enumerate()
        .for_each(|(i, os)| {
            for j in 0..=g.ny {
                for k in 0..g.nz {
                    let idx = j * g.nz + k;
                    let val = if j == 0 {
                        if bnd.y_min == Boundary::Open {
                            os[idx] - 2.0 * dt * p[g.ci(i, 0, k)] / g.dy
                        } else {
                            0.0
                        }
                    } else if j == g.ny {
                        if bnd.y_max == Boundary::Open {
                            os[idx] + 2.0 * dt * p[g.ci(i, g.ny - 1, k)] / g.dy
                        } else {
                            0.0
                        }
                    } else {
                        os[idx] - dt * (p[g.ci(i, j, k)] - p[g.ci(i, j - 1, k)]) / g.dy
                    };
                    os[idx] = val;
                }
            }
        });

    let wslab = g.ny * (g.nz + 1);
    w.par_chunks_exact_mut(wslab)
        .enumerate()
        .for_each(|(i, os)| {
            for j in 0..g.ny {
                for k in 0..=g.nz {
                    let idx = j * (g.nz + 1) + k;
                    let val = if k == 0 {
                        if bnd.z_min == Boundary::Open {
                            os[idx] - 2.0 * dt * p[g.ci(i, j, 0)] / g.dz
                        } else {
                            0.0
                        }
                    } else if k == g.nz {
                        if bnd.z_max == Boundary::Open {
                            os[idx] + 2.0 * dt * p[g.ci(i, j, g.nz - 1)] / g.dz
                        } else {
                            0.0
                        }
                    } else {
                        os[idx] - dt * (p[g.ci(i, j, k)] - p[g.ci(i, j, k - 1)]) / g.dz
                    };
                    os[idx] = val;
                }
            }
        });

    let (rms_after, _) = divergence_rms_max(g, u, v, w);
    ProjectionInfo {
        iterations: iters,
        residual,
        rms_divergence_before: rms_before,
        rms_divergence_after: rms_after,
    }
}

// ================================================================== cache .tsteam (M3)

/// Um frame de densidade/temperatura (M1–M5) e, opcionalmente, combustível/queima (M7).
///
/// Frames de cache v1 (ou de simulações com fogo desligado) têm `fuel` e `burn` vazios, que
/// valem zero em qualquer cálculo; frames v2 os preenchem com `nx·ny·nz` valores no mesmo
/// layout de `density`.
#[derive(Clone, Debug, PartialEq)]
pub struct SmokeFrame {
    /// Número do frame associado (rótulo; normalmente `sim.frame()`).
    pub frame: u32,
    /// Tempo simulado em segundos quando o frame foi capturado.
    pub time: f32,
    /// Densidade no centro das células (`nx·ny·nz`, layout `i` lento, `k` rápido).
    pub density: Vec<f32>,
    /// Temperatura no centro das células (mesmo layout).
    pub temperature: Vec<f32>,
    /// Combustível no centro das células (M7; mesmo layout; vazio = zero/ausente).
    pub fuel: Vec<f32>,
    /// Taxa instantânea de queima por célula (M7; combustível/s; vazio = zero/ausente).
    pub burn: Vec<f32>,
}

impl SmokeFrame {
    fn frame_grid(&self, config: &SmokeConfig) -> Grid {
        Grid::from_config(config)
    }

    /// Aproximação determinística do campo `density_noise` do Mantaflow (`use_noise=True`,
    /// grade 2× mais fina) amostrada em `(x, y, z)`: densidade trilinear base × fator de
    /// detalhe procedural (`noise3`/fBm 3 octaves, frequência 2×, animado por `time`).
    ///
    /// **Limitação declarada**: o Mantaflow mantém uma segunda grade 2× advectada com
    /// wavelet noise e a exporta como atributo `density_noise` no VDB; aqui não há campo
    /// extra advectado nem byte extra no cache `.tsteam` v1/v2 (que continua idêntico e
    /// legível). Esta função reconstrói uma aproximação sob demanda a partir da densidade
    /// base, da config e do frame; não é paridade numérica com o VDB do Blender.
    pub fn sample_density_noise(&self, config: &SmokeConfig, x: f32, y: f32, z: f32) -> f32 {
        let g = self.frame_grid(config);
        if self.density.len() != g.cells() {
            return 0.0;
        }
        let q = DensityNoiseParams::from_config(config, self.frame, self.time);
        density_noise_sample_grid(&g, &self.density, [x, y, z], &q)
    }

    /// Campo `density_noise` aproximado em 2× resolução (`2nx × 2ny × 2nz`, layout `i`
    /// lento, `k` rápido); `None` se `config.use_noise` estiver desligado ou o frame não
    /// casar com a grade. Ver [`SmokeFrame::sample_density_noise`] para a limitação.
    pub fn density_noise_field(&self, config: &SmokeConfig) -> Option<Vec<f32>> {
        let g = self.frame_grid(config);
        if self.density.len() != g.cells() {
            return None;
        }
        let q = DensityNoiseParams::from_config(config, self.frame, self.time);
        density_noise_field_grid(&g, &self.density, &q)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct CacheFrameMeta {
    frame: u32,
    time: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct CacheMeta {
    config: SmokeConfig,
    nx: u32,
    ny: u32,
    nz: u32,
    origin: [f32; 3],
    size: [f32; 3],
    frames: Vec<CacheFrameMeta>,
}

/// Cache de fumaça `.tsteam` (M3 + M7): configuração/caixa + sequência de frames.
///
/// Layout binário little-endian:
///
/// | campo | bytes | descrição |
/// |---|---|---|
/// | magic | 6 | `TSTEAM` |
/// | versão | 4 | `u32` = 1 (clássico) ou 2 (com fogo) |
/// | `meta_len` | 4 | tamanho do JSON de metadados |
/// | meta | `meta_len` | JSON UTF-8 (`CacheMeta`: config, dims, origem, tamanho, frames) |
/// | `payload_len` | 8 | `u64` tamanho do payload |
/// | checksum | 8 | `u64` FNV-1a 64 sobre `meta` + payload |
/// | payload | `payload_len` | por frame: `density`, `temperature` e, na v2, `fuel` e `burn` |
///
/// A **v1** é o formato legado de M3–M5 (só densidade e temperatura, `2·nx·ny·nz·4` bytes por
/// frame) e continua legível: `fuel`/`burn` restauram vazios (zero). A **v2** (`4·nx·ny·nz·4`
/// bytes por frame, ordem densidade → temperatura → combustível → queima) é gravada quando o
/// fogo está habilitado na configuração (ou quando algum frame carrega `fuel`/`burn`); com
/// fogo desligado e campos vazios a escrita continua v1, idêntica ao formato anterior.
///
/// O roundtrip é bit a bit determinístico (nenhuma reordenação ou arredondamento).
#[derive(Clone, Debug)]
pub struct SmokeCache {
    config: SmokeConfig,
    nx: usize,
    ny: usize,
    nz: usize,
    origin: [f32; 3],
    size: [f32; 3],
    frames: Vec<SmokeFrame>,
}

impl SmokeCache {
    /// Cria um cache vazio com a configuração/geometria de `sim`.
    pub fn new(sim: &SmokeSim) -> Self {
        let g = sim.grid;
        SmokeCache {
            config: sim.config.clone(),
            nx: g.nx,
            ny: g.ny,
            nz: g.nz,
            origin: [g.ox, g.oy, g.oz],
            size: [g.nx as f32 * g.dx, g.ny as f32 * g.dy, g.nz as f32 * g.dz],
            frames: Vec::new(),
        }
    }

    /// Configuração armazenada no cache.
    pub fn config(&self) -> &SmokeConfig {
        &self.config
    }

    /// Frames capturados, na ordem em que foram adicionados.
    pub fn frames(&self) -> &[SmokeFrame] {
        &self.frames
    }

    /// Quantidade de frames.
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// `true` se o cache não tem frames.
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Dimensões `[nx, ny, nz]` do cache.
    pub fn dims(&self) -> [usize; 3] {
        [self.nx, self.ny, self.nz]
    }

    /// Limites da caixa `(min, max)` em metros.
    pub fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        (
            self.origin,
            [
                self.origin[0] + self.size[0],
                self.origin[1] + self.size[1],
                self.origin[2] + self.size[2],
            ],
        )
    }

    /// Busca um frame pelo número (`frame`), varrendo em ordem.
    pub fn get(&self, frame: u32) -> Option<&SmokeFrame> {
        self.frames.iter().find(|f| f.frame == frame)
    }

    /// Adiciona um frame já montado, validando o tamanho dos vetores.
    pub fn push(&mut self, frame: SmokeFrame) -> Result<(), SmokeError> {
        let cells = self.nx * self.ny * self.nz;
        if frame.density.len() != cells || frame.temperature.len() != cells {
            return Err(SmokeError::InvalidCache(format!(
                "frame {} tem {}×densidade e {}×temperatura, esperado {cells} ({nx}×{ny}×{nz})",
                frame.frame,
                frame.density.len(),
                frame.temperature.len(),
                nx = self.nx,
                ny = self.ny,
                nz = self.nz
            )));
        }
        if (!frame.fuel.is_empty() && frame.fuel.len() != cells)
            || (!frame.burn.is_empty() && frame.burn.len() != cells)
        {
            return Err(SmokeError::InvalidCache(format!(
                "frame {} tem {}×combustível e {}×queima, esperado 0 ou {cells} ({nx}×{ny}×{nz})",
                frame.frame,
                frame.fuel.len(),
                frame.burn.len(),
                nx = self.nx,
                ny = self.ny,
                nz = self.nz
            )));
        }
        self.frames.push(frame);
        Ok(())
    }

    /// Captura o estado atual de `sim` como um frame rotulado `frame`.
    pub fn capture(&mut self, sim: &SmokeSim, frame: u32) -> Result<(), SmokeError> {
        self.push(sim.snapshot(frame))
    }

    /// Renderiza o quadro `frame` do cache com o render volumétrico M4 ([`render_volume`]) —
    /// helper de preview por quadro para a UI (M5).
    ///
    /// Devolve [`SmokeError::InvalidCache`] se o frame não existir no cache (ou se os vetores do
    /// frame não casarem com as dimensões do cache).
    pub fn render_frame(
        &self,
        frame: u32,
        camera: &Camera,
        opts: &VolumeRenderOpts,
        shot: Option<&Shot>,
    ) -> Result<VolumeImage, SmokeError> {
        let fr = self.get(frame).ok_or_else(|| {
            SmokeError::InvalidCache(format!("frame {frame} não existe no cache de fumaça"))
        })?;
        render_volume(fr, &self.config, camera, opts, shot)
    }

    /// Densidade interpolada trilinearmente de um frame do cache em `(x, y, z)`; `None` se o
    /// frame não existir. Fora da caixa devolve `Some(0.0)`.
    pub fn frame_density_at(&self, frame: u32, x: f32, y: f32, z: f32) -> Option<f32> {
        let fr = self.get(frame)?;
        let g = self.grid_open();
        Some(g.sample_cell_adv(&fr.density, x, y, z))
    }

    /// Temperatura interpolada trilinearmente de um frame do cache em `(x, y, z)`.
    pub fn frame_temperature_at(&self, frame: u32, x: f32, y: f32, z: f32) -> Option<f32> {
        let fr = self.get(frame)?;
        let g = self.grid_open();
        Some(g.sample_cell_adv(&fr.temperature, x, y, z))
    }

    /// Combustível interpolado trilinearmente de um frame do cache em `(x, y, z)` (M7);
    /// `Some(0.0)` se o frame for v1/sem combustível.
    pub fn frame_fuel_at(&self, frame: u32, x: f32, y: f32, z: f32) -> Option<f32> {
        let fr = self.get(frame)?;
        let g = self.grid_open();
        if fr.fuel.len() == g.cells() {
            Some(g.sample_cell_adv(&fr.fuel, x, y, z))
        } else {
            Some(0.0)
        }
    }

    /// Taxa de queima interpolada trilinearmente de um frame do cache (M7).
    pub fn frame_burn_at(&self, frame: u32, x: f32, y: f32, z: f32) -> Option<f32> {
        let fr = self.get(frame)?;
        let g = self.grid_open();
        if fr.burn.len() == g.cells() {
            Some(g.sample_cell_adv(&fr.burn, x, y, z))
        } else {
            Some(0.0)
        }
    }

    fn grid_open(&self) -> Grid {
        Grid {
            nx: self.nx.max(1),
            ny: self.ny.max(1),
            nz: self.nz.max(1),
            dx: self.size[0] / self.nx.max(1) as f32,
            dy: self.size[1] / self.ny.max(1) as f32,
            dz: self.size[2] / self.nz.max(1) as f32,
            ox: self.origin[0],
            oy: self.origin[1],
            oz: self.origin[2],
            bounds: Boundaries::open(),
        }
    }

    /// Serializa o cache para os bytes do formato `.tsteam` (determinístico).
    ///
    /// Grava a versão 1 (densidade + temperatura) quando o fogo está desligado e os frames não
    /// carregam `fuel`/`burn`; caso contrário grava a versão 2 com os quatro campos por célula.
    pub fn to_bytes(&self) -> Result<Vec<u8>, SmokeError> {
        let cells = self.nx * self.ny * self.nz;
        let writer_v2 = self.config.fire.enabled
            || self
                .frames
                .iter()
                .any(|f| !f.fuel.is_empty() || !f.burn.is_empty());
        let version = if writer_v2 {
            CACHE_VERSION_V2
        } else {
            CACHE_VERSION_V1
        };
        let fields = if writer_v2 {
            CACHE_FIELDS_V2
        } else {
            CACHE_FIELDS_V1
        };
        let meta = CacheMeta {
            config: self.config.clone(),
            nx: self.nx as u32,
            ny: self.ny as u32,
            nz: self.nz as u32,
            origin: self.origin,
            size: self.size,
            frames: self
                .frames
                .iter()
                .map(|f| CacheFrameMeta {
                    frame: f.frame,
                    time: f.time,
                })
                .collect(),
        };
        let meta_bytes = serde_json::to_vec(&meta).map_err(|e| {
            SmokeError::InvalidCache(format!("falha ao serializar metadados JSON: {e}"))
        })?;
        let payload_len = self
            .frames
            .len()
            .checked_mul(fields)
            .and_then(|v| v.checked_mul(cells))
            .and_then(|v| v.checked_mul(4))
            .ok_or_else(|| SmokeError::InvalidCache("payload do cache excede usize".to_string()))?;
        let zeros = if writer_v2 {
            vec![0.0f32; cells]
        } else {
            Vec::new()
        };
        let mut payload = Vec::with_capacity(payload_len);
        for (idx, fr) in self.frames.iter().enumerate() {
            if fr.density.len() != cells || fr.temperature.len() != cells {
                return Err(SmokeError::InvalidCache(format!(
                    "frame {} (índice {idx}) tem {}×densidade e {}×temperatura, esperado {cells}",
                    fr.frame,
                    fr.density.len(),
                    fr.temperature.len()
                )));
            }
            if (!fr.fuel.is_empty() && fr.fuel.len() != cells)
                || (!fr.burn.is_empty() && fr.burn.len() != cells)
            {
                return Err(SmokeError::InvalidCache(format!(
                    "frame {} (índice {idx}) tem {}×combustível e {}×queima, esperado 0 ou {cells}",
                    fr.frame,
                    fr.fuel.len(),
                    fr.burn.len()
                )));
            }
            for d in &fr.density {
                payload.extend_from_slice(&d.to_le_bytes());
            }
            for t in &fr.temperature {
                payload.extend_from_slice(&t.to_le_bytes());
            }
            if writer_v2 {
                let fuel = if fr.fuel.len() == cells {
                    &fr.fuel[..]
                } else {
                    &zeros[..]
                };
                let burn = if fr.burn.len() == cells {
                    &fr.burn[..]
                } else {
                    &zeros[..]
                };
                for f in fuel {
                    payload.extend_from_slice(&f.to_le_bytes());
                }
                for b in burn {
                    payload.extend_from_slice(&b.to_le_bytes());
                }
            }
        }
        debug_assert_eq!(payload.len(), payload_len);
        let checksum = fnv1a64_update(fnv1a64(&meta_bytes), &payload);

        let mut out = Vec::with_capacity(6 + 4 + 4 + meta_bytes.len() + 8 + 8 + payload.len());
        out.extend_from_slice(CACHE_MAGIC);
        out.extend_from_slice(&version.to_le_bytes());
        out.extend_from_slice(&(meta_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&meta_bytes);
        out.extend_from_slice(&(payload.len() as u64).to_le_bytes());
        out.extend_from_slice(&checksum.to_le_bytes());
        out.extend_from_slice(&payload);
        Ok(out)
    }

    /// Lê um cache a partir dos bytes do formato `.tsteam`, com validação completa.
    ///
    /// Aceita a versão 1 legada (sem combustível; `fuel`/`burn` ficam vazios) e a versão 2
    /// (com combustível e taxa de queima por frame).
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, SmokeError> {
        let mut rd = Leitor {
            data: bytes,
            pos: 0,
        };
        let magic = rd
            .take(CACHE_MAGIC.len())
            .map_err(SmokeError::InvalidCache)?;
        if magic != CACHE_MAGIC {
            return Err(SmokeError::InvalidCache(format!(
                "magic inválido: esperado \"TSTEAM\", encontrado {:?}",
                String::from_utf8_lossy(magic)
            )));
        }
        let version = rd.u32().map_err(SmokeError::InvalidCache)?;
        if version != CACHE_VERSION_V1 && version != CACHE_VERSION_V2 {
            return Err(SmokeError::InvalidCache(format!(
                "versão {version} não suportada (versões esperadas: {CACHE_VERSION_V1}, {CACHE_VERSION_V2})"
            )));
        }
        let fields = if version == CACHE_VERSION_V2 {
            CACHE_FIELDS_V2
        } else {
            CACHE_FIELDS_V1
        };
        let meta_len = rd.u32().map_err(SmokeError::InvalidCache)? as usize;
        let meta_bytes = rd.take(meta_len).map_err(SmokeError::InvalidCache)?;
        let meta: CacheMeta = serde_json::from_slice(meta_bytes).map_err(|e| {
            SmokeError::InvalidCache(format!("metadados JSON inválidos no cabeçalho: {e}"))
        })?;
        let payload_len = rd.u64().map_err(SmokeError::InvalidCache)?;
        let checksum = rd.u64().map_err(SmokeError::InvalidCache)?;
        let payload = rd
            .take(payload_len as usize)
            .map_err(SmokeError::InvalidCache)?;
        if rd.pos != bytes.len() {
            return Err(SmokeError::InvalidCache(format!(
                "bytes extras após o payload: {} byte(s) não consumidos",
                bytes.len() - rd.pos
            )));
        }
        let expected_checksum = fnv1a64_update(fnv1a64(meta_bytes), payload);
        if checksum != expected_checksum {
            return Err(SmokeError::InvalidCache(format!(
                "checksum não confere (arquivo corrompido): gravado {checksum:#018x}, calculado {expected_checksum:#018x}"
            )));
        }
        validate_config(&meta.config).map_err(|e| {
            SmokeError::InvalidCache(format!("configuração inválida no cabeçalho: {e}"))
        })?;
        if meta.nx == 0 || meta.ny == 0 || meta.nz == 0 {
            return Err(SmokeError::InvalidCache(format!(
                "dimensões inválidas no cabeçalho: {}×{}×{}",
                meta.nx, meta.ny, meta.nz
            )));
        }
        if meta.config.nx != meta.nx as usize
            || meta.config.ny != meta.ny as usize
            || meta.config.nz != meta.nz as usize
        {
            return Err(SmokeError::InvalidCache(format!(
                "dimensões do cabeçalho ({}×{}×{}) não conferem com a configuração ({}×{}×{})",
                meta.nx, meta.ny, meta.nz, meta.config.nx, meta.config.ny, meta.config.nz
            )));
        }
        if meta.origin != meta.config.origin || meta.size != meta.config.size {
            return Err(SmokeError::InvalidCache(
                "origem/tamanho da caixa no cabeçalho não conferem com a configuração".to_string(),
            ));
        }
        let nx = meta.nx as usize;
        let ny = meta.ny as usize;
        let nz = meta.nz as usize;
        let cells = nx
            .checked_mul(ny)
            .and_then(|v| v.checked_mul(nz))
            .ok_or_else(|| SmokeError::InvalidCache("dimensões estouraram usize".to_string()))?;
        let frame_count = meta.frames.len();
        let expected_payload = frame_count
            .checked_mul(fields)
            .and_then(|v| v.checked_mul(cells))
            .and_then(|v| v.checked_mul(4))
            .ok_or_else(|| {
                SmokeError::InvalidCache("tamanho esperado do payload estourou usize".to_string())
            })?;
        if payload_len as usize != expected_payload {
            return Err(SmokeError::InvalidCache(format!(
                "payload com {payload_len} byte(s), esperado {expected_payload} para {frame_count} frame(s) de {cells} células (versão {version})"
            )));
        }
        let mut frames = Vec::with_capacity(frame_count);
        let mut frd = Leitor {
            data: payload,
            pos: 0,
        };
        for fm in &meta.frames {
            let mut density = Vec::with_capacity(cells);
            for _ in 0..cells {
                density.push(frd.f32().map_err(SmokeError::InvalidCache)?);
            }
            let mut temperature = Vec::with_capacity(cells);
            for _ in 0..cells {
                temperature.push(frd.f32().map_err(SmokeError::InvalidCache)?);
            }
            let (fuel, burn) = if version == CACHE_VERSION_V2 {
                let mut fuel = Vec::with_capacity(cells);
                for _ in 0..cells {
                    fuel.push(frd.f32().map_err(SmokeError::InvalidCache)?);
                }
                let mut burn = Vec::with_capacity(cells);
                for _ in 0..cells {
                    burn.push(frd.f32().map_err(SmokeError::InvalidCache)?);
                }
                (fuel, burn)
            } else {
                (Vec::new(), Vec::new())
            };
            frames.push(SmokeFrame {
                frame: fm.frame,
                time: fm.time,
                density,
                temperature,
                fuel,
                burn,
            });
        }
        Ok(SmokeCache {
            config: meta.config,
            nx,
            ny,
            nz,
            origin: meta.origin,
            size: meta.size,
            frames,
        })
    }

    /// Grava o cache em `path` no formato `.tsteam` (ver [`SmokeCache::to_bytes`]).
    pub fn write(&self, path: impl AsRef<Path>) -> Result<(), SmokeError> {
        let path = path.as_ref();
        let bytes = self.to_bytes()?;
        fs::write(path, bytes).map_err(|e| SmokeError::Io {
            path: path.display().to_string(),
            message: e.to_string(),
        })
    }

    /// Lê um cache `.tsteam` de `path`.
    pub fn read(path: impl AsRef<Path>) -> Result<Self, SmokeError> {
        let path = path.as_ref();
        let bytes = fs::read(path).map_err(|e| SmokeError::Io {
            path: path.display().to_string(),
            message: e.to_string(),
        })?;
        Self::from_bytes(&bytes)
    }
}

/// Cursor de leitura little-endian com erros claros de truncamento.
struct Leitor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Leitor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| format!("cache truncado: offset {} + {} estourou", self.pos, n))?;
        if end > self.data.len() {
            return Err(format!(
                "cache truncado no byte {}: precisava de {n} byte(s), restam {}",
                self.pos,
                self.data.len().saturating_sub(self.pos)
            ));
        }
        let s = &self.data[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn u32(&mut self) -> Result<u32, String> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn u64(&mut self) -> Result<u64, String> {
        let b = self.take(8)?;
        Ok(u64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn f32(&mut self) -> Result<f32, String> {
        let b = self.take(4)?;
        Ok(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}

fn fnv1a64(data: &[u8]) -> u64 {
    fnv1a64_update(0xcbf2_9ce4_8422_2325, data)
}

fn fnv1a64_update(mut h: u64, data: &[u8]) -> u64 {
    for &b in data {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

// ================================================================== render volumétrico (M4)

/// Limite de densidade aplicado no sampler do render (protege contra explosões/NaN mesmo com
/// erode/ruído ou entradas patológicas).
pub const MAX_RENDER_DENSITY: f32 = 8.0;
/// Limite de temperatura aplicada no render.
pub const MAX_RENDER_TEMPERATURE: f32 = 64.0;
/// Limite de combustível amostrado no render (M7; protege contra entradas patológicas).
pub const MAX_RENDER_FUEL: f32 = 16.0;
/// Número máximo de pixels aceito por [`render_volume`] (proteção contra alocações absurdas).
pub const MAX_RENDER_PIXELS: usize = 64_000_000;

const TRANSMITTANCE_EPS: f32 = 1e-4;
/// Calibração da luz solar direta, idêntica à de `render.rs` (`sun.color·strength·0.55`).
const SUN_CALIBRATION: f32 = 0.55;
/// Converte a frequência normalizada do domínio para a escala de ruído do kit (`noise_pos_scale`).
const NOISE_DOMAIN_SCALE: f32 = 1.6;

// ----- constantes do material de vapor do `source/fx/steam.py`
/// Cor de espalhamento do Principled Volume (`Color = (.96,.965,.975)`).
pub const STEAM_SCATTER_COLOR: [f32; 3] = [0.96, 0.965, 0.975];
/// Cor de emissão do glow (`Emission Color = (.82,.88,1)`).
pub const STEAM_EMISSION_COLOR: [f32; 3] = [0.82, 0.88, 1.0];
/// Viés do erode de ruído (`noise - .39`).
pub const STEAM_ERODE_BIAS: f32 = 0.39;
/// Ganho do erode de ruído (`× .84`).
pub const STEAM_ERODE_GAIN: f32 = 0.84;
/// Ganho da densidade final (`× 3.4 · density_user / scale`).
pub const STEAM_DENSITY_GAIN: f32 = 3.4;
/// Glow padrão do filme (`GLOW = .045` quando `shot.json` não define `steam.glow`).
pub const STEAM_DEFAULT_GLOW: f32 = 0.045;
/// Anisotropia do Principled Volume no `steam.py` (`g = .45`).
pub const STEAM_ANISOTROPY: f32 = 0.45;
/// `Scale` da Noise Texture 3D no `steam.py`.
pub const STEAM_NOISE_SCALE: f32 = 1.15;
/// `Detail` da Noise Texture 3D no `steam.py` (5 octaves).
pub const STEAM_NOISE_DETAIL: u32 = 5;
/// `Roughness` da Noise Texture 3D no `steam.py`.
pub const STEAM_NOISE_ROUGHNESS: f32 = 0.62;
/// `Distortion` da Noise Texture 3D no `steam.py`.
pub const STEAM_NOISE_DISTORTION: f32 = 0.9;

/// Erase do `steam.py`: `erode = max(noise - 0.39, 0) · 0.84`.
///
/// `noise` é a saída [0,1] (Fac) da Noise Texture 3D; valores finitos negativos ou abaixo do
/// viés não erodem.
#[inline]
pub fn steam_erode(noise: f32) -> f32 {
    if !noise.is_finite() {
        return 0.0;
    }
    (noise - STEAM_ERODE_BIAS).max(0.0) * STEAM_ERODE_GAIN
}

/// Densidade final do `steam.py`:
/// `max(densidade_noise - erode, 0) · 3.4 · density_user / scale`.
///
/// Devolve `0` para entradas não finitas ou `scale <= 0` (proteção contra NaN/Inf).
#[inline]
pub fn steam_density(density_noise: f32, erode: f32, density_user: f32, scale: f32) -> f32 {
    if !density_noise.is_finite()
        || !erode.is_finite()
        || !density_user.is_finite()
        || !scale.is_finite()
        || scale <= 0.0
    {
        return 0.0;
    }
    (density_noise - erode).max(0.0) * STEAM_DENSITY_GAIN * density_user.max(0.0) / scale
}

/// Offset keyframed do Mapping da Noise 3D do `steam.py` em função do frame:
/// `(-1.5·frame/24, 0, -1.7·frame/24)` (linear entre os frames 0 e 241).
#[inline]
pub fn steam_noise_offset(frame: f32) -> [f32; 3] {
    [-1.5 * frame / 24.0, 0.0, -1.7 * frame / 24.0]
}

/// Aproximação determinística da Noise Texture 3D do Blender usada no `steam.py`
/// (`scale=1.15`, `detail=5`, `roughness=.62`, `distortion=.9`).
///
/// O Blender usa ruído Perlin/fBM nativo (`BLENDER_ORIGINAL`), com distorção de domínio; aqui
/// usamos 5 octaves de `math::noise3` (value-noise) com ganho `.62`, lacunaridade 2 e uma
/// distorção de domínio de 3 chamadas a `noise3` escalada por `.9`. A saída é normalizada em
/// `[0,1]` (média ≈ `.5`), compatível com o `-0.39` do erode. Não é paridade bit a bit com o
/// Perlin do Blender.
fn blender_noise3_approx(x: f32, y: f32, z: f32) -> f32 {
    let wx = noise3(x * 0.5 + 13.1, y * 0.5 + 7.7, z * 0.5 + 3.3) - 0.5;
    let wy = noise3(x * 0.5 - 5.2, y * 0.5 + 11.4, z * 0.5 - 8.8) - 0.5;
    let wz = noise3(x * 0.5 + 9.6, y * 0.5 - 4.1, z * 0.5 + 15.2) - 0.5;
    let dx = STEAM_NOISE_DISTORTION * wx;
    let dy = STEAM_NOISE_DISTORTION * wy;
    let dz = STEAM_NOISE_DISTORTION * wz;
    let mut sum = 0.0f32;
    let mut amp = 1.0f32;
    let mut norm = 0.0f32;
    let mut freq = 1.0f32;
    for o in 0..STEAM_NOISE_DETAIL {
        let oo = o as f32 * 19.7;
        let n = noise3(
            (x + dx) * freq + oo,
            (y + dy) * freq - oo * 0.63,
            (z + dz) * freq + oo * 0.41,
        );
        sum += amp * n;
        norm += amp;
        amp *= STEAM_NOISE_ROUGHNESS;
        freq *= 2.0;
    }
    if norm > 0.0 {
        (sum / norm).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Opções do render volumétrico CPU de um quadro de fumaça (M4).
///
/// Os campos `alpha`/`beta` ecoam os do solver (`SmokeConfig::alpha`/`beta`, 0.35 e 1.5 no
/// village) e [`VolumeRenderOpts::from_config`] os herda junto de `noise_scale`,
/// `noise_strength` e `seed`. Ver o doc-comment do módulo para as equações completas do modelo
/// (aproximação documentada do `steam.py` clássico) e para a opção [`VolumeRenderOpts::steam_style`]
/// com a fórmula lida de `source/fx/steam.py`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VolumeRenderOpts {
    /// Largura da imagem em pixels.
    pub width: usize,
    /// Altura da imagem em pixels.
    pub height: usize,
    /// Amostras por pixel (jitter determinístico de pixel e de passo; >= 1).
    pub spp: u32,
    /// Passo base da marcha primária como fração da menor célula da grade (padrão 0.9).
    pub step: f32,
    /// Coeficiente de extinção por unidade de densidade e por metro (m⁻¹; extinção efetiva
    /// `sigma · alpha · densidade`).
    pub sigma: f32,
    /// Multiplicador de densidade/opacidade do vapor (0.35 no preset do village).
    pub alpha: f32,
    /// Ganho térmico do glow (1.5 no preset): a temperatura efetiva do corpo negro é
    /// `temperatura · beta`.
    pub beta: f32,
    /// Fração de espalhamento da extinção (`σ_s = albedo · σ_e`; 0 = só absorção).
    pub albedo: f32,
    /// Força do erode por ruído procedural (0 desliga; 1 máximo).
    pub erode: f32,
    /// Frequência do ruído em células por extensão do domínio (2.0 no village; ×1.6 embutido).
    pub noise_scale: f32,
    /// Contraste/força do ruído (1.6 no village).
    pub noise_strength: f32,
    /// Multiplicador do glow térmico (junto com `emission`).
    pub glow: f32,
    /// Intensidade da emissão térmica (corpo negro aproximado; 0 desliga).
    pub emission: f32,
    /// Ganho de glow da chama (M7): multiplica a emissão de fogo quando o fogo está ligado;
    /// 0 desliga a contribuição de chama (sem efeito com fogo desligado).
    pub fire_glow: f32,
    /// Intensidade da emissão de chama (M7; multiplicada por `fire_glow`; 0 desliga; só age
    /// quando [`SmokeConfig::fire`] está habilitado e há combustível acima da ignição).
    pub fire_emission: f32,
    /// Anisotropia da fase Henyey-Greenstein (`g = 0.45` no plano; 0 = isotrópico).
    pub phase_g: f32,
    /// Liga/desliga a sombra solar marchada (auto-sombreamento).
    pub sun_shadow: bool,
    /// Máximo de passos na direção do sol por amostra de sombra (poucos passos).
    pub shadow_steps: u32,
    /// Máximo de passos da marcha primária por amostra (o passo é alargado se necessário).
    pub max_steps: u32,
    /// Semente determinística do jitter de pixel/passo e do offset do ruído.
    pub seed: u32,
    /// Direção do sol (aponta PARA o sol) quando `shot` é `None`; normalizada no render.
    pub sun_dir: [f32; 3],
    /// Cor/intensidade do sol quando `shot` é `None` (mesma calibração de `render.rs`).
    pub sun_color: [f32; 3],
    /// Luz ambiente do céu isotrópica quando `shot` é `None`.
    pub sky_ambient: [f32; 3],
    /// Liga o shader de vapor fiel ao `steam.py` (desligado por padrão: o render M4 clássico
    /// fica bit a bit inalterado quando `false`).
    ///
    /// Quando ligado, aplica `erode = max(noise3D(coord + offset(frame)) - .39, 0)·.84` e
    /// `densidade = max(densidade_noise - erode, 0)·3.4·steam_density_user/steam_scale`, com
    /// cor de espalhamento `.96,.965,.975`, anisotropia `.45`, emissão
    /// `.82,.88,1 · densidade · steam_glow` e `density_noise` aproximado pela densidade base
    /// (× detalhe procedural 2× quando `config.use_noise`). Ver [`steam_density`],
    /// [`steam_erode`], `blender_noise3_approx` e a doc do módulo para as aproximações.
    pub steam_style: bool,
    /// Força do glow de emissão do `steam.py` (`GLOW`, padrão `.045`).
    pub steam_glow: f32,
    /// `density` do `steam.json` (multiplica a densidade final; padrão `1.0`).
    pub steam_density_user: f32,
    /// `scale` do `steam.py` (divide a densidade final pelo tamanho; padrão `1.0`).
    pub steam_scale: f32,
}

impl Default for VolumeRenderOpts {
    fn default() -> Self {
        VolumeRenderOpts {
            width: 160,
            height: 90,
            spp: 2,
            step: 0.9,
            sigma: 1.0,
            alpha: 0.35,
            beta: 1.5,
            albedo: 0.9,
            erode: 0.35,
            noise_scale: 2.0,
            noise_strength: 1.6,
            glow: 1.0,
            emission: 0.25,
            fire_glow: 1.0,
            fire_emission: 1.0,
            phase_g: 0.45,
            sun_shadow: true,
            shadow_steps: 12,
            max_steps: 512,
            seed: 3,
            sun_dir: [0.4, 0.3, 0.866],
            sun_color: [3.8, 3.15, 2.43],
            sky_ambient: [0.16, 0.20, 0.26],
            steam_style: false,
            steam_glow: STEAM_DEFAULT_GLOW,
            steam_density_user: 1.0,
            steam_scale: 1.0,
        }
    }
}

impl VolumeRenderOpts {
    /// Opções com os parâmetros de steam herdados de `config` (`alpha`, `beta`, `noise_scale`,
    /// `noise_strength`, `seed`); o restante fica no padrão de [`VolumeRenderOpts::default`].
    pub fn from_config(config: &SmokeConfig) -> Self {
        let mut o = Self::default();
        o.alpha = config.alpha;
        o.beta = config.beta;
        o.noise_scale = config.noise_scale;
        o.noise_strength = config.noise_strength;
        o.seed = config.seed;
        o
    }
}

/// Imagem HDR do render volumétrico de um quadro (M4).
///
/// Convenção **pré-multiplicada** (alpha-over): `rgb` é a radiação linear HDR acumulada do
/// volume (espalhamento + emissão, já atenuada pela transmittância até a câmera), `alpha` é a
/// opacidade acumulada `1 − T` (`0` = transparente/vazio, `1` = opaco) e a composição sobre um
/// fundo HDR é `out = rgb + fundo · (1 − alpha)` (ver [`VolumeImage::composite_over`]).
/// `depth` é a distância média da câmera ponderada pela extinção, em metros (`0` sem opacidade).
#[derive(Clone, Debug, PartialEq)]
pub struct VolumeImage {
    /// Largura em pixels.
    pub w: usize,
    /// Altura em pixels.
    pub h: usize,
    /// Radiação HDR linear pré-multiplicada (tamanho `w·h`, ordem de linhas top-down).
    pub rgb: Vec<[f32; 3]>,
    /// Opacidade acumulada `1 − T` em `[0, 1]` (tamanho `w·h`).
    pub alpha: Vec<f32>,
    /// Profundidade média ponderada pela extinção em metros (tamanho `w·h`; `0` se vazio).
    pub depth: Vec<f32>,
}

impl VolumeImage {
    /// Imagem transparente (preta, `alpha = 0`, `depth = 0`) de dimensões `w × h`.
    pub fn empty(w: usize, h: usize) -> Self {
        let n = w.saturating_mul(h);
        VolumeImage {
            w,
            h,
            rgb: vec![[0.0; 3]; n],
            alpha: vec![0.0; n],
            depth: vec![0.0; n],
        }
    }

    /// Número de pixels `w·h`.
    pub fn len(&self) -> usize {
        self.w.saturating_mul(self.h)
    }

    /// `true` se a imagem tem largura ou altura zero.
    pub fn is_empty(&self) -> bool {
        self.w == 0 || self.h == 0
    }

    fn check_buffers(&self) -> Result<usize, SmokeError> {
        let n = self
            .w
            .checked_mul(self.h)
            .ok_or_else(|| SmokeError::InvalidConfig("VolumeImage: w·h estourou usize".into()))?;
        if n == 0 {
            return Err(SmokeError::InvalidConfig(
                "VolumeImage: dimensões zeradas".into(),
            ));
        }
        if self.rgb.len() < n || self.alpha.len() < n || self.depth.len() < n {
            return Err(SmokeError::InvalidConfig(format!(
                "VolumeImage: buffers menores que {n} pixels (rgb={}, alpha={}, depth={})",
                self.rgb.len(),
                self.alpha.len(),
                self.depth.len()
            )));
        }
        Ok(n)
    }

    /// Compõe a imagem de volume sobre um fundo RGB HDR existente (alpha-over, in place):
    /// `bg = self.rgb + bg · (1 − alpha)`. Devolve [`SmokeError::InvalidConfig`] se `bg` for
    /// menor que `w·h` ou se os buffers da imagem forem inconsistentes.
    pub fn composite_over(&self, bg: &mut [[f32; 3]]) -> Result<(), SmokeError> {
        let n = self.check_buffers()?;
        if bg.len() < n {
            return Err(SmokeError::InvalidConfig(format!(
                "composição: fundo com {} pixel(s), esperado {n}",
                bg.len()
            )));
        }
        for i in 0..n {
            let a = if self.alpha[i].is_finite() {
                self.alpha[i].clamp(0.0, 1.0)
            } else {
                0.0
            };
            let t = 1.0 - a;
            let v = self.rgb[i];
            let b = bg[i];
            for c in 0..3 {
                let fg = if v[c].is_finite() { v[c].max(0.0) } else { 0.0 };
                let bk = if b[c].is_finite() { b[c] } else { 0.0 };
                bg[i][c] = fg + bk * t;
            }
        }
        Ok(())
    }

    /// Converte a imagem HDR para RGB de exibição (sRGB 0..1) com filme (`grade::filmic`) +
    /// curva sRGB, opcionalmente composta sobre `bg` (HDR linear) e com `exposure` (>= 0).
    pub fn display_rgb(
        &self,
        bg: Option<&[[f32; 3]]>,
        exposure: f32,
    ) -> Result<Vec<[f32; 3]>, SmokeError> {
        if !exposure.is_finite() || exposure < 0.0 {
            return Err(SmokeError::InvalidConfig(format!(
                "exposure precisa ser finito e >= 0 (recebido {exposure})"
            )));
        }
        let n = self.check_buffers()?;
        if let Some(b) = bg {
            if b.len() < n {
                return Err(SmokeError::InvalidConfig(format!(
                    "display_rgb: fundo com {} pixel(s), esperado {n}",
                    b.len()
                )));
            }
        }
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let a = if self.alpha[i].is_finite() {
                self.alpha[i].clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut lin = [0.0f32; 3];
            for c in 0..3 {
                let fg = self.rgb[i][c];
                let fg = if fg.is_finite() { fg.max(0.0) } else { 0.0 };
                let behind = match bg {
                    Some(b) => {
                        let x = if b[i][c].is_finite() {
                            b[i][c].max(0.0)
                        } else {
                            0.0
                        };
                        x * (1.0 - a)
                    }
                    None => 0.0,
                };
                lin[c] = (fg + behind) * exposure;
            }
            out.push([
                hdr_to_srgb(lin[0]),
                hdr_to_srgb(lin[1]),
                hdr_to_srgb(lin[2]),
            ]);
        }
        Ok(out)
    }

    /// Salva um PNG de preview (8 ou 16 bits, via `grade::save_png`) da imagem tonemapeada
    /// (`grade::filmic` + sRGB), opcionalmente composta sobre `bg` e com `exposure`.
    pub fn save_preview_png(
        &self,
        path: &Path,
        bg: Option<&[[f32; 3]]>,
        exposure: f32,
        bits: u8,
    ) -> Result<(), String> {
        let rgb = self.display_rgb(bg, exposure).map_err(|e| e.to_string())?;
        grade::save_png(path, self.w, self.h, &rgb, bits)
    }
}

#[inline]
fn hdr_to_srgb(x: f32) -> f32 {
    let x = if x.is_finite() { x.max(0.0) } else { 0.0 };
    let f = grade::filmic(x);
    let s = if f <= 0.0031308 {
        12.92 * f
    } else {
        1.055 * f.max(1e-7).powf(1.0 / 2.4) - 0.055
    };
    s.clamp(0.0, 1.0)
}

/// Interseção raio-caixa (slab method). Devolve `(t_enter, t_exit)` com `t_exit >= 0` ou `None`.
#[inline]
fn intersect_box(o: [f32; 3], d: [f32; 3], bmin: [f32; 3], bmax: [f32; 3]) -> Option<(f32, f32)> {
    let mut t0 = f32::NEG_INFINITY;
    let mut t1 = f32::INFINITY;
    for a in 0..3 {
        let da = d[a];
        if da.abs() < 1e-12 {
            if o[a] < bmin[a] || o[a] > bmax[a] {
                return None;
            }
        } else {
            let inv = 1.0 / da;
            let mut ta = (bmin[a] - o[a]) * inv;
            let mut tb = (bmax[a] - o[a]) * inv;
            if ta > tb {
                std::mem::swap(&mut ta, &mut tb);
            }
            if ta > t0 {
                t0 = ta;
            }
            if tb < t1 {
                t1 = tb;
            }
            if t0 > t1 {
                return None;
            }
        }
    }
    if !t0.is_finite() && !t1.is_finite() {
        return None;
    }
    if t1 < 0.0 {
        None
    } else {
        Some((t0, t1))
    }
}

/// Hash determinístico em `[0, 1)` para jitter de pixel/passo (seed, salt, x, y, amostra).
#[inline]
fn volume_hash01(seed: u32, salt: u32, x: u32, y: u32, s: u32) -> f32 {
    let mut z = ((seed as u64) << 32) ^ (salt as u64);
    z = splitmix64(z ^ (x as u64));
    z = splitmix64(z ^ ((y as u64) << 8));
    z = splitmix64(z ^ ((s as u64) << 16));
    ((z >> 40) as f32) / ((1u64 << 24) as f32)
}

/// Fase de Henyey-Greenstein normalizada: `(1−g²)/(4π·(1+g²−2gμ)^{3/2})`.
#[inline]
fn hg_phase(mu: f32, g: f32) -> f32 {
    let g = g.clamp(-0.99, 0.99);
    let g2 = g * g;
    let den = (1.0 + g2 - 2.0 * g * mu).max(1e-4);
    (1.0 - g2) / (4.0 * std::f32::consts::PI * den.powf(1.5))
}

/// Rampa de cor de corpo negro aproximada (âmbar → laranja → branco quente → branco azulado),
/// monótona em brilho total com `t` (temperatura efetiva `temperatura·beta`).
#[inline]
fn blackbody_color(t: f32) -> [f32; 3] {
    let t = if t.is_finite() { t.max(0.0) } else { 0.0 };
    let x = (t / (t + 2.0)).clamp(0.0, 1.0);
    let c0 = [0.75f32, 0.12, 0.02];
    let c1 = [1.00f32, 0.42, 0.10];
    let c2 = [1.00f32, 0.86, 0.62];
    let c3 = [0.80f32, 0.90, 1.00];
    let mix = |a: [f32; 3], b: [f32; 3], u: f32| -> [f32; 3] {
        [
            a[0] + (b[0] - a[0]) * u,
            a[1] + (b[1] - a[1]) * u,
            a[2] + (b[2] - a[2]) * u,
        ]
    };
    if x < 0.35 {
        mix(c0, c1, x / 0.35)
    } else if x < 0.70 {
        mix(c1, c2, (x - 0.35) / 0.35)
    } else {
        mix(c2, c3, (x - 0.70) / 0.30)
    }
}

#[inline]
fn lighting_from_shot(shot: &Shot) -> ([f32; 3], [f32; 3], [f32; 3], bool) {
    let el_deg = shot.sun.elevation;
    let el = el_deg.to_radians();
    let az = (shot.sun.shadow_direction + 180.0).to_radians();
    let mut s = [az.cos() * el.cos(), az.sin() * el.cos(), el.sin()];
    let sl = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt();
    if sl.is_finite() && sl > 1e-9 {
        for c in 0..3 {
            s[c] /= sl;
        }
    } else {
        s = [0.0, 0.0, 1.0];
    }
    let on = el_deg > 0.0 && s[2] > 0.0 && shot.sun.strength > 0.0;
    let k = SUN_CALIBRATION * shot.sun.strength.max(0.0) * smoothstep(0.0, 1.5, el_deg);
    let mut sun_rad = [0.0f32; 3];
    if on {
        for c in 0..3 {
            let col = if shot.sun.color[c].is_finite() {
                shot.sun.color[c].max(0.0)
            } else {
                0.0
            };
            sun_rad[c] = col * k;
        }
    }
    let sky = SkyModel::new(shot);
    let dirs = [
        [0.0f32, 0.0, 1.0],
        [0.8, 0.0, 0.6],
        [-0.8, 0.0, 0.6],
        [0.0, 0.8, 0.6],
        [0.0, -0.8, 0.6],
    ];
    let weights = [0.4f32, 0.15, 0.15, 0.15, 0.15];
    let mut amb = [0.0f32; 3];
    for (d, w) in dirs.iter().zip(weights.iter()) {
        let dl = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-6);
        let r = sky.radiance([d[0] / dl, d[1] / dl, d[2] / dl]);
        for c in 0..3 {
            if r[c].is_finite() {
                amb[c] += r[c].max(0.0) * w;
            }
        }
    }
    let any_sun = sun_rad[0] + sun_rad[1] + sun_rad[2] > 0.0;
    (s, sun_rad, amb, on && any_sun)
}

fn validate_volume_opts(o: &VolumeRenderOpts) -> Result<[f32; 3], SmokeError> {
    if o.width == 0 || o.height == 0 {
        return Err(SmokeError::InvalidConfig(format!(
            "VolumeRenderOpts: width/height precisam ser > 0 (recebido {}×{})",
            o.width, o.height
        )));
    }
    let pixels = o.width.checked_mul(o.height).ok_or_else(|| {
        SmokeError::InvalidConfig("VolumeRenderOpts: width·height estourou usize".into())
    })?;
    if pixels > MAX_RENDER_PIXELS {
        return Err(SmokeError::InvalidConfig(format!(
            "VolumeRenderOpts: {}×{} = {pixels} pixels excede o máximo de {MAX_RENDER_PIXELS}",
            o.width, o.height
        )));
    }
    if o.spp == 0 {
        return Err(SmokeError::InvalidConfig(
            "VolumeRenderOpts: spp precisa ser >= 1".into(),
        ));
    }
    if o.shadow_steps == 0 {
        return Err(SmokeError::InvalidConfig(
            "VolumeRenderOpts: shadow_steps precisa ser >= 1".into(),
        ));
    }
    if o.max_steps == 0 {
        return Err(SmokeError::InvalidConfig(
            "VolumeRenderOpts: max_steps precisa ser >= 1".into(),
        ));
    }
    let fin = |v: f32, nome: &str| -> Result<f32, SmokeError> {
        if v.is_finite() {
            Ok(v)
        } else {
            Err(SmokeError::InvalidConfig(format!(
                "VolumeRenderOpts: {nome} precisa ser finito (recebido {v})"
            )))
        }
    };
    let nao_neg = |v: f32, nome: &str| -> Result<(), SmokeError> {
        fin(v, nome)?;
        if v < 0.0 {
            Err(SmokeError::InvalidConfig(format!(
                "VolumeRenderOpts: {nome} precisa ser >= 0 (recebido {v})"
            )))
        } else {
            Ok(())
        }
    };
    fin(o.step, "step")?;
    if o.step <= 0.0 {
        return Err(SmokeError::InvalidConfig(format!(
            "VolumeRenderOpts: step precisa ser > 0 (recebido {})",
            o.step
        )));
    }
    nao_neg(o.sigma, "sigma")?;
    nao_neg(o.alpha, "alpha")?;
    nao_neg(o.beta, "beta")?;
    nao_neg(o.albedo, "albedo")?;
    if o.albedo > 1.0 {
        return Err(SmokeError::InvalidConfig(format!(
            "VolumeRenderOpts: albedo precisa estar em [0, 1] (recebido {})",
            o.albedo
        )));
    }
    nao_neg(o.erode, "erode")?;
    if o.erode > 1.0 {
        return Err(SmokeError::InvalidConfig(format!(
            "VolumeRenderOpts: erode precisa estar em [0, 1] (recebido {})",
            o.erode
        )));
    }
    nao_neg(o.noise_scale, "noise_scale")?;
    nao_neg(o.noise_strength, "noise_strength")?;
    nao_neg(o.glow, "glow")?;
    nao_neg(o.emission, "emission")?;
    nao_neg(o.fire_glow, "fire_glow")?;
    nao_neg(o.fire_emission, "fire_emission")?;
    nao_neg(o.steam_glow, "steam_glow")?;
    nao_neg(o.steam_density_user, "steam_density_user")?;
    fin(o.steam_scale, "steam_scale")?;
    if o.steam_scale <= 0.0 {
        return Err(SmokeError::InvalidConfig(format!(
            "VolumeRenderOpts: steam_scale precisa ser > 0 (recebido {})",
            o.steam_scale
        )));
    }
    fin(o.phase_g, "phase_g")?;
    if o.phase_g <= -1.0 || o.phase_g >= 1.0 {
        return Err(SmokeError::InvalidConfig(format!(
            "VolumeRenderOpts: phase_g precisa estar em (-1, 1) (recebido {})",
            o.phase_g
        )));
    }
    for c in 0..3 {
        nao_neg(o.sun_color[c], "sun_color")?;
        nao_neg(o.sky_ambient[c], "sky_ambient")?;
        fin(o.sun_dir[c], "sun_dir")?;
    }
    let l =
        (o.sun_dir[0] * o.sun_dir[0] + o.sun_dir[1] * o.sun_dir[1] + o.sun_dir[2] * o.sun_dir[2])
            .sqrt();
    if !l.is_finite() || l < 1e-6 {
        return Err(SmokeError::InvalidConfig(
            "VolumeRenderOpts: sun_dir precisa ser um vetor não nulo".into(),
        ));
    }
    Ok([o.sun_dir[0] / l, o.sun_dir[1] / l, o.sun_dir[2] / l])
}

#[derive(Clone, Copy, Default)]
struct FireSample {
    color: [f32; 3],
    /// Coeficiente de emissão de chama por metro (radiação HDR aproximada).
    emission: f32,
    /// Combustível local clapeado (usado como densidade efetiva de auto-absorção).
    fuel: f32,
}

struct RenderSampler<'a> {
    nx: usize,
    ny: usize,
    nz: usize,
    dx: f32,
    dy: f32,
    dz: f32,
    ox: f32,
    oy: f32,
    oz: f32,
    sx: f32,
    sy: f32,
    sz: f32,
    bmin: [f32; 3],
    bmax: [f32; 3],
    density: &'a [f32],
    temperature: &'a [f32],
    fuel: Option<&'a [f32]>,
    burn: Option<&'a [f32]>,
    fire: Option<FireConfig>,
    fire_gain: f32,
    sigma_eff: f32,
    albedo: f32,
    erode: f32,
    noise_scale: f32,
    noise_strength: f32,
    noise_off: [f32; 3],
    emit_gain: f32,
    beta: f32,
    phase_g: f32,
    sun_dir: [f32; 3],
    sun_rad: [f32; 3],
    sun_enabled: bool,
    sky_amb: [f32; 3],
    sun_shadow: bool,
    shadow_steps: u32,
    cell_min: f32,
    step_len: f32,
    max_steps: u32,
    steam_style: bool,
    steam_glow: f32,
    steam_density_user: f32,
    steam_scale: f32,
    steam_frame: f32,
    density_noise: DensityNoiseParams,
}

impl RenderSampler<'_> {
    #[inline]
    fn raw_sample(&self, field: &[f32], p: [f32; 3]) -> f32 {
        if p[0] < self.bmin[0]
            || p[0] > self.bmax[0]
            || p[1] < self.bmin[1]
            || p[1] > self.bmax[1]
            || p[2] < self.bmin[2]
            || p[2] > self.bmax[2]
        {
            return 0.0;
        }
        let gx = ((p[0] - self.ox) / self.dx - 0.5).clamp(0.0, (self.nx - 1) as f32);
        let gy = ((p[1] - self.oy) / self.dy - 0.5).clamp(0.0, (self.ny - 1) as f32);
        let gz = ((p[2] - self.oz) / self.dz - 0.5).clamp(0.0, (self.nz - 1) as f32);
        trilinear(field, self.nx, self.ny, self.nz, gx, gy, gz)
    }

    #[inline]
    fn noise_at(&self, p: [f32; 3]) -> f32 {
        let qx =
            (p[0] - self.ox) / self.sx * self.noise_scale * NOISE_DOMAIN_SCALE + self.noise_off[0];
        let qy =
            (p[1] - self.oy) / self.sy * self.noise_scale * NOISE_DOMAIN_SCALE + self.noise_off[1];
        let qz =
            (p[2] - self.oz) / self.sz * self.noise_scale * NOISE_DOMAIN_SCALE + self.noise_off[2];
        noise3(qx, qy, qz)
    }

    #[inline]
    fn steam_noise_at(&self, p: [f32; 3]) -> f32 {
        let off = steam_noise_offset(self.steam_frame);
        let lx = (p[0] - self.ox + off[0]) * STEAM_NOISE_SCALE;
        let ly = (p[1] - self.oy + off[1]) * STEAM_NOISE_SCALE;
        let lz = (p[2] - self.oz + off[2]) * STEAM_NOISE_SCALE;
        blender_noise3_approx(lx, ly, lz)
    }

    #[inline]
    fn density_at(&self, p: [f32; 3]) -> f32 {
        let raw = self.raw_sample(self.density, p);
        let d = if raw.is_finite() {
            raw.clamp(0.0, MAX_RENDER_DENSITY)
        } else {
            0.0
        };
        if self.steam_style {
            let dn = if self.density_noise.enabled {
                d * density_noise_factor(p, &self.density_noise)
            } else {
                d
            };
            let er = steam_erode(self.steam_noise_at(p));
            let ds = steam_density(dn, er, self.steam_density_user, self.steam_scale);
            return if ds.is_finite() {
                ds.clamp(0.0, MAX_RENDER_DENSITY)
            } else {
                0.0
            };
        }
        if d <= 0.0 || self.erode <= 0.0 {
            return d;
        }
        let n = self.noise_at(p);
        if !n.is_finite() {
            return d;
        }
        let gate = ((n - 0.5) * self.noise_strength + 0.5).clamp(0.0, 1.0);
        let thr = self.erode * (1.0 - gate);
        let denom = (1.0 - thr).max(1e-3);
        let eroded = ((d - thr) / denom).clamp(0.0, d);
        if eroded.is_finite() {
            eroded
        } else {
            0.0
        }
    }

    #[inline]
    fn temperature_at(&self, p: [f32; 3]) -> f32 {
        let t = self.raw_sample(self.temperature, p);
        if t.is_finite() {
            t.clamp(0.0, MAX_RENDER_TEMPERATURE)
        } else {
            0.0
        }
    }

    /// Amostra o modelo de chama M7 em `p` (aproximação do fogo do Mantaflow/Blender):
    /// sem combustível, abaixo da ignição ou sem taxa de queima positiva não há chama; acima
    /// disso a atividade ~ `burn / burn_rate` (com fallback `fuel · burn_rate` quando o frame
    /// não traz o diagnóstico `burn`) multiplica a intensidade de corpo negro da temperatura.
    #[inline]
    fn fire_at(&self, p: [f32; 3]) -> FireSample {
        let Some(fcfg) = self.fire else {
            return FireSample::default();
        };
        let Some(fuel_field) = self.fuel else {
            return FireSample::default();
        };
        if self.fire_gain <= 0.0 || fcfg.burn_rate <= 0.0 {
            return FireSample::default();
        }
        let fuel = self.raw_sample(fuel_field, p);
        let fuel = if fuel.is_finite() {
            fuel.clamp(0.0, MAX_RENDER_FUEL)
        } else {
            0.0
        };
        if fuel <= 1e-6 {
            return FireSample::default();
        }
        let temp = self.temperature_at(p);
        if temp <= fcfg.ignition_temperature {
            return FireSample::default();
        }
        let burn_raw = match self.burn {
            Some(b) => self.raw_sample(b, p),
            None => 0.0,
        };
        let burn = if burn_raw.is_finite() {
            burn_raw.max(0.0)
        } else {
            0.0
        };
        let rate = if burn > 1e-6 {
            burn
        } else {
            fuel * fcfg.burn_rate
        };
        if !rate.is_finite() || rate <= 0.0 {
            return FireSample::default();
        }
        let activity = (rate / fcfg.burn_rate).clamp(0.0, 4.0);
        let t_eff = temp * self.beta;
        let t2 = t_eff * t_eff;
        let inten = if t2.is_finite() {
            t2 / (1.0 + 0.25 * t2)
        } else {
            4.0
        };
        let color = blackbody_color(t_eff);
        let emission = self.fire_gain * activity * (0.25 + 0.75 * inten) * 0.6;
        if !emission.is_finite() || emission <= 0.0 {
            return FireSample::default();
        }
        FireSample {
            color,
            emission,
            fuel,
        }
    }

    /// Transmitância solar `S = exp(−∫σ_e ds)` de `p` até a saída da caixa na direção do sol.
    fn sun_transmittance(&self, p: [f32; 3]) -> f32 {
        if !self.sun_shadow || !self.sun_enabled || self.sigma_eff <= 0.0 {
            return 1.0;
        }
        let Some((t0, t1)) = intersect_box(p, self.sun_dir, self.bmin, self.bmax) else {
            return 1.0;
        };
        let start = t0.max(0.0);
        let dist = t1 - start;
        if !(dist > 1e-5) {
            return 1.0;
        }
        let n = ((dist / (self.cell_min * 0.75)).ceil() as i64)
            .clamp(1, self.shadow_steps.max(1) as i64) as usize;
        let h = dist / n as f32;
        let mut tau = 0.0f32;
        for i in 0..n {
            let t = start + (i as f32 + 0.5) * h;
            let q = [
                p[0] + self.sun_dir[0] * t,
                p[1] + self.sun_dir[1] * t,
                p[2] + self.sun_dir[2] * t,
            ];
            let d = self.density_at(q);
            if d > 0.0 {
                tau += d * h;
                if tau * self.sigma_eff > 12.0 {
                    break;
                }
            }
        }
        (-tau * self.sigma_eff).exp().clamp(0.0, 1.0)
    }

    /// Integra uma amostra de raio primário: devolve `(rgb pré-multiplicado, alpha, depth)`.
    fn render_sample(
        &self,
        cam: &Camera,
        px: f32,
        py: f32,
        w: f32,
        h: f32,
        jit_px: [f32; 2],
        jit_t: f32,
    ) -> ([f32; 3], f32, f32) {
        let dir = cam.ray(px, py, w, h, jit_px);
        let Some((t0, t1)) = intersect_box(cam.loc, dir, self.bmin, self.bmax) else {
            return ([0.0; 3], 0.0, 0.0);
        };
        let t_enter = t0.max(0.0);
        if !(t1 > t_enter + 1e-6) {
            return ([0.0; 3], 0.0, 0.0);
        }
        let len = t1 - t_enter;
        let mut step = self.step_len.max(1e-5);
        let max_steps = self.max_steps.max(1) as f32;
        if len / step > max_steps {
            step = len / max_steps;
        }
        let steps = ((len / step).ceil() as usize).max(1);
        let hstep = len / steps as f32;
        let mu = (dir[0] * self.sun_dir[0] + dir[1] * self.sun_dir[1] + dir[2] * self.sun_dir[2])
            .clamp(-1.0, 1.0);
        let phase = hg_phase(
            mu,
            if self.steam_style {
                STEAM_ANISOTROPY
            } else {
                self.phase_g
            },
        );
        let mut trans = 1.0f32;
        let mut rgb = [0.0f32; 3];
        let mut depth_acc = 0.0f32;
        let mut wdepth = 0.0f32;
        let jit_t = jit_t.clamp(0.0, 0.999_999);
        for i in 0..steps {
            let t = t_enter + (i as f32 + jit_t) * hstep;
            let p = [
                cam.loc[0] + dir[0] * t,
                cam.loc[1] + dir[1] * t,
                cam.loc[2] + dir[2] * t,
            ];
            let d = self.density_at(p);
            let fire_sample = if self.fire.is_some() {
                self.fire_at(p)
            } else {
                FireSample::default()
            };
            if d <= 1e-6 && fire_sample.emission <= 0.0 {
                continue;
            }
            let sigma_e = self.sigma_eff * d;
            let tau = sigma_e * hstep;
            let t_seg = if tau.is_finite() { (-tau).exp() } else { 0.0 };
            let one_minus = (1.0 - t_seg).clamp(0.0, 1.0);
            let mut seg = [0.0f32; 3];
            let mut fire_trans = 1.0f32;
            if self.steam_style {
                // Shader do `steam.py`: Principled Volume cor (.96,.965,.975), anisotropia .45,
                // espalhamento puro e glow (.82,.88,1) · densidade · GLOW.
                if one_minus > 0.0 {
                    let vis = if self.sun_enabled {
                        self.sun_transmittance(p)
                    } else {
                        1.0
                    };
                    for c in 0..3 {
                        let l_in = self.sun_rad[c] * phase * vis + self.sky_amb[c];
                        seg[c] += STEAM_SCATTER_COLOR[c] * one_minus * l_in;
                    }
                }
                if self.steam_glow > 0.0 && d > 0.0 {
                    let coeff = if sigma_e > 1e-5 {
                        one_minus / sigma_e
                    } else {
                        hstep
                    };
                    let e_amt = self.steam_glow * d * coeff;
                    if e_amt.is_finite() {
                        for c in 0..3 {
                            seg[c] += STEAM_EMISSION_COLOR[c] * e_amt;
                        }
                    }
                }
            } else {
                if self.albedo > 0.0 && one_minus > 0.0 {
                    let vis = if self.sun_enabled {
                        self.sun_transmittance(p)
                    } else {
                        1.0
                    };
                    for c in 0..3 {
                        let l_in = self.sun_rad[c] * phase * vis + self.sky_amb[c];
                        seg[c] += self.albedo * one_minus * l_in;
                    }
                }
                if self.emit_gain > 0.0 {
                    let temp = self.temperature_at(p);
                    if temp > 0.0 {
                        let t_eff = temp * self.beta;
                        let t2 = t_eff * t_eff;
                        let inten = if t2.is_finite() {
                            t2 / (1.0 + 0.25 * t2)
                        } else {
                            4.0
                        };
                        let col = blackbody_color(t_eff);
                        let coeff = if sigma_e > 1e-5 {
                            one_minus / sigma_e
                        } else {
                            hstep
                        };
                        let e_amt = self.emit_gain * inten * d * coeff;
                        if e_amt.is_finite() {
                            for c in 0..3 {
                                seg[c] += col[c] * e_amt;
                            }
                        }
                    }
                }
                if fire_sample.emission > 0.0 {
                    // Chama M7: integra emissão ao longo do segmento com auto-absorção aproximada
                    // por `sigma_eff·combustível`; se `sigma_eff` for zero, usa integração óptica
                    // fina `emissão·h`. Só aparece com fogo habilitado.
                    let sigma_f = self.sigma_eff * fire_sample.fuel.max(0.0);
                    let seg_factor = if sigma_f > 1e-5 {
                        let x = -sigma_f * hstep;
                        let om = if x.is_finite() {
                            (1.0 - x.exp()).clamp(0.0, 1.0)
                        } else {
                            1.0
                        };
                        om / sigma_f
                    } else {
                        hstep
                    };
                    let flux = fire_sample.emission * seg_factor;
                    if flux.is_finite() && flux > 0.0 {
                        let flux = flux.min(1e4);
                        for c in 0..3 {
                            seg[c] += fire_sample.color[c] * flux;
                        }
                    }
                    if sigma_f > 1e-6 {
                        let x = -sigma_f * hstep;
                        let ft = if x.is_finite() {
                            x.exp().clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        if ft.is_finite() {
                            fire_trans = ft;
                        }
                    }
                }
            }
            for c in 0..3 {
                if seg[c].is_finite() {
                    rgb[c] += trans * seg[c].max(0.0);
                }
            }
            let w_op = trans * one_minus;
            if w_op.is_finite() && w_op > 0.0 {
                depth_acc += w_op * (t + 0.5 * hstep);
                wdepth += w_op;
            }
            trans *= t_seg;
            if fire_sample.emission > 0.0 {
                trans *= fire_trans;
            }
            if !trans.is_finite() {
                trans = 0.0;
            }
            if trans < TRANSMITTANCE_EPS {
                break;
            }
        }
        let alpha = (1.0 - trans).clamp(0.0, 1.0);
        let depth = if wdepth > 1e-6 && depth_acc.is_finite() {
            (depth_acc / wdepth).max(0.0)
        } else {
            0.0
        };
        for c in 0..3 {
            rgb[c] = if rgb[c].is_finite() {
                rgb[c].max(0.0)
            } else {
                0.0
            };
        }
        (rgb, alpha, depth)
    }
}

/// Renderiza um quadro de fumaça (`SmokeFrame`) por ray marching CPU (M4).
///
/// - **Câmera**: usa [`crate::render::Camera`] (mesmo mapeamento de pixels de `render::render`).
/// - **Luz**: com `shot = Some(&Shot)`, o sol e o céu vêm do `Shot` (direção/calibração
///   idênticas às de `render.rs`; `SkyModel` para o ambiente). Com `shot = None`, usa
///   `opts.sun_dir`, `opts.sun_color` e `opts.sky_ambient`.
/// - **Volume**: densidade/temperatura do `frame` amostradas trilinearmente na caixa
///   `config.origin..origin+size` (dimensões `config.nx/ny/nz`); fora da caixa é vácuo.
/// - **Determinismo**: o jitter de pixel/passo e o offset do ruído vêm de `opts.seed`,
///   `frame.frame`/`frame.time` e do hash `splitmix64`; o paralelismo é por linhas com `rayon`
///   e não altera o resultado.
/// - **Fogo (M7)**: quando `config.fire.enabled`, `frame.fuel`/`frame.burn` alimentam uma
///   emissão de chama extra (aproximação de corpo negro escalada por `fire_emission`/
///   `fire_glow`; ver [`FireConfig`] e a doc do módulo): sem combustível, abaixo da
///   ignição ou com `burn_rate <= 0` não há contribuição; com fogo desligado o render é
///   idêntico ao M4 clássico (as opções de fogo são ignoradas). A chama também contribui
///   com uma auto-absorção aproximada `σ_eff·combustível` na opacidade.
/// - **Erros**: [`SmokeError::InvalidConfig`] para `opts`/`config` inválidos e
///   [`SmokeError::InvalidCache`] se os vetores do frame não casarem com a grade da config
///   (`fuel`/`burn` vazios são aceitos como zero; se presentes, precisam ter `nx·ny·nz`).
pub fn render_volume(
    frame: &SmokeFrame,
    config: &SmokeConfig,
    camera: &Camera,
    opts: &VolumeRenderOpts,
    shot: Option<&Shot>,
) -> Result<VolumeImage, SmokeError> {
    config.validate()?;
    let sun_dir_opts = validate_volume_opts(opts)?;
    let g = Grid::from_config(config);
    let cells = g.cells();
    if frame.density.len() != cells || frame.temperature.len() != cells {
        return Err(SmokeError::InvalidCache(format!(
            "frame {} tem {}×densidade e {}×temperatura, esperado {cells} células ({nx}×{ny}×{nz})",
            frame.frame,
            frame.density.len(),
            frame.temperature.len(),
            nx = g.nx,
            ny = g.ny,
            nz = g.nz
        )));
    }
    if (!frame.fuel.is_empty() && frame.fuel.len() != cells)
        || (!frame.burn.is_empty() && frame.burn.len() != cells)
    {
        return Err(SmokeError::InvalidCache(format!(
            "frame {} tem {}×combustível e {}×queima, esperado 0 ou {cells} células ({nx}×{ny}×{nz})",
            frame.frame,
            frame.fuel.len(),
            frame.burn.len(),
            nx = g.nx,
            ny = g.ny,
            nz = g.nz
        )));
    }
    let (sun_dir, sun_rad, sky_amb, sun_enabled) = match shot {
        Some(sh) => lighting_from_shot(sh),
        None => {
            let lum = opts.sun_color[0] + opts.sun_color[1] + opts.sun_color[2];
            (sun_dir_opts, opts.sun_color, opts.sky_ambient, lum > 0.0)
        }
    };
    let cell_min = g.dx.min(g.dy).min(g.dz).max(1e-6);
    let noise_off = [
        seed_offset(opts.seed, 0x0A11) + frame.frame as f32 * 0.11,
        seed_offset(opts.seed, 0x0B22) + frame.time * 0.17,
        seed_offset(opts.seed, 0x0C33) + frame.frame as f32 * 0.37,
    ];
    let bmin = [g.ox, g.oy, g.oz];
    let bmax = [
        g.ox + g.nx as f32 * g.dx,
        g.oy + g.ny as f32 * g.dy,
        g.oz + g.nz as f32 * g.dz,
    ];
    let sampler = RenderSampler {
        nx: g.nx,
        ny: g.ny,
        nz: g.nz,
        dx: g.dx,
        dy: g.dy,
        dz: g.dz,
        ox: g.ox,
        oy: g.oy,
        oz: g.oz,
        sx: (bmax[0] - bmin[0]).max(1e-6),
        sy: (bmax[1] - bmin[1]).max(1e-6),
        sz: (bmax[2] - bmin[2]).max(1e-6),
        bmin,
        bmax,
        density: &frame.density,
        temperature: &frame.temperature,
        fuel: if frame.fuel.len() == cells {
            Some(&frame.fuel[..])
        } else {
            None
        },
        burn: if frame.burn.len() == cells {
            Some(&frame.burn[..])
        } else {
            None
        },
        fire: if config.fire.enabled {
            Some(config.fire)
        } else {
            None
        },
        fire_gain: opts.fire_emission * opts.fire_glow,
        sigma_eff: if opts.steam_style {
            1.0
        } else {
            opts.sigma * opts.alpha
        },
        albedo: opts.albedo,
        erode: opts.erode,
        noise_scale: opts.noise_scale,
        noise_strength: opts.noise_strength,
        noise_off,
        emit_gain: opts.emission * opts.glow,
        beta: opts.beta,
        phase_g: opts.phase_g,
        sun_dir,
        sun_rad,
        sun_enabled,
        sky_amb,
        sun_shadow: opts.sun_shadow,
        shadow_steps: opts.shadow_steps,
        cell_min,
        step_len: cell_min * opts.step,
        max_steps: opts.max_steps,
        steam_style: opts.steam_style,
        steam_glow: opts.steam_glow,
        steam_density_user: opts.steam_density_user,
        steam_scale: opts.steam_scale,
        steam_frame: frame.frame as f32,
        density_noise: DensityNoiseParams::from_config(config, frame.frame, frame.time),
    };
    let w = opts.width;
    let h = opts.height;
    let n = w * h;
    let mut rgb = vec![[0.0f32; 3]; n];
    let mut alpha = vec![0.0f32; n];
    let mut depth = vec![0.0f32; n];
    let inv_spp = 1.0 / opts.spp as f32;
    rgb.par_chunks_mut(w)
        .zip(alpha.par_chunks_mut(w))
        .zip(depth.par_chunks_mut(w))
        .enumerate()
        .for_each(|(y, ((rrow, arow), drow))| {
            for x in 0..w {
                let mut acc_rgb = [0.0f32; 3];
                let mut acc_a = 0.0f32;
                let mut acc_d = 0.0f32;
                for s in 0..opts.spp {
                    let jx = volume_hash01(opts.seed, 0x5101, x as u32, y as u32, s) - 0.5;
                    let jy = volume_hash01(opts.seed, 0x5202, x as u32, y as u32, s) - 0.5;
                    let jt = volume_hash01(opts.seed, 0x5303, x as u32, y as u32, s);
                    let (srgb, sa, sd) = sampler.render_sample(
                        camera,
                        x as f32,
                        y as f32,
                        w as f32,
                        h as f32,
                        [jx, jy],
                        jt,
                    );
                    for c in 0..3 {
                        if srgb[c].is_finite() {
                            acc_rgb[c] += srgb[c].max(0.0);
                        }
                    }
                    if sa.is_finite() {
                        acc_a += sa.clamp(0.0, 1.0);
                    }
                    if sd.is_finite() {
                        acc_d += sd.max(0.0);
                    }
                }
                rrow[x] = [
                    acc_rgb[0] * inv_spp,
                    acc_rgb[1] * inv_spp,
                    acc_rgb[2] * inv_spp,
                ];
                arow[x] = (acc_a * inv_spp).clamp(0.0, 1.0);
                drow[x] = (acc_d * inv_spp).max(0.0);
            }
        });
    Ok(VolumeImage {
        w,
        h,
        rgb,
        alpha,
        depth,
    })
}

// ================================================================== bake/preview (M5)

/// Orquestra o bake de uma sequência de quadros num cache `.tsteam` (M5), determinístico.
///
/// Cria um [`SmokeSim`] novo com `config`, avança com passos `dt = 1/fps` até cada quadro de
/// `frames` (ordenados e deduplicados em ordem crescente; `frame = 0` captura o estado inicial)
/// e chama [`SmokeSim::snapshot`]/[`SmokeCache::capture`]. `progress(feitos, total)` é chamado
/// com `(0, total)` no início, após cada quadro capturado e `(0, 0)` para lista vazia.
///
/// `cancel` é consultado antes de cada passo e de cada captura; se estiver `true`, a função
/// devolve [`SmokeError::Cancelled`] sem cache parcial (nada é gravado em disco). A mesma
/// `config` + `frames` + `fps` produz bytes idênticos (sem relógio/`rand` global).
pub fn bake_frames(
    config: &SmokeConfig,
    frames: &[u32],
    fps: f32,
    progress: &(dyn Fn(u32, u32) + Sync),
    cancel: &AtomicBool,
) -> Result<SmokeCache, SmokeError> {
    config.validate()?;
    if !fps.is_finite() || fps <= 0.0 {
        return Err(SmokeError::InvalidConfig(format!(
            "bake_frames: fps precisa ser finito e > 0 (recebido {fps})"
        )));
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(SmokeError::Cancelled);
    }
    let mut alvos: Vec<u32> = frames.to_vec();
    alvos.sort_unstable();
    alvos.dedup();
    let mut sim = SmokeSim::new(config.clone())?;
    let mut cache = SmokeCache::new(&sim);
    if alvos.is_empty() {
        progress(0, 0);
        return Ok(cache);
    }
    let total = alvos.len() as u32;
    let dt = 1.0 / fps;
    progress(0, total);
    for (i, &f) in alvos.iter().enumerate() {
        while sim.frame() < f {
            if cancel.load(Ordering::Relaxed) {
                return Err(SmokeError::Cancelled);
            }
            let prox = sim.frame().saturating_add(1).min(f);
            sim.advance_to(prox, dt)?;
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(SmokeError::Cancelled);
        }
        cache.capture(&sim, f)?;
        progress((i + 1) as u32, total);
    }
    Ok(cache)
}

// ================================================================== testes

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn dt() -> f32 {
        1.0 / 24.0
    }

    /// Domínio pequeno e rápido (24×16×16) com emissor perto do centro.
    fn cfg_teste() -> SmokeConfig {
        let mut c = SmokeConfig::village(0).expect("preset 0");
        c.origin = [0.0, 0.0, 0.0];
        c.size = [6.0, 4.0, 4.0];
        c.nx = 24;
        c.ny = 16;
        c.nz = 16;
        c.emitter.center = [1.2, 2.0, 0.9];
        c.emitter.radius = 0.7;
        c.emitter.flatten = 0.35;
        c.emitter.velocity = [0.0, 0.0, 3.0];
        c.emitter.boil_scale = 0.5;
        c.wind = [0.0, 0.0, 0.0];
        c.wind_variation = 0.0;
        c.turbulence = 0.0;
        c.vorticity = 0.0;
        c.boundaries = Boundaries::open();
        c.pressure_tol = 1e-3;
        c.pressure_max_iter = 80;
        c
    }

    fn tudo_finito(sim: &SmokeSim) -> bool {
        let f = sim.fields();
        [f.u, f.v, f.w, f.density, f.temperature, f.fuel, f.burn]
            .iter()
            .all(|arr| arr.iter().all(|v| v.is_finite()))
    }

    fn campos_bits_iguais(a: &SmokeSim, b: &SmokeSim) -> bool {
        let fa = a.fields();
        let fb = b.fields();
        [
            (fa.u, fb.u),
            (fa.v, fb.v),
            (fa.w, fb.w),
            (fa.density, fb.density),
            (fa.temperature, fb.temperature),
            (fa.fuel, fb.fuel),
            (fa.burn, fb.burn),
        ]
        .iter()
        .all(|(x, y)| {
            x.len() == y.len()
                && x.iter()
                    .zip(y.iter())
                    .all(|(p, q)| p.to_bits() == q.to_bits())
        })
    }

    fn temp_path(nome: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!(
            "cinematica_smoke_test_{}_{}.tsteam",
            std::process::id(),
            nome
        ));
        p
    }

    fn preencher_blob(sim: &mut SmokeSim, centro: [f32; 3], sigma: f32, temp: f32) {
        let g = sim.grid;
        for i in 0..g.nx {
            for j in 0..g.ny {
                for k in 0..g.nz {
                    let p = g.cell_center(i, j, k);
                    let r2 = ((p[0] - centro[0]).powi(2)
                        + (p[1] - centro[1]).powi(2)
                        + (p[2] - centro[2]).powi(2))
                        / (sigma * sigma);
                    let d = (-r2).exp();
                    let c = g.ci(i, j, k);
                    sim.density[c] = d;
                    sim.temperature[c] = d * temp;
                }
            }
        }
    }

    fn enstrofia(sim: &SmokeSim) -> f64 {
        let g = sim.grid;
        let (uc, vc, wc) = cell_velocities(&g, &sim.u, &sim.v, &sim.w);
        let (wx, wy, wz) = curl_components(&g, &uc, &vc, &wc);
        let mut total = 0.0f64;
        for c in 0..g.cells() {
            total += (wx[c] * wx[c] + wy[c] * wy[c] + wz[c] * wz[c]) as f64;
        }
        total
    }

    // ---------------------------------------------------------------- configuração

    #[test]
    fn presets_village_e_defaults() {
        let c0 = SmokeConfig::village(0).unwrap();
        assert_eq!(c0, SmokeConfig::default());
        assert_eq!(c0.alpha, 0.35);
        assert_eq!(c0.beta, 1.5);
        assert_eq!(c0.vorticity, 0.18);
        assert!(c0.dissolve_smoke);
        assert_eq!(c0.dissolve_speed, 78.0);
        assert!(c0.dissolve_log);
        assert_eq!(c0.noise_scale, 2.0);
        assert_eq!(c0.noise_strength, 1.6);
        assert_eq!(c0.noise_pos_scale, 1.6);
        assert_eq!(c0.noise_time_anim, 0.25);
        assert_eq!(c0.seed, 3);
        assert_eq!(c0.boundaries, Boundaries::open());
        assert_eq!(c0.cfl_condition, 4.0);
        assert_eq!(c0.max_substeps, 4);
        assert_eq!(c0.size, [16.0, 11.0, 18.0]);
        assert_eq!(c0.origin, [-2.6, -5.5, -0.3]);
        assert_eq!(c0.emitter.center, [0.0, 0.0, 0.35]);
        assert_eq!(c0.emitter.radius, 1.25);
        assert_eq!(c0.emitter.flatten, 0.25);
        assert_eq!(c0.emitter.density, 1.0);
        assert_eq!(c0.emitter.temperature, 1.6);
        assert_eq!(c0.emitter.velocity, [0.0, 0.0, 4.2]);
        assert_eq!(c0.emitter.flicker, 0.5);
        assert_eq!(c0.emitter.boil_scale, 1.25 * 0.75);
        let w0 = (c0.wind[0] * c0.wind[0] + c0.wind[2] * c0.wind[2]).sqrt();
        assert!((w0 - 0.62 * 3.0).abs() < 1e-5);
        assert!(
            (c0.wind[2] / c0.wind[0] - (84.0f32.to_radians().cos() / 84.0f32.to_radians().sin()))
                .abs()
                < 1e-5
        );

        let c1 = SmokeConfig::village(1).unwrap();
        assert_eq!(c1.size, [13.0, 9.0, 15.0]);
        assert_eq!(c1.origin, [-2.6, -4.5, -0.3]);
        assert_eq!(c1.emitter.radius, 0.62);
        assert_eq!(c1.emitter.velocity, [0.0, 0.0, 5.0]);
        assert_eq!(c1.emitter.flicker, 0.7);
        assert_eq!(c1.seed, 11);
        assert_eq!(c1.emitter.boil_scale, 0.62 * 0.75);

        let c2 = SmokeConfig::village(2).unwrap();
        assert_eq!(c2.size, [17.0, 11.0, 14.0]);
        assert_eq!(c2.emitter.radius, 1.6);
        assert_eq!(c2.emitter.velocity, [0.0, 0.0, 2.6]);
        assert_eq!(c2.emitter.flicker, 0.55);
        assert_eq!(c2.seed, 29);

        assert!(SmokeConfig::village(3).is_none());
        assert!(c0.validate().is_ok());
    }

    #[test]
    fn parametros_invalidos_retornam_erro() {
        let mut c = cfg_teste();
        c.nx = 0;
        match SmokeSim::new(c) {
            Err(SmokeError::InvalidConfig(m)) => assert!(m.contains("nx")),
            other => panic!("esperava InvalidConfig, veio {other:?}"),
        }

        let mut c = cfg_teste();
        c.size[2] = 0.0;
        match SmokeSim::new(c) {
            Err(SmokeError::InvalidConfig(m)) => assert!(m.contains("size[2]")),
            other => panic!("esperava InvalidConfig, veio {other:?}"),
        }

        let mut c = cfg_teste();
        c.emitter.radius = -1.0;
        assert!(matches!(
            SmokeSim::new(c),
            Err(SmokeError::InvalidConfig(_))
        ));

        let mut c = cfg_teste();
        c.pressure_tol = 0.0;
        assert!(matches!(
            SmokeSim::new(c),
            Err(SmokeError::InvalidConfig(_))
        ));

        let mut c = cfg_teste();
        c.max_substeps = 0;
        assert!(matches!(
            SmokeSim::new(c),
            Err(SmokeError::InvalidConfig(_))
        ));

        let mut c = cfg_teste();
        c.alpha = f32::NAN;
        assert!(matches!(
            SmokeSim::new(c),
            Err(SmokeError::InvalidConfig(_))
        ));

        let mut sim = SmokeSim::new(cfg_teste()).unwrap();
        assert!(matches!(sim.step(-dt()), Err(SmokeError::InvalidDt(_))));
        assert!(matches!(sim.step(0.0), Err(SmokeError::InvalidDt(_))));
        assert!(matches!(sim.step(f32::NAN), Err(SmokeError::InvalidDt(_))));
        assert!(matches!(
            sim.step(f32::INFINITY),
            Err(SmokeError::InvalidDt(_))
        ));
        assert_eq!(sim.frame(), 0);
        assert!(matches!(
            sim.advance_to(3, -1.0),
            Err(SmokeError::InvalidDt(_))
        ));
        assert_eq!(sim.frame(), 0);

        let avancou = sim.advance_to(2, dt()).unwrap();
        assert_eq!(avancou, 2);
        assert_eq!(sim.frame(), 2);
        assert_eq!(sim.advance_to(1, dt()).unwrap(), 0);
        assert_eq!(sim.frame(), 2);
    }

    // ---------------------------------------------------------------- M1/M2: solver

    #[test]
    fn passo_sem_nan_inf_e_cfl() {
        let mut sim = SmokeSim::new(cfg_teste()).unwrap();
        let rep = sim.step(dt()).unwrap();
        assert_eq!(rep.frame, 1);
        assert!(rep.substeps >= 1);
        assert!(rep.cfl.is_finite());
        assert!(rep.pressure_iterations > 0);
        assert!(rep.pressure_residual.is_finite());
        assert!(tudo_finito(&sim));
        let st = sim.stats();
        assert!(st.mass > 0.0 && st.mass.is_finite());
        assert!(st.kinetic_energy.is_finite());
        assert!(st.energy.is_finite());

        // dt grande força o teto de subpassos e ainda termina finito.
        let rep2 = sim.step(2.0).unwrap();
        assert_eq!(rep2.substeps, 4);
        assert!(tudo_finito(&sim));
        let st2 = sim.stats();
        assert!(st2.mass.is_finite() && st2.energy.is_finite());
        assert!(st2.rms_divergence.is_finite());
    }

    #[test]
    fn emissor_aumenta_massa_no_centro() {
        let cfg = cfg_teste();
        let mut sim = SmokeSim::new(cfg.clone()).unwrap();
        assert_eq!(sim.mass(), 0.0);
        assert!(sim.centroid().is_none());
        assert_eq!(sim.sample_density(1.2, 2.0, 0.9), 0.0);

        sim.step(dt()).unwrap();
        let m1 = sim.mass();
        assert!(m1 > 0.0, "emissor deveria criar massa");
        let c = sim.centroid().unwrap();
        assert!((c[0] - cfg.emitter.center[0]).abs() < cfg.emitter.radius);
        assert!((c[1] - cfg.emitter.center[1]).abs() < cfg.emitter.radius);
        assert!((c[2] - cfg.emitter.center[2]).abs() < 0.8);

        // Máximo dentro do elipsoide é claramente positivo (mesmo com ruído boiling).
        let g = sim.grid;
        let mut max_dentro = 0.0f32;
        let mut max_temp = 0.0f32;
        for i in 0..g.nx {
            for j in 0..g.ny {
                for k in 0..g.nz {
                    let p = g.cell_center(i, j, k);
                    let ex = (p[0] - cfg.emitter.center[0]) / cfg.emitter.radius;
                    let ey = (p[1] - cfg.emitter.center[1]) / cfg.emitter.radius;
                    let ez =
                        (p[2] - cfg.emitter.center[2]) / (cfg.emitter.radius * cfg.emitter.flatten);
                    if ex * ex + ey * ey + ez * ez <= 1.5 {
                        let ci = g.ci(i, j, k);
                        max_dentro = max_dentro.max(sim.density[ci]);
                        max_temp = max_temp.max(sim.temperature[ci]);
                    }
                }
            }
        }
        assert!(max_dentro > 0.1);
        assert!(max_temp > 0.1);

        sim.step(dt()).unwrap();
        assert!(sim.mass() > m1, "massa deve crescer enquanto emite");
    }

    #[test]
    fn emissor_uniforme_e_ruido_boiling() {
        // Sem ruído: injeção homogênea dentro do elipsoide.
        let mut cfg_uniforme = cfg_teste();
        cfg_uniforme.noise_strength = 0.0;
        cfg_uniforme.emitter.stiffness = 1e6;
        cfg_uniforme.emitter.velocity_stiffness = 0.0;
        cfg_uniforme.emitter.velocity = [0.0, 0.0, 0.0];
        sem_empuxo(&mut cfg_uniforme);
        let mut uni = SmokeSim::new(cfg_uniforme).unwrap();
        uni.step(dt()).unwrap();

        // Com ruído boiling padrão (1.6): injeção heterogênea.
        let mut cfg_ruido = cfg_teste();
        cfg_ruido.emitter.stiffness = 1e6;
        cfg_ruido.emitter.velocity_stiffness = 0.0;
        cfg_ruido.emitter.velocity = [0.0, 0.0, 0.0];
        sem_empuxo(&mut cfg_ruido);
        let mut rui = SmokeSim::new(cfg_ruido.clone()).unwrap();
        rui.step(dt()).unwrap();

        let g = uni.grid;
        let mut vals_uni = Vec::new();
        let mut vals_rui = Vec::new();
        for i in 0..g.nx {
            for j in 0..g.ny {
                for k in 0..g.nz {
                    let c = g.ci(i, j, k);
                    if uni.density[c] > 1e-6 {
                        vals_uni.push(uni.density[c]);
                        vals_rui.push(rui.density[c]);
                    }
                }
            }
        }
        assert!(!vals_uni.is_empty());
        let media = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        let variancia = |v: &[f32]| {
            let m = media(v);
            v.iter().map(|x| (x - m) * (x - m)).sum::<f32>() / v.len() as f32
        };
        let v_uni = variancia(&vals_uni);
        let v_rui = variancia(&vals_rui);
        assert!(
            v_uni < 1e-6,
            "emissão uniforme deveria ser homogênea: {v_uni}"
        );
        assert!(
            v_rui > 1e-4,
            "ruído boiling deveria heterogeneizar a emissão: {v_rui}"
        );
        assert!(uni.mass() > 0.0 && rui.mass() > 0.0);
    }

    #[test]
    fn projecao_reduz_divergencia() {
        let mut cfg = cfg_teste();
        cfg.boundaries = Boundaries::closed();
        cfg.emitter.enabled = false;
        cfg.pressure_tol = 1e-8;
        cfg.pressure_max_iter = 400;
        let mut sim = SmokeSim::new(cfg).unwrap();
        let g = sim.grid;
        // Campo só em u com du/dx ≠ 0 e u=0 nas paredes x (compatível com domínio fechado).
        for i in 0..=g.nx {
            let val = 0.005 * i as f32 * (g.nx as f32 - i as f32);
            for j in 0..g.ny {
                for k in 0..g.nz {
                    sim.u[g.ui(i, j, k)] = val;
                }
            }
        }
        let antes = sim.rms_divergence();
        assert!(
            antes > 1e-4,
            "divergência inicial deveria ser mensurável: {antes}"
        );
        let info = sim.project_velocity().unwrap();
        assert!(info.rms_divergence_before > 1e-4);
        assert!(
            info.rms_divergence_after < info.rms_divergence_before * 0.01,
            "projeção deveria reduzir divergência em >= 100x: antes {} depois {} ({info:?})",
            info.rms_divergence_before,
            info.rms_divergence_after
        );
        assert!(
            info.rms_divergence_after < 1e-4,
            "divergência residual alta: {info:?}"
        );
        assert!(info.iterations > 0 && info.iterations <= 400);
        assert!(
            info.residual <= 1e-6,
            "resíduo CG: {} ({info:?})",
            info.residual
        );
        assert!(sim.rms_divergence() < 1e-4);
        assert!(tudo_finito(&sim));

        // Mesma coisa com todas as fronteiras abertas.
        let mut cfg = cfg_teste();
        cfg.boundaries = Boundaries::open();
        cfg.emitter.enabled = false;
        cfg.pressure_tol = 1e-8;
        cfg.pressure_max_iter = 400;
        let mut sim = SmokeSim::new(cfg).unwrap();
        let g = sim.grid;
        for i in 0..=g.nx {
            let val = (i as f32 / g.nx as f32).sin() * 0.8 + 0.2 * i as f32 / g.nx as f32;
            for j in 0..g.ny {
                for k in 0..g.nz {
                    sim.u[g.ui(i, j, k)] = val;
                }
            }
        }
        let info = sim.project_velocity().unwrap();
        assert!(info.rms_divergence_before > 1e-3);
        assert!(info.rms_divergence_after < info.rms_divergence_before * 0.01);
        assert!(tudo_finito(&sim));
    }

    #[test]
    fn adveccao_estavel_e_conserva_aproximadamente() {
        // Campo de vórtices celulares divergence-free e com velocidade normal nula nas paredes.
        let mut base = cfg_teste();
        base.emitter.enabled = false;
        base.alpha = 0.0;
        base.beta = 0.0;
        base.vorticity = 0.0;
        base.wind = [0.0; 3];
        base.turbulence = 0.0;
        base.dissolve_smoke = false;
        base.cooling = 0.0;
        base.boundaries = Boundaries::closed();
        base.pressure_tol = 1e-6;
        base.pressure_max_iter = 200;

        let mut resultados = Vec::new();
        for scheme in [Advection::SemiLagrangian, Advection::MacCormack] {
            let mut cfg = base.clone();
            cfg.advection = scheme;
            let mut sim = SmokeSim::new(cfg).unwrap();
            let g = sim.grid;
            // Função corrente discreta nos vértices: ψ = 0 nas paredes ⇒ fluxo divergence-free
            // exato no discreto e com velocidade normal nula nas paredes fechadas.
            let amp = 2.0f32;
            let psi = |i: usize, j: usize| -> f32 {
                let fx = (std::f32::consts::PI * i as f32 / g.nx as f32).sin();
                let fy = (std::f32::consts::PI * j as f32 / g.ny as f32).sin();
                amp * fx * fy
            };
            for i in 0..=g.nx {
                for j in 0..g.ny {
                    let val = (psi(i, j + 1) - psi(i, j)) / g.dy;
                    for k in 0..g.nz {
                        sim.u[g.ui(i, j, k)] = val;
                    }
                }
            }
            for i in 0..g.nx {
                for j in 0..=g.ny {
                    let val = -(psi(i + 1, j) - psi(i, j)) / g.dx;
                    for k in 0..g.nz {
                        sim.v[g.vi(i, j, k)] = val;
                    }
                }
            }
            let info_pos = sim.project_velocity().unwrap();
            assert!(
                info_pos.rms_divergence_before < 1e-5,
                "campo de streamfunction deveria ser quase livre de divergência: {info_pos:?}"
            );
            preencher_blob(&mut sim, [2.2, 1.0, 2.0], 0.55, 0.0);
            let massa0 = sim.mass();
            let max0 = sim.stats().max_density;
            let c0 = sim.centroid().unwrap();
            sim.advance_to(10, dt()).unwrap();
            assert!(tudo_finito(&sim), "advecção gerou NaN/Inf ({scheme:?})");
            let massa1 = sim.mass();
            let st = sim.stats();
            let c1 = sim.centroid().unwrap();
            assert!(massa1 > 0.0);
            assert!(
                (massa1 - massa0).abs() / massa0 < 0.10,
                "massa deveria variar pouco ({scheme:?}): {massa0} -> {massa1}"
            );
            assert!(
                st.max_density <= max0 * 1.2,
                "limitador deveria evitar overshoot ({scheme:?}): {max0} -> {}",
                st.max_density
            );
            let desloc = ((c1[0] - c0[0]).powi(2) + (c1[1] - c0[1]).powi(2)).sqrt();
            assert!(
                desloc > 0.05,
                "advecção deveria mover o blob ({scheme:?}): {desloc}"
            );
            assert!(st.rms_divergence < 1e-2);
            resultados.push((massa1, st.max_density));
        }
        // MacCormack preserva melhor o pico que o semi-Lagrangiano puro.
        assert!(
            resultados[1].1 >= resultados[0].1 * 0.98,
            "MacCormack deveria preservar ao menos o pico do SL: {:?}",
            resultados
        );
    }

    #[test]
    fn empuxo_produz_movimento_ascendente() {
        let mut cfg = cfg_teste();
        cfg.emitter.enabled = false;
        cfg.wind = [0.0; 3];
        cfg.turbulence = 0.0;
        cfg.vorticity = 0.0;
        cfg.dissolve_smoke = false;
        cfg.cooling = 0.0;
        cfg.boundaries = Boundaries::closed();
        cfg.pressure_tol = 1e-4;
        cfg.pressure_max_iter = 120;
        let mut sim = SmokeSim::new(cfg).unwrap();
        let g = sim.grid;
        for i in 0..g.nx {
            for j in 0..g.ny {
                for k in 0..g.nz {
                    let p = g.cell_center(i, j, k);
                    if (2.3..=3.7).contains(&p[0])
                        && (1.3..=2.7).contains(&p[1])
                        && (1.2..=2.2).contains(&p[2])
                    {
                        let c = g.ci(i, j, k);
                        sim.density[c] = 1.0;
                        sim.temperature[c] = 1.5;
                    }
                }
            }
        }
        let z0 = sim.centroid().unwrap()[2];
        sim.advance_to(6, dt()).unwrap();
        assert!(tudo_finito(&sim));
        let st = sim.stats();
        assert!(st.kinetic_energy > 0.0);
        assert!(
            st.thermal_energy > 0.0,
            "temperatura deveria permanecer positiva sem resfriamento"
        );
        let z1 = sim.centroid().unwrap()[2];
        assert!(
            z1 > z0 + 0.005,
            "empuxo deveria subir o centroide: {z0} -> {z1}"
        );
        // Velocidade vertical média positiva.
        let mut soma = 0.0f64;
        let mut cnt = 0.0f64;
        for i in 0..g.nx {
            for j in 0..g.ny {
                for k in 1..g.nz {
                    soma += sim.w[g.wi(i, j, k)] as f64;
                    cnt += 1.0;
                }
            }
        }
        assert!(soma / cnt > 0.0, "média de w deveria ser ascendente");
        assert!(st.rms_divergence < 1e-2);
    }

    #[test]
    fn dissolve_reduz_massa_e_resfria() {
        let mut cfg = cfg_teste();
        cfg.emitter.enabled = false;
        cfg.alpha = 0.0;
        cfg.beta = 0.0;
        cfg.wind = [0.0; 3];
        cfg.turbulence = 0.0;
        cfg.vorticity = 0.0;
        cfg.cooling = 0.0;
        cfg.dissolve_smoke = false;
        cfg.boundaries = Boundaries::closed();
        cfg.pressure_tol = 1e-4;
        cfg.pressure_max_iter = 100;

        let mut base = SmokeSim::new(cfg.clone()).unwrap();
        preencher_blob(&mut base, [3.0, 2.0, 2.0], 0.6, 1.2);
        let massa0 = base.mass();
        let temp0 = base.stats().thermal_energy;

        let mut sem_dissolve = base.clone();
        sem_dissolve.advance_to(6, dt()).unwrap();
        let massa_sem = sem_dissolve.mass();

        let mut com_dissolve = base.clone();
        com_dissolve.config.dissolve_smoke = true;
        com_dissolve.config.dissolve_speed = 12.0; // tau = 0.5 s
        com_dissolve.config.dissolve_log = true;
        com_dissolve.advance_to(6, dt()).unwrap();
        let massa_com = com_dissolve.mass();
        assert!(massa_com > 0.0);
        assert!(
            massa_com < massa_sem * 0.85,
            "dissolve deveria reduzir a massa: sem={massa_sem} com={massa_com} (inicial {massa0})"
        );
        assert!(tudo_finito(&com_dissolve));

        let mut linear = base.clone();
        linear.config.dissolve_smoke = true;
        linear.config.dissolve_speed = 12.0;
        linear.config.dissolve_log = false;
        linear.advance_to(6, dt()).unwrap();
        assert!(linear.mass() < massa_sem * 0.85);
        assert!(tudo_finito(&linear));

        // Resfriamento reduz a energia térmica.
        let mut esfriando = base.clone();
        esfriando.config.cooling = 2.0;
        esfriando.advance_to(6, dt()).unwrap();
        assert!(esfriando.stats().thermal_energy < temp0 * 0.9);
    }

    #[test]
    fn vorticidade_confinamento_reforca_rotacao() {
        let mut cfg = cfg_teste();
        cfg.emitter.enabled = false;
        cfg.alpha = 0.0;
        cfg.beta = 0.0;
        cfg.wind = [0.0; 3];
        cfg.turbulence = 0.0;
        cfg.dissolve_smoke = false;
        cfg.cooling = 0.0;
        cfg.boundaries = Boundaries::closed();
        cfg.pressure_tol = 1e-5;
        cfg.pressure_max_iter = 150;

        let mut base = SmokeSim::new(cfg.clone()).unwrap();
        let g = base.grid;
        // Vórtice gaussiano decaracterizado (|ω| tem gradiente → confinamento age).
        let (cx, cy, sigma, omega) = (3.0f32, 2.0f32, 1.1f32, 1.2f32);
        for i in 0..=g.nx {
            let x = i as f32 * g.dx;
            for j in 0..g.ny {
                let y = (j as f32 + 0.5) * g.dy;
                let r2 = ((x - cx).powi(2) + (y - cy).powi(2)) / (sigma * sigma);
                let val = -omega * (y - cy) * (-0.5 * r2).exp();
                for k in 0..g.nz {
                    let mut v = val;
                    if i == 0 || i == g.nx {
                        v = 0.0; // parede fechada
                    }
                    base.u[g.ui(i, j, k)] = v;
                }
            }
        }
        for i in 0..g.nx {
            let x = (i as f32 + 0.5) * g.dx;
            for j in 0..=g.ny {
                let y = j as f32 * g.dy;
                let r2 = ((x - cx).powi(2) + (y - cy).powi(2)) / (sigma * sigma);
                let val = omega * (x - cx) * (-0.5 * r2).exp();
                for k in 0..g.nz {
                    let mut v = val;
                    if j == 0 || j == g.ny {
                        v = 0.0;
                    }
                    base.v[g.vi(i, j, k)] = v;
                }
            }
        }

        let mut sem = base.clone();
        sem.config.vorticity = 0.0;
        let mut com = base.clone();
        com.config.vorticity = 2.0;
        let enst0 = enstrofia(&base);
        assert!(enst0 > 0.0);
        let _ = sem.step(dt()).unwrap();
        let _ = com.step(dt()).unwrap();
        let e_sem = enstrofia(&sem);
        let e_com = enstrofia(&com);
        assert!(tudo_finito(&sem) && tudo_finito(&com));
        assert!(
            e_com > e_sem * 1.001,
            "confinamento deveria reforçar a enstrofia: sem={e_sem} com={e_com} (inicial {enst0})"
        );
    }

    #[test]
    fn vento_e_turbulencia_agem_e_sao_deterministicos() {
        // Vento constante empurra o campo para +X.
        let mut cfg = cfg_teste();
        cfg.emitter.enabled = false;
        cfg.boundaries = Boundaries::open();
        cfg.wind = [1.2, 0.0, 0.0];
        cfg.wind_coupling = 2.0;
        cfg.wind_variation = 0.0;
        cfg.turbulence = 0.0;
        let mut sim = SmokeSim::new(cfg).unwrap();
        sim.advance_to(4, dt()).unwrap();
        let f = sim.fields();
        let media_u: f32 = f.u.iter().sum::<f32>() / f.u.len() as f32;
        assert!(media_u > 0.1, "vento deveria acelerar +X: {media_u}");
        assert!(tudo_finito(&sim));

        // Turbulência sozinha cria movimento rotational (energia cinética > 0) e projeção controla div.
        let mut cfg = cfg_teste();
        cfg.emitter.enabled = false;
        cfg.wind = [0.0; 3];
        cfg.turbulence = 2.0;
        cfg.vorticity = 0.0;
        cfg.boundaries = Boundaries::closed();
        let mut sim = SmokeSim::new(cfg).unwrap();
        let rep = sim.step(dt()).unwrap();
        assert!(rep.pressure_iterations > 0);
        assert!(sim.stats().kinetic_energy > 0.0);
        assert!(sim.rms_divergence() < 1e-2);
        assert!(tudo_finito(&sim));
    }

    #[test]
    fn flicker_boil_e_rajadas_sao_limitados_e_variam() {
        let cfg = SmokeConfig::village(1).unwrap();
        let e = cfg.emitter;
        let mut flickers = Vec::new();
        for frame in 0..40 {
            let f = flicker_factor(&e, cfg.seed, frame);
            assert!((0.12..=1.0).contains(&f), "flicker fora do intervalo: {f}");
            flickers.push(f);
        }
        let min_f = flickers.iter().cloned().fold(f32::INFINITY, f32::min);
        let max_f = flickers.iter().cloned().fold(0.0f32, f32::max);
        assert!(
            (max_f - min_f) > 0.05,
            "flicker deveria variar entre frames: {min_f}..{max_f}"
        );
        // Determinístico: mesma seed/frame ⇒ mesmo valor.
        assert_eq!(
            flicker_factor(&e, cfg.seed, 13),
            flicker_factor(&e, cfg.seed, 13)
        );
        // Sem flicker ⇒ 1.
        let mut e0 = e;
        e0.flicker = 0.0;
        assert_eq!(flicker_factor(&e0, cfg.seed, 5), 1.0);

        let mut gusts = Vec::new();
        for frame in 0..120 {
            let gg = wind_gust(&cfg, frame);
            assert!(
                (0.7..=1.4 + 1e-5).contains(&gg),
                "rajada fora do intervalo: {gg}"
            );
            gusts.push(gg);
        }
        let gmin = gusts.iter().cloned().fold(f32::INFINITY, f32::min);
        let gmax = gusts.iter().cloned().fold(0.0f32, f32::max);
        assert!(
            gmax - gmin > 0.05,
            "rajadas deveriam variar: {gmin}..{gmax}"
        );
        let mut c0 = cfg.clone();
        c0.wind_variation = 0.0;
        assert_eq!(wind_gust(&c0, 17), 1.0);
    }

    #[test]
    fn determinismo_duas_simulacoes_iguais() {
        let mut cfg = cfg_teste();
        cfg.wind = [0.4, -0.1, 0.05];
        cfg.wind_coupling = 0.6;
        cfg.wind_variation = 1.0;
        cfg.turbulence = 1.2;
        cfg.vorticity = 0.18;
        let mut a = SmokeSim::new(cfg.clone()).unwrap();
        let mut b = SmokeSim::new(cfg).unwrap();
        a.advance_to(5, dt()).unwrap();
        b.advance_to(5, dt()).unwrap();
        assert_eq!(a.frame(), 5);
        assert_eq!(b.frame(), 5);
        let fa = a.fields();
        let fb = b.fields();
        for (x, y) in [
            (fa.u, fb.u),
            (fa.v, fb.v),
            (fa.w, fb.w),
            (fa.density, fb.density),
            (fa.temperature, fb.temperature),
        ] {
            assert_eq!(x.len(), y.len());
            assert!(
                x.iter()
                    .zip(y.iter())
                    .all(|(p, q)| p.to_bits() == q.to_bits()),
                "campos deveriam ser idênticos bit a bit"
            );
        }
        assert_eq!(a.stats(), b.stats());
        assert!(tudo_finito(&a));

        let mut ca = SmokeCache::new(&a);
        ca.capture(&a, a.frame()).unwrap();
        let mut cb = SmokeCache::new(&b);
        cb.capture(&b, b.frame()).unwrap();
        assert_eq!(ca.to_bytes().unwrap(), cb.to_bytes().unwrap());
    }

    // ---------------------------------------------------------------- consulta/estatísticas

    #[test]
    fn campos_amostragem_trilinear_e_estatisticas() {
        let cfg = cfg_teste();
        let mut sim = SmokeSim::new(cfg.clone()).unwrap();
        let (bmin, bmax) = sim.bounds();
        assert_eq!(bmin, [0.0, 0.0, 0.0]);
        assert_eq!(bmax, [6.0, 4.0, 4.0]);
        assert_eq!(sim.dims(), [24, 16, 16]);
        assert_eq!(sim.cell_size(), [0.25, 0.25, 0.25]);
        assert_eq!(sim.sample_density(3.0, 2.0, 2.0), 0.0);
        assert_eq!(sim.sample_density(-0.5, 2.0, 2.0), 0.0);
        assert_eq!(sim.sample_density(3.0, 2.0, 9.0), 0.0);
        assert_eq!(sim.sample_velocity(3.0, 2.0, 2.0), [0.0; 3]);

        sim.step(dt()).unwrap();
        let f = sim.fields();
        assert_eq!(f.nx, 24);
        assert_eq!(f.ny, 16);
        assert_eq!(f.nz, 16);
        assert_eq!(f.cell_size(), [0.25, 0.25, 0.25]);
        assert_eq!(f.cell_count(), 24 * 16 * 16);
        assert_eq!(f.bounds(), (bmin, bmax));
        assert_eq!(f.density_at(24, 0, 0), 0.0);
        assert_eq!(f.temperature_at(0, 0, 16), 0.0);
        assert_eq!(f.u_at(25, 0, 0), 0.0);
        assert_eq!(f.v_at(0, 17, 0), 0.0);
        assert_eq!(f.w_at(0, 0, 17), 0.0);
        assert_eq!(f.sample_density(10.0, 0.0, 0.0), 0.0);

        // No centro da célula a amostra devolve o valor da célula.
        let g = sim.grid;
        let c = g.cell_center(5, 6, 7);
        let val = f.density_at(5, 6, 7);
        assert!((f.sample_density(c[0], c[1], c[2]) - val).abs() < 1e-6);
        assert_eq!(
            f.sample_density(c[0], c[1], c[2]),
            sim.sample_density(c[0], c[1], c[2])
        );
        let ct = g.cell_center(10, 8, 8);
        let tval = f.temperature_at(10, 8, 8);
        assert!((f.sample_temperature(ct[0], ct[1], ct[2]) - tval).abs() < 1e-6);
        assert_eq!(
            f.sample_temperature(ct[0], ct[1], ct[2]),
            sim.sample_temperature(ct[0], ct[1], ct[2])
        );
        assert_eq!(
            f.sample_velocity(ct[0], ct[1], ct[2]),
            sim.sample_velocity(ct[0], ct[1], ct[2])
        );

        // Ponto médio entre duas células = média (trilinearidade).
        let ca = g.cell_center(4, 6, 7);
        let cb = g.cell_center(5, 6, 7);
        let mid = [0.5 * (ca[0] + cb[0]), ca[1], ca[2]];
        let esperado = 0.5 * (f.density_at(4, 6, 7) + f.density_at(5, 6, 7));
        assert!((f.sample_density(mid[0], mid[1], mid[2]) - esperado).abs() < 1e-6);

        // Estatísticas coerentes com somatório manual.
        let theta = 0.25f32 * 0.25 * 0.25;
        let mut soma = 0.0f64;
        let mut mx = 0.0f64;
        let mut my = 0.0f64;
        let mut mz = 0.0f64;
        let mut therm = 0.0f64;
        for i in 0..g.nx {
            for j in 0..g.ny {
                for k in 0..g.nz {
                    let idx = g.ci(i, j, k);
                    let d = f.density[idx] as f64;
                    let p = g.cell_center(i, j, k);
                    soma += d * theta as f64;
                    mx += d * theta as f64 * p[0] as f64;
                    my += d * theta as f64 * p[1] as f64;
                    mz += d * theta as f64 * p[2] as f64;
                    therm += f.temperature[idx] as f64 * theta as f64;
                }
            }
        }
        let st = sim.stats();
        assert!((st.mass - soma as f32).abs() <= 1e-4 * st.mass.max(1.0));
        assert!((sim.mass() - st.mass).abs() < 1e-6);
        let cen = st.centroid.unwrap();
        assert!((cen[0] - (mx / soma) as f32).abs() < 1e-4);
        assert!((cen[1] - (my / soma) as f32).abs() < 1e-4);
        assert!((cen[2] - (mz / soma) as f32).abs() < 1e-4);
        assert_eq!(sim.centroid(), Some(cen));
        assert!((st.thermal_energy - therm as f32).abs() <= 1e-4 * st.thermal_energy.max(1.0));
        assert!((st.energy - (st.kinetic_energy + st.thermal_energy)).abs() < 1e-5);
        assert!((sim.energy() - st.energy).abs() < 1e-6);
        assert_eq!(st.rms_divergence, sim.rms_divergence());
        assert!(st.max_speed >= 0.0 && st.max_density >= 0.0 && st.max_temperature >= 0.0);
        assert!(st.max_abs_divergence >= st.rms_divergence || st.max_abs_divergence == 0.0);
    }

    // ---------------------------------------------------------------- M3: cache

    #[test]
    fn cache_roundtrip_e_erros_claros() {
        let cfg = cfg_teste();
        let mut sim = SmokeSim::new(cfg.clone()).unwrap();
        let mut cache = SmokeCache::new(&sim);
        assert!(cache.is_empty());
        assert_eq!(cache.dims(), [24, 16, 16]);
        assert_eq!(cache.bounds(), sim.bounds());
        cache.capture(&sim, 0).unwrap();
        for target in 1..=4u32 {
            sim.advance_to(target, dt()).unwrap();
            cache.capture(&sim, target).unwrap();
        }
        assert_eq!(cache.len(), 5);
        assert_eq!(cache.get(3).unwrap().frame, 3);
        assert!(cache.get(99).is_none());
        assert!(cache.get(3).unwrap().density.iter().any(|&d| d > 0.0));

        let bytes = cache.to_bytes().unwrap();
        assert!(bytes.starts_with(b"TSTEAM"));
        let loaded = SmokeCache::from_bytes(&bytes).unwrap();
        assert_eq!(loaded.len(), cache.len());
        assert_eq!(loaded.config(), cache.config());
        assert_eq!(loaded.dims(), cache.dims());
        assert_eq!(loaded.bounds(), cache.bounds());
        for (a, b) in cache.frames().iter().zip(loaded.frames().iter()) {
            assert_eq!(a.frame, b.frame);
            assert_eq!(a.time.to_bits(), b.time.to_bits());
            assert_eq!(a.density.len(), b.density.len());
            assert_eq!(a.temperature.len(), b.temperature.len());
            assert!(a
                .density
                .iter()
                .zip(b.density.iter())
                .all(|(x, y)| x.to_bits() == y.to_bits()));
            assert!(a
                .temperature
                .iter()
                .zip(b.temperature.iter())
                .all(|(x, y)| x.to_bits() == y.to_bits()));
        }
        // Re-serializar produz exatamente os mesmos bytes.
        assert_eq!(loaded.to_bytes().unwrap(), bytes);

        // Amostragem direta de um frame do cache.
        let f2 = cache.get(2).unwrap();
        let centro = sim.grid.cell_center(4, 5, 6);
        let idx = sim.grid.ci(4, 5, 6);
        let sd = cache
            .frame_density_at(2, centro[0], centro[1], centro[2])
            .unwrap();
        assert!((sd - f2.density[idx]).abs() < 1e-6);
        let stemp = cache
            .frame_temperature_at(2, centro[0], centro[1], centro[2])
            .unwrap();
        assert!((stemp - f2.temperature[idx]).abs() < 1e-6);
        assert_eq!(cache.frame_density_at(2, -5.0, 0.0, 0.0), Some(0.0));
        assert!(cache.frame_density_at(99, 1.0, 1.0, 1.0).is_none());

        // Arquivo: write/read e bytes idênticos.
        let path = temp_path("roundtrip");
        cache.write(&path).unwrap();
        let do_disco = SmokeCache::read(&path).unwrap();
        assert_eq!(do_disco.to_bytes().unwrap(), bytes);
        let _ = fs::remove_file(&path);

        // SmokeSim::write_cache / read_cache (frame atual).
        let p_sim = temp_path("sim");
        sim.write_cache(&p_sim).unwrap();
        let c_sim = SmokeSim::read_cache(&p_sim).unwrap();
        assert_eq!(c_sim.len(), 1);
        assert_eq!(c_sim.frames()[0].frame, sim.frame());
        assert_eq!(c_sim.frames()[0].density, sim.fields().density);
        assert_eq!(c_sim.frames()[0].temperature, sim.fields().temperature);
        let _ = fs::remove_file(&p_sim);

        // load_frame restaura densidade/temperatura e zera velocidades.
        let mut sim2 = SmokeSim::new(cfg.clone()).unwrap();
        sim2.step(dt()).unwrap();
        let alvo = loaded.frames()[2].clone();
        sim2.load_frame(&alvo).unwrap();
        assert_eq!(sim2.frame(), 2);
        assert_eq!(sim2.time(), alvo.time);
        let f = sim2.fields();
        assert!(f
            .density
            .iter()
            .zip(alvo.density.iter())
            .all(|(x, y)| x.to_bits() == y.to_bits()));
        assert!(f
            .temperature
            .iter()
            .zip(alvo.temperature.iter())
            .all(|(x, y)| x.to_bits() == y.to_bits()));
        assert!(
            f.u.iter().all(|&v| v == 0.0)
                && f.v.iter().all(|&v| v == 0.0)
                && f.w.iter().all(|&v| v == 0.0)
        );
        let frame_err = SmokeFrame {
            frame: 0,
            time: 0.0,
            density: vec![0.0; 3],
            temperature: vec![0.0; 3],
            fuel: Vec::new(),
            burn: Vec::new(),
        };
        assert!(matches!(
            sim2.load_frame(&frame_err),
            Err(SmokeError::InvalidCache(_))
        ));

        // Erros claros: curto demais, magic inválido, versão, truncado, byte corrompido, extras.
        let err = SmokeCache::from_bytes(b"TS").unwrap_err();
        assert!(matches!(err, SmokeError::InvalidCache(ref m) if m.contains("truncado")));

        let mut b_magic = bytes.clone();
        b_magic[0] = b'X';
        let err = SmokeCache::from_bytes(&b_magic).unwrap_err();
        assert!(matches!(err, SmokeError::InvalidCache(ref m) if m.contains("magic")));

        let mut b_ver = bytes.clone();
        b_ver[6..10].copy_from_slice(&99u32.to_le_bytes());
        let err = SmokeCache::from_bytes(&b_ver).unwrap_err();
        assert!(matches!(err, SmokeError::InvalidCache(ref m) if m.contains("versão")));

        let err = SmokeCache::from_bytes(&bytes[..bytes.len() - 10]).unwrap_err();
        assert!(
            matches!(err, SmokeError::InvalidCache(ref m) if m.contains("truncado") || m.contains("payload")),
            "erro inesperado para truncado: {err}"
        );

        let mut b_corrupt = bytes.clone();
        let last = b_corrupt.len() - 1;
        b_corrupt[last] ^= 0xFF;
        let err = SmokeCache::from_bytes(&b_corrupt).unwrap_err();
        assert!(matches!(err, SmokeError::InvalidCache(ref m) if m.contains("checksum")));

        let mut b_extra = bytes.clone();
        b_extra.push(0x42);
        let err = SmokeCache::from_bytes(&b_extra).unwrap_err();
        assert!(matches!(err, SmokeError::InvalidCache(ref m) if m.contains("extras")));

        let mut b_short_payload = bytes.clone();
        // diminui payload_len em 4 bytes no header (offset 6+4+4+meta_len)
        let meta_len = u32::from_le_bytes([bytes[10], bytes[11], bytes[12], bytes[13]]) as usize;
        let off = 14 + meta_len;
        let novo_len = (bytes.len() as u64)
            .saturating_sub((off + 8 + 8) as u64)
            .saturating_sub(4);
        b_short_payload[off..off + 8].copy_from_slice(&novo_len.to_le_bytes());
        let err = SmokeCache::from_bytes(&b_short_payload).unwrap_err();
        assert!(matches!(err, SmokeError::InvalidCache(_)), "erro: {err}");

        // Frame com tamanho errado é rejeitado.
        let mut cache_errado = SmokeCache::new(&sim);
        let err = cache_errado
            .push(SmokeFrame {
                frame: 0,
                time: 0.0,
                density: vec![0.0; 10],
                temperature: vec![0.0; 10],
                fuel: Vec::new(),
                burn: Vec::new(),
            })
            .unwrap_err();
        assert!(matches!(err, SmokeError::InvalidCache(ref m) if m.contains("esperado")));

        // Leitura de arquivo inexistente → erro de E/S claro.
        let err = SmokeCache::read(temp_path("nao_existe_xyz")).unwrap_err();
        assert!(matches!(err, SmokeError::Io { .. }));
    }

    // ---------------------------------------------------------------- render M4 / bake M5

    /// Configuração pequena para os testes de render (16×12×12 numa caixa 4×3×3).
    fn cfg_render_teste() -> SmokeConfig {
        let mut c = cfg_teste();
        c.origin = [0.0, 0.0, 0.0];
        c.size = [4.0, 3.0, 3.0];
        c.nx = 16;
        c.ny = 12;
        c.nz = 12;
        c
    }

    fn frame_zerado(cfg: &SmokeConfig, frame: u32) -> SmokeFrame {
        let cells = cfg.nx * cfg.ny * cfg.nz;
        SmokeFrame {
            frame,
            time: frame as f32 / cfg.fps,
            density: vec![0.0; cells],
            temperature: vec![0.0; cells],
            fuel: Vec::new(),
            burn: Vec::new(),
        }
    }

    fn frame_uniforme(cfg: &SmokeConfig, dens: f32, temp: f32) -> SmokeFrame {
        let cells = cfg.nx * cfg.ny * cfg.nz;
        SmokeFrame {
            frame: 0,
            time: 0.0,
            density: vec![dens; cells],
            temperature: vec![temp; cells],
            fuel: Vec::new(),
            burn: Vec::new(),
        }
    }

    fn preencher_campo(
        frame: &mut SmokeFrame,
        cfg: &SmokeConfig,
        f: impl Fn(f32, f32, f32) -> (f32, f32),
    ) {
        let dx = cfg.size[0] / cfg.nx as f32;
        let dy = cfg.size[1] / cfg.ny as f32;
        let dz = cfg.size[2] / cfg.nz as f32;
        for i in 0..cfg.nx {
            for j in 0..cfg.ny {
                for k in 0..cfg.nz {
                    let x = cfg.origin[0] + (i as f32 + 0.5) * dx;
                    let y = cfg.origin[1] + (j as f32 + 0.5) * dy;
                    let z = cfg.origin[2] + (k as f32 + 0.5) * dz;
                    let idx = (i * cfg.ny + j) * cfg.nz + k;
                    let (d, t) = f(x, y, z);
                    frame.density[idx] = d;
                    frame.temperature[idx] = t;
                }
            }
        }
    }

    fn frame_nuvem(cfg: &SmokeConfig) -> SmokeFrame {
        let mut fr = frame_zerado(cfg, 0);
        preencher_campo(&mut fr, cfg, |x, y, z| {
            let r2 = (x - 2.0).powi(2) + (y - 1.5).powi(2) + (z - 1.5).powi(2);
            let d = (-r2 / (0.75 * 0.75)).exp();
            (d, d * 0.8)
        });
        fr
    }

    fn cam_render(w: usize, h: usize) -> Camera {
        Camera::from_pose([2.0, -6.0, 1.5], [2.0, 1.5, 1.5], 35.0, w as f32 / h as f32)
    }

    fn opts_render_teste(w: usize, h: usize) -> VolumeRenderOpts {
        VolumeRenderOpts {
            width: w,
            height: h,
            spp: 1,
            step: 0.75,
            sigma: 1.0,
            alpha: 1.0,
            beta: 1.5,
            albedo: 0.9,
            erode: 0.0,
            noise_scale: 2.0,
            noise_strength: 1.6,
            glow: 1.0,
            emission: 0.0,
            fire_glow: 1.0,
            fire_emission: 1.0,
            phase_g: 0.45,
            sun_shadow: true,
            shadow_steps: 12,
            max_steps: 512,
            seed: 3,
            sun_dir: [0.4, 0.3, 0.866],
            sun_color: [3.0, 2.8, 2.4],
            sky_ambient: [0.15, 0.18, 0.24],
            steam_style: false,
            steam_glow: STEAM_DEFAULT_GLOW,
            steam_density_user: 1.0,
            steam_scale: 1.0,
        }
    }

    fn imagem_finita(img: &VolumeImage) -> bool {
        img.rgb
            .iter()
            .all(|p| p.iter().all(|v| v.is_finite() && *v >= 0.0))
            && img
                .alpha
                .iter()
                .all(|a| a.is_finite() && (0.0..=1.0).contains(a))
            && img.depth.iter().all(|d| d.is_finite() && *d >= 0.0)
    }

    fn lum_pixel(img: &VolumeImage, idx: usize) -> f32 {
        img.rgb[idx][0] + img.rgb[idx][1] + img.rgb[idx][2]
    }

    #[test]
    fn render_transmitancia_analitica_camada_homogenea() {
        let cfg = cfg_render_teste();
        let fr = frame_uniforme(&cfg, 1.0, 0.0);
        let (w, h) = (16usize, 12usize);
        let cam = cam_render(w, h);
        let mut o = opts_render_teste(w, h);
        o.spp = 1;
        o.erode = 0.0;
        o.step = 0.5;
        o.max_steps = 1024;
        let img = render_volume(&fr, &cfg, &cam, &o, None).unwrap();
        assert!(imagem_finita(&img));
        // Pixel central: o comprimento L do raio dentro da caixa define a transmitância
        // analítica T = exp(-sigma·alpha·densidade·L) para uma camada homogênea (Beer-Lambert).
        let (cx, cy) = ((w / 2) as f32, (h / 2) as f32);
        let dir = cam.ray(cx, cy, w as f32, h as f32, [0.0, 0.0]);
        let (t0, t1) = intersect_box(cam.loc, dir, [0.0; 3], [4.0, 3.0, 3.0]).unwrap();
        let l = t1 - t0.max(0.0);
        let tau = o.sigma * o.alpha * 1.0 * l;
        let esperado = (-tau).exp();
        let idx = (h / 2) * w + w / 2;
        let obtido = 1.0 - img.alpha[idx];
        assert!(
            (obtido - esperado).abs() <= 2e-3,
            "transmitância {obtido} difere de exp(-σL)={esperado} (L={l}, tau={tau})"
        );
        // A opacidade no centro é 1 - T e o depth médio fica dentro do trajeto na caixa.
        assert!((img.alpha[idx] - (1.0 - esperado)).abs() <= 2e-3);
        let t_entrada = t0.max(0.0);
        assert!(
            img.depth[idx] >= t_entrada && img.depth[idx] <= t1,
            "depth {} fora de [{t_entrada}, {t1}]",
            img.depth[idx]
        );

        // Mais extinção (alpha maior) => menos transmissão, mantendo a fórmula.
        let mut o2 = o.clone();
        o2.alpha = 2.0;
        let img2 = render_volume(&fr, &cfg, &cam, &o2, None).unwrap();
        let esperado2 = (-2.0 * tau).exp();
        let obtido2 = 1.0 - img2.alpha[idx];
        assert!(
            (obtido2 - esperado2).abs() <= 2e-3,
            "transmitância com alpha=2: {obtido2} vs {esperado2}"
        );
        assert!(img2.alpha[idx] > img.alpha[idx]);
    }

    #[test]
    fn render_volume_vazio_transparente_sem_nan() {
        let cfg = cfg_render_teste();
        let fr = frame_zerado(&cfg, 0);
        let (w, h) = (16usize, 12usize);
        let cam = cam_render(w, h);
        let o = opts_render_teste(w, h);
        let img = render_volume(&fr, &cfg, &cam, &o, None).unwrap();
        assert_eq!(img.w, w);
        assert_eq!(img.h, h);
        assert_eq!(img.rgb.len(), w * h);
        assert_eq!(img.alpha.len(), w * h);
        assert_eq!(img.depth.len(), w * h);
        assert!(imagem_finita(&img));
        for p in &img.rgb {
            assert_eq!(*p, [0.0, 0.0, 0.0]);
        }
        for &a in &img.alpha {
            assert_eq!(a, 0.0);
        }
        for &d in &img.depth {
            assert_eq!(d, 0.0);
        }
        // Vazio não altera o fundo na composição alpha-over.
        let mut bg = vec![[0.3f32, 0.4, 0.5]; w * h];
        img.composite_over(&mut bg).unwrap();
        for p in &bg {
            assert!((p[0] - 0.3).abs() < 1e-6);
            assert!((p[1] - 0.4).abs() < 1e-6);
            assert!((p[2] - 0.5).abs() < 1e-6);
        }
    }

    #[test]
    fn render_emissao_termica_cresce_com_temperatura() {
        let cfg = cfg_render_teste();
        let (w, h) = (16usize, 12usize);
        let cam = cam_render(w, h);
        let mut o = opts_render_teste(w, h);
        o.albedo = 0.0;
        o.sun_color = [0.0; 3];
        o.sky_ambient = [0.0; 3];
        o.emission = 1.0;
        o.glow = 1.0;
        o.sigma = 0.5;
        o.alpha = 1.0;
        o.erode = 0.0;
        let f_frio = frame_uniforme(&cfg, 0.5, 1.0);
        let f_quente = frame_uniforme(&cfg, 0.5, 4.0);
        let img_frio = render_volume(&f_frio, &cfg, &cam, &o, None).unwrap();
        let img_quente = render_volume(&f_quente, &cfg, &cam, &o, None).unwrap();
        assert!(imagem_finita(&img_frio));
        assert!(imagem_finita(&img_quente));
        let soma =
            |img: &VolumeImage| -> f32 { img.rgb.iter().map(|p| p[0] + p[1] + p[2]).sum::<f32>() };
        let s_frio = soma(&img_frio);
        let s_quente = soma(&img_quente);
        assert!(s_frio > 0.0, "emissão fria deveria ser visível");
        assert!(
            s_quente > s_frio * 1.5,
            "emissão quente {s_quente} deveria superar a fria {s_frio}"
        );
        // Emissão pura: a opacidade não muda com a temperatura (só o brilho).
        for (a, b) in img_frio.alpha.iter().zip(img_quente.alpha.iter()) {
            assert!((a - b).abs() < 1e-5);
        }
    }

    #[test]
    fn render_nuvem_reduz_transmissao_e_deterministico() {
        let cfg = cfg_render_teste();
        let fr = frame_nuvem(&cfg);
        let (w, h) = (16usize, 12usize);
        let cam = cam_render(w, h);
        let mut o = opts_render_teste(w, h);
        o.spp = 2;
        o.alpha = 1.0;
        o.sigma = 0.8;
        o.erode = 0.25;
        o.emission = 0.1;
        let img_a = render_volume(&fr, &cfg, &cam, &o, None).unwrap();
        let img_b = render_volume(&fr, &cfg, &cam, &o, None).unwrap();
        assert!(imagem_finita(&img_a));
        assert_eq!(img_a, img_b, "dois renders devem ser idênticos bit a bit");
        let idx = (h / 2) * w + w / 2;
        assert!(
            img_a.alpha[idx] > 0.05,
            "nuvem deveria cobrir o pixel central (alpha={})",
            img_a.alpha[idx]
        );
        assert!(1.0 - img_a.alpha[idx] < 1.0);
        assert!(img_a.depth[idx] > 0.0);

        // Absorção pura (sem espalhamento/emissão): o fundo é atenuado por (1 - alpha).
        let mut o_abs = o.clone();
        o_abs.albedo = 0.0;
        o_abs.emission = 0.0;
        o_abs.sun_color = [0.0; 3];
        o_abs.sky_ambient = [0.0; 3];
        o_abs.erode = 0.0;
        let img_abs = render_volume(&fr, &cfg, &cam, &o_abs, None).unwrap();
        assert!(img_abs.alpha[idx] > 0.05);
        let n = w * h;
        let fundo_original = [0.8f32, 0.8, 0.8];
        let mut bg = vec![fundo_original; n];
        img_abs.composite_over(&mut bg).unwrap();
        assert!(
            bg[idx][0] < fundo_original[0] - 0.01,
            "nuvem deveria reduzir a transmissão do fundo (bg={})",
            bg[idx][0]
        );
        assert!(bg[idx][0] >= 0.0);
    }

    #[test]
    fn render_sombra_solar_oclusao_difere() {
        let mut cfg = cfg_render_teste();
        cfg.size = [4.0, 4.0, 4.0];
        cfg.nx = 12;
        cfg.ny = 12;
        cfg.nz = 12;
        let mut fr_sem = frame_zerado(&cfg, 0);
        preencher_campo(&mut fr_sem, &cfg, |_x, _y, z| {
            if (0.7..=1.3).contains(&z) {
                (1.0, 0.0)
            } else {
                (0.0, 0.0)
            }
        });
        let mut fr_com = fr_sem.clone();
        preencher_campo(&mut fr_com, &cfg, |x, _y, z| {
            if x >= 2.0 || (0.7..=1.3).contains(&z) {
                (1.0, 0.0)
            } else {
                (0.0, 0.0)
            }
        });
        let (w, h) = (16usize, 12usize);
        // Câmera estreita em x≈1 olhando +Z: o oclusor (x>=2) não é atravessado pela câmera,
        // mas fica entre o sol (+X) e a camada de fumaça iluminada.
        let cam = Camera::from_pose(
            [1.0, 2.0, -5.0],
            [1.0, 2.0, 1.0],
            250.0,
            w as f32 / h as f32,
        );
        let mut o = opts_render_teste(w, h);
        o.sigma = 1.0;
        o.alpha = 1.0;
        o.albedo = 1.0;
        o.emission = 0.0;
        o.erode = 0.0;
        o.sun_dir = [1.0, 0.0, 0.0];
        o.sun_color = [1.0, 1.0, 1.0];
        o.sky_ambient = [0.0; 3];
        o.phase_g = 0.0;
        o.shadow_steps = 16;
        o.step = 0.5;
        let img_sem = render_volume(&fr_sem, &cfg, &cam, &o, None).unwrap();
        let img_com = render_volume(&fr_com, &cfg, &cam, &o, None).unwrap();
        assert!(imagem_finita(&img_sem));
        assert!(imagem_finita(&img_com));
        let idx = (h / 2) * w + w / 2;
        let l_sem = lum_pixel(&img_sem, idx);
        let l_com = lum_pixel(&img_com, idx);
        assert!(l_sem > 0.0, "camada iluminada deveria ser visível");
        assert!(
            l_sem > l_com * 1.5,
            "sombra solar deveria escurecer o pixel (sem={l_sem}, com={l_com})"
        );
        // Com a sombra desligada, o oclusor invisível à câmera não muda o pixel.
        let mut o_ns = o.clone();
        o_ns.sun_shadow = false;
        let img_sem_ns = render_volume(&fr_sem, &cfg, &cam, &o_ns, None).unwrap();
        let img_com_ns = render_volume(&fr_com, &cfg, &cam, &o_ns, None).unwrap();
        let d = (lum_pixel(&img_sem_ns, idx) - lum_pixel(&img_com_ns, idx)).abs();
        assert!(
            d < 1e-4,
            "sem sombra os pixels deveriam coincidir (dif={d})"
        );
    }

    #[test]
    fn render_erode_ruido_limita_densidade_sem_nan() {
        let cfg = cfg_render_teste();
        let mut fr = frame_zerado(&cfg, 0);
        preencher_campo(&mut fr, &cfg, |x, y, z| {
            let d = if (x - 2.0).abs() < 0.13 && (y - 1.5).abs() < 0.13 && (z - 1.5).abs() < 0.13 {
                f32::NAN
            } else if (x * 3.1 + y * 1.7 + z * 2.3).sin() > 0.3 {
                1e9
            } else if (x * 1.3 - y * 2.1 + z * 0.7).cos() > 0.5 {
                -5.0
            } else {
                0.4
            };
            (d, 100.0)
        });
        let (w, h) = (20usize, 15usize);
        let cam = cam_render(w, h);
        let mut o = opts_render_teste(w, h);
        o.erode = 0.8;
        o.noise_strength = 2.5;
        o.noise_scale = 3.0;
        o.step = 0.5;
        o.emission = 1.0;
        o.glow = 2.0;
        let img = render_volume(&fr, &cfg, &cam, &o, None).unwrap();
        assert!(imagem_finita(&img));
        assert!(img.alpha.iter().any(|&a| a > 0.0));
        // Densidade enorme/NaN não estoura a imagem (alpha limitado a 1, HDR finito).
        for &a in &img.alpha {
            assert!((0.0..=1.0).contains(&a));
        }
        for p in &img.rgb {
            assert!(p.iter().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn render_com_shot_usa_sol_e_ceu() {
        let cfg = cfg_render_teste();
        let fr = frame_nuvem(&cfg);
        let (w, h) = (16usize, 12usize);
        let cam = cam_render(w, h);
        let mut o = opts_render_teste(w, h);
        o.sun_color = [0.0; 3];
        o.sky_ambient = [0.0; 3];
        o.emission = 0.0;
        let escuro = render_volume(&fr, &cfg, &cam, &o, None).unwrap();
        assert!(imagem_finita(&escuro));
        let total_escuro: f32 = escuro.rgb.iter().map(|p| p[0] + p[1] + p[2]).sum();
        assert_eq!(total_escuro, 0.0);
        let shot = Shot::default();
        let iluminado = render_volume(&fr, &cfg, &cam, &o, Some(&shot)).unwrap();
        assert!(imagem_finita(&iluminado));
        let total: f32 = iluminado.rgb.iter().map(|p| p[0] + p[1] + p[2]).sum();
        assert!(total > 0.0, "Shot deveria fornecer sol/céu ao volume");
        assert!(iluminado.alpha.iter().any(|&a| a > 0.0));
    }

    #[test]
    fn render_validacao_e_erros_claros() {
        let cfg = cfg_render_teste();
        let fr = frame_uniforme(&cfg, 1.0, 0.0);
        let (w, h) = (8usize, 8usize);
        let cam = cam_render(w, h);
        let mut o = opts_render_teste(w, h);
        o.width = 0;
        assert!(matches!(
            render_volume(&fr, &cfg, &cam, &o, None),
            Err(SmokeError::InvalidConfig(_))
        ));
        let mut o = opts_render_teste(w, h);
        o.spp = 0;
        assert!(matches!(
            render_volume(&fr, &cfg, &cam, &o, None),
            Err(SmokeError::InvalidConfig(_))
        ));
        let mut o = opts_render_teste(w, h);
        o.phase_g = 1.0;
        assert!(matches!(
            render_volume(&fr, &cfg, &cam, &o, None),
            Err(SmokeError::InvalidConfig(_))
        ));
        let mut o = opts_render_teste(w, h);
        o.sun_dir = [0.0, 0.0, 0.0];
        assert!(matches!(
            render_volume(&fr, &cfg, &cam, &o, None),
            Err(SmokeError::InvalidConfig(_))
        ));
        let mut o = opts_render_teste(w, h);
        o.erode = f32::NAN;
        assert!(matches!(
            render_volume(&fr, &cfg, &cam, &o, None),
            Err(SmokeError::InvalidConfig(_))
        ));
        let fr_ruim = frame_zerado(&cfg, 0);
        let mut fr_curto = fr_ruim.clone();
        fr_curto.density.pop();
        assert!(matches!(
            render_volume(&fr_curto, &cfg, &cam, &opts_render_teste(w, h), None),
            Err(SmokeError::InvalidCache(_))
        ));
    }

    #[test]
    fn composicao_alpha_over_e_preview() {
        let img = VolumeImage {
            w: 2,
            h: 1,
            rgb: vec![[0.4, 0.2, 0.1], [0.0, 0.0, 0.0]],
            alpha: vec![0.5, 0.0],
            depth: vec![1.5, 0.0],
        };
        let mut bg = vec![[1.0f32, 0.5, 0.0], [0.2, 0.3, 0.4]];
        img.composite_over(&mut bg).unwrap();
        assert!((bg[0][0] - 0.9).abs() < 1e-6);
        assert!((bg[0][1] - 0.45).abs() < 1e-6);
        assert!((bg[0][2] - 0.1).abs() < 1e-6);
        assert_eq!(bg[1], [0.2, 0.3, 0.4]);
        let mut curto = vec![[0.0f32; 3]; 1];
        assert!(img.composite_over(&mut curto).is_err());

        let disp = img.display_rgb(Some(&[[0.2, 0.2, 0.2]; 2]), 1.0).unwrap();
        assert_eq!(disp.len(), 2);
        for p in &disp {
            for &v in p {
                assert!(v.is_finite() && (0.0..=1.0).contains(&v));
            }
        }
        assert!(img.display_rgb(None, -1.0).is_err());
        let vazio = VolumeImage::empty(3, 2);
        assert_eq!(vazio.len(), 6);
        assert!(imagem_finita(&vazio));
    }

    #[test]
    fn bake_frames_deterministico_progresso_cancelamento_e_preview() {
        let mut cfg = cfg_teste();
        cfg.origin = [0.0, 0.0, 0.0];
        cfg.size = [4.0, 3.0, 3.0];
        cfg.nx = 12;
        cfg.ny = 10;
        cfg.nz = 10;
        cfg.emitter.center = [2.0, 1.5, 0.6];
        cfg.emitter.radius = 0.5;
        cfg.emitter.velocity = [0.0, 0.0, 2.5];
        cfg.emitter.boil_scale = 0.4;
        cfg.pressure_max_iter = 30;
        cfg.wind = [0.0, 0.0, 0.0];
        cfg.wind_variation = 0.0;
        cfg.turbulence = 0.0;
        let frames = [0u32, 2, 4, 5];

        let chamadas = std::sync::Mutex::new(Vec::new());
        let cancel = AtomicBool::new(false);
        let cache = bake_frames(
            &cfg,
            &frames,
            24.0,
            &|done, total| chamadas.lock().unwrap().push((done, total)),
            &cancel,
        )
        .unwrap();
        assert_eq!(cache.dims(), [12, 10, 10]);
        let rotulos: Vec<u32> = cache.frames().iter().map(|f| f.frame).collect();
        assert_eq!(rotulos, frames);
        assert!(cache
            .frames()
            .iter()
            .any(|f| f.density.iter().any(|&d| d > 0.0)));
        {
            let c = chamadas.lock().unwrap();
            assert_eq!(c.first(), Some(&(0, 4)));
            assert_eq!(c.last(), Some(&(4, 4)));
            assert_eq!(c.len(), 5);
            for (i, &(done, total)) in c.iter().enumerate() {
                assert_eq!(done, i as u32);
                assert_eq!(total, 4);
            }
        }

        // Determinismo bit a bit (mesmos bytes .tsteam).
        let cancel2 = AtomicBool::new(false);
        let cache2 = bake_frames(&cfg, &frames, 24.0, &|_, _| {}, &cancel2).unwrap();
        assert_eq!(cache.to_bytes().unwrap(), cache2.to_bytes().unwrap());

        // Ordem não crescente e duplicatas são normalizadas (ordem crescente, sem repetição).
        let cancel3 = AtomicBool::new(false);
        let cache3 = bake_frames(&cfg, &[5, 2, 2, 0], 24.0, &|_, _| {}, &cancel3).unwrap();
        let rotulos3: Vec<u32> = cache3.frames().iter().map(|f| f.frame).collect();
        assert_eq!(rotulos3, vec![0, 2, 5]);

        // Preview M5 a partir do cache (render_frame).
        let (w, h) = (16usize, 12usize);
        let cam = cam_render(w, h);
        let opts = opts_render_teste(w, h);
        let img = cache.render_frame(4, &cam, &opts, None).unwrap();
        assert!(imagem_finita(&img));
        let img2 = cache.render_frame(4, &cam, &opts, None).unwrap();
        assert_eq!(img, img2);
        assert!(matches!(
            cache.render_frame(99, &cam, &opts, None),
            Err(SmokeError::InvalidCache(_))
        ));

        // Cancelamento antes de começar e no meio (após o progresso do primeiro quadro).
        let cancel_pre = AtomicBool::new(true);
        assert!(matches!(
            bake_frames(&cfg, &frames, 24.0, &|_, _| {}, &cancel_pre),
            Err(SmokeError::Cancelled)
        ));
        let cancel_meio = AtomicBool::new(false);
        let res = bake_frames(
            &cfg,
            &[1, 2, 3, 4],
            24.0,
            &|done, _| {
                if done >= 1 {
                    cancel_meio.store(true, Ordering::Relaxed);
                }
            },
            &cancel_meio,
        );
        assert!(matches!(res, Err(SmokeError::Cancelled)));

        // Lista vazia: cache vazio e progresso (0, 0).
        let cancel_vazio = AtomicBool::new(false);
        let vazio = bake_frames(
            &cfg,
            &[],
            24.0,
            &|done, total| assert_eq!((done, total), (0, 0)),
            &cancel_vazio,
        )
        .unwrap();
        assert!(vazio.is_empty());

        // fps inválido -> erro claro.
        assert!(matches!(
            bake_frames(&cfg, &frames, 0.0, &|_, _| {}, &cancel_vazio),
            Err(SmokeError::InvalidConfig(_))
        ));
    }

    // ---------------------------------------------------------------- M7: fogo/combustão

    /// Configuração pequena de fogo para os testes M7 (16×12×12, sem forças nem emissor).
    fn cfg_fogo_teste() -> SmokeConfig {
        let mut c = cfg_render_teste();
        c.alpha = 0.0;
        c.beta = 0.0;
        c.vorticity = 0.0;
        c.wind = [0.0; 3];
        c.wind_coupling = 0.0;
        c.wind_variation = 0.0;
        c.turbulence = 0.0;
        c.cooling = 0.0;
        c.dissolve_smoke = false;
        c.boundaries = Boundaries::closed();
        c.pressure_tol = 1e-4;
        c.pressure_max_iter = 60;
        c.emitter.enabled = false;
        c.fire = FireConfig {
            enabled: true,
            ignition_temperature: 0.5,
            fuel_emission: 0.0,
            burn_rate: 4.0,
            heat_release: 2.0,
            soot: 0.25,
            density_consumption: 0.0,
            cooling_extra: 0.0,
            fuel_dissipation: 0.0,
            max_temperature: 16.0,
        };
        c
    }

    fn preencher_uniforme_fogo(
        sim: &mut SmokeSim,
        densidade: f32,
        temperatura: f32,
        combustivel: f32,
    ) {
        sim.density.fill(densidade);
        sim.temperature.fill(temperatura);
        sim.fuel.fill(combustivel);
        sim.burn.fill(0.0);
    }

    fn versao_cache(bytes: &[u8]) -> u32 {
        u32::from_le_bytes([bytes[6], bytes[7], bytes[8], bytes[9]])
    }

    #[test]
    fn fogo_desligado_preserva_bits_e_ignora_opcoes_de_fogo() {
        let base = cfg_teste();
        assert!(!base.fire.enabled);
        let mut cfg_outro = base.clone();
        cfg_outro.fire = FireConfig {
            enabled: false,
            ignition_temperature: 0.1,
            fuel_emission: 5.0,
            burn_rate: 50.0,
            heat_release: 30.0,
            soot: 4.0,
            density_consumption: 2.0,
            cooling_extra: 3.0,
            fuel_dissipation: 4.0,
            max_temperature: 100.0,
        };
        cfg_outro.emitter.fuel = 1.0;

        let mut a = SmokeSim::new(base.clone()).unwrap();
        let mut b = SmokeSim::new(cfg_outro).unwrap();
        for _ in 0..3 {
            a.step(dt()).unwrap();
            b.step(dt()).unwrap();
        }
        assert!(campos_bits_iguais(&a, &b));
        assert_eq!(a.stats(), b.stats());
        let st = a.stats();
        assert_eq!(st.fuel, 0.0);
        assert_eq!(st.burn_rate, 0.0);
        assert_eq!(st.heat_release, 0.0);
        assert!(a.fields().fuel.iter().all(|&v| v == 0.0));
        assert!(a.fields().burn.iter().all(|&v| v == 0.0));
        assert_eq!(a.sample_fuel(1.2, 2.0, 0.9), 0.0);
        assert_eq!(a.fuel_at(0, 0, 0), 0.0);
        assert_eq!(a.fields().fuel_at(0, 0, 0), 0.0);
        let snap = a.snapshot(a.frame());
        assert!(snap.fuel.is_empty() && snap.burn.is_empty());

        let mut ca = SmokeCache::new(&a);
        ca.capture(&a, a.frame()).unwrap();
        let mut cb = SmokeCache::new(&b);
        cb.capture(&b, b.frame()).unwrap();
        let ba = ca.to_bytes().unwrap();
        let bb = cb.to_bytes().unwrap();
        assert_eq!(versao_cache(&ba), CACHE_VERSION_V1);
        assert_eq!(versao_cache(&bb), CACHE_VERSION_V1);
        assert_eq!(ca.frames(), cb.frames());

        // Render: opções de fogo não têm efeito com config.fire.enabled = false.
        let cfg_r = cfg_render_teste();
        let fr = frame_nuvem(&cfg_r);
        let (w, h) = (16usize, 12usize);
        let cam = cam_render(w, h);
        let mut o1 = opts_render_teste(w, h);
        o1.fire_emission = 1.0;
        o1.fire_glow = 1.0;
        let mut o2 = o1.clone();
        o2.fire_emission = 0.0;
        o2.fire_glow = 7.0;
        let img1 = render_volume(&fr, &cfg_r, &cam, &o1, None).unwrap();
        let img2 = render_volume(&fr, &cfg_r, &cam, &o2, None).unwrap();
        assert!(imagem_finita(&img1));
        assert_eq!(img1, img2);
    }

    #[test]
    fn fogo_queima_consome_combustivel_libera_calor_e_respeita_teto() {
        let mut cfg = cfg_fogo_teste();
        cfg.fire.burn_rate = 100.0;
        cfg.fire.heat_release = 2.0;
        cfg.fire.soot = 0.5;
        cfg.fire.density_consumption = 0.05;
        cfg.fire.max_temperature = 2.5;
        let cells = cfg.nx * cfg.ny * cfg.nz;
        let theta = (cfg.size[0] / cfg.nx as f32)
            * (cfg.size[1] / cfg.ny as f32)
            * (cfg.size[2] / cfg.nz as f32);
        let mut sim = SmokeSim::new(cfg.clone()).unwrap();
        preencher_uniforme_fogo(&mut sim, 0.2, 2.0, 1.0);
        let st0 = sim.stats();
        let f0 = st0.fuel;
        assert!(
            (f0 - cells as f32 * theta).abs() < 1e-3,
            "fuel inicial: {f0}"
        );
        assert_eq!(st0.heat_release, 0.0);
        assert_eq!(st0.burn_rate, 0.0);
        assert!((sim.sample_fuel(2.0, 1.5, 1.5) - 1.0).abs() < 1e-5);
        assert_eq!(sim.fuel_at(0, 0, 0), 1.0);
        assert_eq!(sim.fields().fuel_at(0, 0, 0), 1.0);
        assert_eq!(
            sim.fields().sample_fuel(2.0, 1.5, 1.5),
            sim.sample_fuel(2.0, 1.5, 1.5)
        );

        sim.step(dt()).unwrap();
        let st1 = sim.stats();
        assert!(
            st1.fuel < f0 * 0.1,
            "deveria consumir quase todo o fuel: {f0} -> {}",
            st1.fuel
        );
        assert!(st1.heat_release > 0.0, "deveria liberar calor");
        assert!(st1.thermal_energy > st0.thermal_energy);
        assert!(st1.burn_rate > 0.0);
        assert!(st1.max_temperature <= cfg.fire.max_temperature + 1e-4);
        assert!(
            (st1.max_temperature - cfg.fire.max_temperature).abs() < 1e-4,
            "teto de temperatura: {}",
            st1.max_temperature
        );
        assert!(
            (st1.mass - st0.mass).abs() > 1e-5,
            "soot/consumo deveriam alterar a massa"
        );
        assert_eq!(sim.fuel_total(), st1.fuel);
        assert_eq!(sim.burn_rate(), st1.burn_rate);
        assert_eq!(sim.heat_release(), st1.heat_release);
        assert!(sim.sample_burn(2.0, 1.5, 1.5) > 0.0);
        assert!(tudo_finito(&sim));

        // O restante queima até zerar; no passo seguinte o fogo apaga (sem taxa nem calor novo).
        let mut passos = 0;
        while sim.fuel_total() > 0.0 && passos < 8 {
            sim.step(dt()).unwrap();
            passos += 1;
        }
        assert_eq!(
            sim.fuel_total(),
            0.0,
            "combustível deveria esgotar em {passos} passos"
        );
        sim.step(dt()).unwrap();
        let st_ext = sim.stats();
        assert_eq!(st_ext.fuel, 0.0);
        assert_eq!(st_ext.burn_rate, 0.0);
        assert_eq!(sim.sample_burn(2.0, 1.5, 1.5), 0.0);
        let heat_ext = st_ext.heat_release;
        sim.step(dt()).unwrap();
        let st_dep = sim.stats();
        assert_eq!(st_dep.fuel, 0.0);
        assert_eq!(st_dep.burn_rate, 0.0);
        assert_eq!(
            st_dep.heat_release, heat_ext,
            "sem fuel não deve liberar mais calor"
        );
        assert!(tudo_finito(&sim));
    }

    #[test]
    fn fogo_dissipa_combustivel_e_resfria_extra() {
        let mut cfg = cfg_fogo_teste();
        cfg.fire.ignition_temperature = 10.0; // não ignita
        cfg.fire.fuel_dissipation = 4.0;
        cfg.fire.cooling_extra = 3.0;
        let cells = cfg.nx * cfg.ny * cfg.nz;
        let theta = (cfg.size[0] / cfg.nx as f32)
            * (cfg.size[1] / cfg.ny as f32)
            * (cfg.size[2] / cfg.nz as f32);
        let mut sim = SmokeSim::new(cfg.clone()).unwrap();
        preencher_uniforme_fogo(&mut sim, 0.2, 1.0, 1.0);
        sim.step(dt()).unwrap();
        let st = sim.stats();
        assert_eq!(st.heat_release, 0.0);
        assert_eq!(st.burn_rate, 0.0);
        let fuel_esperado = (-cfg.fire.fuel_dissipation * dt()).exp() * cells as f32 * theta;
        assert!(
            (st.fuel - fuel_esperado).abs() < 1e-3,
            "fuel dissolvido: {} vs {fuel_esperado}",
            st.fuel
        );
        let term_esperado = (-cfg.fire.cooling_extra * dt()).exp() * cells as f32 * theta;
        assert!(
            (st.thermal_energy - term_esperado).abs() < 1e-3,
            "energia térmica resfriada: {} vs {term_esperado}",
            st.thermal_energy
        );

        let mut cfg2 = cfg.clone();
        cfg2.fire.cooling_extra = 0.0;
        cfg2.fire.fuel_dissipation = 0.0;
        let mut sim2 = SmokeSim::new(cfg2).unwrap();
        preencher_uniforme_fogo(&mut sim2, 0.2, 1.0, 1.0);
        sim2.step(dt()).unwrap();
        assert!(sim.stats().thermal_energy < sim2.stats().thermal_energy * 0.99);
        assert!(sim.stats().fuel < sim2.stats().fuel * 0.99);
        assert!(tudo_finito(&sim) && tudo_finito(&sim2));
    }

    #[test]
    fn fogo_emissor_injeta_combustivel_e_e_deterministico() {
        let mut cfg = cfg_fogo_teste();
        cfg.noise_strength = 0.0; // emissor homogêneo: portão = 1
        cfg.emitter.enabled = true;
        cfg.emitter.stiffness = 30.0;
        cfg.emitter.velocity_stiffness = 0.0;
        cfg.emitter.velocity = [0.0; 3];
        cfg.emitter.density = 0.2;
        cfg.emitter.temperature = 3.0;
        cfg.emitter.fuel = 1.0;
        cfg.fire.ignition_temperature = 0.5;
        cfg.fire.fuel_emission = 0.9; // emitter.fuel > 0 tem precedência
        cfg.fire.burn_rate = 2.0;
        cfg.fire.heat_release = 2.0;
        cfg.fire.soot = 0.3;
        cfg.fire.cooling_extra = 0.05;

        let mut a = SmokeSim::new(cfg.clone()).unwrap();
        let mut b = SmokeSim::new(cfg.clone()).unwrap();
        a.step(dt()).unwrap();
        b.step(dt()).unwrap();
        assert!(tudo_finito(&a));
        assert!(a.stats().fuel > 0.0, "emissor deveria injetar combustível");
        assert!(
            a.stats().burn_rate > 0.0,
            "combustível quente deveria queimar"
        );
        assert!(a.stats().heat_release > 0.0);
        let centro = cfg.emitter.center;
        assert!(
            a.sample_fuel(centro[0], centro[1], centro[2]) > 0.0,
            "combustível deveria aparecer no centro do emissor"
        );
        assert!(a.sample_temperature(centro[0], centro[1], centro[2]) > 0.0);
        assert!(campos_bits_iguais(&a, &b));
        assert_eq!(a.stats(), b.stats());

        // Fallback: emitter.fuel = 0 usa fire.fuel_emission.
        let mut cfg2 = cfg.clone();
        cfg2.emitter.fuel = 0.0;
        cfg2.fire.fuel_emission = 0.8;
        let mut c = SmokeSim::new(cfg2.clone()).unwrap();
        c.step(dt()).unwrap();
        assert!(c.stats().fuel > 0.0);
        assert!(c.stats().burn_rate > 0.0);
        assert!(tudo_finito(&c));

        // Determinismo bit a bit de campos, estatísticas e cache v2.
        a.advance_to(3, dt()).unwrap();
        b.advance_to(3, dt()).unwrap();
        assert!(campos_bits_iguais(&a, &b));
        assert_eq!(a.stats(), b.stats());
        let mut ca = SmokeCache::new(&a);
        let mut cb = SmokeCache::new(&b);
        ca.capture(&a, a.frame()).unwrap();
        cb.capture(&b, b.frame()).unwrap();
        let ba = ca.to_bytes().unwrap();
        let bb = cb.to_bytes().unwrap();
        assert_eq!(ba, bb);
        assert_eq!(versao_cache(&ba), CACHE_VERSION_V2);
    }

    #[test]
    fn render_chama_aparece_com_fogo_e_some_sem_combustivel() {
        let mut cfg = cfg_render_teste();
        cfg.fire.enabled = true;
        cfg.fire.ignition_temperature = 0.5;
        cfg.fire.burn_rate = 2.0;
        cfg.fire.heat_release = 2.0;
        let (w, h) = (16usize, 12usize);
        let cam = cam_render(w, h);
        let cells = cfg.nx * cfg.ny * cfg.nz;
        let mut fr = frame_zerado(&cfg, 0);
        fr.density = vec![0.0; cells];
        fr.temperature = vec![2.0; cells];
        fr.fuel = vec![1.0; cells];
        fr.burn = vec![2.0; cells];

        let mut o = opts_render_teste(w, h);
        o.emission = 0.0;
        o.albedo = 0.0;
        o.sun_color = [0.0; 3];
        o.sky_ambient = [0.0; 3];
        o.fire_emission = 1.0;
        o.fire_glow = 1.0;
        let img_fogo = render_volume(&fr, &cfg, &cam, &o, None).unwrap();
        assert!(imagem_finita(&img_fogo));
        let lum =
            |img: &VolumeImage| -> f32 { img.rgb.iter().map(|p| p[0] + p[1] + p[2]).sum::<f32>() };
        let lum_fogo = lum(&img_fogo);
        assert!(lum_fogo > 0.0, "chama deveria aparecer no render");
        assert!(
            img_fogo.alpha.iter().any(|&a| a > 0.0),
            "chama deveria contribuir para a opacidade"
        );

        // Opção de emissão de chama em zero desliga a contribuição.
        let mut o_sem = o.clone();
        o_sem.fire_emission = 0.0;
        let img_sem = render_volume(&fr, &cfg, &cam, &o_sem, None).unwrap();
        assert!(imagem_finita(&img_sem));
        assert_eq!(lum(&img_sem), 0.0);
        assert_eq!(img_sem.alpha.iter().copied().fold(0.0f32, f32::max), 0.0);

        // Sem combustível (mesmo com temperatura alta) a chama apaga.
        let mut fr_sem = fr.clone();
        fr_sem.fuel = vec![0.0; cells];
        fr_sem.burn = vec![0.0; cells];
        let img_sem_fuel = render_volume(&fr_sem, &cfg, &cam, &o, None).unwrap();
        assert!(imagem_finita(&img_sem_fuel));
        assert_eq!(lum(&img_sem_fuel), 0.0);
        assert_eq!(
            img_sem_fuel.alpha.iter().copied().fold(0.0f32, f32::max),
            0.0
        );

        // Fogo desligado na config ignora o combustível e as opções de fogo.
        let mut cfg_off = cfg.clone();
        cfg_off.fire.enabled = false;
        let img_off = render_volume(&fr, &cfg_off, &cam, &o, None).unwrap();
        assert!(imagem_finita(&img_off));
        assert_eq!(lum(&img_off), 0.0);

        // Determinismo bit a bit.
        let img_fogo2 = render_volume(&fr, &cfg, &cam, &o, None).unwrap();
        assert_eq!(img_fogo, img_fogo2);

        // Com fumaça, a chama soma brilho à cena.
        let mut o_fum = opts_render_teste(w, h);
        o_fum.emission = 0.0;
        o_fum.albedo = 0.9;
        o_fum.erode = 0.0;
        o_fum.sun_color = [1.0, 1.0, 1.0];
        o_fum.sky_ambient = [0.1, 0.1, 0.1];
        let mut fr_fum = fr.clone();
        fr_fum.density = vec![0.3; cells];
        let mut o_fum_sem = o_fum.clone();
        o_fum_sem.fire_emission = 0.0;
        let img_fum_sem = render_volume(&fr_fum, &cfg, &cam, &o_fum_sem, None).unwrap();
        let img_fum_com = render_volume(&fr_fum, &cfg, &cam, &o_fum, None).unwrap();
        assert!(imagem_finita(&img_fum_sem) && imagem_finita(&img_fum_com));
        assert!(
            lum(&img_fum_com) > lum(&img_fum_sem) * 1.05,
            "chama deveria somar brilho à fumaça: {} -> {}",
            lum(&img_fum_sem),
            lum(&img_fum_com)
        );

        // Frame sem combustível e com fogo ligado tem o mesmo render do fogo desligado.
        let img_fogo_sem = render_volume(&fr_sem, &cfg, &cam, &o_fum, None).unwrap();
        let img_off_sem = render_volume(&fr_sem, &cfg_off, &cam, &o_fum, None).unwrap();
        assert_eq!(img_fogo_sem, img_off_sem);
    }

    #[test]
    fn cache_v1_v2_roundtrip_e_compatibilidade() {
        // v1: fogo desligado; metadados sem os campos novos (legado) e payload de 2 campos.
        let cfg_off = cfg_teste();
        let mut sim = SmokeSim::new(cfg_off.clone()).unwrap();
        sim.advance_to(2, dt()).unwrap();
        let mut c1 = SmokeCache::new(&sim);
        c1.capture(&sim, 0).unwrap();
        c1.capture(&sim, sim.frame()).unwrap();
        let b1 = c1.to_bytes().unwrap();
        assert_eq!(versao_cache(&b1), CACHE_VERSION_V1);
        let meta_len = u32::from_le_bytes([b1[10], b1[11], b1[12], b1[13]]) as usize;
        let meta_txt = std::str::from_utf8(&b1[14..14 + meta_len]).unwrap();
        assert!(
            !meta_txt.contains("\"fire\""),
            "v1 legado sem fire: {meta_txt}"
        );
        assert!(
            !meta_txt.contains("\"fuel\""),
            "v1 legado sem fuel: {meta_txt}"
        );
        let l1 = SmokeCache::from_bytes(&b1).unwrap();
        assert_eq!(l1.to_bytes().unwrap(), b1);
        assert_eq!(l1.config(), c1.config());
        assert!(l1
            .frames()
            .iter()
            .all(|f| f.fuel.is_empty() && f.burn.is_empty()));
        assert_eq!(l1.frame_fuel_at(2, 1.0, 1.0, 1.0), Some(0.0));

        // v2: fogo ligado; fuel/burn por frame preservados bit a bit.
        let mut cfg = cfg_fogo_teste();
        cfg.noise_strength = 0.0;
        cfg.fire.burn_rate = 3.0;
        cfg.emitter.enabled = true;
        cfg.emitter.stiffness = 20.0;
        cfg.emitter.velocity_stiffness = 0.0;
        cfg.emitter.velocity = [0.0; 3];
        cfg.emitter.temperature = 2.0;
        cfg.emitter.fuel = 1.0;
        let mut simf = SmokeSim::new(cfg.clone()).unwrap();
        let mut c2 = SmokeCache::new(&simf);
        c2.capture(&simf, 0).unwrap();
        simf.step(dt()).unwrap();
        c2.capture(&simf, simf.frame()).unwrap();
        simf.step(dt()).unwrap();
        c2.capture(&simf, simf.frame()).unwrap();
        let b2 = c2.to_bytes().unwrap();
        assert_eq!(versao_cache(&b2), CACHE_VERSION_V2);
        let l2 = SmokeCache::from_bytes(&b2).unwrap();
        assert_eq!(l2.config(), c2.config());
        assert_eq!(l2.len(), c2.len());
        for (a, b) in c2.frames().iter().zip(l2.frames().iter()) {
            assert_eq!(a.frame, b.frame);
            assert_eq!(a.time.to_bits(), b.time.to_bits());
            for (x, y) in [
                (&a.density, &b.density),
                (&a.temperature, &b.temperature),
                (&a.fuel, &b.fuel),
                (&a.burn, &b.burn),
            ] {
                assert_eq!(x.len(), y.len());
                assert!(
                    x.iter()
                        .zip(y.iter())
                        .all(|(p, q)| p.to_bits() == q.to_bits()),
                    "roundtrip v2 deveria ser bit a bit"
                );
            }
        }
        assert_eq!(l2.to_bytes().unwrap(), b2);
        assert!(l2.frames().iter().any(|f| f.fuel.iter().any(|&v| v > 0.0)));
        assert!(l2.frames().iter().any(|f| f.burn.iter().any(|&v| v > 0.0)));

        let path = temp_path("fogo_v2");
        c2.write(&path).unwrap();
        let ldisco = SmokeCache::read(&path).unwrap();
        assert_eq!(ldisco.to_bytes().unwrap(), b2);
        let _ = fs::remove_file(&path);

        // Restauração de frame v2 no simulador e render do frame do cache.
        let mut sim_restore = SmokeSim::new(l2.config().clone()).unwrap();
        let fr = l2.get(1).unwrap().clone();
        sim_restore.load_frame(&fr).unwrap();
        let f = sim_restore.fields();
        assert!(f
            .fuel
            .iter()
            .zip(fr.fuel.iter())
            .all(|(x, y)| x.to_bits() == y.to_bits()));
        assert!(f
            .burn
            .iter()
            .zip(fr.burn.iter())
            .all(|(x, y)| x.to_bits() == y.to_bits()));
        assert!(tudo_finito(&sim_restore));
        let cam = cam_render(8, 6);
        let opts = opts_render_teste(8, 6);
        let img_cache = l2.render_frame(1, &cam, &opts, None).unwrap();
        assert!(imagem_finita(&img_cache));

        // Corrupção/truncamento v2 e vetor de fuel de tamanho errado.
        let mut bad = b2.clone();
        let last = bad.len() - 1;
        bad[last] ^= 0xFF;
        assert!(matches!(
            SmokeCache::from_bytes(&bad),
            Err(SmokeError::InvalidCache(ref m)) if m.contains("checksum")
        ));
        let mut badfr = fr.clone();
        badfr.fuel.pop();
        assert!(
            matches!(c2.clone().push(badfr.clone()), Err(SmokeError::InvalidCache(ref m)) if m.contains("esperado"))
        );
        let mut cam_frame = badfr;
        cam_frame.frame = 0;
        assert!(matches!(
            render_volume(&cam_frame, l2.config(), &cam, &opts, None),
            Err(SmokeError::InvalidCache(_))
        ));
    }

    #[test]
    fn fogo_validacao_e_casos_patologicos_sem_nan() {
        let base = cfg_fogo_teste();
        let mut casos: Vec<(&str, SmokeConfig)> = Vec::new();
        let mut c = base.clone();
        c.fire.ignition_temperature = -0.1;
        casos.push(("ignition_temperature", c));
        let mut c = base.clone();
        c.fire.fuel_emission = -1.0;
        casos.push(("fuel_emission", c));
        let mut c = base.clone();
        c.fire.burn_rate = f32::NAN;
        casos.push(("burn_rate", c));
        let mut c = base.clone();
        c.fire.heat_release = -1.0;
        casos.push(("heat_release", c));
        let mut c = base.clone();
        c.fire.soot = f32::INFINITY;
        casos.push(("soot", c));
        let mut c = base.clone();
        c.fire.density_consumption = -0.5;
        casos.push(("density_consumption", c));
        let mut c = base.clone();
        c.fire.cooling_extra = f32::NAN;
        casos.push(("cooling_extra", c));
        let mut c = base.clone();
        c.fire.fuel_dissipation = -1.0;
        casos.push(("fuel_dissipation", c));
        let mut c = base.clone();
        c.fire.max_temperature = f32::NEG_INFINITY;
        casos.push(("max_temperature", c));
        let mut c = base.clone();
        c.emitter.fuel = -0.1;
        casos.push(("emitter.fuel", c));
        for (nome, cfg) in casos {
            match SmokeSim::new(cfg) {
                Err(SmokeError::InvalidConfig(m)) => {
                    assert!(m.contains(nome), "mensagem sem {nome}: {m}")
                }
                other => panic!("{nome}: esperava InvalidConfig, veio {other:?}"),
            }
        }

        // Opções de render de fogo inválidas.
        let mut cfg_r = cfg_render_teste();
        cfg_r.fire.enabled = true;
        let cells = cfg_r.nx * cfg_r.ny * cfg_r.nz;
        let fr = frame_uniforme(&cfg_r, 1.0, 2.0);
        let cam = cam_render(8, 6);
        let mut o_bad = opts_render_teste(8, 6);
        o_bad.fire_emission = -1.0;
        assert!(matches!(
            render_volume(&fr, &cfg_r, &cam, &o_bad, None),
            Err(SmokeError::InvalidConfig(_))
        ));
        let mut o_bad = opts_render_teste(8, 6);
        o_bad.fire_glow = f32::NAN;
        assert!(matches!(
            render_volume(&fr, &cfg_r, &cam, &o_bad, None),
            Err(SmokeError::InvalidConfig(_))
        ));

        // Frame com fuel de tamanho errado no render.
        let mut fr_bad = frame_zerado(&cfg_r, 0);
        fr_bad.density = vec![0.1; cells];
        fr_bad.temperature = vec![1.0; cells];
        fr_bad.fuel = vec![1.0; cells - 1];
        fr_bad.burn = vec![0.0; cells];
        assert!(matches!(
            render_volume(&fr_bad, &cfg_r, &cam, &opts_render_teste(8, 6), None),
            Err(SmokeError::InvalidCache(_))
        ));

        // Parâmetros extremos + lixo não finito: nada de NaN/Inf/panic.
        let mut cfg = cfg_fogo_teste();
        cfg.fire.burn_rate = 1e30;
        cfg.fire.heat_release = f32::MAX;
        cfg.fire.soot = 1e30;
        cfg.fire.density_consumption = 1e30;
        cfg.fire.max_temperature = 16.0;
        let mut sim = SmokeSim::new(cfg.clone()).unwrap();
        preencher_uniforme_fogo(&mut sim, 1.0, 2.0, 1.0);
        sim.fuel[0] = f32::NAN;
        sim.temperature[0] = f32::INFINITY;
        sim.density[0] = f32::NEG_INFINITY;
        sim.burn[0] = f32::NAN;
        sim.step(dt()).unwrap();
        assert!(tudo_finito(&sim));
        let st = sim.stats();
        assert!(st.fuel.is_finite() && st.burn_rate.is_finite());
        assert!(st.heat_release.is_finite() && st.energy.is_finite());
        assert!(st.max_temperature <= 16.0 + 1e-4);
        assert!(st.mass.is_finite() && st.mass >= 0.0);

        // Render com lixo não finito no frame e fogo ligado: imagem finita.
        let mut cfg_render = cfg_r.clone();
        cfg_render.fire.enabled = true;
        let mut fr_lixo = frame_uniforme(&cfg_render, 1.0, 2.0);
        fr_lixo.fuel = vec![1.0; cells];
        fr_lixo.burn = vec![2.0; cells];
        fr_lixo.density[0] = f32::NAN;
        fr_lixo.temperature[1] = f32::INFINITY;
        fr_lixo.fuel[2] = f32::NAN;
        fr_lixo.burn[3] = f32::INFINITY;
        let mut o = opts_render_teste(16, 12);
        o.fire_emission = 1.0;
        o.fire_glow = 1.0;
        let img = render_volume(&fr_lixo, &cfg_render, &cam_render(16, 12), &o, None).unwrap();
        assert!(imagem_finita(&img));
    }

    /// Helper de teste: desliga o empuxo (alpha = beta = 0).
    fn sem_empuxo(c: &mut SmokeConfig) {
        c.alpha = 0.0;
        c.beta = 0.0;
    }

    // ---------------------------------------------------------------- paridade steam_sim/steam

    #[test]
    fn steam_sim_dimensoes_e_parametros_exatos() {
        let presets: [(f32, f32, f32, f32, f32, f32, f32, u32); 3] = [
            (16.0, 11.0, 18.0, 1.25, 4.2, 0.62, 0.5, 3),
            (13.0, 9.0, 15.0, 0.62, 5.0, 0.50, 0.7, 11),
            (17.0, 11.0, 14.0, 1.6, 2.6, 0.55, 0.55, 29),
        ];
        // Dimensões reais do Mantaflow/Blender 5.3.1 (smoke_validate::MANTAFLOW_VILLAGE_DIMS).
        let dims20 = [[18usize, 12, 20], [17, 12, 20], [20, 13, 16]];
        for (v, &(sx, sy, sz, r, vel, wind, flick, seed)) in presets.iter().enumerate() {
            let c = SmokeConfig::steam_sim(v, 20).expect("variante válida");
            assert_eq!(c.size, [sx, sy, sz]);
            assert_eq!(c.origin, [-2.6, -sy * 0.5, -0.3]);
            assert_eq!([c.nx, c.ny, c.nz], dims20[v], "dims variante {v}");
            assert_eq!(c.fps, 24.0);
            assert_eq!(c.time_scale, 1.0);
            assert_eq!(c.alpha, 0.35);
            assert_eq!(c.beta, 1.5);
            assert_eq!(c.vorticity, 0.18);
            assert!(c.dissolve_smoke);
            assert_eq!(c.dissolve_speed, 78.0);
            assert!(c.dissolve_log);
            assert_eq!(c.boundaries, Boundaries::open());
            assert_eq!(c.cfl_condition, 4.0);
            assert_eq!(c.max_substeps, 4);
            assert!(c.use_noise);
            assert_eq!(c.noise_scale, 2.0);
            assert_eq!(c.noise_strength, 1.6);
            assert_eq!(c.noise_pos_scale, 1.6);
            assert_eq!(c.noise_time_anim, 0.25);
            assert_eq!(c.seed, seed);
            assert_eq!(c.keyframe_rng, KeyframeRng::PythonMt19937);
            assert_eq!(c.steam_frames, STEAM_SIM_DEFAULT_FRAMES);
            assert_eq!(c.wind_flow, 0.6);
            assert_eq!(c.wind_noise, 1.2);
            assert_eq!(c.wind_coupling, 0.6);
            assert_eq!(c.wind_keyframe_interval, 30);
            assert_eq!(c.wind_variation, 1.0);
            assert_eq!(c.turbulence, 1.5);
            assert_eq!(c.turbulence_scale, 2.2);
            assert_eq!(c.turbulence_flow, 0.4);
            let e = &c.emitter;
            assert!(e.enabled);
            assert_eq!(e.center, [0.0, 0.0, 0.35]);
            assert_eq!(e.radius, r);
            assert_eq!(e.flatten, 0.25);
            assert_eq!(e.density, 1.0);
            assert_eq!(e.temperature, 1.6);
            assert_eq!(e.velocity, [0.0, 0.0, vel]);
            assert_eq!(e.subframes, 2);
            assert_eq!(e.texture_size, 1.0);
            assert_eq!(e.flicker, flick);
            assert_eq!(e.flicker_interval, 8);
            assert_eq!(e.boil_scale, r * 0.75);
            assert_eq!(e.texture_contrast, 2.4);
            // WIND: rotação 84° em Y do +Z → (sin84°, 0, cos84°), magnitude wind·3 (escala
            // de velocidade do solver, a mesma de village).
            let ang = 84.0f32.to_radians();
            let esperado = [wind * 3.0 * ang.sin(), 0.0, wind * 3.0 * ang.cos()];
            for k in 0..3 {
                assert!((c.wind[k] - esperado[k]).abs() < 1e-5);
            }
            assert_eq!(c.wind[1], 0.0);
            assert!(c.validate().is_ok());
        }
        // Regra de resolução: maior lado = resolution_max, demais proporcionais arredondados.
        let c128 = SmokeConfig::steam_sim(0, 128).unwrap();
        assert_eq!([c128.nx, c128.ny, c128.nz], [114, 78, 128]);
        let c64 = SmokeConfig::steam_sim(0, 64).unwrap();
        assert_eq!([c64.nx, c64.ny, c64.nz], [57, 39, 64]);
        let c2 = SmokeConfig::steam_sim(2, 64).unwrap();
        assert_eq!([c2.nx, c2.ny, c2.nz], [64, 41, 53]);
        // Mínimo 8 (resolution_max e cada eixo).
        let cmin = SmokeConfig::steam_sim(0, 0).unwrap();
        assert_eq!([cmin.nx, cmin.ny, cmin.nz], [8, 8, 8]);
        let cmin2 = SmokeConfig::steam_sim(1, 4).unwrap();
        assert!(cmin2.nx >= 8 && cmin2.ny >= 8 && cmin2.nz >= 8);
        assert!(SmokeConfig::steam_sim(3, 20).is_none());
        // NF explícito altera só o stream das keyframes (e fica registrado).
        let c60 = SmokeConfig::steam_sim_frames(0, 20, 60).unwrap();
        assert_eq!(c60.steam_frames, 60);
        assert_eq!(c60.emitter.flicker, 0.5);
    }

    #[test]
    fn py_random_fiel_ao_cpython() {
        let esperados: [([u64; 12], [f64; 12]); 3] = [
            (
                [3; 12],
                [
                    0.23796462709189137,
                    0.5442292252959519,
                    0.36995516654807925,
                    0.6039200385961945,
                    0.625720304108054,
                    0.06552885923981311,
                    0.013167991554874137,
                    0.83746908209646,
                    0.25935401432800764,
                    0.23433096104669637,
                    0.9956448355104628,
                    0.47026350752244794,
                ],
            ),
            (
                [11; 12],
                [
                    0.4523795535098186,
                    0.559772386080496,
                    0.9242105840237294,
                    0.4656500700997733,
                    0.5078412730622711,
                    0.587384828849897,
                    0.18466034385487662,
                    0.5119086390418055,
                    0.6298827202168019,
                    0.7929768725199526,
                    0.09412345622921847,
                    0.3034012626245255,
                ],
            ),
            (
                [29; 12],
                [
                    0.5481190538116991,
                    0.34583182333805484,
                    0.8448510885666276,
                    0.2885974354053432,
                    0.5103450263087496,
                    0.34381427908625817,
                    0.4154939280349922,
                    0.9738587963010673,
                    0.10373268907830357,
                    0.4447032857849972,
                    0.22480756642724742,
                    0.34956656460106916,
                ],
            ),
        ];
        for (seed, vals) in esperados {
            let mut r = PyRandom::new(seed[0]);
            for (i, &esperado) in vals.iter().enumerate() {
                let got = r.random();
                assert!(
                    (got - esperado).abs() < 1e-15,
                    "seed {} saída {i}: {got} vs {esperado}",
                    seed[0]
                );
            }
        }
        // Semente 0 (key = [0]) e semente multi-palavra (2^32) — init_by_array fiel.
        let mut r0 = PyRandom::new(0);
        let v0: Vec<f64> = (0..5).map(|_| r0.random()).collect();
        let e0 = [
            0.8444218515250481,
            0.7579544029403025,
            0.420571580830845,
            0.25891675029296335,
            0.5112747213686085,
        ];
        for (a, b) in v0.iter().zip(e0.iter()) {
            assert!((a - b).abs() < 1e-15);
        }
        let mut rbig = PyRandom::new(1u64 << 32);
        let vbig: Vec<f64> = (0..3).map(|_| rbig.random()).collect();
        let ebig = [0.11299430095636409, 0.41782886486292836, 0.0166763664992291];
        for (a, b) in vbig.iter().zip(ebig.iter()) {
            assert!((a - b).abs() < 1e-15);
        }
    }

    #[test]
    fn steam_keyframes_fieis_ao_script_e_interpolacao() {
        let t430 = SteamKeyframeTable::from_params(3, 0.5, 430);
        assert_eq!(t430.emitter.len(), 55);
        assert_eq!(t430.wind.len(), 16);
        assert_eq!(t430.emitter[0].frame, 1);
        assert!((t430.emitter[0].texture_offset - 0.11).abs() < 1e-6);
        assert!((t430.emitter[0].density - 0.8810176849365234).abs() < 1e-6);
        assert_eq!(t430.emitter[1].frame, 9);
        assert!((t430.emitter[1].texture_offset - 0.99).abs() < 1e-6);
        assert!((t430.emitter[1].density - 0.727885365486145).abs() < 1e-6);
        assert_eq!(t430.emitter[54].frame, 433);
        assert!((t430.emitter[54].density - 0.6643632054328918).abs() < 1e-5);
        assert_eq!(t430.wind[0].frame, 1);
        assert!((t430.wind[0].factor - 0.8141697645187378).abs() < 1e-6);
        assert_eq!(t430.wind[1].frame, 31);
        assert!((t430.wind[1].factor - 1.3024462461471558).abs() < 1e-6);
        assert_eq!(t430.wind[15].frame, 451);
        assert!((t430.wind[15].factor - 0.9873232841491699).abs() < 1e-6);

        // Mesma seed/NF=60: 9 chaves de flicker (mesmos primeiros valores) e wind stream
        // deslocado por 9 draws (primeira rajada 0.86403... vs 0.81416... com NF=430).
        let t60 = SteamKeyframeTable::from_params(3, 0.5, 60);
        assert_eq!(t60.emitter.len(), 9);
        assert_eq!(t60.wind.len(), 3);
        assert!((t60.emitter[0].density - 0.8810176849365234).abs() < 1e-6);
        assert_eq!(t60.emitter[8].frame, 65);
        assert!((t60.emitter[8].density - 0.8703230023384094).abs() < 1e-6);
        assert!((t60.wind[0].factor - 0.8640316724777222).abs() < 1e-6);
        assert!((t60.wind[1].factor - 1.39695143699646).abs() < 1e-6);
        assert!((t60.wind[2].factor - 1.0291844606399536).abs() < 1e-6);

        // Outras seeds dos presets.
        let t1 = SteamKeyframeTable::from_params(11, 0.7, 430);
        assert!((t1.emitter[0].density - 0.6833342909812927).abs() < 1e-5);
        assert!((t1.emitter[2].density - 0.3530525863170624).abs() < 1e-5);
        assert!((t1.wind[0].factor - 0.9781970977783203).abs() < 1e-5);
        let t2 = SteamKeyframeTable::from_params(29, 0.55, 430);
        assert!((t2.emitter[0].density - 0.6985345482826233).abs() < 1e-5);
        assert!((t2.emitter[8].density - 0.9429470300674438).abs() < 1e-5);
        assert!((t2.wind[0].factor - 1.2140403985977173).abs() < 1e-5);

        // Curvas Bézier auto-clamped (CONT_ACCEL) do Blender: valores extraídos offline para
        // NF=430 (variante 0) nos frames 5 e 16. O offset em f5 não é linear (ease-in do
        // handle horizontal da primeira chave) e o vento em f16 também não (suavização global
        // das 16 chaves de rajada).
        let (off5, den5) = t430.emitter_at(5);
        assert!((off5 - 0.4105256).abs() < 1e-4, "offset f5={off5}");
        assert!((den5 - 0.8044516).abs() < 1e-4, "densidade f5={den5}");
        assert!((off5 - 0.55).abs() > 0.1, "Bézier não deve ser linear");
        assert_eq!(t430.emitter_at(0), t430.emitter_at(1));
        assert_eq!(t430.emitter_at(10_000), t430.emitter_at(433));
        // Frame 16 do vento em NF=430 (Blender offline): a curva Bézier não é linear porque
        // o handle da chave 31 é suavizado globalmente (CONT_ACCEL); strength = 0.63922572.
        let w16 = t430.wind_factor_at(16);
        assert!((w16 - 1.031009227998795).abs() < 1e-4, "wind f16={w16}");
        assert!((w16 * 0.62 - 0.6392257213592529).abs() < 1e-4);
        assert_eq!(t430.wind_factor_at(0), t430.wind_factor_at(1));
        assert_eq!(t430.wind_factor_at(10_000), t430.wind_factor_at(451));

        // Config steam_sim usa a mesma tabela e respeita NF.
        let c = SmokeConfig::steam_sim_frames(0, 20, 430).unwrap();
        assert!((c.steam_emitter_at(1).1 - 0.8810176849365234).abs() < 1e-6);
        assert!((c.steam_emitter_at(1).0 - 0.11).abs() < 1e-6);
        assert!((c.steam_wind_factor_at(1) - 0.8141697645187378).abs() < 1e-6);
        let vel = c.steam_wind_velocity_at(1);
        assert!((vel[0] - c.wind[0] * 0.8141697645187378).abs() < 1e-5);
        assert!((vel[2] - c.wind[2] * 0.8141697645187378).abs() < 1e-5);
        let c60 = SmokeConfig::steam_sim_frames(0, 20, 60).unwrap();
        assert!((c60.steam_wind_factor_at(1) - 0.8640316724777222).abs() < 1e-6);
    }

    #[test]
    fn steam_fcurves_bezier_auto_clamped_contra_ref() {
        // Valida o avaliador Bézier auto-clamped (handles AUTO_CLAMPED + CONT_ACCEL, port de
        // `BKE_fcurve_handles_recalc_ex`/`calchandleNurb_intern`/`bezier_handle_calc_smooth_fcurve`)
        // contra os valores frame a frame que o Blender 5.3.1 gravou nas fixtures reais
        // (`steam_ref`), para as 3 variantes × 16 frames × 3 curvas.
        // Tolerância 1e-4: os valores de referência são f32 arredondados (~7 dígitos) e o
        // solver tridiagonal/port usa f32 como o Blender; erro sistemático observado <1e-5.
        for (v, var) in crate::steam_ref::STEAM_REF_VARIANTS.iter().enumerate() {
            let cfg = SmokeConfig::steam_sim_frames(v, 32, 16).expect("preset steam");
            let table = cfg.steam_keyframes();
            for frame in 1..=16u32 {
                let idx = (frame - 1) as usize;
                let (off, den) = cfg.steam_emitter_at(frame);
                let r_off = var.emitter_texture_offset_by_frame[idx];
                let r_den = var.emitter_density_by_frame[idx];
                assert!(
                    (off - r_off).abs() < 1e-4,
                    "V{v} f{frame} texture_offset: got {off} ref {r_off}"
                );
                assert!(
                    (den - r_den).abs() < 1e-4,
                    "V{v} f{frame} density: got {den} ref {r_den}"
                );
                // `strength = wind · (0.7 + 0.7·random())` = `wind · factor`; a fcurve do
                // Blender é sobre a força (escala positiva não muda handles/clamps).
                let w_got = cfg.steam_wind_factor_at(frame) * var.wind;
                let w_ref = var.wind_strength_by_frame[idx];
                assert!(
                    (w_got - w_ref).abs() < 1e-4,
                    "V{v} f{frame} wind_strength: got {w_got} ref {w_ref}"
                );
            }
            // Chaves exatas (a curva passa pelos pontos de controle) e extremidades constantes.
            for (k, key) in var.emitter_density_keys.iter().enumerate() {
                let f = key.frame;
                assert!((cfg.steam_emitter_at(f).1 - key.value).abs() < 1e-6);
                if k == 0 {
                    assert_eq!(cfg.steam_emitter_at(0), cfg.steam_emitter_at(1));
                }
            }
            for key in var.emitter_texture_offset_keys.iter() {
                assert!((cfg.steam_emitter_at(key.frame).0 - key.value).abs() < 1e-6);
            }
            for key in var.wind_strength_keys.iter() {
                assert!((cfg.steam_wind_factor_at(key.frame) * var.wind - key.value).abs() < 1e-6);
            }
            let last_e = table.emitter.last().unwrap().frame;
            assert_eq!(cfg.steam_emitter_at(10_000), cfg.steam_emitter_at(last_e));
            let last_w = table.wind.last().unwrap().frame;
            assert_eq!(
                cfg.steam_wind_factor_at(10_000),
                cfg.steam_wind_factor_at(last_w)
            );
        }
    }

    #[test]
    fn steam_clouds_texture_blender_offline() {
        // Amostras offline de `CloudsTexture.evaluate` (Blender 5.3.1 headless) com
        // `noise_scale = r·0.75` das 3 variantes, `contrast = 2.4`, `intensity = 1.0`,
        // `noise_basis = BLENDER_ORIGINAL`, `noise_type = SOFT_NOISE`, `noise_depth = 2`,
        // `use_clamp = False` (padrão do Blender: o valor pode ser negativo, como na amostra
        // da V1 em (-0.3, 0.22, 0.08)). Tolerância 3e-5 ≈ arredondamento f32 do port.
        let samples: [(f32, f32, f32, f32, f32); 12] = [
            (1.25 * 0.75, 0.0, 0.0, 0.0, 0.537046552),
            (1.25 * 0.75, 0.1, 0.2, 0.3, 0.321358204),
            (1.25 * 0.75, -0.2, 0.15, -0.1, 0.260197580),
            (1.25 * 0.75, 0.35, -0.25, 0.4, 0.500628948),
            (1.25 * 0.75, 0.05, 0.05, -0.1149, 0.482259572),
            (0.62 * 0.75, 0.0, 0.0, 0.0, 0.659286857),
            (0.62 * 0.75, 0.13, -0.17, 0.27, 0.413620353),
            (0.62 * 0.75, -0.3, 0.22, 0.08, -0.087206542),
            (1.6 * 0.75, 0.0, 0.0, 0.0, 0.190019488),
            (1.6 * 0.75, -0.04, 0.03, -0.08, 0.081161380),
            (1.6 * 0.75, 0.2, -0.15, 0.1, 0.325196207),
            (1.6 * 0.75, 0.01, 0.01, 0.02, 0.196213067),
        ];
        for (ns, x, y, z, expected) in samples {
            let got = blender_clouds_tin(ns, x, y, z, 2.4, 1.0);
            assert!(
                (got - expected).abs() < 3e-5,
                "CLOUDS({ns}, {x}, {y}, {z}) = {got}, Blender = {expected}"
            );
        }
        // Mesh do emissor: 24 segmentos × 12 anéis = 266 vértices e 528 triângulos, achatada.
        let tris = steam_emitter_triangles([2.0, 2.0, 0.5]);
        assert_eq!(tris.len(), 528);
        assert_eq!(tris.iter().flatten().count(), 528 * 3);
        // Do centro até a superfície achatada a menor distância é o semieixo Z (0.5).
        let d2 = steam_emitter_dist2([0.0, 0.0, 0.0], &tris);
        assert!((d2 - 0.25).abs() < 1e-3, "dist² centro-superfície = {d2}");
        // Ponto no plano z=0 além da borda: distância ~ (x - 2).
        let d2b = steam_emitter_dist2([3.0, 0.0, 0.0], &tris);
        assert!((d2b - 1.0).abs() < 0.05, "dist² borda = {d2b}");
    }

    #[test]
    fn steam_sim_emissor_vento_e_density_noise_deterministicos() {
        let cfg = SmokeConfig::steam_sim_frames(0, 12, 60).expect("preset");
        assert_eq!([cfg.nx, cfg.ny, cfg.nz], [11, 8, 12]);
        let mut a = SmokeSim::new(cfg.clone()).unwrap();
        let mut b = SmokeSim::new(cfg.clone()).unwrap();
        assert!(a.steam_keyframes().is_some());
        assert_eq!(a.steam_keyframes().unwrap().frames, 60);
        a.advance_to(10, 1.0 / 24.0).unwrap();
        b.advance_to(10, 1.0 / 24.0).unwrap();
        assert!(campos_bits_iguais(&a, &b));
        assert_eq!(a.stats(), b.stats());
        assert_eq!(a.frame(), 10);
        assert!(tudo_finito(&a));
        assert!(a.mass() > 0.0, "emissor steam deveria criar massa");
        // Amostra do density_noise aproximado e campo 2×.
        let p = cfg.emitter.center;
        let sd = a.sample_density_noise(p[0], p[1], p[2]);
        assert!(sd.is_finite() && sd >= 0.0);
        let fine = a.density_noise_field().expect("use_noise=true gera 2×");
        assert_eq!(fine.len(), 22 * 16 * 24);
        assert!(fine.iter().all(|v| v.is_finite() && *v >= 0.0));
        assert!(fine.iter().any(|&v| v > 0.0));
        let fa = a.fields();
        let sd_fields = fa.sample_density_noise(p[0], p[1], p[2]);
        let sd_sim = a.sample_density_noise(p[0], p[1], p[2]);
        assert_eq!(sd_fields.to_bits(), sd_sim.to_bits());
        assert_eq!(fa.density_noise_field().unwrap().len(), 22 * 16 * 24);
        assert_eq!(fa.density_noise_field().unwrap(), fine);

        let fr = a.snapshot(a.frame());
        let fr_fine = fr.density_noise_field(&cfg).expect("frame 2×");
        assert_eq!(fr_fine.len(), 22 * 16 * 24);
        assert!(fr_fine.iter().all(|v| v.is_finite()));
        assert_eq!(
            fr.sample_density_noise(&cfg, p[0], p[1], p[2]).to_bits(),
            sd_sim.to_bits()
        );

        // Cache v1 continua legível e preserva o config de paridade no roundtrip.
        let mut cache = SmokeCache::new(&a);
        cache.capture(&a, a.frame()).unwrap();
        let bytes = cache.to_bytes().unwrap();
        assert_eq!(versao_cache(&bytes), CACHE_VERSION_V1);
        let loaded = SmokeCache::from_bytes(&bytes).unwrap();
        assert_eq!(loaded.config().keyframe_rng, KeyframeRng::PythonMt19937);
        assert_eq!(loaded.config().steam_frames, 60);
        assert!(loaded.config().use_noise);
        assert_eq!(loaded.to_bytes().unwrap(), bytes);

        // use_noise=false ⇒ density_noise_field=None e sample = densidade base.
        let mut off_cfg = cfg.clone();
        off_cfg.use_noise = false;
        let mut off_sim = SmokeSim::new(off_cfg.clone()).unwrap();
        off_sim.step(1.0 / 24.0).unwrap();
        assert!(off_sim.density_noise_field().is_none());
        let off_fr = off_sim.snapshot(1);
        assert!(off_fr.density_noise_field(&off_cfg).is_none());
        assert!(
            (off_fr.sample_density_noise(&off_cfg, p[0], p[1], p[2])
                - off_sim.sample_density(p[0], p[1], p[2]))
            .abs()
                < 1e-6
        );
    }

    #[test]
    fn render_steam_style_formula_erode_glow_e_deterministico() {
        // Fórmula pura do steam.py.
        assert_eq!(steam_erode(0.2), 0.0);
        assert_eq!(steam_erode(STEAM_ERODE_BIAS), 0.0);
        let er = steam_erode(0.6);
        assert!((er - (0.6 - 0.39) * 0.84).abs() < 1e-6);
        // Borda fina é apagada; núcleo grosso permanece.
        assert_eq!(steam_density(0.15, er, 1.0, 1.0), 0.0);
        let thick = steam_density(0.9, er, 1.0, 1.0);
        assert!(thick > 0.0);
        assert!((thick - (0.9 - er) * 3.4).abs() < 1e-4);
        assert!((steam_density(0.9, er, 2.0, 1.0) - thick * 2.0).abs() < 1e-4);
        assert!((steam_density(0.9, er, 1.0, 2.0) - thick * 0.5).abs() < 1e-4);
        assert_eq!(steam_density(f32::NAN, er, 1.0, 1.0), 0.0);
        assert_eq!(steam_density(0.9, er, 1.0, 0.0), 0.0);
        assert_eq!(steam_noise_offset(0.0), [0.0, 0.0, 0.0]);
        let off24 = steam_noise_offset(24.0);
        assert!((off24[0] + 1.5).abs() < 1e-6);
        assert_eq!(off24[1], 0.0);
        assert!((off24[2] + 1.7).abs() < 1e-6);
        assert_eq!(STEAM_DEFAULT_GLOW, 0.045);
        assert_eq!(STEAM_ANISOTROPY, 0.45);
        assert_eq!(STEAM_SCATTER_COLOR, [0.96, 0.965, 0.975]);
        assert_eq!(STEAM_EMISSION_COLOR, [0.82, 0.88, 1.0]);

        let cfg = cfg_render_teste();
        let (w, h) = (16usize, 12usize);
        let cam = cam_render(w, h);
        let mut o = opts_render_teste(w, h);
        o.steam_style = true;
        o.steam_glow = STEAM_DEFAULT_GLOW;
        o.steam_density_user = 1.0;
        o.steam_scale = 1.0;
        o.albedo = 0.0;
        o.emission = 0.0;
        o.sun_color = [0.0; 3];
        o.sky_ambient = [0.0; 3];

        // Borda fina é erodida (quase some) e o núcleo grosso permanece.
        let fr_fina = frame_uniforme(&cfg, 0.15, 0.0);
        let fr_grossa = frame_uniforme(&cfg, 0.9, 0.0);
        let img_grossa = render_volume(&fr_grossa, &cfg, &cam, &o, None).unwrap();
        assert!(imagem_finita(&img_grossa));
        assert!(img_grossa.alpha.iter().any(|&a| a > 0.0));
        let img_fina = render_volume(&fr_fina, &cfg, &cam, &o, None).unwrap();
        assert!(imagem_finita(&img_fina));
        assert!(img_fina.alpha.iter().any(|&a| a == 0.0));
        assert!(
            img_fina.alpha.iter().copied().fold(0.0f32, f32::max)
                < img_grossa.alpha.iter().copied().fold(0.0f32, f32::max),
            "densidade fina deveria ser bem mais erodida que a grossa"
        );
        let soma_alpha_fina: f32 = img_fina.alpha.iter().sum();
        let soma_alpha_grossa: f32 = img_grossa.alpha.iter().sum();
        assert!(
            soma_alpha_fina < soma_alpha_grossa * 0.5,
            "erode deveria reduzir bordas finas: fina={soma_alpha_fina} grossa={soma_alpha_grossa}"
        );
        let total: f32 = img_grossa.rgb.iter().map(|p| p[0] + p[1] + p[2]).sum();
        assert!(total > 0.0, "glow do vapor deveria emitir luz");
        assert!(img_grossa.rgb.iter().any(|p| p[0] > 0.0));
        let total_fina: f32 = img_fina.rgb.iter().map(|p| p[0] + p[1] + p[2]).sum();
        assert!(
            total_fina.is_finite() && total > total_fina,
            "glow da camada fina deveria ser menor: fina={total_fina} grossa={total}"
        );

        // Cor de emissão (.82,.88,1) no pixel mais brilhante.
        let idx = img_grossa
            .rgb
            .iter()
            .enumerate()
            .max_by(|a, b| {
                let sa = a.1[0] + a.1[1] + a.1[2];
                let sb = b.1[0] + b.1[1] + b.1[2];
                sa.partial_cmp(&sb).unwrap()
            })
            .map(|(i, _)| i)
            .unwrap();
        let p = img_grossa.rgb[idx];
        assert!((p[1] / p[0] - 0.88 / 0.82).abs() < 2e-3);
        assert!((p[2] / p[0] - 1.0 / 0.82).abs() < 2e-3);

        // Glow 0 desliga emissão; dobrar glow dobra a emissão (linear).
        let mut o_sem = o.clone();
        o_sem.steam_glow = 0.0;
        let img_sem = render_volume(&fr_grossa, &cfg, &cam, &o_sem, None).unwrap();
        assert!(imagem_finita(&img_sem));
        assert_eq!(
            img_sem.rgb.iter().map(|p| p[0] + p[1] + p[2]).sum::<f32>(),
            0.0
        );
        assert!(img_sem.alpha.iter().any(|&a| a > 0.0));
        let mut o_2x = o.clone();
        o_2x.steam_glow = 2.0 * STEAM_DEFAULT_GLOW;
        let img_2x = render_volume(&fr_grossa, &cfg, &cam, &o_2x, None).unwrap();
        let total_2x: f32 = img_2x.rgb.iter().map(|p| p[0] + p[1] + p[2]).sum();
        assert!((total_2x / total - 2.0).abs() < 1e-3);

        // Determinístico bit a bit e sensível ao frame (offset do noise).
        let img_a = render_volume(&fr_grossa, &cfg, &cam, &o, None).unwrap();
        let img_b = render_volume(&fr_grossa, &cfg, &cam, &o, None).unwrap();
        assert_eq!(img_a, img_b);
        let mut fr_f24 = fr_grossa.clone();
        fr_f24.frame = 24;
        let img_f24 = render_volume(&fr_f24, &cfg, &cam, &o, None).unwrap();
        assert!(imagem_finita(&img_f24));
        assert!(img_f24 != img_grossa, "frame muda o offset do noise/erode");

        // Com a opção desligada, o render clássico não é afetado (fina tem alpha).
        let mut o_classico = o.clone();
        o_classico.steam_style = false;
        o_classico.erode = 0.0;
        let img_classico = render_volume(&fr_fina, &cfg, &cam, &o_classico, None).unwrap();
        assert!(img_classico.alpha.iter().any(|&a| a > 0.0));
        let mut o_classico2 = o_classico.clone();
        o_classico2.steam_glow = 9.0;
        o_classico2.steam_density_user = 0.0;
        let img_classico2 = render_volume(&fr_fina, &cfg, &cam, &o_classico2, None).unwrap();
        assert_eq!(img_classico, img_classico2);

        // Validação dos campos novos.
        let mut o_bad = o.clone();
        o_bad.steam_glow = -0.1;
        assert!(matches!(
            render_volume(&fr_grossa, &cfg, &cam, &o_bad, None),
            Err(SmokeError::InvalidConfig(_))
        ));
        let mut o_bad = o.clone();
        o_bad.steam_scale = 0.0;
        assert!(matches!(
            render_volume(&fr_grossa, &cfg, &cam, &o_bad, None),
            Err(SmokeError::InvalidConfig(_))
        ));
        let mut o_bad = o.clone();
        o_bad.steam_density_user = f32::NAN;
        assert!(matches!(
            render_volume(&fr_grossa, &cfg, &cam, &o_bad, None),
            Err(SmokeError::InvalidConfig(_))
        ));
    }

    #[test]
    fn steam_validacao_de_campos_novos() {
        let base = SmokeConfig::steam_sim(0, 20).unwrap();
        let casos: Vec<(&str, SmokeConfig)> = vec![
            ("time_scale", {
                let mut c = base.clone();
                c.time_scale = 0.0;
                c
            }),
            ("wind_flow", {
                let mut c = base.clone();
                c.wind_flow = -0.1;
                c
            }),
            ("wind_noise", {
                let mut c = base.clone();
                c.wind_noise = f32::NAN;
                c
            }),
            ("turbulence_flow", {
                let mut c = base.clone();
                c.turbulence_flow = -1.0;
                c
            }),
            ("emitter.subframes", {
                let mut c = base.clone();
                c.emitter.subframes = 0;
                c
            }),
            ("emitter.texture_size", {
                let mut c = base.clone();
                c.emitter.texture_size = 0.0;
                c
            }),
        ];
        for (nome, cfg) in casos {
            match SmokeSim::new(cfg) {
                Err(SmokeError::InvalidConfig(m)) => {
                    assert!(m.contains(nome), "mensagem sem {nome}: {m}")
                }
                other => panic!("{nome}: esperava InvalidConfig, veio {other:?}"),
            }
        }
        // Roundtrip JSON preserva os campos novos quando não padrão.
        let c = SmokeConfig::steam_sim_frames(1, 20, 60).unwrap();
        let js = serde_json::to_string(&c).unwrap();
        let back: SmokeConfig = serde_json::from_str(&js).unwrap();
        assert_eq!(back, c);
        assert!(js.contains("python_mt19937"));
        assert!(js.contains("use_noise"));
        assert!(js.contains("steam_frames"));
        // Config antiga sem os campos novos desserializa com defaults clássicos.
        let mut v: serde_json::Value = serde_json::from_str(&js).unwrap();
        let obj = v.as_object_mut().unwrap();
        obj.remove("keyframe_rng");
        obj.remove("steam_frames");
        obj.remove("use_noise");
        obj.remove("time_scale");
        obj.remove("wind_flow");
        obj.remove("wind_noise");
        obj.remove("turbulence_flow");
        if let Some(em) = obj.get_mut("emitter").and_then(|e| e.as_object_mut()) {
            em.remove("subframes");
            em.remove("texture_size");
        }
        let old: SmokeConfig = serde_json::from_value(v).unwrap();
        assert_eq!(old.keyframe_rng, KeyframeRng::SplitMix64);
        assert_eq!(old.steam_frames, 0);
        assert!(!old.use_noise);
        assert_eq!(old.time_scale, 1.0);
        assert_eq!(old.wind_flow, 0.6);
        assert_eq!(old.wind_noise, 1.2);
        assert_eq!(old.turbulence_flow, 0.4);
        assert_eq!(old.emitter.subframes, 2);
        assert_eq!(old.emitter.texture_size, 1.0);
    }

    #[test]
    fn steam_sim_paridade_contra_mantaflow_ref() {
        // Comparação direta contra as fixtures reais do Mantaflow/Blender
        // (`crate::steam_ref::STEAM_REF_V0/V1/V2`, 16 frames, resolution_max=32), rodando
        // `SmokeConfig::steam_sim_frames(v, 32, 16)` com `step(1/24)` e comparando os frames
        // 1, 8 e 16. Imprime as razões sim/ref e aplica as tolerâncias documentadas abaixo.
        //
        // Razões medidas (sim/ref, 3 variantes × frames 1/8/16) e tolerâncias adotadas:
        // - massa: 0,67–1,00× (tolerância multiplicativa 1,52×; o pior ponto é V0 f16, onde
        //   o inflow do Mantaflow ainda repõe mais massa no emissor que o nosso solver de
        //   1 subpasso; V1 fica em 0,92–1,00×);
        // - pico de densidade: 0,94–1,32× (1,35×; V1 f16 concentra mais o núcleo);
        // - temperatura máxima: 1,579–1,579 vs 1,579–1,589 (erro absoluto ≤ 0,02; a
        //   diferença residual é o dissolve/reaquecimento por subpassos do Mantaflow);
        // - energia térmica: 0,75–1,00× (1,34×);
        // - energia cinética: as fixtures gravam a velocidade do VDB em unidades de grade do
        //   Mantaflow (`v_grid = v_world·(res_max/max_size)·(1/(25·DT_DEFAULT))`, logo
        //   `v_world = v_grid·2,5·max_size/res_max`), enquanto o solver Rust usa m/s. A
        //   comparação justa converte a referência para energia física:
        //   `ref_phys = ref·(2,5·max_size/res_max)²·(dV_world/dx_ref³)`. Nessa base as razões
        //   ficam em 0,75–1,20× (tolerância 1,36×); a razão crua contra o número embutido
        //   fica em 1,36–1,78× e é impressa só como diagnóstico (é ~1/fator_vdb² ≈ 1,37–1,98×
        //   maior por construção de unidades);
        // - `density_noise` (aproximação procedural 2×, ganho 2,15): massa 0,67–1,01× e
        //   máximo 0,83–1,24× (tolerâncias 1,51× e 1,26×; o campo wavelet advectado real do
        //   Mantaflow não é reproduzido, só a ordem de grandeza e os picos);
        // - centroide: distância euclidiana ≤ 0,31 m (tolerância 0,35 m) e |dz| ≤ 0,27 m
        //   (0,28 m); no frame 1 o dz caiu de 0,17–0,46 m para ≤ 0,014 m e o X da V2 foi de
        //   −0,146 para −0,664 m (ref −0,664 m). O resíduo de ~0,1–0,18 m em X/Y inclui a
        //   convenção das fixtures (dx cúbico = max(size)/res para todos os eixos) contra as
        //   células anisotrópicas reais do solver (size/nx, size/ny, size/nz), além do campo
        //   de turbulência/vento determinístico diferente do ruído do Blender.
        let dentro = |got: f32, refe: f32, fator: f32| -> bool {
            got.is_finite() && refe > 0.0 && got > 0.0 && got <= refe * fator && refe <= got * fator
        };
        let frames_alvo = [(1usize, 1u32), (8, 8), (16, 16)];
        let mut falhas = Vec::new();
        for v in 0..3usize {
            let cfg = SmokeConfig::steam_sim_frames(v, 32, 16).expect("preset steam");
            let mut sim = SmokeSim::new(cfg.clone()).unwrap();
            let mut ultimo_frame = 0u32;
            println!(
                "variante {v}: dims={:?} origin={:?} size={:?} dx={}",
                sim.dims(),
                cfg.origin,
                cfg.size,
                sim.cell_size()[0]
            );
            for (frame, _) in frames_alvo {
                while ultimo_frame < frame as u32 {
                    let rep = sim.step(dt()).unwrap();
                    ultimo_frame += 1;
                    if ultimo_frame == frame as u32 {
                        println!(
                            "  f{frame} step substeps={} cfl={:.3}",
                            rep.substeps, rep.cfl
                        );
                    }
                }
                let st = sim.stats();
                let r = crate::steam_ref::steam_ref_frame(v as u8, frame as u32)
                    .expect("frame de referência");
                let c = sim.centroid().unwrap_or([0.0; 3]);
                let dz = c[2] - r.centroid[2];
                let dx = c[0] - r.centroid[0];
                let dy = c[1] - r.centroid[1];
                let fine = sim.density_noise_field().unwrap();
                let cellvol = sim.cell_size();
                // Converte a energia cinética da fixture (velocidade de grade do VDB) para a
                // base física do solver: v_world = v_grid·2.5·max_size/res_max e volume real
                // das células vs dx_ref³ = (max_size/res_max)³ usado nas fixtures.
                let max_size = cfg.size[0].max(cfg.size[1]).max(cfg.size[2]);
                let res_max = cfg.nx.max(cfg.ny).max(cfg.nz) as f32;
                let inv_vdb = 2.5 * max_size / res_max.max(1.0);
                let dx_ref = max_size / res_max.max(1.0);
                let dvol_ratio =
                    (cellvol[0] * cellvol[1] * cellvol[2]) / (dx_ref * dx_ref * dx_ref);
                let kin_ref_fisica = r.kinetic_energy * inv_vdb * inv_vdb * dvol_ratio;
                let kin_ratio_fisica = st.kinetic_energy / kin_ref_fisica;
                let dvol_n = (cellvol[0] * cellvol[1] * cellvol[2] / 8.0) as f64;
                let mass_noise: f32 = (fine.iter().map(|&x| x as f64).sum::<f64>() * dvol_n) as f32;
                let max_noise = fine.iter().copied().fold(0.0f32, f32::max);
                println!(
                    "V{v} f{frame:2}: mass {:.4}/{:.4} ({:.3}x) maxD {:.4}/{:.4} ({:.3}x) maxT {:.3}/{:.3} ({:.3}x) therm {:.2}/{:.2} ({:.3}x) kin {:.1}/{:.1} (crua {:.3}x, física {:.3}x vs {:.1}) cent [{:.3},{:.3},{:.3}]/[{:.3},{:.3},{:.3}] d=[{:.3},{:.3},{:.3}] noise mass {:.2}/{:.2} ({:.3}x) max {:.3}/{:.3} ({:.3}x)",
                    st.mass,
                    r.mass,
                    st.mass / r.mass,
                    st.max_density,
                    r.max_density,
                    st.max_density / r.max_density,
                    st.max_temperature,
                    r.max_temp,
                    st.max_temperature / r.max_temp,
                    st.thermal_energy,
                    r.thermal_energy,
                    st.thermal_energy / r.thermal_energy,
                    st.kinetic_energy,
                    r.kinetic_energy,
                    st.kinetic_energy / r.kinetic_energy,
                    kin_ratio_fisica,
                    kin_ref_fisica,
                    c[0],
                    c[1],
                    c[2],
                    r.centroid[0],
                    r.centroid[1],
                    r.centroid[2],
                    dx,
                    dy,
                    dz,
                    mass_noise,
                    r.mass_noise,
                    mass_noise / r.mass_noise,
                    max_noise,
                    r.max_density_noise,
                    max_noise / r.max_density_noise
                );
                let checar = |falhas: &mut Vec<String>,
                              nome: &str,
                              got: f32,
                              refe: f32,
                              fator: f32| {
                    if !dentro(got, refe, fator) {
                        falhas.push(format!(
                            "V{v} f{frame} {nome}: sim={got:.4} ref={refe:.4} razão={:.3} tolerância={fator:.2}×",
                            got / refe
                        ));
                    }
                };
                checar(&mut falhas, "massa", st.mass, r.mass, 1.52);
                checar(
                    &mut falhas,
                    "max_density",
                    st.max_density,
                    r.max_density,
                    1.35,
                );
                if !st.max_temperature.is_finite() || (st.max_temperature - r.max_temp).abs() > 0.02
                {
                    falhas.push(format!(
                        "V{v} f{frame} max_temp: sim={:.4} ref={:.4}",
                        st.max_temperature, r.max_temp
                    ));
                }
                checar(
                    &mut falhas,
                    "thermal_energy",
                    st.thermal_energy,
                    r.thermal_energy,
                    1.34,
                );
                if !dentro(st.kinetic_energy, kin_ref_fisica, 1.36) {
                    falhas.push(format!(
                        "V{v} f{frame} kinetic_energy física: sim={:.2} ref_phys={:.2} razão={:.3} (crua {:.3}) tolerância=1.36×",
                        st.kinetic_energy,
                        kin_ref_fisica,
                        kin_ratio_fisica,
                        st.kinetic_energy / r.kinetic_energy
                    ));
                }
                checar(&mut falhas, "mass_noise", mass_noise, r.mass_noise, 1.51);
                checar(
                    &mut falhas,
                    "max_density_noise",
                    max_noise,
                    r.max_density_noise,
                    1.26,
                );
                let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                if dist > 0.35 {
                    falhas.push(format!(
                        "V{v} f{frame} centroide: dist={dist:.3} m (d=[{dx:.3},{dy:.3},{dz:.3}])"
                    ));
                }
                if dz.abs() > 0.28 {
                    falhas.push(format!("V{v} f{frame} centroide z: dz={dz:.3} m"));
                }
            }
        }
        assert!(falhas.is_empty(), "falhas de paridade: {falhas:#?}");
    }
}
