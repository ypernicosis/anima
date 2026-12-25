//! Testes de integração da ponte: fixture Godot -> Anima -> Godot -> Anima,
//! projeto Anima escrito à mão, CLI e proteções de destino.

use godot_ponte::documento::{Bloco, Campo, Documento};
use godot_ponte::formato::{meta_godot, MetaCenaGodot, MetaNoGodot};
use godot_ponte::projeto_godot::ProjetoGodot;
use godot_ponte::recurso::RecursoTexto;
use godot_ponte::{
    exportar_anima, exportar_anima_de, importar_godot, CenaAnima, MaterialAnima, NoAnima,
    ProjetoAnima, Relatorio, Variant,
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
            let candidato = base.join(format!(
                "godot-ponte-test-{nome}-{pid}-{nanos}-{tentativa}-{n}"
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

fn escrever(base: &Path, rel: &str, conteudo: &[u8]) {
    let alvo = base.join(rel);
    if let Some(pai) = alvo.parent() {
        fs::create_dir_all(pai).expect("criar pasta do fixture");
    }
    fs::write(&alvo, conteudo).expect("escrever arquivo do fixture");
}

fn escrever_txt(base: &Path, rel: &str, texto: &str) {
    escrever(base, rel, texto.as_bytes());
}

fn perto(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1e-4
}

fn perto3(a: [f32; 3], b: [f32; 3]) -> bool {
    perto(a[0], b[0]) && perto(a[1], b[1]) && perto(a[2], b[2])
}

fn perto4(a: [f32; 4], b: [f32; 4]) -> bool {
    perto(a[0], b[0]) && perto(a[1], b[1]) && perto(a[2], b[2]) && perto(a[3], b[3])
}

fn no_por_nome<'a>(cena: &'a CenaAnima, nome: &str) -> &'a NoAnima {
    cena.nodes
        .iter()
        .find(|n| n.name == nome)
        .unwrap_or_else(|| panic!("nó {nome:?} não encontrado"))
}

fn nome_do_pai<'a>(cena: &'a CenaAnima, no: &NoAnima) -> Option<&'a str> {
    no.parent
        .as_ref()
        .and_then(|id| cena.nodes.iter().find(|n| &n.id == id))
        .map(|n| n.name.as_str())
}

fn ler_texto(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("ler {}: {e}", path.display()))
}

const PROJETO_GODOT: &str = r#"; Engine configuration file.
; Fixture da ponte Godot <-> Anima

config_version=5

[application]

config/name="Fixture — Ponte"
run/main_scene="res://main.tscn"
config/features=PackedStringArray("4.7", "Forward Plus")

[display]

window/size/viewport_width=1280
window/size/viewport_height=720

[physics]

3d/default_gravity=12.5

[rendering]

anti_aliasing/quality/msaa_3d=2

[secao_desconhecida]

chave/especial=Vector3(1, 2, 3)
"#;

const MAIN_TSCN: &str = r#"[gd_scene load_steps=10 format=3 uid="uid://mainuid"]

[ext_resource type="Script" path="res://scripts/player.gd" id="1_player"]

[ext_resource type="ArrayMesh" path="res://assets/box.glb" id="2_mesh"]

[ext_resource type="Material" path="res://materials/steel.tres" id="3_steel"]

[ext_resource type="PackedScene" path="res://props/crate.tscn" id="4_crate"]

[sub_resource type="StandardMaterial3D" id="StandardMaterial3D_inline"]
albedo_color = Color(0.1, 0.9, 0.2, 1)
metallic = 0.1
roughness = 0.6
emission_enabled = false

[sub_resource type="BoxShape3D" id="BoxShape3D_body"]
size = Vector3(0.8, 1.8, 0.8)

[sub_resource type="SphereShape3D" id="SphereShape3D_pickup"]
radius = 0.75

[sub_resource type="BoxMesh" id="BoxMesh_piso"]
size = Vector3(10, 0.2, 10)
material = SubResource("StandardMaterial3D_inline")

[sub_resource type="Environment" id="Environment_ceu"]
background_mode = 2
ambient_light_color = Color(0.4, 0.5, 0.6, 1)

[node name="Main" type="Node3D"]
script = ExtResource("1_player")
metadata/_edit_group_ = true

[node name="Player" type="CharacterBody3D" parent="." groups=["player", "equipe"]]
transform = Transform3D(0.875, 0, 0.48412296, 0, 1, 0, -0.48412296, 0, 0.875, 1, 2, 3)
visible = false
script = ExtResource("1_player")
motion_mode = 1
floor_snap_length = 0.25
custom_unknown = Vector3(1, 2, 3)

[node name="Corpo" type="CollisionShape3D" parent="Player"]
shape = SubResource("BoxShape3D_body")

[node name="Visual" type="MeshInstance3D" parent="Player"]
mesh = ExtResource("2_mesh")
material_override = ExtResource("3_steel")
surface_material_override/0 = SubResource("StandardMaterial3D_inline")
cast_shadow = 2

[node name="Camera" type="Camera3D" parent="."]
transform = Transform3D(1, 0, 0, 0, 0.7071068, 0.7071068, 0, -0.7071068, 0.7071068, 0, 4, 8)
current = true
fov = 60.0
near = 0.1
far = 500.0

[node name="Sol" type="DirectionalLight3D" parent="."]
light_color = Color(1, 0.95, 0.8, 1)
light_energy = 1.5
shadow_enabled = true
directional_shadow_mode = 2

[node name="Luz" type="OmniLight3D" parent="."]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 2, 3, 4)
light_energy = 2.0
omni_range = 8.5
omni_attenuation = 1.25

[node name="Lanterna" type="SpotLight3D" parent="."]
spot_range = 12.0
spot_angle = 30.0
spot_attenuation = 0.75
spot_angle_attenuation = 1.5
shadow_enabled = true

[node name="Piso" type="StaticBody3D" parent="."]

[node name="PisoForma" type="CollisionShape3D" parent="Piso"]
shape = SubResource("BoxShape3D_body")

[node name="Caixa" type="RigidBody3D" parent="."]
mass = 2.5
freeze = true
gravity_scale = 0.5
linear_damp = 0.2

[node name="Area" type="Area3D" parent="."]
monitoring = false
priority = 3

[node name="Coletavel" type="Area3D" parent="Area"]
monitorable = false

[node name="ColetavelForma" type="CollisionShape3D" parent="Area/Coletavel"]
shape = SubResource("SphereShape3D_pickup")

[node name="Ceu" type="WorldEnvironment" parent="."]
environment = SubResource("Environment_ceu")

[node name="Marca" type="Marker3D" parent="Player"]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 2, 0)

[node name="Primitivo" type="MeshInstance3D" parent="."]
mesh = SubResource("BoxMesh_piso")
position = Vector3(0, 1, 0)

[node name="Particulas" type="GPUParticles3D" parent="."]
emitting = true
amount = 16

[node name="Crate" parent="." instance=ExtResource("4_crate")]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 5, 0, 5)

[connection signal="body_entered" from="Player" to="." method="_on_jogador_corpo_entrou"]
[editable path="Crate"]
"#;

const CRATE_TSCN: &str = r#"[gd_scene load_steps=2 format=3]

[ext_resource type="Script" path="res://scripts/player.gd" id="1"]

[node name="Crate" type="StaticBody3D"]
script = ExtResource("1")
"#;

const STEEL_TRES: &str = r#"[gd_resource type="StandardMaterial3D" load_steps=2 format=3 uid="uid://steeluid"]

[ext_resource type="Texture2D" path="res://assets/steel_albedo.png" id="1_tex"]

[resource]
albedo_color = Color(0.7, 0.1, 0.1, 1)
metallic = 0.85
roughness = 0.3
emission_enabled = true
emission = Color(0.2, 0.05, 0, 1)
albedo_texture = ExtResource("1_tex")
uv1_scale = Vector3(2, 2, 2)
"#;

const ORM_TRES: &str = r#"[gd_resource type="ORMMaterial3D" format=3]

[resource]
albedo_color = Color(0.5, 0.6, 0.7, 1)
metallic = 1.0
roughness = 0.5
orm_texture = null
"#;

const ENV_TRES: &str = r#"[gd_resource type="Environment" format=3]

[resource]
background_mode = 2
"#;

const PLUGIN_CFG: &str = r#"[plugin]

name="Meu Plugin"
description="Plugin de teste"
author="Anima"
version="1.0"
script="plugin.gd"
"#;

const PLUGIN_GD: &str = "extends EditorPlugin\nfunc _enter_tree():\n\tpass\n";

const PLUGIN_TSCN: &str = "[gd_scene format=3]\n\n[node name=\"UI\" type=\"Control\"]\n";

const PLAYER_GD: &str = "extends CharacterBody3D\n\nfunc _ready():\n\tpass\n";

fn criar_fixture_godot(godot: &Path) {
    escrever_txt(godot, "project.godot", PROJETO_GODOT);
    escrever_txt(godot, "main.tscn", MAIN_TSCN);
    escrever_txt(godot, "props/crate.tscn", CRATE_TSCN);
    escrever_txt(godot, "materials/steel.tres", STEEL_TRES);
    escrever_txt(godot, "materials/orm.tres", ORM_TRES);
    escrever_txt(godot, "recursos/env.tres", ENV_TRES);
    escrever_txt(godot, "scripts/player.gd", PLAYER_GD);
    escrever_txt(godot, "shaders/fog.gdshader", "shader_type fog;\n");
    escrever_txt(godot, "root_extra.json", "{\"oi\": true}\n");
    escrever(godot, "assets/box.glb", b"glTF\x02\x00\x00\x00fixture");
    escrever_txt(
        godot,
        "assets/box.glb.import",
        "[remap]\n\nimporter=\"scene\"\n",
    );
    escrever(
        godot,
        "assets/steel_albedo.png",
        b"\x89PNG\r\n\x1a\nfixture",
    );
    escrever(godot, "assets/shot.ogg", b"OggS\x00fixture");
    escrever_txt(
        godot,
        "assets/model.gltf",
        "{\"asset\":{\"version\":\"2.0\"}}\n",
    );
    escrever(godot, "assets/model.bin", b"\x00\x01\x02\x03bin");
    escrever(godot, "recursos/opaco.res", b"RSCC\x02\x00\x00\x00opaco");
    escrever_txt(godot, "addons/meu_plugin/plugin.cfg", PLUGIN_CFG);
    escrever_txt(godot, "addons/meu_plugin/plugin.gd", PLUGIN_GD);
    escrever_txt(godot, "addons/meu_plugin/ui.tscn", PLUGIN_TSCN);
}

fn conferir_importacao_fixture(anima: &Path, relatorio: &Relatorio) {
    assert_eq!(relatorio.cenas, 2, "2 cenas convertidas (main e crate)");
    assert_eq!(relatorio.nos, 20, "19 nós em main + 1 em crate");
    assert_eq!(relatorio.materiais, 3, "steel + orm + material inline");
    assert_eq!(relatorio.recursos_opacos, 1);
    assert_eq!(relatorio.assets_copiados, 14, "assets copiados");
    assert!(
        relatorio.avisos.iter().any(|a| a.contains(".res")),
        "aviso de .res opaco: {:?}",
        relatorio.avisos
    );
    assert!(
        relatorio
            .avisos
            .iter()
            .any(|a| a.contains("GPUParticles3D")),
        "aviso de tipo não mapeado: {:?}",
        relatorio.avisos
    );

    // Estrutura do projeto .tanima
    let projeto_txt = ler_texto(&anima.join("projeto.tanima"));
    let projeto_valor: serde_json::Value = serde_json::from_str(&projeto_txt).unwrap();
    assert_eq!(projeto_valor["format"], "anima.projeto");
    assert_eq!(projeto_valor["version"], 1);
    assert_eq!(projeto_valor["name"], "Fixture — Ponte");
    assert_eq!(projeto_valor["main_scene"], "cenas/main.tcena");
    assert_eq!(projeto_valor["assets_dir"], "assets");
    assert_eq!(projeto_valor["physics"]["gravity"], 12.5);
    assert_eq!(
        projeto_valor["meta"]["godot"]["assets"]
            .as_array()
            .unwrap()
            .len(),
        relatorio.assets_copiados
    );
    assert_eq!(
        projeto_valor["scenes"],
        serde_json::json!(["cenas/main.tcena", "cenas/props/crate.tcena"])
    );
    let projeto: ProjetoAnima = serde_json::from_str(&projeto_txt).unwrap();
    assert!(projeto.validar().is_ok());
    conferir_materiais_importados(anima);
    conferir_assets_importados(anima);
}

fn conferir_materiais_importados(anima: &Path) {
    let steel: MaterialAnima =
        serde_json::from_str(&ler_texto(&anima.join("materiais/materials/steel.tmat"))).unwrap();
    assert_eq!(steel.format, "anima.material");
    assert_eq!(steel.version, 1);
    assert_eq!(steel.name, "steel");
    assert!(perto4(steel.albedo, [0.7, 0.1, 0.1, 1.0]));
    assert_eq!(
        steel.albedo_texture.as_deref(),
        Some("assets/steel_albedo.png")
    );
    assert!(perto(steel.metallic, 0.85));
    assert!(perto(steel.roughness, 0.3));
    assert!(perto3(steel.emission, [0.2, 0.05, 0.0]));
    let meta_steel = meta_godot::<godot_ponte::MetaMaterialGodot>(&steel.meta);
    assert_eq!(meta_steel.resource_type, "StandardMaterial3D");
    assert_eq!(
        meta_steel.path.as_deref(),
        Some("res://materials/steel.tres")
    );
    assert!(meta_steel
        .properties
        .iter()
        .any(|p| p.key == "uv1_scale" && p.raw == "Vector3(2, 2, 2)"));

    let orm: MaterialAnima =
        serde_json::from_str(&ler_texto(&anima.join("materiais/materials/orm.tmat"))).unwrap();
    assert!(perto4(orm.albedo, [0.5, 0.6, 0.7, 1.0]));
    assert!(perto(orm.metallic, 1.0));
    assert!(perto(orm.roughness, 0.5));
    assert_eq!(orm.albedo_texture, None);
    let meta_orm = meta_godot::<godot_ponte::MetaMaterialGodot>(&orm.meta);
    assert_eq!(meta_orm.resource_type, "ORMMaterial3D");

    let inline: MaterialAnima = serde_json::from_str(&ler_texto(
        &anima.join("materiais/main__StandardMaterial3D_inline.tmat"),
    ))
    .unwrap();
    assert!(perto4(inline.albedo, [0.1, 0.9, 0.2, 1.0]));
    assert!(perto(inline.metallic, 0.1));
    assert!(perto(inline.roughness, 0.6));
    assert_eq!(inline.emission, [0.0, 0.0, 0.0]);
    let meta_inline = meta_godot::<godot_ponte::MetaMaterialGodot>(&inline.meta);
    assert_eq!(meta_inline.inline_scene.as_deref(), Some("res://main.tscn"));
    assert_eq!(
        meta_inline.inline_id.as_deref(),
        Some("StandardMaterial3D_inline")
    );
    assert!(meta_inline.path.is_none());
}

fn conferir_assets_importados(anima: &Path) {
    assert_eq!(
        fs::read(anima.join("scripts/player.gd")).unwrap(),
        PLAYER_GD.as_bytes()
    );
    assert_eq!(
        fs::read(anima.join("assets/box.glb")).unwrap(),
        b"glTF\x02\x00\x00\x00fixture"
    );
    assert_eq!(
        fs::read(anima.join("assets/recursos/opaco.res")).unwrap(),
        b"RSCC\x02\x00\x00\x00opaco"
    );
    assert_eq!(
        fs::read(anima.join("assets/recursos/env.tres")).unwrap(),
        ENV_TRES.as_bytes()
    );
    // Plugin copiado inteiro como asset, inclusive o .tscn sem conversão.
    assert_eq!(
        fs::read(anima.join("assets/addons/meu_plugin/ui.tscn")).unwrap(),
        PLUGIN_TSCN.as_bytes()
    );
    assert!(anima.join("assets/shaders/fog.gdshader").is_file());
    assert!(anima.join("assets/root_extra.json").is_file());
    assert!(anima.join("assets/model.bin").is_file());
    assert!(!anima.join("cenas/addons").exists());
}

fn conferir_cena_main(cena: &CenaAnima) {
    assert_eq!(cena.format, "anima.cena");
    assert_eq!(cena.version, 1);
    assert_eq!(cena.name, "Main");
    assert_eq!(cena.nodes.len(), 19);

    let main = no_por_nome(cena, "Main");
    assert_eq!(main.kind, "node3d");
    assert_eq!(main.parent, None);
    assert_eq!(main.script.as_deref(), Some("scripts/player.gd"));
    assert!(main.visible);

    let player = no_por_nome(cena, "Player");
    assert_eq!(player.kind, "character_body");
    assert_eq!(nome_do_pai(cena, player), Some("Main"));
    assert!(perto3(player.transform.translation, [1.0, 2.0, 3.0]));
    assert!(perto4(
        player.transform.rotation,
        [0.0, 0.25, 0.0, 0.9682458]
    ));
    assert!(perto3(player.transform.scale, [1.0, 1.0, 1.0]));
    assert!(!player.visible);
    assert_eq!(player.script.as_deref(), Some("scripts/player.gd"));
    let corpo_jogador = player.body.as_ref().expect("body do CharacterBody3D");
    assert_eq!(corpo_jogador.motion_mode, Some(1));
    assert_eq!(corpo_jogador.floor_snap_length, Some(0.25));
    assert_eq!(corpo_jogador.max_slides, Some(4));
    assert_eq!(corpo_jogador.up_direction, Some([0.0, 1.0, 0.0]));
    let meta_player = meta_godot::<MetaNoGodot>(&player.meta);
    assert_eq!(meta_player.tipo.as_deref(), Some("CharacterBody3D"));
    assert!(meta_player
        .header_extra
        .iter()
        .any(|c| c.key == "groups" && c.raw == "[\"player\", \"equipe\"]"));
    assert!(meta_player
        .properties
        .iter()
        .any(|p| p.key == "custom_unknown" && p.raw == "Vector3(1, 2, 3)"));

    let corpo = no_por_nome(cena, "Corpo");
    assert_eq!(corpo.kind, "collision_shape");
    assert_eq!(nome_do_pai(cena, corpo), Some("Player"));
    let col = corpo.collision.as_ref().expect("collision");
    assert_eq!(col.shape, "box");
    assert!(perto3(col.size.unwrap(), [0.8, 1.8, 0.8]));

    let visual = no_por_nome(cena, "Visual");
    assert_eq!(visual.kind, "mesh_instance");
    assert_eq!(nome_do_pai(cena, visual), Some("Player"));
    assert_eq!(visual.mesh.as_deref(), Some("assets/box.glb"));
    assert_eq!(
        visual.material.as_deref(),
        Some("materiais/materials/steel.tmat")
    );
    let meta_visual = meta_godot::<MetaNoGodot>(&visual.meta);
    assert_eq!(meta_visual.materials.len(), 2);
    assert_eq!(meta_visual.materials[0].property, "material_override");
    assert_eq!(
        meta_visual.materials[0].tmat,
        "materiais/materials/steel.tmat"
    );
    assert_eq!(
        meta_visual.materials[1].property,
        "surface_material_override/0"
    );
    assert_eq!(
        meta_visual.materials[1].tmat,
        "materiais/main__StandardMaterial3D_inline.tmat"
    );

    let camera = no_por_nome(cena, "Camera");
    assert_eq!(camera.kind, "camera");
    assert!(perto3(camera.transform.translation, [0.0, 4.0, 8.0]));
    let cam = camera.camera.as_ref().expect("camera");
    assert!(perto(cam.fov, 60.0));
    assert!(perto(cam.near, 0.1));
    assert!(perto(cam.far, 500.0));
    assert!(cam.current);
    assert_eq!(cam.projection, "perspective");

    let sol = no_por_nome(cena, "Sol");
    assert_eq!(sol.kind, "directional_light");
    let luz_sol = sol.light.as_ref().expect("luz direcional");
    assert!(perto3(luz_sol.color, [1.0, 0.95, 0.8]));
    assert!(perto(luz_sol.energy, 1.5));
    assert!(luz_sol.shadow_enabled);
    assert_eq!(luz_sol.range, None);

    let luz = no_por_nome(cena, "Luz");
    assert_eq!(luz.kind, "omni_light");
    let luz_omni = luz.light.as_ref().expect("omni");
    assert_eq!(luz_omni.range, Some(8.5));
    assert_eq!(luz_omni.attenuation, Some(1.25));

    let lanterna = no_por_nome(cena, "Lanterna");
    assert_eq!(lanterna.kind, "spot_light");
    let luz_spot = lanterna.light.as_ref().expect("spot");
    assert_eq!(luz_spot.range, Some(12.0));
    assert_eq!(luz_spot.spot_angle, Some(30.0));
    assert_eq!(luz_spot.attenuation, Some(0.75));
    assert_eq!(luz_spot.spot_angle_attenuation, Some(1.5));

    let piso = no_por_nome(cena, "Piso");
    assert_eq!(piso.kind, "static_body");
    assert!(piso.body.is_some());

    let caixa = no_por_nome(cena, "Caixa");
    assert_eq!(caixa.kind, "rigid_body");
    let corpo_caixa = caixa.body.as_ref().expect("rigid");
    assert_eq!(corpo_caixa.mass, Some(2.5));
    assert_eq!(corpo_caixa.freeze, Some(true));
    assert_eq!(corpo_caixa.gravity_scale, Some(0.5));
    assert_eq!(corpo_caixa.linear_damp, Some(0.2));

    let area = no_por_nome(cena, "Area");
    assert_eq!(area.kind, "area");
    let corpo_area = area.body.as_ref().expect("area");
    assert_eq!(corpo_area.monitoring, Some(false));
    assert_eq!(corpo_area.priority, Some(3));
    let coletavel = no_por_nome(cena, "Coletavel");
    assert_eq!(nome_do_pai(cena, coletavel), Some("Area"));
    assert_eq!(coletavel.body.as_ref().unwrap().monitorable, Some(false));
    let coletavel_forma = no_por_nome(cena, "ColetavelForma");
    assert_eq!(nome_do_pai(cena, coletavel_forma), Some("Coletavel"));
    let col_esfera = coletavel_forma.collision.as_ref().expect("esfera");
    assert_eq!(col_esfera.shape, "sphere");
    assert_eq!(col_esfera.radius, Some(0.75));

    let ceu = no_por_nome(cena, "Ceu");
    assert_eq!(ceu.kind, "environment");
    let meta_ceu = meta_godot::<MetaNoGodot>(&ceu.meta);
    assert_eq!(
        meta_ceu
            .properties
            .iter()
            .filter(|p| p.key == "environment")
            .count(),
        1
    );
    assert_eq!(
        meta_ceu
            .properties
            .iter()
            .find(|p| p.key == "environment")
            .unwrap()
            .raw,
        "SubResource(\"Environment_ceu\")"
    );

    let marca = no_por_nome(cena, "Marca");
    assert_eq!(marca.kind, "marker");
    assert_eq!(nome_do_pai(cena, marca), Some("Player"));
    assert!(perto3(marca.transform.translation, [0.0, 2.0, 0.0]));

    let primitivo = no_por_nome(cena, "Primitivo");
    assert_eq!(primitivo.kind, "mesh_instance");
    assert_eq!(primitivo.mesh, None);
    let prim = primitivo.primitive.as_ref().expect("primitive");
    assert_eq!(prim.tipo, "BoxMesh");
    assert_eq!(
        prim.properties.get("size").map(String::as_str),
        Some("Vector3(10, 0.2, 10)")
    );
    let meta_prim = meta_godot::<MetaNoGodot>(&primitivo.meta);
    assert_eq!(meta_prim.primitive_id.as_deref(), Some("BoxMesh_piso"));
    assert!(meta_prim
        .properties
        .iter()
        .any(|p| p.key == "position" && p.raw == "Vector3(0, 1, 0)"));

    let particulas = no_por_nome(cena, "Particulas");
    assert_eq!(particulas.kind, "node3d");
    let meta_part = meta_godot::<MetaNoGodot>(&particulas.meta);
    assert_eq!(meta_part.tipo.as_deref(), Some("GPUParticles3D"));
    assert!(meta_part
        .properties
        .iter()
        .any(|p| p.key == "amount" && p.raw == "16"));

    let caixote = no_por_nome(cena, "Crate");
    assert_eq!(caixote.kind, "node3d");
    assert_eq!(nome_do_pai(cena, caixote), Some("Main"));
    assert!(perto3(caixote.transform.translation, [5.0, 0.0, 5.0]));
    let meta_crate = meta_godot::<MetaNoGodot>(&caixote.meta);
    assert!(meta_crate
        .header_extra
        .iter()
        .any(|c| c.key == "instance" && c.raw == "ExtResource(\"4_crate\")"));

    let meta_cena = meta_godot::<MetaCenaGodot>(&cena.meta);
    assert_eq!(meta_cena.path, "res://main.tscn");
    assert_eq!(meta_cena.ext_resources.len(), 4);
    assert_eq!(meta_cena.sub_resources.len(), 5);
    assert_eq!(meta_cena.extra_blocks.len(), 2);
    assert!(meta_cena
        .extra_blocks
        .iter()
        .any(|b| b.contains("[connection")));
    assert!(meta_cena
        .extra_blocks
        .iter()
        .any(|b| b.contains("[editable")));
    assert!(meta_cena
        .header_attrs
        .iter()
        .any(|a| a.key == "uid" && a.raw == "\"uid://mainuid\""));
}

fn carregar_cena(anima: &Path, rel: &str) -> CenaAnima {
    serde_json::from_str(&ler_texto(&anima.join(rel))).expect("cena Anima")
}

fn conferir_exportacao_fixture(origem: &Path, exportado: &Path, rel_exp: &Relatorio) {
    assert_eq!(rel_exp.cenas, 2);
    assert_eq!(rel_exp.nos, 20);
    assert_eq!(rel_exp.materiais, 3);
    assert_eq!(rel_exp.recursos_opacos, 1);
    assert_eq!(rel_exp.assets_copiados, 14, "mesmos assets da importação");

    // project.godot preserva seções desconhecidas, features, gravidade e nome
    let projeto_txt = ler_texto(&exportado.join("project.godot"));
    let pg = ProjetoGodot::analisar(&projeto_txt).unwrap();
    assert_eq!(pg.nome().as_deref(), Some("Fixture — Ponte"));
    assert_eq!(pg.cena_principal().as_deref(), Some("res://main.tscn"));
    assert_eq!(pg.gravidade(), Some(12.5));
    assert_eq!(pg.features().unwrap(), ["4.7", "Forward Plus"]);
    assert_eq!(
        pg.obter("rendering", "anti_aliasing/quality/msaa_3d"),
        Some("2")
    );
    assert_eq!(
        pg.obter("secao_desconhecida", "chave/especial"),
        Some("Vector3(1, 2, 3)")
    );
    assert!(projeto_txt.contains("; Fixture da ponte Godot <-> Anima"));

    // main.tscn válido e fiel
    let main_txt = ler_texto(&exportado.join("main.tscn"));
    let doc = Documento::analisar(&main_txt).unwrap();
    let cab = &doc.blocos[0];
    assert_eq!(cab.tag, "gd_scene");
    assert_eq!(cab.atributo("format").and_then(Campo::i64), Some(3));
    let load_steps = cab.atributo("load_steps").and_then(Campo::i64).unwrap();
    let n_ext = doc
        .blocos
        .iter()
        .filter(|b| b.tag == "ext_resource")
        .count() as i64;
    let n_sub = doc
        .blocos
        .iter()
        .filter(|b| b.tag == "sub_resource")
        .count() as i64;
    assert_eq!(load_steps, 1 + n_ext + n_sub);
    assert_eq!(cab.atributo_texto("uid"), Some("uid://mainuid"));
    assert_eq!(
        doc.blocos.iter().filter(|b| b.tag == "node").count(),
        19,
        "todos os nós emitidos"
    );
    assert!(doc.blocos.iter().any(|b| b.tag == "connection"));
    assert!(doc.blocos.iter().any(|b| b.tag == "editable"));

    let ext_script = doc
        .blocos
        .iter()
        .filter(|b| b.tag == "ext_resource")
        .find(|b| b.atributo_texto("id") == Some("1_player"))
        .expect("ext_resource do script com id original");
    assert_eq!(ext_script.atributo_texto("type"), Some("Script"));
    assert_eq!(
        ext_script.atributo_texto("path"),
        Some("res://scripts/player.gd")
    );
    assert!(doc
        .blocos
        .iter()
        .filter(|b| b.tag == "ext_resource")
        .any(|b| b.atributo_texto("id") == Some("2_mesh")
            && b.atributo_texto("path") == Some("res://assets/box.glb")));
    assert!(doc
        .blocos
        .iter()
        .filter(|b| b.tag == "ext_resource")
        .any(|b| b.atributo_texto("id") == Some("3_steel")
            && b.atributo_texto("path") == Some("res://materials/steel.tres")));
    assert!(doc
        .blocos
        .iter()
        .filter(|b| b.tag == "ext_resource")
        .any(|b| b.atributo_texto("id") == Some("4_crate")
            && b.atributo_texto("path") == Some("res://props/crate.tscn")));

    let node_blocos: Vec<&Bloco> = doc.blocos.iter().filter(|b| b.tag == "node").collect();
    let bloco_nome = |nome: &str| -> &Bloco {
        node_blocos
            .iter()
            .copied()
            .find(|b| b.atributo_texto("name") == Some(nome))
            .unwrap_or_else(|| panic!("nó {nome} não exportado"))
    };
    let raiz = &node_blocos[0];
    assert_eq!(raiz.atributo_texto("name"), Some("Main"));
    assert_eq!(raiz.atributo_texto("type"), Some("Node3D"));
    assert_eq!(raiz.atributo("parent"), None);
    assert_eq!(
        raiz.propriedade("script").and_then(Campo::ext_id),
        Some("1_player")
    );
    assert_eq!(
        raiz.propriedade("metadata/_edit_group_")
            .and_then(|c| c.booleano()),
        Some(true)
    );

    let player = bloco_nome("Player");
    assert_eq!(player.atributo_texto("type"), Some("CharacterBody3D"));
    assert_eq!(player.atributo_texto("parent"), Some("."));
    assert_eq!(
        player.atributo("groups").unwrap().bruto,
        "[\"player\", \"equipe\"]"
    );
    let t_player = player
        .propriedade("transform")
        .and_then(|c| c.valor.as_transform3d())
        .expect("transform do Player");
    let t_esperado = [
        0.875,
        0.0,
        0.48412296,
        0.0,
        1.0,
        0.0,
        -0.48412296,
        0.0,
        0.875,
        1.0,
        2.0,
        3.0,
    ];
    for (a, b) in t_player.iter().zip(t_esperado.iter()) {
        assert!(perto(*a, *b), "{a} != {b} em {t_player:?}");
    }
    assert_eq!(
        player.propriedade("visible").and_then(|c| c.booleano()),
        Some(false)
    );
    assert_eq!(
        player.propriedade("script").and_then(Campo::ext_id),
        Some("1_player")
    );
    assert_eq!(
        player.propriedade("motion_mode").and_then(Campo::i64),
        Some(1)
    );
    assert_eq!(
        player.propriedade("custom_unknown").unwrap().bruto,
        "Vector3(1, 2, 3)"
    );

    let visual = bloco_nome("Visual");
    assert_eq!(
        visual.propriedade("mesh").and_then(Campo::ext_id),
        Some("2_mesh")
    );
    assert_eq!(
        visual
            .propriedade("material_override")
            .and_then(Campo::ext_id),
        Some("3_steel")
    );
    assert_eq!(
        visual
            .propriedade("surface_material_override/0")
            .and_then(Campo::sub_id),
        Some("StandardMaterial3D_inline")
    );
    assert_eq!(
        visual.propriedade("cast_shadow").and_then(Campo::i64),
        Some(2)
    );

    let corpo = bloco_nome("Corpo");
    assert_eq!(corpo.atributo_texto("parent"), Some("Player"));
    assert_eq!(
        corpo.propriedade("shape").and_then(Campo::sub_id),
        Some("BoxShape3D_body")
    );

    let caixote = bloco_nome("Crate");
    assert_eq!(
        caixote.atributo("type"),
        None,
        "nó instanciado não tem type"
    );
    assert_eq!(
        caixote.atributo("instance").unwrap().bruto,
        "ExtResource(\"4_crate\")"
    );
    assert_eq!(caixote.atributo_texto("parent"), Some("."));

    let ceu = bloco_nome("Ceu");
    assert_eq!(ceu.atributo_texto("type"), Some("WorldEnvironment"));
    assert_eq!(
        ceu.propriedade("environment").and_then(Campo::sub_id),
        Some("Environment_ceu")
    );

    let sub_inline = doc
        .blocos
        .iter()
        .find(|b| {
            b.tag == "sub_resource" && b.atributo_texto("id") == Some("StandardMaterial3D_inline")
        })
        .expect("material inline regenerado como sub_resource");
    assert_eq!(
        sub_inline.atributo_texto("type"),
        Some("StandardMaterial3D")
    );
    let albedo = sub_inline
        .propriedade("albedo_color")
        .unwrap()
        .valor
        .as_color()
        .unwrap();
    assert!(perto4(albedo, [0.1, 0.9, 0.2, 1.0]));
    assert_eq!(
        sub_inline
            .propriedade("emission_enabled")
            .and_then(|c| c.booleano()),
        Some(false)
    );

    // .tres dos materiais externos
    let steel_txt = ler_texto(&exportado.join("materials/steel.tres"));
    let recurso = RecursoTexto::analisar(&steel_txt).unwrap();
    assert_eq!(recurso.tipo(), Some("StandardMaterial3D"));
    assert_eq!(
        recurso.cabecalho().unwrap().atributo_texto("uid"),
        Some("uid://steeluid")
    );
    let ext = recurso.ext_resources();
    assert_eq!(ext.len(), 1);
    assert_eq!(ext[0].path, "res://assets/steel_albedo.png");
    let res = recurso.bloco_resource().unwrap();
    assert!(perto4(
        res.propriedade("albedo_color")
            .unwrap()
            .valor
            .as_color()
            .unwrap(),
        [0.7, 0.1, 0.1, 1.0]
    ));
    assert!(perto(
        res.propriedade("metallic").unwrap().f32().unwrap(),
        0.85
    ));
    assert!(perto(
        res.propriedade("roughness").unwrap().f32().unwrap(),
        0.3
    ));
    assert_eq!(
        res.propriedade("emission_enabled")
            .and_then(|c| c.booleano()),
        Some(true)
    );
    assert!(perto4(
        res.propriedade("emission")
            .unwrap()
            .valor
            .as_color()
            .unwrap(),
        [0.2, 0.05, 0.0, 1.0]
    ));
    assert_eq!(
        res.propriedade("albedo_texture").and_then(Campo::ext_id),
        Some("1_tex")
    );
    assert_eq!(
        res.propriedade("uv1_scale").unwrap().bruto,
        "Vector3(2, 2, 2)"
    );

    let orm_txt = ler_texto(&exportado.join("materials/orm.tres"));
    let rec_orm = RecursoTexto::analisar(&orm_txt).unwrap();
    assert_eq!(rec_orm.tipo(), Some("ORMMaterial3D"));
    assert!(perto(
        rec_orm
            .bloco_resource()
            .unwrap()
            .propriedade("metallic")
            .unwrap()
            .f32()
            .unwrap(),
        1.0
    ));

    // assets restaurados nos caminhos originais, byte a byte
    assert_eq!(
        fs::read(exportado.join("scripts/player.gd")).unwrap(),
        PLAYER_GD.as_bytes()
    );
    assert_eq!(
        fs::read(exportado.join("assets/box.glb")).unwrap(),
        b"glTF\x02\x00\x00\x00fixture"
    );
    assert_eq!(
        fs::read(exportado.join("assets/box.glb.import")).unwrap(),
        b"[remap]\n\nimporter=\"scene\"\n"
    );
    assert_eq!(
        fs::read(exportado.join("recursos/opaco.res")).unwrap(),
        b"RSCC\x02\x00\x00\x00opaco"
    );
    assert_eq!(
        fs::read(exportado.join("recursos/env.tres")).unwrap(),
        ENV_TRES.as_bytes()
    );
    assert_eq!(
        fs::read(exportado.join("addons/meu_plugin/ui.tscn")).unwrap(),
        PLUGIN_TSCN.as_bytes()
    );
    assert_eq!(
        fs::read(exportado.join("addons/meu_plugin/plugin.cfg")).unwrap(),
        PLUGIN_CFG.as_bytes()
    );
    assert_eq!(
        fs::read(exportado.join("shaders/fog.gdshader")).unwrap(),
        b"shader_type fog;\n"
    );
    assert!(exportado.join("assets/model.gltf").is_file());
    assert!(exportado.join("assets/model.bin").is_file());

    // a origem não foi tocada
    assert_eq!(
        fs::read(origem.join("main.tscn")).unwrap(),
        MAIN_TSCN.as_bytes()
    );
}

fn conferir_reimportacao(anima: &Path, anima2: &Path, rel1: &Relatorio, rel2: &Relatorio) {
    assert_eq!(rel2.cenas, rel1.cenas);
    assert_eq!(rel2.nos, rel1.nos);
    assert_eq!(rel2.materiais, rel1.materiais);
    assert_eq!(rel2.recursos_opacos, rel1.recursos_opacos);
    assert_eq!(rel2.assets_copiados, rel1.assets_copiados);

    let cena1 = carregar_cena(anima, "cenas/main.tcena");
    let cena2 = carregar_cena(anima2, "cenas/main.tcena");
    assert_eq!(cena1.nodes.len(), cena2.nodes.len());
    for (a, b) in cena1.nodes.iter().zip(cena2.nodes.iter()) {
        assert_eq!(a.id, b.id, "ordem/ids dos nós");
        assert_eq!(a.name, b.name);
        assert_eq!(a.kind, b.kind);
        assert_eq!(a.parent, b.parent);
        assert_eq!(a.visible, b.visible);
        assert_eq!(a.mesh, b.mesh);
        assert_eq!(a.material, b.material);
        assert_eq!(a.script, b.script);
        assert!(perto3(a.transform.translation, b.transform.translation));
        assert!(perto4(a.transform.rotation, b.transform.rotation));
        assert!(perto3(a.transform.scale, b.transform.scale));
        assert_eq!(
            a.primitive.as_ref().map(|p| &p.tipo),
            b.primitive.as_ref().map(|p| &p.tipo)
        );
        assert_eq!(a.collision, b.collision);
        assert_eq!(a.camera, b.camera);
        assert_eq!(a.light, b.light);
        assert_eq!(a.body, b.body);
    }

    let m1: MaterialAnima =
        serde_json::from_str(&ler_texto(&anima.join("materiais/materials/steel.tmat"))).unwrap();
    let m2: MaterialAnima =
        serde_json::from_str(&ler_texto(&anima2.join("materiais/materials/steel.tmat"))).unwrap();
    assert!(perto4(m1.albedo, m2.albedo));
    assert!(perto(m1.metallic, m2.metallic));
    assert!(perto(m1.roughness, m2.roughness));
    assert!(perto3(m1.emission, m2.emission));
    assert_eq!(m1.albedo_texture, m2.albedo_texture);
}

fn conferir_erros_de_destino(origem: &Path, obra: &Path) {
    // Destino igual à origem ou dentro dela, ou não vazio, deve falhar.
    let e1 = importar_godot(origem, origem);
    assert!(e1.is_err());
    let dentro = origem.join("subpasta");
    let e2 = importar_godot(origem, &dentro);
    assert!(e2.is_err(), "destino dentro da origem não pode ser criado");
    assert!(!dentro.exists());
    let e3 = importar_godot(origem, obra);
    assert!(e3.is_err(), "destino não vazio deve falhar");
    let e4 = exportar_anima(obra, obra);
    assert!(e4.is_err());
    let dentro2 = obra.join("saida");
    let e5 = exportar_anima(obra, &dentro2);
    assert!(e5.is_err());
    assert!(!dentro2.exists());
}

#[test]
fn fixture_importar_exportar_reimportar() {
    let temp = TempDir::nova("roundtrip");
    let godot = temp.join("godot");
    fs::create_dir_all(&godot).unwrap();
    criar_fixture_godot(&godot);

    let anima = temp.join("anima");
    let rel1 = importar_godot(&godot, &anima).expect("importar fixture");
    conferir_importacao_fixture(&anima, &rel1);
    let cena = carregar_cena(&anima, "cenas/main.tcena");
    conferir_cena_main(&cena);

    let exportado = temp.join("exportado");
    let rel_exp = exportar_anima(&anima, &exportado).expect("exportar fixture");
    conferir_exportacao_fixture(&godot, &exportado, &rel_exp);

    let anima2 = temp.join("anima2");
    let rel2 = importar_godot(&exportado, &anima2).expect("reimportar exportado");
    conferir_reimportacao(&anima, &anima2, &rel1, &rel2);
    let cena2 = carregar_cena(&anima2, "cenas/main.tcena");
    conferir_cena_main(&cena2);

    conferir_erros_de_destino(&godot, &anima);
}

#[test]
fn projeto_anima_escrito_a_mao_exporta_e_reimporta() {
    let temp = TempDir::nova("mao");
    let anima = temp.join("anima");
    fs::create_dir_all(&anima).unwrap();

    let mut projeto = ProjetoAnima::novo("Projeto Mão", "cenas/main.tcena");
    projeto.scenes = vec!["cenas/main.tcena".into()];
    projeto.physics.gravity = 9.8;
    godot_ponte::fs_util::escrever_json(&anima.join("projeto.tanima"), &projeto).unwrap();

    let mut cena = CenaAnima::nova("Mundo");
    let mut raiz = NoAnima::novo("n0", "Mundo", "node3d", None);
    raiz.script = Some("scripts/rot.gd".into());
    cena.nodes.push(raiz);

    let mut cubo = NoAnima::novo("n1", "Cubo", "mesh_instance", Some("n0".into()));
    cubo.transform.translation = [1.0, 2.0, 3.0];
    cubo.transform.rotation = [
        0.0,
        0.0,
        std::f32::consts::FRAC_1_SQRT_2,
        std::f32::consts::FRAC_1_SQRT_2,
    ];
    cubo.transform.scale = [2.0, 2.0, 2.0];
    cubo.mesh = None;
    cubo.primitive = Some(godot_ponte::PrimitiveAnima {
        tipo: "BoxMesh".into(),
        properties: [("size".to_string(), "Vector3(2, 2, 2)".to_string())]
            .into_iter()
            .collect(),
    });
    cubo.material = Some("materiais/vermelho.tmat".into());
    cena.nodes.push(cubo);

    let mut corpo = NoAnima::novo("n2", "Corpo", "static_body", Some("n0".into()));
    corpo.body = Some(godot_ponte::BodyAnima::default());
    cena.nodes.push(corpo);

    let mut forma = NoAnima::novo("n3", "Forma", "collision_shape", Some("n2".into()));
    forma.collision = Some(godot_ponte::CollisionAnima {
        shape: "sphere".into(),
        radius: Some(1.5),
        ..Default::default()
    });
    cena.nodes.push(forma);

    let mut cam = NoAnima::novo("n4", "Camera", "camera", Some("n0".into()));
    cam.camera = Some(godot_ponte::CameraAnima {
        fov: 70.0,
        near: 0.2,
        far: 250.0,
        current: true,
        projection: "orthogonal".into(),
        size: 4.0,
    });
    cena.nodes.push(cam);

    let mut luz = NoAnima::novo("n5", "Luz", "omni_light", Some("n0".into()));
    luz.light = Some(godot_ponte::LightAnima {
        color: [1.0, 0.5, 0.25],
        energy: 3.0,
        shadow_enabled: true,
        range: Some(10.0),
        attenuation: Some(2.0),
        ..Default::default()
    });
    cena.nodes.push(luz);

    godot_ponte::fs_util::escrever_json(&anima.join("cenas/main.tcena"), &cena).unwrap();

    let mut mat = MaterialAnima::novo("vermelho");
    mat.albedo = [1.0, 0.2, 0.1, 1.0];
    mat.albedo_texture = Some("assets/grade.png".into());
    mat.metallic = 0.2;
    mat.roughness = 0.4;
    mat.emission = [0.5, 0.0, 0.0];
    godot_ponte::fs_util::escrever_json(&anima.join("materiais/vermelho.tmat"), &mat).unwrap();
    escrever(&anima, "assets/grade.png", b"\x89PNG\r\n\x1a\ngrade");
    escrever_txt(&anima, "scripts/rot.gd", "extends Node3D\n");

    let saida = temp.join("godot_saida");
    let rel = exportar_anima(&anima, &saida).expect("exportar projeto manual");
    assert_eq!(rel.cenas, 1);
    assert_eq!(rel.nos, 6);
    assert_eq!(rel.materiais, 1);
    assert_eq!(rel.assets_copiados, 2);

    let pg = ProjetoGodot::analisar(&ler_texto(&saida.join("project.godot"))).unwrap();
    assert_eq!(pg.nome().as_deref(), Some("Projeto Mão"));
    assert_eq!(pg.cena_principal().as_deref(), Some("res://main.tscn"));
    assert_eq!(pg.gravidade(), Some(9.8));
    assert_eq!(pg.obter("", "config_version"), Some("5"));

    let main_txt = ler_texto(&saida.join("main.tscn"));
    let doc = Documento::analisar(&main_txt).unwrap();
    let ext: Vec<&Bloco> = doc
        .blocos
        .iter()
        .filter(|b| b.tag == "ext_resource")
        .collect();
    assert!(ext
        .iter()
        .any(|b| b.atributo_texto("type") == Some("Script")
            && b.atributo_texto("path") == Some("res://scripts/rot.gd")));
    assert!(ext
        .iter()
        .any(|b| b.atributo_texto("path") == Some("res://materiais/vermelho.tres")));
    let cubo = doc
        .blocos
        .iter()
        .find(|b| b.tag == "node" && b.atributo_texto("name") == Some("Cubo"))
        .unwrap();
    assert_eq!(cubo.atributo_texto("type"), Some("MeshInstance3D"));
    assert_eq!(
        cubo.propriedade("mesh").and_then(Campo::sub_id),
        Some("BoxMesh_1")
    );
    assert!(cubo
        .propriedade("material_override")
        .and_then(Campo::ext_id)
        .is_some());
    let t = cubo
        .propriedade("transform")
        .unwrap()
        .valor
        .as_transform3d()
        .unwrap();
    // rotação +90° em Z, escala 2: colunas (0,2,0), (-2,0,0), (0,0,2) => linhas (0,-2,0),(2,0,0),(0,0,2)
    assert!(perto(t[0], 0.0) && perto(t[1], -2.0) && perto(t[2], 0.0));
    assert!(perto(t[3], 2.0) && perto(t[4], 0.0) && perto(t[5], 0.0));
    assert!(perto(t[9], 1.0) && perto(t[10], 2.0) && perto(t[11], 3.0));

    let sub_mesh = doc
        .blocos
        .iter()
        .find(|b| b.tag == "sub_resource" && b.atributo_texto("id") == Some("BoxMesh_1"))
        .unwrap();
    assert_eq!(sub_mesh.atributo_texto("type"), Some("BoxMesh"));
    assert_eq!(
        sub_mesh.propriedade("size").unwrap().bruto,
        "Vector3(2, 2, 2)"
    );
    let sub_sphere = doc
        .blocos
        .iter()
        .find(|b| b.tag == "sub_resource" && b.atributo_texto("type") == Some("SphereShape3D"))
        .unwrap();
    assert!(perto(
        sub_sphere.propriedade("radius").unwrap().f32().unwrap(),
        1.5
    ));

    let mat_txt = ler_texto(&saida.join("materiais/vermelho.tres"));
    let rec = RecursoTexto::analisar(&mat_txt).unwrap();
    assert_eq!(rec.tipo(), Some("StandardMaterial3D"));
    let res = rec.bloco_resource().unwrap();
    assert!(perto4(
        res.propriedade("albedo_color")
            .unwrap()
            .valor
            .as_color()
            .unwrap(),
        [1.0, 0.2, 0.1, 1.0]
    ));
    assert_eq!(
        res.propriedade("emission_enabled")
            .and_then(|c| c.booleano()),
        Some(true)
    );
    assert!(rec
        .ext_resources()
        .iter()
        .any(|e| e.path == "res://assets/grade.png"));
    assert_eq!(
        fs::read(saida.join("assets/grade.png")).unwrap(),
        b"\x89PNG\r\n\x1a\ngrade"
    );
    assert_eq!(
        fs::read(saida.join("scripts/rot.gd")).unwrap(),
        b"extends Node3D\n"
    );

    let anima2 = temp.join("anima2");
    let rel2 = importar_godot(&saida, &anima2).expect("reimportar manual");
    assert_eq!(rel2.cenas, 1);
    assert_eq!(rel2.nos, 6);
    assert_eq!(rel2.materiais, 1);
    assert_eq!(rel2.assets_copiados, 2);
    let cena2 = carregar_cena(&anima2, "cenas/main.tcena");
    let cubo2 = no_por_nome(&cena2, "Cubo");
    assert_eq!(cubo2.kind, "mesh_instance");
    assert!(perto3(cubo2.transform.translation, [1.0, 2.0, 3.0]));
    assert!(perto4(
        cubo2.transform.rotation,
        [
            0.0,
            0.0,
            std::f32::consts::FRAC_1_SQRT_2,
            std::f32::consts::FRAC_1_SQRT_2
        ]
    ));
    assert!(perto3(cubo2.transform.scale, [2.0, 2.0, 2.0]));
    assert_eq!(cubo2.mesh, None);
    assert_eq!(cubo2.primitive.as_ref().unwrap().tipo, "BoxMesh");
    assert_eq!(cubo2.material.as_deref(), Some("materiais/vermelho.tmat"));
    let forma2 = no_por_nome(&cena2, "Forma");
    assert_eq!(forma2.collision.as_ref().unwrap().shape, "sphere");
    assert_eq!(forma2.collision.as_ref().unwrap().radius, Some(1.5));
    let cam2 = no_por_nome(&cena2, "Camera");
    assert_eq!(cam2.camera.as_ref().unwrap().projection, "orthogonal");
    assert_eq!(cam2.camera.as_ref().unwrap().size, 4.0);
    let luz2 = no_por_nome(&cena2, "Luz");
    assert_eq!(luz2.light.as_ref().unwrap().energy, 3.0);
    let mat2: MaterialAnima =
        serde_json::from_str(&ler_texto(&anima2.join("materiais/vermelho.tmat"))).unwrap();
    assert!(perto4(mat2.albedo, [1.0, 0.2, 0.1, 1.0]));
    assert_eq!(mat2.albedo_texture.as_deref(), Some("assets/grade.png"));
    assert!(perto3(mat2.emission, [0.5, 0.0, 0.0]));
}

#[test]
fn cli_importa_e_exporta() {
    let temp = TempDir::nova("cli");
    let godot = temp.join("godot");
    fs::create_dir_all(&godot).unwrap();
    criar_fixture_godot(&godot);
    let anima = temp.join("anima");
    let exportado = temp.join("exportado");
    let bin = env!("CARGO_BIN_EXE_godot-ponte");

    let saida_imp = Command::new(bin)
        .args(["importar"])
        .arg(&godot)
        .arg(&anima)
        .output()
        .expect("rodar CLI importar");
    assert!(
        saida_imp.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&saida_imp.stderr)
    );
    let stdout = String::from_utf8_lossy(&saida_imp.stdout);
    assert!(
        stdout.contains("importação: 2 cena(s), 20 nó(s), 3 material(is)"),
        "{stdout}"
    );

    let saida_exp = Command::new(bin)
        .args(["exportar"])
        .arg(&anima)
        .arg(&exportado)
        .output()
        .expect("rodar CLI exportar");
    assert!(saida_exp.status.success());
    let stdout_exp = String::from_utf8_lossy(&saida_exp.stdout);
    assert!(
        stdout_exp.contains("exportação: 2 cena(s), 20 nó(s), 3 material(is)"),
        "{stdout_exp}"
    );
    assert!(exportado.join("project.godot").is_file());
    assert!(exportado.join("main.tscn").is_file());

    let ajuda = Command::new(bin).arg("--help").output().unwrap();
    assert!(ajuda.status.success());
    assert!(String::from_utf8_lossy(&ajuda.stdout).contains("godot-ponte importar"));
    let vazio = Command::new(bin).output().unwrap();
    assert_eq!(vazio.status.code(), Some(2));
    let inexistente = Command::new(bin)
        .args(["importar", "/nao/existe", "/tambem/nao"])
        .output()
        .unwrap();
    assert_eq!(inexistente.status.code(), Some(1));
}

#[test]
fn tscn_com_valores_tipados_e_roundtrip_do_documento() {
    let texto = r#"[gd_scene load_steps=3 format=3 uid="uid://tipos"]

[ext_resource type="Script" path="res://a.gd" id="1"]
[ext_resource type="PackedScene" path="res://b.tscn" id="2"]

[sub_resource type="StandardMaterial3D" id="M"]
albedo_color = Color(0.2, 0.4, 0.6, 1)
normal_scale = 0.75
texture_filter = 4

[node name="Raiz" type="Node3D"]
transform = Transform3D(0.875, 0, 0.48412296, 0, 1, 0, -0.48412296, 0, 0.875, 1, 2, 3)
quaternion = Quaternion(0, 0.25, 0, 0.968)
target = NodePath("../Jogador")
destino = ^"Jogador/Arma"
grupos = &"meu_grupo"
lista = [1, 2.5, "três", Vector2(1, 2), Vector3(1, 2, 3), Vector2i(1, 2), Vector3i(1, 2, 3)]
dados = {"chave": 1, "outra": [true, false, null]}
bytes = PackedByteArray([1, 2, 3])
ints = PackedInt64Array([10, 20])
floats = PackedFloat64Array([1.5, 2.5])
vecs = PackedVector3Array(Vector3(1, 0, 0), Vector3(0, 1, 0))
strings = PackedStringArray("a", "b")
flag = true
contador = -42
enorme = 1e-05
nada = null
script = ExtResource("1")
cena = ExtResource("2")
material = SubResource("M")
"#;
    let doc = Documento::analisar(texto).unwrap();
    assert_eq!(doc.blocos.len(), 5);
    let raiz = &doc.blocos[4];
    assert_eq!(
        raiz.propriedade("target").unwrap().valor,
        Variant::NodePath("../Jogador".into())
    );
    assert_eq!(
        raiz.propriedade("destino").unwrap().valor,
        Variant::NodePath("Jogador/Arma".into())
    );
    assert_eq!(
        raiz.propriedade("grupos").unwrap().valor,
        Variant::StringName("meu_grupo".into())
    );
    assert!(matches!(
        raiz.propriedade("lista").unwrap().valor,
        Variant::Array(_)
    ));
    assert!(matches!(
        raiz.propriedade("dados").unwrap().valor,
        Variant::Dictionary(_)
    ));
    assert_eq!(
        raiz.propriedade("contador").unwrap().valor,
        Variant::Int(-42)
    );
    assert_eq!(
        raiz.propriedade("script").unwrap().valor,
        Variant::ExtResource("1".into())
    );
    // `bytes = PackedByteArray([1, 2, 3])` é Call com Array dentro; preservado bruto.
    assert_eq!(
        raiz.propriedade("bytes").unwrap().bruto,
        "PackedByteArray([1, 2, 3])"
    );
    let escrito = doc.escrever();
    let doc2 = Documento::analisar(&escrito).unwrap();
    assert_eq!(doc, doc2);
}

#[test]
fn tres_outros_recursos_texto_ida_e_volta() {
    let texto = r#"[gd_resource type="Environment" load_steps=2 format=3 uid="uid://env"]

[ext_resource type="Texture2D" path="res://ceu.png" id="1"]

[resource]
background_mode = 2
sky = SubResource("Sky_1")
tonemap_mode = 3
sg_custom = {"a": 1}
"#;
    let rec = RecursoTexto::analisar(texto).unwrap();
    assert_eq!(rec.tipo(), Some("Environment"));
    assert_eq!(rec.escrever(), texto);
    assert_eq!(
        rec.cabecalho().unwrap().atributo_texto("uid"),
        Some("uid://env")
    );
    let rec2 = RecursoTexto::analisar(&rec.escrever()).unwrap();
    assert_eq!(rec, rec2);
}

fn fixture_dir(nome: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(nome)
}

fn valor_json(path: &Path) -> serde_json::Value {
    serde_json::from_str(&ler_texto(path)).expect("JSON válido")
}

#[test]
fn colisoes_camera_spot_importar_salvar_como_motor_e_exportar() {
    let temp = TempDir::nova("colisoes");
    let godot = fixture_dir("colisoes");
    let anima = temp.join("anima");
    let rel = importar_godot(&godot, &anima).expect("importar fixture de colisões");
    assert_eq!(rel.cenas, 1);
    assert_eq!(rel.nos, 11);

    let main_rel = anima.join("cenas/main.tcena");
    let main_path = Path::new(&main_rel);
    let esperado = valor_json(&fixture_dir("colisoes").join("expected_main.tcena"));
    let importado = valor_json(main_path);
    assert_eq!(
        importado, esperado,
        "JSON importado deve casar com o esperado"
    );

    let cena: CenaAnima = serde_json::from_str(&ler_texto(main_path)).unwrap();
    cena.validar().unwrap();
    let caixa = no_por_nome(&cena, "Caixa").collision.as_ref().unwrap();
    assert_eq!(caixa.shape, "box");
    assert_eq!(caixa.size, Some([1.0, 2.0, 3.0]));
    let esfera = no_por_nome(&cena, "Esfera").collision.as_ref().unwrap();
    assert_eq!(esfera.shape, "sphere");
    assert_eq!(esfera.radius, Some(0.75));
    let capsula = no_por_nome(&cena, "Capsula").collision.as_ref().unwrap();
    assert_eq!(capsula.shape, "capsule");
    assert_eq!(capsula.radius, Some(0.4));
    assert_eq!(capsula.height, Some(1.6));
    let cilindro = no_por_nome(&cena, "Cilindro").collision.as_ref().unwrap();
    assert_eq!(cilindro.shape, "cylinder");
    assert_eq!(cilindro.radius, Some(0.3));
    assert_eq!(cilindro.height, Some(2.4));
    assert_eq!(
        no_por_nome(&cena, "Limite")
            .collision
            .as_ref()
            .unwrap()
            .shape,
        "world_boundary"
    );
    assert_eq!(
        no_por_nome(&cena, "Convexo")
            .collision
            .as_ref()
            .unwrap()
            .shape,
        "convex_polygon"
    );
    assert_eq!(
        no_por_nome(&cena, "Concavo")
            .collision
            .as_ref()
            .unwrap()
            .shape,
        "concave_polygon"
    );
    let raio = no_por_nome(&cena, "Raio").collision.as_ref().unwrap();
    assert_eq!(raio.shape, "unknown");
    let meta_raio = meta_godot::<MetaNoGodot>(&no_por_nome(&cena, "Raio").meta);
    assert_eq!(
        meta_raio.collision_shape_type.as_deref(),
        Some("SeparationRayShape3D")
    );

    let cam = no_por_nome(&cena, "Camera").camera.as_ref().unwrap();
    assert_eq!(cam.projection, "orthogonal");
    assert_eq!(cam.size, 4.5);
    assert!(cam.current);
    let luz = no_por_nome(&cena, "Lanterna").light.as_ref().unwrap();
    assert_eq!(luz.spot_angle, Some(32.0));
    assert_eq!(luz.spot_angle_attenuation, Some(0.5));
    assert_eq!(luz.attenuation, Some(1.0));
    assert!(luz.shadow_enabled);

    // Simula `motor::cena::save`: câmera usa `active` (não `current`) e luz
    // usa `angle` (não `spot_angle`), mantendo projection/size/shadow_enabled.
    let mut salvo_motor = importado.clone();
    for no in salvo_motor["nodes"].as_array_mut().unwrap() {
        if let Some(cam) = no.get_mut("camera").and_then(|v| v.as_object_mut()) {
            if let Some(current) = cam.remove("current") {
                cam.insert("active".into(), current);
            }
        }
        if let Some(luz) = no.get_mut("light").and_then(|v| v.as_object_mut()) {
            if let Some(angulo) = luz.remove("spot_angle") {
                luz.insert("angle".into(), angulo);
            }
        }
    }
    fs::write(
        main_path,
        serde_json::to_string_pretty(&salvo_motor).unwrap() + "\n",
    )
    .unwrap();

    let exportado = temp.join("exportado");
    let rel_exp =
        exportar_anima(&anima, &exportado).expect("exportar após salvar no formato do motor");
    assert!(
        rel_exp.avisos.is_empty(),
        "sem avisos esperados: {:?}",
        rel_exp.avisos
    );
    let doc = Documento::analisar(&ler_texto(&exportado.join("main.tscn"))).unwrap();
    let subs: Vec<&Bloco> = doc
        .blocos
        .iter()
        .filter(|b| b.tag == "sub_resource")
        .collect();
    for tipo in [
        "BoxShape3D",
        "SphereShape3D",
        "CapsuleShape3D",
        "CylinderShape3D",
        "WorldBoundaryShape3D",
        "ConvexPolygonShape3D",
        "ConcavePolygonShape3D",
        "SeparationRayShape3D",
    ] {
        assert!(
            subs.iter().any(|b| b.atributo_texto("type") == Some(tipo)),
            "sub_resource {tipo} ausente na exportação"
        );
    }
    let sub_tipo = |tipo: &str| -> &Bloco {
        subs.iter()
            .find(|b| b.atributo_texto("type") == Some(tipo))
            .unwrap_or_else(|| panic!("sem sub_resource {tipo}"))
    };
    let limite = sub_tipo("WorldBoundaryShape3D");
    assert_eq!(
        limite.propriedade("plane").map(|c| c.bruto.as_str()),
        Some("Plane(0, 1, 0, 0)")
    );
    let convexo = sub_tipo("ConvexPolygonShape3D");
    assert!(convexo
        .propriedade("points")
        .is_some_and(|c| c.bruto.contains("PackedVector3Array")));
    let concavo = sub_tipo("ConcavePolygonShape3D");
    assert!(concavo
        .propriedade("faces")
        .is_some_and(|c| c.bruto.contains("PackedVector3Array")));
    let raio_sub = sub_tipo("SeparationRayShape3D");
    assert_eq!(
        raio_sub.propriedade("length").and_then(Campo::f32),
        Some(2.0)
    );
    assert_eq!(
        raio_sub
            .propriedade("slide_on_slope")
            .and_then(Campo::booleano),
        Some(true)
    );
    let cilindro_sub = sub_tipo("CylinderShape3D");
    assert_eq!(
        cilindro_sub.propriedade("radius").and_then(Campo::f32),
        Some(0.3)
    );
    assert_eq!(
        cilindro_sub.propriedade("height").and_then(Campo::f32),
        Some(2.4)
    );

    let no_bloco = |nome: &str| -> &Bloco {
        doc.blocos
            .iter()
            .find(|b| b.tag == "node" && b.atributo_texto("name") == Some(nome))
            .unwrap_or_else(|| panic!("nó {nome} não exportado"))
    };
    let cam_exp = no_bloco("Camera");
    assert_eq!(
        cam_exp.propriedade("projection").and_then(Campo::i64),
        Some(1)
    );
    assert_eq!(cam_exp.propriedade("size").and_then(Campo::f32), Some(4.5));
    assert_eq!(
        cam_exp.propriedade("current").and_then(Campo::booleano),
        Some(true)
    );
    let luz_exp = no_bloco("Lanterna");
    assert_eq!(
        luz_exp.propriedade("spot_angle").and_then(Campo::f32),
        Some(32.0)
    );
    assert_eq!(
        luz_exp
            .propriedade("spot_angle_attenuation")
            .and_then(Campo::f32),
        Some(0.5)
    );
    assert_eq!(
        luz_exp
            .propriedade("shadow_enabled")
            .and_then(Campo::booleano),
        Some(true)
    );

    // Reimportar o exportado mantém as formas (roundtrip real).
    let anima2 = temp.join("anima2");
    let rel2 = importar_godot(&exportado, &anima2).expect("reimportar exportado");
    assert_eq!(rel2.cenas, 1);
    assert_eq!(rel2.nos, 11);
    let cena2: CenaAnima =
        serde_json::from_str(&ler_texto(&anima2.join("cenas/main.tcena"))).unwrap();
    let shapes: Vec<&str> = cena2
        .nodes
        .iter()
        .filter_map(|n| n.collision.as_ref().map(|c| c.shape.as_str()))
        .collect();
    assert_eq!(
        shapes,
        vec![
            "box",
            "sphere",
            "capsule",
            "cylinder",
            "world_boundary",
            "convex_polygon",
            "concave_polygon",
            "unknown"
        ]
    );
}

#[test]
fn main_scene_uid_ausente_e_projeto_sem_tscn() {
    // uid:// casa com o uid do cabeçalho [gd_scene]
    let temp = TempDir::nova("main-uid");
    let godot = temp.join("godot");
    escrever_txt(
        &godot,
        "project.godot",
        "config_version=5\n\n[application]\n\nconfig/name=\"UID\"\nrun/main_scene=\"uid://segundauid\"\n",
    );
    escrever_txt(
        &godot,
        "primeira.tscn",
        "[gd_scene format=3 uid=\"uid://primeirauid\"]\n\n[node name=\"Primeira\" type=\"Node3D\"]\n",
    );
    escrever_txt(
        &godot,
        "segunda.tscn",
        "[gd_scene format=3 uid=\"uid://segundauid\"]\n\n[node name=\"Segunda\" type=\"Node3D\"]\n",
    );
    let anima = temp.join("anima");
    let rel = importar_godot(&godot, &anima).expect("importar uid");
    assert_eq!(rel.cenas, 2);
    assert_eq!(rel.nos, 2);
    let proj: ProjetoAnima =
        serde_json::from_str(&ler_texto(&anima.join("projeto.tanima"))).unwrap();
    proj.validar().unwrap();
    assert_eq!(proj.main_scene, "cenas/segunda.tcena");
    assert_eq!(
        proj.scenes,
        vec!["cenas/primeira.tcena", "cenas/segunda.tcena"]
    );
    let cena: CenaAnima = serde_json::from_str(&ler_texto(&anima.join(&proj.main_scene))).unwrap();
    cena.validar().unwrap();
    assert_eq!(cena.nodes[0].name, "Segunda");
    assert!(
        rel.avisos.iter().any(|a| a.contains("uid")),
        "aviso de resolução por uid: {:?}",
        rel.avisos
    );

    // main_scene ausente cai na primeira cena convertida (ordem determinística)
    escrever_txt(
        &godot,
        "project.godot",
        "config_version=5\n\n[application]\n\nconfig/name=\"Ausente\"\nrun/main_scene=\"res://nao_existe.tscn\"\n",
    );
    let anima_ausente = temp.join("anima_ausente");
    let rel_ausente = importar_godot(&godot, &anima_ausente).expect("importar ausente");
    assert_eq!(rel_ausente.cenas, 2);
    let proj_aus: ProjetoAnima =
        serde_json::from_str(&ler_texto(&anima_ausente.join("projeto.tanima"))).unwrap();
    proj_aus.validar().unwrap();
    assert_eq!(proj_aus.main_scene, "cenas/primeira.tcena");
    assert_eq!(proj_aus.scenes, proj.scenes);
    let cena_aus: CenaAnima =
        serde_json::from_str(&ler_texto(&anima_ausente.join(&proj_aus.main_scene))).unwrap();
    cena_aus.validar().unwrap();
    assert_eq!(cena_aus.nodes[0].name, "Primeira");
    assert!(
        rel_ausente
            .avisos
            .iter()
            .any(|a| a.contains("não corresponde")),
        "aviso de fallback: {:?}",
        rel_ausente.avisos
    );

    // Projeto sem nenhum .tscn: gera cena mínima válida em cenas/main.tcena
    let temp_sem = TempDir::nova("main-sem-tscn");
    let godot_sem = temp_sem.join("godot");
    escrever_txt(
        &godot_sem,
        "project.godot",
        "config_version=5\n\n[application]\n\nconfig/name=\"Sem Cena\"\nrun/main_scene=\"uid://fantasma\"\n",
    );
    let anima_sem = temp_sem.join("anima");
    let rel_sem = importar_godot(&godot_sem, &anima_sem).expect("importar sem tscn");
    assert_eq!(rel_sem.cenas, 1);
    assert_eq!(rel_sem.nos, 1);
    let proj_sem: ProjetoAnima =
        serde_json::from_str(&ler_texto(&anima_sem.join("projeto.tanima"))).unwrap();
    proj_sem.validar().unwrap();
    assert_eq!(proj_sem.main_scene, "cenas/main.tcena");
    assert_eq!(proj_sem.scenes, vec!["cenas/main.tcena"]);
    let gerada = valor_json(&anima_sem.join("cenas/main.tcena"));
    let esperada = valor_json(&fixture_dir("sem_cena").join("expected_main.tcena"));
    assert_eq!(gerada, esperada);
    let cena_sem: CenaAnima =
        serde_json::from_str(&ler_texto(&anima_sem.join("cenas/main.tcena"))).unwrap();
    cena_sem.validar().unwrap();
    assert_eq!(cena_sem.nodes.len(), 1);
    assert_eq!(cena_sem.nodes[0].kind, "node3d");
    assert_eq!(cena_sem.nodes[0].parent, None);
    assert_eq!(cena_sem.nodes[0].name, "Main");
    assert!(rel_sem.avisos.iter().any(|a| a.contains("cena mínima")));
}

#[test]
fn exportar_anima_de_usa_o_tanima_escolhido_com_varios_na_pasta() {
    let temp = TempDir::nova("tanima-exato");
    let anima = temp.join("anima");
    fs::create_dir_all(anima.join("cenas")).unwrap();

    let mut padrao = ProjetoAnima::novo("Padrão", "cenas/padrao.tcena");
    padrao.scenes = vec!["cenas/padrao.tcena".into()];
    godot_ponte::fs_util::escrever_json(&anima.join("projeto.tanima"), &padrao).unwrap();
    let mut custom = ProjetoAnima::novo("Custom", "cenas/custom.tcena");
    custom.scenes = vec!["cenas/custom.tcena".into()];
    godot_ponte::fs_util::escrever_json(&anima.join("custom.tanima"), &custom).unwrap();

    let mut cena_padrao = CenaAnima::nova("Padrao");
    cena_padrao
        .nodes
        .push(NoAnima::novo("n0", "Padrao", "node3d", None));
    godot_ponte::fs_util::escrever_json(&anima.join("cenas/padrao.tcena"), &cena_padrao).unwrap();
    let mut cena_custom = CenaAnima::nova("Custom");
    cena_custom
        .nodes
        .push(NoAnima::novo("n0", "Custom", "node3d", None));
    godot_ponte::fs_util::escrever_json(&anima.join("cenas/custom.tcena"), &cena_custom).unwrap();

    // API explícita: exporta o custom.tanima, mesmo coexistindo com projeto.tanima.
    let out_custom = temp.join("out_custom");
    let rel = exportar_anima_de(&anima, &anima.join("custom.tanima"), &out_custom)
        .expect("exportar custom.tanima");
    assert_eq!(rel.cenas, 1);
    let pg = ProjetoGodot::analisar(&ler_texto(&out_custom.join("project.godot"))).unwrap();
    assert_eq!(pg.nome().as_deref(), Some("Custom"));
    assert_eq!(pg.cena_principal().as_deref(), Some("res://custom.tscn"));
    assert!(out_custom.join("custom.tscn").is_file());
    assert!(
        !out_custom.join("padrao.tscn").exists(),
        "cena do outro .tanima não deve ser exportada"
    );
    assert!(ler_texto(&out_custom.join("custom.tscn")).contains("Custom"));

    // Caminho relativo à origem também é aceito.
    let out_rel = temp.join("out_rel");
    exportar_anima_de(&anima, Path::new("custom.tanima"), &out_rel).expect("relativo à origem");
    assert_eq!(
        ProjetoGodot::analisar(&ler_texto(&out_rel.join("project.godot")))
            .unwrap()
            .nome()
            .as_deref(),
        Some("Custom")
    );

    // API antiga continua delegando e prefere projeto.tanima.
    let out_padrao = temp.join("out_padrao");
    exportar_anima(&anima, &out_padrao).expect("exportar padrão");
    let pg_padrao = ProjetoGodot::analisar(&ler_texto(&out_padrao.join("project.godot"))).unwrap();
    assert_eq!(pg_padrao.nome().as_deref(), Some("Padrão"));
    assert_eq!(
        pg_padrao.cena_principal().as_deref(),
        Some("res://padrao.tscn")
    );
    assert!(out_padrao.join("padrao.tscn").is_file());
    assert!(!out_padrao.join("custom.tscn").exists());

    // Qualquer .tanima fora da origem é recusado pela API explícita.
    let fora = temp.join("fora.tanima");
    godot_ponte::fs_util::escrever_json(&fora, &custom).unwrap();
    let erro = exportar_anima_de(&anima, &fora, &temp.join("out_fora")).unwrap_err();
    assert!(erro.to_string().contains("dentro da origem"), "{erro}");
}

#[test]
fn exportar_omite_malha_tmodel_obj_com_aviso_mas_mantem_no() {
    let temp = TempDir::nova("malha-nao-exportavel");
    let anima = temp.join("anima");
    fs::create_dir_all(anima.join("cenas")).unwrap();
    fs::create_dir_all(anima.join("assets")).unwrap();
    fs::write(
        anima.join("assets/peca.tmodel"),
        b"{\"format\":\"techne.tmodel\"}",
    )
    .unwrap();
    fs::write(anima.join("assets/peca.obj"), b"v 0 0 0\n").unwrap();
    fs::write(anima.join("assets/ok.glb"), b"glTF\x02\x00\x00\x00fixture").unwrap();

    let mut projeto = ProjetoAnima::novo("Malhas", "cenas/main.tcena");
    projeto.scenes = vec!["cenas/main.tcena".into()];
    godot_ponte::fs_util::escrever_json(&anima.join("projeto.tanima"), &projeto).unwrap();

    let mut cena = CenaAnima::nova("Main");
    cena.nodes.push(NoAnima::novo("n0", "Main", "node3d", None));
    let mut tmodel = NoAnima::novo("n1", "ModeloT", "mesh_instance", Some("n0".into()));
    tmodel.mesh = Some("assets/peca.tmodel".into());
    tmodel.transform.translation = [1.0, 2.0, 3.0];
    cena.nodes.push(tmodel);
    let mut obj = NoAnima::novo("n2", "ModeloObj", "mesh_instance", Some("n0".into()));
    obj.mesh = Some("assets/peca.obj".into());
    obj.transform.translation = [4.0, 5.0, 6.0];
    cena.nodes.push(obj);
    let mut glb = NoAnima::novo("n3", "Bom", "mesh_instance", Some("n0".into()));
    glb.mesh = Some("assets/ok.glb".into());
    glb.transform.translation = [7.0, 8.0, 9.0];
    cena.nodes.push(glb);
    godot_ponte::fs_util::escrever_json(&anima.join("cenas/main.tcena"), &cena).unwrap();

    let saida = temp.join("saida");
    let rel = exportar_anima(&anima, &saida).expect("exportar com malhas não exportáveis");
    assert!(
        rel.avisos
            .iter()
            .any(|a| a.contains("peca.tmodel") && a.contains("não exportável")),
        "aviso do tmodel: {:?}",
        rel.avisos
    );
    assert!(
        rel.avisos
            .iter()
            .any(|a| a.contains("peca.obj") && a.contains("não exportável")),
        "aviso do obj: {:?}",
        rel.avisos
    );

    let texto = ler_texto(&saida.join("main.tscn"));
    let doc = Documento::analisar(&texto).unwrap();
    for bloco in &doc.blocos {
        if bloco.tag == "ext_resource" {
            let path = bloco.atributo_texto("path").unwrap_or("");
            assert!(
                !path.ends_with(".tmodel") && !path.ends_with(".obj"),
                "ext_resource não exportável emitido: {path}"
            );
            assert_ne!(
                bloco.atributo_texto("type"),
                Some("Mesh"),
                "tipo Mesh inválido emitido em {path}"
            );
        }
    }
    let no_bloco = |nome: &str| -> &Bloco {
        doc.blocos
            .iter()
            .find(|b| b.tag == "node" && b.atributo_texto("name") == Some(nome))
            .unwrap_or_else(|| panic!("nó {nome} ausente"))
    };
    for (nome, pos) in [("ModeloT", [1.0, 2.0, 3.0]), ("ModeloObj", [4.0, 5.0, 6.0])] {
        let bloco = no_bloco(nome);
        assert_eq!(bloco.atributo_texto("type"), Some("MeshInstance3D"));
        assert!(
            bloco.propriedade("mesh").is_none(),
            "{nome} deveria omitir mesh"
        );
        let t = bloco
            .propriedade("transform")
            .and_then(|c| c.valor.as_transform3d())
            .expect("transform preservado");
        assert!(perto(t[9], pos[0]), "{nome} x: {}", t[9]);
        assert!(perto(t[10], pos[1]), "{nome} y: {}", t[10]);
        assert!(perto(t[11], pos[2]), "{nome} z: {}", t[11]);
    }
    assert!(no_bloco("Bom").atributo("instance").is_some());
    assert!(doc.blocos.iter().any(|b| {
        b.tag == "ext_resource"
            && b.atributo_texto("type") == Some("PackedScene")
            && b.atributo_texto("path") == Some("res://assets/ok.glb")
    }));
    assert!(
        !texto.contains("type=\"Mesh\""),
        "não deve gerar recurso type=\"Mesh\": {texto}"
    );
}
