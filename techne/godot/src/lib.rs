//! # godot_ponte — ponte de compatibilidade Godot 4 <-> Anima
//!
//! Importa um projeto Godot 4 em texto (`project.godot`, `.tscn`, `.tres`,
//! `.gd`, assets) para os formatos nativos do Anima (`.tanima`, `.tcena`,
//! `.tmat`) e exporta de volta para um projeto Godot 4 válido.
//!
//! ```no_run
//! use std::path::Path;
//! let relatorio = godot_ponte::importar_godot(Path::new("godot"), Path::new("anima")).unwrap();
//! println!("{}", relatorio.resumo("importação"));
//! let relatorio = godot_ponte::exportar_anima(Path::new("anima"), Path::new("godot_exportado")).unwrap();
//! // Para um `.tanima` específico (nome customizado ou vários na pasta):
//! let relatorio = godot_ponte::exportar_anima_de(
//!     Path::new("anima"),
//!     Path::new("anima/custom.tanima"),
//!     Path::new("godot_exportado_custom"),
//! )
//! .unwrap();
//! println!("{}", relatorio.resumo("exportação"));
//! ```
//!
//! Limites conhecidos (detalhados em `docs/GODOT.md`):
//! - GDScript é copiado como texto, **nunca executado**;
//! - `.res` binário é copiado como está e contado como recurso opaco;
//! - shaders e plugins (`addons/`) são copiados sem conversão;
//! - nós/tipos não mapeados viram `node3d` com o tipo original e as
//!   propriedades brutas guardadas em `meta.godot`;
//! - `ShaderMaterial` e outros `.tres` que não sejam
//!   `StandardMaterial3D`/`ORMMaterial3D`/`BaseMaterial3D` são copiados como
//!   recurso texto, sem virar `.tmat`;
//! - malhas `.tmodel`/`.obj` são omitidas na exportação com aviso (o nó e o
//!   transform ficam; o motor lê `.glb`/`.tmodel`, não `.obj`).

pub mod abrir;
pub mod documento;
pub mod erro;
pub mod exportar;
pub mod formato;
pub mod fs_util;
pub mod importar;
pub mod nativo;
pub mod projeto_godot;
pub mod recurso;
pub mod runtime;
pub mod transform;
pub mod variant;

pub use abrir::{
    abrir_tscn, encontrar_cena_por_res, importar_cena_isolada, localizar_raiz_godot,
    origem_do_projeto, procurar_projeto_importado_com_cena, projetos_importados_em, res_do_arquivo,
    resolver_tscn, ProjetoImportado, ResolucaoTscn,
};
pub use documento::{Bloco, Campo, Documento};
pub use erro::{Erro, Resultado};
pub use exportar::{exportar_anima, exportar_anima_cena_de, exportar_anima_de};
pub use formato::{
    AssetGodot, BodyAnima, CameraAnima, CampoRaw, CenaAnima, CollisionAnima, ExtResourceGodot,
    LightAnima, MaterialAnima, MaterialRefGodot, MetaCenaGodot, MetaMaterialGodot, MetaNoGodot,
    MetaProjetoGodot, NoAnima, PhysicsAnima, PrimitiveAnima, ProjetoAnima, Relatorio,
    SubResourceGodot, TransformAnima, FORMATO_CENA, FORMATO_MATERIAL, FORMATO_PROJETO, KINDS,
    VERSAO,
};
pub use importar::importar_godot;
pub use projeto_godot::{LinhaProjeto, ProjetoGodot, SecaoProjeto};
pub use recurso::{eh_material_convertivel, RecursoTexto};
pub use runtime::{assar_cena_godot, detectar_godot, RelatorioAssado};
pub use variant::Variant;
