//! Tokens de tema, cores e preferências visuais do Techne EDA.
//!
//! Este módulo é Rust puro (sem dependência de egui ou de qualquer backend) e
//! concentra:
//!
//! * [`Rgba`]: cor sRGB de 8 bits por canal com alfa, com helpers de hexadecimal,
//!   composição alfa e mistura;
//! * [`ThemeMode`] e [`Theme`]: paletas claro, escuro e alto contraste com tokens
//!   de cor, espaçamento (escala de 4 px), raios e tamanhos de fonte;
//! * [`Theme::contrast_ratio`] e [`Theme::validate_contrast`]: contraste WCAG 2.x
//!   correto (sRGB linearizado, alfa composto sobre o fundo) e um relatório de
//!   validação;
//! * [`Preferences`]: modo de tema, `reduced_motion` e `zoom` com clamp em
//!   `0.8..=2.0`.
//!
//! # Contraste
//!
//! A razão de contraste segue a definição WCAG 2.x:
//! `(L_claro + 0.05) / (L_escuro + 0.05)`, onde `L` é a luminância relativa
//! calculada a partir dos canais sRGB linearizados. Se a cor de frente tiver
//! alfa, ela é composta sobre o fundo (source-over em sRGB) antes do cálculo; se
//! o próprio fundo tiver alfa, ele é composto sobre preto opaco.
//!
//! Os temas embutidos são validados pelos testes: texto normal exige pelo menos
//! `4.5:1`, alto contraste exige pelo menos `7:1` para todo texto, e elementos
//! não textuais focados (borda de foco e acento) exigem pelo menos `3:1`.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Zoom mínimo permitido da interface (80%).
pub const MIN_ZOOM: f32 = 0.8;
/// Zoom máximo permitido da interface (200%).
pub const MAX_ZOOM: f32 = 2.0;
/// Unidade da escala de espaçamento, em pixels lógicos.
pub const SPACING_UNIT: f32 = 4.0;
/// Contraste mínimo WCAG AA para texto normal.
pub const MIN_CONTRAST_TEXT: f32 = 4.5;
/// Contraste mínimo para texto principal em modo de alto contraste.
pub const MIN_CONTRAST_TEXT_HIGH: f32 = 7.0;
/// Contraste mínimo WCAG para componentes de interface não textuais.
pub const MIN_CONTRAST_NON_TEXT: f32 = 3.0;

/// Cor sRGB de 8 bits por canal, com canal alfa não pré-multiplicado.
///
/// O alfa `255` é totalmente opaco e `0` é totalmente transparente. Todas as
/// operações de composição e mistura trabalham em sRGB (os mesmos valores que
/// aparecem no hexadecimal), e não em espaço linear.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgba {
    /// Canal vermelho (`0..=255`).
    pub r: u8,
    /// Canal verde (`0..=255`).
    pub g: u8,
    /// Canal azul (`0..=255`).
    pub b: u8,
    /// Canal alfa (`0..=255`), não pré-multiplicado.
    pub a: u8,
}

impl Rgba {
    /// Preto opaco.
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    /// Branco opaco.
    pub const WHITE: Self = Self::rgb(255, 255, 255);
    /// Preto totalmente transparente.
    pub const TRANSPARENT: Self = Self::new(0, 0, 0, 0);

    /// Cria uma cor a partir dos quatro canais.
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Cria uma cor opaca (alfa `255`).
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::new(r, g, b, 255)
    }

    /// Cria uma cor opaca a partir de um inteiro `0xRRGGBB`.
    pub const fn from_rgb_u32(hex: u32) -> Self {
        Self::rgb(
            ((hex >> 16) & 0xFF) as u8,
            ((hex >> 8) & 0xFF) as u8,
            (hex & 0xFF) as u8,
        )
    }

    /// Interpreta um hexadecimal CSS-like.
    ///
    /// Aceita `#RGB`, `#RGBA`, `#RRGGBB` e `#RRGGBBAA`, com ou sem `#` inicial,
    /// ignorando espaços nas extremidades. As formas curtas expandem cada dígito
    /// (`f` vira `ff`). Retorna `None` para tamanho inválido ou caracteres que
    /// não sejam hexadecimais.
    pub fn from_hex(input: &str) -> Option<Self> {
        let trimmed = input.trim();
        let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
        if !hex.is_ascii() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let expand = |s: &str| -> Option<Vec<u8>> {
            s.as_bytes()
                .iter()
                .map(|b| {
                    let digit = (*b as char).to_digit(16)?;
                    Some((digit * 17) as u8)
                })
                .collect()
        };
        let channels: Vec<u8> = match hex.len() {
            3 | 4 => expand(hex)?,
            6 | 8 => {
                let mut out = Vec::with_capacity(hex.len() / 2);
                let bytes = hex.as_bytes();
                let mut i = 0;
                while i < bytes.len() {
                    let hi = (bytes[i] as char).to_digit(16)? as u8;
                    let lo = (bytes[i + 1] as char).to_digit(16)? as u8;
                    out.push((hi << 4) | lo);
                    i += 2;
                }
                out
            }
            _ => return None,
        };
        match channels.as_slice() {
            [r, g, b] => Some(Self::rgb(*r, *g, *b)),
            [r, g, b, a] => Some(Self::new(*r, *g, *b, *a)),
            _ => None,
        }
    }

    /// Formata como `#RRGGBB` (opaco) ou `#RRGGBBAA` (com alfa).
    pub fn to_hex(self) -> String {
        if self.a == 255 {
            format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
        } else {
            format!("#{:02X}{:02X}{:02X}{:02X}", self.r, self.g, self.b, self.a)
        }
    }

    /// Retorna a mesma cor com outro alfa.
    pub const fn with_alpha(self, a: u8) -> Self {
        Self::new(self.r, self.g, self.b, a)
    }

    /// Retorna a mesma cor totalmente opaca.
    pub const fn opaque(self) -> Self {
        self.with_alpha(255)
    }

    /// Compõe `self` (fonte) sobre `bg` (fundo) com source-over em sRGB.
    ///
    /// Retorna a cor resultante não pré-multiplicada. Se `self` for opaco,
    /// retorna `self`; se for totalmente transparente, retorna `bg`.
    pub fn composite_over(self, bg: Self) -> Self {
        if self.a == 255 {
            return self;
        }
        if self.a == 0 {
            return bg;
        }
        let fa = self.a as f32 / 255.0;
        let ba = bg.a as f32 / 255.0;
        let out_a = fa + ba * (1.0 - fa);
        if out_a <= f32::EPSILON {
            return Self::TRANSPARENT;
        }
        let channel = |fg: u8, back: u8| -> u8 {
            let value = (fg as f32 * fa + back as f32 * ba * (1.0 - fa)) / out_a;
            value.round().clamp(0.0, 255.0) as u8
        };
        Self::new(
            channel(self.r, bg.r),
            channel(self.g, bg.g),
            channel(self.b, bg.b),
            (out_a * 255.0).round().clamp(0.0, 255.0) as u8,
        )
    }

    /// Interpola linearmente entre `self` (`t = 0.0`) e `other` (`t = 1.0`).
    ///
    /// `t` é limitado a `0.0..=1.0`; valores não finitos são tratados como
    /// `0.0`. A mistura ocorre canal a canal em sRGB, com arredondamento.
    pub fn blend(self, other: Self, t: f32) -> Self {
        let t = if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let mix = |a: u8, b: u8| -> u8 {
            (a as f32 + (b as f32 - a as f32) * t)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        Self::new(
            mix(self.r, other.r),
            mix(self.g, other.g),
            mix(self.b, other.b),
            mix(self.a, other.a),
        )
    }

    /// Luminância relativa WCAG 2.x dos canais RGB (ignora o alfa).
    ///
    /// Para medir uma cor translúcida como ela aparece, componha-a sobre o
    /// fundo com [`Rgba::composite_over`] antes (ou use
    /// [`Theme::contrast_ratio`], que faz isso automaticamente).
    pub fn relative_luminance(self) -> f32 {
        let linear = |channel: u8| -> f32 {
            let c = channel as f32 / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)
    }
}

impl fmt::Display for Rgba {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

/// Modos de tema suportados pelo Techne EDA.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    /// Tema claro (fundos claros, texto escuro).
    Light,
    /// Tema escuro (padrão para EDA).
    #[default]
    Dark,
    /// Alto contraste (preto puro, texto branco e acentos amarelo/ciano).
    HighContrast,
}

impl ThemeMode {
    /// Todos os modos, em ordem determinística.
    pub const ALL: [Self; 3] = [Self::Light, Self::Dark, Self::HighContrast];

    /// Nome canônico curto, em inglês, estável para serialização e logs.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::HighContrast => "high_contrast",
        }
    }

    /// Indica se o modo usa fundos escuros (escuro ou alto contraste).
    pub const fn is_dark(self) -> bool {
        matches!(self, Self::Dark | Self::HighContrast)
    }

    /// Indica se é o modo de alto contraste.
    pub const fn is_high_contrast(self) -> bool {
        matches!(self, Self::HighContrast)
    }

    /// Limite mínimo de contraste para texto neste modo.
    pub const fn text_contrast_minimum(self) -> f32 {
        if self.is_high_contrast() {
            MIN_CONTRAST_TEXT_HIGH
        } else {
            MIN_CONTRAST_TEXT
        }
    }
}

impl fmt::Display for ThemeMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Escala de espaçamento baseada em múltiplos de 4 px.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spacing {
    /// Unidade base da escala (4 px).
    pub unit: f32,
    /// Extra pequeno: 4 px.
    pub xs: f32,
    /// Pequeno: 8 px.
    pub sm: f32,
    /// Médio: 12 px.
    pub md: f32,
    /// Grande: 16 px.
    pub lg: f32,
    /// Extra grande: 24 px.
    pub xl: f32,
    /// Máximo: 32 px.
    pub xxl: f32,
}

impl Spacing {
    /// Escala padrão de 4 px.
    pub const fn scale4() -> Self {
        let u = SPACING_UNIT;
        Self {
            unit: u,
            xs: u,
            sm: u * 2.0,
            md: u * 3.0,
            lg: u * 4.0,
            xl: u * 6.0,
            xxl: u * 8.0,
        }
    }

    /// Retorna `steps` unidades da escala (por exemplo, `steps(3) == 12.0`).
    pub fn steps(&self, steps: u8) -> f32 {
        self.unit * steps as f32
    }
}

impl Default for Spacing {
    fn default() -> Self {
        Self::scale4()
    }
}

/// Raios de canto dos componentes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Radii {
    /// Cantos pequenos (chips, indicadores).
    pub sm: f32,
    /// Cantos médios (botões, campos).
    pub md: f32,
    /// Cantos grandes (painéis, diálogos).
    pub lg: f32,
    /// Formato de pílula.
    pub pill: f32,
}

impl Default for Radii {
    fn default() -> Self {
        Self {
            sm: 2.0,
            md: 4.0,
            lg: 8.0,
            pill: 999.0,
        }
    }
}

/// Tamanhos de fonte (em pontos lógicos).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FontSizes {
    /// Texto auxiliar/legendas.
    pub small: f32,
    /// Texto de corpo padrão.
    pub body: f32,
    /// Títulos de seção e cabeçalhos.
    pub heading: f32,
    /// Texto monoespaçado (código, console, rede).
    pub mono: f32,
}

impl Default for FontSizes {
    fn default() -> Self {
        Self {
            small: 11.0,
            body: 13.0,
            heading: 18.0,
            mono: 12.5,
        }
    }
}

/// Conjunto completo de tokens visuais de um tema.
///
/// Use [`Theme::for_mode`] para obter as paletas embutidas e validadas. Os
/// campos são públicos para permitir ajustes finos (por exemplo, preferências
/// do usuário), e [`Theme::validate_contrast`] verifica se o resultado continua
/// acessível.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// Modo ao qual este tema corresponde.
    pub mode: ThemeMode,
    /// Fundo geral da janela.
    pub background: Rgba,
    /// Fundo de painéis dockados.
    pub panel: Rgba,
    /// Fundo de superfícies elevadas (cartões, campos, abas inativas).
    pub surface: Rgba,
    /// Superfície em estado hover.
    pub surface_hover: Rgba,
    /// Superfície em estado pressionado/selecionado.
    pub surface_active: Rgba,
    /// Borda padrão de painéis e controles.
    pub border: Rgba,
    /// Borda de foco de teclado.
    pub border_focus: Rgba,
    /// Texto principal.
    pub text: Rgba,
    /// Texto secundário/auxiliar.
    pub text_muted: Rgba,
    /// Cor de destaque (fundo de botões primários).
    pub accent: Rgba,
    /// Cor de destaque em hover.
    pub accent_hover: Rgba,
    /// Texto e ícones sobre `accent`/`accent_hover`.
    pub accent_text: Rgba,
    /// Cor de erro/danger.
    pub danger: Rgba,
    /// Cor de aviso/warning.
    pub warning: Rgba,
    /// Cor de sucesso.
    pub success: Rgba,
    /// Fundo de seleção (linhas, texto selecionado).
    pub selection: Rgba,
    /// Texto sobre `selection`.
    pub selection_text: Rgba,
    /// Linhas de grade menores do canvas.
    pub grid: Rgba,
    /// Linhas de grade principais do canvas.
    pub grid_major: Rgba,
    /// Overlay/scrim para modais e diálogos.
    pub scrim: Rgba,
    /// Fundo do canvas de desenho.
    pub canvas_bg: Rgba,
    /// Escala de espaçamento.
    pub spacing: Spacing,
    /// Raios de canto.
    pub radii: Radii,
    /// Tamanhos de fonte.
    pub fonts: FontSizes,
}

impl Theme {
    /// Retorna o tema embutido para o modo informado.
    ///
    /// As paletas são fixas e determinísticas:
    ///
    /// * **Claro**: fundos `#F4F5F7`/`#FFFFFF`, texto `#14181F`, acento `#1D4ED8`.
    /// * **Escuro**: fundos `#101216`/`#171A20`, texto `#F2F5F9`, acento `#2B5FD9`.
    /// * **Alto contraste**: fundo `#000000`, texto `#FFFFFF`, acento `#FFFF00`
    ///   com texto preto e foco ciano `#00E5FF`.
    pub fn for_mode(mode: ThemeMode) -> Self {
        let (colors, radii) = match mode {
            ThemeMode::Light => (
                [
                    Rgba::rgb(244, 245, 247),   // background
                    Rgba::rgb(255, 255, 255),   // panel
                    Rgba::rgb(236, 239, 243),   // surface
                    Rgba::rgb(226, 230, 236),   // surface_hover
                    Rgba::rgb(214, 220, 229),   // surface_active
                    Rgba::rgb(195, 201, 210),   // border
                    Rgba::rgb(26, 86, 219),     // border_focus
                    Rgba::rgb(20, 24, 31),      // text
                    Rgba::rgb(75, 85, 99),      // text_muted
                    Rgba::rgb(29, 78, 216),     // accent
                    Rgba::rgb(30, 64, 175),     // accent_hover
                    Rgba::rgb(255, 255, 255),   // accent_text
                    Rgba::rgb(185, 28, 28),     // danger
                    Rgba::rgb(146, 64, 14),     // warning
                    Rgba::rgb(22, 101, 52),     // success
                    Rgba::rgb(204, 224, 255),   // selection
                    Rgba::rgb(11, 31, 75),      // selection_text
                    Rgba::rgb(213, 218, 226),   // grid
                    Rgba::rgb(170, 179, 192),   // grid_major
                    Rgba::new(15, 23, 42, 115), // scrim
                    Rgba::rgb(251, 251, 252),   // canvas_bg
                ],
                Radii::default(),
            ),
            ThemeMode::Dark => (
                [
                    Rgba::rgb(16, 18, 22),    // background
                    Rgba::rgb(23, 26, 32),    // panel
                    Rgba::rgb(31, 36, 44),    // surface
                    Rgba::rgb(42, 49, 60),    // surface_hover
                    Rgba::rgb(52, 61, 75),    // surface_active
                    Rgba::rgb(57, 66, 79),    // border
                    Rgba::rgb(138, 180, 255), // border_focus
                    Rgba::rgb(242, 245, 249), // text
                    Rgba::rgb(176, 186, 200), // text_muted
                    Rgba::rgb(43, 95, 217),   // accent
                    Rgba::rgb(47, 99, 220),   // accent_hover
                    Rgba::rgb(255, 255, 255), // accent_text
                    Rgba::rgb(255, 122, 122), // danger
                    Rgba::rgb(255, 183, 77),  // warning
                    Rgba::rgb(74, 222, 128),  // success
                    Rgba::rgb(35, 78, 143),   // selection
                    Rgba::rgb(245, 249, 255), // selection_text
                    Rgba::rgb(42, 48, 58),    // grid
                    Rgba::rgb(61, 70, 84),    // grid_major
                    Rgba::new(0, 0, 0, 166),  // scrim
                    Rgba::rgb(12, 14, 18),    // canvas_bg
                ],
                Radii::default(),
            ),
            ThemeMode::HighContrast => (
                [
                    Rgba::rgb(0, 0, 0),       // background
                    Rgba::rgb(10, 10, 10),    // panel
                    Rgba::rgb(20, 20, 20),    // surface
                    Rgba::rgb(34, 34, 34),    // surface_hover
                    Rgba::rgb(46, 46, 46),    // surface_active
                    Rgba::rgb(191, 191, 191), // border
                    Rgba::rgb(0, 229, 255),   // border_focus
                    Rgba::rgb(255, 255, 255), // text
                    Rgba::rgb(224, 224, 224), // text_muted
                    Rgba::rgb(255, 255, 0),   // accent
                    Rgba::rgb(255, 230, 0),   // accent_hover
                    Rgba::rgb(0, 0, 0),       // accent_text
                    Rgba::rgb(255, 107, 107), // danger
                    Rgba::rgb(255, 209, 102), // warning
                    Rgba::rgb(124, 255, 155), // success
                    Rgba::rgb(255, 212, 0),   // selection
                    Rgba::rgb(0, 0, 0),       // selection_text
                    Rgba::rgb(158, 158, 158), // grid
                    Rgba::rgb(224, 224, 224), // grid_major
                    Rgba::new(0, 0, 0, 204),  // scrim
                    Rgba::rgb(0, 0, 0),       // canvas_bg
                ],
                Radii::default(),
            ),
        };
        let [background, panel, surface, surface_hover, surface_active, border, border_focus, text, text_muted, accent, accent_hover, accent_text, danger, warning, success, selection, selection_text, grid, grid_major, scrim, canvas_bg] =
            colors;
        Self {
            mode,
            background,
            panel,
            surface,
            surface_hover,
            surface_active,
            border,
            border_focus,
            text,
            text_muted,
            accent,
            accent_hover,
            accent_text,
            danger,
            warning,
            success,
            selection,
            selection_text,
            grid,
            grid_major,
            scrim,
            canvas_bg,
            spacing: Spacing::default(),
            radii,
            fonts: FontSizes::default(),
        }
    }

    /// Overlay/scrim para modais (alias de [`Theme::scrim`]).
    pub const fn overlay(&self) -> Rgba {
        self.scrim
    }

    /// Mistura duas cores em sRGB (atalho para [`Rgba::blend`]).
    pub fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
        a.blend(b, t)
    }

    /// Razão de contraste WCAG 2.x entre `fg` e `bg`.
    ///
    /// O alfa de `fg` é composto sobre `bg`; o alfa de `bg` é composto sobre
    /// preto opaco. O resultado fica em `1.0..=21.0` (1 = mesma cor, 21 =
    /// preto contra branco).
    pub fn contrast_ratio(fg: Rgba, bg: Rgba) -> f32 {
        let bg_opaque = if bg.a == 255 {
            bg
        } else {
            bg.composite_over(Rgba::BLACK)
        };
        let fg_visible = fg.composite_over(bg_opaque);
        let l1 = fg_visible.relative_luminance();
        let l2 = bg_opaque.relative_luminance();
        let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }

    /// Valida o contraste dos tokens do tema e devolve um relatório detalhado.
    ///
    /// Verificações feitas:
    ///
    /// * texto principal sobre `background`, `panel`, `surface`, `surface_hover`
    ///   e `canvas_bg` (mínimo `4.5:1`, ou `7:1` em alto contraste);
    /// * texto secundário sobre os mesmos fundos (mesmo mínimo do modo);
    /// * texto de botão (`accent_text`) sobre `accent` e `accent_hover`;
    /// * texto de seleção (`selection_text`) sobre `selection`;
    /// * cores de estado (`danger`, `warning`, `success`) sobre `panel`;
    /// * componentes não textuais: `border_focus` e `accent` sobre `panel`
    ///   (mínimo `3:1`).
    ///
    /// O relatório nunca entra em pânico; use [`ContrastReport::is_ok`] ou
    /// [`ContrastReport::errors`] para decidir o que fazer com falhas.
    pub fn validate_contrast(&self) -> ContrastReport {
        let text_min = self.mode.text_contrast_minimum();
        let mut report = ContrastReport {
            mode: self.mode,
            checks: Vec::new(),
        };

        let mut push = |name: &'static str, fg: Rgba, bg: Rgba, minimum: f32| {
            let ratio = Self::contrast_ratio(fg, bg);
            report.checks.push(ContrastCheck {
                name,
                foreground: fg,
                background: bg,
                ratio,
                minimum,
                passed: ratio + f32::EPSILON >= minimum,
            });
        };

        push(
            "texto principal sobre fundo",
            self.text,
            self.background,
            text_min,
        );
        push(
            "texto principal sobre painel",
            self.text,
            self.panel,
            text_min,
        );
        push(
            "texto principal sobre superfície",
            self.text,
            self.surface,
            text_min,
        );
        push(
            "texto principal sobre superfície hover",
            self.text,
            self.surface_hover,
            text_min,
        );
        push(
            "texto principal sobre canvas",
            self.text,
            self.canvas_bg,
            text_min,
        );

        push(
            "texto secundário sobre fundo",
            self.text_muted,
            self.background,
            text_min,
        );
        push(
            "texto secundário sobre painel",
            self.text_muted,
            self.panel,
            text_min,
        );
        push(
            "texto secundário sobre superfície",
            self.text_muted,
            self.surface,
            text_min,
        );
        push(
            "texto secundário sobre canvas",
            self.text_muted,
            self.canvas_bg,
            text_min,
        );

        push(
            "texto de botão sobre acento",
            self.accent_text,
            self.accent,
            text_min,
        );
        push(
            "texto de botão sobre acento (hover)",
            self.accent_text,
            self.accent_hover,
            text_min,
        );
        push(
            "texto de seleção sobre seleção",
            self.selection_text,
            self.selection,
            text_min,
        );

        let status_min = if self.mode.is_high_contrast() {
            MIN_CONTRAST_TEXT_HIGH
        } else {
            MIN_CONTRAST_TEXT
        };
        push("perigo sobre painel", self.danger, self.panel, status_min);
        push("aviso sobre painel", self.warning, self.panel, status_min);
        push("sucesso sobre painel", self.success, self.panel, status_min);

        push(
            "foco sobre painel",
            self.border_focus,
            self.panel,
            MIN_CONTRAST_NON_TEXT,
        );
        push(
            "acento sobre painel",
            self.accent,
            self.panel,
            MIN_CONTRAST_NON_TEXT,
        );

        report
    }
}

/// Resultado de uma verificação individual de contraste.
#[derive(Clone, Debug, PartialEq)]
pub struct ContrastCheck {
    /// Nome legível do par avaliado (em português).
    pub name: &'static str,
    /// Cor de frente.
    pub foreground: Rgba,
    /// Cor de fundo.
    pub background: Rgba,
    /// Razão de contraste medida.
    pub ratio: f32,
    /// Razão mínima exigida.
    pub minimum: f32,
    /// Se a razão atingiu o mínimo.
    pub passed: bool,
}

impl ContrastCheck {
    /// Margem acima do mínimo (negativa quando falha).
    pub fn margin(&self) -> f32 {
        self.ratio - self.minimum
    }
}

/// Relatório de validação de contraste de um [`Theme`].
#[derive(Clone, Debug, PartialEq)]
pub struct ContrastReport {
    /// Modo avaliado.
    pub mode: ThemeMode,
    /// Verificações na ordem determinística de [`Theme::validate_contrast`].
    pub checks: Vec<ContrastCheck>,
}

impl ContrastReport {
    /// `true` quando todas as verificações passaram.
    pub fn is_ok(&self) -> bool {
        self.checks.iter().all(|c| c.passed)
    }

    /// Verificações que falharam.
    pub fn failures(&self) -> Vec<&ContrastCheck> {
        self.checks.iter().filter(|c| !c.passed).collect()
    }

    /// Mensagens de erro em português para cada verificação que falhou.
    ///
    /// Vetor vazio quando o tema é aprovado.
    pub fn errors(&self) -> Vec<String> {
        self.failures()
            .into_iter()
            .map(|c| {
                format!(
                    "{}: contraste {:.2}:1 abaixo do mínimo {:.2}:1",
                    c.name, c.ratio, c.minimum
                )
            })
            .collect()
    }

    /// Menor razão de contraste observada entre as verificações.
    pub fn min_ratio(&self) -> Option<f32> {
        self.checks
            .iter()
            .map(|c| c.ratio)
            .fold(None, |acc: Option<f32>, ratio| {
                Some(match acc {
                    Some(current) => current.min(ratio),
                    None => ratio,
                })
            })
    }

    /// Busca uma verificação pelo nome exato.
    pub fn check_named(&self, name: &str) -> Option<&ContrastCheck> {
        self.checks.iter().find(|c| c.name == name)
    }
}

impl fmt::Display for ContrastReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let total = self.checks.len();
        let failed = self.failures().len();
        if failed == 0 {
            write!(f, "tema {}: {total} verificações aprovadas", self.mode)
        } else {
            write!(
                f,
                "tema {}: {failed} de {total} verificações falharam",
                self.mode
            )
        }
    }
}

/// Limita o zoom ao intervalo [`MIN_ZOOM`]..=[`MAX_ZOOM`].
///
/// Valores não finitos (NaN, infinito) viram `1.0`.
pub fn clamp_zoom(zoom: f32) -> f32 {
    if zoom.is_finite() {
        zoom.clamp(MIN_ZOOM, MAX_ZOOM)
    } else {
        1.0
    }
}

/// Preferências de apresentação do usuário.
///
/// Mantém o modo de tema, a preferência de movimento reduzido e o zoom. O zoom
/// é limitado a `0.8..=2.0` quando definido pela API ([`Preferences::new`],
/// [`Preferences::set_zoom`], [`Preferences::with_zoom`]) ou lido via
/// [`Preferences::clamped_zoom`]; um valor fora do intervalo vindo de JSON é
/// acomodado por `clamped_zoom` sem entrar em pânico.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// Modo de tema selecionado.
    pub theme_mode: ThemeMode,
    /// Reduz animações/transições (o adaptador egui zera `animation_time`).
    pub reduced_motion: bool,
    /// Zoom da interface, em `0.8..=2.0`.
    pub zoom: f32,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme_mode: ThemeMode::Dark,
            reduced_motion: false,
            zoom: 1.0,
        }
    }
}

impl Preferences {
    /// Cria preferências com zoom limitado.
    pub fn new(theme_mode: ThemeMode, reduced_motion: bool, zoom: f32) -> Self {
        Self {
            theme_mode,
            reduced_motion,
            zoom: clamp_zoom(zoom),
        }
    }

    /// Define o zoom com clamp imediato.
    pub fn set_zoom(&mut self, zoom: f32) {
        self.zoom = clamp_zoom(zoom);
    }

    /// Retorna o zoom já limitado a `0.8..=2.0`.
    pub fn clamped_zoom(&self) -> f32 {
        clamp_zoom(self.zoom)
    }

    /// Aplica o zoom a uma dimensão lógica.
    pub fn scale(&self, value: f32) -> f32 {
        value * self.clamped_zoom()
    }

    /// Construtor fluente para o zoom (com clamp).
    pub fn with_zoom(mut self, zoom: f32) -> Self {
        self.set_zoom(zoom);
        self
    }

    /// Construtor fluente para `reduced_motion`.
    pub fn with_reduced_motion(mut self, reduced_motion: bool) -> Self {
        self.reduced_motion = reduced_motion;
        self
    }

    /// Construtor fluente para o modo de tema.
    pub fn with_theme_mode(mut self, mode: ThemeMode) -> Self {
        self.theme_mode = mode;
        self
    }

    /// Tema correspondente ao modo selecionado.
    pub fn theme(&self) -> Theme {
        Theme::for_mode(self.theme_mode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f32, b: f32, eps: f32) {
        assert!((a - b).abs() <= eps, "esperado {b}, obtido {a}");
    }

    #[test]
    fn rgba_hex_roundtrip_and_variants() {
        let c = Rgba::from_hex("#1D4ED8").expect("hex válido");
        assert_eq!(c, Rgba::rgb(29, 78, 216));
        assert_eq!(c.to_hex(), "#1D4ED8");

        // Sem '#', minúsculas e forma curta.
        assert_eq!(
            Rgba::from_hex("abc").expect("curto"),
            Rgba::rgb(0xAA, 0xBB, 0xCC)
        );
        assert_eq!(
            Rgba::from_hex("#f0a").expect("curto"),
            Rgba::rgb(255, 0, 170)
        );
        assert_eq!(
            Rgba::from_hex("#1234").expect("curto com alfa"),
            Rgba::new(0x11, 0x22, 0x33, 0x44)
        );
        let translucent = Rgba::from_hex("#0F172A73").expect("hex com alfa");
        assert_eq!(translucent, Rgba::new(15, 23, 42, 115));
        assert_eq!(translucent.to_hex(), "#0F172A73");
        assert_eq!(
            Rgba::from_hex(&translucent.to_hex()).expect("roundtrip"),
            translucent
        );

        // Inválidos.
        assert!(Rgba::from_hex("").is_none());
        assert!(Rgba::from_hex("#12").is_none());
        assert!(Rgba::from_hex("#12345").is_none());
        assert!(Rgba::from_hex("#GGGGGG").is_none());
        assert!(Rgba::from_hex("rgb(1,2,3)").is_none());

        assert_eq!(Rgba::from_rgb_u32(0x112233), Rgba::rgb(17, 34, 51));
        assert_eq!(Rgba::rgb(1, 2, 3).with_alpha(7).a, 7);
        assert_eq!(Rgba::new(1, 2, 3, 7).opaque(), Rgba::rgb(1, 2, 3));
    }

    #[test]
    fn rgba_blend_and_composite() {
        assert_eq!(Rgba::BLACK.blend(Rgba::WHITE, 0.0), Rgba::BLACK);
        assert_eq!(Rgba::BLACK.blend(Rgba::WHITE, 1.0), Rgba::WHITE);
        assert_eq!(
            Rgba::rgb(255, 0, 0).blend(Rgba::rgb(0, 0, 255), 0.5),
            Rgba::rgb(128, 0, 128)
        );
        // Clamp de t e tratamento de não finitos.
        assert_eq!(Rgba::BLACK.blend(Rgba::WHITE, 5.0), Rgba::WHITE);
        assert_eq!(Rgba::BLACK.blend(Rgba::WHITE, -2.0), Rgba::BLACK);
        assert_eq!(Rgba::BLACK.blend(Rgba::WHITE, f32::NAN), Rgba::BLACK);

        // Source-over: preto com alfa 128/255 sobre branco -> 127 por canal
        // (255 * (1 - 128/255) = 127 exatos).
        let half = Rgba::new(0, 0, 0, 128).composite_over(Rgba::WHITE);
        assert_eq!(half, Rgba::rgb(127, 127, 127));
        assert_eq!(
            Rgba::rgb(10, 20, 30).composite_over(Rgba::WHITE),
            Rgba::rgb(10, 20, 30)
        );
        assert_eq!(Rgba::TRANSPARENT.composite_over(Rgba::WHITE), Rgba::WHITE);
        assert_eq!(
            Rgba::TRANSPARENT.composite_over(Rgba::TRANSPARENT),
            Rgba::TRANSPARENT
        );
        // Translúcido sobre translúcido produz alfa combinado.
        let combined = Rgba::new(255, 0, 0, 128).composite_over(Rgba::new(0, 0, 255, 128));
        assert_eq!(combined.a, 192);
        assert_eq!(combined.r, 170);
        assert_eq!(combined.b, 85);
    }

    #[test]
    fn wcag_contrast_known_values() {
        approx(Theme::contrast_ratio(Rgba::BLACK, Rgba::WHITE), 21.0, 0.001);
        approx(Theme::contrast_ratio(Rgba::WHITE, Rgba::BLACK), 21.0, 0.001);
        approx(
            Theme::contrast_ratio(Rgba::rgb(100, 100, 100), Rgba::rgb(100, 100, 100)),
            1.0,
            0.001,
        );
        // #777777 sobre branco é o caso clássico logo abaixo de 4.5.
        let gray = Rgba::from_hex("#777777").expect("hex");
        let ratio = Theme::contrast_ratio(gray, Rgba::WHITE);
        approx(ratio, 4.478, 0.01);
        assert!(ratio < MIN_CONTRAST_TEXT);
        // Simetria.
        approx(
            Theme::contrast_ratio(gray, Rgba::WHITE),
            Theme::contrast_ratio(Rgba::WHITE, gray),
            0.0001,
        );
    }

    #[test]
    fn wcag_contrast_handles_alpha_composition() {
        let fg_alpha = Rgba::new(0, 0, 0, 128);
        let composited = fg_alpha.composite_over(Rgba::WHITE);
        approx(
            Theme::contrast_ratio(fg_alpha, Rgba::WHITE),
            Theme::contrast_ratio(composited, Rgba::WHITE),
            0.0001,
        );
        // Totalmente transparente tem contraste 1 contra qualquer fundo.
        approx(
            Theme::contrast_ratio(Rgba::TRANSPARENT, Rgba::WHITE),
            1.0,
            0.0001,
        );
        // Fundo translúcido é composto sobre preto antes do cálculo.
        let bg_alpha = Rgba::new(255, 255, 255, 128);
        let bg_on_black = bg_alpha.composite_over(Rgba::BLACK);
        approx(
            Theme::contrast_ratio(Rgba::WHITE, bg_alpha),
            Theme::contrast_ratio(Rgba::WHITE, bg_on_black),
            0.0001,
        );
    }

    #[test]
    fn all_builtin_themes_pass_contrast_validation() {
        for mode in ThemeMode::ALL {
            let theme = Theme::for_mode(mode);
            let report = theme.validate_contrast();
            assert!(report.is_ok(), "tema {mode} falhou: {:?}", report.errors());
            assert!(report.errors().is_empty());
            assert!(report.failures().is_empty());
            assert!(report.checks.len() >= 15);
            assert!(report.min_ratio().expect("razão mínima") >= 3.0);
            assert_eq!(report.mode, mode);
            assert!(report.to_string().contains("aprovadas"));
        }
    }

    #[test]
    fn high_contrast_requires_seven_to_one_on_primary_text() {
        let hc = Theme::for_mode(ThemeMode::HighContrast);
        assert_eq!(hc.mode, ThemeMode::HighContrast);
        assert!(hc.mode.is_dark());
        assert!(hc.mode.is_high_contrast());
        let report = hc.validate_contrast();
        for check in report
            .checks
            .iter()
            .filter(|c| c.name.starts_with("texto principal"))
        {
            assert!(check.minimum >= MIN_CONTRAST_TEXT_HIGH);
            assert!(check.ratio >= 7.0, "{}: {}", check.name, check.ratio);
        }
        // Acento amarelo com texto preto e foco ciano.
        assert_eq!(hc.accent, Rgba::from_hex("#FFFF00").expect("hex"));
        assert_eq!(hc.accent_text, Rgba::BLACK);
        assert_eq!(hc.border_focus, Rgba::from_hex("#00E5FF").expect("hex"));
        assert_eq!(hc.background, Rgba::BLACK);
        assert_eq!(hc.text, Rgba::WHITE);
    }

    #[test]
    fn light_and_dark_use_4_5_minimum() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let report = Theme::for_mode(mode).validate_contrast();
            for check in report.checks.iter().filter(|c| c.name.starts_with("texto")) {
                approx(check.minimum, MIN_CONTRAST_TEXT, 0.0001);
                assert!(check.ratio >= 4.5, "{}: {}", check.name, check.ratio);
            }
        }
    }

    #[test]
    fn invalid_theme_reports_contrast_errors() {
        let mut theme = Theme::for_mode(ThemeMode::Dark);
        theme.text = theme.panel.blend(theme.text, 0.08);
        theme.text_muted = theme.background;
        let report = theme.validate_contrast();
        assert!(!report.is_ok());
        let errors = report.errors();
        assert!(errors.len() >= 6, "erros: {errors:?}");
        assert!(errors
            .iter()
            .any(|e| e.contains("texto principal sobre painel")));
        assert!(errors
            .iter()
            .any(|e| e.contains("texto secundário sobre fundo")));
        assert!(report.to_string().contains("falharam"));

        // Verificação individual: margem negativa quando falha.
        let failed = report.failures();
        assert!(failed.iter().any(|c| c.margin() < 0.0));
        let named = report
            .check_named("texto principal sobre fundo")
            .expect("verificação nomeada");
        assert!(!named.passed);
        assert!(report.check_named("não existe").is_none());
    }

    #[test]
    fn theme_modes_are_distinct_and_default_is_dark() {
        assert_eq!(ThemeMode::default(), ThemeMode::Dark);
        let light = Theme::for_mode(ThemeMode::Light);
        let dark = Theme::for_mode(ThemeMode::Dark);
        let hc = Theme::for_mode(ThemeMode::HighContrast);

        assert_ne!(light, dark);
        assert_ne!(dark, hc);
        assert_ne!(light, hc);
        assert!(!light.mode.is_dark());
        assert!(dark.mode.is_dark());
        assert!(light.background.relative_luminance() > dark.background.relative_luminance());
        // Tokens de layout são compartilhados entre temas.
        assert_eq!(light.spacing, dark.spacing);
        assert_eq!(light.radii, hc.radii);
        assert_eq!(light.fonts, dark.fonts);
        assert_eq!(light.overlay(), light.scrim);
        assert_eq!(
            Theme::mix(Rgba::BLACK, Rgba::WHITE, 0.5),
            Rgba::rgb(128, 128, 128)
        );
    }

    #[test]
    fn spacing_scale_is_multiples_of_four() {
        let spacing = Spacing::scale4();
        assert_eq!(spacing.unit, 4.0);
        for value in [
            spacing.xs,
            spacing.sm,
            spacing.md,
            spacing.lg,
            spacing.xl,
            spacing.xxl,
        ] {
            assert_eq!(value % 4.0, 0.0);
        }
        assert_eq!(spacing.xs, 4.0);
        assert_eq!(spacing.sm, 8.0);
        assert_eq!(spacing.md, 12.0);
        assert_eq!(spacing.lg, 16.0);
        assert_eq!(spacing.steps(6), 24.0);
        assert_eq!(Spacing::default(), spacing);
    }

    #[test]
    fn theme_mode_names_and_serialization() {
        assert_eq!(ThemeMode::Light.name(), "light");
        assert_eq!(ThemeMode::Dark.name(), "dark");
        assert_eq!(ThemeMode::HighContrast.name(), "high_contrast");
        assert_eq!(ThemeMode::HighContrast.to_string(), "high_contrast");
        let json = serde_json::to_string(&ThemeMode::HighContrast).expect("serializa");
        assert_eq!(json, "\"high_contrast\"");
        let back: ThemeMode = serde_json::from_str(&json).expect("desserializa");
        assert_eq!(back, ThemeMode::HighContrast);
        assert_eq!(ThemeMode::Light.text_contrast_minimum(), 4.5);
        assert_eq!(ThemeMode::HighContrast.text_contrast_minimum(), 7.0);
    }

    #[test]
    fn preferences_zoom_is_clamped() {
        assert_eq!(clamp_zoom(0.1), MIN_ZOOM);
        assert_eq!(clamp_zoom(0.8), 0.8);
        assert_eq!(clamp_zoom(1.5), 1.5);
        assert_eq!(clamp_zoom(2.0), 2.0);
        assert_eq!(clamp_zoom(9.0), MAX_ZOOM);
        assert_eq!(clamp_zoom(f32::NAN), 1.0);
        assert_eq!(clamp_zoom(f32::INFINITY), 1.0);
        assert_eq!(clamp_zoom(f32::NEG_INFINITY), 1.0);

        let mut prefs = Preferences::default();
        assert_eq!(prefs.theme_mode, ThemeMode::Dark);
        assert!(!prefs.reduced_motion);
        assert_eq!(prefs.zoom, 1.0);
        prefs.set_zoom(0.2);
        assert_eq!(prefs.zoom, 0.8);
        assert_eq!(prefs.clamped_zoom(), 0.8);
        assert_eq!(prefs.scale(100.0), 80.0);
        prefs.set_zoom(4.0);
        assert_eq!(prefs.zoom, 2.0);

        let prefs = Preferences::new(ThemeMode::Light, true, 1.25);
        assert_eq!(prefs.zoom, 1.25);
        assert_eq!(prefs.theme().mode, ThemeMode::Light);

        let prefs = Preferences::default()
            .with_zoom(10.0)
            .with_reduced_motion(true)
            .with_theme_mode(ThemeMode::HighContrast);
        assert_eq!(prefs.zoom, 2.0);
        assert!(prefs.reduced_motion);
        assert_eq!(prefs.theme_mode, ThemeMode::HighContrast);
    }

    #[test]
    fn preferences_json_uses_defaults_and_respects_limits() {
        // Campos ausentes usam default; zoom fora do intervalo é limitado na leitura.
        let prefs: Preferences = serde_json::from_str(r#"{"zoom":9.0}"#).expect("desserializa");
        assert_eq!(prefs.theme_mode, ThemeMode::Dark);
        assert!(!prefs.reduced_motion);
        assert_eq!(prefs.zoom, 9.0);
        assert_eq!(prefs.clamped_zoom(), 2.0);
        assert_eq!(prefs.scale(10.0), 20.0);

        let created = Preferences::new(ThemeMode::Light, true, 1.5);
        let json = serde_json::to_string(&created).expect("serializa");
        let back: Preferences = serde_json::from_str(&json).expect("roundtrip");
        assert_eq!(back, created);

        let clamped: Preferences = serde_json::from_str(
            r#"{"theme_mode":"high_contrast","reduced_motion":true,"zoom":0.1}"#,
        )
        .expect("desserializa");
        assert_eq!(clamped.clamped_zoom(), 0.8);
        assert_eq!(clamped.theme_mode, ThemeMode::HighContrast);
    }
}
