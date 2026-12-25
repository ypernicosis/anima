//! Piloto real Lady of Steel <-> Anima (engine 3D `motor` + ponte `godot_ponte`).
//!
//! Uso:
//! `cargo run -p motor --example piloto_lady -- <pasta_projeto_anima> <preview.png>`
//!
//! O projeto Anima deve ter sido gerado por `godot_ponte::importar_godot` a
//! partir de uma cópia temporária do projeto Godot. Este exemplo:
//! 1. relê `.tanima` e todas as `.tcena` importadas;
//! 2. edita o nó raiz de `cenas/main.tcena` (nome + transform), salva e relê;
//! 3. cria material `.tmat` próprio (com textura real importada) e a cena de
//!    bolso estática (`cenas/piloto_bolso.tcena`) com piso primitivo, dois
//!    GLBs reais, câmera e luz direcional;
//! 4. aplica edições de transform/câmera/luz/material, salva e relê conferindo
//!    tolerâncias (≤ 1e-4 para escalares/vetores; ≤ 1e-3 rad para quatérnio);
//! 5. roda `World` + `render_preview` e grava o PNG do quadro.

use motor::cena::{self, CameraDef, Cena, LightDef, Node, NodeKind, PrimitiveDef, Transform};
use motor::material::Material;
use motor::preview3d::render_preview;
use motor::project::{resolve_existing, Project};
use motor::world::World;
use serde_json::json;
use std::collections::HashSet;
use std::f32::consts::PI;
use std::fs;
use std::path::PathBuf;

const TOL: f32 = 1e-4;
const TOL_ANG: f32 = 1e-3;
const CENA_BOLSO: &str = "cenas/piloto_bolso.tcena";
const MAT_BOLSO: &str = "materiais/piloto_chao.tmat";
const TEX_BOLSO: &str = "assets/cidades-gregas/texturas/terra_alb.jpg";
const GLB_CASA: &str = "assets/themyscira_ferradura/casas/casa_comum.glb";
const GLB_PORTAL: &str = "assets/themyscira_ferradura/estacoes/portal_pilar.glb";
const PREVIEW_W: usize = 960;
const PREVIEW_H: usize = 540;

fn main() {
    if let Err(e) = executar() {
        eprintln!("PILOTO_FALHOU: {e}");
        std::process::exit(1);
    }
}

fn executar() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        return Err(
            "uso: cargo run -p motor --example piloto_lady -- <pasta_projeto_anima> <preview.png>"
                .into(),
        );
    }
    let anima_dir = PathBuf::from(&args[1]);
    let preview_path = PathBuf::from(&args[2]);
    let project_path = anima_dir.join("projeto.tanima");

    // ── 1. projeto e cenas importadas ────────────────────────────────────
    let mut project = Project::load(&project_path)?;
    let meta_godot = &project.meta["godot"];
    let assets_manifesto = meta_godot["assets"].as_array().map_or(0, Vec::len);
    let opacos_manifesto = meta_godot["recursos_opacos"].as_array().map_or(0, Vec::len);
    println!(
        "projeto: nome={:?} format={} version={} main_scene={} cenas={} assets_dir={} gravidade={}",
        project.name,
        project.format,
        project.version,
        project.main_scene,
        project.scenes.len(),
        project.assets_dir,
        project.physics.gravity
    );
    println!("manifesto: assets={assets_manifesto} recursos_opacos={opacos_manifesto}");

    let mut total_nos = 0usize;
    for rel in &project.scenes {
        let path = resolve_existing(&anima_dir, &project.assets_dir, rel)
            .ok_or_else(|| format!("cena listada não encontrada: {rel}"))?;
        let cena = Cena::load(&path)?;
        total_nos += cena.nodes.len();
        println!(
            "cena_importada: {rel} nome={:?} nos={}",
            cena.name,
            cena.nodes.len()
        );
    }
    println!(
        "cenas_importadas_ok: {} cenas, {} nós",
        project.scenes.len(),
        total_nos
    );

    let world_main = World::from_project(&project_path)?;
    println!(
        "world_principal: nos={} malhas={} missing_assets={}",
        world_main.nodes.len(),
        world_main.meshes.len(),
        world_main.missing_assets.len()
    );
    if !world_main.missing_assets.is_empty() {
        return Err(format!(
            "assets ausentes no projeto importado: {:?}",
            world_main.missing_assets
        ));
    }

    // ── 2. editar a cena main importada via APIs do motor ───────────────
    let main_rel = project.main_scene.clone();
    let main_path = resolve_existing(&anima_dir, &project.assets_dir, &main_rel)
        .ok_or_else(|| format!("main_scene não encontrada: {main_rel}"))?;
    let mut main_cena = Cena::load(&main_path)?;
    let root_idx = main_cena
        .nodes
        .iter()
        .position(|n| n.parent.is_none())
        .ok_or_else(|| "cena main sem nó raiz".to_string())?;
    let nome_antes = main_cena.nodes[root_idx].name.clone();
    let transform_antes = main_cena.nodes[root_idx].transform.clone();
    let transform_main = Transform {
        translation: [1.5, 0.25, -2.0],
        rotation: quat_y(20.0_f32.to_radians()),
        scale: [1.0, 1.0, 1.0],
    };
    main_cena.nodes[root_idx].name = "MainPiloto".into();
    main_cena.nodes[root_idx].transform = transform_main.clone();
    cena::save(&main_cena, &main_path)?;
    let main_relido = Cena::load(&main_path)?;
    let raiz = &main_relido.nodes[root_idx];
    if raiz.name != "MainPiloto" {
        return Err(format!(
            "nome da raiz de main não persistiu: {:?}",
            raiz.name
        ));
    }
    conferir_transform(&raiz.transform, &transform_main, "raiz de main")?;
    println!(
        "main_editada: nome {:?} -> {:?}; translacao {:?} -> {:?}; rotacao_y=20°; escala={:?}",
        nome_antes,
        raiz.name,
        transform_antes.translation,
        raiz.transform.translation,
        raiz.transform.scale
    );

    // ── 3. material próprio + cena de bolso estática ─────────────────────
    let tex_path = resolve_existing(&anima_dir, &project.assets_dir, TEX_BOLSO)
        .ok_or_else(|| format!("textura real ausente no projeto importado: {TEX_BOLSO}"))?;
    let casa_path = resolve_existing(&anima_dir, &project.assets_dir, GLB_CASA)
        .ok_or_else(|| format!("GLB real ausente no projeto importado: {GLB_CASA}"))?;
    let portal_path = resolve_existing(&anima_dir, &project.assets_dir, GLB_PORTAL)
        .ok_or_else(|| format!("GLB real ausente no projeto importado: {GLB_PORTAL}"))?;
    println!(
        "assets_reais: textura={} ({} bytes) casa={} ({} bytes) portal={} ({} bytes)",
        tex_path.display(),
        fs::metadata(&tex_path).map_err(|e| e.to_string())?.len(),
        casa_path.display(),
        fs::metadata(&casa_path).map_err(|e| e.to_string())?.len(),
        portal_path.display(),
        fs::metadata(&portal_path).map_err(|e| e.to_string())?.len()
    );

    let mat_path = anima_dir.join(MAT_BOLSO);
    let mut mat = Material::new("piloto_chao", [0.55, 0.62, 0.45, 1.0]);
    mat.albedo_texture = Some(TEX_BOLSO.into());
    mat.metallic = 0.05;
    mat.roughness = 0.85;
    mat.emission = [0.0, 0.0, 0.0];
    mat.save(&mat_path)?;
    let mat_salvo = Material::load(&mat_path)?;
    println!(
        "material_criado: {} albedo={:?} textura={:?} metallic={} roughness={} emission={:?}",
        MAT_BOLSO,
        mat_salvo.albedo,
        mat_salvo.albedo_texture,
        mat_salvo.metallic,
        mat_salvo.roughness,
        mat_salvo.emission
    );

    let bolso_path = anima_dir.join(CENA_BOLSO);
    if project.scenes.iter().any(|s| s == CENA_BOLSO) {
        return Err(format!(
            "cena de bolso já está na lista de cenas: {CENA_BOLSO}"
        ));
    }

    let camera_inicial = CameraDef {
        fov: 65.0,
        near: 0.1,
        far: 1000.0,
        active: true,
        ..CameraDef::default()
    };
    let luz_inicial = LightDef {
        color: [1.0, 0.95, 0.85],
        energy: 1.4,
        range: 10.0,
        angle: 45.0,
        ..LightDef::default()
    };

    let mut cena = Cena::new("piloto_bolso");
    cena.meta = json!({ "godot": { "path": "res://piloto_bolso.tscn" } });

    let raiz = Node::new("n0", "PilotoFerradura", NodeKind::Node3d);

    let mut chao = Node::new("n1", "Chao", NodeKind::MeshInstance).with_parent("n0");
    chao.primitive = Some(PrimitiveDef::Plane { size: [40.0, 40.0] });
    chao.material = Some(MAT_BOLSO.into());

    let mut casa = Node::new("n2", "Casa", NodeKind::MeshInstance)
        .with_parent("n0")
        .at(-9.0, 0.0, -4.0);
    casa.mesh = Some(GLB_CASA.into());

    let mut portal = Node::new("n3", "Portal", NodeKind::MeshInstance)
        .with_parent("n0")
        .at(0.0, 0.0, -1.0);
    portal.mesh = Some(GLB_PORTAL.into());
    portal.transform.scale = [1.5, 1.5, 1.5];

    let mut camera = Node::new("n4", "Camera", NodeKind::Camera)
        .with_parent("n0")
        .at(0.0, 4.0, 15.0);
    camera.transform.rotation = quat_x(-0.20);
    camera.camera = Some(camera_inicial.clone());

    let mut sol = Node::new("n5", "Sol", NodeKind::DirectionalLight)
        .with_parent("n0")
        .at(0.0, 8.0, 0.0);
    sol.transform.rotation = quat_x(-50.0_f32.to_radians());
    sol.light = Some(luz_inicial.clone());

    cena.nodes = vec![raiz, chao, casa, portal, camera, sol];
    cena::save(&cena, &bolso_path)?;

    project.scenes.push(CENA_BOLSO.into());
    project.save(&project_path)?;
    let project_relido = Project::load(&project_path)?;
    if !project_relido.scenes.iter().any(|s| s == CENA_BOLSO) {
        return Err("cena de bolso não persistiu em scenes".into());
    }
    println!(
        "cena_bolso_criada: {CENA_BOLSO} nos={} main_scene={} (original preservada) cenas_totais={}",
        cena.nodes.len(),
        project_relido.main_scene,
        project_relido.scenes.len()
    );

    // ── 4. edições no piloto: nó, câmera, luz e material ────────────────
    let portal_esperado = Transform {
        translation: [2.5, 0.0, -3.0],
        rotation: quat_y(30.0_f32.to_radians()),
        scale: [1.8, 1.2, 1.8],
    };
    let camera_esperada = CameraDef {
        fov: 60.0,
        near: 0.2,
        far: 800.0,
        active: true,
        ..CameraDef::default()
    };
    let luz_esperada = LightDef {
        color: [0.80, 0.90, 1.0],
        energy: 2.2,
        range: 10.0,
        angle: 45.0,
        ..LightDef::default()
    };

    let mut cena_edit = Cena::load(&bolso_path)?;
    {
        let p = no_mut(&mut cena_edit, "n3")?;
        p.transform = portal_esperado.clone();

        let cam = no_mut(&mut cena_edit, "n4")?;
        cam.camera = Some(camera_esperada.clone());

        let l = no_mut(&mut cena_edit, "n5")?;
        l.light = Some(luz_esperada.clone());
    }
    cena::save(&cena_edit, &bolso_path)?;

    let mut mat_edit = Material::load(&mat_path)?;
    let albedo_esperado = [0.42, 0.56, 0.30, 1.0];
    let emission_esperado = [0.06, 0.04, 0.02];
    mat_edit.albedo = albedo_esperado;
    mat_edit.roughness = 0.38;
    mat_edit.metallic = 0.30;
    mat_edit.emission = emission_esperado;
    mat_edit.save(&mat_path)?;

    // Relê tudo do disco e confere com tolerância.
    let cena_relida = Cena::load(&bolso_path)?;
    let mat_relido = Material::load(&mat_path)?;
    let p = no(&cena_relida, "n3")?;
    conferir_transform(&p.transform, &portal_esperado, "Portal")?;
    let cam = no(&cena_relida, "n4")?
        .camera
        .as_ref()
        .ok_or_else(|| "câmera ausente após releitura".to_string())?;
    if (cam.fov - camera_esperada.fov).abs() > TOL
        || (cam.near - camera_esperada.near).abs() > TOL
        || (cam.far - camera_esperada.far).abs() > TOL
        || cam.active != camera_esperada.active
    {
        return Err(format!(
            "câmera não persistiu: {cam:?} (esperado {camera_esperada:?})"
        ));
    }
    let luz = no(&cena_relida, "n5")?
        .light
        .as_ref()
        .ok_or_else(|| "luz ausente após releitura".to_string())?;
    for i in 0..3 {
        if (luz.color[i] - luz_esperada.color[i]).abs() > TOL {
            return Err(format!("cor da luz não persistiu: {luz:?}"));
        }
    }
    if (luz.energy - luz_esperada.energy).abs() > TOL {
        return Err(format!("energia da luz não persistiu: {luz:?}"));
    }
    if (mat_relido.metallic - 0.30).abs() > TOL
        || (mat_relido.roughness - 0.38).abs() > TOL
        || mat_relido
            .albedo
            .iter()
            .zip(albedo_esperado.iter())
            .any(|(a, b)| (a - b).abs() > TOL)
        || mat_relido
            .emission
            .iter()
            .zip(emission_esperado.iter())
            .any(|(a, b)| (a - b).abs() > TOL)
        || mat_relido.albedo_texture.as_deref() != Some(TEX_BOLSO)
    {
        return Err(format!(
            "material não persistiu como esperado: {mat_relido:?}"
        ));
    }
    println!(
        "edicoes_ok: portal translacao={:?} rotacao(quat)={:?} escala={:?}; camera fov={} near={} far={} active={}; luz cor={:?} energia={}; material albedo={:?} roughness={} metallic={} emission={:?} textura={:?}",
        p.transform.translation,
        p.transform.rotation,
        p.transform.scale,
        cam.fov,
        cam.near,
        cam.far,
        cam.active,
        luz.color,
        luz.energy,
        mat_relido.albedo,
        mat_relido.roughness,
        mat_relido.metallic,
        mat_relido.emission,
        mat_relido.albedo_texture
    );

    // ── 5. World + render_preview do piloto ──────────────────────────────
    let project_final = Project::load(&project_path)?;
    let cena_final = Cena::load(&bolso_path)?;
    let world = World::from_project_and_scene(project_final, cena_final, &anima_dir)?;
    if !world.missing_assets.is_empty() {
        return Err(format!(
            "World do piloto com assets ausentes: {:?}",
            world.missing_assets
        ));
    }
    let cam_mundo = world.camera();
    if world.meshes.len() != 2 {
        return Err(format!(
            "World do piloto esperava 2 malhas GLB, achou {}",
            world.meshes.len()
        ));
    }
    if (cam_mundo.fovy - camera_esperada.fov).abs() > TOL
        || (cam_mundo.near - camera_esperada.near).abs() > TOL
        || (cam_mundo.far - camera_esperada.far).abs() > TOL
    {
        return Err(format!("câmera do World divergente: {cam_mundo:?}"));
    }
    println!(
        "world_bolso: nos={} malhas={} missing_assets={} camera_eye=({:.3},{:.3},{:.3}) fovy={}",
        world.nodes.len(),
        world.meshes.len(),
        world.missing_assets.len(),
        cam_mundo.eye.x,
        cam_mundo.eye.y,
        cam_mundo.eye.z,
        cam_mundo.fovy
    );

    let frame = render_preview(&world, PREVIEW_W, PREVIEW_H);
    if frame.w != PREVIEW_W || frame.h != PREVIEW_H || frame.rgba.len() != PREVIEW_W * PREVIEW_H * 4
    {
        return Err("quadro do preview com dimensões erradas".into());
    }
    if let Some(dir) = preview_path.parent().filter(|d| !d.as_os_str().is_empty()) {
        fs::create_dir_all(dir).map_err(|e| format!("criar pasta do preview: {e}"))?;
    }
    frame
        .write_png(&preview_path)
        .map_err(|e| format!("gravar preview PNG: {e}"))?;

    let mut claros = 0usize;
    let mut verdes = 0usize;
    let mut soma = 0u64;
    let mut cores: HashSet<[u8; 3]> = HashSet::new();
    for px in frame.rgba.as_chunks::<4>().0 {
        let (r, g, b) = (px[0] as u64, px[1] as u64, px[2] as u64);
        soma += r + g + b;
        if r + g + b > 60 {
            claros += 1;
        }
        if g > r + 12 && g > b + 12 {
            verdes += 1;
        }
        cores.insert([px[0], px[1], px[2]]);
    }
    let total = PREVIEW_W * PREVIEW_H;
    let media = soma as f32 / (total as f32 * 3.0);
    let bytes = fs::metadata(&preview_path)
        .map_err(|e| e.to_string())?
        .len();
    let png = fs::read(&preview_path).map_err(|e| e.to_string())?;
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("arquivo gerado não tem assinatura PNG".into());
    }
    if bytes < 5_000 || claros < total / 2 || cores.len() < 100 {
        return Err(format!(
            "preview suspeito de vazio/preto: {} bytes, claros={claros}/{total}, cores={}, media={media:.1}",
            bytes,
            cores.len()
        ));
    }
    println!(
        "preview: {} {}x{} {} bytes claros={claros}/{total} verdes={verdes} cores={} media={media:.1}",
        preview_path.display(),
        frame.w,
        frame.h,
        bytes,
        cores.len()
    );
    println!("PILOTO_OK");
    Ok(())
}

fn quat_x(angle: f32) -> [f32; 4] {
    let h = angle * 0.5;
    [h.sin(), 0.0, 0.0, h.cos()]
}

fn quat_y(angle: f32) -> [f32; 4] {
    let h = angle * 0.5;
    [0.0, h.sin(), 0.0, h.cos()]
}

fn quat_angle(a: [f32; 4], b: [f32; 4]) -> f32 {
    let na = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2] + a[3] * a[3]).sqrt();
    let nb = (b[0] * b[0] + b[1] * b[1] + b[2] * b[2] + b[3] * b[3]).sqrt();
    if na < 1e-9 || nb < 1e-9 {
        return PI;
    }
    let dot = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]) / (na * nb);
    2.0 * dot.abs().min(1.0).acos()
}

fn conferir_transform(
    obtido: &Transform,
    esperado: &Transform,
    rotulo: &str,
) -> Result<(), String> {
    for i in 0..3 {
        if (obtido.translation[i] - esperado.translation[i]).abs() > TOL {
            return Err(format!(
                "{rotulo}: translação não persistiu ({:?} vs {:?})",
                obtido.translation, esperado.translation
            ));
        }
        if (obtido.scale[i] - esperado.scale[i]).abs() > TOL {
            return Err(format!(
                "{rotulo}: escala não persistiu ({:?} vs {:?})",
                obtido.scale, esperado.scale
            ));
        }
    }
    let ang = quat_angle(obtido.rotation, esperado.rotation);
    if ang > TOL_ANG {
        return Err(format!(
            "{rotulo}: quatérnio não persistiu (ângulo {ang:.6} rad > {TOL_ANG}; {:?} vs {:?})",
            obtido.rotation, esperado.rotation
        ));
    }
    Ok(())
}

fn no<'a>(cena: &'a Cena, id: &str) -> Result<&'a Node, String> {
    cena.node(id)
        .ok_or_else(|| format!("nó {id} ausente na cena {:?}", cena.name))
}

fn no_mut<'a>(cena: &'a mut Cena, id: &str) -> Result<&'a mut Node, String> {
    let idx = cena
        .index_of(id)
        .ok_or_else(|| format!("nó {id} ausente na cena {:?}", cena.name))?;
    Ok(&mut cena.nodes[idx])
}
