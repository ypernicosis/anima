//! # `techne_ui` — base da biblioteca de UI do Techne EDA
//!
//! Este crate implementa o **modelo independente de plataforma** da biblioteca
//! própria de UI do Techne EDA (fase F3 do plano): tokens de tema, comandos e
//! atalhos, paleta fuzzy, docking/abas, foco/teclado/acessibilidade e um
//! adaptador **opcional** para egui 0.38.
//!
//! O núcleo não depende de nenhum backend gráfico. Ele é formado por:
//!
//! | Módulo | Responsabilidade |
//! |---|---|
//! | [`theme`] | [`Theme`], [`ThemeMode`] (claro/escuro/alto contraste), cores [`Rgba`], contraste WCAG 2.x, [`Preferences`] (zoom `0.8..=2.0`, `reduced_motion`) |
//! | [`commands`] | [`ActionId`], [`KeyChord`] normalizado (`Mod` = Cmd no macOS / Ctrl fora), [`Scope`], [`CommandDef`], [`Keymap`] com resolução por pilha de escopos e conflitos, [`default_eda_commands`] |
//! | [`palette`] | [`CommandPalette`] com busca fuzzy ranqueada determinística (exato > prefixo > substring > subsequência) e prefixos `board:`, `sch:`, `layer:`, `check:`, `view:`, `teda:`, `render:` |
//! | [`dock`] | [`DockLayout`], [`Panel`], [`PanelTab`], [`DockSide`], operações de abas/split/visibilidade/fração com clamp, JSON estável e [`DockLayout::default_eda_layout`] |
//! | [`focus`] | [`FocusId`], [`FocusRing`], [`A11yRole`], [`A11yAction`], [`A11yNode`], [`A11yTree`], eventos de ação e ordem de tabulação |
//! | `egui_adapter` | feature `egui-adapter`: conversão para `egui::Visuals`, estilo, tipografia, zoom e `reduced_motion` |
//!
//! ## Exemplo rápido
//!
//! ```
//! use techne_ui::{CommandPalette, Scope, Theme, ThemeMode};
//!
//! let theme = Theme::for_mode(ThemeMode::Dark);
//! assert!(theme.validate_contrast().is_ok());
//!
//! let mut palette = CommandPalette::with_defaults();
//! palette.set_query("board:via");
//! let hits = palette.results(&[Scope::Global, Scope::Board], 10);
//! assert!(hits.iter().any(|hit| hit.command_id.as_str() == "board:add-via"));
//! ```
//!
//! ## Feature `egui-adapter`
//!
//! Com `--features egui-adapter` o módulo [`egui_adapter`] é compilado e expõe
//! `apply_theme`, `visuals_from_theme`, `apply_zoom` e helpers de cor. Sem a
//! feature, o crate compila apenas com `serde`/`serde_json`.
//!
//! ## Garantias de qualidade
//!
//! * `#![forbid(unsafe_code)]` em todo o crate;
//! * nenhuma dependência de UI no núcleo;
//! * operações de layout, tema, paleta e foco são determinísticas e cobertas
//!   por testes unitários;
//! * documentação em português.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod commands;
pub mod dock;
pub mod focus;
pub mod palette;
pub mod theme;

#[cfg(feature = "egui-adapter")]
pub mod egui_adapter;

pub use commands::{
    default_eda_commands, default_eda_keymap, normalize_key, ActionId, CommandDef, KeyChord,
    KeyChordParseError, Keymap, KeymapError, Modifiers, Scope, ShortcutConflict,
};
pub use dock::{
    default_eda_layout, DockError, DockLayout, DockSide, Panel, PanelId, PanelTab,
    DEFAULT_FRACTION, MAX_BOTTOM_FRACTION, MAX_FRACTION, MAX_HORIZONTAL_SIDES_FRACTION,
    MIN_CENTER_FRACTION, MIN_FRACTION, SCHEMA_VERSION,
};
pub use focus::{
    A11yAction, A11yError, A11yEvent, A11yNode, A11yRole, A11yTree, FocusId, FocusRing,
};
pub use palette::{CommandPalette, PaletteHit};
pub use theme::{
    clamp_zoom, ContrastCheck, ContrastReport, FontSizes, Preferences, Radii, Rgba, Spacing, Theme,
    ThemeMode, MAX_ZOOM, MIN_CONTRAST_NON_TEXT, MIN_CONTRAST_TEXT, MIN_CONTRAST_TEXT_HIGH,
    MIN_ZOOM, SPACING_UNIT,
};
