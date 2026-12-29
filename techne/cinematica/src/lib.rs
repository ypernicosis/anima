//! # cinematica — construção de cidades e cenários do techne
//!
//! Ferramenta nativa em Rust (CPU, sem Blender, sem Python) para **construir cidades e cenários
//! de jogos** dentro da techne engine. A origem é o kit **cinematic-blender-shots** (skill de
//! referência); o produto não é uma "cidade cinematográfica": é um construtor de mapas/cenários
//! (quarteirões, ruas, árvores, trânsito, pessoas e módulos) com prévia, render e exportação.
//!
//! | módulo | o que faz | origem no kit (repositório da skill) |
//! |---|---|---|
//! | [`math`] | vetores, matrizes 4x4, RNG determinístico, ruído periódico | `lib/core.py` (T/S/R/frame/rng) |
//! | [`mesh`] | construtor de malhas procedurais (`Builder` = `MB`) | `lib/core.py` (MB, bevel, box UV) |
//! | [`texture`] | 15 mapas procedurais sem cor (tom, altura, máscara) | `lib/textures.py` |
//! | [`material`] | biblioteca de materiais procedurais (337 nomes: 49 base + kit de telhado + backdrop, pessoas, props, signs, street, tower, vehicles, r1_roof, r2, harbour e village) | `lib/mats/*.py`, `examples/harbour/lib/mats/`, `examples/village/lib/mats/` |
//! | [`project`] | documento `.tcidade` (JSON `techne.tcidade`; `.tcena` antigo com `techne.tcena` é lido e migrado): shot (câmera/sol/céu), look (névoa/grau), cena, `meta`; lê/grava também `shot.json`+`look.json` do kit (`from_kit`/`apply_kit`/`save_kit`) | `templates/shot.json`, `look.json` |
//! | [`scene`] | monta a cena: `Collection`/`InstanceSet` compactos (`assets::build_collection`: `village`, `arvores`/`vegetacao`), registry de assets (`assets::build`), geradores embutidos (`cidade`, `quarteirao`, `pessoas`) e modelos `.tmodel` do modo modelagem | `scene.py` |
//! | [`assets`] | portes fiéis dos módulos de assets, despachados por id em [`assets::build`]: `backdrop`, `blockout`, `casters`, `kit_roof`, `harbour`, `mid`, `r1`/`r1_roof`, `r2`/`r2_roof`, `signs`, `street`, `tower`/`tower_roof`, `traffic`, `trees`, `triple`, `vehicles`, `village` (e aliases `veiculos`/`trafego`); `harbour` e `village` incluem os exemplos completos; [`assets::build_collection`] preserva instâncias reais (vila/floresta e plantio urbano `arvores`) | `source/assets/*.py`, `examples/harbour/**`, `examples/village/**` |
//! | [`city`] | kit da cidade: quarteirão inicial, gerador `cidade` (com árvores detalhadas de `assets::trees`), plantio urbano `arvores_collection`/`arvores_spots`, props de telhado e `pessoas` fiel; `veiculos`/`vehicles` e `traffic`/`trafego` são roteados pelos ports fiéis em [`assets`] | `templates/assets/example_block.py`, `assets/kit_roof.py`, `assets/people.py` |
//! | [`io`] | importa `.tmodel` do visual (modelagem) e exporta `.tmodel` / `.obj` | — (ponte com `techne_core::model`) |
//! | [`render`] | renderizador próprio em CPU: BVH, raios, sol, céu analítico, materiais | `render_pass.py` (Cycles) + `lib/shot.py` |
//! | [`atmos`] | névoa volumétrica (froxels, sol, banco, grumos, fase) | `pipeline/atmos.py` |
//! | [`grade`] | grau de filme em 8 passos + PNG 16-bit | `pipeline/comp.py` |
//! | [`still`] | um still de ponta a ponta (mapas → cena → render → névoa → grau → PNG) | `look_test.sh`, README do harbour |
//!
//! Roadmap da paridade completa (assets, Cycles e Mantaflow em Rust, fases e pendências):
//! `docs/CINEMATICA_PARIDADE.md`.
//!
//! Convenções: 1 unidade = 1 metro; **+Z para cima**, +X direita, +Y para longe (os eixos do kit).
//! O modo modelagem do estúdio visual é Y-up; [`io`] converte na fronteira.
//!
//! Uso mínimo:
//! ```no_run
//! use cinematica::{Project, StillOpts, render_still};
//! let proj = Project::load(std::path::Path::new("cena.tcidade")).unwrap();
//! let still = render_still(&proj, std::path::Path::new("."), &StillOpts { width: 1280, spp: 8, ..Default::default() }, &|_, _| {}).unwrap();
//! still.save_png(std::path::Path::new("saida.png"), 16).unwrap();
//! ```

pub mod agx;
pub mod anim;
pub mod assets;
pub mod atmos;
pub mod city;
pub mod cycles_validate;
pub mod grade;
pub mod io;
pub mod liquid;
pub mod material;
pub mod math;
pub mod mesh;
pub mod project;
pub mod render;
pub mod scene;
pub mod smoke;
pub mod smoke_mesh;
pub mod smoke_validate;
pub mod steam_ref;
pub mod still;
pub mod texture;
pub mod viewport;

pub use math::{rng, xform, Mat4, V3};
pub use mesh::{
    collection, collection_with, instances, place, place_collection, Builder, Collection,
    CollectionItem, Face, InstanceSet, Mesh, Part, Placed,
};
pub use project::{
    CameraKey, Grade, Haze, Look, Project, SceneEntry, SceneSpec, Shot, Sky, Sun, Sunmap, EXT,
    EXT_LEGACY, FORMAT, FORMAT_LEGACY,
};
pub use render::{Camera, Frame};
pub use scene::{EntrySpan, Object, Scene};
pub use still::{render_still, Still, StillOpts};
pub use texture::{Map, Maps};
pub use viewport::{ViewCamera, ViewFrame, ViewportScene};

/// Version of the ported kit this crate implements.
pub const KIT: &str = "cinematic-blender-shots (library/) — port Rust 0.1";
