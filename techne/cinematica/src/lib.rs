//! # cinematica — a engine de cidade cinemática do techne
//!
//! Port nativo em Rust (CPU, sem Blender, sem Python) do kit **cinematic-blender-shots** — o
//! projeto que o estúdio dev chama de "motor" para criar uma cidade cinemática do zero e ainda
//! usar o que foi criado em jogos, filmes e artes 2D.
//!
//! | módulo | o que faz | origem no kit (repositório da skill) |
//! |---|---|---|
//! | [`math`] | vetores, matrizes 4x4, RNG determinístico, ruído periódico | `lib/core.py` (T/S/R/frame/rng) |
//! | [`mesh`] | construtor de malhas procedurais (`Builder` = `MB`) | `lib/core.py` (MB, bevel, box UV) |
//! | [`texture`] | 15 mapas procedurais sem cor (tom, altura, máscara) | `lib/textures.py` |
//! | [`material`] | biblioteca de materiais procedurais (49 base + kit de telhado) | `lib/mats/base.py`, `lib/mats/kit_roof.py` |
//! | [`project`] | documento `.tcena`: shot (câmera/sol/céu), look (névoa/grau), cena | `templates/shot.json`, `look.json` |
//! | [`scene`] | monta a cena: geradores + modelos `.tmodel` do modo modelagem | `scene.py` |
//! | [`city`] | kit da cidade: quarteirão inicial + gerador `cidade` | `templates/assets/example_block.py`, `assets/kit_roof.py` |
//! | [`io`] | importa `.tmodel` do visual (modelagem) e exporta `.tmodel` / `.obj` | — (ponte com `techne_core::model`) |
//! | [`render`] | renderizador próprio em CPU: BVH, raios, sol, céu analítico, materiais | `render_pass.py` (Cycles) + `lib/shot.py` |
//! | [`atmos`] | névoa volumétrica (froxels, sol, banco, grumos, fase) | `pipeline/atmos.py` |
//! | [`grade`] | grau de filme em 8 passos + PNG 16-bit | `pipeline/comp.py` |
//! | [`still`] | um still de ponta a ponta (mapas → cena → render → névoa → grau → PNG) | `look_test.sh`, README do harbour |
//!
//! Convenções: 1 unidade = 1 metro; **+Z para cima**, +X direita, +Y para longe (os eixos do kit).
//! O modo modelagem do estúdio visual é Y-up; [`io`] converte na fronteira.
//!
//! Uso mínimo:
//! ```no_run
//! use cinematica::{Project, StillOpts, render_still};
//! let proj = Project::load(std::path::Path::new("cena.tcena")).unwrap();
//! let still = render_still(&proj, std::path::Path::new("."), &StillOpts { width: 1280, spp: 8, ..Default::default() }, &|_, _| {}).unwrap();
//! still.save_png(std::path::Path::new("saida.png"), 16).unwrap();
//! ```

pub mod atmos;
pub mod city;
pub mod grade;
pub mod io;
pub mod material;
pub mod math;
pub mod mesh;
pub mod project;
pub mod render;
pub mod scene;
pub mod still;
pub mod texture;

pub use math::{Mat4, V3};
pub use mesh::{Builder, Face, Mesh, Part};
pub use project::{CameraKey, Grade, Haze, Look, Project, SceneEntry, SceneSpec, Shot, Sky, Sun, Sunmap, FORMAT};
pub use render::{Camera, Frame};
pub use scene::{Object, Scene};
pub use still::{render_still, Still, StillOpts};
pub use texture::{Map, Maps};

/// Version of the ported kit this crate implements.
pub const KIT: &str = "cinematic-blender-shots (library/) — port Rust 0.1";
