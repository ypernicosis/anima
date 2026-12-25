//! Color management AgX (Cycles C5): view transform e look do OCIO/Blender.
//! OWNER: artista IMAGEM.
//!
//! # O que é
//!
//! Implementação em Rust puro do view transform **AgX** equivalente ao OCIO do
//! Blender 5.3.1 instalado (`config.ocio`, display `sRGB`, view `AgX` =
//! `AgX Base Rec.1886`, exposição linear em stops). O pipeline reproduz a
//! geração do LUT `AgX_Base_sRGB.cube` (EaryChow/AgX_LUT_Gen) **e** a
//! interpolação tetraédrica 57³ que o OCIO faz sobre ele — os valores dos nós
//! são calculados pela fórmula fechada a cada consulta, sem embutir tabela.
//!
//! ## Convenção de exposição (confirmada offline no Blender 5.3.1)
//!
//! `scene.view_settings.exposure` é aplicado em **stops** sobre a cena linear
//! antes do view transform: `rgb_exposto = rgb * 2^exposure`. Medido com
//! `view_transform='Standard'` e `exposure=0.35`: `0.18 -> 0.51627` em sRGB,
//! i.e. `srgb_encode(0.18 * 2^0.35)`; com AgX, `0.18` em `exposure=0.35` dá
//! `0.51407` (tabela de referência nos testes).
//!
//! ## Pipeline (fórmulas e parâmetros)
//!
//! 1. **Exposição**: `rgb' = rgb * 2^(exposure)` (cena linear Rec.709).
//! 2. **Rec.709 linear -> FilmLight E-Gamut linear** (matriz do `config.ocio`,
//!    `Linear Rec.709 -> Linear FilmLight E-Gamut`):
//!    `REC709_TO_EGAMUT`.
//! 3. **Alocação log2** do LUT: `t = (log2(max(eg, 2^-12.47393)) - (-12.47393))
//!    / (12.5260688117 - (-12.47393))`, limitado a `[0, 1]` (25 stops).
//! 4. **LUT AgX 57³** (`AgX_Base_sRGB.cube`, interpolação tetraédrica): cada
//!    nó `t = (i/56, j/56, k/56)` é gerado por `formation_node`:
//!    - decodifica o log: `x = 0.18 * 2^(25*t - 10)` (E-Gamut linear);
//!    - E-Gamut -> Rec.2020 (`EG_TO_2020`, matrizes do gerador);
//!    - **lower guard rail** em Rec.2020 (`compensate_low_side`, pesos
//!      `W_RAIL_2020 = [0.2658180370250449, 0.59846986045365,
//!      0.1357121025213052]` — os pesos "darktable" usados no LUT do Blender);
//!    - **inset** (matriz do espaço `AgX Log` do `config.ocio`, rotação/inset
//!      Rec.2020: `INSET`);
//!    - HSV pré-formação; **log2 relativo** ao cinza 0.18 em `[-10, +6.5]`
//!      stops: `l = (log2(max(x,0)/0.18) + 10) / 16.5`;
//!    - **sigmoid de Jed Smith/Troy Sobotka** por canal: pivô de entrada
//!      `x_p = 10/16.5 = 0.6060606060606061`, pivô de saída
//!      `y_p = 0.18^(1/2.4) = 0.48943708957387833`, inclinação `2.4`, potências
//!      de toe e shoulder `1.5`, limites `[0,1]` (sem trecho linear: toe e
//!      shoulder encontram direto no pivô). Constantes derivadas:
//!      `scale_toe = -0.56567560665437455`, `scale_shoulder =
//!      0.71519828627904436`; para `x < x_p`,
//!      `a = slope*(x-x_p)/scale_toe`, `y = y_p + scale_toe*a/(1+a^1.5)^(2/3)`;
//!      para `x >= x_p`, idem com `scale_shoulder` (e `x<=0 -> 0`);
//!    - lineariza com `^2.4`; **HSV hue mix** de 40% (`h = lerp_curto(h_pre,
//!      h_pos, 0.4)` — 40% do deslocamento de matiz do per-channel é mantido,
//!      60% volta ao matiz pré-formação);
//!    - **outset** (`OUTSET`, primárias Rec.2020 empurradas de volta, sem
//!      rotação); Rec.2020 -> Rec.709 (`TO_709`);
//!    - **guard rail de saída sRGB** (mesma função de `compensate_low_side`,
//!      porém com pesos Rec.2020 dobrados para Rec.709:
//!      `W_RAIL_709 = [0.21035114088610921, 0.64979777023117691,
//!      0.1398510888827143]`, e o `lerp` de luminância pelo fator `Y^0.08`
//!      do gerador sRGB: `Y_eff = (1-w)*Y_comp + w*Y`, `w = clamp(Y^0.08,0,1)`,
//!      idem para `Y_new`); offset do canal negativo até zero e escala de
//!      luminância;
//!    - codifica `^(1/2.4)` e limita a `[0,1]` (valor do LUT, Rec.1886).
//! 5. **Saída display sRGB**: o OCIO decodifica Rec.1886 (`^2.4`, Rec.709
//!    linear) e aplica o OETF sRGB piecewise (`srgb_encode`), limitado a
//!    `[0,1]`.
//!
//! A interpolação tetraédrica usa os 4 vértices da célula 57³ escolhidos pela
//! ordenação das frações `(fr,fg,fb)`, exatamente como o OCIO. Isso faz
//! `agx_display` coincidir com o OCIO do Blender 5.3.1 a ~0.01 nível de 8 bits
//! (medido na tabela de referência: erro máximo 0.0044/255; a diferença
//! residual vem do arredondamento decimal do `.cube` e das matrizes do
//! display). [`agx_display_fast`] avalia a fórmula contínua sem interpolar o
//! LUT (mais rápido, erro máximo ~3.7/255 em cores muito fora de gamut;
//! ~1–2/255 típico).
//!
//! ## Look
//!
//! O Blender 5.3.1 (factory startup) usa `view_transform='AgX'` com
//! `look='None'` por padrão, e o `shot.py` do kit não seta `look`; portanto
//! [`AgxLook::default()`] é [`AgxLook::None`]. [`AgxLook::BaseContrast`]
//! (`AgX - Base Contrast` no OCIO) é a transformação identidade (contraste 1,
//! saturação 1) e produz o mesmo resultado que `None`.
//!
//! Também são expostos os looks de contraste do `config.ocio`
//! (`AgX - Medium High Contrast`, `High Contrast`, `Very High Contrast`,
//! `Medium Low Contrast`, `Low Contrast`, `Very Low Contrast`) e o
//! `AgX - Punchy`. Eles são aplicados no espaço `AgX Log` (Rec.2020 com
//! guard rail, matriz de inset, alocação log2 de 25 stops em [0,1]):
//! - **contraste**: porta do `GradingPrimaryTransform style=log` do OCIO
//!   (forward): `out = (in - 0.4) * contrast + 0.4` (pivô `pivot=-0.2` vira
//!   `0.5 + 0.5*pivot = 0.4` no domínio log [0,1]), depois saturação em torno
//!   da luma `0.2126R+0.7152G+0.0722B` quando `saturation != 1`;
//! - **Punchy**: porta do `GradingToneTransform` de sombras (rgb 0.2 por
//!   canal, master 0.35, `start=0.4`, `pivot/width=0.1`: curva cúbica
//!   `FauxCubicFwd`/`ComputeHSFwd` do OCIO) seguido do `CDLTransform` com
//!   `power=1.0912`.
//!
//! O OCIO insere ainda o LUT 37³ `luminance_compensation_bt2020.cube` na
//! conversão cena -> `AgX Log` (e sua inversa); para cores dentro de Rec.2020
//! ele é identidade e a implementação coincide com o OCIO. Para cores muito
//! saturadas/fora de gamut, a interpolação desse LUT 37³ não é replicada:
//! em cinzas e cores típicas o erro fica abaixo de ~0.5 nível de 8 bits, mas
//! em primárias puras pode chegar a ~12 níveis no Punchy (azul puro) e ~2
//! níveis nos looks de contraste. O look `AgX - Greyscale` não é exposto.
//!
//! ## Tratamento de entradas inválidas
//!
//! `agx_display`/`agx_display_slice` nunca entram em pânico com `NaN`/`Inf`:
//! canais de cor `NaN` viram `0`, `+Inf`/`-Inf` são limitados a `±1e6`
//! (efetivamente branco/preto após o AgX), `exposure` não finita vira `0` e é
//! limitada a `[-64, 64]` stops. A saída é sempre finita em `[0, 1]`.
//!
//! Referências offline: Blender 5.3.1 build 6dba84d904e6, config em
//! `/Applications/Blender.app/Contents/Resources/5.3/datafiles/colormanagement/config.ocio`
//! (`AgX_Base_sRGB.cube`, `TITLE "AgX_Formation sRGB"`).

use rayon::prelude::*;

/// Exposição padrão do shot do kit (`view_settings.exposure = 0.35`, em stops).
pub const DEFAULT_EXPOSURE: f32 = 0.35;

/// Look do view transform AgX.
///
/// O shot do kit (`shot.py`) não seta `look`; o default do Blender 5.3.1 para
/// `view_transform='AgX'` é `None` (medido com `--factory-startup`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum AgxLook {
    /// Sem look (`look='None'` no Blender): AgX Base puro. Default do shot.
    #[default]
    None,
    /// `AgX - Base Contrast`: transformação identidade no espaço AgX Log
    /// (contraste 1, saturação 1, master 1); resultado igual a `None`.
    BaseContrast,
    /// `AgX - Medium Low Contrast` (contraste 0.9, saturação 1.05).
    MediumLowContrast,
    /// `AgX - Low Contrast` (contraste 0.8, saturação 1.1).
    LowContrast,
    /// `AgX - Very Low Contrast` (contraste 0.7, saturação 1.15).
    VeryLowContrast,
    /// `AgX - Medium High Contrast` (contraste 1.2, saturação 1).
    MediumHighContrast,
    /// `AgX - High Contrast` (contraste 1.4, saturação 0.95).
    HighContrast,
    /// `AgX - Very High Contrast` (contraste 1.57, saturação 0.9).
    VeryHighContrast,
    /// `AgX - Punchy`: sombras (rgb 0.2, master 0.35, start 0.4, pivot 0.1)
    /// + `power=1.0912` no espaço AgX Log.
    Punchy,
}

// ---------------------------------------------------------------------------
// Matrizes e parâmetros (f64; valores conferidos contra o config.ocio e o
// gerador dos LUTs do Blender 5.3.1)
// ---------------------------------------------------------------------------

/// Linear Rec.709 -> Linear FilmLight E-Gamut (extraída do processador do
/// `config.ocio` do Blender 5.3.1: `Linear Rec.709` -> `Linear FilmLight
/// E-Gamut`). É a conversão de entrada do LUT `AgX_Base_sRGB.cube`.
const REC709_TO_EGAMUT: [[f64; 3]; 3] = [
    [0.559371113777161, 0.304783344268799, 0.135845556855202],
    [0.076220706105232, 0.787971794605255, 0.135807469487190],
    [0.065526708960533, 0.164546757936478, 0.769926488399506],
];

/// Linear FilmLight E-Gamut -> Rec.2020 linear (matrizes do gerador:
/// `xyz_id65_to_bt2020 @ e_gamut_to_xyz`).
const EG_TO_2020: [[f64; 3]; 3] = [
    [
        1.1375888732024795,
        0.0083505021996675959,
        -0.14593224524702436,
    ],
    [
        -0.019087164934078887,
        1.2153160485727783,
        -0.19624465667571286,
    ],
    [
        -0.097325626288876046,
        -0.10088823705990786,
        1.1983626362736139,
    ],
];

/// Rec.2020 linear -> Rec.709 linear (matrizes do gerador:
/// `xyz_id65_to_bt709_i65 @ bt2020_id65_to_xyz_id65`).
const TO_709: [[f64; 3]; 3] = [
    [
        1.660496219147829,
        -0.58765644413113538,
        -0.072839775016694225,
    ],
    [
        -0.12454709558601199,
        1.1328951092472963,
        -0.0083480136612844435,
    ],
    [
        -0.018153681387071838,
        -0.10059737168574243,
        1.1187510530728142,
    ],
];

/// Matriz de inset do AgX (Rec.2020 -> primárias/rotação do AgX Log; idêntica
/// à `MatrixTransform` do espaço `AgX Log` do `config.ocio`, com diferença
/// < 1e-8 da construção por rotação/inset `rotate=[2.13976149, -1.22827335,
/// -3.05174246]`, `inset=[0.32965205, 0.28051336, 0.12475368]`).
const INSET: [[f64; 3]; 3] = [
    [0.856627153315983, 0.0951212405381588, 0.0482516061458583],
    [0.137318972929847, 0.761241990602591, 0.101439036467562],
    [0.11189821299995, 0.0767994186031903, 0.811302368396859],
];

/// Matriz de outset do AgX (sem rotação; construção com
/// `primaries_scale=[0.32317438, 0.28325605, 0.0374326]` no gerador).
const OUTSET: [[f64; 3]; 3] = [
    [1.12710057, -0.11060664, -0.01649393],
    [-0.14132975, 1.15782369, -0.01649393],
    [-0.14132975, -0.11060664, 1.25193639],
];

/// Pesos de luminância do lower guard rail em Rec.2020 (os pesos usados no
/// LUT sRGB do Blender: `0.2658180370250449, 0.59846986045365,
/// 0.1357121025213052`).
const W_RAIL_2020: [f64; 3] = [0.2658180370250449, 0.59846986045365, 0.1357121025213052];

/// Pesos Rec.2020 dobrados para Rec.709 (`inv(TO_709)^T * W_RAIL_2020`), para
/// o guard rail de saída sRGB do gerador do LUT.
const W_RAIL_709: [f64; 3] = [0.21035114088610921, 0.64979777023117691, 0.1398510888827143];

/// Linear Rec.709 -> Linear Rec.2020 (matriz do `config.ocio`; usada no
/// caminho dos looks, cujo espaço de processo é `AgX Log` baseado em Rec.2020).
const REC709_TO_2020: [[f64; 3]; 3] = [
    [
        0.62740391492843628,
        0.32928305864334106,
        0.043313063681125641,
    ],
    [
        0.069097250699996948,
        0.91954034566879272,
        0.011362221091985703,
    ],
    [
        0.016391457989811897,
        0.088013350963592529,
        0.8955952525138855,
    ],
];

/// Linear Rec.2020 -> Linear Rec.709 (matriz do `config.ocio`; caminho dos
/// looks).
const REC2020_TO_709: [[f64; 3]; 3] = [
    [
        1.660490870475769,
        -0.58764117956161499,
        -0.072849921882152557,
    ],
    [
        -0.12455040216445923,
        1.1328998804092407,
        -0.0083493068814277649,
    ],
    [
        -0.01815076544880867,
        -0.10057894140481949,
        1.1187297105789185,
    ],
];

/// Inversa da matriz de inset (`INSET^-1`), para voltar do `AgX Log` à cena.
const INV_INSET: [[f64; 3]; 3] = [
    [
        1.1974410768877046,
        -0.14426151269800061,
        -0.053179564189704188,
    ],
    [
        -0.19647462632134563,
        1.3540951314697305,
        -0.15762050514838483,
    ],
    [
        -0.14655741710660064,
        -0.10828405878846943,
        1.254841475895071,
    ],
];

/// Limites da alocação log2 do OCIO (em stops absolutos; LUT de 25 stops).
const LOG_MIN: f64 = -12.47393;
const LOG_MAX: f64 = 12.5260688117;

/// Lado do LUT cúbico `AgX_Base_sRGB.cube` (57³).
const LUT_SIZE: usize = 57;

/// Parâmetros da sigmoid de Troy/Jed Smith usada no LUT do AgX.
const SIG_PIVOT_X: f64 = 10.0 / 16.5;
const SIG_PIVOT_Y: f64 = 0.48943708957387833; // 0.18^(1/2.4)
const SIG_SLOPE: f64 = 2.4;
const SIG_POWER: f64 = 1.5;
const SIG_SCALE_TOE: f64 = -0.56567560665437455;
const SIG_SCALE_SHOULDER: f64 = 0.71519828627904436;

/// Codificação sRGB piecewise (IEC 61966-2-1) de linear [0,1] para display
/// [0,1]. `NaN` vira 0; a entrada é limitada a `[0, 1]`.
#[inline]
pub fn srgb_encode(linear: f32) -> f32 {
    if linear.is_nan() {
        return 0.0;
    }
    let x = (linear as f64).clamp(0.0, 1.0);
    let y = if x <= 0.0031308 {
        12.92 * x
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    };
    y as f32
}

/// Decodificação sRGB piecewise (display [0,1] -> linear [0,1]). `NaN` vira 0;
/// a entrada é limitada a `[0, 1]`.
#[inline]
pub fn srgb_decode(encoded: f32) -> f32 {
    if encoded.is_nan() {
        return 0.0;
    }
    let x = (encoded as f64).clamp(0.0, 1.0);
    let y = if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    };
    y as f32
}

/// Quantiza um RGB sRGB 0..1 para PNG 8-bit (arredondamento para o mais
/// próximo: `floor(v*255 + 0.5)`). `NaN` vira 0; valores fora de [0,1] são
/// limitados.
#[inline]
pub fn quantize_srgb8(rgb: [f32; 3]) -> [u8; 3] {
    let q = |v: f32| -> u8 {
        if v.is_nan() {
            0
        } else {
            ((v as f64).clamp(0.0, 1.0) * 255.0 + 0.5).floor() as u8
        }
    };
    [q(rgb[0]), q(rgb[1]), q(rgb[2])]
}

/// Quantiza um RGB sRGB 0..1 para PNG 16-bit (arredondamento para o mais
/// próximo: `floor(v*65535 + 0.5)`). `NaN` vira 0; valores fora de [0,1] são
/// limitados.
#[inline]
pub fn quantize_srgb16(rgb: [f32; 3]) -> [u16; 3] {
    let q = |v: f32| -> u16 {
        if v.is_nan() {
            0
        } else {
            ((v as f64).clamp(0.0, 1.0) * 65535.0 + 0.5).floor() as u16
        }
    };
    [q(rgb[0]), q(rgb[1]), q(rgb[2])]
}

/// Aplica o view transform AgX (Blender 5.3.1, display sRGB, exposição em
/// stops) a um pixel de cena linear Rec.709 e devolve sRGB display 0..1.
///
/// Equivale ao OCIO `DisplayViewTransform(src="Linear Rec.709",
/// display="sRGB", view="AgX")` com `look = None`, exposição prévia
/// `rgb * 2^exposure`. Usa a emulação do LUT 57³ com interpolação tetraédrica
/// (erro máximo medido < 0.01 nível de 8 bits contra o OCIO do Blender 5.3.1).
///
/// Entradas `NaN`/`Inf` são saneadas (ver documentação do módulo) e a saída é
/// sempre finita em `[0, 1]`.
pub fn agx_display(rgb: [f32; 3], exposure: f32, look: AgxLook) -> [f32; 3] {
    let scene = sanitize_scene(rgb, exposure);
    let looked = apply_look(scene, look);
    let out = agx_view_exact(looked);
    [
        out[0].clamp(0.0, 1.0) as f32,
        out[1].clamp(0.0, 1.0) as f32,
        out[2].clamp(0.0, 1.0) as f32,
    ]
}

/// Versão "fast" de [`agx_display`]: avalia a fórmula contínua do AgX no
/// ponto exato (sem interpolar o LUT 57³). Erro máximo medido contra o OCIO:
/// ~3.7/255 em cores extremas fora de sRGB/gamut e ~1–2/255 em cores típicas
/// (a diferença é a interpolação tetraédrica do LUT do Blender). Para
/// paridade com o OCIO use [`agx_display`].
pub fn agx_display_fast(rgb: [f32; 3], exposure: f32, look: AgxLook) -> [f32; 3] {
    let scene = sanitize_scene(rgb, exposure);
    let looked = apply_look(scene, look);
    let out = agx_view_continuous(looked);
    [
        out[0].clamp(0.0, 1.0) as f32,
        out[1].clamp(0.0, 1.0) as f32,
        out[2].clamp(0.0, 1.0) as f32,
    ]
}

/// Aplica [`agx_display`] a um buffer de `w * h` pixels RGB (`rgb.len()` deve
/// ser pelo menos `w * h`; só os primeiros `w*h` são processados) usando
/// rayon.
///
/// Determinístico: cada pixel é independente e o resultado é idêntico ao de
/// chamar `agx_display` pixel a pixel.
pub fn agx_display_slice(rgb: &mut [[f32; 3]], w: usize, h: usize, exposure: f32, look: AgxLook) {
    let n = match w.checked_mul(h) {
        Some(n) => n,
        None => return,
    };
    if n == 0 {
        return;
    }
    assert!(
        rgb.len() >= n,
        "agx_display_slice: buffer com {} pixels < w*h = {} ({}x{})",
        rgb.len(),
        n,
        w,
        h
    );
    rgb[..n].par_iter_mut().for_each(|px| {
        *px = agx_display(*px, exposure, look);
    });
}

/// Saneia cena linear e exposição: `NaN` -> 0, `±Inf` -> `±1e6`, exposição não
/// finita -> 0, exposição limitada a `[-64, 64]` stops. Devolve a cena já
/// multiplicada por `2^exposure` (convenção do Blender: stops lineares).
fn sanitize_scene(rgb: [f32; 3], exposure: f32) -> [f64; 3] {
    let exp = if exposure.is_nan() {
        0.0
    } else {
        (exposure as f64).clamp(-64.0, 64.0)
    };
    let scale = exp.exp2();
    let clean = |v: f32| -> f64 {
        if v.is_nan() {
            0.0
        } else if v.is_infinite() {
            if v > 0.0 {
                1.0e6
            } else {
                -1.0e6
            }
        } else {
            (v as f64).clamp(-1.0e6, 1.0e6)
        }
    };
    [
        clean(rgb[0]) * scale,
        clean(rgb[1]) * scale,
        clean(rgb[2]) * scale,
    ]
}

#[inline]
fn mul3(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

#[inline]
fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn max3(v: [f64; 3]) -> f64 {
    v[0].max(v[1]).max(v[2])
}

#[inline]
fn min3(v: [f64; 3]) -> f64 {
    v[0].min(v[1]).min(v[2])
}

/// Lower guard rail de Eary Chow / darktable (`compensate_low_side`):
/// se houver canal negativo, desloca o RGB até o mínimo virar 0 e escala a
/// luminância compensada pelo oponente de volta à luminância original.
fn compensate_low_side(rgb: [f64; 3], w: [f64; 3]) -> [f64; 3] {
    let y = dot3(rgb, w);
    let max_rgb = max3(rgb);
    let inv = [max_rgb - rgb[0], max_rgb - rgb[1], max_rgb - rgb[2]];
    let max_inv = max3(inv);
    let y_inv = dot3(inv, w);
    let y_comp = max_inv - y_inv + y;

    let offset = (-min3(rgb)).max(0.0);
    let off = [rgb[0] + offset, rgb[1] + offset, rgb[2] + offset];
    let max_off = max3(off);
    let inv_off = [max_off - off[0], max_off - off[1], max_off - off[2]];
    let y_inv_off = dot3(inv_off, w);
    let y_new = dot3(off, w);
    let y_new_comp = max3(inv_off) - y_inv_off + y_new;

    let ratio = if y_new_comp > y_comp {
        y_comp / y_new_comp
    } else {
        1.0
    };
    [ratio * off[0], ratio * off[1], ratio * off[2]]
}

/// Guard rail de saída do LUT sRGB (variante do gerador com o `lerp` de
/// luminância por `Y^0.08`; `Y_eff = (1-w)*Y_comp + w*Y`).
fn compensate_low_side_srgb(rgb: [f64; 3], w: [f64; 3]) -> [f64; 3] {
    let y = dot3(rgb, w);
    let max_rgb = max3(rgb);
    let inv = [max_rgb - rgb[0], max_rgb - rgb[1], max_rgb - rgb[2]];
    let max_inv = max3(inv);
    let y_inv = dot3(inv, w);
    let y_comp = max_inv - y_inv + y;
    let w1 = y.max(0.0).powf(0.08).clamp(0.0, 1.0);
    let y_eff = (1.0 - w1) * y_comp + w1 * y;

    let offset = (-min3(rgb)).max(0.0);
    let off = [rgb[0] + offset, rgb[1] + offset, rgb[2] + offset];
    let max_off = max3(off);
    let inv_off = [max_off - off[0], max_off - off[1], max_off - off[2]];
    let y_inv_off = dot3(inv_off, w);
    let y_new = dot3(off, w);
    let y_new_comp = max3(inv_off) - y_inv_off + y_new;
    let w2 = y_new.max(0.0).powf(0.08).clamp(0.0, 1.0);
    let y_new_eff = (1.0 - w2) * y_new_comp + w2 * y_new;

    let ratio = if y_new_eff > y_eff {
        y_eff / y_new_eff.max(1.0e-100)
    } else {
        1.0
    };
    [ratio * off[0], ratio * off[1], ratio * off[2]]
}

/// Sigmoid de Jed Smith/Troy Sobotka parametrizada para o AgX (pivô
/// `(10/16.5, 0.18^(1/2.4))`, inclinação 2.4, toe/shoulder 1.5). Para
/// `x <= 0` devolve 0 (o gerador limita a potência 2.4 a valores não
/// negativos).
#[inline]
fn agx_sigmoid(x: f64) -> f64 {
    if !x.is_finite() || x <= 0.0 {
        return 0.0;
    }
    // O domínio do LUT (t<=1) chega a x=25/16.5=1.515; o limite protege
    // eventual uso fora desse intervalo sem alterar o resultado do LUT.
    let x = x.min(4.0);
    let scale = if x < SIG_PIVOT_X {
        SIG_SCALE_TOE
    } else {
        SIG_SCALE_SHOULDER
    };
    let a = SIG_SLOPE * (x - SIG_PIVOT_X) / scale;
    let denom = (1.0 + a.powf(SIG_POWER)).powf(1.0 / SIG_POWER);
    let y = SIG_PIVOT_Y + scale * (a / denom);
    if y.is_finite() {
        y
    } else {
        0.0
    }
}

/// RGB -> HSV (matiz em [0,1], saturação, valor), convenção do `colour`.
fn rgb_to_hsv(rgb: [f64; 3]) -> [f64; 3] {
    let (r, g, b) = (rgb[0], rgb[1], rgb[2]);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d <= 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    let h = (h / 6.0).rem_euclid(1.0);
    let s = if max == 0.0 { 0.0 } else { d / max };
    [h, s, max]
}

/// HSV -> RGB (matiz em [0,1]).
fn hsv_to_rgb(hsv: [f64; 3]) -> [f64; 3] {
    let (h, s, v) = (hsv[0], hsv[1], hsv[2]);
    let h6 = h.rem_euclid(1.0) * 6.0;
    let i = h6.floor();
    let f = h6 - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    match (i as i64).rem_euclid(6) {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

/// Interpola o matiz pelo caminho circular mais curto: `h1 + t*(h2-h1)`
/// (com ajuste de ±1 para `|h2-h1| > 0.5`), em [0,1].
#[inline]
fn mix_hue(h1: f64, h2: f64, t: f64) -> f64 {
    let mut h2 = h2;
    let delta = h2 - h1;
    if delta > 0.5 {
        h2 -= 1.0;
    } else if delta < -0.5 {
        h2 += 1.0;
    }
    (h1 + t * (h2 - h1)).rem_euclid(1.0)
}

/// Gera o valor de um nó do LUT `AgX_Base_sRGB.cube` (Rec.1886 codificado
/// `^1/2.4`, limitado a [0,1]) para a coordenada `t` em [0,1]³ do LUT.
fn formation_node(t: [f64; 3]) -> [f64; 3] {
    // Decodifica o log2 do LUT (E-Gamut linear): 0.18 * 2^(-10 + 25 t).
    let eg = [
        0.18 * (25.0 * t[0] - 10.0).exp2(),
        0.18 * (25.0 * t[1] - 10.0).exp2(),
        0.18 * (25.0 * t[2] - 10.0).exp2(),
    ];
    let rgb2020 = mul3(&EG_TO_2020, eg);
    let rgb2020 = compensate_low_side(rgb2020, W_RAIL_2020);
    let inset = mul3(&INSET, rgb2020);
    let pre_hsv = rgb_to_hsv(inset);

    // Log2 relativo ao cinza 0.18 em [-10, +6.5] stops (16.5 stops).
    let log = inset.map(|c| {
        let v = c.max(0.0) / 0.18;
        if v <= 0.0 {
            f64::NEG_INFINITY
        } else {
            (v.log2() + 10.0) / 16.5
        }
    });
    let sig = log.map(agx_sigmoid);
    let lin = [
        sig[0].max(0.0).powf(2.4),
        sig[1].max(0.0).powf(2.4),
        sig[2].max(0.0).powf(2.4),
    ];
    let post_hsv = rgb_to_hsv(lin);
    let mixed = [
        mix_hue(pre_hsv[0], post_hsv[0], 0.4),
        post_hsv[1],
        post_hsv[2],
    ];
    let rgb_mix = hsv_to_rgb(mixed);
    let rgb_outset = mul3(&OUTSET, rgb_mix);
    let rgb709 = mul3(&TO_709, rgb_outset);
    let rgb709 = compensate_low_side_srgb(rgb709, W_RAIL_709);
    [
        rgb709[0].max(0.0).powf(1.0 / 2.4).clamp(0.0, 1.0),
        rgb709[1].max(0.0).powf(1.0 / 2.4).clamp(0.0, 1.0),
        rgb709[2].max(0.0).powf(1.0 / 2.4).clamp(0.0, 1.0),
    ]
}

/// Converte a coordenada log2 `t` de cena (já em [0,1]) para display sRGB
/// aplicando o LUT 57³ com interpolação tetraédrica (4 nós avaliados por
/// `formation_node`).
fn tetrahedral_lut(t: [f64; 3]) -> [f64; 3] {
    const MAX_I: usize = LUT_SIZE - 2;
    const S: f64 = (LUT_SIZE - 1) as f64;
    let mut idx = [0usize; 3];
    let mut frac = [0.0f64; 3];
    for c in 0..3 {
        let x = t[c].clamp(0.0, 1.0) * S;
        if x >= S {
            idx[c] = MAX_I;
            frac[c] = 1.0;
        } else {
            let fl = x.floor();
            idx[c] = (fl as usize).min(MAX_I);
            frac[c] = x - fl;
        }
    }
    let (ir, ig, ib) = (idx[0], idx[1], idx[2]);
    let (fr, fg, fb) = (frac[0], frac[1], frac[2]);

    let node = |di: usize, dj: usize, dk: usize| -> [f64; 3] {
        formation_node([
            (ir + di) as f64 / S,
            (ig + dj) as f64 / S,
            (ib + dk) as f64 / S,
        ])
    };
    let weighted = |corners: [(usize, usize, usize); 4], w: [f64; 4]| -> [f64; 3] {
        let mut out = [0.0f64; 3];
        for n in 0..4 {
            let c = node(corners[n].0, corners[n].1, corners[n].2);
            out[0] += w[n] * c[0];
            out[1] += w[n] * c[1];
            out[2] += w[n] * c[2];
        }
        out
    };

    if fr >= fg {
        if fg >= fb {
            // r >= g >= b
            weighted(
                [(0, 0, 0), (1, 0, 0), (1, 1, 0), (1, 1, 1)],
                [1.0 - fr, fr - fg, fg - fb, fb],
            )
        } else if fr >= fb {
            // r >= b > g
            weighted(
                [(0, 0, 0), (1, 0, 0), (1, 0, 1), (1, 1, 1)],
                [1.0 - fr, fr - fb, fb - fg, fg],
            )
        } else {
            // b > r >= g
            weighted(
                [(0, 0, 0), (0, 0, 1), (1, 0, 1), (1, 1, 1)],
                [1.0 - fb, fb - fr, fr - fg, fg],
            )
        }
    } else if fr >= fb {
        // g > r >= b
        weighted(
            [(0, 0, 0), (0, 1, 0), (1, 1, 0), (1, 1, 1)],
            [1.0 - fg, fg - fr, fr - fb, fb],
        )
    } else if fg >= fb {
        // g >= b > r
        weighted(
            [(0, 0, 0), (0, 1, 0), (0, 1, 1), (1, 1, 1)],
            [1.0 - fg, fg - fb, fb - fr, fr],
        )
    } else {
        // b > g > r
        weighted(
            [(0, 0, 0), (0, 0, 1), (0, 1, 1), (1, 1, 1)],
            [1.0 - fb, fb - fg, fg - fr, fr],
        )
    }
}

/// Coordenada log2 `t` do LUT para uma cor de cena linear Rec.709 (já com
/// exposição aplicada).
#[inline]
fn scene_to_lut_t(scene_linear: [f64; 3]) -> [f64; 3] {
    let eg = mul3(&REC709_TO_EGAMUT, scene_linear);
    let min_lin = LOG_MIN.exp2();
    let range = LOG_MAX - LOG_MIN;
    [
        (((eg[0].max(min_lin)).log2() - LOG_MIN) / range).clamp(0.0, 1.0),
        (((eg[1].max(min_lin)).log2() - LOG_MIN) / range).clamp(0.0, 1.0),
        (((eg[2].max(min_lin)).log2() - LOG_MIN) / range).clamp(0.0, 1.0),
    ]
}

/// Decodifica o valor do LUT (Rec.1886 codificado `^1/2.4`) para sRGB display
/// 0..1: `^2.4` e OETF sRGB.
#[inline]
fn lut_to_srgb(lut: [f64; 3]) -> [f64; 3] {
    let enc = |v: f64| -> f64 {
        let lin = v.clamp(0.0, 1.0).powf(2.4);
        let s = if lin <= 0.0031308 {
            12.92 * lin
        } else {
            1.055 * lin.powf(1.0 / 2.4) - 0.055
        };
        s.clamp(0.0, 1.0)
    };
    [enc(lut[0]), enc(lut[1]), enc(lut[2])]
}

/// Caminho exato: LUT 57³ tetraédrico.
fn agx_view_exact(scene_linear: [f64; 3]) -> [f64; 3] {
    let t = scene_to_lut_t(scene_linear);
    lut_to_srgb(tetrahedral_lut(t))
}

/// Caminho contínuo (sem discretização do LUT): avalia a formação no ponto.
fn agx_view_continuous(scene_linear: [f64; 3]) -> [f64; 3] {
    let t = scene_to_lut_t(scene_linear);
    lut_to_srgb(formation_node(t))
}

// ---------------------------------------------------------------------------
// Looks (espaço AgX Log, 25 stops; porta do GradingPrimary/GradingTone do OCIO)
// ---------------------------------------------------------------------------

/// Cena linear Rec.709 -> `AgX Log` (Valores [0,1] sobre a alocação log2 de
/// 25 stops depois do guard rail Rec.2020 e da matriz de inset).
fn agx_log_forward(scene_linear: [f64; 3]) -> [f64; 3] {
    let rgb2020 = mul3(&REC709_TO_2020, scene_linear);
    let rgb2020 = compensate_low_side(rgb2020, W_RAIL_2020);
    let inset = mul3(&INSET, rgb2020);
    let min_lin = LOG_MIN.exp2();
    let range = LOG_MAX - LOG_MIN;
    [
        (((inset[0].max(min_lin)).log2() - LOG_MIN) / range).clamp(0.0, 1.0),
        (((inset[1].max(min_lin)).log2() - LOG_MIN) / range).clamp(0.0, 1.0),
        (((inset[2].max(min_lin)).log2() - LOG_MIN) / range).clamp(0.0, 1.0),
    ]
}

/// `AgX Log` -> cena linear Rec.709 (inverso da alocação log2 e do inset;
/// pressupõe cores dentro de Rec.2020, onde o guard rail inverso do OCIO é
/// identidade).
fn agx_log_inverse(log: [f64; 3]) -> [f64; 3] {
    let range = LOG_MAX - LOG_MIN;
    let x = [
        (LOG_MIN + log[0] * range).exp2(),
        (LOG_MIN + log[1] * range).exp2(),
        (LOG_MIN + log[2] * range).exp2(),
    ];
    let rgb2020 = mul3(&INV_INSET, x);
    mul3(&REC2020_TO_709, rgb2020)
}

/// Curva de sombras `ComputeHSFwd` do OCIO (`GradingToneTransform`) para
/// `val < 1`, com `start`/`pivot` do Punchy (`x0=pivot`, `x2=start`).
fn agx_shadow_fwd(t: f64, start: f64, pivot: f64, val: f64) -> f64 {
    let (x0, x2) = (pivot, start);
    let (y0, y2) = (x0, x2);
    let x1 = x0 + (x2 - x0) * 0.5;
    let m2 = 1.0;
    let m0 = val.max(0.01);
    let y1 = (0.5 / (x2 - x0))
        * ((2.0 * y0 + m0 * (x1 - x0)) * (x2 - x1) + (2.0 * y2 - m2 * (x2 - x1)) * (x1 - x0));
    let tl = (t - x0) / (x1 - x0);
    let tr = (t - x1) / (x2 - x1);
    let fl = y0 * (1.0 - tl * tl) + y1 * tl * tl + m0 * (1.0 - tl) * tl * (x1 - x0);
    let fr = y1 * (1.0 - tr) * (1.0 - tr) + y2 * (2.0 - tr) * tr + m2 * (tr - 1.0) * tr * (x2 - x1);
    let mut res = if t < x1 { fl } else { fr };
    if t < x0 {
        res = (t - x0) * m0 + y0;
    }
    if t > x2 {
        res = (t - x2) * m2 + y2;
    }
    res
}

/// Porta do `GradingPrimaryTransform style=log` (forward) do OCIO:
/// `out = (in - pivot) * contrast + pivot` e saturação em torno da luma.
fn agx_look_primary(scene_linear: [f64; 3], contrast: f64, saturation: f64) -> [f64; 3] {
    let log = agx_log_forward(scene_linear);
    // GradingPrimaryPreRender: pivot = 0.5 + pivot_config * 0.5, com
    // pivot_config = -0.2 -> 0.4 no domínio log [0,1].
    let pivot = 0.4;
    let mut out = [
        (log[0] - pivot) * contrast + pivot,
        (log[1] - pivot) * contrast + pivot,
        (log[2] - pivot) * contrast + pivot,
    ];
    if saturation != 1.0 {
        let luma = 0.2126 * out[0] + 0.7152 * out[1] + 0.0722 * out[2];
        for v in &mut out {
            *v = luma + saturation * (*v - luma);
        }
    }
    agx_log_inverse(out)
}

/// Porta do look `AgX - Punchy` do OCIO: `GradingToneTransform` de sombras
/// (rgb 0.2 por canal + master 0.35, start 0.4, pivot 0.1) e `CDLTransform`
/// com `power=1.0912` no espaço `AgX Log`.
fn agx_look_punchy(scene_linear: [f64; 3]) -> [f64; 3] {
    let mut t = agx_log_forward(scene_linear);
    // Ordem do CPU do OCIO: R, G, B e depois M (master aplica nos 3 canais).
    for c in 0..3 {
        t[c] = agx_shadow_fwd(t[c], 0.4, 0.1, 0.2);
    }
    for c in 0..3 {
        t[c] = agx_shadow_fwd(t[c], 0.4, 0.1, 0.35);
    }
    for c in 0..3 {
        t[c] = t[c].max(0.0).powf(1.0912);
    }
    agx_log_inverse(t)
}

/// Aplica o look escolhido à cena linear (já com exposição), devolvendo cena
/// linear pronta para o view transform AgX.
fn apply_look(scene_linear: [f64; 3], look: AgxLook) -> [f64; 3] {
    match look {
        AgxLook::None | AgxLook::BaseContrast => scene_linear,
        AgxLook::MediumLowContrast => agx_look_primary(scene_linear, 0.9, 1.05),
        AgxLook::LowContrast => agx_look_primary(scene_linear, 0.8, 1.1),
        AgxLook::VeryLowContrast => agx_look_primary(scene_linear, 0.7, 1.15),
        AgxLook::MediumHighContrast => agx_look_primary(scene_linear, 1.2, 1.0),
        AgxLook::HighContrast => agx_look_primary(scene_linear, 1.4, 0.95),
        AgxLook::VeryHighContrast => agx_look_primary(scene_linear, 1.57, 0.9),
        AgxLook::Punchy => agx_look_punchy(scene_linear),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tabela de referência offline extraída do OCIO do Blender 5.3.1
    /// (`DisplayViewTransform`: Linear Rec.709 -> sRGB, view `AgX`, look
    /// `None`) com exposição 0.35 (`rgb * 2^0.35`). Entradas em cena linear
    /// Rec.709; saídas em sRGB display 0..1 (6 casas decimais).
    const REF: &[(&str, [f32; 3], [f32; 3])] = &[
        ("preto", [0.0, 0.0, 0.0], [0.000000, 0.000000, 0.000000]),
        (
            "cinza_0.005",
            [0.005, 0.005, 0.005],
            [0.046659, 0.046659, 0.046667],
        ),
        (
            "cinza_0.02",
            [0.02, 0.02, 0.02],
            [0.147492, 0.147492, 0.147508],
        ),
        (
            "cinza_0.18",
            [0.18, 0.18, 0.18],
            [0.514070, 0.514068, 0.514104],
        ),
        ("cinza_0.5", [0.5, 0.5, 0.5], [0.705017, 0.705016, 0.705042]),
        ("cinza_1.0", [1.0, 1.0, 1.0], [0.801485, 0.801484, 0.801504]),
        ("cinza_2.0", [2.0, 2.0, 2.0], [0.875571, 0.875570, 0.875585]),
        ("cinza_4.0", [4.0, 4.0, 4.0], [0.931934, 0.931934, 0.931946]),
        (
            "cinza_16.0",
            [16.0, 16.0, 16.0],
            [1.000017, 1.000017, 1.000017],
        ),
        ("vermelho", [1.0, 0.0, 0.0], [0.897545, 0.292429, 0.206896]),
        ("verde", [0.0, 1.0, 0.0], [0.492383, 0.805350, 0.392500]),
        ("azul", [0.0, 0.0, 1.0], [0.195644, 0.383164, 0.858418]),
        ("amarelo", [1.0, 1.0, 0.0], [0.812776, 0.788846, 0.490104]),
        ("ciano", [0.0, 1.0, 1.0], [0.583461, 0.804969, 0.806833]),
        ("magenta", [1.0, 0.0, 1.0], [0.821815, 0.515440, 0.822476]),
        (
            "sat_vermelho",
            [0.8, 0.05, 0.05],
            [0.842969, 0.371803, 0.331488],
        ),
        (
            "sat_verde",
            [0.05, 0.8, 0.05],
            [0.494673, 0.772469, 0.423924],
        ),
        (
            "sat_azul",
            [0.05, 0.05, 0.8],
            [0.318628, 0.427511, 0.818213],
        ),
        (
            "sat_amarelo",
            [0.8, 0.8, 0.05],
            [0.782640, 0.760207, 0.487219],
        ),
        (
            "sat_ciano",
            [0.05, 0.8, 0.8],
            [0.559831, 0.775981, 0.778107],
        ),
        (
            "sat_magenta",
            [0.8, 0.05, 0.8],
            [0.788499, 0.513891, 0.789770],
        ),
        ("pele", [0.55, 0.32, 0.22], [0.728045, 0.624748, 0.566945]),
        ("ceu", [0.15, 0.35, 0.75], [0.535800, 0.654128, 0.778347]),
        (
            "folhagem",
            [0.08, 0.25, 0.05],
            [0.374143, 0.567319, 0.275995],
        ),
        (
            "hdr_quente",
            [2.0, 1.0, 0.5],
            [0.889325, 0.794528, 0.731663],
        ),
        ("hdr_fria", [0.5, 1.0, 2.0], [0.740135, 0.807419, 0.884490]),
        (
            "escuro_rgb",
            [0.01, 0.02, 0.03],
            [0.088782, 0.151581, 0.190632],
        ),
        ("pastel", [0.7, 0.6, 0.8], [0.752918, 0.738267, 0.773974]),
    ];

    /// Referência offline do look `AgX - Medium High Contrast` (OCIO do
    /// Blender 5.3.1: LookTransform "AgX - Medium High Contrast" +
    /// DisplayViewTransform AgX/sRGB, exposição 0.35).
    const REF_LOOK_MHC: &[(&str, [f32; 3], [f32; 3])] = &[
        ("preto", [0.0, 0.0, 0.0], [0.000000, 0.000000, 0.000000]),
        (
            "cinza_0.02",
            [0.02, 0.02, 0.02],
            [0.112204, 0.112203, 0.112217],
        ),
        (
            "cinza_0.18",
            [0.18, 0.18, 0.18],
            [0.524258, 0.524256, 0.524292],
        ),
        ("cinza_0.5", [0.5, 0.5, 0.5], [0.743220, 0.743218, 0.743242]),
        ("cinza_1", [1.0, 1.0, 1.0], [0.845957, 0.845957, 0.845974]),
        ("cinza_4", [4.0, 4.0, 4.0], [0.974315, 0.974315, 0.974324]),
        ("pele", [0.55, 0.32, 0.22], [0.769199, 0.652365, 0.587728]),
        ("ceu", [0.15, 0.35, 0.75], [0.555187, 0.684554, 0.823590]),
        (
            "folhagem",
            [0.08, 0.25, 0.05],
            [0.351253, 0.587536, 0.225310],
        ),
        ("vermelho", [1.0, 0.0, 0.0], [0.947968, 0.282622, 0.210928]),
        ("verde", [0.0, 1.0, 0.0], [0.487390, 0.852870, 0.381310]),
        ("azul", [0.0, 0.0, 1.0], [0.242466, 0.409973, 0.896038]),
        ("ciano", [0.0, 1.0, 1.0], [0.612091, 0.849539, 0.851894]),
        ("magenta", [1.0, 0.0, 1.0], [0.864316, 0.538775, 0.868657]),
        ("amarelo", [1.0, 1.0, 0.0], [0.858546, 0.832019, 0.505186]),
        ("pastel", [0.7, 0.6, 0.8], [0.794849, 0.779177, 0.817247]),
    ];

    /// Referência offline do look `AgX - Punchy` (mesmas condições).
    const REF_LOOK_PUNCHY: &[(&str, [f32; 3], [f32; 3])] = &[
        ("preto", [0.0, 0.0, 0.0], [0.001357, 0.001357, 0.001357]),
        (
            "cinza_0.02",
            [0.02, 0.02, 0.02],
            [0.061114, 0.061113, 0.061123],
        ),
        (
            "cinza_0.18",
            [0.18, 0.18, 0.18],
            [0.394779, 0.394778, 0.394812],
        ),
        ("cinza_0.5", [0.5, 0.5, 0.5], [0.611297, 0.611296, 0.611327]),
        ("cinza_1", [1.0, 1.0, 1.0], [0.731326, 0.731325, 0.731350]),
        ("cinza_4", [4.0, 4.0, 4.0], [0.894407, 0.894406, 0.894420]),
        ("pele", [0.55, 0.32, 0.22], [0.635024, 0.514848, 0.445875]),
        ("ceu", [0.15, 0.35, 0.75], [0.403695, 0.551355, 0.697715]),
        (
            "folhagem",
            [0.08, 0.25, 0.05],
            [0.266403, 0.444867, 0.171757],
        ),
        ("vermelho", [1.0, 0.0, 0.0], [0.798389, 0.137384, 0.000834]),
        ("verde", [0.0, 1.0, 0.0], [0.344517, 0.729460, 0.211622]),
        ("azul", [0.0, 0.0, 1.0], [0.060066, 0.298632, 0.760461]),
        ("ciano", [0.0, 1.0, 1.0], [0.443072, 0.734296, 0.736907]),
        ("magenta", [1.0, 0.0, 1.0], [0.747326, 0.376510, 0.750975]),
        ("amarelo", [1.0, 1.0, 0.0], [0.742458, 0.714828, 0.325898]),
        ("pastel", [0.7, 0.6, 0.8], [0.670478, 0.651718, 0.696334]),
    ];

    fn luma([r, g, b]: [f32; 3]) -> f32 {
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    #[test]
    fn referencia_blender_agx_exposure_035() {
        let mut max_err_levels = 0.0f32;
        for (name, input, expected) in REF {
            let got = agx_display(*input, DEFAULT_EXPOSURE, AgxLook::None);
            for c in 0..3 {
                let err_levels = (got[c] - expected[c]).abs() * 255.0;
                assert!(
                    err_levels <= 0.1,
                    "{name} canal {c}: esperado {expected:?}, obtido {got:?} (erro {:.3} níveis 8-bit)",
                    err_levels
                );
                max_err_levels = max_err_levels.max(err_levels);
            }
        }
        // A referência do Blender/OCIO é reproduzida com folga bem abaixo de
        // 1/255; o erro máximo medido fica em ~0.01 nível de 8 bits.
        assert!(
            max_err_levels < 0.05,
            "erro máximo {max_err_levels:.4} níveis 8-bit acima do esperado"
        );
    }

    #[test]
    fn convencao_exposicao_e_stops_lineares() {
        // exposure=0.35 deve ser exatamente rgb * 2^0.35 antes do AgX.
        let rgb = [0.18f32, 0.18, 0.18];
        let with_e = agx_display(rgb, 0.35, AgxLook::None);
        let scale = 2.0f32.powf(0.35);
        let pre = agx_display(
            [rgb[0] * scale, rgb[1] * scale, rgb[2] * scale],
            0.0,
            AgxLook::None,
        );
        for c in 0..3 {
            assert!(
                (with_e[c] - pre[c]).abs() <= 5e-5,
                "canal {c}: {with_e:?} vs {pre:?}"
            );
        }
        // Cinza 0.18 com exposure 0.35 medido no Blender: ~0.51407.
        assert!((with_e[0] - 0.514070).abs() <= 5e-4);
    }

    #[test]
    fn preto_quase_zero_e_branco_quase_um_sem_clip_duro() {
        let black = agx_display([0.0, 0.0, 0.0], DEFAULT_EXPOSURE, AgxLook::None);
        assert!(black.iter().all(|&v| v.abs() <= 1e-4), "preto: {black:?}");

        // A curva tem ombro suave: 1.0, 2.0 e 4.0 não saturam em 1.
        let w1 = agx_display([1.0; 3], DEFAULT_EXPOSURE, AgxLook::None);
        let w2 = agx_display([2.0; 3], DEFAULT_EXPOSURE, AgxLook::None);
        let w4 = agx_display([4.0; 3], DEFAULT_EXPOSURE, AgxLook::None);
        let w16 = agx_display([16.0; 3], DEFAULT_EXPOSURE, AgxLook::None);
        assert!(w1[0] > 0.75 && w1[0] < 0.85, "branco 1.0: {w1:?}");
        assert!(w2[0] > w1[0] && w2[0] < 0.90, "branco 2.0: {w2:?}");
        assert!(w4[0] > w2[0] && w4[0] < 0.97, "branco 4.0: {w4:?}");
        assert!(w16[0] > w4[0] && w16[0] <= 1.0, "branco 16: {w16:?}");
        assert!(w16.iter().all(|&v| v > 0.999), "branco 16: {w16:?}");
        // Nada estoura antes de 16 stops acima do cinza.
        assert!(w4.iter().all(|&v| v < 1.0));
    }

    #[test]
    fn monotonicidade_cinza_e_primarias() {
        let ramp = [
            0.0, 0.0005, 0.001, 0.005, 0.01, 0.02, 0.05, 0.1, 0.18, 0.3, 0.5, 0.7, 1.0, 1.5, 2.0,
            4.0, 8.0, 16.0, 32.0,
        ];
        let mut prev_y = -1.0f32;
        let mut prev = [-1.0f32; 3];
        for &v in &ramp {
            let px = agx_display([v, v, v], DEFAULT_EXPOSURE, AgxLook::None);
            for c in 0..3 {
                assert!(
                    px[c] + 1e-6 >= prev[c],
                    "cinza {v} canal {c}: {px:?} < {prev:?}"
                );
            }
            let y = luma(px);
            assert!(y + 1e-6 >= prev_y, "luma({v}) {y} < {prev_y}");
            prev = px;
            prev_y = y;
        }
        // Rampas por canal (uma primária variando 0..8) também monotônicas.
        for ch in 0..3 {
            let mut prev = [-1.0f32; 3];
            for i in 0..=40 {
                let v = 8.0 * (i as f32 / 40.0);
                let mut rgb = [0.0f32; 3];
                rgb[ch] = v;
                let px = agx_display(rgb, DEFAULT_EXPOSURE, AgxLook::None);
                for c in 0..3 {
                    assert!(
                        px[c] + 1e-5 >= prev[c],
                        "primária {ch} v={v} canal {c}: {px:?} < {prev:?}"
                    );
                }
                prev = px;
            }
        }
    }

    #[test]
    fn determinismo_e_slice_igual_pixel_a_pixel() {
        let (w, h) = (13usize, 7usize);
        let mut seq: Vec<[f32; 3]> = Vec::with_capacity(w * h);
        let mut state = 0x1234_5678u32;
        for i in 0..w * h {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let r = (state >> 8) as f32 / 16_777_216.0;
            let g = ((state >> 16) & 0xff) as f32 / 255.0;
            let b = (i % 17) as f32 / 16.0;
            seq.push([r * 4.0, g, b]);
        }
        let expected: Vec<[f32; 3]> = seq
            .iter()
            .map(|&p| agx_display(p, DEFAULT_EXPOSURE, AgxLook::None))
            .collect();
        let mut par = seq.clone();
        agx_display_slice(&mut par, w, h, DEFAULT_EXPOSURE, AgxLook::None);
        assert_eq!(
            par, expected,
            "slice paralelo deve ser bit-idêntico ao sequencial"
        );

        let again: Vec<[f32; 3]> = seq
            .iter()
            .map(|&p| agx_display(p, DEFAULT_EXPOSURE, AgxLook::None))
            .collect();
        assert_eq!(expected, again, "determinismo bit a bit");
    }

    #[test]
    fn nan_inf_nao_panica_e_sao_saneados() {
        let base = agx_display([0.0, 0.0, 0.0], DEFAULT_EXPOSURE, AgxLook::None);
        assert_eq!(
            agx_display([f32::NAN, 0.0, 0.0], DEFAULT_EXPOSURE, AgxLook::None),
            base
        );
        let inputs = [
            [f32::NAN, f32::NAN, f32::NAN],
            [f32::INFINITY, f32::NEG_INFINITY, 0.0],
            [f32::INFINITY, f32::INFINITY, f32::INFINITY],
            [f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY],
            [f32::MAX, f32::MIN, 1.0],
            [f32::NAN, f32::INFINITY, -1.0],
        ];
        let looks = [
            AgxLook::None,
            AgxLook::BaseContrast,
            AgxLook::MediumLowContrast,
            AgxLook::LowContrast,
            AgxLook::VeryLowContrast,
            AgxLook::MediumHighContrast,
            AgxLook::HighContrast,
            AgxLook::VeryHighContrast,
            AgxLook::Punchy,
        ];
        for rgb in inputs {
            for exp in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1e9, 1e9, 0.35] {
                for look in looks {
                    let px = agx_display(rgb, exp, look);
                    assert!(
                        px.iter().all(|v| v.is_finite()),
                        "{rgb:?} exp={exp} look={look:?}: {px:?}"
                    );
                    assert!(px.iter().all(|&v| (0.0..=1.0).contains(&v)), "{px:?}");
                    let fast = agx_display_fast(rgb, exp, look);
                    assert!(fast.iter().all(|v| v.is_finite()));
                }
            }
        }
        // +Inf tende a branco; -Inf tende a preto.
        let white = agx_display([f32::INFINITY; 3], 0.35, AgxLook::None);
        assert!(white.iter().all(|&v| v > 0.999));
        let black = agx_display([f32::NEG_INFINITY; 3], 0.35, AgxLook::None);
        assert!(black.iter().all(|&v| v <= 1e-4));
    }

    #[test]
    fn looks_contraste_e_punchy_vs_ocio() {
        // O look de contraste coincide com o OCIO em cinzas e cores típicas;
        // em primárias saturadas a diferença (~2 níveis) vem do LUT 37³ de
        // compensação de luminância do espaço AgX Log, não replicado.
        let mut max_mhc = 0.0f32;
        for (name, input, expected) in REF_LOOK_MHC {
            let got = agx_display(*input, DEFAULT_EXPOSURE, AgxLook::MediumHighContrast);
            let err = (0..3)
                .map(|c| (got[c] - expected[c]).abs() * 255.0)
                .fold(0.0f32, f32::max);
            assert!(
                err <= 2.5,
                "MediumHighContrast {name}: erro {err:.3} níveis (got={got:?} ref={expected:?})"
            );
            max_mhc = max_mhc.max(err);
        }
        assert!(max_mhc <= 2.5);

        // Punchy: mesma observação; no azul puro a diferença chega a ~12
        // níveis por causa do LUT 37³ omitido no espaço do look.
        let mut max_punchy = 0.0f32;
        let mut max_punchy_tipico = 0.0f32;
        for (name, input, expected) in REF_LOOK_PUNCHY {
            let got = agx_display(*input, DEFAULT_EXPOSURE, AgxLook::Punchy);
            let err = (0..3)
                .map(|c| (got[c] - expected[c]).abs() * 255.0)
                .fold(0.0f32, f32::max);
            assert!(
                err <= 13.0,
                "Punchy {name}: erro {err:.3} níveis (got={got:?} ref={expected:?})"
            );
            if !matches!(*name, "vermelho" | "verde" | "azul") {
                assert!(
                    err <= 1.5,
                    "Punchy {name}: erro {err:.3} níveis em cor típica (got={got:?} ref={expected:?})"
                );
                max_punchy_tipico = max_punchy_tipico.max(err);
            }
            max_punchy = max_punchy.max(err);
        }
        assert!(max_punchy <= 13.0 && max_punchy_tipico <= 1.5);
        // Os looks de contraste alteram cinza 0.5 na direção esperada.
        let base = agx_display([0.5; 3], DEFAULT_EXPOSURE, AgxLook::None)[0];
        let low = agx_display([0.5; 3], DEFAULT_EXPOSURE, AgxLook::LowContrast)[0];
        let high = agx_display([0.5; 3], DEFAULT_EXPOSURE, AgxLook::HighContrast)[0];
        assert!(
            low < base && base < high,
            "low={low} base={base} high={high}"
        );
    }

    #[test]
    fn look_base_contrast_e_igual_a_none() {
        for (_, input, _) in REF {
            assert_eq!(
                agx_display(*input, DEFAULT_EXPOSURE, AgxLook::None),
                agx_display(*input, DEFAULT_EXPOSURE, AgxLook::BaseContrast)
            );
        }
        assert_eq!(AgxLook::default(), AgxLook::None);
    }

    #[test]
    fn srgb_encode_decode_e_quantizacao() {
        assert_eq!(srgb_encode(0.0), 0.0);
        assert_eq!(srgb_encode(1.0), 1.0);
        assert_eq!(srgb_decode(0.0), 0.0);
        assert_eq!(srgb_decode(1.0), 1.0);
        assert_eq!(srgb_encode(f32::NAN), 0.0);
        assert_eq!(srgb_decode(f32::NAN), 0.0);
        // sRGB 0.18 linear -> 0.461356...
        assert!((srgb_encode(0.18) - 0.461356).abs() < 1e-5);
        // Trecho linear: 0.0031308*12.92 = 0.04045.
        assert!((srgb_encode(0.0031308) - 0.04044994).abs() < 1e-6);
        for i in 0..=255 {
            let v = i as f32 / 255.0;
            let lin = srgb_decode(v);
            let back = srgb_encode(lin);
            assert!((back - v).abs() < 2e-6, "v={v} back={back}");
        }
        assert_eq!(quantize_srgb8([0.0, 1.0, 0.5]), [0, 255, 128]);
        assert_eq!(quantize_srgb16([0.0, 1.0, 0.5]), [0, 65535, 32768]);
        assert_eq!(quantize_srgb8([f32::NAN, -1.0, 2.0]), [0, 0, 255]);
        assert_eq!(quantize_srgb16([f32::NAN, -1.0, 2.0]), [0, 0, 65535]);
    }

    #[test]
    fn fast_path_proximo_do_exato_em_cores_comuns() {
        // O caminho contínuo (sem LUT tetraédrico) difere do exato
        // principalmente em cores muito saturadas/fora de gamut; em cinzas e
        // cores típicas fica a poucos níveis de 8 bits.
        let mut max_levels = 0.0f32;
        for (name, input, _) in REF {
            let exact = agx_display(*input, DEFAULT_EXPOSURE, AgxLook::None);
            let fast = agx_display_fast(*input, DEFAULT_EXPOSURE, AgxLook::None);
            let diff = (0..3)
                .map(|c| (exact[c] - fast[c]).abs() * 255.0)
                .fold(0.0f32, f32::max);
            assert!(
                diff <= 2.5,
                "{name}: fast vs exato {diff:.3} níveis (exact={exact:?} fast={fast:?})"
            );
            max_levels = max_levels.max(diff);
        }
        assert!(max_levels <= 2.5);
    }
}
