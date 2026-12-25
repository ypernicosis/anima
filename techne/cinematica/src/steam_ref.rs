//! Referências offline reais do pipeline de vapor (`source/fx/steam_sim.py` + Mantaflow) do kit
//! `cinematic-blender-shots` — **paridade de parâmetros com o script real**, com resolução e
//! duração reduzidas para caberem em fixtures estáticas.
//!
//! Em vez de um domínio de gás simplificado (sem ruído, vento, turbulência ou *flicker*), este
//! módulo embute o resultado de um bake do **próprio `steam_sim.py`** rodado offline no Blender
//! 5.3.1 headless. O único arquivo do kit que é referência de vapor simulado é
//! `source/fx/steam_sim.py` (bake) + `source/fx/steam.py` (posicionamento/shader); o
//! `examples/village/fx/steam.py` é só um atalho para o fumo procedural sem simulação de
//! `examples/village/fx/smoke.py` e não entra nestas fixtures.
//!
//! # Referência exata × limite
//!
//! **Exato (medido do Blender 5.3.1/Mantaflow):**
//!
//! - As estatísticas por frame de [`STEAM_REF_V0`], [`STEAM_REF_V1`] e [`STEAM_REF_V2`]
//!   ([`SteamRefFrame`]), lidas dos `.vdb` gerados no bake: massa, centroide, energia térmica,
//!   energia cinética aproximada, densidade/temperatura máximas e os equivalentes do campo
//!   `density_noise` (massa, máximo e centroide da grade fina de ruído).
//! - As keyframes do emissor (`density` e `texture_offset` a cada 8 frames) e do vento
//!   (`strength` a cada 30 frames), geradas com o `random.seed(seed)` real do script e
//!   conferidas bit a bit (em `f32`) contra as fcurves do `.blend` salvo, para `NF = 16`.
//!   Também são embutidos os valores que as fcurves Bézier do Blender avaliam em cada um dos
//!   16 frames ([`SteamRefVariant::emitter_density_by_frame`], etc.).
//! - Os parâmetros de [`STEAM_REF_META`] (domínio, solver, emissor, vento, turbulência,
//!   cache, versão do Blender, data e tempos de bake).
//!
//! **Limite (documentado, não é igual ao filme):**
//!
//! - `resolution_max = 32` (o filme usa `128` via `source/fx/bake_all.sh`; o teste rápido do
//!   capítulo 8 usa `64`). As grades base medidas foram `28×20×32` (V0), `28×19×32` (V1) e
//!   `32×21×26` (V2); as grades de ruído têm o dobro em cada eixo (`noise_scale = 2`).
//! - `NF = 16` frames em 24 fps (0 a 0,67 s de simulação), contra 430 frames do filme
//!   (e 240/430 no `steam.py`). É o **transiente inicial**, não o regime estacionário que o
//!   filme amostra a partir do frame ~110.
//! - Os VDBs do Blender gravam `half float` (`is_saved_as_half_float=True`): os campos têm
//!   precisão de ~f16 (3–4 dígitos), e os números nas fixtures foram arredondados (~7 dígitos).
//! - A origem e o centro de célula seguem o modelo do M6: origem do cubo do domínio
//!   `(-2.6, -sy/2, -0.3)` e centro da célula `origem + (índice + 0,5)·dx`. Nos VDBs a
//!   transformação é só escala (sem translação) e os índices são absolutos no domínio.
//! - `kinetic_energy` é uma **aproximação** `½·Σ|v|²·dV` sem peso de densidade e sem correção
//!   de faces MAC (o grid `velocity` é `staggered`), igual à definição do módulo
//!   `smoke_validate`; serve para ordem de grandeza e tendência.
//! - `density_noise` **foi lido com sucesso** dos `noise/fluid_noise_XXXX.vdb` (ver abaixo).
//!   A massa do campo de ruído é ~1,95–2,68× a massa da densidade coarse em todos os frames
//!   medidos (o upres/wavelet do Mantaflow não conserva a soma do campo coarse); o valor
//!   embutido é o que o shader do `steam.py` realmente lê no atributo `density_noise`.
//!   O *eraser* procedural do shader (Noise Texture 3D + Mapping animado + clamps) **não**
//!   faz parte do bake e não está nestas fixtures.
//! - As fixtures não dependem de Blender, Python nem rede em tempo de execução ou de teste:
//!   são `const`/`static` Rust; os testes em `cfg(test)` só percorrem os números embutidos.
//!
//! # O que foi executado (captura offline)
//!
//! - **Blender 5.3.1** (build hash `6dba84d904e6`), macOS arm64 (Apple M3, 8 núcleos),
//!   `blender --background --factory-startup`, Python 3.13.13 e o módulo `openvdb` embutido
//!   (`openvdb.cpython-313-darwin.so`). Data da captura: 2026-12-25 (UTC).
//! - Réplica fiel de `source/fx/steam_sim.py` em script temporário: a única diferença em
//!   relação ao original é que `cache_directory` e o `.blend` salvo foram para um diretório
//!   temporário, e os argumentos foram `V=0/1/2`, `resolution_max=32`, `NF=16` (o original é
//!   invocado como `-- <variant> <res> <frames> [out]`, com `cache_type='ALL'`,
//!   `cache_data_format='OPENVDB'`, `openvdb_cache_compress_type='BLOSC'`).
//!   Todo o resto é idêntico: criação do domínio/emissor/vento/turbulência, valores de
//!   `domain_settings`, `flow_settings`, textura `CLOUDS`, keyframes com `random.seed(seed)`,
//!   `bpy.ops.fluid.bake_all()`.
//! - Tempos do `bpy.ops.fluid.bake_all()` medidos: **1,07 s** (V0), **0,81 s** (V1) e
//!   **0,80 s** (V2) para 16 frames em `resolution_max=32` (o relatório `Bake All complete`
//!   do Blender marcou 1,04 s / 0,78 s / 0,78 s). Cada cache OPENVDB ocupa ~1,3–1,4 MB.
//! - A leitura foi feita em outro script temporário rodando dentro do mesmo Blender com
//!   `openvdb.readAll()`: grids `density`, `temperature` e `velocity` em
//!   `data/fluid_data_XXXX.vdb`, e grid `density_noise` em `noise/fluid_noise_XXXX.vdb`.
//!   **Armadilha do binding `openvdb` do Blender 5.3.1:** `FloatGrid.copyToArray()` precisa
//!   de um array do tamanho da `file_base_resolution` do grid (domínio inteiro, índices
//!   absolutos); usar um array do tamanho da *bounding box ativa* retorna soma/valores errados
//!   (silenciosamente). A leitura foi validada contra `getConstAccessor().getValue((i,j,k))`.
//!
//! # Parâmetros do bake (os mesmos do `steam_sim.py`)
//!
//! - Domínio: cubo `size = (sx, sy, sz)` em `(sx/2 - 2.6, 0, sz/2 - 0.3)` → origem
//!   `(-2.6, -sy/2, -0.3)`; `domain_type='GAS'`, `alpha=0.35`, `beta=1.5`, `vorticity=0.18`,
//!   `use_dissolve_smoke=True`, `dissolve_speed=78`, `use_dissolve_smoke_log=True`,
//!   `use_noise=True`, `noise_scale=2`, `noise_strength=1.6`, `noise_pos_scale=1.6`,
//!   `noise_time_anim=0.25`, `use_adaptive_domain=False`, `time_scale=1.0`, `cfl_condition=4`,
//!   `use_adaptive_timesteps=True`, `timesteps_max=4`, as seis
//!   `use_collision_border_* = False` (fronteiras abertas), `cache_type='ALL'`,
//!   `cache_frame_start=1`, `cache_frame_end=NF`, `cache_data_format='OPENVDB'`,
//!   `openvdb_cache_compress_type='BLOSC'`, `fps=24`.
//! - Presets (os três do script):
//!   - **V0** "big fan exhaust": `size=(16,11,18)`, `r=1.25`, `vel=4.2`, `wind=0.62`,
//!     `flick=0.5`, `seed=3`.
//!   - **V1** "stack / vent": `size=(13,9,15)`, `r=0.62`, `vel=5.0`, `wind=0.50`,
//!     `flick=0.7`, `seed=11`.
//!   - **V2** "lazy wide leak": `size=(17,11,14)`, `r=1.6`, `vel=2.6`, `wind=0.55`,
//!     `flick=0.55`, `seed=29`.
//! - Emissor: UV sphere `radius=r` (24 segmentos, 12 anéis) em `(0, 0, 0.35)`, escala Z
//!   `0.25` aplicada; `FLOW`/`SMOKE`/`INFLOW`, `temperature=1.6`, `density=1.0`,
//!   `use_initial_velocity=True`, `velocity_coord=(0, 0, vel)`, `subframes=2`, textura
//!   `CLOUDS` com `noise_scale = r*0.75`, `contrast=2.4`, `use_texture=True`,
//!   `texture_size=1.0`. Com `random.seed(seed)`: para `k in range(1, NF+8, 8)` (frames
//!   **1, 9, 17** para `NF=16`), `texture_offset = k*0.11` e
//!   `density = max(0.12, 1 - flick*random.random())`.
//! - Vento: `WIND` em `(-4, 0, 6)`, rotação `(0, 84°, 0)`, `strength=wind`, `flow=0.6`,
//!   `noise=1.2`. Com o **mesmo** estado de `random` (depois dos sorteios do emissor), para
//!   `k in range(1, NF+30, 30)` (frames **1, 31** para `NF=16`),
//!   `strength = wind*(0.7 + 0.7*random.random())`.
//! - Turbulência: `TURBULENCE` em `(0, 0, 5)`, `strength=1.5`, `size=2.2`, `flow=0.4`,
//!   `seed=seed`.
//!
//! As keyframes exatas estão em [`SteamRefVariant::emitter_density_keys`],
//! [`SteamRefVariant::emitter_texture_offset_keys`] e
//! [`SteamRefVariant::wind_strength_keys`]. Elas valem para o bake de **16 frames** (o número
//! de sorteios do emissor muda o estado do `random` antes do vento; para `NF=430` do filme é
//! preciso rodar o mesmo laço do script com `NF=430`). Os valores em `f32` das keyframes
//! reproduzem exatamente as fcurves gravadas pelo Blender (o `random.random()` é avaliado em
//! `double` e atribuído a propriedades `float` do Blender).
//!
//! # Gradiente/fórmulas de integração
//!
//! Com `dx` = `file_voxel_size` do grid base (`max(size)/resolution_max`; ex.: 0,5625 na V0),
//! `dx_n = dx/noise_scale = dx/2` o voxel do `density_noise`, `dV = dx³`, `dV_n = dx_n³`,
//! e `pos(i) = origem + (i + 0,5)·dx`:
//!
//! - `mass = Σ density · dV` (densidade adimensional × m³);
//! - `centroid = Σ pos · density · dV / mass`;
//! - `thermal_energy = Σ temperature · dV` (o grid `temperature` do VDB OPENVDB corresponde ao
//!   `heat` do cache UNI/MNT3; a temperatura do inflow é 1,6);
//! - `kinetic_energy = ½ · Σ |v|² · dV` (soma dos três componentes escalares de `velocity`,
//!   sem correção MAC e sem multiplicar por densidade);
//! - `max_density` / `max_temp` = máximos de `density` / `temperature`;
//! - `mass_noise = Σ density_noise · dV_n`,
//!   `centroid_noise = Σ pos_n · density_noise · dV_n / mass_noise`,
//!   `max_density_noise = max(density_noise)`.
//!
//! # Ruído do Mantaflow (`use_noise`/wavelet) e o shader do `steam.py` (próximo passo)
//!
//! Com `use_noise=True`, o Mantaflow mantém uma grade de densidade mais fina (upres):
//! `noise_scale=2` dobra a resolução, `noise_strength=1.6` controla a amplitude do ruído
//! wavelet adicionado, `noise_pos_scale=1.6` a escala espacial e `noise_time_anim=0.25` a
//! taxa de animação no tempo. O Blender 5.3.1 grava essa grade no subdiretório `noise/`
//! (`fluid_noise_XXXX.vdb`, grid `density_noise`, voxel `dx/2`) — foi de lá que as colunas
//! `*_noise` saíram. O campo coarse continua em `data/fluid_data_XXXX.vdb`.
//!
//! O material de `source/fx/steam.py` (não faz parte do bake) lê exatamente esse VDB de ruído
//! e aplica, em coordenadas de objeto (`Texture Coordinate → Mapping` animado em
//! `(-1.5·k/24, 0, -1.7·k/24)` para `k=0..241`, interpolação linear):
//!
//! ```text
//! eraser  = clamp(NoiseTexture3D(coord) - 0.39, 0, 1) * 0.84
//! density = clamp(density_noise - eraser, 0, 1) * 3.4 * den / scale
//! ```
//!
//! com `NoiseTexture3D` Scale 1.15, Detail 5, Roughness 0.62, Distortion 0.9; a emissão é
//! `density * glow` (default do kit `0.045`), cor `(0.96, 0.965, 0.975)`, anisotropia `0.45`.
//! O posicionamento usa `ox = -2.6·scale`, `oy = -SY/2·scale` (o VDB tem origem no canto do
//! domínio; `SY = {0: 11, 1: 9, 2: 11}`), `z = at.z - 0.3·scale`, rotação Z e `frame_offset =
//! offset + 110`. As fixtures deste módulo cobrem o bake (incluindo `density_noise`); o
//! eraser/shader e o posicionamento ficam para o passo de render.
//!
//! # Observações dos dados medidos
//!
//! - V0 (fan): massa 2,049 → 8,848 m³-equivalente em 16 frames; centroide Z 0,624 → 1,178 m;
//!   `max_density` 0,549 → 0,617, com pico de 0,684 no frame 13; `max_temp` 1,579 → 1,586.
//! - V1 (vent): massa 0,718 → 2,402; Z 0,473 → 1,061 m; `max_density` 0,496 → 0,341;
//!   `max_temp` 1,579 → 1,589.
//! - V2 (leak): massa 0,323 → 4,709; Z 0,717 → 0,935 m; centroide X parte em −0,664 m
//!   (frames 1–7, com a textura `CLOUDS` concentrando a emissão do lado −X do disco largo,
//!   `r=1.6`) e salta para +0,03 m no frame 8, quando um *puff* grande entra (massa 0,42 →
//!   1,08 m³ no frame 8; `density` e `density_noise` concordam no centroide, então é
//!   comportamento real do bake, não erro de leitura). `max_density` 0,098 → 0,450.
//! - Em todas as variantes a energia térmica e a cinética aproximada sobem monotonicamente
//!   nos 16 frames, o centroide Z sobe (com pequenas oscilações locais), `mass_noise` é
//!   ~1,95–2,68× `mass` e `max_density_noise ≥ max_density`; `max_temp` fica em 1,579–1,589.
//! - As dimensões reais do VDB base (`round(size/dx)`) são menores/arredondadas: ex. V1 tem
//!   19 células em Y (8,906 m para um `size.y` nominal de 9 m). As posições usam `dx` e a
//!   origem do domínio, não o tamanho nominal.

/// Versão do Blender usada na captura offline.
pub const STEAM_REF_BLENDER_VERSION: &str = "5.3.1";

/// Data (UTC) da captura offline.
pub const STEAM_REF_CAPTURE_DATE: &str = "2026-12-25";

/// `resolution_max` usado no bake de referência (o filme usa [`STEAM_REF_FILM_RESOLUTION_MAX`]).
pub const STEAM_REF_RESOLUTION_MAX: u32 = 32;

/// `resolution_max` do bake do filme (`source/fx/bake_all.sh`: `$v 128 430`).
pub const STEAM_REF_FILM_RESOLUTION_MAX: u32 = 128;

/// Primeiro frame do cache de referência.
pub const STEAM_REF_FRAME_START: u32 = 1;

/// Último frame do cache de referência.
pub const STEAM_REF_FRAME_END: u32 = 16;

/// Frames por segundo da cena (`scene.render.fps`).
pub const STEAM_REF_FPS: u32 = 24;

/// Tempo medido de `bpy.ops.fluid.bake_all()` em segundos para V0, V1 e V2.
pub const STEAM_REF_BAKE_SECONDS: [f32; 3] = [1.07, 0.81, 0.80];

/// Estatística de um frame do bake Mantaflow/Blender (densidade coarse + campo de ruído).
///
/// Todos os valores foram medidos offline nos `.vdb` gerados pelo Blender 5.3.1; ver o doc do
/// módulo para fórmulas, unidades e limitações. As massas são `Σ campo · dV` (densidade
/// adimensional × m³); as energias são `Σ campo · dV` (temperatura × m³) e `½·Σ|v|²·dV`
/// (aproximada, sem MAC); os centroides estão em metros no espaço do mundo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SteamRefFrame {
    /// Número do frame no cache (1-based).
    pub frame: u32,
    /// Massa da densidade coarse: `Σ density · dx³`.
    pub mass: f32,
    /// Centroide ponderado pela densidade coarse, em metros.
    pub centroid: [f32; 3],
    /// Energia térmica: `Σ temperature · dx³`.
    pub thermal_energy: f32,
    /// Energia cinética aproximada: `½·Σ|v|²·dx³` (sem correção MAC).
    pub kinetic_energy: f32,
    /// Maior `density` no domínio (o VDB é gravado em half float).
    pub max_density: f32,
    /// Maior `temperature` (o `heat` do Mantaflow) no domínio.
    pub max_temp: f32,
    /// Massa do campo de ruído: `Σ density_noise · (dx/2)³`.
    pub mass_noise: f32,
    /// Maior `density_noise` no domínio (grade fina, voxel `dx/2`).
    pub max_density_noise: f32,
    /// Centroide ponderado por `density_noise`, em metros.
    pub centroid_noise: [f32; 3],
}

/// Keyframe escalar de uma fcurve do Blender (`frame`, `value`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SteamRefKey {
    /// Frame da keyframe.
    pub frame: u32,
    /// Valor da propriedade nesse frame (f32 do Blender).
    pub value: f32,
}

/// Parâmetros globais e metadados da captura offline (idênticos para V0, V1 e V2).
///
/// Os parâmetros do domínio, do emissor, do vento e da turbulência são os do
/// `source/fx/steam_sim.py`; as únicas diferenças do filme são `resolution_max`,
/// `frame_end` e o diretório de cache (ver o doc do módulo).
#[derive(Clone, Copy, Debug)]
pub struct SteamRefMeta {
    /// Versão do Blender (`5.3.1`).
    pub blender_version: &'static str,
    /// Hash do build do Blender (`6dba84d904e6`).
    pub blender_build_hash: &'static str,
    /// Data UTC da captura.
    pub capture_date: &'static str,
    /// Máquina/host da captura.
    pub host: &'static str,
    /// `domain_settings.resolution_max` usado (32).
    pub resolution_max: u32,
    /// `resolution_max` do filme (`bake_all.sh`: 128).
    pub film_resolution_max: u32,
    /// Primeiro frame do bake (1).
    pub frame_start: u32,
    /// Último frame do bake (16).
    pub frame_end: u32,
    /// `scene.render.fps` (24).
    pub fps: u32,
    /// `domain_settings.cache_type` (`ALL`).
    pub cache_type: &'static str,
    /// `domain_settings.cache_data_format` (`OPENVDB`).
    pub cache_data_format: &'static str,
    /// `domain_settings.openvdb_cache_compress_type` (`BLOSC`).
    pub openvdb_compress: &'static str,
    /// Os VDBs do Blender foram gravados em half float (`is_saved_as_half_float`).
    pub cache_half_float: bool,
    /// `domain_settings.domain_type` (`GAS`).
    pub domain_type: &'static str,
    /// `domain_settings.alpha` (0.35).
    pub alpha: f32,
    /// `domain_settings.beta` (1.5).
    pub beta: f32,
    /// `domain_settings.vorticity` (0.18).
    pub vorticity: f32,
    /// `domain_settings.use_dissolve_smoke` (`true`).
    pub use_dissolve_smoke: bool,
    /// `domain_settings.dissolve_speed` (78).
    pub dissolve_speed: f32,
    /// `domain_settings.use_dissolve_smoke_log` (`true`).
    pub use_dissolve_smoke_log: bool,
    /// `domain_settings.use_noise` (`true`).
    pub use_noise: bool,
    /// `domain_settings.noise_scale` (2 → grade fina 2×).
    pub noise_scale: f32,
    /// `domain_settings.noise_strength` (1.6).
    pub noise_strength: f32,
    /// `domain_settings.noise_pos_scale` (1.6).
    pub noise_pos_scale: f32,
    /// `domain_settings.noise_time_anim` (0.25).
    pub noise_time_anim: f32,
    /// `domain_settings.use_adaptive_domain` (`false`).
    pub use_adaptive_domain: bool,
    /// `use_collision_border_*`: `false` = todas as seis fronteiras abertas.
    pub collision_borders: bool,
    /// `domain_settings.time_scale` (1.0).
    pub time_scale: f32,
    /// `domain_settings.cfl_condition` (4).
    pub cfl_condition: f32,
    /// `domain_settings.use_adaptive_timesteps` (`true`).
    pub use_adaptive_timesteps: bool,
    /// `domain_settings.timesteps_max` (4).
    pub timesteps_max: u32,
    /// `flow_settings.flow_type` (`SMOKE`).
    pub flow_type: &'static str,
    /// `flow_settings.flow_behavior` (`INFLOW`).
    pub flow_behavior: &'static str,
    /// `flow_settings.temperature` (1.6).
    pub flow_temperature: f32,
    /// `flow_settings.density` base (1.0; as keyframes de `density` modulam a cada 8 frames).
    pub flow_density: f32,
    /// `flow_settings.subframes` (2).
    pub flow_subframes: u32,
    /// `flow_settings.use_initial_velocity` (`true`).
    pub use_initial_velocity: bool,
    /// `flow_settings.noise_texture.type` (`CLOUDS`).
    pub emitter_texture: &'static str,
    /// `textures['boil'].contrast` (2.4).
    pub emitter_texture_contrast: f32,
    /// `flow_settings.texture_size` (1.0).
    pub emitter_texture_size: f32,
    /// Intervalo (frames) das keyframes de `texture_offset`/`density` do emissor (8).
    pub emitter_keyframe_interval: u32,
    /// Localização do objeto `WIND` (`(-4, 0, 6)`).
    pub wind_location: [f32; 3],
    /// Rotação do objeto `WIND` em graus (`(0, 84, 0)`).
    pub wind_rotation_deg: [f32; 3],
    /// `wind.field.flow` (0.6).
    pub wind_flow: f32,
    /// `wind.field.noise` (1.2).
    pub wind_noise: f32,
    /// Intervalo (frames) das keyframes de `strength` do vento (30).
    pub wind_keyframe_interval: u32,
    /// Localização do objeto `TURBULENCE` (`(0, 0, 5)`).
    pub turbulence_location: [f32; 3],
    /// `turbulence.field.strength` (1.5).
    pub turbulence_strength: f32,
    /// `turbulence.field.size` (2.2).
    pub turbulence_size: f32,
    /// `turbulence.field.flow` (0.4).
    pub turbulence_flow: f32,
    /// `true` se o grid `density_noise` foi extraído dos VDBs de ruído (foi).
    pub density_noise_extracted: bool,
    /// Tempo medido de `bake_all()` em segundos para V0, V1 e V2.
    pub bake_seconds: [f32; 3],
}

/// Metadados da captura offline das três variantes de vapor.
pub const STEAM_REF_META: SteamRefMeta = SteamRefMeta {
    blender_version: "5.3.1",
    blender_build_hash: "6dba84d904e6",
    capture_date: "2026-12-25",
    host: "macOS arm64 (Apple M3, 8 núcleos)",
    resolution_max: 32,
    film_resolution_max: 128,
    frame_start: 1,
    frame_end: 16,
    fps: 24,
    cache_type: "ALL",
    cache_data_format: "OPENVDB",
    openvdb_compress: "BLOSC",
    cache_half_float: true,
    domain_type: "GAS",
    alpha: 0.35,
    beta: 1.5,
    vorticity: 0.18,
    use_dissolve_smoke: true,
    dissolve_speed: 78.0,
    use_dissolve_smoke_log: true,
    use_noise: true,
    noise_scale: 2.0,
    noise_strength: 1.6,
    noise_pos_scale: 1.6,
    noise_time_anim: 0.25,
    use_adaptive_domain: false,
    collision_borders: false,
    time_scale: 1.0,
    cfl_condition: 4.0,
    use_adaptive_timesteps: true,
    timesteps_max: 4,
    flow_type: "SMOKE",
    flow_behavior: "INFLOW",
    flow_temperature: 1.6,
    flow_density: 1.0,
    flow_subframes: 2,
    use_initial_velocity: true,
    emitter_texture: "CLOUDS",
    emitter_texture_contrast: 2.4,
    emitter_texture_size: 1.0,
    emitter_keyframe_interval: 8,
    wind_location: [-4.0, 0.0, 6.0],
    wind_rotation_deg: [0.0, 84.0, 0.0],
    wind_flow: 0.6,
    wind_noise: 1.2,
    wind_keyframe_interval: 30,
    turbulence_location: [0.0, 0.0, 5.0],
    turbulence_strength: 1.5,
    turbulence_size: 2.2,
    turbulence_flow: 0.4,
    density_noise_extracted: true,
    bake_seconds: [1.07, 0.81, 0.80],
};

/// Uma variante do bake de vapor (preset do `steam_sim.py` + frames + keyframes).
///
/// Ver [`STEAM_REF_V0`], [`STEAM_REF_V1`] e [`STEAM_REF_V2`]. Os slices são estáticos; a
/// struct é `Copy`.
#[derive(Clone, Copy, Debug)]
pub struct SteamRefVariant {
    /// Índice da variante (0, 1 ou 2).
    pub variant: u8,
    /// Nome do preset no `steam_sim.py`.
    pub label: &'static str,
    /// Tamanho nominal do domínio `(sx, sy, sz)` em metros.
    pub size: [f32; 3],
    /// Raio do emissor (`P['r']`), em metros.
    pub radius: f32,
    /// Velocidade inicial do inflow (`velocity_coord = (0, 0, vel)`), em m/s.
    pub velocity: f32,
    /// `strength` base do vento (`P['wind']`), antes das keyframes a cada 30 frames.
    pub wind: f32,
    /// Amplitude do *flicker* do emissor (`P['flick']`).
    pub flick: f32,
    /// Semente do `random.seed(seed)` (usada em keyframes, vento e turbulência).
    pub seed: u32,
    /// Origem do cubo do domínio: `(-2.6, -sy/2, -0.3)`, em metros.
    pub origin: [f32; 3],
    /// Dimensões (`file_base_resolution`) do grid `density` no VDB.
    pub density_dims: [usize; 3],
    /// Dimensões (`file_base_resolution`) do grid `density_noise` no VDB de ruído.
    pub noise_dims: [usize; 3],
    /// Tamanho do voxel da grade base (`dx`), em metros.
    pub density_voxel_size: f32,
    /// Tamanho do voxel da grade de ruído (`dx/noise_scale = dx/2`), em metros.
    pub noise_voxel_size: f32,
    /// Os 16 frames medidos (frames 1..=16).
    pub frames: &'static [SteamRefFrame],
    /// Keyframes exatas de `flow_settings.density` (frames 1, 9, 17).
    pub emitter_density_keys: &'static [SteamRefKey],
    /// Keyframes exatas de `flow_settings.texture_offset` (frames 1, 9, 17; `k·0.11`).
    pub emitter_texture_offset_keys: &'static [SteamRefKey],
    /// Keyframes exatas de `field.strength` do vento (frames 1, 31).
    pub wind_strength_keys: &'static [SteamRefKey],
    /// Valor de `density` que a fcurve Bézier do Blender avalia em cada frame 1..=16.
    pub emitter_density_by_frame: &'static [f32],
    /// Valor de `texture_offset` que a fcurve Bézier do Blender avalia em cada frame 1..=16.
    pub emitter_texture_offset_by_frame: &'static [f32],
    /// Valor de `strength` do vento que a fcurve Bézier do Blender avalia em cada frame 1..=16.
    pub wind_strength_by_frame: &'static [f32],
}

// ================================================================== dados medidos (frames 1..=16)

// ---- variante 0: size=(16, 11, 18) r=1.25 vel=4.2 wind=0.62 flick=0.5 seed=3
static V0_FRAMES: [SteamRefFrame; 16] = [
    SteamRefFrame {
        frame: 1,
        mass: 2.048964,
        centroid: [0.073577, 0.0258, 0.624108],
        thermal_energy: 11.803938,
        kinetic_energy: 13.745846,
        max_density: 0.548828,
        max_temp: 1.579102,
        mass_noise: 5.364966,
        max_density_noise: 0.98291,
        centroid_noise: [0.067202, 0.019706, 0.516704],
    },
    SteamRefFrame {
        frame: 2,
        mass: 2.280415,
        centroid: [0.065291, 0.02717, 0.660055],
        thermal_energy: 12.416302,
        kinetic_energy: 36.552643,
        max_density: 0.518555,
        max_temp: 1.583984,
        mass_noise: 5.698827,
        max_density_noise: 0.970215,
        centroid_noise: [0.063674, 0.018244, 0.567333],
    },
    SteamRefFrame {
        frame: 3,
        mass: 2.504307,
        centroid: [0.055191, 0.031197, 0.711648],
        thermal_energy: 13.385825,
        kinetic_energy: 48.028437,
        max_density: 0.478027,
        max_temp: 1.584961,
        mass_noise: 6.025428,
        max_density_noise: 0.921387,
        centroid_noise: [0.065277, 0.025699, 0.625507],
    },
    SteamRefFrame {
        frame: 4,
        mass: 2.76613,
        centroid: [0.061829, 0.026286, 0.764499],
        thermal_energy: 14.531411,
        kinetic_energy: 53.580298,
        max_density: 0.468018,
        max_temp: 1.585938,
        mass_noise: 6.087014,
        max_density_noise: 0.839355,
        centroid_noise: [0.074505, 0.036726, 0.69684],
    },
    SteamRefFrame {
        frame: 5,
        mass: 2.955074,
        centroid: [0.073554, 0.030295, 0.825101],
        thermal_energy: 15.819307,
        kinetic_energy: 58.506462,
        max_density: 0.442383,
        max_temp: 1.585938,
        mass_noise: 6.126735,
        max_density_noise: 0.82959,
        centroid_noise: [0.092697, 0.021838, 0.783209],
    },
    SteamRefFrame {
        frame: 6,
        mass: 3.04517,
        centroid: [0.094287, 0.042688, 0.892271],
        thermal_energy: 17.10217,
        kinetic_energy: 63.877563,
        max_density: 0.427002,
        max_temp: 1.585938,
        mass_noise: 6.141956,
        max_density_noise: 0.79248,
        centroid_noise: [0.113183, 0.04995, 0.860172],
    },
    SteamRefFrame {
        frame: 7,
        mass: 3.09406,
        centroid: [0.118477, 0.047037, 0.960183],
        thermal_energy: 18.679831,
        kinetic_energy: 69.857697,
        max_density: 0.403564,
        max_temp: 1.585938,
        mass_noise: 6.215045,
        max_density_noise: 0.763184,
        centroid_noise: [0.14438, 0.037562, 0.924797],
    },
    SteamRefFrame {
        frame: 8,
        mass: 3.239163,
        centroid: [0.137995, 0.044125, 1.017284],
        thermal_energy: 20.379666,
        kinetic_energy: 74.746361,
        max_density: 0.378418,
        max_temp: 1.585938,
        mass_noise: 6.740362,
        max_density_noise: 0.683105,
        centroid_noise: [0.144589, 0.037604, 0.935186],
    },
    SteamRefFrame {
        frame: 9,
        mass: 3.852579,
        centroid: [0.111967, 0.03739, 1.015755],
        thermal_energy: 22.081625,
        kinetic_energy: 79.770017,
        max_density: 0.361572,
        max_temp: 1.585938,
        mass_noise: 8.385491,
        max_density_noise: 0.683105,
        centroid_noise: [0.09875, 0.041188, 0.895765],
    },
    SteamRefFrame {
        frame: 10,
        mass: 5.223086,
        centroid: [0.072043, 0.073323, 0.967783],
        thermal_energy: 23.643675,
        kinetic_energy: 85.601958,
        max_density: 0.54248,
        max_temp: 1.585938,
        mass_noise: 11.515961,
        max_density_noise: 1.049805,
        centroid_noise: [0.048739, 0.078908, 0.853403],
    },
    SteamRefFrame {
        frame: 11,
        mass: 6.135121,
        centroid: [0.076641, 0.085953, 0.981658],
        thermal_energy: 25.181096,
        kinetic_energy: 90.867875,
        max_density: 0.635742,
        max_temp: 1.585938,
        mass_noise: 13.731571,
        max_density_noise: 1.223633,
        centroid_noise: [0.055624, 0.081271, 0.864893],
    },
    SteamRefFrame {
        frame: 12,
        mass: 6.734459,
        centroid: [0.095611, 0.096854, 1.019182],
        thermal_energy: 26.63744,
        kinetic_energy: 97.117305,
        max_density: 0.657227,
        max_temp: 1.585938,
        mass_noise: 14.784166,
        max_density_noise: 1.236328,
        centroid_noise: [0.083698, 0.092699, 0.910626],
    },
    SteamRefFrame {
        frame: 13,
        mass: 7.328254,
        centroid: [0.106185, 0.104512, 1.057252],
        thermal_energy: 28.208235,
        kinetic_energy: 103.317109,
        max_density: 0.684082,
        max_temp: 1.585938,
        mass_noise: 16.027542,
        max_density_noise: 1.283203,
        centroid_noise: [0.087887, 0.104905, 0.945425],
    },
    SteamRefFrame {
        frame: 14,
        mass: 7.851258,
        centroid: [0.122709, 0.10843, 1.099717],
        thermal_energy: 29.741782,
        kinetic_energy: 110.284178,
        max_density: 0.681641,
        max_temp: 1.585938,
        mass_noise: 16.657549,
        max_density_noise: 1.268555,
        centroid_noise: [0.104187, 0.112108, 1.005728],
    },
    SteamRefFrame {
        frame: 15,
        mass: 8.351814,
        centroid: [0.144328, 0.097963, 1.139252],
        thermal_energy: 31.365901,
        kinetic_energy: 117.276942,
        max_density: 0.646484,
        max_temp: 1.585938,
        mass_noise: 17.593635,
        max_density_noise: 1.237305,
        centroid_noise: [0.133305, 0.077286, 1.053666],
    },
    SteamRefFrame {
        frame: 16,
        mass: 8.848172,
        centroid: [0.174867, 0.081501, 1.177856],
        thermal_energy: 32.928268,
        kinetic_energy: 125.130444,
        max_density: 0.616699,
        max_temp: 1.585938,
        mass_noise: 18.643949,
        max_density_noise: 1.22168,
        centroid_noise: [0.165222, 0.050986, 1.094642],
    },
];

static V0_EMITTER_DENSITY_KEYS: [SteamRefKey; 3] = [
    SteamRefKey {
        frame: 1,
        value: 0.8810177,
    },
    SteamRefKey {
        frame: 9,
        value: 0.72788537,
    },
    SteamRefKey {
        frame: 17,
        value: 0.8150224,
    },
];
static V0_EMITTER_OFFSET_KEYS: [SteamRefKey; 3] = [
    SteamRefKey {
        frame: 1,
        value: 0.11,
    },
    SteamRefKey {
        frame: 9,
        value: 0.99,
    },
    SteamRefKey {
        frame: 17,
        value: 1.87,
    },
];
static V0_WIND_STRENGTH_KEYS: [SteamRefKey; 2] = [
    SteamRefKey {
        frame: 1,
        value: 0.6961013,
    },
    SteamRefKey {
        frame: 31,
        value: 0.7055626,
    },
];

static V0_EMITTER_DENSITY_BY_FRAME: [f32; 16] = [
    0.8810177, 0.8744378, 0.8570907, 0.8325656, 0.8044516, 0.7763374, 0.75181234, 0.7344653,
    0.72788537, 0.7316295, 0.7415005, 0.75545603, 0.7714539, 0.7874517, 0.8014072, 0.8112782,
];
static V0_EMITTER_OFFSET_BY_FRAME: [f32; 16] = [
    0.11, 0.12976561, 0.185625, 0.2724219, 0.385, 0.51820326, 0.6668751, 0.8258595, 0.99,
    1.1541406, 1.313125, 1.461797, 1.595, 1.7075781, 1.794375, 1.8502345,
];
static V0_WIND_STRENGTH_BY_FRAME: [f32; 16] = [
    0.6961013, 0.6961321, 0.6962218, 0.69636625, 0.69656104, 0.69680214, 0.69708526, 0.6974063,
    0.6977609, 0.6981449, 0.6985542, 0.69898456, 0.69943166, 0.69989145, 0.7003596, 0.7008319,
];

// V0 dims base=[28, 20, 32] (voxel 0.5625), noise=[56, 40, 64] (voxel 0.28125), origem=[-2.6, -5.5, -0.3]

// ---- variante 1: size=(13, 9, 15) r=0.62 vel=5.0 wind=0.5 flick=0.7 seed=11
static V1_FRAMES: [SteamRefFrame; 16] = [
    SteamRefFrame {
        frame: 1,
        mass: 0.718061,
        centroid: [0.088861, -0.023496, 0.473148],
        thermal_energy: 4.228704,
        kinetic_energy: 9.213984,
        max_density: 0.496094,
        max_temp: 1.579102,
        mass_noise: 1.643449,
        max_density_noise: 0.848633,
        centroid_noise: [0.086551, -0.03789, 0.421594],
    },
    SteamRefFrame {
        frame: 2,
        mass: 0.832643,
        centroid: [0.078, -0.020605, 0.523086],
        thermal_energy: 4.376743,
        kinetic_energy: 22.457693,
        max_density: 0.509277,
        max_temp: 1.585938,
        mass_noise: 1.87764,
        max_density_noise: 0.882324,
        centroid_noise: [0.078843, -0.026521, 0.487632],
    },
    SteamRefFrame {
        frame: 3,
        mass: 0.959937,
        centroid: [0.083913, -0.020306, 0.58531],
        thermal_energy: 4.797087,
        kinetic_energy: 28.71332,
        max_density: 0.509277,
        max_temp: 1.587891,
        mass_noise: 2.005815,
        max_density_noise: 0.896484,
        centroid_noise: [0.093378, -0.013515, 0.56402],
    },
    SteamRefFrame {
        frame: 4,
        mass: 1.09537,
        centroid: [0.102341, -0.030174, 0.650016],
        thermal_energy: 5.431152,
        kinetic_energy: 31.633894,
        max_density: 0.489746,
        max_temp: 1.587891,
        mass_noise: 2.267551,
        max_density_noise: 0.904297,
        centroid_noise: [0.106801, -0.022883, 0.615546],
    },
    SteamRefFrame {
        frame: 5,
        mass: 1.261941,
        centroid: [0.11329, -0.044152, 0.705513],
        thermal_energy: 6.03736,
        kinetic_energy: 34.08193,
        max_density: 0.48584,
        max_temp: 1.588867,
        mass_noise: 2.640641,
        max_density_noise: 0.956055,
        centroid_noise: [0.115794, -0.046955, 0.665677],
    },
    SteamRefFrame {
        frame: 6,
        mass: 1.442798,
        centroid: [0.131673, -0.026534, 0.759095],
        thermal_energy: 6.660851,
        kinetic_energy: 36.669679,
        max_density: 0.563965,
        max_temp: 1.588867,
        mass_noise: 3.002241,
        max_density_noise: 1.064453,
        centroid_noise: [0.139512, -0.03921, 0.720622],
    },
    SteamRefFrame {
        frame: 7,
        mass: 1.541131,
        centroid: [0.144152, -0.033424, 0.822532],
        thermal_energy: 7.355296,
        kinetic_energy: 39.11114,
        max_density: 0.541992,
        max_temp: 1.588867,
        mass_noise: 3.177815,
        max_density_noise: 1.056641,
        centroid_noise: [0.154339, -0.048637, 0.778627],
    },
    SteamRefFrame {
        frame: 8,
        mass: 1.586576,
        centroid: [0.158456, -0.049204, 0.898874],
        thermal_energy: 8.037079,
        kinetic_energy: 40.763186,
        max_density: 0.496826,
        max_temp: 1.588867,
        mass_noise: 3.090228,
        max_density_noise: 0.965332,
        centroid_noise: [0.180508, -0.064617, 0.880279],
    },
    SteamRefFrame {
        frame: 9,
        mass: 1.665565,
        centroid: [0.167592, -0.072524, 0.954351],
        thermal_energy: 8.600332,
        kinetic_energy: 42.783913,
        max_density: 0.487793,
        max_temp: 1.588867,
        mass_noise: 3.283079,
        max_density_noise: 0.912109,
        centroid_noise: [0.186494, -0.081564, 0.935031],
    },
    SteamRefFrame {
        frame: 10,
        mass: 1.829728,
        centroid: [0.165392, -0.083021, 0.959209],
        thermal_energy: 9.224015,
        kinetic_energy: 45.576762,
        max_density: 0.463135,
        max_temp: 1.588867,
        mass_noise: 3.713781,
        max_density_noise: 0.90332,
        centroid_noise: [0.185228, -0.098292, 0.940551],
    },
    SteamRefFrame {
        frame: 11,
        mass: 1.977277,
        centroid: [0.178244, -0.079405, 0.966964],
        thermal_energy: 9.823002,
        kinetic_energy: 47.761666,
        max_density: 0.437744,
        max_temp: 1.588867,
        mass_noise: 4.072192,
        max_density_noise: 0.864258,
        centroid_noise: [0.191901, -0.093566, 0.953636],
    },
    SteamRefFrame {
        frame: 12,
        mass: 2.016447,
        centroid: [0.201158, -0.081962, 1.003611],
        thermal_energy: 10.42993,
        kinetic_energy: 50.532478,
        max_density: 0.413574,
        max_temp: 1.587891,
        mass_noise: 4.131939,
        max_density_noise: 0.845215,
        centroid_noise: [0.213393, -0.092581, 1.002569],
    },
    SteamRefFrame {
        frame: 13,
        mass: 2.07216,
        centroid: [0.218265, -0.081698, 1.030422],
        thermal_energy: 11.037065,
        kinetic_energy: 53.080299,
        max_density: 0.385254,
        max_temp: 1.588867,
        mass_noise: 4.202497,
        max_density_noise: 0.813965,
        centroid_noise: [0.226588, -0.089371, 1.046112],
    },
    SteamRefFrame {
        frame: 14,
        mass: 2.193521,
        centroid: [0.241629, -0.088761, 1.035769],
        thermal_energy: 11.687107,
        kinetic_energy: 55.935265,
        max_density: 0.36792,
        max_temp: 1.588867,
        mass_noise: 4.438464,
        max_density_noise: 0.785156,
        centroid_noise: [0.241882, -0.092863, 1.055593],
    },
    SteamRefFrame {
        frame: 15,
        mass: 2.327519,
        centroid: [0.266179, -0.102849, 1.041083],
        thermal_energy: 12.314719,
        kinetic_energy: 58.267037,
        max_density: 0.349609,
        max_temp: 1.588867,
        mass_noise: 4.749961,
        max_density_noise: 0.757812,
        centroid_noise: [0.262919, -0.106195, 1.060004],
    },
    SteamRefFrame {
        frame: 16,
        mass: 2.401737,
        centroid: [0.291854, -0.114084, 1.06092],
        thermal_energy: 12.936576,
        kinetic_energy: 61.107441,
        max_density: 0.340576,
        max_temp: 1.588867,
        mass_noise: 4.925911,
        max_density_noise: 0.722656,
        centroid_noise: [0.287979, -0.114955, 1.089539],
    },
];

static V1_EMITTER_DENSITY_KEYS: [SteamRefKey; 3] = [
    SteamRefKey {
        frame: 1,
        value: 0.6833343,
    },
    SteamRefKey {
        frame: 9,
        value: 0.6081593,
    },
    SteamRefKey {
        frame: 17,
        value: 0.3530526,
    },
];
static V1_EMITTER_OFFSET_KEYS: [SteamRefKey; 3] = [
    SteamRefKey {
        frame: 1,
        value: 0.11,
    },
    SteamRefKey {
        frame: 9,
        value: 0.99,
    },
    SteamRefKey {
        frame: 17,
        value: 1.87,
    },
];
static V1_WIND_STRENGTH_KEYS: [SteamRefKey; 2] = [
    SteamRefKey {
        frame: 1,
        value: 0.51297754,
    },
    SteamRefKey {
        frame: 31,
        value: 0.5277445,
    },
];

static V1_EMITTER_DENSITY_BY_FRAME: [f32; 16] = [
    0.6833343, 0.6831875, 0.68215966, 0.67937, 0.67393744, 0.664981, 0.65161985, 0.6329729,
    0.6081593, 0.5756143, 0.53658444, 0.49440607, 0.45241532, 0.41394842, 0.3823415, 0.3609308,
];
static V1_EMITTER_OFFSET_BY_FRAME: [f32; 16] = [
    0.11, 0.12976561, 0.185625, 0.2724219, 0.385, 0.51820326, 0.6668751, 0.8258595, 0.99,
    1.1541406, 1.313125, 1.461797, 1.595, 1.7075781, 1.794375, 1.8502345,
];
static V1_WIND_STRENGTH_BY_FRAME: [f32; 16] = [
    0.51297754, 0.5130257, 0.51316565, 0.513391, 0.51369506, 0.5140714, 0.5145133, 0.5150143,
    0.5155678, 0.5161672, 0.516806, 0.51747763, 0.5181755, 0.51889306, 0.51962376, 0.520361,
];

// V1 dims base=[28, 19, 32] (voxel 0.46875), noise=[56, 38, 64] (voxel 0.234375), origem=[-2.6, -4.5, -0.3]

// ---- variante 2: size=(17, 11, 14) r=1.6 vel=2.6 wind=0.55 flick=0.55 seed=29
static V2_FRAMES: [SteamRefFrame; 16] = [
    SteamRefFrame {
        frame: 1,
        mass: 0.322649,
        centroid: [-0.663571, -0.277048, 0.717286],
        thermal_energy: 14.205553,
        kinetic_energy: 6.347248,
        max_density: 0.097717,
        max_temp: 1.579102,
        mass_noise: 0.683744,
        max_density_noise: 0.14624,
        centroid_noise: [-0.687028, -0.256187, 0.694604],
    },
    SteamRefFrame {
        frame: 2,
        mass: 0.32186,
        centroid: [-0.66947, -0.271411, 0.744248],
        thermal_energy: 14.282765,
        kinetic_energy: 19.776174,
        max_density: 0.089111,
        max_temp: 1.582031,
        mass_noise: 0.691439,
        max_density_noise: 0.144043,
        centroid_noise: [-0.695328, -0.254704, 0.73489],
    },
    SteamRefFrame {
        frame: 3,
        mass: 0.323762,
        centroid: [-0.663399, -0.273731, 0.778743],
        thermal_energy: 14.373398,
        kinetic_energy: 27.245086,
        max_density: 0.086609,
        max_temp: 1.583008,
        mass_noise: 0.664436,
        max_density_noise: 0.135254,
        centroid_noise: [-0.679114, -0.228652, 0.794418],
    },
    SteamRefFrame {
        frame: 4,
        mass: 0.335978,
        centroid: [-0.635909, -0.220769, 0.807793],
        thermal_energy: 14.649857,
        kinetic_energy: 30.925339,
        max_density: 0.083374,
        max_temp: 1.583008,
        mass_noise: 0.728814,
        max_density_noise: 0.130615,
        centroid_noise: [-0.656461, -0.131935, 0.804683],
    },
    SteamRefFrame {
        frame: 5,
        mass: 0.394261,
        centroid: [-0.550123, -0.007224, 0.804952],
        thermal_energy: 15.809483,
        kinetic_energy: 34.617061,
        max_density: 0.079956,
        max_temp: 1.583008,
        mass_noise: 0.881597,
        max_density_noise: 0.138184,
        centroid_noise: [-0.577218, 0.101443, 0.786979],
    },
    SteamRefFrame {
        frame: 6,
        mass: 0.410254,
        centroid: [-0.516509, 0.017986, 0.840296],
        thermal_energy: 16.340904,
        kinetic_energy: 37.6322,
        max_density: 0.080322,
        max_temp: 1.583008,
        mass_noise: 0.907914,
        max_density_noise: 0.139771,
        centroid_noise: [-0.554006, 0.113417, 0.827529],
    },
    SteamRefFrame {
        frame: 7,
        mass: 0.421607,
        centroid: [-0.488069, 0.018097, 0.87806],
        thermal_energy: 17.240357,
        kinetic_energy: 41.783269,
        max_density: 0.077393,
        max_temp: 1.583008,
        mass_noise: 0.906801,
        max_density_noise: 0.117249,
        centroid_noise: [-0.529709, 0.055403, 0.888705],
    },
    SteamRefFrame {
        frame: 8,
        mass: 1.081291,
        centroid: [0.032342, 0.101821, 0.719625],
        thermal_energy: 24.163682,
        kinetic_energy: 45.52904,
        max_density: 0.169434,
        max_temp: 1.583984,
        mass_noise: 2.901611,
        max_density_noise: 0.318848,
        centroid_noise: [0.036095, 0.121884, 0.58535],
    },
    SteamRefFrame {
        frame: 9,
        mass: 2.440474,
        centroid: [0.089641, 0.15226, 0.703876],
        thermal_energy: 25.471303,
        kinetic_energy: 49.081449,
        max_density: 0.347656,
        max_temp: 1.583984,
        mass_noise: 6.28445,
        max_density_noise: 0.647461,
        centroid_noise: [0.075534, 0.172434, 0.591973],
    },
    SteamRefFrame {
        frame: 10,
        mass: 3.128772,
        centroid: [0.111266, 0.24913, 0.721616],
        thermal_energy: 26.835678,
        kinetic_energy: 53.040356,
        max_density: 0.476562,
        max_temp: 1.583984,
        mass_noise: 7.877087,
        max_density_noise: 0.887695,
        centroid_noise: [0.097248, 0.278074, 0.610453],
    },
    SteamRefFrame {
        frame: 11,
        mass: 3.641401,
        centroid: [0.082384, 0.284368, 0.744774],
        thermal_energy: 28.320973,
        kinetic_energy: 56.866135,
        max_density: 0.560547,
        max_temp: 1.583984,
        mass_noise: 8.907038,
        max_density_noise: 1.010742,
        centroid_noise: [0.053946, 0.314575, 0.638293],
    },
    SteamRefFrame {
        frame: 12,
        mass: 3.933123,
        centroid: [0.092146, 0.287473, 0.778803],
        thermal_energy: 29.835742,
        kinetic_energy: 61.188549,
        max_density: 0.527344,
        max_temp: 1.583984,
        mass_noise: 9.286538,
        max_density_noise: 0.981934,
        centroid_noise: [0.056035, 0.318215, 0.680768],
    },
    SteamRefFrame {
        frame: 13,
        mass: 4.158729,
        centroid: [0.119128, 0.290192, 0.817063],
        thermal_energy: 31.362389,
        kinetic_energy: 64.852252,
        max_density: 0.509766,
        max_temp: 1.583984,
        mass_noise: 9.434742,
        max_density_noise: 0.916504,
        centroid_noise: [0.078016, 0.309603, 0.729553],
    },
    SteamRefFrame {
        frame: 14,
        mass: 4.37083,
        centroid: [0.148592, 0.290445, 0.855487],
        thermal_energy: 32.726189,
        kinetic_energy: 69.507279,
        max_density: 0.490234,
        max_temp: 1.583984,
        mass_noise: 9.690734,
        max_density_noise: 0.897461,
        centroid_noise: [0.114009, 0.305374, 0.770499],
    },
    SteamRefFrame {
        frame: 15,
        mass: 4.563528,
        centroid: [0.180393, 0.289263, 0.895004],
        thermal_energy: 34.112622,
        kinetic_energy: 73.656091,
        max_density: 0.464355,
        max_temp: 1.583984,
        mass_noise: 9.846642,
        max_density_noise: 0.904297,
        centroid_noise: [0.145442, 0.30228, 0.819504],
    },
    SteamRefFrame {
        frame: 16,
        mass: 4.708614,
        centroid: [0.211468, 0.283416, 0.934734],
        thermal_energy: 35.517612,
        kinetic_energy: 78.203813,
        max_density: 0.450195,
        max_temp: 1.583984,
        mass_noise: 9.986252,
        max_density_noise: 0.866699,
        centroid_noise: [0.182708, 0.303048, 0.868603],
    },
];

static V2_EMITTER_DENSITY_KEYS: [SteamRefKey; 3] = [
    SteamRefKey {
        frame: 1,
        value: 0.69853455,
    },
    SteamRefKey {
        frame: 9,
        value: 0.8097925,
    },
    SteamRefKey {
        frame: 17,
        value: 0.5353319,
    },
];
static V2_EMITTER_OFFSET_KEYS: [SteamRefKey; 3] = [
    SteamRefKey {
        frame: 1,
        value: 0.11,
    },
    SteamRefKey {
        frame: 9,
        value: 0.99,
    },
    SteamRefKey {
        frame: 17,
        value: 1.87,
    },
];
static V2_WIND_STRENGTH_KEYS: [SteamRefKey; 2] = [
    SteamRefKey {
        frame: 1,
        value: 0.49611002,
    },
    SteamRefKey {
        frame: 31,
        value: 0.5814828,
    },
];

static V2_EMITTER_DENSITY_BY_FRAME: [f32; 16] = [
    0.69853455, 0.7033152, 0.7159186, 0.7337373, 0.7541635, 0.7745898, 0.7924085, 0.80501187,
    0.8097925, 0.79799926, 0.76690805, 0.7229514, 0.6725622, 0.62217295, 0.5782164, 0.5471251,
];
static V2_EMITTER_OFFSET_BY_FRAME: [f32; 16] = [
    0.11, 0.12976561, 0.185625, 0.2724219, 0.385, 0.51820326, 0.6668751, 0.8258595, 0.99,
    1.1541406, 1.313125, 1.461797, 1.595, 1.7075781, 1.794375, 1.8502345,
];
static V2_WIND_STRENGTH_BY_FRAME: [f32; 16] = [
    0.49611002, 0.4963883, 0.49719772, 0.49850047, 0.5002585, 0.50243396, 0.5049888, 0.50788516,
    0.51108503, 0.51455057, 0.5182437, 0.5221266, 0.52616125, 0.53030974, 0.5345341, 0.5387964,
];

// V2 dims base=[32, 21, 26] (voxel 0.53125), noise=[64, 42, 52] (voxel 0.265625), origem=[-2.6, -5.5, -0.3]

// ================================================================== variantes embutidas

/// Variante 0 — "big fan exhaust": `size=(16,11,18)`, `r=1.25`, `vel=4.2`, `wind=0.62`,
/// `flick=0.5`, `seed=3`. Bake real do `steam_sim.py` em Blender 5.3.1, `resolution_max=32`,
/// 16 frames; ver o doc do módulo para parâmetros, fórmulas e limitações.
pub const STEAM_REF_V0: SteamRefVariant = SteamRefVariant {
    variant: 0,
    label: "big fan exhaust",
    size: [16.0, 11.0, 18.0],
    radius: 1.25,
    velocity: 4.2,
    wind: 0.62,
    flick: 0.5,
    seed: 3,
    origin: [-2.6, -5.5, -0.3],
    density_dims: [28, 20, 32],
    noise_dims: [56, 40, 64],
    density_voxel_size: 0.5625,
    noise_voxel_size: 0.28125,
    frames: &V0_FRAMES,
    emitter_density_keys: &V0_EMITTER_DENSITY_KEYS,
    emitter_texture_offset_keys: &V0_EMITTER_OFFSET_KEYS,
    wind_strength_keys: &V0_WIND_STRENGTH_KEYS,
    emitter_density_by_frame: &V0_EMITTER_DENSITY_BY_FRAME,
    emitter_texture_offset_by_frame: &V0_EMITTER_OFFSET_BY_FRAME,
    wind_strength_by_frame: &V0_WIND_STRENGTH_BY_FRAME,
};

/// Variante 1 — "stack / vent": `size=(13,9,15)`, `r=0.62`, `vel=5.0`, `wind=0.50`,
/// `flick=0.7`, `seed=11`. Bake real do `steam_sim.py` em Blender 5.3.1, `resolution_max=32`,
/// 16 frames; ver o doc do módulo para parâmetros, fórmulas e limitações.
pub const STEAM_REF_V1: SteamRefVariant = SteamRefVariant {
    variant: 1,
    label: "stack / vent",
    size: [13.0, 9.0, 15.0],
    radius: 0.62,
    velocity: 5.0,
    wind: 0.5,
    flick: 0.7,
    seed: 11,
    origin: [-2.6, -4.5, -0.3],
    density_dims: [28, 19, 32],
    noise_dims: [56, 38, 64],
    density_voxel_size: 0.46875,
    noise_voxel_size: 0.234375,
    frames: &V1_FRAMES,
    emitter_density_keys: &V1_EMITTER_DENSITY_KEYS,
    emitter_texture_offset_keys: &V1_EMITTER_OFFSET_KEYS,
    wind_strength_keys: &V1_WIND_STRENGTH_KEYS,
    emitter_density_by_frame: &V1_EMITTER_DENSITY_BY_FRAME,
    emitter_texture_offset_by_frame: &V1_EMITTER_OFFSET_BY_FRAME,
    wind_strength_by_frame: &V1_WIND_STRENGTH_BY_FRAME,
};

/// Variante 2 — "lazy wide leak": `size=(17,11,14)`, `r=1.6`, `vel=2.6`, `wind=0.55`,
/// `flick=0.55`, `seed=29`. Bake real do `steam_sim.py` em Blender 5.3.1, `resolution_max=32`,
/// 16 frames; ver o doc do módulo para parâmetros, fórmulas e limitações.
pub const STEAM_REF_V2: SteamRefVariant = SteamRefVariant {
    variant: 2,
    label: "lazy wide leak",
    size: [17.0, 11.0, 14.0],
    radius: 1.6,
    velocity: 2.6,
    wind: 0.55,
    flick: 0.55,
    seed: 29,
    origin: [-2.6, -5.5, -0.3],
    density_dims: [32, 21, 26],
    noise_dims: [64, 42, 52],
    density_voxel_size: 0.53125,
    noise_voxel_size: 0.265625,
    frames: &V2_FRAMES,
    emitter_density_keys: &V2_EMITTER_DENSITY_KEYS,
    emitter_texture_offset_keys: &V2_EMITTER_OFFSET_KEYS,
    wind_strength_keys: &V2_WIND_STRENGTH_KEYS,
    emitter_density_by_frame: &V2_EMITTER_DENSITY_BY_FRAME,
    emitter_texture_offset_by_frame: &V2_EMITTER_OFFSET_BY_FRAME,
    wind_strength_by_frame: &V2_WIND_STRENGTH_BY_FRAME,
};

/// As três variantes na ordem 0, 1, 2 (úteis para iterar sem `match`).
pub static STEAM_REF_VARIANTS: [SteamRefVariant; 3] = [STEAM_REF_V0, STEAM_REF_V1, STEAM_REF_V2];

// ================================================================== consultas

/// Devolve a variante de referência (`0`, `1` ou `2`), ou `None` para outro índice.
pub fn steam_ref(variant: u8) -> Option<&'static SteamRefVariant> {
    STEAM_REF_VARIANTS.get(usize::from(variant))
}

/// Devolve a série de frames da variante (`0`, `1` ou `2`), ou `None`.
pub fn steam_ref_frames(variant: u8) -> Option<&'static [SteamRefFrame]> {
    steam_ref(variant).map(|v| v.frames)
}

/// Devolve um frame exato (`frame` 1-based) da variante, ou `None`.
pub fn steam_ref_frame(variant: u8, frame: u32) -> Option<&'static SteamRefFrame> {
    steam_ref(variant).and_then(|v| v.frame(frame))
}

/// Interpola linearmente uma série de keyframes ordenadas por frame, com *clamp* nos extremos.
///
/// É uma aproximação: o Blender avalia suas fcurves com interpolação **Bézier** (auto handles);
/// as keyframes em si são exatas e os valores que o Blender avalia frame a frame estão em
/// [`SteamRefVariant::emitter_density_by_frame`] etc. Para keyframes vazias devolve `0.0`; para
/// uma única keyframe devolve o valor dela em qualquer frame.
pub fn interpolate_keys(keys: &[SteamRefKey], frame: f32) -> f32 {
    match keys {
        [] => 0.0,
        [only] => only.value,
        _ => {
            let first = keys[0];
            if frame <= first.frame as f32 {
                return first.value;
            }
            let last = keys[keys.len() - 1];
            if frame >= last.frame as f32 {
                return last.value;
            }
            for pair in keys.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let fa = a.frame as f32;
                let fb = b.frame as f32;
                if frame >= fa && frame <= fb {
                    let span = fb - fa;
                    let t = if span > 0.0 { (frame - fa) / span } else { 0.0 };
                    return a.value + (b.value - a.value) * t;
                }
            }
            last.value
        }
    }
}

impl SteamRefVariant {
    /// Número de frames medidos (16).
    pub fn num_frames(&self) -> usize {
        self.frames.len()
    }

    /// Frame medido pelo número (1-based), ou `None` se não existir.
    pub fn frame(&self, frame: u32) -> Option<&'static SteamRefFrame> {
        let frames: &'static [SteamRefFrame] = self.frames;
        let idx = frame.checked_sub(STEAM_REF_FRAME_START)? as usize;
        frames.get(idx).filter(|f| f.frame == frame)
    }

    /// Primeiro frame medido (frame 1).
    pub fn first(&self) -> &'static SteamRefFrame {
        let frames: &'static [SteamRefFrame] = self.frames;
        frames.first().expect("STEAM_REF: toda variante tem frames")
    }

    /// Último frame medido (frame 16).
    pub fn last(&self) -> &'static SteamRefFrame {
        let frames: &'static [SteamRefFrame] = self.frames;
        frames.last().expect("STEAM_REF: toda variante tem frames")
    }

    /// `flow_settings.density` interpolado linearmente entre as keyframes (clamp nos extremos).
    pub fn emitter_density_at(&self, frame: f32) -> f32 {
        interpolate_keys(self.emitter_density_keys, frame)
    }

    /// `flow_settings.texture_offset` interpolado linearmente entre as keyframes.
    pub fn emitter_texture_offset_at(&self, frame: f32) -> f32 {
        interpolate_keys(self.emitter_texture_offset_keys, frame)
    }

    /// `field.strength` do vento interpolado linearmente entre as keyframes.
    pub fn wind_strength_at(&self, frame: f32) -> f32 {
        interpolate_keys(self.wind_strength_keys, frame)
    }

    /// Valor de `density` que a fcurve Bézier do Blender avalia no frame `frame` (1..=16),
    /// exatamente como no bake. Devolve `None` fora de 1..=16.
    pub fn emitter_density_sample(&self, frame: u32) -> Option<f32> {
        let idx = frame.checked_sub(STEAM_REF_FRAME_START)? as usize;
        self.emitter_density_by_frame.get(idx).copied()
    }

    /// Valor de `texture_offset` que a fcurve Bézier do Blender avalia no frame `frame`.
    pub fn emitter_texture_offset_sample(&self, frame: u32) -> Option<f32> {
        let idx = frame.checked_sub(STEAM_REF_FRAME_START)? as usize;
        self.emitter_texture_offset_by_frame.get(idx).copied()
    }

    /// Valor de `strength` do vento que a fcurve Bézier do Blender avalia no frame `frame`.
    pub fn wind_strength_sample(&self, frame: u32) -> Option<f32> {
        let idx = frame.checked_sub(STEAM_REF_FRAME_START)? as usize;
        self.wind_strength_by_frame.get(idx).copied()
    }
}

// ================================================================== testes

#[cfg(test)]
mod tests {
    use super::*;

    fn dist3(a: [f32; 3], b: [f32; 3]) -> f32 {
        let dx = a[0] - b[0];
        let dy = a[1] - b[1];
        let dz = a[2] - b[2];
        (dx * dx + dy * dy + dz * dz).sqrt()
    }

    #[test]
    fn metadados_e_variantes() {
        assert_eq!(STEAM_REF_BLENDER_VERSION, "5.3.1");
        assert_eq!(STEAM_REF_BLENDER_VERSION, STEAM_REF_META.blender_version);
        assert_eq!(STEAM_REF_META.capture_date, STEAM_REF_CAPTURE_DATE);
        assert_eq!(STEAM_REF_RESOLUTION_MAX, STEAM_REF_META.resolution_max);
        assert_eq!(STEAM_REF_FRAME_START, STEAM_REF_META.frame_start);
        assert_eq!(STEAM_REF_FRAME_END, STEAM_REF_META.frame_end);
        assert_eq!(STEAM_REF_FPS, STEAM_REF_META.fps);
        assert_eq!(STEAM_REF_BAKE_SECONDS, STEAM_REF_META.bake_seconds);
        assert!(STEAM_REF_META.use_noise);
        assert!(STEAM_REF_META.density_noise_extracted);
        assert_eq!(STEAM_REF_META.cache_data_format, "OPENVDB");
        assert_eq!(STEAM_REF_META.openvdb_compress, "BLOSC");
        assert!((STEAM_REF_META.alpha - 0.35).abs() < 1e-7);
        assert!((STEAM_REF_META.beta - 1.5).abs() < 1e-7);
        assert!((STEAM_REF_META.vorticity - 0.18).abs() < 1e-7);
        assert!((STEAM_REF_META.dissolve_speed - 78.0).abs() < 1e-7);
        assert!((STEAM_REF_META.noise_scale - 2.0).abs() < 1e-7);
        assert!((STEAM_REF_META.noise_strength - 1.6).abs() < 1e-7);
        assert!((STEAM_REF_META.cfl_condition - 4.0).abs() < 1e-7);
        assert_eq!(STEAM_REF_META.timesteps_max, 4);
        assert!(!STEAM_REF_META.collision_borders);
        assert!((STEAM_REF_META.wind_rotation_deg[1] - 84.0).abs() < 1e-7);

        assert_eq!(STEAM_REF_VARIANTS.len(), 3);
        assert_eq!(STEAM_REF_V0.variant, 0);
        assert_eq!(STEAM_REF_V1.variant, 1);
        assert_eq!(STEAM_REF_V2.variant, 2);
        assert_eq!(STEAM_REF_V0.label, "big fan exhaust");
        assert_eq!(STEAM_REF_V1.label, "stack / vent");
        assert_eq!(STEAM_REF_V2.label, "lazy wide leak");

        // presets do steam_sim.py
        assert_eq!(STEAM_REF_V0.size, [16.0, 11.0, 18.0]);
        assert_eq!(STEAM_REF_V0.radius, 1.25);
        assert_eq!(STEAM_REF_V0.velocity, 4.2);
        assert_eq!(STEAM_REF_V0.wind, 0.62);
        assert_eq!(STEAM_REF_V0.flick, 0.5);
        assert_eq!(STEAM_REF_V0.seed, 3);
        assert_eq!(STEAM_REF_V1.size, [13.0, 9.0, 15.0]);
        assert_eq!(STEAM_REF_V1.radius, 0.62);
        assert_eq!(STEAM_REF_V1.velocity, 5.0);
        assert_eq!(STEAM_REF_V1.wind, 0.5);
        assert_eq!(STEAM_REF_V1.flick, 0.7);
        assert_eq!(STEAM_REF_V1.seed, 11);
        assert_eq!(STEAM_REF_V2.size, [17.0, 11.0, 14.0]);
        assert_eq!(STEAM_REF_V2.radius, 1.6);
        assert_eq!(STEAM_REF_V2.velocity, 2.6);
        assert_eq!(STEAM_REF_V2.wind, 0.55);
        assert_eq!(STEAM_REF_V2.flick, 0.55);
        assert_eq!(STEAM_REF_V2.seed, 29);

        // grades medidas
        assert_eq!(STEAM_REF_V0.density_dims, [28, 20, 32]);
        assert_eq!(STEAM_REF_V1.density_dims, [28, 19, 32]);
        assert_eq!(STEAM_REF_V2.density_dims, [32, 21, 26]);
        assert_eq!(STEAM_REF_V0.noise_dims, [56, 40, 64]);
        assert_eq!(STEAM_REF_V1.noise_dims, [56, 38, 64]);
        assert_eq!(STEAM_REF_V2.noise_dims, [64, 42, 52]);

        for var in &STEAM_REF_VARIANTS {
            // a origem é o canto do cubo do domínio em (-2.6, -sy/2, -0.3)
            assert_eq!(var.origin[0], -2.6);
            assert_eq!(var.origin[1], -var.size[1] / 2.0);
            assert_eq!(var.origin[2], -0.3);
            // grade de ruído tem o dobro de células e metade do voxel (noise_scale=2)
            for a in 0..3 {
                assert_eq!(var.noise_dims[a], var.density_dims[a] * 2);
            }
            assert!((var.noise_voxel_size - var.density_voxel_size / 2.0).abs() < 1e-7);
            assert!(
                (var.density_voxel_size - var.size[0].max(var.size[1]).max(var.size[2]) / 32.0)
                    .abs()
                    < 1e-6
            );
        }
    }

    #[test]
    fn frames_finitos_e_dentro_do_dominio() {
        for var in &STEAM_REF_VARIANTS {
            assert_eq!(var.frames.len(), 16);
            assert_eq!(var.frames.len(), STEAM_REF_FRAME_END as usize);
            assert_eq!(var.num_frames(), 16);

            for (i, f) in var.frames.iter().enumerate() {
                assert_eq!(f.frame, STEAM_REF_FRAME_START + i as u32);
                assert_eq!(var.frame(f.frame), Some(f));

                assert!(
                    f.mass.is_finite() && f.mass > 0.0,
                    "V{} f{} mass",
                    var.variant,
                    f.frame
                );
                assert!(f.thermal_energy.is_finite() && f.thermal_energy > 0.0);
                assert!(f.kinetic_energy.is_finite() && f.kinetic_energy >= 0.0);
                assert!(f.max_density.is_finite() && f.max_density > 0.0 && f.max_density <= 1.0);
                assert!(f.max_temp.is_finite() && f.max_temp > 1.5 && f.max_temp < 1.7);

                // o campo de ruído (grade fina) tem massa e máximo maiores que o coarse
                assert!(f.mass_noise.is_finite() && f.mass_noise > f.mass);
                assert!(f.max_density_noise.is_finite() && f.max_density_noise >= f.max_density);
                assert!(f.max_density_noise < 2.0);

                for c in f.centroid {
                    assert!(c.is_finite());
                }
                for c in f.centroid_noise {
                    assert!(c.is_finite());
                }
                // centroides dentro dos limites nominais do domínio
                for a in 0..3 {
                    let lo = var.origin[a];
                    let hi = var.origin[a] + var.size[a];
                    assert!(
                        f.centroid[a] >= lo && f.centroid[a] <= hi,
                        "V{} f{} centroid[{a}]={} fora de [{lo},{hi}]",
                        var.variant,
                        f.frame,
                        f.centroid[a]
                    );
                    assert!(
                        f.centroid_noise[a] >= lo && f.centroid_noise[a] <= hi,
                        "V{} f{} centroid_noise[{a}]={} fora de [{lo},{hi}]",
                        var.variant,
                        f.frame,
                        f.centroid_noise[a]
                    );
                }
                // a grade fina de ruído acompanha o centroide coarse (upres + wavelet)
                let d = dist3(f.centroid, f.centroid_noise);
                assert!(
                    d < 0.2,
                    "V{} f{} centroide noise deslocado {d} m",
                    var.variant,
                    f.frame
                );
            }
        }
    }

    #[test]
    fn keyframes_exatas_e_intervalos() {
        // Valores esperados das séries geradas com o Python 3.13.13 do Blender
        // (random.seed(seed); emissor a cada 8 frames; vento a cada 30 frames com o mesmo
        // estado de random), conferidos contra as fcurves do .blend para NF=16.
        let expected_density: [[f32; 3]; 3] = [
            [0.8810177, 0.72788537, 0.8150224],
            [0.6833343, 0.6081593, 0.3530526],
            [0.69853455, 0.8097925, 0.5353319],
        ];
        let expected_wind: [[f32; 2]; 3] = [
            [0.6961013, 0.7055626],
            [0.51297754, 0.5277445],
            [0.49611002, 0.5814828],
        ];

        for (vi, var) in STEAM_REF_VARIANTS.iter().enumerate() {
            let d_frames: Vec<u32> = var.emitter_density_keys.iter().map(|k| k.frame).collect();
            let o_frames: Vec<u32> = var
                .emitter_texture_offset_keys
                .iter()
                .map(|k| k.frame)
                .collect();
            let w_frames: Vec<u32> = var.wind_strength_keys.iter().map(|k| k.frame).collect();
            assert_eq!(d_frames, vec![1, 9, 17]);
            assert_eq!(o_frames, vec![1, 9, 17]);
            assert_eq!(w_frames, vec![1, 31]);

            assert_eq!(var.emitter_density_keys.len(), 3);
            for (i, k) in var.emitter_density_keys.iter().enumerate() {
                // max(0.12, 1 - flick*random.random()) fica em [0.12, 1]
                assert!(k.value >= 0.12 && k.value <= 1.0);
                assert!((k.value - expected_density[vi][i]).abs() < 1e-6);
            }
            for (i, k) in var.emitter_texture_offset_keys.iter().enumerate() {
                // texture_offset = k*0.11
                assert!((k.value - k.frame as f32 * 0.11).abs() < 1e-5);
                if i > 0 {
                    assert!(k.value > var.emitter_texture_offset_keys[i - 1].value);
                }
            }
            assert_eq!(var.wind_strength_keys.len(), 2);
            for (i, k) in var.wind_strength_keys.iter().enumerate() {
                // wind*(0.7 + 0.7*random.random()) fica em [0.7*wind, 1.4*wind]
                assert!(k.value >= var.wind * 0.7 - 1e-6);
                assert!(k.value <= var.wind * 1.4 + 1e-6);
                assert!((k.value - expected_wind[vi][i]).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn amostras_por_frame_e_interpolacao() {
        // amostras da fcurve Bézier do Blender em frames-chave e nos extremos
        assert_eq!(STEAM_REF_V0.emitter_density_sample(1), Some(0.8810177));
        assert_eq!(STEAM_REF_V0.emitter_density_sample(9), Some(0.72788537));
        assert_eq!(STEAM_REF_V0.emitter_density_sample(16), Some(0.8112782));
        assert_eq!(STEAM_REF_V1.emitter_density_sample(16), Some(0.3609308));
        assert_eq!(STEAM_REF_V2.emitter_density_sample(16), Some(0.5471251));
        assert_eq!(STEAM_REF_V0.wind_strength_sample(1), Some(0.6961013));
        assert_eq!(STEAM_REF_V0.wind_strength_sample(16), Some(0.7008319));
        assert_eq!(STEAM_REF_V0.emitter_texture_offset_sample(1), Some(0.11));
        assert_eq!(STEAM_REF_V0.emitter_texture_offset_sample(9), Some(0.99));

        // fora do intervalo 1..=16 não há amostra
        for var in &STEAM_REF_VARIANTS {
            assert_eq!(var.emitter_density_sample(0), None);
            assert_eq!(var.emitter_density_sample(17), None);
            assert_eq!(var.emitter_texture_offset_sample(17), None);
            assert_eq!(var.wind_strength_sample(0), None);
            assert_eq!(var.wind_strength_sample(17), None);

            assert_eq!(var.emitter_density_by_frame.len(), 16);
            assert_eq!(var.emitter_texture_offset_by_frame.len(), 16);
            assert_eq!(var.wind_strength_by_frame.len(), 16);

            // keyframes e amostras do Blender coincidem nos frames em que a keyframe existe
            for k in var.emitter_density_keys {
                if let Some(s) = var.emitter_density_sample(k.frame) {
                    assert!((s - k.value).abs() < 1e-6);
                }
            }
            for k in var.emitter_texture_offset_keys {
                if let Some(s) = var.emitter_texture_offset_sample(k.frame) {
                    assert!((s - k.value).abs() < 1e-5);
                }
            }
            if let Some(s) = var.wind_strength_sample(1) {
                assert!((s - var.wind_strength_keys[0].value).abs() < 1e-6);
            }

            // as curvas por frame ficam no envelope das keyframes (Bézier sem overshoot aqui)
            let dmin = var
                .emitter_density_keys
                .iter()
                .map(|k| k.value)
                .fold(f32::INFINITY, f32::min);
            let dmax = var
                .emitter_density_keys
                .iter()
                .map(|k| k.value)
                .fold(f32::NEG_INFINITY, f32::max);
            for s in var.emitter_density_by_frame {
                assert!(s.is_finite() && *s >= dmin - 0.02 && *s <= dmax + 0.02);
            }
            for pair in var.emitter_texture_offset_by_frame.windows(2) {
                assert!(pair[1] > pair[0]);
            }
            for pair in var.wind_strength_by_frame.windows(2) {
                assert!(pair[1] >= pair[0]);
            }

            // interpolação linear das keyframes (aproximação) e clamp nos extremos
            let kd = var.emitter_density_keys;
            assert!((var.emitter_density_at(kd[0].frame as f32) - kd[0].value).abs() < 1e-6);
            assert!((var.emitter_density_at(kd[1].frame as f32) - kd[1].value).abs() < 1e-6);
            assert!((var.emitter_density_at(kd[2].frame as f32) - kd[2].value).abs() < 1e-6);
            let mid = 0.5 * (kd[0].value + kd[1].value);
            assert!((var.emitter_density_at(5.0) - mid).abs() < 1e-6);
            assert_eq!(var.emitter_density_at(0.0), kd[0].value);
            assert_eq!(var.emitter_density_at(99.0), kd[2].value);

            let kw = var.wind_strength_keys;
            assert!((var.wind_strength_at(1.0) - kw[0].value).abs() < 1e-6);
            assert!((var.wind_strength_at(31.0) - kw[1].value).abs() < 1e-6);
            let wmid = 0.5 * (kw[0].value + kw[1].value);
            assert!((var.wind_strength_at(16.0) - wmid).abs() < 1e-6);
            assert_eq!(var.wind_strength_at(-5.0), kw[0].value);
            assert_eq!(var.wind_strength_at(100.0), kw[1].value);

            let ko = var.emitter_texture_offset_keys;
            assert!(
                (var.emitter_texture_offset_at(13.0) - 0.5 * (ko[1].value + ko[2].value)).abs()
                    < 1e-6
            );
        }

        // função genérica
        assert_eq!(interpolate_keys(&[], 5.0), 0.0);
        let one = [SteamRefKey {
            frame: 10,
            value: 1.5,
        }];
        assert_eq!(interpolate_keys(&one, 0.0), 1.5);
        assert_eq!(interpolate_keys(&one, 50.0), 1.5);
        let two = [
            SteamRefKey {
                frame: 10,
                value: 2.0,
            },
            SteamRefKey {
                frame: 20,
                value: 4.0,
            },
        ];
        assert_eq!(interpolate_keys(&two, 0.0), 2.0);
        assert_eq!(interpolate_keys(&two, 99.0), 4.0);
        assert!((interpolate_keys(&two, 12.5) - 2.5).abs() < 1e-7);
    }

    #[test]
    fn monotonicidade_e_tendencias() {
        for var in &STEAM_REF_VARIANTS {
            let fs = var.frames;

            // energia térmica e energia cinética aproximada sobem nos 16 frames
            for w in fs.windows(2) {
                assert!(
                    w[1].thermal_energy >= w[0].thermal_energy,
                    "V{} energia térmica caiu de {} para {}",
                    var.variant,
                    w[0].frame,
                    w[1].frame
                );
                assert!(
                    w[1].kinetic_energy >= w[0].kinetic_energy,
                    "V{} energia cinética caiu de {} para {}",
                    var.variant,
                    w[0].frame,
                    w[1].frame
                );
            }

            // a pluma ganha massa e sobe: centroide Z final > inicial e média dos últimos 4
            // frames > média dos primeiros 4 (há oscilações locais no transiente)
            let first = var.first();
            let last = var.last();
            assert!(last.mass > first.mass * 1.5);
            assert!(last.mass_noise > first.mass_noise);
            assert!(last.centroid[2] > first.centroid[2]);
            let z_first4: f32 = fs[..4].iter().map(|f| f.centroid[2]).sum::<f32>() / 4.0;
            let z_last4: f32 = fs[12..].iter().map(|f| f.centroid[2]).sum::<f32>() / 4.0;
            assert!(z_last4 > z_first4);
            assert!(last.kinetic_energy > first.kinetic_energy);
            assert!(last.thermal_energy > first.thermal_energy);
        }

        // V0 e V1 têm massa estritamente crescente nos 16 frames; V2 tem o "puff" do frame 8
        for vi in [0usize, 1] {
            let fs = STEAM_REF_VARIANTS[vi].frames;
            for w in fs.windows(2) {
                assert!(w[1].mass > w[0].mass);
            }
        }
        let v2 = &STEAM_REF_V2;
        let f7 = v2.frame(7).expect("frame 7");
        let f8 = v2.frame(8).expect("frame 8");
        assert!((f7.mass - 0.421607).abs() < 1e-4);
        assert!((f8.mass - 1.081291).abs() < 1e-4);
        assert!(f8.mass > f7.mass * 2.0);
        assert!(f7.centroid[0] < -0.4);
        assert!(f8.centroid[0] > -0.1);
    }

    #[test]
    fn consultas_por_variante() {
        assert!(steam_ref(0).is_some());
        assert_eq!(steam_ref(0).unwrap().variant, 0);
        assert_eq!(steam_ref(1).unwrap().variant, 1);
        assert_eq!(steam_ref(2).unwrap().variant, 2);
        assert!(steam_ref(3).is_none());
        assert!(steam_ref(u8::MAX).is_none());

        assert_eq!(steam_ref_frames(0).unwrap().len(), 16);
        assert!(steam_ref_frames(3).is_none());

        let v0 = steam_ref(0).unwrap();
        assert_eq!(v0.first().frame, 1);
        assert_eq!(v0.last().frame, 16);
        assert_eq!(v0.num_frames(), 16);
        assert!(v0.frame(0).is_none());
        assert_eq!(v0.frame(1), Some(v0.first()));
        assert_eq!(v0.frame(16), Some(v0.last()));
        assert!(v0.frame(17).is_none());
        assert_eq!(steam_ref_frame(0, 8).unwrap().frame, 8);
        assert_eq!(steam_ref_frame(0, 8), Some(&v0.frames[7]));
        assert_eq!(steam_ref_frame(1, 16).unwrap().frame, 16);
        assert!(steam_ref_frame(2, 17).is_none());
        assert!(steam_ref_frame(9, 1).is_none());

        // const e static carregam as mesmas fixtures
        assert_eq!(STEAM_REF_V0.frames, v0.frames);
        assert_eq!(STEAM_REF_V1.frames, steam_ref(1).unwrap().frames);
        assert_eq!(STEAM_REF_V2.frames, steam_ref(2).unwrap().frames);
    }
}
