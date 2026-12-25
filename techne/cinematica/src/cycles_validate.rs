//! Cycles-Rust **C8** — validação offline contra Blender 5.3.1/Cycles (fixtures embutidas).
//!
//! # O que é
//!
//! Infraestrutura determinística que compara o renderizador próprio (`render::render`,
//! `render::render_passes`, `render::render_adaptive` + `render::denoise` e `agx::agx_display`)
//! com referências **medidas offline** no Blender 5.3.1/Cycles em cinco cenas controladas. Nenhum
//! teste ou função deste módulo chama Blender, Python ou rede: as fixtures (médias RGB lineares
//! de patches, PNGs Standard/AgX 8-bit, máscara de silhueta, cobertura e sondas de céu) estão
//! embutidas em constantes Rust. As cenas são construídas com `mesh::Builder`/`Scene`/`Project`/
//! `Maps::default()` em [`ValidationScene::build`] e reproduzem a mesma geometria, câmera, lente
//! (36 mm, sensor horizontal), aspecto (1.5), sol e mundo usados no script offline do Blender.
//!
//! # Convenção de comparação (documentada)
//!
//! - **Linear**: OpenEXR 32-bit float do Cycles (espaço de cena linear Rec.709, sem view
//!   transform). O Rust devolve `Frame.rgb` linear; comparam-se médias de patches.
//! - **Standard 8-bit**: PNG do Cycles com `view_transform='Standard'`, `look='None'`,
//!   `exposure=0.35`. O Rust aplica `srgb_encode(linear * 2^0.35)` pixel a pixel e tira a média
//!   do patch (em níveis 0..255). Esse modo **satura em 255** para céu/emissores > 1 (as fixtures
//!   registram 255 e a comparação de patches saturados perde informação; por isso AgX/linear são
//!   as métricas principais).
//! - **AgX 8-bit**: PNG do Cycles com `view_transform='AgX'`, `look='None'` (default do
//!   Blender 5.3.1/`shot.py`), `exposure=0.35`. O Rust aplica
//!   `agx::agx_display(rgb, 0.35, AgxLook::None)` pixel a pixel e tira a média do patch.
//!   Looks AgX (`Punchy`, contrastes etc.) e `AgX - Greyscale` estão **fora do escopo** aqui
//!   (já cobertos pelos testes offline de `agx.rs`).
//! - **Eixo de pixels**: retângulos `[x0,x1)×[y0,y1)` com origem no topo, índice `y*w+x`
//!   (`Frame.rgb`), idênticos à leitura das imagens do Blender (invertendo o eixo y do buffer).
//! - **Filtro de pixel**: jitter box do Rust (`[-0.5,0.5]` px, 1 spp por amostra) contra
//!   `cycles.pixel_filter_type='BOX'`, `filter_width=1.0` no Blender.
//!
//! # Captura offline (fora do runtime/testes)
//!
//! Rodado uma vez em 25/12/2026 com `/opt/homebrew/bin/blender --background --factory-startup
//! --python <script temporário fora do repositório>` (Blender 5.3.1, Cycles CPU, 128 spp,
//! `use_adaptive_sampling=False`, `use_denoising=False`, `max_bounces=6`, `diffuse_bounces=3`,
//! `glossy_bounces=3`, `transmission_bounces=4`, `caustics_reflective/refractive=False`,
//! `sample_clamp_indirect=8.0`, `sample_clamp_direct=0.0`, resolução 48×32, aspecto 1.5).
//! O script criou a mesma geometria/câmera/materiais equivalentes:
//!
//! - **Sol**: lâmpada SUN com `energy = 0.55 * shot.sun.strength = 3.795`, cor
//!   `(1.0, 0.83, 0.64)`, `angle = 0.53°` (diâmetro angular; mesmo `sun_e` do Rust:
//!   `SUN_SCALE=0.55`), direção `sun_dir` do shot (`elevation=27°`, `shadow_direction=-57.5°`);
//!   nas cenas escuras `strength=0`.
//! - **Céu**: world shader `ShaderNodeTexSky` `MULTIPLE_SCATTERING`, `sun_disc=False`,
//!   `sun_elevation=27°`, `sun_rotation=-32.5°` (azimute do sol = `90° - rotation` = 122.5°),
//!   `air_density=1.0`, `aerosol_density=1.6`, `altitude=100 m` → `ShaderNodeHueSaturation`
//!   (`Saturation=0.52`) → Background (`Strength=0.115`); nas cenas escuras o world é preto
//!   (`strength=0`). O Rust usa `render::sky()` analítico com os mesmos campos do `Shot`.
//! - **Materiais**: `__const:r,g,b` → Principled BSDF Base Color=(r,g,b), Roughness=0.62,
//!   Metallic=0, IOR=1.45, Specular IOR Level=0.5; `st_e_warm`/`st_e_red` → Base Color=0.4·c,
//!   Roughness=0.3, Emission Color=c, Emission Strength=5/14; `tower_lamp` → Base Color preto,
//!   Roughness=0.5, Specular=0, Emission=(1,.84,.62)×5; `veh_chrome` → Metallic=1,
//!   Base Color=(0.6462)³, Roughness=0.1422, Specular=1 (valores nominais do material; no Rust
//!   `veh_chrome` tem poeira procedural que varia cor/rugosidade por posição);
//!   `st_glass` → Base Color=trans_col (0.78,0.87,0.86), Roughness=0.04, IOR=1.5,
//!   Transmission Weight=0.88, Specular IOR Level=0.5 (o Rust usa Fresnel/refração determinística
//!   com tint `trans_col` aplicado na entrada da placa e 12% opaco escuro; erro medido 0,67%).
//! - **Sondas de céu**: render 49×33 (pixel central exato) em 6 direções unitárias, com o mesmo
//!   world (força/saturação do shot) em 64 spp; as médias lineares do pixel central são as
//!   fixtures [`SKY_PROBES`].
//! - **Máscara de silhueta S1**: passe com `film_transparent=True`, alpha 64 spp; máscara
//!   `alpha > 0.5` e cobertura média de alpha (`0.7982`). O Rust estima cobertura/alpha a partir
//!   de `render_passes().depth` (`alpha_i ≈ 1 - depth_i / sky_depth`, `sky_depth=1e5`) e compara
//!   a máscara binária em `depth < 0.5 * sky_depth`.
//!
//! # Cenas e fixtures
//!
//! | cena | o que exercita | patches |
//! |---|---|---|
//! | `s1_diffuse_outdoor` | chão/parede/cubo difusos, sol direto (sombra do cubo), céu Multiple-Scattering, bounce indireto | `sky`, `wall`, `cube_front`, `floor_sun`, `floor_shadow` + silhueta |
//! | `s2_white_furnace` | forno branco: caixa fechada emissiva `tower_lamp` (L=[5,4.2,3.1]) com painel difuso branco `__const:1,1,1` | `furnace_panel` |
//! | `s3_chrome_sun` | painel metálico inclinado `veh_chrome` refletindo o sol (lobo GGX) e o céu, chão difuso | `sky`, `chrome_center`, `chrome_body`, `floor_sun` |
//! | `s4_glass_emissive` | emissor vermelho `st_e_red` e quente `st_e_warm` diretos, placa fechada de vidro `st_glass` (duas interfaces) transmitindo o quente | `emit_red_direct`, `emit_warm_direct`, `glass_transmitted` |
//! | `s5_emitter_floor` | painel emissivo quente `st_e_warm` iluminando chão difuso (NEE/MIS de emissor finito, queda com distância) | `emitter_direct`, `floor_hot`, `floor_far` |
//!
//! Todas as cenas usam `width=48`, `height=32` (`aspect=1.5`), `spp=32` no Rust
//! ([`VALIDATION_SPP`]) e exposição 0.35 nos displays; as fixtures lineares/PNG do Cycles usam
//! 128 spp (ruído residual pequeno; ver limitações).
//!
//! # Números medidos (Rust 48×32, 32 spp vs Cycles 128 spp)
//!
//! Rodada C8-2 (calibração de paridade). Erros relativos de **luminância linear** por patch
//! (e MAE 8-bit Standard/AgX em níveis):
//!
//! | cena/patch | erro lum. linear | MAE Standard | MAE AgX | tolerância (lin / std / agx) |
//! |---|---|---|---|---|
//! | S1 sky | 0.0452 (4,5%) | 0,0 | 1,15 | 0.06 / 0.5 / 2.0 |
//! | S1 wall | 0.0193 | 1,28 | 1,51 | 0.03 / 2.5 / 2.5 |
//! | S1 cube_front | 0.0121 | 0,43 | 0,63 | 0.03 / 1.5 / 1.5 |
//! | S1 floor_sun | 0.0072 | 1,03 | 0,35 | 0.02 / 2.5 / 1.5 |
//! | S1 floor_shadow | 0.0172 | 0,86 | 0,46 | 0.03 / 2.0 / 1.5 |
//! | S2 furnace_panel | 0.0029 | 0,0 | 0,03 | 0.01 / 0.5 / 0.5 |
//! | S3 sky | 0.0193 | 0,0 | 0,37 | 0.03 / 0.5 / 1.0 |
//! | S3 chrome_center | 0.0851 | 0,0 | 0,03 | 0.095 / 0.5 / 0.5 |
//! | S3 chrome_body | 0.1769 | 0,0 | 4,07 | 0.20 / 0.5 / 6.0 |
//! | S3 floor_sun | 0.0208 | 2,78 | 0,92 | 0.035 / 4.5 / 2.0 |
//! | S4 emit_red_direct | 0.0003 | 0,04 | 0,06 | 0.005 / 0.5 / 0.4 |
//! | S4 emit_warm_direct | 0.0019 | 0,00 | 0,01 | 0.01 / 0.5 / 0.3 |
//! | S4 glass_transmitted | 0.0067 | 0,0 (saturado) | 0,18 | 0.015 / 0.5 / 0.5 |
//! | S5 emitter_direct | 0.0002 | 0,00 | 0,03 | 0.005 / 0.5 / 0.3 |
//! | S5 floor_hot | 0.0237 | 1,73 | 1,90 | 0.035 / 3.0 / 3.2 |
//! | S5 floor_far | 0.0128 | 0,36 | 0,42 | 0.02 / 1.0 / 1.0 |
//!
//! Sondas de céu (erro relativo de luminância; canal máx. entre 1,3% e 3,2%): `zenith` 0.0165,
//! `sun_el27` 0.0204, `sun_el15` 0.0125, `mid_opp45` 0.0221, `hor_sun` 0.0283, `hor_opp` 0.0119
//! (tolerâncias apertadas 0.025–0.04 em [`SKY_PROBES`]). Silhueta S1: cobertura estimada 0.7979 vs
//! 0.7982 (erro 0.00033), IoU da máscara 0.9888. `render_passes`: beauty bit-idêntico ao `render`;
//! sunmap do chão ao sol = 1.4686 (teórico `lum(sun_e)·cos27° ≈ 1.469`), sombra = 0, céu = 0.
//! `render_adaptive` (threshold 0.02, 1..16 spp, check_every 4, denoise 2 passadas força 0.8):
//! 21.405 amostras de 24.576 (87,1% do orçamento), 293 pixels convergidos, 5 iterações, média
//! 13,94 spp; erro máximo de patch vs Cycles 0.0457 (dominado por S1 `sky`) e vs render fixo Rust
//! 0.0298 (`AdaptiveValidation::max_vs_fixed_rel_lum_error`).
//!
//! # Auditoria de discrepâncias (honesta)
//!
//! 1. **Céu analítico calibrado (residual pequeno)**: `render::sky` agora ajusta o
//!    Multiple-Scattering do Blender 5.3.1 em 8 termos positivos (domo azul + gradiente + haze
//!    de horizonte com back-scatter anti-solar; aureola larga μ^3,24 e estreita μ^40 com reforço
//!    baixo; brilho quente de horizonte no azimute do sol e camada fina de 2%). Sondas oficiais:
//!    1,2–2,8% de luminância (antes 70–96%); patch S1 `sky` 4,5% e S3 `sky` 1,9%. Contra uma grade
//!    offline completa do céu (96×48, mesmo world), RMS relativo ~4% e erro máximo local ~24% no
//!    horizonte (faixa estreita onde o ajuste analítico suaviza). O ramo `twilight`/`night` não
//!    foi recalibrado (continua o modelo stand-in) e o céu é preto abaixo do horizonte (o bounce
//!    do chão vem de geometria real; antes um fade de 45% contaminava o ambiente SH).
//! 2. **NEE de emissores e throughput (corrigidos)**: o `tmax` do raio de sombra agora é medido ao
//!    longo do raio a partir da origem deslocada até o plano do emissor (não a partir de `p`), então
//!    uma face paralela a `ng` não se auto-oclui. Regressão controlada (painel difuso branco +
//!    emissor `tower_lamp` 2×2 m paralelo a 2 m): razão vs integral difusa analítica ~1,01 (antes
//!    0,189, só BSDF); S2 forno branco 0,29% de erro (antes 15,6%). Também foi corrigido o peso
//!    de `throughput` nos termos de NEE de vértices secundários (antes a luz indireta de sol/
//!    emissores não era multiplicada pelo albedo/throughput do caminho): S1 `wall` 1,9%,
//!    `cube_front` 1,2%, `floor_shadow` 1,7% (antes 45%/14%/74%).
//! 3. **GGX/sol/budget (calibrados)**: `spec` dielétrico mapeia `Specular IOR Level` (`F0 =
//!    0.08·spec`, 0,5→0,04; metais usam a cor base), com Smith GGX separável exato (`alpha=rough²`)
//!    e Fresnel Schlick; o albedo difuso usa budget `1 − 0.35·f0_avg`. O forno branco fecha
//!    0,9998 / 1,006 / 1,027 de refletância em 0°/45°/70° (Principled/Cycles: 0,9997 a 70° não
//!    medido; o teste de conservação aceita até 1,03 em forno fechado). S1 `floor_sun` 0,7%, S3
//!    `floor_sun` 2,1%, S5 `floor_hot` 2,4%, `floor_far` 1,3%; `emitter_direct`/`emit_*_direct`
//!    ≤0,2%. O antigo F0 efetivo 0,02 e budget 0,956 deixavam o sol isolado ~26% baixo.
//! 4. **Vidro `st_glass`**: o tint `trans_col` agora é aplicado uma vez, na entrada do vidro
//!    (não de novo na saída da placa): `glass_transmitted` erra 0,67% (antes 15,9%). A
//!    interpretação de tint por corpo (uma vez por travessia da placa) reproduz a fixture
//!    Principled; vidros multicamada/reentrantes podem divergir.
//! 5. **`veh_chrome`/poeira procedural (maior lacuna restante)**: a cena S3 usa o material
//!    procedural do Rust (poeira em posição), enquanto o Blender usa um Principled uniforme
//!    nominal (metal 1, Base Color 0,6462, Roughness 0,1422). No painel, o `veh_chrome` Rust tem
//!    média `col ≈ 0,687` (+6,3%) e `rough ≈ 0,1525` (+7,3%). Resultado: `chrome_center` 8,5% e
//!    `chrome_body` 17,7% acima da referência. Forçando o material nominal no renderer (teste de
//!    diagnóstico, não alteração permanente), os erros caem para 1,6% e 6,6% — o resíduo de 6,6%
//!    no corpo é a direção de reflexão do céu no ajuste analítico. Não foi feita compensação
//!    global de metal no renderer para não falsear o material procedural; a diferença fica
//!    documentada e `chrome_body` mantém tolerância 0,20.
//! 6. **Materiais procedurais**: texturas procedurais, bump, translucidez, camadas de sujeira e
//!    imagens (`albedo_image` etc.) não são reproduzidas em Cycles nesta validação; usamos
//!    materiais simples equivalentes (constantes/difuso/metálico/vidro/emissivo). O `veh_chrome`
//!    é o único caso com ruído procedural no Rust além do substituto uniforme do Blender.
//! 7. **Fora do escopo**: looks AgX (`Punchy`, contrastes, Greyscale), denoise neural/OIDN,
//!    denoise temporal/AOVs, volumes/atmosfera, motion blur, caustics ligados, texturas de
//!    imagem, GPU/SIMD, UI/render final integrado, cenas complexas do repo (harbour/village/
//!    quarteiro/cidade) — que ficam para uma validação visual/estatística futura com fixtures
//!    próprias. O `render_adaptive`/denoise aqui é o nativo C6 (À-Trous simplificado), não OIDN.
//! 8. **Limitações das fixtures e do transporte**: 128 spp no Cycles (ruído residual, sobretudo
//!    nos patches escuros/reflexões e no forno branco) e 48×32 (patches pequenos, filtro box); o
//!    Standard 8-bit satura em 255; o transporte difuso do céu agora é por amostragem de BSDF
//!    (ruído Monte Carlo em 1 spp, convergido em 32 spp/patch médio) em vez do SH determinístico
//!    antigo; `render_adaptive`/denoise são o nativo C6. Tolerâncias foram apertadas em relação à
//!    rodada anterior; os testes rodam em <1 s em CPU, sem Blender/rede, e são bit-determinísticos
//!    (verificado rodando o relatório duas vezes).
//!
use crate::agx::{self, AgxLook};
use crate::math::{add, cross, mul, norm, sub, Mat4, V3};
use crate::mesh::Builder;
use crate::project::{CameraKey, Project};
use crate::render::{self, AdaptiveOpts, AdaptiveStats, DenoiseOpts};
use crate::scene::{Object, Scene};
use crate::texture::Maps;
use std::sync::Arc;

/// Versão do Blender usada na captura offline das fixtures.
pub const BLENDER_VERSION: &str = "5.3.1";
/// Data da captura offline (UTC).
pub const CAPTURE_DATE: &str = "2026-12-25";
/// SPP do Cycles na captura offline das referências lineares/PNG.
pub const CAPTURE_SAMPLES: u32 = 128;
/// Largura das imagens de validação.
pub const VALIDATION_WIDTH: usize = 48;
/// Altura das imagens de validação.
pub const VALIDATION_HEIGHT: usize = 32;
/// Aspecto (largura/altura) das cenas de validação.
pub const VALIDATION_ASPECT: f32 = 1.5;
/// SPP do renderizador Rust nos testes de validação.
pub const VALIDATION_SPP: u32 = 32;
/// Exposição (stops) usada na comparação Standard/AgX com o Blender.
pub const VALIDATION_EXPOSURE: f32 = 0.35;

/// Retângulo de pixels `[x0, x1) × [y0, y1)` com origem no topo (índice `y*w + x`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PatchRect {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
}

impl PatchRect {
    pub const fn new(x0: usize, y0: usize, x1: usize, y1: usize) -> PatchRect {
        PatchRect { x0, y0, x1, y1 }
    }
    pub const fn width(&self) -> usize {
        self.x1.saturating_sub(self.x0)
    }
    pub const fn height(&self) -> usize {
        self.y1.saturating_sub(self.y0)
    }
    pub const fn area(&self) -> usize {
        self.width() * self.height()
    }
}

/// Fixture de um patch de referência medido offline no Blender/Cycles (EXR linear e PNG
/// Standard/AgX 8-bit).
#[derive(Clone, Copy, Debug)]
pub struct PatchFixture {
    pub name: &'static str,
    pub rect: PatchRect,
    /// Média RGB linear de cena (OpenEXR 32-bit, sem view transform).
    pub linear: [f32; 3],
    /// Média RGB 8-bit (0..255) com view transform Standard + exposição 0.35.
    pub standard8: [f32; 3],
    /// Média RGB 8-bit (0..255) com view transform AgX (look None) + exposição 0.35.
    pub agx8: [f32; 3],
    /// Tolerância relativa de luminância para a média linear.
    pub linear_tol: f32,
    /// Tolerância em níveis 8-bit (MAE dos 3 canais) para Standard.
    pub standard8_tol: f32,
    /// Tolerância em níveis 8-bit (MAE dos 3 canais) para AgX.
    pub agx8_tol: f32,
}

/// Fixture de uma cena de validação.
#[derive(Clone, Copy, Debug)]
pub struct SceneFixture {
    pub id: &'static str,
    pub description: &'static str,
    pub patches: &'static [PatchFixture],
    /// Máscara de silhueta (alpha > 0.5 do Cycles, linhas de cima para baixo; `#` = geometria).
    pub mask_rows: Option<&'static [&'static str]>,
    /// Cobertura média de alpha do Cycles (0..1).
    pub coverage: Option<f32>,
}

/// Sonda direcional do céu (radiância do world do Cycles em uma direção).
#[derive(Clone, Copy, Debug)]
pub struct SkyProbeFixture {
    pub name: &'static str,
    /// Direção unitária (mundo, Z para cima).
    pub dir: [f32; 3],
    /// Radiância média linear de cena do world no Blender (após saturação/força do shot).
    pub linear: [f32; 3],
    /// Tolerância relativa de luminância.
    pub tol: f32,
}

const S1_MASK: &[&str] = &[
    "................................................",
    "................................................",
    "................................................",
    "................................................",
    "................................................",
    "................................................",
    "################################################",
    "################################################",
    "################################################",
    "################################################",
    "################################################",
    "################################################",
    "################################################",
    "################################################",
    "################################################",
    "################################################",
    "################################################",
    "################################################",
    "################################################",
    "################################################",
    "################################################",
    "################################################",
    "################################################",
    "################################################",
    "################################################",
    "################################################",
    "################################################",
    "################################################",
    "################################################",
    "################################################",
    "################################################",
    "################################################",
];

const S1_PATCHES: &[PatchFixture] = &[
    PatchFixture {
        name: "sky",
        rect: PatchRect::new(34, 1, 44, 5),
        linear: [1.2908, 1.454, 1.5485],
        standard8: [255.0, 255.0, 255.0],
        agx8: [212.025, 215.25, 216.925],
        linear_tol: 0.06,
        standard8_tol: 0.5,
        agx8_tol: 2.0,
    },
    PatchFixture {
        name: "wall",
        rect: PatchRect::new(4, 7, 14, 12),
        linear: [0.2046, 0.1563, 0.1312],
        standard8: [139.72, 123.36, 113.62],
        agx8: [137.6, 122.94, 113.86],
        linear_tol: 0.03,
        standard8_tol: 2.5,
        agx8_tol: 2.5,
    },
    PatchFixture {
        name: "cube_front",
        rect: PatchRect::new(18, 16, 27, 22),
        linear: [0.2674, 0.0766, 0.0661],
        standard8: [157.7593, 88.037, 81.9259],
        agx8: [154.4259, 87.8519, 79.463],
        linear_tol: 0.03,
        standard8_tol: 1.5,
        agx8_tol: 1.5,
    },
    PatchFixture {
        name: "floor_sun",
        rect: PatchRect::new(4, 26, 14, 31),
        linear: [0.7225, 0.6731, 0.6551],
        standard8: [244.82, 238.16, 235.4],
        agx8: [193.38, 190.9, 190.14],
        linear_tol: 0.02,
        standard8_tol: 2.5,
        agx8_tol: 1.5,
    },
    PatchFixture {
        name: "floor_shadow",
        rect: PatchRect::new(27, 26, 37, 31),
        linear: [0.2091, 0.2371, 0.3061],
        standard8: [140.98, 149.34, 167.74],
        agx8: [139.46, 146.8, 158.38],
        linear_tol: 0.03,
        standard8_tol: 2.0,
        agx8_tol: 1.5,
    },
];

const S2_PATCHES: &[PatchFixture] = &[PatchFixture {
    name: "furnace_panel",
    rect: PatchRect::new(4, 4, 44, 28),
    linear: [4.998, 4.1984, 3.0988],
    standard8: [255.0, 255.0, 255.0],
    agx8: [241.649, 238.1646, 233.2583],
    linear_tol: 0.01,
    standard8_tol: 0.5,
    agx8_tol: 0.5,
}];

const S3_PATCHES: &[PatchFixture] = &[
    PatchFixture {
        name: "sky",
        rect: PatchRect::new(34, 1, 44, 5),
        linear: [1.5612, 1.6175, 1.5823],
        standard8: [255.0, 255.0, 255.0],
        agx8: [217.125, 217.85, 217.35],
        linear_tol: 0.03,
        standard8_tol: 0.5,
        agx8_tol: 1.0,
    },
    PatchFixture {
        name: "chrome_center",
        rect: PatchRect::new(22, 14, 27, 19),
        linear: [218.6164, 181.8817, 140.8095],
        standard8: [255.0, 255.0, 255.0],
        agx8: [254.96, 254.92, 254.76],
        linear_tol: 0.095,
        standard8_tol: 0.5,
        agx8_tol: 0.5,
    },
    PatchFixture {
        name: "chrome_body",
        rect: PatchRect::new(26, 9, 31, 13),
        linear: [2.0459, 2.0252, 2.0137],
        standard8: [255.0, 255.0, 255.0],
        agx8: [222.15, 222.3, 222.45],
        linear_tol: 0.20,
        standard8_tol: 0.5,
        agx8_tol: 6.0,
    },
    PatchFixture {
        name: "floor_sun",
        rect: PatchRect::new(2, 25, 10, 29),
        linear: [0.7382, 0.6977, 0.6746],
        standard8: [247.125, 242.125, 238.5625],
        agx8: [194.25, 192.2812, 191.2188],
        linear_tol: 0.035,
        standard8_tol: 4.5,
        agx8_tol: 2.0,
    },
];

const S4_PATCHES: &[PatchFixture] = &[
    PatchFixture {
        name: "emit_red_direct",
        rect: PatchRect::new(4, 8, 14, 24),
        linear: [14.0049, 0.7001, 0.28],
        standard8: [255.0, 242.5938, 161.15],
        agx8: [254.9563, 217.2812, 209.6312],
        linear_tol: 0.005,
        standard8_tol: 0.5,
        agx8_tol: 0.4,
    },
    PatchFixture {
        name: "emit_warm_direct",
        rect: PatchRect::new(20, 6, 38, 9),
        linear: [5.0159, 3.6068, 2.1023],
        standard8: [255.0, 255.0, 255.0],
        agx8: [242.2963, 234.7593, 226.2593],
        linear_tol: 0.01,
        standard8_tol: 0.5,
        agx8_tol: 0.3,
    },
    PatchFixture {
        name: "glass_transmitted",
        rect: PatchRect::new(25, 12, 37, 25),
        linear: [2.8133, 2.2531, 1.2969],
        standard8: [255.0, 255.0, 255.0],
        agx8: [231.3333, 224.9103, 214.1538],
        linear_tol: 0.015,
        standard8_tol: 0.5,
        agx8_tol: 0.5,
    },
];

const S5_PATCHES: &[PatchFixture] = &[
    PatchFixture {
        name: "emitter_direct",
        rect: PatchRect::new(16, 5, 30, 9),
        linear: [5.0127, 3.6066, 2.1023],
        standard8: [255.0, 255.0, 255.0],
        agx8: [242.3393, 234.8393, 226.2857],
        linear_tol: 0.005,
        standard8_tol: 0.5,
        agx8_tol: 0.3,
    },
    PatchFixture {
        name: "floor_hot",
        rect: PatchRect::new(18, 19, 30, 23),
        linear: [0.2285, 0.1644, 0.0957],
        standard8: [146.5, 125.8333, 97.7292],
        agx8: [143.2917, 123.3333, 97.8333],
        linear_tol: 0.035,
        standard8_tol: 3.0,
        agx8_tol: 3.2,
    },
    PatchFixture {
        name: "floor_far",
        rect: PatchRect::new(4, 25, 14, 30),
        linear: [0.0787, 0.0566, 0.033],
        standard8: [88.58, 75.48, 57.46],
        agx8: [85.12, 70.2, 51.38],
        linear_tol: 0.02,
        standard8_tol: 1.0,
        agx8_tol: 1.0,
    },
];

/// Fixtures das cinco cenas de validação (medidas offline no Blender 5.3.1/Cycles).
pub const SCENE_FIXTURES: &[SceneFixture] = &[
    SceneFixture {
        id: "s1_diffuse_outdoor",
        description:
            "chão difuso + parede + cubo com sombra, sol direcional e céu múltiplo-espalhamento",
        patches: S1_PATCHES,
        mask_rows: Some(S1_MASK),
        coverage: Some(0.7982),
    },
    SceneFixture {
        id: "s2_white_furnace",
        description: "forno branco: caixa emissiva fechada (tower_lamp) com painel difuso branco",
        patches: S2_PATCHES,
        mask_rows: None,
        coverage: None,
    },
    SceneFixture {
        id: "s3_chrome_sun",
        description: "painel metálico inclinado (veh_chrome) refletindo o sol e o céu, chão difuso",
        patches: S3_PATCHES,
        mask_rows: None,
        coverage: None,
    },
    SceneFixture {
        id: "s4_glass_emissive",
        description: "emissores diretos vermelho/quente e placa de vidro (st_glass) transmitindo",
        patches: S4_PATCHES,
        mask_rows: None,
        coverage: None,
    },
    SceneFixture {
        id: "s5_emitter_floor",
        description: "painel emissivo quente iluminando um chão difuso (NEE/MIS de emissor finito)",
        patches: S5_PATCHES,
        mask_rows: None,
        coverage: None,
    },
];

/// Sondas de céu: radiância do world Multiple-Scattering do Cycles (saturação 0.52, força 0.115).
pub const SKY_PROBES: &[SkyProbeFixture] = &[
    SkyProbeFixture {
        name: "zenith",
        dir: [0.0, 0.0, 1.0],
        linear: [0.2563, 0.3088, 0.4199],
        tol: 0.03,
    },
    SkyProbeFixture {
        name: "sun_el27",
        dir: [-0.478737, 0.751467, 0.45399],
        linear: [3.404, 3.5283, 3.6286],
        tol: 0.035,
    },
    SkyProbeFixture {
        name: "sun_el15",
        dir: [-0.518992, 0.814654, 0.258819],
        linear: [2.7833, 2.9607, 3.1253],
        tol: 0.025,
    },
    SkyProbeFixture {
        name: "mid_opp45",
        dir: [0.379928, -0.596368, 0.707107],
        linear: [0.3137, 0.3802, 0.5163],
        tol: 0.035,
    },
    SkyProbeFixture {
        name: "hor_sun",
        dir: [-0.537192, 0.843223, 0.019996],
        linear: [4.8328, 4.5036, 3.9354],
        tol: 0.04,
    },
    SkyProbeFixture {
        name: "hor_opp",
        dir: [0.537192, -0.843223, 0.019996],
        linear: [1.3415, 1.3763, 1.352],
        tol: 0.025,
    },
];

/// Cenas controladas de validação (reproduzidas em Rust e no script offline do Blender).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ValidationScene {
    DiffuseOutdoor,
    WhiteFurnace,
    ChromeSun,
    GlassEmissive,
    EmitterFloor,
}

impl ValidationScene {
    pub const ALL: [ValidationScene; 5] = [
        ValidationScene::DiffuseOutdoor,
        ValidationScene::WhiteFurnace,
        ValidationScene::ChromeSun,
        ValidationScene::GlassEmissive,
        ValidationScene::EmitterFloor,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            ValidationScene::DiffuseOutdoor => "s1_diffuse_outdoor",
            ValidationScene::WhiteFurnace => "s2_white_furnace",
            ValidationScene::ChromeSun => "s3_chrome_sun",
            ValidationScene::GlassEmissive => "s4_glass_emissive",
            ValidationScene::EmitterFloor => "s5_emitter_floor",
        }
    }

    pub fn fixture(self) -> &'static SceneFixture {
        let id = self.id();
        for f in SCENE_FIXTURES {
            if f.id == id {
                return f;
            }
        }
        &SCENE_FIXTURES[0]
    }

    /// Constrói a cena Rust e o `Project`/`Shot` correspondente à cena de validação.
    pub fn build(self) -> (Scene, Project) {
        match self {
            ValidationScene::DiffuseOutdoor => build_s1(),
            ValidationScene::WhiteFurnace => build_s2(),
            ValidationScene::ChromeSun => build_s3(),
            ValidationScene::GlassEmissive => build_s4(),
            ValidationScene::EmitterFloor => build_s5(),
        }
    }
}

fn make_project(loc: V3, look: V3, lens: f32, dark: bool) -> Project {
    let mut proj = Project::default();
    proj.shot.aspect = VALIDATION_ASPECT;
    proj.shot.lens = lens;
    proj.shot.frames = 1;
    proj.shot.camera_keys = vec![
        CameraKey { at: 0.0, loc, look },
        CameraKey { at: 1.0, loc, look },
    ];
    proj.shot.clip = [0.5, 5000.0];
    if dark {
        proj.shot.sun.strength = 0.0;
        proj.shot.sky.strength = 0.0;
    }
    proj
}

fn into_scene(name: &str, mut b: Builder) -> Scene {
    Scene {
        objects: vec![Object {
            name: name.to_string(),
            mesh: Arc::new(b.build()),
            matrix: Mat4::IDENTITY,
            obj_rnd: 0.5,
        }],
        errors: Vec::new(),
    }
}

fn build_s1() -> (Scene, Project) {
    let proj = make_project([0.0, -5.5, 2.4], [0.2, 1.0, 1.15], 34.0, false);
    let mut b = Builder::new("s1_diffuse_outdoor");
    b.boxx(
        [-12.0, -8.0, -0.2],
        [12.0, 12.0, 0.0],
        "__const:0.5,0.5,0.5",
    );
    b.boxx(
        [-12.0, 6.0, 0.0],
        [12.0, 6.25, 2.6],
        "__const:0.45,0.30,0.20",
    );
    b.boxx([-1.0, 0.7, 0.0], [1.0, 2.1, 1.5], "__const:0.55,0.12,0.08");
    (into_scene("s1_diffuse_outdoor", b), proj)
}

fn build_s2() -> (Scene, Project) {
    let proj = make_project([0.0, -2.5, 0.0], [0.0, 0.0, 0.0], 35.0, true);
    let mut b = Builder::new("s2_white_furnace");
    b.boxx([-4.0, -4.0, -4.0], [4.0, 4.0, 4.0], "tower_lamp");
    b.quad(
        [-3.0, 0.0, -3.0],
        [3.0, 0.0, -3.0],
        [3.0, 0.0, 3.0],
        [-3.0, 0.0, 3.0],
        "__const:1,1,1",
        None,
        Some(0.5),
    );
    (into_scene("s2_white_furnace", b), proj)
}

fn build_s3() -> (Scene, Project) {
    let loc = [0.0, -4.5, 2.0];
    let look = [0.0, 0.0, 1.1];
    let proj = make_project(loc, look, 40.0, false);
    let mut b = Builder::new("s3_chrome_sun");
    b.boxx([-8.0, -6.0, -0.2], [8.0, 6.0, 0.0], "__const:0.4,0.4,0.4");
    let center = [0.0, 0.0, 1.1];
    let v = norm(sub(loc, center));
    let n = norm(add(v, proj.sun_dir()));
    let t = norm(cross([0.0, 0.0, 1.0], n));
    let bt = cross(n, t);
    let s = 1.25;
    let corner = |a: f32, c: f32| -> V3 { add(center, add(mul(t, a * s), mul(bt, c * s))) };
    b.quad(
        corner(-1.0, -1.0),
        corner(1.0, -1.0),
        corner(1.0, 1.0),
        corner(-1.0, 1.0),
        "veh_chrome",
        None,
        Some(0.5),
    );
    (into_scene("s3_chrome_sun", b), proj)
}

fn build_s4() -> (Scene, Project) {
    let proj = make_project([0.0, -5.0, 0.8], [0.0, 0.0, 0.7], 35.0, true);
    let mut b = Builder::new("s4_glass_emissive");
    b.boxx([-4.0, 3.0, -1.5], [-1.2, 3.05, 2.5], "st_e_red");
    b.boxx([-0.8, 3.0, -1.5], [3.5, 3.05, 2.5], "st_e_warm");
    b.boxx([-0.3, 0.8, -0.7], [2.0, 1.0, 1.5], "st_glass");
    (into_scene("s4_glass_emissive", b), proj)
}

fn build_s5() -> (Scene, Project) {
    let proj = make_project([0.0, -4.5, 1.8], [0.0, 0.3, 0.8], 30.0, true);
    let mut b = Builder::new("s5_emitter_floor");
    b.boxx([-5.0, -5.0, -0.2], [5.0, 3.0, 0.0], "__const:0.5,0.5,0.5");
    b.boxx([-1.5, 2.0, 1.2], [1.5, 2.05, 2.4], "st_e_warm");
    (into_scene("s5_emitter_floor", b), proj)
}

#[inline]
fn lum(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn mean_patch(frame: &render::Frame, rect: PatchRect) -> [f32; 3] {
    let mut sum = [0.0f64; 3];
    let mut n = 0usize;
    for y in rect.y0..rect.y1.min(frame.h) {
        for x in rect.x0..rect.x1.min(frame.w) {
            let c = frame.rgb[y * frame.w + x];
            for k in 0..3 {
                sum[k] += c[k] as f64;
            }
            n += 1;
        }
    }
    if n == 0 {
        return [0.0; 3];
    }
    [
        (sum[0] / n as f64) as f32,
        (sum[1] / n as f64) as f32,
        (sum[2] / n as f64) as f32,
    ]
}

fn display_patch_means(frame: &render::Frame, rect: PatchRect) -> ([f32; 3], [f32; 3]) {
    let scale = 2.0f32.powf(VALIDATION_EXPOSURE);
    let mut std_sum = [0.0f64; 3];
    let mut agx_sum = [0.0f64; 3];
    let mut n = 0usize;
    for y in rect.y0..rect.y1.min(frame.h) {
        for x in rect.x0..rect.x1.min(frame.w) {
            let c = frame.rgb[y * frame.w + x];
            let lin = [c[0] * scale, c[1] * scale, c[2] * scale];
            let s = [
                agx::srgb_encode(lin[0]) * 255.0,
                agx::srgb_encode(lin[1]) * 255.0,
                agx::srgb_encode(lin[2]) * 255.0,
            ];
            let a = agx::agx_display(c, VALIDATION_EXPOSURE, AgxLook::None);
            let a = [a[0] * 255.0, a[1] * 255.0, a[2] * 255.0];
            for k in 0..3 {
                std_sum[k] += s[k] as f64;
                agx_sum[k] += a[k] as f64;
            }
            n += 1;
        }
    }
    if n == 0 {
        return ([0.0; 3], [0.0; 3]);
    }
    let norm = |v: [f64; 3]| -> [f32; 3] {
        [
            (v[0] / n as f64) as f32,
            (v[1] / n as f64) as f32,
            (v[2] / n as f64) as f32,
        ]
    };
    (norm(std_sum), norm(agx_sum))
}

/// Comparação de um patch entre o render Rust e a fixture do Cycles.
#[derive(Clone, Debug)]
pub struct PatchComparison {
    pub scene: &'static str,
    pub region: &'static str,
    pub got_linear: [f32; 3],
    pub ref_linear: [f32; 3],
    pub rel_lum_error: f32,
    pub max_channel_rel_error: f32,
    pub abs_lum_error: f32,
    pub got_standard8: [f32; 3],
    pub ref_standard8: [f32; 3],
    pub standard8_mae: f32,
    pub got_agx8: [f32; 3],
    pub ref_agx8: [f32; 3],
    pub agx8_mae: f32,
    pub linear_pass: bool,
    pub standard8_pass: bool,
    pub agx8_pass: bool,
}

/// Resultado da validação de uma cena.
#[derive(Clone, Debug)]
pub struct SceneValidation {
    pub scene: &'static str,
    pub spp: u32,
    pub patches: Vec<PatchComparison>,
    pub max_rel_lum_error: f32,
    pub mean_rel_lum_error: f32,
    pub max_agx8_mae: f32,
    pub max_standard8_mae: f32,
    pub linear_pass: bool,
    pub standard8_pass: bool,
    pub agx8_pass: bool,
}

/// Resultado de uma sonda de céu.
#[derive(Clone, Debug)]
pub struct SkyProbeComparison {
    pub name: &'static str,
    pub dir: [f32; 3],
    pub got: [f32; 3],
    pub reference: [f32; 3],
    pub rel_lum_error: f32,
    pub max_channel_rel_error: f32,
    pub pass: bool,
}

/// Validação da silhueta (cobertura/máscara) contra o alpha do Cycles.
#[derive(Clone, Debug)]
pub struct SilhouetteValidation {
    pub reference_coverage: f32,
    pub estimated_coverage: f32,
    pub coverage_abs_error: f32,
    pub mask_iou: f32,
    pub pass: bool,
}

/// Validação do `render_passes` (beauty/depth/mist/sunmap + silhueta).
#[derive(Clone, Debug)]
pub struct PassesValidation {
    pub beauty_matches_render: bool,
    pub sunmap_sun_floor: f32,
    pub sunmap_shadow_floor: f32,
    pub sunmap_sky: f32,
    pub sunmap_pass: bool,
    pub silhouette: SilhouetteValidation,
    pub pass: bool,
}

/// Validação de `render_adaptive` + denoise nativo sobre a cena S1.
#[derive(Clone, Debug)]
pub struct AdaptiveValidation {
    pub stats: AdaptiveStats,
    pub denoised: bool,
    /// Maior erro relativo de luminância dos patches de S1 contra a fixture do Cycles.
    pub max_rel_lum_error: f32,
    /// Maior erro relativo de luminância dos patches adaptativos contra o render fixo Rust
    /// (mesma cena, `VALIDATION_SPP` spp) — isola o ruído/denoise da diferença de fixture.
    pub max_vs_fixed_rel_lum_error: f32,
    pub denoise_changed_frame: bool,
    pub pass: bool,
}

/// Resumo textual das discrepâncias conhecidas/auditadas (ver doc do módulo para números).
pub const KNOWN_DISCREPANCIES: &[&str] = &[
    "céu analítico calibrado no Multiple-Scattering (sondas 1,2–2,8%); residual S1 sky 4,5%, S3 sky 1,9%, grade offline RMS ~4% (máx. local ~24% no horizonte); twilight/night não recalibrados; céu preto abaixo do horizonte",
    "veh_chrome com poeira procedural: col médio ~0,687 vs nominal 0,6462 e rough ~0,1525 vs 0,1422; chrome_center +8,5%, chrome_body +17,7% (com material nominal forçado: 1,6% e 6,6%)",
    "BSDF especular dielétrico usa mapeamento empírico F0=0.08·spec, Smith GGX exato e budget 0.35·f0_avg; forno branco fecha ~0,9998/1,006/1,027 em 0°/45°/70° (não é o Principled completo/multiescatter)",
    "vidro st_glass: tint trans_col aplicado uma vez na entrada da placa (erro 0,67%); vidros multicamada/reentrantes podem divergir do Principled",
    "transporte difuso do céu por amostragem BSDF (visibilidade real, ruído MC em 1 spp); SH determinístico antigo removido do caminho principal",
    "materiais procedurais (texturas, bump, translucidez, sujeira, imagens) não são reproduzidos no Cycles; só o substituto uniforme equivalente",
    "Standard 8-bit satura em 255 para céu/emissores >1; AgX (look None) preserva a informação",
    "AgX Punchy/outros looks, denoise neural/OIDN, volumes, motion blur, caustics on e GPU estão fora do escopo desta validação",
];

/// Relatório completo de [`run_cycles_validation`] (determinístico, sem Blender/rede).
#[derive(Clone, Debug)]
pub struct CyclesValidationReport {
    pub blender_version: &'static str,
    pub capture_samples: u32,
    pub width: usize,
    pub height: usize,
    pub spp: u32,
    pub scenes: Vec<SceneValidation>,
    pub sky: Vec<SkyProbeComparison>,
    pub passes: PassesValidation,
    pub adaptive: AdaptiveValidation,
    pub deterministic: bool,
    /// Notas de auditoria (mesmo conteúdo de [`KNOWN_DISCREPANCIES`]).
    pub notes: &'static [&'static str],
    pub passed: bool,
}

fn compare_patch(
    scene_id: &'static str,
    patch: &PatchFixture,
    frame: &render::Frame,
) -> PatchComparison {
    let got_linear = mean_patch(frame, patch.rect);
    let (got_standard8, got_agx8) = display_patch_means(frame, patch.rect);
    let ref_lum = lum(patch.linear).max(1e-6);
    let got_lum = lum(got_linear);
    let rel_lum_error = (got_lum - ref_lum).abs() / ref_lum;
    let mut max_channel_rel_error = 0.0f32;
    for k in 0..3 {
        let r = (got_linear[k] - patch.linear[k]).abs() / patch.linear[k].abs().max(1e-4);
        if r > max_channel_rel_error {
            max_channel_rel_error = r;
        }
    }
    let mae8 = |a: [f32; 3], b: [f32; 3]| -> f32 {
        ((a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs()) / 3.0
    };
    let standard8_mae = mae8(got_standard8, patch.standard8);
    let agx8_mae = mae8(got_agx8, patch.agx8);
    let linear_pass = rel_lum_error <= patch.linear_tol;
    let standard8_pass = standard8_mae <= patch.standard8_tol;
    let agx8_pass = agx8_mae <= patch.agx8_tol;
    PatchComparison {
        scene: scene_id,
        region: patch.name,
        got_linear,
        ref_linear: patch.linear,
        rel_lum_error,
        max_channel_rel_error,
        abs_lum_error: (got_lum - ref_lum).abs(),
        got_standard8,
        ref_standard8: patch.standard8,
        standard8_mae,
        got_agx8,
        ref_agx8: patch.agx8,
        agx8_mae,
        linear_pass,
        standard8_pass,
        agx8_pass,
    }
}

fn validate_scene_fixture(id: ValidationScene, spp: u32, frame: &render::Frame) -> SceneValidation {
    let fix = id.fixture();
    let mut patches = Vec::with_capacity(fix.patches.len());
    let mut max_rel = 0.0f32;
    let mut sum_rel = 0.0f32;
    let mut max_agx = 0.0f32;
    let mut max_std = 0.0f32;
    let mut linear_pass = true;
    let mut standard8_pass = true;
    let mut agx8_pass = true;
    for p in fix.patches {
        let c = compare_patch(fix.id, p, frame);
        max_rel = max_rel.max(c.rel_lum_error);
        sum_rel += c.rel_lum_error;
        max_agx = max_agx.max(c.agx8_mae);
        max_std = max_std.max(c.standard8_mae);
        linear_pass &= c.linear_pass;
        standard8_pass &= c.standard8_pass;
        agx8_pass &= c.agx8_pass;
        patches.push(c);
    }
    let mean_rel = if patches.is_empty() {
        0.0
    } else {
        sum_rel / patches.len() as f32
    };
    SceneValidation {
        scene: fix.id,
        spp,
        patches,
        max_rel_lum_error: max_rel,
        mean_rel_lum_error: mean_rel,
        max_agx8_mae: max_agx,
        max_standard8_mae: max_std,
        linear_pass,
        standard8_pass,
        agx8_pass,
    }
}

fn validate_sky(shot: &crate::project::Shot) -> Vec<SkyProbeComparison> {
    let mut out = Vec::with_capacity(SKY_PROBES.len());
    for probe in SKY_PROBES {
        let d = norm(probe.dir);
        let got = render::sky(d, shot);
        let ref_lum = lum(probe.linear).max(1e-6);
        let got_lum = lum(got);
        let rel_lum_error = (got_lum - ref_lum).abs() / ref_lum;
        let mut max_channel_rel_error = 0.0f32;
        for k in 0..3 {
            let r = (got[k] - probe.linear[k]).abs() / probe.linear[k].abs().max(1e-4);
            if r > max_channel_rel_error {
                max_channel_rel_error = r;
            }
        }
        out.push(SkyProbeComparison {
            name: probe.name,
            dir: d,
            got,
            reference: probe.linear,
            rel_lum_error,
            max_channel_rel_error,
            pass: rel_lum_error <= probe.tol,
        });
    }
    out
}

fn mask_iou(passes: &render::RenderPasses, rows: &[&str], sky_depth: f32) -> (f32, f32) {
    let w = passes.beauty.w;
    let h = passes.beauty.h;
    let mut inter = 0usize;
    let mut uni = 0usize;
    let mut ref_count = 0usize;
    let mut est_count = 0usize;
    let mut alpha_sum = 0.0f32;
    for y in 0..h {
        let row = rows.get(y).copied().unwrap_or("");
        let bytes = row.as_bytes();
        for x in 0..w {
            let d = passes.depth.get(y * w + x).copied().unwrap_or(sky_depth);
            let a = (1.0 - d / sky_depth).clamp(0.0, 1.0);
            alpha_sum += a;
            let est = d < 0.5 * sky_depth;
            let rf = bytes.get(x).copied().unwrap_or(b'.') == b'#';
            if rf {
                ref_count += 1;
            }
            if est {
                est_count += 1;
            }
            if est && rf {
                inter += 1;
            }
            if est || rf {
                uni += 1;
            }
        }
    }
    let iou = if uni == 0 {
        1.0
    } else {
        inter as f32 / uni as f32
    };
    let n = (w * h).max(1) as f32;
    let cov = alpha_sum / n;
    let _ = (ref_count, est_count);
    (iou, cov)
}

fn run_passes_and_adaptive(
    s1: &Scene,
    proj: &Project,
    maps: &Maps,
    fixed_frame: &render::Frame,
    spp: u32,
) -> (PassesValidation, AdaptiveValidation) {
    let passes = render::render_passes(
        s1,
        &proj.shot,
        proj,
        maps,
        1.0,
        VALIDATION_WIDTH,
        spp,
        &|_| {},
    );
    let beauty_matches_render =
        passes.beauty.rgb == fixed_frame.rgb && passes.beauty.depth == fixed_frame.depth;
    let sky_depth = proj.shot.clip[1].max(1e5);
    let region_mean = |rect: PatchRect| -> f32 {
        let mut s = 0.0f64;
        let mut n = 0usize;
        for y in rect.y0..rect.y1.min(passes.sunmap.len() / passes.beauty.w.max(1)) {
            for x in rect.x0..rect.x1.min(passes.beauty.w) {
                if let Some(&v) = passes.sunmap.get(y * passes.beauty.w + x) {
                    s += v as f64;
                    n += 1;
                }
            }
        }
        if n == 0 {
            0.0
        } else {
            (s / n as f64) as f32
        }
    };
    let sun_floor = region_mean(PatchRect::new(4, 26, 14, 31));
    let shadow_floor = region_mean(PatchRect::new(27, 26, 37, 31));
    let sky = region_mean(PatchRect::new(34, 1, 44, 5));
    let sunmap_pass = sun_floor > 1.42 && sun_floor < 1.52 && shadow_floor < 1e-4 && sky < 1e-6;

    let fix = ValidationScene::DiffuseOutdoor.fixture();
    let mut sil = SilhouetteValidation {
        reference_coverage: fix.coverage.unwrap_or(0.0),
        estimated_coverage: 0.0,
        coverage_abs_error: 1.0,
        mask_iou: 0.0,
        pass: false,
    };
    if let Some(rows) = fix.mask_rows {
        let (iou, cov) = mask_iou(&passes, rows, sky_depth);
        let cov_err = (cov - sil.reference_coverage).abs();
        sil = SilhouetteValidation {
            reference_coverage: fix.coverage.unwrap_or(0.0),
            estimated_coverage: cov,
            coverage_abs_error: cov_err,
            mask_iou: iou,
            pass: cov_err <= 0.005 && iou >= 0.985,
        };
    }
    let passes_val = PassesValidation {
        beauty_matches_render,
        sunmap_sun_floor: sun_floor,
        sunmap_shadow_floor: shadow_floor,
        sunmap_sky: sky,
        sunmap_pass,
        silhouette: sil.clone(),
        pass: beauty_matches_render && sunmap_pass && sil.pass,
    };

    let opts = AdaptiveOpts::new(0.02, 1, 16).with_check_every(4);
    let den_opts = DenoiseOpts::new(2, 0.8);
    let out = render::render_adaptive(
        s1,
        &proj.shot,
        proj,
        maps,
        1.0,
        VALIDATION_WIDTH,
        opts,
        den_opts,
        &|_| {},
    );
    let mut max_err = 0.0f32;
    let mut max_vs_fixed = 0.0f32;
    for p in fix.patches {
        let got = mean_patch(&out.frame, p.rect);
        let fixed = mean_patch(fixed_frame, p.rect);
        let ref_lum = lum(p.linear).max(1e-6);
        let e = (lum(got) - ref_lum).abs() / ref_lum;
        max_err = max_err.max(e);
        let fixed_lum = lum(fixed).max(1e-6);
        let ef = (lum(got) - fixed_lum).abs() / fixed_lum;
        max_vs_fixed = max_vs_fixed.max(ef);
    }
    let denoise_changed_frame = out.frame.rgb != fixed_frame.rgb;
    let adaptive_pass = out.stats.total_samples > 0
        && out.stats.budget_fraction <= 0.92
        && out.stats.avg_spp <= opts.max_spp as f32
        && out.denoised
        && denoise_changed_frame
        && max_err <= 0.07
        && max_vs_fixed <= 0.08;
    let adaptive_val = AdaptiveValidation {
        stats: out.stats,
        denoised: out.denoised,
        max_rel_lum_error: max_err,
        max_vs_fixed_rel_lum_error: max_vs_fixed,
        denoise_changed_frame,
        pass: adaptive_pass,
    };
    (passes_val, adaptive_val)
}

fn deterministic_check() -> bool {
    let (scene, proj) = ValidationScene::EmitterFloor.build();
    let maps = Maps::default();
    let a = render::render(&scene, &proj.shot, &proj, &maps, 1.0, 32, 4, &|_| {});
    let b = render::render(&scene, &proj.shot, &proj, &maps, 1.0, 32, 4, &|_| {});
    a.rgb == b.rgb && a.depth == b.depth
}

/// Roda a validação C8 completa (sem Blender/Python/rede): renderiza as cinco cenas em Rust,
/// compara patches lineares/Standard/AgX com as fixtures offline, valida o céu analítico,
/// `render_passes` (silhueta + sunmap), `render_adaptive` + denoise e determinismo.
pub fn run_cycles_validation() -> CyclesValidationReport {
    let maps = Maps::default();
    let mut scenes = Vec::with_capacity(ValidationScene::ALL.len());
    let mut s1_frame: Option<render::Frame> = None;
    for id in ValidationScene::ALL {
        let (scene, proj) = id.build();
        let frame = render::render(
            &scene,
            &proj.shot,
            &proj,
            &maps,
            1.0,
            VALIDATION_WIDTH,
            VALIDATION_SPP,
            &|_| {},
        );
        let val = validate_scene_fixture(id, VALIDATION_SPP, &frame);
        if id == ValidationScene::DiffuseOutdoor {
            s1_frame = Some(frame);
        }
        scenes.push(val);
    }
    let default_proj = Project::default();
    let sky = validate_sky(&default_proj.shot);
    let (s1_scene, s1_proj) = ValidationScene::DiffuseOutdoor.build();
    let (passes, adaptive) = if let Some(frame) = s1_frame.as_ref() {
        run_passes_and_adaptive(&s1_scene, &s1_proj, &maps, frame, VALIDATION_SPP)
    } else {
        let empty = render::render(
            &s1_scene,
            &s1_proj.shot,
            &s1_proj,
            &maps,
            1.0,
            VALIDATION_WIDTH,
            1,
            &|_| {},
        );
        run_passes_and_adaptive(&s1_scene, &s1_proj, &maps, &empty, 1)
    };
    let deterministic = deterministic_check();
    let scenes_pass = scenes
        .iter()
        .all(|s| s.linear_pass && s.standard8_pass && s.agx8_pass);
    let sky_pass = sky.iter().all(|p| p.pass);
    let passed = scenes_pass && sky_pass && passes.pass && adaptive.pass && deterministic;
    CyclesValidationReport {
        blender_version: BLENDER_VERSION,
        capture_samples: CAPTURE_SAMPLES,
        width: VALIDATION_WIDTH,
        height: VALIDATION_HEIGHT,
        spp: VALIDATION_SPP,
        scenes,
        sky,
        passes,
        adaptive,
        deterministic,
        notes: KNOWN_DISCREPANCIES,
        passed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::len;
    use std::sync::OnceLock;

    fn report() -> &'static CyclesValidationReport {
        static REPORT: OnceLock<CyclesValidationReport> = OnceLock::new();
        REPORT.get_or_init(run_cycles_validation)
    }

    fn patch<'a>(
        rep: &'a CyclesValidationReport,
        scene: &str,
        region: &str,
    ) -> &'a PatchComparison {
        for s in &rep.scenes {
            if s.scene == scene {
                for p in &s.patches {
                    if p.region == region {
                        return p;
                    }
                }
            }
        }
        panic!("patch {scene}/{region} ausente no relatório");
    }

    #[test]
    fn fixtures_are_sane() {
        assert_eq!(SCENE_FIXTURES.len(), ValidationScene::ALL.len());
        for id in ValidationScene::ALL {
            let fix = id.fixture();
            assert_eq!(fix.id, id.id());
            assert!(!fix.patches.is_empty());
            for p in fix.patches {
                assert!(p.rect.x1 <= VALIDATION_WIDTH && p.rect.y1 <= VALIDATION_HEIGHT);
                assert!(p.rect.area() >= 8, "{}: patch pequeno", p.name);
                let lum = lum(p.linear);
                assert!(lum.is_finite() && lum > 0.0, "{}: linear {lum}", p.name);
                assert!(p.linear.iter().all(|v| v.is_finite() && *v >= 0.0));
                for v in p.standard8.iter().chain(p.agx8.iter()) {
                    assert!(v.is_finite() && *v >= 0.0 && *v <= 255.0);
                }
                assert!(p.linear_tol > 0.0 && p.linear_tol < 1.0);
                assert!(p.standard8_tol > 0.0 && p.agx8_tol > 0.0);
            }
            if let Some(rows) = fix.mask_rows {
                assert_eq!(rows.len(), VALIDATION_HEIGHT);
                for row in rows {
                    assert_eq!(row.len(), VALIDATION_WIDTH);
                    assert!(row.bytes().all(|b| b == b'#' || b == b'.'));
                }
                let cov = fix.coverage.unwrap_or(0.0);
                assert!(cov > 0.5 && cov < 1.0);
            }
        }
        assert_eq!(SKY_PROBES.len(), 6);
        for p in SKY_PROBES {
            let d = norm(p.dir);
            assert!((len(d) - 1.0).abs() < 1e-3, "sonda {} não unitária", p.name);
            assert!(lum(p.linear) > 0.0 && p.linear.iter().all(|v| *v > 0.0));
            assert!(p.tol > 0.0 && p.tol < 1.0);
        }
        let s2 = ValidationScene::WhiteFurnace.fixture().patches[0];
        for k in 0..3 {
            let expect = 5.0 * [1.0, 0.84, 0.62][k];
            assert!((s2.linear[k] - expect).abs() / expect < 0.01);
        }
        let s4 = ValidationScene::GlassEmissive.fixture().patches;
        for k in 0..3 {
            let expect = [1.0, 0.05, 0.02][k] * 14.0;
            assert!((s4[0].linear[k] - expect).abs() / expect.max(1e-3) < 0.01);
        }
        let warm = lum(s4[1].linear);
        let through = lum(s4[2].linear);
        assert!(
            through > 0.0 && through < warm,
            "vidro atenua: {through} vs {warm}"
        );
        let s1 = ValidationScene::DiffuseOutdoor.fixture().patches;
        assert!(
            lum(s1[4].linear) < lum(s1[3].linear),
            "sombra < sol no chão"
        );
        assert!(s1[2].linear[0] > s1[2].linear[1] * 2.0, "cubo vermelho");
        let s5 = ValidationScene::EmitterFloor.fixture().patches;
        assert!(
            lum(s5[1].linear) > lum(s5[2].linear) * 2.0,
            "chão quente > distante"
        );
    }

    #[test]
    fn emitter_nee_does_not_self_occlude_parallel_face() {
        // Controlled regression for the emitter-shadow self-occlusion bug: a 2x2 m `tower_lamp`
        // emitter parallel to and 2 m behind a 4x4 m white diffuse panel (camera in between).
        // The emitter face is parallel to the panel's geometric normal (ng = -Y), so the old
        // shadow ray from p + ng*5e-3 with tmax measured from p hit the emitter plane just
        // before the sampled point and discarded all NEE (rendered ratio ~0.189 of the analytic
        // diffuse integral, i.e. BSDF-sampling contribution only).
        let mut b = Builder::new("nee_control");
        b.quad_unit(
            [-2.0, 0.0, -2.0],
            [2.0, 0.0, -2.0],
            [2.0, 0.0, 2.0],
            [-2.0, 0.0, 2.0],
            "__const:1,1,1",
            Some(0.5),
        );
        b.quad_unit(
            [-1.0, -2.0, -1.0],
            [1.0, -2.0, -1.0],
            [1.0, -2.0, 1.0],
            [-1.0, -2.0, 1.0],
            "tower_lamp",
            Some(0.5),
        );
        let scene = into_scene("nee_control", b);
        let proj = make_project([0.0, -1.0, 0.0], [0.0, 0.0, 0.0], 35.0, true);
        let maps = Maps::default();
        let fr = render::render(
            &scene,
            &proj.shot,
            &proj,
            &maps,
            1.0,
            VALIDATION_WIDTH,
            VALIDATION_SPP,
            &|_| {},
        );
        let got = mean_patch(&fr, PatchRect::new(14, 8, 34, 24));
        // Analytic diffuse integral for a Lambertian white panel illuminated by a uniform
        // L = [5, 4.2, 3.1] (tower_lamp) 2x2 square at distance 2 m, normal to the panel:
        //   L * (1/pi) * integral_{-1..1} integral_{-1..1} 4 / (4 + x^2 + z^2)^2 dx dz
        let n = 128usize;
        let step = 2.0 / n as f64;
        let mut omega_proj = 0.0f64;
        for i in 0..n {
            let x = -1.0 + (i as f64 + 0.5) * step;
            for j in 0..n {
                let z = -1.0 + (j as f64 + 0.5) * step;
                let r2 = 4.0 + x * x + z * z;
                omega_proj += 4.0 / (r2 * r2) * step * step;
            }
        }
        let omega_proj = omega_proj as f32;
        let emit = [5.0f32, 4.2, 3.1];
        let analytic = [
            emit[0] * omega_proj / std::f32::consts::PI,
            emit[1] * omega_proj / std::f32::consts::PI,
            emit[2] * omega_proj / std::f32::consts::PI,
        ];
        let lum_got = lum(got);
        let lum_an = lum(analytic);
        assert!(
            (lum_got / lum_an - 1.0).abs() < 0.05,
            "NEE de emissor paralelo: got {got:?} (lum {lum_got}) vs integral analítica {analytic:?} (lum {lum_an})"
        );
        for c in 0..3 {
            let rel = (got[c] - analytic[c]).abs() / analytic[c].max(1e-6);
            assert!(
                rel < 0.05,
                "canal {c}: got {} vs analítico {} (rel {rel:.3})",
                got[c],
                analytic[c]
            );
        }
        assert!(
            lum_got > 0.85 * lum_an,
            "NEE não pode ser anulado por auto-oclusão: {lum_got} vs {lum_an}"
        );
    }

    #[test]
    fn validation_report_passes() {
        let rep = report();
        assert_eq!(rep.scenes.len(), 5);
        assert_eq!(rep.sky.len(), 6);
        for s in &rep.scenes {
            assert!(s.linear_pass, "{} linear", s.scene);
            assert!(s.standard8_pass, "{} standard8", s.scene);
            assert!(s.agx8_pass, "{} agx8", s.scene);
            assert!(s.max_rel_lum_error.is_finite());
            assert!(s.max_agx8_mae.is_finite());
            for p in &s.patches {
                assert!(p.got_linear.iter().all(|v| v.is_finite() && *v >= 0.0));
            }
        }
        for p in &rep.sky {
            assert!(p.pass, "céu {}: rel {:.3}", p.name, p.rel_lum_error);
            assert!(p.got.iter().all(|v| v.is_finite()));
        }
        assert!(rep.passes.pass);
        assert!(rep.passes.beauty_matches_render);
        assert!(rep.passes.sunmap_pass);
        assert!(rep.passes.silhouette.pass);
        assert!(rep.passes.silhouette.coverage_abs_error <= 0.005);
        assert!(rep.passes.silhouette.mask_iou >= 0.985);
        assert!(rep.adaptive.pass);
        assert!(rep.adaptive.denoised);
        assert!(rep.adaptive.denoise_changed_frame);
        assert!(rep.deterministic);
        assert!(rep.passed);
        assert_eq!(rep.blender_version, BLENDER_VERSION);
        assert_eq!(rep.width, VALIDATION_WIDTH);
        assert_eq!(rep.height, VALIDATION_HEIGHT);
        assert_eq!(rep.spp, VALIDATION_SPP);
    }

    #[test]
    fn report_is_bit_deterministic_across_runs() {
        let a = run_cycles_validation();
        let b = run_cycles_validation();
        assert_eq!(a.passed, b.passed);
        assert_eq!(a.scenes.len(), b.scenes.len());
        for (sa, sb) in a.scenes.iter().zip(b.scenes.iter()) {
            assert_eq!(sa.scene, sb.scene);
            assert_eq!(sa.patches.len(), sb.patches.len());
            for (pa, pb) in sa.patches.iter().zip(sb.patches.iter()) {
                assert_eq!(pa.region, pb.region);
                assert_eq!(
                    pa.got_linear.map(f32::to_bits),
                    pb.got_linear.map(f32::to_bits)
                );
                assert_eq!(pa.got_agx8.map(f32::to_bits), pb.got_agx8.map(f32::to_bits));
                assert_eq!(
                    pa.got_standard8.map(f32::to_bits),
                    pb.got_standard8.map(f32::to_bits)
                );
            }
        }
        for (pa, pb) in a.sky.iter().zip(b.sky.iter()) {
            assert_eq!(pa.got.map(f32::to_bits), pb.got.map(f32::to_bits));
        }
        assert_eq!(
            a.passes.sunmap_sun_floor.to_bits(),
            b.passes.sunmap_sun_floor.to_bits()
        );
        assert_eq!(
            a.passes.silhouette.mask_iou.to_bits(),
            b.passes.silhouette.mask_iou.to_bits()
        );
        assert_eq!(a.adaptive.stats, b.adaptive.stats);
        assert_eq!(
            a.adaptive.max_rel_lum_error.to_bits(),
            b.adaptive.max_rel_lum_error.to_bits()
        );
        assert_eq!(
            a.adaptive.max_vs_fixed_rel_lum_error.to_bits(),
            b.adaptive.max_vs_fixed_rel_lum_error.to_bits()
        );
    }

    #[test]
    fn report_numbers_reflect_documented_discrepancies() {
        let rep = report();
        for p in &rep.sky {
            let tol = SKY_PROBES
                .iter()
                .find(|q| q.name == p.name)
                .map(|q| q.tol)
                .unwrap_or(0.0);
            assert!(
                p.rel_lum_error <= tol,
                "céu {} fora da tolerância apertada: {:.3} > {:.3}",
                p.name,
                p.rel_lum_error,
                tol
            );
        }
        let furnace = patch(rep, "s2_white_furnace", "furnace_panel");
        assert!(furnace.rel_lum_error <= 0.01);
        let red = patch(rep, "s4_glass_emissive", "emit_red_direct");
        let warm = patch(rep, "s4_glass_emissive", "emit_warm_direct");
        assert!(red.rel_lum_error < 0.005);
        assert!(warm.rel_lum_error < 0.01);
        let chrome = patch(rep, "s3_chrome_sun", "chrome_center");
        assert!(chrome.rel_lum_error <= 0.095);
        let chrome_body = patch(rep, "s3_chrome_sun", "chrome_body");
        assert!(chrome_body.rel_lum_error > 0.15 && chrome_body.rel_lum_error <= 0.20);
        let glass = patch(rep, "s4_glass_emissive", "glass_transmitted");
        assert!(glass.rel_lum_error <= 0.015);
        let floor_hot = patch(rep, "s5_emitter_floor", "floor_hot");
        assert!(floor_hot.rel_lum_error <= 0.035);
        let floor_far = patch(rep, "s5_emitter_floor", "floor_far");
        assert!(floor_far.rel_lum_error <= 0.02);
        let wall = patch(rep, "s1_diffuse_outdoor", "wall");
        assert!(wall.rel_lum_error <= 0.03);
        let floor_shadow = patch(rep, "s1_diffuse_outdoor", "floor_shadow");
        assert!(floor_shadow.rel_lum_error <= 0.03);
    }
}
