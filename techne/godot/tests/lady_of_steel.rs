//! Teste de integração com o projeto real "Lady of Steel" (Godot 4.7).
//!
//! Só roda se `~/Documents/Lady of Steel/godot` existir e for legível. Sempre
//! copia o projeto para um diretório temporário antes de qualquer leitura da
//! ponte — o diretório original nunca é usado como origem de escrita nem de
//! execução do Godot.

use godot_ponte::documento::{Campo, Documento};
use godot_ponte::projeto_godot::ProjetoGodot;
use godot_ponte::{exportar_anima, importar_godot};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static CONTADOR: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn nova(nome: &str) -> Self {
        let base = std::env::temp_dir().join("opencode");
        fs::create_dir_all(&base).expect("criar base temp");
        let pid = std::process::id();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        for tentativa in 0..1000usize {
            let n = CONTADOR.fetch_add(1, Ordering::SeqCst);
            let candidato = base.join(format!(
                "godot-ponte-lady-{nome}-{pid}-{nanos}-{tentativa}-{n}"
            ));
            if fs::create_dir(&candidato).is_ok() {
                return TempDir { path: candidato };
            }
        }
        panic!(
            "não consegui criar diretório temporário em {}",
            base.display()
        );
    }

    fn join(&self, rel: &str) -> PathBuf {
        self.path.join(rel)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let base = std::env::temp_dir().join("opencode");
        if self.path.starts_with(&base) && self.path != base {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

fn copiar_projeto(origem: &Path, destino: &Path) -> std::io::Result<()> {
    fs::create_dir_all(destino)?;
    for entrada in fs::read_dir(origem)? {
        let entrada = entrada?;
        let nome = entrada.file_name();
        if nome == ".godot" || nome == ".git" {
            continue;
        }
        let tipo = entrada.file_type()?;
        let alvo = destino.join(&nome);
        if tipo.is_dir() {
            copiar_projeto(&entrada.path(), &alvo)?;
        } else if tipo.is_file() {
            fs::copy(entrada.path(), alvo)?;
        }
    }
    Ok(())
}

fn visitar_arquivos(dir: &Path, prefixo: &str, saida: &mut Vec<String>) {
    let Ok(leitura) = fs::read_dir(dir) else {
        return;
    };
    let mut entradas: Vec<_> = leitura.filter_map(Result::ok).collect();
    entradas.sort_by_key(|e| e.file_name());
    for entrada in entradas {
        let nome = entrada.file_name().to_string_lossy().to_string();
        if nome == ".godot" || nome == ".git" {
            continue;
        }
        let rel = if prefixo.is_empty() {
            nome
        } else {
            format!("{prefixo}/{nome}")
        };
        let Ok(tipo) = entrada.file_type() else {
            continue;
        };
        if tipo.is_dir() {
            visitar_arquivos(&entrada.path(), &rel, saida);
        } else if tipo.is_file() {
            saida.push(rel);
        }
    }
}

fn arquivos_do_projeto(raiz: &Path) -> Vec<String> {
    let mut saida = Vec::new();
    visitar_arquivos(raiz, "", &mut saida);
    saida.sort();
    saida
}

fn contar_nodes_em_tscn(raiz: &Path, arquivos: &[String]) -> usize {
    arquivos
        .iter()
        .filter(|a| !a.starts_with("addons/") && a.ends_with(".tscn"))
        .map(|a| {
            let texto = fs::read_to_string(raiz.join(a)).unwrap_or_default();
            texto
                .lines()
                .filter(|l| l.trim_start().starts_with("[node "))
                .count()
        })
        .sum()
}

#[test]
fn lady_of_steel_importa_exporta_roundtrip() {
    let Ok(home) = std::env::var("HOME") else {
        eprintln!("skip: HOME não definido");
        return;
    };
    let original = PathBuf::from(home).join("Documents/Lady of Steel/godot");
    if !original.is_dir()
        || !original.join("project.godot").is_file()
        || fs::read_dir(&original).is_err()
    {
        eprintln!(
            "skip: projeto Lady of Steel não encontrado ou ilegível em {}",
            original.display()
        );
        return;
    }

    let temp = TempDir::nova("real");
    let copia = temp.join("godot_copia");
    copiar_projeto(&original, &copia).expect("copiar projeto para temp");
    // A partir daqui só a cópia é usada.
    let arquivos = arquivos_do_projeto(&copia);
    let cenas_esperadas = arquivos
        .iter()
        .filter(|a| !a.starts_with("addons/") && a.ends_with(".tscn"))
        .count();
    let nos_esperados = contar_nodes_em_tscn(&copia, &arquivos);
    let opacos_esperados = arquivos
        .iter()
        .filter(|a| !a.starts_with("addons/") && a.ends_with(".res"))
        .count();
    let materiais_esperados = arquivos
        .iter()
        .filter(|a| !a.starts_with("addons/") && a.ends_with(".tres"))
        .filter(|a| {
            let texto = fs::read_to_string(copia.join(a)).unwrap_or_default();
            texto.contains("StandardMaterial3D") || texto.contains("ORMMaterial3D")
        })
        .count();
    assert!(cenas_esperadas >= 9, "cenas de jogo: {cenas_esperadas}");
    assert_eq!(opacos_esperados, 28, "recursos .res do projeto");

    let anima = temp.join("anima");
    let rel = importar_godot(&copia, &anima).expect("importar Lady of Steel");
    assert_eq!(rel.cenas, cenas_esperadas);
    assert_eq!(rel.nos, nos_esperados);
    assert_eq!(rel.materiais, materiais_esperados);
    assert_eq!(rel.recursos_opacos, opacos_esperados);
    assert!(
        rel.assets_copiados >= 100,
        "assets copiados: {}",
        rel.assets_copiados
    );
    assert!(
        rel.avisos.iter().any(|a| a.contains(".res")),
        "aviso de .res opaco: {:?}",
        rel.avisos
    );
    assert!(
        !anima.join("cenas/addons").exists(),
        "cenas de addons/ não são convertidas"
    );
    assert!(anima.join("assets/addons/godot_mcp/plugin.cfg").is_file());
    assert!(anima
        .join("assets/addons/godot_mcp/ui/mcp_panel.tscn")
        .is_file());

    let proj: godot_ponte::ProjetoAnima =
        serde_json::from_str(&fs::read_to_string(anima.join("projeto.tanima")).unwrap()).unwrap();
    assert_eq!(proj.name, "Lady of Steel — Godot");
    assert_eq!(proj.main_scene, "cenas/main.tcena");
    assert_eq!(proj.physics.gravity, 9.8);
    assert_eq!(proj.scenes.len(), cenas_esperadas);
    assert!(proj.scenes.iter().any(|s| s == "cenas/main.tcena"));
    assert!(proj
        .scenes
        .iter()
        .any(|s| s == "cenas/scenes/themyscira/base.tcena"));

    let main_cena: godot_ponte::CenaAnima =
        serde_json::from_str(&fs::read_to_string(anima.join("cenas/main.tcena")).unwrap()).unwrap();
    assert_eq!(main_cena.nodes.len(), 1);
    assert_eq!(main_cena.nodes[0].name, "Main");
    assert_eq!(main_cena.nodes[0].kind, "node3d");
    assert_eq!(
        main_cena.nodes[0].script.as_deref(),
        Some("scripts/main.gd")
    );
    assert!(fs::read_to_string(anima.join("scripts/main.gd"))
        .unwrap()
        .contains("extends"));

    let exportado = temp.join("godot_exportado");
    let rel_exp = exportar_anima(&anima, &exportado).expect("exportar Lady of Steel");
    assert_eq!(rel_exp.cenas, rel.cenas);
    assert_eq!(rel_exp.nos, rel.nos);
    assert_eq!(rel_exp.materiais, rel.materiais);
    assert_eq!(rel_exp.recursos_opacos, rel.recursos_opacos);
    assert_eq!(rel_exp.assets_copiados, rel.assets_copiados);

    let pg_orig =
        ProjetoGodot::analisar(&fs::read_to_string(copia.join("project.godot")).unwrap()).unwrap();
    let pg_exp =
        ProjetoGodot::analisar(&fs::read_to_string(exportado.join("project.godot")).unwrap())
            .unwrap();
    assert_eq!(pg_exp.nome(), pg_orig.nome());
    assert_eq!(pg_exp.cena_principal().as_deref(), Some("res://main.tscn"));
    assert_eq!(pg_exp.features(), pg_orig.features());
    assert_eq!(pg_exp.gravidade(), Some(pg_orig.gravidade().unwrap_or(9.8)));
    assert_eq!(
        pg_exp.obter("rendering", "anti_aliasing/quality/msaa_3d"),
        Some("2")
    );
    assert_eq!(
        pg_exp.obter("dotnet", "project/assembly_name"),
        pg_orig.obter("dotnet", "project/assembly_name")
    );
    assert_eq!(
        pg_exp.obter("editor_plugins", "enabled"),
        pg_orig.obter("editor_plugins", "enabled")
    );

    let saida_arquivos = arquivos_do_projeto(&exportado);
    let saida_tscn_jogo = saida_arquivos
        .iter()
        .filter(|a| !a.starts_with("addons/") && a.ends_with(".tscn"))
        .count();
    let saida_res = saida_arquivos
        .iter()
        .filter(|a| !a.starts_with("addons/") && a.ends_with(".res"))
        .count();
    assert_eq!(saida_tscn_jogo, cenas_esperadas);
    assert_eq!(saida_res, opacos_esperados);
    assert!(saida_arquivos
        .iter()
        .any(|a| a == "addons/godot_mcp/ui/mcp_panel.tscn"));

    let main_tscn = fs::read_to_string(exportado.join("main.tscn")).unwrap();
    let doc = Documento::analisar(&main_tscn).expect("main.tscn exportado é válido");
    assert_eq!(doc.blocos[0].tag, "gd_scene");
    assert_eq!(
        doc.blocos[0].atributo("format").and_then(Campo::i64),
        Some(3)
    );
    let ext: Vec<_> = doc
        .blocos
        .iter()
        .filter(|b| b.tag == "ext_resource")
        .collect();
    assert_eq!(ext.len(), 1);
    assert_eq!(ext[0].atributo_texto("type"), Some("Script"));
    assert_eq!(ext[0].atributo_texto("path"), Some("res://main.gd"));
    let raiz = doc
        .blocos
        .iter()
        .find(|b| b.tag == "node")
        .expect("nó raiz");
    assert_eq!(raiz.atributo_texto("name"), Some("Main"));
    assert_eq!(raiz.atributo_texto("type"), Some("Node3D"));
    assert_eq!(
        raiz.propriedade("script").and_then(Campo::ext_id),
        Some(ext[0].atributo_texto("id").unwrap())
    );

    // Scripts, plugins e .res restaurados byte a byte nos caminhos originais.
    assert_eq!(
        fs::read(exportado.join("main.gd")).unwrap(),
        fs::read(copia.join("main.gd")).unwrap()
    );
    assert_eq!(
        fs::read(exportado.join("addons/godot_mcp/ui/mcp_panel.tscn")).unwrap(),
        fs::read(copia.join("addons/godot_mcp/ui/mcp_panel.tscn")).unwrap()
    );
    let res_rel = arquivos
        .iter()
        .find(|a| !a.starts_with("addons/") && a.ends_with(".res"))
        .expect("um .res");
    assert_eq!(
        fs::read(exportado.join(res_rel)).unwrap(),
        fs::read(copia.join(res_rel)).unwrap()
    );
    assert_eq!(
        fs::read(exportado.join("Andromeda_Kid.glb")).unwrap(),
        fs::read(copia.join("Andromeda_Kid.glb")).unwrap()
    );

    // Reimportar o exportado preserva as contagens.
    let anima2 = temp.join("anima2");
    let rel2 = importar_godot(&exportado, &anima2).expect("reimportar exportado");
    assert_eq!(rel2.cenas, rel.cenas);
    assert_eq!(rel2.nos, rel.nos);
    assert_eq!(rel2.materiais, rel.materiais);
    assert_eq!(rel2.recursos_opacos, rel.recursos_opacos);
}
