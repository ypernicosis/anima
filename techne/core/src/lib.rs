#![recursion_limit = "512"]
//! Ateliet core: everything that does not depend on the window system.
//!
//! - `text`     — line index with UTF-16 positions (what Anima plugins expect)
//! - `metadata` — markdown → `CachedMetadata` (links, tags, headings, sections …)
//! - `render`   — markdown → HTML blocks for the reading view
//! - `vault`    — file listing / stat helpers
//! - `search`   — full text search over the vault
//! - `images`   — the image library: scan, index, vector and name search
//! - `clip`     — CLIP tokenizer, preprocessing and ONNX inference
//! - `clipstudio` — Clip Studio Paint `.clip` files: layers as pictures
//! - `datefmt`  — moment/Luxon date formats in English and Portuguese
//! - `dataview` — the Dataview index, query language and functions
//! - `script`   — QuickJS for `dataviewjs` blocks and Templater commands
//! - `calendar` — a month of daily notes for the calendar view
//! - `board`    — storyboards: file format, brushes, compositing, tracing
//! - `model`    — the Blender-inspired modeling engine: BMesh, depsgraph,
//!                modifiers, scene data-blocks and the software viewport
//! - `moodboard` — reference boards: documents, storage, layout and palettes
//! - `tracker`  — habits as notes, cadences, streaks and the vault's tasks

pub mod canvas;
pub mod capture;
pub mod character;
pub mod css_theme;
pub mod mermaid;
pub mod moodboard;
pub mod metadata;
pub mod pictogrep;
pub mod pinterest;
pub mod relink;
#[cfg(all(feature = "ort-bundled", feature = "ort-dynamic"))]
compile_error!("Use `ort-bundled` ou `ort-dynamic`, não os dois: o ONNX Runtime não pode ser embutido e carregado do sistema ao mesmo tempo.");

pub mod render;
pub mod util;
pub mod search;
pub mod syntax;
pub mod media;
pub mod work_video;
pub mod texlayout;
pub mod texmath;
pub mod themes;
pub mod text;
pub mod vault;
#[cfg(feature = "vision")]
pub mod clip;
pub mod images;
pub mod clipstudio;
pub mod datefmt;
pub mod dataview;
pub mod script;
pub mod calendar;
pub mod scriptorium;
pub mod typeset;
pub mod board;
pub mod color;
pub mod journal;
pub mod quadro;
pub mod reader;
pub mod tracker;
pub mod techne;
pub mod compositor;
pub mod cinema;
pub mod motion;
pub mod halftone;
pub mod mesh;
pub mod anim;
pub mod anim2d;
pub mod anim3d;
pub mod nle;
pub mod model;
pub mod lace;
pub mod peel;
pub mod synth;
pub mod raster;
pub mod sprite_light;
pub mod fetch;
pub mod opencode;
pub mod eda;
pub mod spice;
pub mod native;
pub mod psd;
pub mod docx_import;
pub mod vault_layout;
pub mod audio;
pub mod daw;
pub mod dev;
/// A engine do estúdio dev: rasterizador, fluidos e volume (crate `motor`).
pub mod engine {
    pub use motor::*;
}
