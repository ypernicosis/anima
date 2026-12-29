//! Testes de abertura de `.tscn` direto: projeto ancestral, cena isolada,
//! reuso de projeto importado, CLI `abrir` e exportação de cena única.

use godot_ponte::formato::{meta_godot, MetaCenaGodot, MetaProjetoGodot};
use godot_ponte::projeto_godot::ProjetoGodot;
use godot_ponte::{
    encontrar_cena_por_res, exportar_anima_cena_de, exportar_anima_de, importar_cena_isolada,
    importar_godot, localizar_raiz_godot, origem_do_projeto, procurar_projeto_importado_com_cena,
    projetos_importados_em, resolver_tscn, CenaAnima, ProjetoAnima,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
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
            let candidato = base.join(format!("godot-abrir-{nome}-{pid}-{nanos}-{tentativa}-{n}"));
            if fs::create_dir(&candidato).is_ok() {
                return TempDir { path: candidato };
            }
        }
        panic!("não consegui criar temp em {}", base.display());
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

fn escrever(base: &Path, rel: &str, conteudo: &[u8]) {
    let alvo = base.join(rel);
    if let Some(pai) = alvo.parent() {
        fs::create_dir_all(pai).expect("criar pasta do fixture");
    }
    fs::write(&alvo, conteudo).expect("escrever fixture");
}

fn escrever_txt(base: &Path, rel: &str, texto: &str) {
    escrever(base, rel, texto.as_bytes());
}

const PROJECT: &str = r#"; Fixture de abertura direta de .tscn
config_version=5

[application]

config/name="Jogo Ação"
run/main_scene="res://main.tscn"
config/features=PackedStringArray("4.7", "Forward Plus")

[physics]

3d/default_gravity=9.8
"#;

const MAIN_TSCN: &str = r#"[gd_scene load_steps=2 format=3 uid="uid://mainacao"]

[ext_resource type="Script" path="res://scripts/main.gd" id="1"]

[node name="Main" type="Node3D"]
script = ExtResource("1")
"#;

const CASA_TSCN: &str = r#"[gd_scene load_steps=4 format=3 uid="uid://casauid"]

[ext_resource type="Script" path="res://scripts/casa.gd" id="1_script"]
[ext_resource type="Material" path="res://materiais/parede.tres" id="2_mat"]

[sub_resource type="BoxMesh" id="BoxMesh_casa"]
size = Vector3(4, 3, 2)

[node name="Casa" type="Node3D"]
script = ExtResource("1_script")

[node name="Parede" type="MeshInstance3D" parent="."]
mesh = SubResource("BoxMesh_casa")
material_override = ExtResource("2_mat")

[node name="Camera" type="Camera3D" parent="."]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 2, 8)
current = true
fov = 60.0
"#;

const PAREDE_TRES: &str = r#"[gd_resource type="StandardMaterial3D" load_steps=2 format=3]

[ext_resource type="Texture2D" path="res://texturas/parede.png" id="1_tex"]

[resource]
albedo_color = Color(0.8, 0.7, 0.6, 1)
albedo_texture = ExtResource("1_tex")
roughness = 0.9
"#;

fn criar_projeto_godot(base: &Path) {
    escrever_txt(base, "project.godot", PROJECT);
    escrever_txt(base, "main.tscn", MAIN_TSCN);
    escrever_txt(base, "cenas/casa.tscn", CASA_TSCN);
    escrever_txt(base, "scripts/main.gd", "extends Node3D\n");
    escrever_txt(base, "scripts/casa.gd", "extends Node3D\n");
    escrever_txt(base, "materiais/parede.tres", PAREDE_TRES);
    escrever(base, "texturas/parede.png", b"\x89PNG\r\n\x1a\nfixture");
}

#[test]
fn projeto_ancestral_importa_reusa_exporta_e_reabre_tscn() {
    let temp = TempDir::nova("projeto");
    let godot = temp.join("Jogo Ação");
    criar_projeto_godot(&godot);
    let casa = godot.join("cenas/casa.tscn");

    let resolucao = resolver_tscn(&casa).expect("resolver .tscn do projeto");
    assert!(resolucao.tem_projeto);
    assert_eq!(resolucao.cena_res, "res://cenas/casa.tscn");
    assert_eq!(resolucao.raiz, fs::canonicalize(&godot).unwrap());
    assert_eq!(
        localizar_raiz_godot(&casa),
        Some(fs::canonicalize(&godot).unwrap())
    );

    let base_cofre = temp.join("cofre/Dev/godot");
    let anima = base_cofre.join("jogo-acao");
    fs::create_dir_all(&base_cofre).unwrap();
    importar_godot(&godot, &anima).expect("importar projeto");
    let projeto_path = anima.join("projeto.tanima");
    assert_eq!(
        origem_do_projeto(&projeto_path),
        Some(fs::canonicalize(&godot).unwrap())
    );
    let rel = encontrar_cena_por_res(&projeto_path, "res://cenas/casa.tscn")
        .unwrap()
        .expect("cena casa importada");
    assert_eq!(rel, "cenas/cenas/casa.tcena");
    let cena: CenaAnima =
        serde_json::from_str(&fs::read_to_string(anima.join(&rel)).unwrap()).unwrap();
    assert_eq!(cena.nodes.len(), 3);
    let meta_cena: MetaCenaGodot = meta_godot(&cena.meta);
    assert_eq!(meta_cena.path, "res://cenas/casa.tscn");

    let lista = projetos_importados_em(&base_cofre);
    assert!(
        lista
            .iter()
            .any(|p| p.projeto == projeto_path && p.origem == fs::canonicalize(&godot).unwrap()),
        "{lista:?}"
    );
    let achado = procurar_projeto_importado_com_cena(&base_cofre, &godot, "res://cenas/casa.tscn")
        .expect("reutilizar projeto importado com a cena");
    assert_eq!(achado, (projeto_path.clone(), rel.clone()));
    assert!(
        procurar_projeto_importado_com_cena(&base_cofre, &godot, "res://nao_existe.tscn").is_none()
    );

    // Exporta para um destino NOVO cujo caminho tem espaço e acento.
    let pai = temp.join("exports com açúcar");
    let exportado = pai.join("Jogo Exportado");
    let rel_exp = exportar_anima_de(&anima, &projeto_path, &exportado)
        .expect("exportar para destino novo com espaço/acento");
    assert_eq!(rel_exp.cenas, 2);
    for arquivo in [
        "project.godot",
        "main.tscn",
        "cenas/casa.tscn",
        "scripts/main.gd",
        "scripts/casa.gd",
        "materiais/parede.tres",
        "texturas/parede.png",
    ] {
        assert!(
            exportado.join(arquivo).is_file(),
            "faltou {arquivo} no exportado"
        );
    }

    // O .tscn exportado reabre pelo mesmo fluxo: resolver projeto + reimportar.
    let casa_exportada = exportado.join("cenas/casa.tscn");
    let resolucao_exp = resolver_tscn(&casa_exportada).expect("resolver .tscn exportado");
    assert!(resolucao_exp.tem_projeto);
    assert_eq!(resolucao_exp.cena_res, "res://cenas/casa.tscn");
    let anima2 = temp.join("anima-reimportada");
    importar_godot(&resolucao_exp.raiz, &anima2).expect("reimportar exportado");
    let rel2 = encontrar_cena_por_res(&anima2.join("projeto.tanima"), &resolucao_exp.cena_res)
        .unwrap()
        .expect("cena exportada encontrada ao reimportar");
    let cena2: CenaAnima =
        serde_json::from_str(&fs::read_to_string(anima2.join(rel2)).unwrap()).unwrap();
    assert_eq!(cena2.nodes.len(), 3);
    let parede = cena2
        .nodes
        .iter()
        .find(|n| n.name == "Parede")
        .expect("nó Parede");
    assert!(parede.material.as_deref().unwrap().ends_with("parede.tmat"));

    // CLI `abrir` com projeto ancestral.
    let cli_dest = temp.join("cli-projeto");
    let saida = Command::new(env!("CARGO_BIN_EXE_godot-ponte"))
        .args(["abrir"])
        .arg(&casa)
        .arg(&cli_dest)
        .output()
        .expect("rodar CLI abrir");
    assert!(
        saida.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&saida.stderr)
    );
    let stdout = String::from_utf8_lossy(&saida.stdout);
    assert!(stdout.contains("abertura: 2 cena(s)"), "{stdout}");
    assert!(stdout.contains("cena: cenas/cenas/casa.tcena"), "{stdout}");
    assert!(cli_dest.join("projeto.tanima").is_file());
}

const ISOLADA_TSCN: &str = r#"[gd_scene load_steps=4 format=3 uid="uid://isolada"]

[ext_resource type="Script" path="res://scripts/cena.gd" id="1_script"]
[ext_resource type="Material" path="res://mat.tres" id="2_mat"]

[sub_resource type="BoxMesh" id="BoxMesh_caixa"]
size = Vector3(2, 1, 3)

[node name="CenaIsolada" type="Node3D"]
script = ExtResource("1_script")

[node name="Caixa" type="MeshInstance3D" parent="."]
mesh = SubResource("BoxMesh_caixa")
material_override = ExtResource("2_mat")
"#;

const ISOLADA_MAT: &str = r#"[gd_resource type="StandardMaterial3D" load_steps=2 format=3]

[ext_resource type="Texture2D" path="res://texturas/grade.png" id="1_tex"]

[resource]
albedo_color = Color(0.2, 0.4, 0.6, 1)
albedo_texture = ExtResource("1_tex")
"#;

const SHELL_TSCN: &str = r#"[gd_scene load_steps=2 format=3]

[ext_resource type="Script" path="res://scripts/shell.gd" id="1"]

[node name="Shell" type="Node3D"]
script = ExtResource("1")
"#;

#[test]
fn cena_isolada_sem_project_godot_importa_abre_e_exporta() {
    let temp = TempDir::nova("isolada");
    let raiz = temp.join("Minha Pasta com Ação");
    escrever_txt(&raiz, "cenas/Minha Cena.tscn", ISOLADA_TSCN);
    escrever_txt(&raiz, "scripts/cena.gd", "extends Node3D\n");
    escrever_txt(&raiz, "mat.tres", ISOLADA_MAT);
    escrever(&raiz, "texturas/grade.png", b"\x89PNG\r\n\x1a\ngrade");
    let tscn = raiz.join("cenas/Minha Cena.tscn");

    let resolucao = resolver_tscn(&tscn).expect("resolver cena isolada");
    assert!(!resolucao.tem_projeto, "não há project.godot ancestral");
    assert_eq!(resolucao.cena_res, "res://cenas/Minha Cena.tscn");
    assert_eq!(resolucao.raiz, fs::canonicalize(&raiz).unwrap());

    let anima = temp.join("anima-isolada");
    let rel = importar_cena_isolada(&tscn, &anima).expect("importar cena isolada");
    assert!(
        rel.avisos.iter().any(|a| a.contains("isolada")),
        "aviso de cena isolada: {:?}",
        rel.avisos
    );
    let projeto_path = anima.join("projeto.tanima");
    let projeto: ProjetoAnima =
        serde_json::from_str(&fs::read_to_string(&projeto_path).unwrap()).unwrap();
    assert_eq!(projeto.name, "Minha Cena");
    assert_eq!(projeto.main_scene, "cenas/cenas/Minha Cena.tcena");
    let meta: MetaProjetoGodot = meta_godot(&projeto.meta);
    assert_eq!(
        meta.origem.as_deref(),
        Some(fs::canonicalize(&raiz).unwrap().to_string_lossy().as_ref())
    );
    let achada = encontrar_cena_por_res(&projeto_path, "res://cenas/Minha Cena.tscn")
        .unwrap()
        .expect("cena isolada no projeto importado");
    assert_eq!(achada, "cenas/cenas/Minha Cena.tcena");
    let cena: CenaAnima =
        serde_json::from_str(&fs::read_to_string(anima.join(&achada)).unwrap()).unwrap();
    assert_eq!(cena.nodes.len(), 2);
    assert_eq!(cena.nodes[0].script.as_deref(), Some("scripts/cena.gd"));
    assert!(anima.join("scripts/cena.gd").is_file());
    assert!(anima.join("materiais/mat.tmat").is_file());
    assert!(anima.join("assets/texturas/grade.png").is_file());

    // Exportar o projeto isolado preserva a cena principal e reabre.
    let out = temp.join("exportada");
    exportar_anima_de(&anima, &projeto_path, &out).expect("exportar cena isolada");
    let pg =
        ProjetoGodot::analisar(&fs::read_to_string(out.join("project.godot")).unwrap()).unwrap();
    assert_eq!(pg.nome().as_deref(), Some("Minha Cena"));
    assert_eq!(
        pg.cena_principal().as_deref(),
        Some("res://cenas/Minha Cena.tscn")
    );
    assert!(out.join("cenas/Minha Cena.tscn").is_file());
    assert!(out.join("scripts/cena.gd").is_file());
    assert!(out.join("texturas/grade.png").is_file());

    // Cena shell (um nó com script) importa como shell detectável.
    escrever_txt(&raiz, "cenas/shell.tscn", SHELL_TSCN);
    escrever_txt(
        &raiz,
        "scripts/shell.gd",
        "extends Node3D\nfunc _ready():\n\tpass\n",
    );
    let shell = raiz.join("cenas/shell.tscn");
    let anima_shell = temp.join("anima-shell");
    importar_cena_isolada(&shell, &anima_shell).expect("importar cena shell");
    let rel_shell = encontrar_cena_por_res(
        &anima_shell.join("projeto.tanima"),
        "res://cenas/shell.tscn",
    )
    .unwrap()
    .expect("cena shell");
    let cena_shell: CenaAnima =
        serde_json::from_str(&fs::read_to_string(anima_shell.join(rel_shell)).unwrap()).unwrap();
    assert_eq!(cena_shell.nodes.len(), 1);
    assert!(cena_shell.nodes[0].script.is_some());

    // CLI `abrir` com cena isolada.
    let cli_dest = temp.join("cli-isolada");
    let saida = Command::new(env!("CARGO_BIN_EXE_godot-ponte"))
        .args(["abrir"])
        .arg(&tscn)
        .arg(&cli_dest)
        .output()
        .expect("rodar CLI abrir isolada");
    assert!(
        saida.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&saida.stderr)
    );
    let stdout = String::from_utf8_lossy(&saida.stdout);
    assert!(
        stdout.contains("cena: cenas/cenas/Minha Cena.tcena"),
        "{stdout}"
    );
    assert!(stdout.contains("isolado"), "{stdout}");

    // Erros claros, sem pânico.
    let inexistente = temp.join("nao-existe.tscn");
    assert!(resolver_tscn(&inexistente).is_err());
    let texto = temp.join("texto.txt");
    escrever_txt(&temp.path, "texto.txt", "oi");
    assert!(resolver_tscn(&texto).is_err());
    assert!(importar_cena_isolada(&inexistente, &temp.join("nunca")).is_err());
    let cli_erro = Command::new(env!("CARGO_BIN_EXE_godot-ponte"))
        .args(["abrir"])
        .arg(&inexistente)
        .arg(&temp.join("nunca"))
        .output()
        .unwrap();
    assert_eq!(cli_erro.status.code(), Some(1));
}

#[test]
fn exportar_anima_cena_de_exporta_so_a_cena_escolhida() {
    let temp = TempDir::nova("cena-unica");
    let godot = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/main_cases");
    let anima = temp.join("anima");
    importar_godot(&godot, &anima).expect("importar main_cases");
    let projeto_path = anima.join("projeto.tanima");
    let saida = temp.join("so-segunda");
    let rel = exportar_anima_cena_de(&anima, &projeto_path, "cenas/segunda.tcena", &saida)
        .expect("exportar só a segunda cena");
    assert_eq!(rel.cenas, 1);
    let pg =
        ProjetoGodot::analisar(&fs::read_to_string(saida.join("project.godot")).unwrap()).unwrap();
    assert_eq!(pg.cena_principal().as_deref(), Some("res://segunda.tscn"));
    assert!(saida.join("segunda.tscn").is_file());
    assert!(
        !saida.join("primeira.tscn").exists(),
        "a outra cena não deve ser exportada"
    );
    let reimport = temp.join("reimport");
    importar_godot(&saida, &reimport).expect("reimportar cena única");
    let achada = encontrar_cena_por_res(&reimport.join("projeto.tanima"), "res://segunda.tscn")
        .unwrap()
        .expect("segunda.tscn no reimport");
    assert!(reimport.join(achada).is_file());

    let erro = exportar_anima_cena_de(
        &anima,
        &projeto_path,
        "../fora.tcena",
        &temp.join("invalido"),
    )
    .unwrap_err();
    assert!(erro.to_string().contains("inválido"), "{erro}");
    let erro2 = exportar_anima_cena_de(
        &anima,
        &projeto_path,
        "cenas/nao_existe.tcena",
        &temp.join("invalido2"),
    )
    .unwrap_err();
    assert!(erro2.to_string().contains("não encontrada"), "{erro2}");
}
