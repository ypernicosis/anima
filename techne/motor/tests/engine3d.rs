//! Testes dos formatos nativos, física 3D, preview software e bundle de jogo.

use motor::cena::{
    BodyDef, CameraDef, Cena, CollisionDef, CollisionShape, LightDef, Node, NodeKind, PrimitiveDef,
    Transform,
};
use motor::game::{export_game, import_game, import_project, import_world, GameManifest};
use motor::gltf::Glb;
use motor::import::ImportSidecar;
use motor::material::Material;
use motor::math::{v3, M4};
use motor::mesh3d;
use motor::preview3d::render_preview;
use motor::project::Project;
use motor::render::{self, Camera, Look};
use motor::resource::ResourceDoc;
use motor::script::ScriptDoc;
use motor::world::{resolve_mover, PlayerInput, Shape, World, FIXED_DT};
use motor::Uid;
use motor::{load_glb, Compose, Engine};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

fn collision_box(size: [f32; 3], trigger: bool) -> CollisionDef {
    CollisionDef {
        shape: CollisionShape::Box,
        size: Some(size),
        radius: None,
        height: None,
        trigger,
    }
}

fn collision_sphere(radius: f32, trigger: bool) -> CollisionDef {
    CollisionDef {
        shape: CollisionShape::Sphere,
        size: None,
        radius: Some(radius),
        height: None,
        trigger,
    }
}

fn collision_capsule(radius: f32, height: f32) -> CollisionDef {
    CollisionDef {
        shape: CollisionShape::Capsule,
        size: None,
        radius: Some(radius),
        height: Some(height),
        trigger: false,
    }
}

// ── formatos ─────────────────────────────────────────────────────────────

#[test]
fn projeto_tanima_roundtrip_e_defaults() {
    let d = Project::default();
    assert_eq!(d.format, "anima.projeto");
    assert_eq!(d.version, 2);
    assert_eq!(d.main_scene, "cenas/main.tcena");
    assert_eq!(d.scenes, vec!["cenas/main.tcena".to_string()]);
    assert_eq!(d.assets_dir, "assets");
    assert_eq!(d.physics.gravity, 9.8);

    let minimo =
        r#"{"format":"anima.projeto","version":1,"name":"x","main_scene":"cenas/main.tcena"}"#;
    let p = Project::from_json(minimo).unwrap();
    assert_eq!(p.name, "x");
    assert_eq!(p.scenes, vec!["cenas/main.tcena".to_string()]);
    assert_eq!(p.assets_dir, "assets");
    assert_eq!(p.physics.gravity, 9.8);
    assert_eq!(p.meta, json!({}));

    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("jogo.tanima");
    let mut proj = Project::new("Meu Jogo");
    proj.physics.gravity = 4.9;
    proj.scenes = vec!["cenas/main.tcena".into(), "cenas/extra.tcena".into()];
    proj.meta = json!({"autor": "teste"});
    proj.save(&path).unwrap();
    let loaded = Project::load(&path).unwrap();
    assert_eq!(loaded, proj);

    let txt = fs::read_to_string(&path).unwrap();
    assert!(txt.starts_with("[tanima format=2 uid=\"uid://"), "{txt}");
    assert!(txt.contains("[application]"));
    assert!(txt.contains("config/name = \"Meu Jogo\""));
    assert!(txt.contains("run/main_scene = \"res://cenas/main.tcena\""));
    assert!(txt.contains("3d/default_gravity = 4.9"));
    assert!(txt.contains("[meta]"));
    let v: Value = serde_json::from_str(&proj.to_json_pretty().unwrap()).unwrap();
    assert_eq!(v["format"], "anima.projeto");
    assert_eq!(v["version"], 2);
    assert_eq!(v["physics"]["gravity"], 4.9);

    let errado =
        r#"{"format":"outra.coisa","version":1,"name":"x","main_scene":"cenas/main.tcena"}"#;
    assert!(Project::from_json(errado).is_err());
    let versao =
        r#"{"format":"anima.projeto","version":99,"name":"x","main_scene":"cenas/main.tcena"}"#;
    assert!(Project::from_json(versao).is_err());

    let mut invalido = Project::new("x");
    invalido.main_scene = "cenas/nada.tcena".into();
    invalido.scenes = vec!["cenas/main.tcena".into()];
    assert!(invalido.validate().is_err());
}

fn cena_rica() -> Cena {
    let mut cena = Cena::new("cena rica");
    cena.meta = json!({"origem": "godot"});

    let mut main = Node::new("main", "Main", NodeKind::Node3d);
    main.transform = Transform {
        translation: [1.0, 2.0, 3.0],
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0, 1.0, 1.0],
    };
    main.meta = json!({"godot_type": "Node3D"});

    let mut caixa = Node::new("caixa", "Caixa", NodeKind::MeshInstance).with_parent("main");
    caixa.mesh = Some("modelos/caixa.glb".into());
    caixa.material = Some("materiais/parede.tmat".into());
    caixa.primitive = Some(PrimitiveDef::Box {
        size: [1.0, 2.0, 3.0],
    });
    caixa.script = Some("scripts/caixa.gd".into());

    let mut cam = Node::new("cam", "Camera", NodeKind::Camera).with_parent("main");
    cam.camera = Some(CameraDef {
        fov: 70.0,
        near: 0.1,
        far: 500.0,
        active: true,
        ..CameraDef::default()
    });

    let mut sol = Node::new("sol", "Sol", NodeKind::DirectionalLight);
    sol.light = Some(LightDef {
        color: [1.0, 0.95, 0.8],
        energy: 1.2,
        range: 10.0,
        angle: 45.0,
        ..LightDef::default()
    });
    let mut omni = Node::new("omni", "Omni", NodeKind::OmniLight);
    omni.light = Some(LightDef::default());
    let mut spot = Node::new("spot", "Spot", NodeKind::SpotLight);
    spot.light = Some(LightDef {
        color: [0.8, 0.9, 1.0],
        energy: 2.0,
        range: 12.0,
        angle: 30.0,
        ..LightDef::default()
    });

    let mut chao = Node::new("chao", "Chao", NodeKind::StaticBody);
    chao.collision = Some(collision_box([20.0, 0.5, 20.0], false));
    let mut heroi = Node::new("heroi", "Heroi", NodeKind::CharacterBody);
    heroi.collision = Some(collision_capsule(0.35, 1.8));
    heroi.body = Some(BodyDef::default());
    let mut pedra = Node::new("pedra", "Pedra", NodeKind::RigidBody);
    pedra.collision = Some(collision_sphere(0.4, false));
    pedra.body = Some(BodyDef {
        mass: 2.0,
        ..BodyDef::default()
    });
    let mut gatilho = Node::new("gatilho", "Gatilho", NodeKind::Area);
    gatilho.collision = Some(collision_sphere(1.0, true));
    let mut forma = Node::new("forma", "Forma", NodeKind::CollisionShape);
    forma.collision = Some(collision_capsule(0.3, 1.2));
    let ceu = Node::new("ceu", "Ceu", NodeKind::Environment);
    let marca = Node::new("marca", "Marca", NodeKind::Marker);
    let logica = Node::new("logica", "Logica", NodeKind::Script);

    cena.nodes = vec![
        main, caixa, cam, sol, omni, spot, chao, heroi, pedra, gatilho, forma, ceu, marca, logica,
    ];
    cena
}

#[test]
fn cena_tcena_roundtrip_todos_os_kinds_e_defaults() {
    let cena = cena_rica();
    cena.validate().unwrap();
    let txt = cena.to_json_pretty().unwrap();
    let v: Value = serde_json::from_str(&txt).unwrap();
    assert_eq!(v["format"], "anima.cena");
    assert_eq!(v["version"], 2);
    let kinds: Vec<&str> = v["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["kind"].as_str().unwrap())
        .collect();
    for expected in [
        "node3d",
        "mesh_instance",
        "camera",
        "directional_light",
        "omni_light",
        "spot_light",
        "static_body",
        "character_body",
        "rigid_body",
        "area",
        "collision_shape",
        "environment",
        "marker",
        "script",
    ] {
        assert!(kinds.contains(&expected), "kind ausente: {expected}");
    }
    let n0 = &v["nodes"][0];
    assert_eq!(n0["visible"], true);
    assert!(n0["mesh"].is_null());
    assert!(n0["material"].is_null());
    assert!(n0["primitive"].is_null());
    assert!(n0["script"].is_null());
    assert!(n0["camera"].is_null());
    assert!(n0["light"].is_null());
    assert!(n0["collision"].is_null());
    assert!(n0["body"].is_null());
    assert_eq!(n0["transform"]["rotation"], json!([0.0, 0.0, 0.0, 1.0]));
    assert_eq!(
        v["nodes"][1]["primitive"],
        json!({"type": "box", "size": [1.0, 2.0, 3.0]})
    );

    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("main.tcena");
    cena.save(&path).unwrap();
    let loaded = Cena::load(&path).unwrap();
    assert_eq!(loaded.name, cena.name);
    assert_eq!(loaded.uid, cena.uid);
    assert_eq!(loaded.nodes, cena.nodes);
    assert_eq!(loaded.meta, cena.meta);
    assert!(
        loaded.ext_resources.len() >= 3,
        "to_text gera ext_resource para mesh/material/script: {:?}",
        loaded.ext_resources
    );
    let disk = fs::read_to_string(&path).unwrap();
    assert!(disk.starts_with("[tcena format=2 uid=\"uid://"), "{disk}");
    assert!(disk.contains("[ext_resource"));
    assert!(disk.contains("mesh = ExtResource("));
    assert!(disk.contains("material = ExtResource("));
    assert!(disk.contains("script = ExtResource("));

    // defaults num nó mínimo
    let minimo = r#"{"format":"anima.cena","version":1,"name":"m","nodes":[{"id":"n0","name":"Main","kind":"node3d"}]}"#;
    let c = Cena::from_json(minimo).unwrap();
    let n = &c.nodes[0];
    assert!(n.parent.is_none());
    assert!(n.visible);
    assert_eq!(n.transform, Transform::default());
    assert!(n.primitive.is_none() && n.meta == json!({}));
}

#[test]
fn cena_tcena_validacao() {
    let duplicado = r#"{"format":"anima.cena","version":1,"nodes":[
        {"id":"a","kind":"node3d"},{"id":"a","kind":"marker"}]}"#;
    let err = Cena::from_json(duplicado).unwrap_err();
    assert!(err.contains("duplicado"), "{err}");

    let sem_pai = r#"{"format":"anima.cena","version":1,"nodes":[
        {"id":"a","kind":"node3d","parent":"fantasma"}]}"#;
    let err = Cena::from_json(sem_pai).unwrap_err();
    assert!(err.contains("parent inexistente"), "{err}");

    let ciclo = r#"{"format":"anima.cena","version":1,"nodes":[
        {"id":"a","kind":"node3d","parent":"b"},{"id":"b","kind":"node3d","parent":"a"}]}"#;
    let err = Cena::from_json(ciclo).unwrap_err();
    assert!(err.contains("ciclo"), "{err}");

    let auto = r#"{"format":"anima.cena","version":1,"nodes":[
        {"id":"a","kind":"node3d","parent":"a"}]}"#;
    let err = Cena::from_json(auto).unwrap_err();
    assert!(err.contains("ciclo"), "{err}");

    let kind = r#"{"format":"anima.cena","version":1,"nodes":[{"id":"a","kind":"nave"}]}"#;
    let err = Cena::from_json(kind).unwrap_err();
    assert!(err.contains("kind") && err.contains("inválido"), "{err}");

    let prim = r#"{"format":"anima.cena","version":1,"nodes":[
        {"id":"a","kind":"mesh_instance","primitive":{"type":"box","size":[1,0,1]}}]}"#;
    let err = Cena::from_json(prim).unwrap_err();
    assert!(err.contains("primitive"), "{err}");

    let formato = r#"{"format":"outro","version":1,"nodes":[]}"#;
    assert!(Cena::from_json(formato).is_err());
}

#[test]
fn material_tmat_roundtrip_e_defaults() {
    let minimo = r#"{"format":"anima.material","version":1,"name":"m"}"#;
    let m = Material::from_json(minimo).unwrap();
    assert_eq!(m.albedo, [0.8, 0.8, 0.8, 1.0]);
    assert!(m.albedo_texture.is_none());
    assert_eq!(m.metallic, 0.0);
    assert_eq!(m.roughness, 0.8);
    assert_eq!(m.emission, [0.0, 0.0, 0.0]);
    assert_eq!(m.meta, json!({}));

    let mut mat = Material::new("parede", [0.2, 0.3, 0.8, 1.0]);
    mat.albedo_texture = Some("texturas/ladrilho.png".into());
    mat.metallic = 0.25;
    mat.roughness = 0.6;
    mat.emission = [0.01, 0.02, 0.03];
    mat.meta = json!({"shader": "godot"});
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("parede.tmat");
    mat.save(&path).unwrap();
    assert_eq!(Material::load(&path).unwrap(), mat);

    let txt = fs::read_to_string(&path).unwrap();
    assert!(txt.starts_with("[trec format=1 uid=\"uid://"), "{txt}");
    assert!(txt.contains("type=\"Material\""));
    assert!(txt.contains("albedo = Color(0.2, 0.3, 0.8, 1.0)"));
    assert!(txt.contains("[ext_resource type=\"Texture\""));
    let v: Value = serde_json::from_str(&mat.to_json_pretty().unwrap()).unwrap();
    assert_eq!(v["format"], "anima.material");
    assert_eq!(v["version"], 1);
    assert_eq!(v["albedo"], json!([0.2, 0.3, 0.8, 1.0]));

    assert!(Material::from_json(r#"{"format":"x","version":1,"name":"m"}"#).is_err());
}

// ── malhas ───────────────────────────────────────────────────────────────

fn minimal_glb_bytes() -> Vec<u8> {
    let positions: [[f32; 3]; 3] = [[-0.5, 0.0, -0.5], [0.5, 0.0, -0.5], [0.0, 1.0, -0.5]];
    let normals: [[f32; 3]; 3] = [[0.0, 0.0, 1.0]; 3];
    let indices: [u32; 3] = [0, 1, 2];
    let mut bin = Vec::new();
    for p in positions {
        for c in p {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    for n in normals {
        for c in n {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    for i in indices {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    let doc = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}],
        "meshes": [{"name": "tri", "primitives": [{
            "attributes": {"POSITION": 0, "NORMAL": 1},
            "indices": 2
        }]}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"},
            {"bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC3"},
            {"bufferView": 2, "componentType": 5125, "count": 3, "type": "SCALAR"}
        ],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": 36},
            {"buffer": 0, "byteOffset": 36, "byteLength": 36},
            {"buffer": 0, "byteOffset": 72, "byteLength": 12}
        ],
        "buffers": [{"byteLength": 84}]
    });
    let mut json_bytes = serde_json::to_vec(&doc).unwrap();
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    out
}

fn pack_glb(doc: &Value, bin: &[u8]) -> Vec<u8> {
    let mut json_bytes = serde_json::to_vec(doc).unwrap();
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    let mut bin_padded = bin.to_vec();
    while !bin_padded.len().is_multiple_of(4) {
        bin_padded.push(0);
    }
    let total = 12 + 8 + json_bytes.len() + 8 + bin_padded.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin_padded.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin_padded);
    out
}

fn tri_doc() -> Value {
    json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}],
        "meshes": [{"name": "tri", "primitives": [{
            "attributes": {"POSITION": 0, "NORMAL": 1},
            "indices": 2
        }]}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"},
            {"bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC3"},
            {"bufferView": 2, "componentType": 5125, "count": 3, "type": "SCALAR"}
        ],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": 36},
            {"buffer": 0, "byteOffset": 36, "byteLength": 36},
            {"buffer": 0, "byteOffset": 72, "byteLength": 12}
        ],
        "buffers": [{"byteLength": 84}]
    })
}

fn tri_bin() -> Vec<u8> {
    let positions: [[f32; 3]; 3] = [[-0.5, 0.0, -0.5], [0.5, 0.0, -0.5], [0.0, 1.0, -0.5]];
    let normals: [[f32; 3]; 3] = [[0.0, 0.0, 1.0]; 3];
    let indices: [u32; 3] = [0, 1, 2];
    let mut bin = Vec::new();
    for p in positions {
        for c in p {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    for n in normals {
        for c in n {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    for i in indices {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    bin
}

#[test]
fn carrega_malha_glb_e_tmodel() {
    let tmp = tempfile::tempdir().unwrap();
    let glb_path = tmp.path().join("tri.glb");
    fs::write(&glb_path, minimal_glb_bytes()).unwrap();
    let mesh = mesh3d::load_mesh(&glb_path).unwrap();
    assert_eq!(mesh.tris.len(), 1, "um triângulo no glb mínimo");
    let (lo, hi) = mesh.bounds().unwrap();
    assert!((lo.x + 0.5).abs() < 1e-4 && (hi.x - 0.5).abs() < 1e-4);
    assert!(lo.y.abs() < 1e-4 && (hi.y - 1.0).abs() < 1e-4);

    let tmodel_path = tmp.path().join("peca.tmodel");
    let doc = json!({
        "format": "techne.tmodel",
        "version": 1,
        "objects": [{
            "id": 1,
            "name": "tri",
            "location": [1.0, 2.0, 3.0],
            "rotation": [0.0, 0.0, 0.0],
            "scale": [1.0, 1.0, 1.0],
            "visible": true,
            "color": [0.2, 0.4, 0.8],
            "verts": [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            "faces": [[0, 1, 2]]
        }]
    });
    fs::write(&tmodel_path, serde_json::to_string(&doc).unwrap()).unwrap();
    let mesh = mesh3d::load_mesh(&tmodel_path).unwrap();
    assert_eq!(mesh.tris.len(), 1);
    let (lo, hi) = mesh.bounds().unwrap();
    assert!((lo.x - 1.0).abs() < 1e-4 && (lo.y - 2.0).abs() < 1e-4 && (lo.z - 3.0).abs() < 1e-4);
    assert!((hi.x - 2.0).abs() < 1e-4 && (hi.y - 3.0).abs() < 1e-4);

    assert!(mesh3d::load_mesh(Path::new("nao_existe.obj")).is_err());
}

// ── física e runtime ─────────────────────────────────────────────────────

fn physics_scene() -> Cena {
    let mut cena = Cena::new("fisica");
    let mut chao = Node::new("chao", "Chao", NodeKind::StaticBody).at(0.0, -0.25, 0.0);
    chao.collision = Some(collision_box([20.0, 0.5, 20.0], false));
    let mut parede = Node::new("parede", "Parede", NodeKind::StaticBody).at(0.0, 1.5, 3.0);
    parede.collision = Some(collision_box([10.0, 3.0, 1.0], false));
    let mut heroi = Node::new("heroi", "Heroi", NodeKind::CharacterBody).at(0.0, 2.0, 0.0);
    heroi.collision = Some(collision_capsule(0.35, 1.8));
    heroi.body = Some(BodyDef::default());
    let mut gatilho = Node::new("gatilho", "Gatilho", NodeKind::Area).at(0.0, 1.0, 1.2);
    gatilho.collision = Some(collision_box([1.5, 2.0, 1.5], true));
    let mut pedra = Node::new("pedra", "Pedra", NodeKind::RigidBody).at(2.0, 3.0, 0.0);
    pedra.collision = Some(collision_sphere(0.4, false));
    pedra.body = Some(BodyDef::default());
    let mut orbe = Node::new("orbe", "Orbe", NodeKind::MeshInstance).at(-2.0, 1.0, 0.0);
    orbe.primitive = Some(PrimitiveDef::Sphere { radius: 0.5 });
    let mut sol = Node::new("sol", "Sol", NodeKind::DirectionalLight);
    let half = (-45.0f32 * 0.5).to_radians();
    sol.transform.rotation = [half.sin(), 0.0, 0.0, half.cos()];
    sol.light = Some(LightDef::default());
    cena.nodes = vec![chao, parede, heroi, gatilho, pedra, orbe, sol];
    cena
}

fn fresh_world() -> World {
    let project = Project::new("teste fisica");
    World::from_project_and_scene(project, physics_scene(), Path::new(".")).unwrap()
}

#[test]
fn fisica_cai_anda_bate_na_parede_pula_e_gatilha() {
    let neutral = PlayerInput::default();
    let mut w = fresh_world();
    for _ in 0..150 {
        w.step_fixed(FIXED_DT, &neutral);
    }
    {
        let ch = w.character.as_ref().expect("personagem");
        assert!(ch.grounded, "deveria estar no chão");
        assert!(ch.pos.y.abs() < 0.05, "altura no chão: {}", ch.pos.y);
    }
    // corpo rígido caiu e assentou na esfera
    {
        let rb = &w.rigid_bodies[0];
        assert!(rb.grounded, "corpo rígido deveria pousar");
        assert!((rb.pos.y - 0.4).abs() < 0.06, "y do rígido: {}", rb.pos.y);
        assert!(
            rb.vel.y.abs() < 0.05,
            "velocidade y do rígido: {}",
            rb.vel.y
        );
    }
    w.take_events();

    let forward = PlayerInput {
        frente: 1.0,
        ..PlayerInput::default()
    };
    for _ in 0..15 {
        w.step_fixed(FIXED_DT, &forward);
    }
    let z_meio = w.character_pos().unwrap().z;
    assert!(
        (z_meio - 1.25).abs() < 0.1,
        "andar 0,25 s a 5 m/s: z={z_meio}"
    );
    let evs = w.take_events();
    assert!(
        evs.iter().any(|e| e.area == "gatilho" && e.entered),
        "entrada no gatilho ausente: {evs:?}"
    );
    for _ in 0..150 {
        w.step_fixed(FIXED_DT, &forward);
    }
    let pos = w.character_pos().unwrap();
    assert!(
        pos.z <= 2.5 - 0.35 + 0.05,
        "atravessou a parede: z={}",
        pos.z
    );
    assert!(pos.z > 1.9, "não chegou à parede: z={}", pos.z);

    let back = PlayerInput {
        frente: -1.0,
        ..PlayerInput::default()
    };
    for _ in 0..120 {
        w.step_fixed(FIXED_DT, &back);
    }
    assert!(w.character_pos().unwrap().z < -1.0);
    let evs = w.take_events();
    assert!(
        evs.iter().any(|e| e.area == "gatilho" && !e.entered),
        "saída do gatilho ausente: {evs:?}"
    );

    // pulo
    w.set_character_pos(v3(0.0, 0.0, 0.0));
    w.step_fixed(FIXED_DT, &neutral);
    assert!(w.character.as_ref().unwrap().grounded);
    let jump = PlayerInput {
        pular: true,
        ..PlayerInput::default()
    };
    w.step_fixed(FIXED_DT, &jump);
    let mut max_y = 0.0f32;
    for _ in 0..120 {
        w.step_fixed(FIXED_DT, &neutral);
        max_y = max_y.max(w.character_pos().unwrap().y);
    }
    assert!(max_y > 0.6, "pulo baixo: {max_y}");
    let ch = w.character.as_ref().unwrap();
    assert!(ch.grounded, "deveria voltar ao chão");
    assert!(ch.pos.y.abs() < 0.05, "pós-pulo y={}", ch.pos.y);
}

#[test]
fn passo_fixo_e_acumulador_sao_deterministicos() {
    let input = PlayerInput {
        frente: 1.0,
        direita: 0.3,
        pular: false,
        yaw: 0.4,
        pitch: 0.1,
    };
    let mut a = fresh_world();
    let mut b = fresh_world();
    for _ in 0..30 {
        a.step_fixed(FIXED_DT, &input);
        b.update(FIXED_DT, &input);
    }
    let pa = a.character_pos().unwrap();
    let pb = b.character_pos().unwrap();
    assert!((pa - pb).len() < 1e-4, "a={pa:?} b={pb:?}");
    assert!((a.time - 0.5).abs() < 1e-3);
    assert!((b.time - 0.5).abs() < 1e-3);
    b.update(0.1, &PlayerInput::default());
    assert!((b.time - 0.6).abs() < 0.02, "6 passos a mais: {}", b.time);
    assert!((a.time - 0.5).abs() < 1e-3);
}

#[test]
fn colisores_esfera_capsula_e_caixa() {
    let mut center = v3(0.8, 0.0, 0.0);
    let n = resolve_mover(
        Shape::Capsule {
            radius: 0.35,
            height: 1.8,
        },
        &mut center,
        Shape::Sphere { radius: 0.5 },
        v3(0.0, 0.0, 0.0),
    )
    .unwrap();
    assert!(n.x > 0.9);
    assert!((center.x - 0.85).abs() < 1e-3, "x={}", center.x);

    let mut b = v3(0.0, 0.2, 0.0);
    let n = resolve_mover(
        Shape::Box {
            half: v3(0.5, 0.5, 0.5),
        },
        &mut b,
        Shape::Box {
            half: v3(5.0, 0.5, 5.0),
        },
        v3(0.0, -0.5, 0.0),
    )
    .unwrap();
    assert!(n.y > 0.9);
    assert!((b.y - 0.5).abs() < 1e-3, "y={}", b.y);

    let mut c = v3(0.5, 0.0, 0.0);
    let n = resolve_mover(
        Shape::Capsule {
            radius: 0.35,
            height: 1.8,
        },
        &mut c,
        Shape::Capsule {
            radius: 0.35,
            height: 1.8,
        },
        v3(0.0, 0.0, 0.0),
    )
    .unwrap();
    assert!(n.x > 0.9);
    assert!((c.x - 0.7).abs() < 1e-3, "x={}", c.x);
}

#[test]
fn camera_do_no_ativo_e_acompanhamento() {
    let mut w = fresh_world();
    let follow = w.camera();
    assert!(follow.target.y > 1.0);
    assert!(follow.eye.z < -2.0, "câmera atrás em -Z: {:?}", follow.eye);
    w.update_camera(&PlayerInput {
        yaw: 1.0,
        pitch: 0.3,
        ..PlayerInput::default()
    });
    let turned = w.camera();
    assert!((turned.eye.x - follow.eye.x).abs() > 1.0);

    let tmp = tempfile::tempdir().unwrap();
    let mut cena = Cena::new("camera");
    let mut cam = Node::new("cam", "Cam", NodeKind::Camera).at(1.0, 2.0, 3.0);
    cam.camera = Some(CameraDef {
        fov: 60.0,
        near: 0.1,
        far: 200.0,
        active: true,
        ..CameraDef::default()
    });
    cena.nodes.push(cam);
    let world = World::from_project_and_scene(Project::new("cam"), cena, tmp.path()).unwrap();
    let c = world.camera();
    assert!(
        (c.eye.x - 1.0).abs() < 1e-4
            && (c.eye.y - 2.0).abs() < 1e-4
            && (c.eye.z - 3.0).abs() < 1e-4
    );
    assert!((c.fovy - 60.0).abs() < 1e-4);
    assert!((c.near - 0.1).abs() < 1e-4 && (c.far - 200.0).abs() < 1e-4);
    let fwd = c.forward();
    assert!(fwd.z < -0.99, "câmera olha para -Z: {fwd:?}");
}

// ── preview ──────────────────────────────────────────────────────────────

#[test]
fn preview_software_desenha_cena_e_personagem() {
    let mut w = fresh_world();
    let neutral = PlayerInput::default();
    for _ in 0..150 {
        w.step_fixed(FIXED_DT, &neutral);
    }
    let (pw, ph) = (160usize, 120usize);
    let f = render_preview(&w, pw, ph);
    assert_eq!(f.w, pw);
    assert_eq!(f.h, ph);
    assert_eq!(f.rgba.len(), pw * ph * 4);
    assert!(f.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    let bright = f
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 > 30)
        .count();
    assert!(bright > pw * ph / 2, "quadro ficou preto: {bright}");
    let orange = f
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] > 80 && p[0] > p[1] + 25 && p[1] > p[2] + 15)
        .count();
    assert!(
        orange > 10,
        "personagem laranja não apareceu: {orange} pixels"
    );

    // câmera do nó + material .tmat tingindo a primitiva
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir_all(tmp.path().join("materiais")).unwrap();
    Material::new("vermelho", [0.9, 0.12, 0.08, 1.0])
        .save(&tmp.path().join("materiais/vermelho.tmat"))
        .unwrap();
    let mut cena = Cena::new("cam");
    let mut cam = Node::new("cam", "Cam", NodeKind::Camera).at(0.0, 0.2, 4.0);
    cam.camera = Some(CameraDef::default());
    let mut caixa = Node::new("caixa", "Caixa", NodeKind::MeshInstance);
    caixa.primitive = Some(PrimitiveDef::Box {
        size: [1.0, 1.0, 1.0],
    });
    caixa.material = Some("materiais/vermelho.tmat".into());
    cena.nodes.push(cam);
    cena.nodes.push(caixa);
    let world = World::from_project_and_scene(Project::new("cam"), cena, tmp.path()).unwrap();
    assert!(world.node_state("caixa").unwrap().material.is_some());
    let f = render_preview(&world, 120, 90);
    let p = ((45 * 120) + 60) * 4;
    assert!(
        f.rgba[p] > 100 && f.rgba[p] > f.rgba[p + 2] + 40,
        "centro deveria ser a caixa vermelha: {:?}",
        &f.rgba[p..p + 4]
    );
}

// ── bundle anima.game ────────────────────────────────────────────────────

#[test]
fn bundle_exporta_e_importa_ida_e_volta() {
    let src = tempfile::tempdir().unwrap();
    let root = src.path();
    fs::create_dir_all(root.join("cenas")).unwrap();
    fs::create_dir_all(root.join("assets/materiais")).unwrap();
    fs::create_dir_all(root.join("assets/modelos")).unwrap();
    fs::create_dir_all(root.join("assets/texturas")).unwrap();
    fs::create_dir_all(root.join("assets/scripts")).unwrap();

    let project_path = root.join("jogo.tanima");
    let mut project = Project::new("Jogo Teste");
    project.scenes = vec!["cenas/main.tcena".into(), "cenas/extra.tcena".into()];
    project.meta = json!({"origem": "godot"});
    project.save(&project_path).unwrap();

    let mut mat = Material::new("parede", [0.2, 0.3, 0.8, 1.0]);
    mat.albedo_texture = Some("texturas/ladrilho.png".into());
    mat.normal_texture = Some("texturas/ladrilho_normal.png".into());
    mat.save(&root.join("assets/materiais/parede.tmat"))
        .unwrap();
    fs::write(root.join("assets/texturas/ladrilho.png"), b"png-de-teste").unwrap();
    fs::write(
        root.join("assets/texturas/ladrilho_normal.png"),
        b"png-normal",
    )
    .unwrap();
    fs::write(root.join("assets/modelos/caixa.glb"), minimal_glb_bytes()).unwrap();
    fs::write(
        root.join("assets/scripts/player.gd"),
        b"extends CharacterBody3D\n",
    )
    .unwrap();

    let mut main = Cena::new("principal");
    let mut chao = Node::new("chao", "Chao", NodeKind::StaticBody).at(0.0, -0.25, 0.0);
    chao.collision = Some(collision_box([30.0, 0.5, 30.0], false));
    let mut heroi = Node::new("heroi", "Heroi", NodeKind::CharacterBody).at(0.0, 1.0, 0.0);
    heroi.collision = Some(collision_capsule(0.35, 1.8));
    heroi.body = Some(BodyDef::default());
    heroi.script = Some("scripts/player.gd".into());
    let mut caixa = Node::new("caixa", "Caixa", NodeKind::MeshInstance).at(-2.0, 0.5, -2.0);
    caixa.mesh = Some("modelos/caixa.glb".into());
    caixa.material = Some("materiais/parede.tmat".into());
    let mut perdido = Node::new("perdido", "Perdido", NodeKind::MeshInstance).at(5.0, 0.5, 0.0);
    perdido.mesh = Some("modelos/nao_existe.glb".into());
    main.nodes = vec![chao, heroi, caixa, perdido];
    main.save(&root.join("cenas/main.tcena")).unwrap();
    Cena::new("extra")
        .save(&root.join("cenas/extra.tcena"))
        .unwrap();

    let bundle = tempfile::tempdir().unwrap();
    let manifest = export_game(&project_path, bundle.path()).unwrap();
    assert_eq!(manifest.format, "anima.game");
    assert_eq!(manifest.version, 2);
    assert_eq!(manifest.engine, "anima-engine-3d");
    assert_eq!(manifest.name, "Jogo Teste");
    assert_eq!(manifest.main_scene, "cenas/main.tcena");
    assert_eq!(manifest.nodes, 4);
    assert_eq!(manifest.project, "jogo.tanima");
    assert_eq!(
        manifest.scenes,
        vec![
            "cenas/extra.tcena".to_string(),
            "cenas/main.tcena".to_string()
        ]
    );
    assert_eq!(
        manifest.materials,
        vec!["assets/materiais/parede.tmat".to_string()]
    );
    assert_eq!(
        manifest.assets,
        vec![
            "assets/modelos/caixa.glb".to_string(),
            "assets/texturas/ladrilho.png".to_string(),
            "assets/texturas/ladrilho_normal.png".to_string()
        ]
    );
    assert_eq!(
        manifest.scripts,
        vec!["assets/scripts/player.gd".to_string()]
    );
    assert_eq!(manifest.missing, vec!["modelos/nao_existe.glb".to_string()]);

    for rel in [
        "manifest.json",
        "jogo.tanima",
        "cenas/main.tcena",
        "cenas/extra.tcena",
        "assets/materiais/parede.tmat",
        "assets/modelos/caixa.glb",
        "assets/texturas/ladrilho.png",
        "assets/texturas/ladrilho_normal.png",
        "assets/scripts/player.gd",
    ] {
        assert!(bundle.path().join(rel).exists(), "faltou no bundle: {rel}");
    }
    assert_eq!(
        fs::read(root.join("assets/scripts/player.gd")).unwrap(),
        fs::read(bundle.path().join("assets/scripts/player.gd")).unwrap()
    );
    assert_eq!(
        fs::read(root.join("assets/modelos/caixa.glb")).unwrap(),
        fs::read(bundle.path().join("assets/modelos/caixa.glb")).unwrap()
    );
    let manifest_disk: Value =
        serde_json::from_str(&fs::read_to_string(bundle.path().join("manifest.json")).unwrap())
            .unwrap();
    assert_eq!(manifest_disk["format"], "anima.game");
    assert_eq!(manifest_disk["version"], 2);
    assert_eq!(manifest_disk["engine"], "anima-engine-3d");
    assert_eq!(manifest_disk["nodes"], 4);

    let imported = import_game(bundle.path()).unwrap();
    assert_eq!(imported.manifest, manifest);
    assert_eq!(imported.project, project);
    assert_eq!(imported.project.meta, json!({"origem": "godot"}));
    assert_eq!(imported.root, bundle.path());
    assert!(
        !imported.world.meshes.is_empty(),
        "glb do bundle deveria carregar no preview"
    );
    let caixa_state = imported.world.node_state("caixa").unwrap();
    assert!(caixa_state.mesh.is_some());
    assert!(caixa_state.material.is_some());
    assert!(
        imported
            .world
            .missing_assets
            .iter()
            .any(|m| m.contains("nao_existe")),
        "asset ausente deveria ser registrado"
    );

    let mut w = imported.world;
    for _ in 0..90 {
        w.step_fixed(FIXED_DT, &PlayerInput::default());
    }
    assert!(w.character.as_ref().unwrap().grounded);
    let frame = render_preview(&w, 96, 72);
    assert_eq!(frame.rgba.len(), 96 * 72 * 4);

    assert_eq!(import_project(bundle.path()).unwrap(), project);
    assert!(import_world(bundle.path()).unwrap().character.is_some());
}

// ── regressões da revisão crítica ───────────────────────────────────────

#[test]
fn projeto_com_main_scene_customizado_sem_scenes() {
    let p = Project::from_json(
        r#"{"format":"anima.projeto","version":1,"name":"x","main_scene":"cenas/outra.tcena"}"#,
    )
    .unwrap();
    assert_eq!(p.main_scene, "cenas/outra.tcena");
    assert_eq!(p.scenes, vec!["cenas/outra.tcena".to_string()]);
    assert!(p.validate().is_ok());

    let vazio = Project::from_json(
        r#"{"format":"anima.projeto","version":1,"name":"x","main_scene":"cenas/outra.tcena","scenes":[]}"#,
    )
    .unwrap();
    assert_eq!(vazio.scenes, vec!["cenas/outra.tcena".to_string()]);

    let d = Project::default();
    assert_eq!(d.scenes, vec!["cenas/main.tcena".to_string()]);

    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir_all(tmp.path().join("cenas")).unwrap();
    Cena::new("outra")
        .save(&tmp.path().join("cenas/outra.tcena"))
        .unwrap();
    fs::write(
        tmp.path().join("jogo.tanima"),
        r#"{"format":"anima.projeto","version":1,"name":"x","main_scene":"cenas/outra.tcena"}"#,
    )
    .unwrap();
    let w = World::from_project(&tmp.path().join("jogo.tanima")).unwrap();
    assert_eq!(w.cena.name, "outra");
}

#[test]
fn caminhos_confinados_sem_traversal_nem_symlink_externo() {
    let base = tempfile::tempdir().unwrap();
    let root = base.path().join("proj");
    fs::create_dir_all(root.join("cenas")).unwrap();
    fs::create_dir_all(root.join("assets/modelos")).unwrap();
    let fora_cena = base.path().join("fora.tcena");
    Cena::new("fora").save(&fora_cena).unwrap();
    let fora_glb = base.path().join("segredo.glb");
    fs::write(&fora_glb, minimal_glb_bytes()).unwrap();
    Cena::new("ok")
        .save(&root.join("cenas/main.tcena"))
        .unwrap();
    fs::write(root.join("assets/ok.txt"), b"ok").unwrap();

    let root_canon = fs::canonicalize(&root).unwrap();
    let ok = motor::project::resolve_existing(&root, "assets", "ok.txt").unwrap();
    assert!(ok.starts_with(&root_canon));
    assert!(motor::project::resolve_existing(&root, "assets", "modelos/../ok.txt").is_none());
    assert!(motor::project::resolve_existing(&root, "assets", "../fora.tcena").is_none());
    assert!(
        motor::project::resolve_existing(&root, "assets", fora_cena.to_str().unwrap()).is_none()
    );
    assert!(
        motor::project::resolve_existing(&root, "assets", "cenas/main.tcena")
            .unwrap()
            .is_file()
    );

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&fora_cena, root.join("link.tcena")).unwrap();
        assert!(motor::project::resolve_existing(&root, "assets", "link.tcena").is_none());
        std::os::unix::fs::symlink(&fora_glb, root.join("assets/modelos/link.glb")).unwrap();
        assert!(motor::project::resolve_existing(&root, "assets", "modelos/link.glb").is_none());
    }

    // main_scene fora da raiz nem é salvo nem monta mundo
    let mal = root.join("mal.tanima");
    let mut proj_mal = Project::new("mal");
    proj_mal.main_scene = "../fora.tcena".into();
    proj_mal.scenes = vec!["../fora.tcena".into()];
    assert!(proj_mal.save(&mal).is_err());
    std::fs::write(
        &mal,
        serde_json::json!({
            "format": "anima.projeto", "version": 1, "name": "mal",
            "main_scene": "../fora.tcena", "scenes": ["../fora.tcena"]
        })
        .to_string(),
    )
    .unwrap();
    assert!(World::from_project(&mal).is_err());

    // export_game não copia symlink externo: entra em missing
    let mut cena = Cena::new("main");
    let mut malha = Node::new("malha", "Malha", NodeKind::MeshInstance);
    malha.mesh = Some("modelos/link.glb".into());
    cena.nodes.push(malha);
    cena.save(&root.join("cenas/main.tcena")).unwrap();
    let mut proj_ok = Project::new("ok");
    proj_ok.main_scene = "cenas/main.tcena".into();
    proj_ok.scenes = vec!["cenas/main.tcena".into()];
    proj_ok.save(&root.join("jogo.tanima")).unwrap();
    let bundle = tempfile::tempdir().unwrap();
    let manifest = export_game(&root.join("jogo.tanima"), bundle.path()).unwrap();
    assert!(
        manifest.missing.iter().any(|m| m == "modelos/link.glb"),
        "missing={:?}",
        manifest.missing
    );
    assert!(!bundle.path().join("assets/modelos/link.glb").exists());
    assert!(!bundle.path().join("link.glb").exists());

    // importação recusa symlink de projeto apontando para fora do bundle
    let bundle_mal = tempfile::tempdir().unwrap();
    let fora_proj = base.path().join("fora_proj.tanima");
    Project::new("fora").save(&fora_proj).unwrap();
    let manifest_doc = GameManifest {
        name: "mal".into(),
        main_scene: "cenas/main.tcena".into(),
        project: "jogo.tanima".into(),
        ..GameManifest::default()
    };
    manifest_doc.save(bundle_mal.path()).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&fora_proj, bundle_mal.path().join("jogo.tanima")).unwrap();
        assert!(import_project(bundle_mal.path()).is_err());
        assert!(import_world(bundle_mal.path()).is_err());
        assert!(import_game(bundle_mal.path()).is_err());

        // cena do bundle com symlink para fora também falha ao montar mundo
        let bundle_cena = tempfile::tempdir().unwrap();
        Project::new("x")
            .save(&bundle_cena.path().join("jogo.tanima"))
            .unwrap();
        fs::create_dir_all(bundle_cena.path().join("cenas")).unwrap();
        std::os::unix::fs::symlink(&fora_cena, bundle_cena.path().join("cenas/main.tcena"))
            .unwrap();
        GameManifest {
            name: "x".into(),
            main_scene: "cenas/main.tcena".into(),
            project: "jogo.tanima".into(),
            ..GameManifest::default()
        }
        .save(bundle_cena.path())
        .unwrap();
        assert!(import_world(bundle_cena.path()).is_err());
        assert!(import_game(bundle_cena.path()).is_err());
    }
}

#[test]
fn camera_de_no_herda_rotacao_do_pai() {
    let tmp = tempfile::tempdir().unwrap();
    let mut cena = Cena::new("cam");
    let ang = 90.0f32.to_radians() * 0.5;
    let mut pai = Node::new("pai", "Pai", NodeKind::Node3d).at(2.0, 0.0, 0.0);
    pai.transform.rotation = [0.0, ang.sin(), 0.0, ang.cos()];
    let mut cam = Node::new("cam", "Cam", NodeKind::Camera).with_parent("pai");
    cam.transform.translation = [0.0, 0.0, 1.0];
    cam.camera = Some(CameraDef::default());
    cena.nodes = vec![pai, cam];

    let world = World::from_project_and_scene(Project::new("cam"), cena, tmp.path()).unwrap();
    let c = world.camera();
    assert!(
        (c.eye.x - 3.0).abs() < 1e-4 && c.eye.y.abs() < 1e-4 && c.eye.z.abs() < 1e-4,
        "eye={:?}",
        c.eye
    );
    let fwd = c.forward();
    assert!(
        (fwd.x + 1.0).abs() < 1e-4 && fwd.y.abs() < 1e-4 && fwd.z.abs() < 1e-4,
        "fwd={fwd:?}"
    );
    assert!(c.up.y > 0.99, "up={:?}", c.up);
}

#[test]
fn input_nao_finito_nao_contamina_o_mundo() {
    let mut w = fresh_world();
    w.update_camera(&PlayerInput {
        yaw: 0.5,
        pitch: 0.2,
        ..PlayerInput::default()
    });
    w.update_camera(&PlayerInput {
        yaw: f32::NAN,
        pitch: f32::INFINITY,
        ..PlayerInput::default()
    });
    assert!(w.camera_yaw.is_finite() && w.camera_pitch.is_finite());
    assert!((w.camera_yaw - 0.5).abs() < 1e-6);
    let c = w.camera();
    assert!(c.eye.x.is_finite() && c.eye.y.is_finite() && c.eye.z.is_finite());

    let bad = PlayerInput {
        frente: f32::NAN,
        direita: f32::INFINITY,
        yaw: f32::NAN,
        pitch: f32::NEG_INFINITY,
        pular: false,
    };
    for _ in 0..5 {
        w.step_fixed(FIXED_DT, &bad);
    }
    let ch = w.character.as_ref().unwrap();
    assert!(ch.pos.x.is_finite() && ch.pos.y.is_finite() && ch.pos.z.is_finite());
    assert!(ch.vel.x.is_finite() && ch.vel.y.is_finite() && ch.vel.z.is_finite());
    assert!(w.time.is_finite());
    for st in &w.nodes {
        assert!(
            st.world.m.iter().all(|v| v.is_finite()),
            "nó {} não finito",
            st.node.id
        );
    }
    for rb in &w.rigid_bodies {
        assert!(rb.pos.x.is_finite() && rb.pos.y.is_finite() && rb.pos.z.is_finite());
        assert!(rb.vel.x.is_finite() && rb.vel.y.is_finite() && rb.vel.z.is_finite());
    }
    let c = w.camera();
    assert!(c.eye.x.is_finite() && c.eye.y.is_finite() && c.eye.z.is_finite());
    assert!(c.target.x.is_finite() && c.target.y.is_finite() && c.target.z.is_finite());
    w.update(f32::NAN, &bad);
    assert!(w.time.is_finite());
}

#[test]
fn glb_truncado_ou_corrompido_retorna_erro_sem_panico() {
    let full = minimal_glb_bytes();
    for n in 0..full.len() {
        assert!(
            Glb::parse(&full[..n], |_, _| None).is_none(),
            "prefixo {n} deveria falhar"
        );
    }
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("trunc.glb");
    for n in [0usize, 4, 11, 12, full.len() / 2, full.len() - 1] {
        fs::write(&path, &full[..n]).unwrap();
        assert!(
            mesh3d::load_mesh(&path).is_err(),
            "prefixo {n} em load_mesh"
        );
    }

    let mut doc = tri_doc();
    doc["accessors"][0]["count"] = json!(1_000_000_000u64);
    assert!(Glb::parse(&pack_glb(&doc, &tri_bin()), |_, _| None).is_none());

    let mut doc = tri_doc();
    doc["accessors"][0]["byteOffset"] = json!(1_000_000u64);
    assert!(Glb::parse(&pack_glb(&doc, &tri_bin()), |_, _| None).is_none());

    let mut doc = tri_doc();
    doc["bufferViews"][0]["byteOffset"] = json!(10_000u64);
    assert!(Glb::parse(&pack_glb(&doc, &tri_bin()), |_, _| None).is_none());

    let mut doc = tri_doc();
    doc["meshes"][0]["primitives"][0]["attributes"]["POSITION"] = json!(99);
    assert!(Glb::parse(&pack_glb(&doc, &tri_bin()), |_, _| None).is_none());

    let mut bin = tri_bin();
    let last = bin.len() - 12;
    bin[last..last + 4].copy_from_slice(&99u32.to_le_bytes());
    assert!(Glb::parse(&pack_glb(&tri_doc(), &bin), |_, _| None).is_none());

    let mut doc = tri_doc();
    doc["nodes"][0]["children"] = json!([99]);
    assert!(Glb::parse(&pack_glb(&doc, &tri_bin()), |_, _| None).is_none());

    let mut doc = tri_doc();
    doc["nodes"] = json!([{"children": [1]}, {"children": [0]}]);
    assert!(Glb::parse(&pack_glb(&doc, &tri_bin()), |_, _| None).is_none());

    let mut doc = tri_doc();
    doc["nodes"][0]["translation"] = json!([1.0, 2.0]);
    assert!(Glb::parse(&pack_glb(&doc, &tri_bin()), |_, _| None).is_none());

    let mut doc = tri_doc();
    doc["animations"] = json!([{
        "samplers": [],
        "channels": [{"sampler": 0, "target": {"node": 0, "path": "translation"}}]
    }]);
    assert!(Glb::parse(&pack_glb(&doc, &tri_bin()), |_, _| None).is_none());

    for i in 0..full.len() {
        let mut b = full.clone();
        b[i] = b[i].wrapping_add(0xB7);
        let _ = Glb::parse(&b, |_, _| None);
    }
}

#[test]
fn glb_matrix_em_raiz_e_filho_indices_sequenciais_e_material_branco() {
    let ang = 90.0f32.to_radians() * 0.5;
    let qy = [0.0, ang.sin(), 0.0, ang.cos()];
    // glTF: colunas = eixos escalados (T * R * S); R = giro 90° em Y.
    let parent_matrix: Vec<Value> = vec![
        0.0, 0.0, -2.0, 0.0, // coluna X * 2
        0.0, 3.0, 0.0, 0.0, // coluna Y * 3
        4.0, 0.0, 0.0, 0.0, // coluna Z * 4
        1.0, 2.0, 3.0, 1.0, // translação
    ]
    .into_iter()
    .map(|v| json!(v))
    .collect();
    let child_matrix: Vec<Value> = vec![
        1.0, 0.0, 0.0, 0.0, // X
        0.0, 1.0, 0.0, 0.0, // Y
        0.0, 0.0, 1.0, 0.0, // Z
        0.0, 0.0, 1.0, 1.0, // translação (0, 0, 1)
    ]
    .into_iter()
    .map(|v| json!(v))
    .collect();
    let doc = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [
            {"matrix": parent_matrix, "children": [1]},
            {"matrix": child_matrix, "mesh": 0}
        ],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}}]}],
        "materials": [{"pbrMetallicRoughness": {"baseColorFactor": [0.1, 0.2, 0.3, 1.0]}}],
        "accessors": [{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"}],
        "bufferViews": [{"buffer": 0, "byteOffset": 0, "byteLength": 36}],
        "buffers": [{"byteLength": 36}]
    });
    let bin = tri_bin();
    let glb = Glb::parse(&pack_glb(&doc, &bin[..36]), |_, _| None).expect("glb válido");
    assert_eq!(glb.prims.len(), 1);
    let prim = &glb.prims[0];
    assert_eq!(prim.idx, vec![0, 1, 2], "sem índices usa sequência");
    assert_eq!(
        prim.color,
        [1.0, 1.0, 1.0],
        "sem material usa branco, não material 0"
    );
    assert!(prim.tex.is_none());

    let n0 = &glb.nodes[0];
    assert!(
        (n0.t.x - 1.0).abs() < 1e-4 && (n0.t.y - 2.0).abs() < 1e-4 && (n0.t.z - 3.0).abs() < 1e-4
    );
    assert!(
        (n0.s.x - 2.0).abs() < 1e-4 && (n0.s.y - 3.0).abs() < 1e-4 && (n0.s.z - 4.0).abs() < 1e-4
    );
    let dot = (n0.r[0] * qy[0] + n0.r[1] * qy[1] + n0.r[2] * qy[2] + n0.r[3] * qy[3]).abs();
    assert!(dot > 0.999, "quatérnio decomposto={:?}", n0.r);
    let n1 = &glb.nodes[1];
    assert!((n1.t.x).abs() < 1e-4 && (n1.t.y).abs() < 1e-4 && (n1.t.z - 1.0).abs() < 1e-4);

    let world = glb.pose(None, 0.0);
    let child = world[1];
    assert!(
        (child.m[3] - 5.0).abs() < 1e-3
            && (child.m[7] - 2.0).abs() < 1e-3
            && (child.m[11] - 3.0).abs() < 1e-3,
        "translação do filho={:?}",
        (child.m[3], child.m[7], child.m[11])
    );
}

#[test]
fn glb_estatico_sem_skin_carrega_e_renderiza() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("estatico.glb");
    fs::write(&path, minimal_glb_bytes()).unwrap();
    let glb = load_glb(&path).expect("glb sem skin deve carregar");
    assert!(glb.joints.is_empty());

    let look = Look::default();
    let xform = M4::identity();
    let cam = Camera {
        eye: v3(0.0, 0.5, 3.0),
        target: v3(0.0, 0.5, 0.0),
        fovy: 60.0,
    };
    let buf = render::rasterize(&glb, None, 0.0, &xform, &cam, 64, 64, &look);
    assert!(
        buf.t.iter().any(|&d| d < f32::MAX),
        "triângulo estático não foi rasterizado"
    );
    let depth = render::shadow_map(&glb, None, 0.0, &xform, &look, v3(0.0, 0.5, 0.0), 2.0, 64);
    assert_eq!(depth.len(), 64 * 64);
    assert!(depth.iter().any(|&d| d < 1.0), "sombra estática vazia");

    let mut engine = Engine::new(Some(glb));
    let frame = engine.frame(
        48,
        32,
        &Compose {
            split: false,
            labels: false,
            exposure: 1.0,
        },
    );
    assert_eq!(frame.rgba.len(), 48 * 32 * 4);
    assert!(frame.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
}

#[test]
fn export_game_aceita_cenas_extras_invalidas_e_recusa_out_dir_na_raiz() {
    let src = tempfile::tempdir().unwrap();
    let root = src.path();
    fs::create_dir_all(root.join("cenas")).unwrap();
    Cena::new("main")
        .save(&root.join("cenas/main.tcena"))
        .unwrap();
    fs::write(root.join("cenas/ruim.tcena"), b"{isso nao e json").unwrap();
    let project_path = root.join("jogo.tanima");
    let mut project = Project::new("cenas");
    project.main_scene = "cenas/main.tcena".into();
    project.scenes = vec![
        "cenas/main.tcena".into(),
        "cenas/falta.tcena".into(),
        "cenas/ruim.tcena".into(),
    ];
    project.save(&project_path).unwrap();
    let original = fs::read(&project_path).unwrap();
    let main_original = fs::read(root.join("cenas/main.tcena")).unwrap();

    assert!(export_game(&project_path, root).is_err());
    let dentro = root.join("saida");
    assert!(export_game(&project_path, &dentro).is_err());
    assert!(!dentro.exists(), "não deveria criar out_dir dentro da raiz");
    assert_eq!(fs::read(&project_path).unwrap(), original);
    assert_eq!(
        fs::read(root.join("cenas/main.tcena")).unwrap(),
        main_original
    );

    let bundle = tempfile::tempdir().unwrap();
    let manifest = export_game(&project_path, bundle.path()).unwrap();
    assert_eq!(manifest.scenes, vec!["cenas/main.tcena".to_string()]);
    assert!(
        manifest.missing.iter().any(|m| m == "cenas/falta.tcena"),
        "missing={:?}",
        manifest.missing
    );
    assert!(
        manifest.missing.iter().any(|m| m == "cenas/ruim.tcena"),
        "missing={:?}",
        manifest.missing
    );
    assert!(!bundle.path().join("cenas/falta.tcena").exists());
    assert!(!bundle.path().join("cenas/ruim.tcena").exists());

    let mut sem_main = Project::new("sem");
    sem_main.main_scene = "cenas/inexistente.tcena".into();
    sem_main.scenes = vec!["cenas/inexistente.tcena".into()];
    let sem_path = root.join("sem.tanima");
    sem_main.save(&sem_path).unwrap();
    let bundle2 = tempfile::tempdir().unwrap();
    assert!(export_game(&sem_path, bundle2.path()).is_err());
}

#[test]
fn preview_herda_visibilidade_do_pai() {
    let tmp = tempfile::tempdir().unwrap();
    let make_world = |parent_visible: bool, include_child: bool| {
        let mut cena = Cena::new("vis");
        let mut cam = Node::new("cam", "Cam", NodeKind::Camera).at(0.0, 0.5, 4.0);
        cam.camera = Some(CameraDef::default());
        cena.nodes.push(cam);
        let mut pai = Node::new("pai", "Pai", NodeKind::Node3d);
        pai.visible = parent_visible;
        cena.nodes.push(pai);
        if include_child {
            let mut filho = Node::new("filho", "Filho", NodeKind::MeshInstance).with_parent("pai");
            filho.primitive = Some(PrimitiveDef::Box {
                size: [1.0, 1.0, 1.0],
            });
            cena.nodes.push(filho);
        }
        World::from_project_and_scene(Project::new("vis"), cena, tmp.path()).unwrap()
    };
    let hidden = render_preview(&make_world(false, true), 80, 60);
    let absent = render_preview(&make_world(true, false), 80, 60);
    let shown = render_preview(&make_world(true, true), 80, 60);
    assert_eq!(
        hidden.rgba, absent.rgba,
        "filho de pai invisível não deveria desenhar"
    );
    assert_ne!(hidden.rgba, shown.rgba, "filho visível deveria desenhar");
}

#[test]
fn preview_character_body_com_primitiva_levanta_aos_pes() {
    let tmp = tempfile::tempdir().unwrap();
    let mut cena = Cena::new("lift");
    let mut cam = Node::new("cam", "Cam", NodeKind::Camera).at(0.0, 1.2, 4.0);
    cam.camera = Some(CameraDef::default());
    let mut heroi = Node::new("heroi", "Heroi", NodeKind::CharacterBody).at(0.0, 0.0, 0.0);
    heroi.primitive = Some(PrimitiveDef::Box {
        size: [0.7, 1.8, 0.7],
    });
    heroi.collision = Some(collision_capsule(0.35, 1.8));
    cena.nodes = vec![cam, heroi];

    let world = World::from_project_and_scene(Project::new("lift"), cena, tmp.path()).unwrap();
    let f = render_preview(&world, 96, 72);
    let p = ((36 * 96) + 48) * 4;
    let px = &f.rgba[p..p + 4];
    assert!(
        px[0] > 80 && px[0] as i32 > px[1] as i32 + 25 && px[1] as i32 > px[2] as i32 + 15,
        "centro deveria ser o personagem levantado: {px:?}"
    );
}

#[test]
fn colisores_caixa_capsula_esfera_e_interior() {
    // mover caixa contra esfera
    let mut c = v3(0.8, 0.0, 0.0);
    let n = resolve_mover(
        Shape::Box {
            half: v3(0.5, 0.5, 0.5),
        },
        &mut c,
        Shape::Sphere { radius: 0.5 },
        v3(0.0, 0.0, 0.0),
    )
    .unwrap();
    assert!(n.x > 0.9, "n={n:?}");
    assert!((c.x - 1.0).abs() < 1e-3, "x={}", c.x);

    // esfera dentro de caixa sai pela face mais próxima
    let mut c = v3(0.1, 0.0, 0.0);
    let n = resolve_mover(
        Shape::Sphere { radius: 0.25 },
        &mut c,
        Shape::Box {
            half: v3(0.5, 0.5, 0.5),
        },
        v3(0.0, 0.0, 0.0),
    )
    .unwrap();
    assert!(n.x > 0.9, "n={n:?}");
    assert!((c.x - 0.75).abs() < 1e-3, "x={}", c.x);

    // cápsula contra caixa
    let mut c = v3(0.8, 0.0, 0.0);
    let n = resolve_mover(
        Shape::Capsule {
            radius: 0.35,
            height: 1.8,
        },
        &mut c,
        Shape::Box {
            half: v3(0.5, 0.5, 0.5),
        },
        v3(0.0, 0.0, 0.0),
    )
    .unwrap();
    assert!(n.x > 0.9, "n={n:?}");
    assert!((c.x - 0.85).abs() < 1e-3, "x={}", c.x);

    // caixa contra cápsula
    let mut c = v3(0.8, 0.0, 0.0);
    let n = resolve_mover(
        Shape::Box {
            half: v3(0.5, 0.5, 0.5),
        },
        &mut c,
        Shape::Capsule {
            radius: 0.35,
            height: 1.8,
        },
        v3(0.0, 0.0, 0.0),
    )
    .unwrap();
    assert!(n.x > 0.9, "n={n:?}");
    assert!((c.x - 0.85).abs() < 1e-3, "x={}", c.x);

    // caixa dentro de caixa
    let mut c = v3(0.0, 0.0, 0.0);
    let n = resolve_mover(
        Shape::Box {
            half: v3(0.5, 0.5, 0.5),
        },
        &mut c,
        Shape::Box {
            half: v3(0.5, 0.5, 0.5),
        },
        v3(0.0, 0.0, 0.0),
    )
    .unwrap();
    assert!(n.x > 0.9, "n={n:?}");
    assert!((c.x - 1.0).abs() < 1e-3, "x={}", c.x);

    // cápsula dentro de caixa
    let mut c = v3(0.1, 0.0, 0.0);
    let n = resolve_mover(
        Shape::Capsule {
            radius: 0.25,
            height: 1.0,
        },
        &mut c,
        Shape::Box {
            half: v3(0.5, 0.5, 0.5),
        },
        v3(0.0, 0.0, 0.0),
    )
    .unwrap();
    assert!(n.x > 0.9, "n={n:?}");
    assert!((c.x - 0.75).abs() < 1e-3, "x={}", c.x);
}

// ── ponte Godot: formas de colisão, câmera/luz e fallback ───────────────

#[test]
fn cena_da_ponte_com_formas_de_colisao_camera_e_spot_valida_no_motor() {
    let texto = include_str!("../../godot/tests/fixtures/colisoes/expected_main.tcena");
    let cena = Cena::from_json(texto).expect("cena importada da ponte deve carregar no motor");
    cena.validate().unwrap();

    let por_nome = |nome: &str| cena.nodes.iter().find(|n| n.name == nome).unwrap();
    for (nome, shape) in [
        ("Caixa", CollisionShape::Box),
        ("Esfera", CollisionShape::Sphere),
        ("Capsula", CollisionShape::Capsule),
        ("Cilindro", CollisionShape::Cylinder),
        ("Limite", CollisionShape::WorldBoundary),
        ("Convexo", CollisionShape::ConvexPolygon),
        ("Concavo", CollisionShape::ConcavePolygon),
        ("Raio", CollisionShape::Unknown),
    ] {
        let col = por_nome(nome).collision.as_ref().expect("collision");
        assert_eq!(col.shape, shape, "forma de {nome}");
    }
    let nomes: Vec<&str> = CollisionShape::ALL.iter().map(|s| s.as_str()).collect();
    assert_eq!(
        nomes,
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
    for nome in nomes {
        assert_eq!(CollisionShape::parse(nome).unwrap().as_str(), nome);
    }

    let cam = por_nome("Camera").camera.as_ref().expect("camera");
    assert!(cam.active);
    assert_eq!(cam.projection, "orthogonal");
    assert_eq!(cam.size, 4.5);
    let luz = por_nome("Lanterna").light.as_ref().expect("light");
    assert_eq!(luz.angle, 32.0);
    assert!(luz.shadow_enabled);
    assert_eq!(luz.attenuation, Some(1.0));
    assert_eq!(luz.spot_angle_attenuation, Some(0.5));

    // Salvar pelo motor mantém os campos e relê igual.
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("main.tcena");
    cena.save(&path).unwrap();
    let relida = Cena::load(&path).unwrap();
    assert_eq!(relida, cena);
    let disk = fs::read_to_string(&path).unwrap();
    assert!(disk.starts_with("[tcena format=2 uid=\"uid://"), "{disk}");
    let no = |nome: &str| relida.nodes.iter().find(|n| n.name == nome).unwrap();
    assert_eq!(no("Camera").camera.as_ref().unwrap().active, true);
    assert_eq!(
        no("Camera").camera.as_ref().unwrap().projection,
        "orthogonal"
    );
    assert_eq!(no("Camera").camera.as_ref().unwrap().size, 4.5);
    assert_eq!(no("Lanterna").light.as_ref().unwrap().angle, 32.0);
    assert!(no("Lanterna").light.as_ref().unwrap().shadow_enabled);
    assert_eq!(
        no("Cilindro").collision.as_ref().unwrap().shape,
        CollisionShape::Cylinder
    );
    assert_eq!(
        no("Raio").collision.as_ref().unwrap().shape,
        CollisionShape::Unknown
    );

    // Alias da ponte: `current` e `spot_angle` também entram sozinhos.
    let cam_ponte: CameraDef = serde_json::from_value(json!({
        "fov": 60.0, "near": 0.1, "far": 500.0, "current": true,
        "projection": "orthogonal", "size": 3.0
    }))
    .unwrap();
    assert!(cam_ponte.active);
    assert_eq!(cam_ponte.projection, "orthogonal");
    assert_eq!(cam_ponte.size, 3.0);
    let cam_default: CameraDef = serde_json::from_value(json!({"fov": 60.0})).unwrap();
    assert_eq!(cam_default.projection, "perspective");
    assert_eq!(cam_default.size, 1.0);
    let luz_ponte: LightDef =
        serde_json::from_value(json!({"spot_angle": 25.0, "shadow_enabled": true})).unwrap();
    assert_eq!(luz_ponte.angle, 25.0);
    assert!(luz_ponte.shadow_enabled);
    assert_eq!(LightDef::default().angle, 45.0);

    let invalida = json!({
        "format": "anima.cena", "version": 1, "nodes": [{
            "id": "n0", "kind": "camera",
            "camera": {"fov": 60.0, "near": 0.1, "far": 100.0, "projection": "olho"}
        }]
    });
    assert!(Cena::from_json(&invalida.to_string()).is_err());
}

#[test]
fn cena_minima_da_ponte_sem_tscn_carrega_e_valida_no_motor() {
    let texto = include_str!("../../godot/tests/fixtures/sem_cena/expected_main.tcena");
    let cena = Cena::from_json(texto).expect("cena mínima gerada pela ponte");
    cena.validate().unwrap();
    assert_eq!(cena.format, "anima.cena");
    assert_eq!(cena.version, 2);
    assert_eq!(cena.nodes.len(), 1);
    let raiz = &cena.nodes[0];
    assert_eq!(raiz.id, "n0");
    assert_eq!(raiz.name, "Main");
    assert_eq!(raiz.kind, NodeKind::Node3d);
    assert!(raiz.parent.is_none());
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("main.tcena");
    cena.save(&path).unwrap();
    assert_eq!(Cena::load(&path).unwrap(), cena);
}

#[test]
fn formas_de_colisao_extras_aproximam_na_fisica() {
    let mut cena = Cena::new("formas");
    let formas = [
        (
            "box",
            CollisionDef {
                shape: CollisionShape::Box,
                size: Some([2.0, 4.0, 6.0]),
                ..CollisionDef::default()
            },
        ),
        (
            "sphere",
            CollisionDef {
                shape: CollisionShape::Sphere,
                radius: Some(0.75),
                ..CollisionDef::default()
            },
        ),
        (
            "capsule",
            CollisionDef {
                shape: CollisionShape::Capsule,
                radius: Some(0.4),
                height: Some(1.6),
                ..CollisionDef::default()
            },
        ),
        (
            "cylinder",
            CollisionDef {
                shape: CollisionShape::Cylinder,
                radius: Some(0.3),
                height: Some(2.4),
                ..CollisionDef::default()
            },
        ),
        (
            "world_boundary",
            CollisionDef {
                shape: CollisionShape::WorldBoundary,
                ..CollisionDef::default()
            },
        ),
        (
            "convex_polygon",
            CollisionDef {
                shape: CollisionShape::ConvexPolygon,
                ..CollisionDef::default()
            },
        ),
        (
            "concave_polygon",
            CollisionDef {
                shape: CollisionShape::ConcavePolygon,
                ..CollisionDef::default()
            },
        ),
        (
            "unknown",
            CollisionDef {
                shape: CollisionShape::Unknown,
                ..CollisionDef::default()
            },
        ),
    ];
    for (i, (nome, col)) in formas.iter().enumerate() {
        let mut no = Node::new(format!("n{i}"), *nome, NodeKind::StaticBody);
        no.collision = Some(col.clone());
        cena.nodes.push(no);
    }
    cena.validate().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let mundo = World::from_project_and_scene(Project::new("formas"), cena, tmp.path()).unwrap();
    assert_eq!(mundo.static_colliders.len(), 8);
    let shape_de = |nome: &str| {
        mundo
            .static_colliders
            .iter()
            .find(|c| mundo.nodes[c.node].node.name == nome)
            .unwrap()
            .shape
    };
    assert_eq!(
        shape_de("box"),
        Shape::Box {
            half: v3(1.0, 2.0, 3.0)
        }
    );
    assert_eq!(shape_de("sphere"), Shape::Sphere { radius: 0.75 });
    assert_eq!(
        shape_de("capsule"),
        Shape::Capsule {
            radius: 0.4,
            height: 1.6
        }
    );
    assert_eq!(
        shape_de("cylinder"),
        Shape::Capsule {
            radius: 0.3,
            height: 2.4
        }
    );
    assert_eq!(
        shape_de("world_boundary"),
        Shape::Box {
            half: v3(50.0, 0.05, 50.0)
        }
    );
    for nome in ["convex_polygon", "concave_polygon", "unknown"] {
        assert_eq!(
            shape_de(nome),
            Shape::Box {
                half: v3(0.5, 0.5, 0.5)
            }
        );
    }

    // Validação rejeita medidas inválidas também nas formas novas.
    let ruim = json!({
        "format": "anima.cena", "version": 1, "nodes": [{
            "id": "n0", "kind": "static_body",
            "collision": {"shape": "cylinder", "radius": 0.0, "height": 2.0}
        }]
    });
    assert!(Cena::from_json(&ruim.to_string()).is_err());
}

#[test]
fn trigger_em_corpos_nao_e_solido_e_dispara_eventos() {
    let mut cena = Cena::new("gatilhos");
    let mut chao = Node::new("chao", "Chao", NodeKind::StaticBody).at(0.0, -0.25, 0.0);
    chao.collision = Some(collision_box([20.0, 0.5, 20.0], false));
    let mut heroi = Node::new("heroi", "Heroi", NodeKind::CharacterBody).at(0.0, 2.0, 0.0);
    heroi.collision = Some(collision_capsule(0.35, 1.8));
    heroi.body = Some(BodyDef::default());
    let mut gatilho = Node::new("gatilho", "Gatilho", NodeKind::StaticBody).at(0.0, 1.0, 1.2);
    gatilho.collision = Some(collision_box([1.5, 2.0, 1.5], true));
    let mut orbe = Node::new("orbe", "Orbe", NodeKind::RigidBody).at(3.0, 5.0, 0.0);
    orbe.collision = Some(collision_sphere(0.5, true));
    orbe.body = Some(BodyDef::default());
    cena.nodes = vec![chao, heroi, gatilho, orbe];

    let tmp = tempfile::tempdir().unwrap();
    let mut w = World::from_project_and_scene(Project::new("gatilhos"), cena, tmp.path()).unwrap();
    assert_eq!(
        w.static_colliders.len(),
        1,
        "só o chão deve ser sólido; gatilho não colide"
    );
    assert!(
        w.rigid_bodies.is_empty(),
        "RigidBody gatilho não deve cair/ser sólido"
    );
    assert_eq!(
        w.areas.len(),
        2,
        "StaticBody e RigidBody gatilho viram áreas"
    );
    assert!(w.areas.iter().any(|a| w.nodes[a.node].node.id == "gatilho"));
    assert!(w.areas.iter().any(|a| w.nodes[a.node].node.id == "orbe"));

    let neutral = PlayerInput::default();
    for _ in 0..150 {
        w.step_fixed(FIXED_DT, &neutral);
    }
    w.take_events();
    let forward = PlayerInput {
        frente: 1.0,
        ..PlayerInput::default()
    };
    for _ in 0..15 {
        w.step_fixed(FIXED_DT, &forward);
    }
    let evs = w.take_events();
    assert!(
        evs.iter()
            .any(|e| e.area == "gatilho" && e.node == "heroi" && e.entered),
        "entrada no gatilho ausente: {evs:?}"
    );
    for _ in 0..90 {
        w.step_fixed(FIXED_DT, &forward);
    }
    let z = w.character_pos().unwrap().z;
    assert!(z > 2.5, "gatilho não deveria bloquear o personagem: z={z}");
    let evs = w.take_events();
    assert!(
        evs.iter().any(|e| e.area == "gatilho" && !e.entered),
        "saída do gatilho ausente: {evs:?}"
    );

    // Forma filha de um corpo com trigger=true também é gatilho, não sólido.
    let mut cena_filha = Cena::new("gatilho-filho");
    let mut corpo = Node::new("corpo", "Corpo", NodeKind::StaticBody).at(0.0, 1.0, 0.0);
    corpo.collision = None;
    let mut filha = Node::new("forma", "Forma", NodeKind::CollisionShape).with_parent("corpo");
    filha.collision = Some(collision_box([1.0, 1.0, 1.0], true));
    cena_filha.nodes = vec![corpo, filha];
    let w2 = World::from_project_and_scene(Project::new("filho"), cena_filha, tmp.path()).unwrap();
    assert!(w2.static_colliders.is_empty());
    assert_eq!(w2.areas.len(), 1);
    assert_eq!(w2.nodes[w2.areas[0].node].node.id, "corpo");
}

#[test]
fn export_game_recusa_destino_existente_nao_vazio_e_aceita_novo_ou_vazio() {
    let src = tempfile::tempdir().unwrap();
    let root = src.path();
    fs::create_dir_all(root.join("cenas")).unwrap();
    Cena::new("main")
        .save(&root.join("cenas/main.tcena"))
        .unwrap();
    let project_path = root.join("jogo.tanima");
    Project::new("Destino").save(&project_path).unwrap();

    // Pasta existente não vazia: erro claro, nada é sobrescrito.
    let ocupado = tempfile::tempdir().unwrap();
    let sentinela = ocupado.path().join("keep.txt");
    fs::write(&sentinela, b"nao toque").unwrap();
    let err = export_game(&project_path, ocupado.path()).unwrap_err();
    assert!(err.contains("não está vazio"), "{err}");
    assert_eq!(fs::read(&sentinela).unwrap(), b"nao toque");
    assert!(!ocupado.path().join("manifest.json").exists());

    // Arquivo existente no lugar da pasta.
    let outra = tempfile::tempdir().unwrap();
    let arquivo = outra.path().join("arquivo.txt");
    fs::write(&arquivo, b"conteudo").unwrap();
    let err = export_game(&project_path, &arquivo).unwrap_err();
    assert!(err.contains("não é um diretório"), "{err}");
    assert_eq!(fs::read(&arquivo).unwrap(), b"conteudo");

    // Pasta existente vazia é permitida.
    let vazio = tempfile::tempdir().unwrap();
    let manifest = export_game(&project_path, vazio.path()).unwrap();
    assert_eq!(manifest.format, "anima.game");
    assert!(vazio.path().join("manifest.json").is_file());

    // Pasta inexistente é criada e recebe o bundle.
    let pai = tempfile::tempdir().unwrap();
    let novo = pai.path().join("bundle_novo");
    assert!(!novo.exists());
    let manifest = export_game(&project_path, &novo).unwrap();
    assert_eq!(manifest.name, "Destino");
    assert!(novo.join("manifest.json").is_file());
    assert!(novo.join("jogo.tanima").is_file());
}

#[test]
fn material_com_mapas_de_relevo_valida_e_faz_roundtrip() {
    let minimo = r#"{"format":"anima.material","version":1,"name":"m"}"#;
    let m = Material::from_json(minimo).unwrap();
    assert!(m.normal_texture.is_none());
    assert!(m.roughness_texture.is_none());
    assert!(m.ao_texture.is_none());
    assert!(m.height_texture.is_none());

    let mut mat = Material::new("pedra", [1.0, 1.0, 1.0, 1.0]);
    mat.albedo_texture = Some("texturas/pedra.png".into());
    mat.normal_texture = Some("texturas/pedra_normal.png".into());
    mat.roughness_texture = Some("texturas/pedra_roughness.png".into());
    mat.ao_texture = Some("texturas/pedra_ao.png".into());
    mat.height_texture = Some("texturas/pedra_height.png".into());
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("pedra.tmat");
    mat.save(&path).unwrap();
    assert_eq!(Material::load(&path).unwrap(), mat);
    assert_eq!(mat.texture_paths().len(), 5);

    let mut inseguro = mat.clone();
    inseguro.normal_texture = Some("../fora.png".into());
    let err = inseguro.validate().unwrap_err();
    assert!(err.contains("normal_texture"), "{err}");
}

#[test]
fn preview_mostra_a_textura_do_material_no_modelo() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir_all(root.join("assets/materiais")).unwrap();
    fs::create_dir_all(root.join("assets/texturas")).unwrap();
    let img = image::RgbaImage::from_pixel(8, 8, image::Rgba([10, 220, 30, 255]));
    img.save(root.join("assets/texturas/grama.png")).unwrap();

    let mut mat = Material::new("grama", [1.0, 1.0, 1.0, 1.0]);
    mat.albedo_texture = Some("assets/texturas/grama.png".into());
    mat.save(&root.join("assets/materiais/grama.tmat")).unwrap();

    let mut cena = Cena::new("textura");
    let mut cam = Node::new("cam", "Cam", NodeKind::Camera).at(0.0, 0.5, 4.0);
    cam.camera = Some(CameraDef::default());
    let mut caixa = Node::new("caixa", "Caixa", NodeKind::MeshInstance).at(0.0, 0.5, 0.0);
    caixa.primitive = Some(PrimitiveDef::Box {
        size: [2.0, 1.0, 0.2],
    });
    caixa.material = Some("assets/materiais/grama.tmat".into());
    cena.nodes.push(cam);
    cena.nodes.push(caixa);
    let world = World::from_project_and_scene(Project::new("tex"), cena, root).unwrap();
    let f = render_preview(&world, 100, 80);
    let p = ((40 * 100) + 50) * 4;
    let px = &f.rgba[p..p + 4];
    assert!(
        px[1] > 90 && px[1] > px[0] + 50 && px[1] > px[2] + 50,
        "centro deveria ser verde da textura: {px:?}"
    );
}

// ── tipagem nativa: textos, settings, recursos, subcenas e bundle ────────

#[test]
fn project_settings_texto_e_uid_preservado_ao_renomear() {
    let d = tempfile::tempdir().unwrap();
    let mut p = Project::new("Config");
    p.set_setting(
        "application/config/features",
        motor::Variant::PackedStringArray(vec!["4.3".into()]),
    )
    .unwrap();
    p.set_setting(
        "autoload/Player",
        motor::Variant::String("*res://scripts/player.tscript".into()),
    )
    .unwrap();
    p.set_setting("input/pular", motor::Variant::Int(1))
        .unwrap();
    p.set_setting(
        "layer_names/3d_physics/layer_1",
        motor::Variant::String("mundo".into()),
    )
    .unwrap();
    p.set_setting(
        "rendering/renderer/rendering_method",
        motor::Variant::String("mobile".into()),
    )
    .unwrap();
    p.set_setting("custom/chave", motor::Variant::Int(7))
        .unwrap();
    let before = p.clone();
    assert!(p
        .set_setting(
            "physics/3d/default_gravity",
            motor::Variant::String("x".into())
        )
        .is_err());
    assert_eq!(p, before);
    p.save(&d.path().join("jogo.tanima")).unwrap();
    let loaded = Project::load(&d.path().join("jogo.tanima")).unwrap();
    assert_eq!(loaded, p);
    assert_eq!(
        loaded.get_setting("custom/chave"),
        Some(motor::Variant::Int(7))
    );
    assert_eq!(
        loaded.autoloads.get("Player").map(String::as_str),
        Some("*res://scripts/player.tscript")
    );
    assert_eq!(loaded.input_map.len(), 1);
    assert_eq!(loaded.layer_names.len(), 1);
    assert_eq!(loaded.rendering.len(), 1);

    // JSON legado sem uid: deriva do caminho, salva em texto e mantém o uid ao renomear
    let legado_path = d.path().join("legado.tanima");
    fs::write(
        &legado_path,
        r#"{"format":"anima.projeto","version":1,"name":"Legado","main_scene":"cenas/main.tcena","meta":{"origem":"godot"}}"#,
    )
    .unwrap();
    let legado = Project::load(&legado_path).unwrap();
    assert_eq!(legado.version, 2);
    assert_eq!(legado.meta, json!({"origem": "godot"}));
    assert!(Uid::is_valid(legado.uid.as_str()));
    legado.save(&legado_path).unwrap();
    let movido = d.path().join("movido.tanima");
    fs::rename(&legado_path, &movido).unwrap();
    let relido = Project::load(&movido).unwrap();
    assert_eq!(relido.uid, legado.uid);
    let txt = fs::read_to_string(&movido).unwrap();
    assert!(txt.starts_with("[tanima format=2 uid=\"uid://"), "{txt}");
}

#[test]
fn cena_texto_com_ext_sub_e_instance_monta_no_world() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    fs::create_dir_all(root.join("assets/materiais")).unwrap();
    let mat = Material::new("parede", [0.2, 0.3, 0.8, 1.0]);
    mat.save(&root.join("assets/materiais/parede.tmat"))
        .unwrap();

    let mut sub = Cena::new("sub");
    let mut marca = Node::new("marca", "Marca", NodeKind::Marker);
    marca.primitive = Some(PrimitiveDef::Sphere { radius: 0.25 });
    sub.nodes.push(marca);
    sub.save(&root.join("sub.tcena")).unwrap();

    let uid = Uid::from_seed("cena", "mundo-ext-sub");
    let texto = format!(
        r#"[tcena format=2 uid="{uid}" name="mundo" root="mundo"]
[ext_resource type="Material" path="res://assets/materiais/parede.tmat" id="mat_1"]
[sub_resource type="BoxMesh" id="Box_1"]
size = Vector3(1, 2, 1)
[node name="Mundo" type="Node3D" id="mundo"]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0)
visible = true
[node name="Caixa" type="MeshInstance3D" id="caixa" parent="mundo"]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 0)
visible = true
material = ExtResource("mat_1")
mesh = SubResource("Box_1")
[node name="Sub" type="Node3D" id="sub_inst" parent="mundo" instance="sub.tcena"]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 3, 0, 0)
visible = true
"#
    );
    let cena = Cena::from_text(&texto).unwrap();
    assert_eq!(cena.ext_resources.len(), 1);
    assert_eq!(cena.sub_resources.len(), 1);
    assert_eq!(
        cena.node("caixa").unwrap().material.as_deref(),
        Some("assets/materiais/parede.tmat")
    );
    assert_eq!(
        cena.node("caixa").unwrap().mesh.as_deref(),
        Some("sub://Box_1")
    );
    assert_eq!(
        cena.node("sub_inst").unwrap().instance.as_deref(),
        Some("sub.tcena")
    );
    let packed = cena.pack().unwrap();
    assert_eq!(packed, cena.to_text().unwrap());

    let world = World::from_project_and_scene(Project::new("cena texto"), cena, root).unwrap();
    assert_eq!(world.nodes.len(), 4, "instância expandida no mundo");
    let caixa = world.node_state("caixa").unwrap();
    assert!(caixa.mesh.is_some(), "SubResource BoxMesh virou malha");
    assert!(caixa.material.is_some(), "ExtResource Material carregou");
    assert_eq!(caixa.material.as_ref().unwrap().name, "parede");
    assert!(world.node_state("sub_inst_marca").is_some());
    let frame = render_preview(&world, 96, 64);
    assert_eq!(frame.rgba.len(), 96 * 64 * 4);
}

#[test]
fn bundle_novo_grava_texto_e_importa_bundle_legado() {
    let src = tempfile::tempdir().unwrap();
    let root = src.path();
    fs::create_dir_all(root.join("cenas")).unwrap();
    fs::create_dir_all(root.join("assets/scripts")).unwrap();
    fs::create_dir_all(root.join("assets/texturas")).unwrap();
    fs::create_dir_all(root.join("recursos")).unwrap();

    let mut project = Project::new("Bundle Novo");
    project.scenes = vec!["cenas/main.tcena".into()];
    project.save(&root.join("jogo.tanima")).unwrap();

    let script = ScriptDoc::parse_source(
        "extends Node3D\nclass_name Player\n@export var vida: int = 10\nfunc _ready():\n\tprint(\"oi\")\n",
    )
    .unwrap();
    script
        .save(&root.join("assets/scripts/player.tscript"))
        .unwrap();
    fs::write(root.join("assets/texturas/grama.png"), b"png").unwrap();
    let mut opts = std::collections::BTreeMap::new();
    opts.insert("compress".into(), motor::Variant::Bool(true));
    let side = ImportSidecar::for_source_at(
        root,
        "assets/texturas/grama.png",
        "Texture",
        "assets/texturas/grama.tres",
        opts,
    );
    side.save(&root.join("assets/texturas/grama.png.timport"))
        .unwrap();
    let mut env = ResourceDoc::new("Environment");
    env.set("name", motor::Variant::String("ceu".into()));
    env.save(&root.join("recursos/ambiente.trec")).unwrap();

    let mut cena = Cena::new("main");
    cena.ext_resources.push(motor::resource::ExtResource::new(
        "env_1",
        "Environment",
        Some("recursos/ambiente.trec".into()),
        Some(env.uid.clone()),
    ));
    let mut logica = Node::new("logica", "Logica", NodeKind::Script);
    logica.script = Some("scripts/player.tscript".into());
    cena.nodes.push(logica);
    cena.save(&root.join("cenas/main.tcena")).unwrap();

    let bundle = tempfile::tempdir().unwrap();
    let manifest = export_game(&root.join("jogo.tanima"), bundle.path()).unwrap();
    assert_eq!(
        manifest.scripts,
        vec!["assets/scripts/player.tscript".to_string()]
    );
    assert_eq!(
        manifest.resources,
        vec!["recursos/ambiente.trec".to_string()]
    );
    assert_eq!(
        manifest.imports,
        vec!["assets/texturas/grama.png.timport".to_string()]
    );
    for rel in [
        "jogo.tanima",
        "cenas/main.tcena",
        "assets/scripts/player.tscript",
        "assets/texturas/grama.png.timport",
        "recursos/ambiente.trec",
    ] {
        let p = bundle.path().join(rel);
        assert!(p.is_file(), "faltou {rel}");
        let txt = fs::read_to_string(&p).unwrap();
        assert!(
            txt.starts_with('['),
            "{rel} deveria estar em texto tipado, veio: {txt}"
        );
    }
    assert!(fs::read_to_string(bundle.path().join("jogo.tanima"))
        .unwrap()
        .starts_with("[tanima "));
    assert!(fs::read_to_string(bundle.path().join("cenas/main.tcena"))
        .unwrap()
        .starts_with("[tcena "));
    assert!(
        fs::read_to_string(bundle.path().join("assets/scripts/player.tscript"))
            .unwrap()
            .starts_with("[tscript ")
    );
    assert!(
        fs::read_to_string(bundle.path().join("recursos/ambiente.trec"))
            .unwrap()
            .starts_with("[trec ")
    );

    let imported = import_game(bundle.path()).unwrap();
    assert_eq!(imported.project, project);
    assert_eq!(imported.manifest, manifest);
    assert_eq!(imported.world.cena.nodes.len(), 1);
    assert_eq!(
        motor::game::load_bundle_project(bundle.path()).unwrap(),
        project
    );
    assert_eq!(import_project(bundle.path()).unwrap(), project);

    // Bundle antigo (manifest + projeto/cena em JSON legado) continua importando
    let legado = tempfile::tempdir().unwrap();
    let manifest = GameManifest {
        name: "Legado".into(),
        main_scene: "cenas/main.tcena".into(),
        project: "jogo.tanima".into(),
        nodes: 1,
        ..GameManifest::default()
    };
    manifest.save(legado.path()).unwrap();
    fs::write(
        legado.path().join("jogo.tanima"),
        r#"{"format":"anima.projeto","version":1,"name":"Legado","main_scene":"cenas/main.tcena"}"#,
    )
    .unwrap();
    fs::create_dir_all(legado.path().join("cenas")).unwrap();
    fs::write(
        legado.path().join("cenas/main.tcena"),
        r#"{"format":"anima.cena","version":1,"name":"main","nodes":[{"id":"n0","name":"Main","kind":"node3d"}]}"#,
    )
    .unwrap();
    let p = import_project(legado.path()).unwrap();
    assert_eq!(p.name, "Legado");
    assert_eq!(p.version, 2);
    let g = import_game(legado.path()).unwrap();
    assert_eq!(g.world.cena.nodes.len(), 1);
}
