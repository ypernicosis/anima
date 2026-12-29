//! Teste integrado do bake de runtime (`assar_cena_godot`) com um projeto
//! Godot mínimo cuja cena nasce em GDScript. Só roda se houver Godot instalado.

use godot_ponte::formato::{meta_godot, MetaNoGodot};
use godot_ponte::{assar_cena_godot, detectar_godot, importar_godot, CenaAnima};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static SEQ: AtomicU64 = AtomicU64::new(0);

struct Temp {
    path: PathBuf,
}

impl Drop for Temp {
    fn drop(&mut self) {
        let base = std::env::temp_dir().join("opencode");
        if self.path.starts_with(&base) && self.path != base {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

fn temp(nome: &str) -> Temp {
    let base = std::env::temp_dir().join("opencode");
    fs::create_dir_all(&base).unwrap();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    for _ in 0..1000 {
        let n = SEQ.fetch_add(1, Ordering::SeqCst);
        let p = base.join(format!(
            "godot-bake-{nome}-{}-{nanos}-{n}",
            std::process::id()
        ));
        if fs::create_dir(&p).is_ok() {
            return Temp { path: p };
        }
    }
    panic!("sem temp");
}

fn escrever(base: &Path, rel: &str, texto: &str) {
    let p = base.join(rel);
    if let Some(d) = p.parent() {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(p, texto).unwrap();
}

const SCRIPT: &str = r#"extends Node3D

func _ready() -> void:
	var mi := MeshInstance3D.new()
	mi.name = "Caixa"
	var box := BoxMesh.new()
	box.size = Vector3(2.0, 1.0, 3.0)
	mi.mesh = box
	var mat := StandardMaterial3D.new()
	mat.resource_name = "vermelho"
	mat.albedo_color = Color(0.8, 0.2, 0.1, 1.0)
	mat.roughness = 0.4
	mi.material_override = mat
	mi.position = Vector3(1.0, 2.0, 3.0)
	add_child(mi)
	var cam := Camera3D.new()
	cam.name = "Cam"
	cam.fov = 55.0
	cam.current = true
	add_child(cam)
	var luz := DirectionalLight3D.new()
	luz.name = "Sol"
	luz.light_energy = 1.5
	add_child(luz)
"#;

#[test]
fn bake_de_cena_gerada_em_runtime() {
    if detectar_godot().is_none() {
        eprintln!("skip: Godot não encontrado");
        return;
    }
    let dir = temp("fixture");
    let origem = dir.path.join("godot");
    escrever(
        &origem,
        "project.godot",
        "config_version=5\n\n[application]\n\nconfig/name=\"Bake Teste\"\nrun/main_scene=\"res://main.tscn\"\nconfig/features=PackedStringArray(\"4.7\")\n",
    );
    escrever(
        &origem,
        "main.tscn",
        "[gd_scene load_steps=2 format=3]\n\n[ext_resource type=\"Script\" path=\"res://main.gd\" id=\"1\"]\n\n[node name=\"Main\" type=\"Node3D\"]\nscript = ExtResource(\"1\")\n",
    );
    escrever(&origem, "main.gd", SCRIPT);
    let script_antes = fs::read(origem.join("main.gd")).unwrap();

    let anima = dir.path.join("anima");
    importar_godot(&origem, &anima).expect("importar fixture");
    let rel = assar_cena_godot(&origem, &anima, "res://main.tscn").expect("assar cena");
    assert!(rel.cena.ends_with("_assado.tcena"), "{}", rel.cena);
    assert!(rel.nos >= 4, "nós: {}", rel.nos);
    assert!(rel.malhas >= 1);
    assert_eq!(rel.materiais, 1);
    assert!(rel.avisos.is_empty(), "avisos: {:?}", rel.avisos);

    let cena: CenaAnima =
        serde_json::from_str(&fs::read_to_string(anima.join(&rel.cena)).unwrap()).unwrap();
    let nomes: Vec<&str> = cena.nodes.iter().map(|n| n.name.as_str()).collect();
    assert!(nomes.contains(&"Caixa"), "{nomes:?}");
    assert!(nomes.contains(&"Cam"));
    assert!(nomes.contains(&"Sol"));
    let caixa = cena.nodes.iter().find(|n| n.name == "Caixa").unwrap();
    assert_eq!(caixa.kind, "mesh_instance");
    let prim = caixa.primitive.as_ref().expect("primitiva BoxMesh");
    assert_eq!(prim.tipo, "BoxMesh");
    assert!(prim.properties.get("size").unwrap().contains("Vector3(2"));
    assert!((caixa.transform.translation[0] - 1.0).abs() < 1e-5);
    let mat_rel = caixa.material.as_deref().expect("material .tmat");
    let mat: Value =
        serde_json::from_str(&fs::read_to_string(anima.join(mat_rel)).unwrap()).unwrap();
    assert_eq!(mat["format"], "anima.material");
    assert_eq!(mat["name"], "vermelho");
    assert!((mat["roughness"].as_f64().unwrap() - 0.4).abs() < 1e-5);
    let cam = cena.nodes.iter().find(|n| n.name == "Cam").unwrap();
    assert_eq!(cam.kind, "camera");
    let cam_def = cam.camera.as_ref().unwrap();
    assert!((cam_def.fov - 55.0).abs() < 1e-4);
    assert!(cam_def.current);
    let sol = cena.nodes.iter().find(|n| n.name == "Sol").unwrap();
    assert_eq!(sol.kind, "directional_light");
    assert!((sol.light.as_ref().unwrap().energy - 1.5).abs() < 1e-4);
    let meta: MetaNoGodot = meta_godot(&caixa.meta);
    assert_eq!(meta.tipo.as_deref(), Some("MeshInstance3D"));

    let projeto: Value =
        serde_json::from_str(&fs::read_to_string(anima.join("projeto.tanima")).unwrap()).unwrap();
    assert!(projeto["scenes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s.as_str() == Some(rel.cena.as_str())));

    assert_eq!(fs::read(origem.join("main.gd")).unwrap(), script_antes);
}
