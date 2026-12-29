//! Leitura dos formatos nativos novos da engine (texto tipado) para a ponte.
//!
//! A tipagem nativa da engine (`motor`) grava `.tanima`, `.tcena` e `.tmat`
//! em texto (`[tanima format=2]`, `[tcena format=2]`, `[trec ...]`), aceitando
//! ainda o JSON legado na leitura. A ponte Godot é opcional e externa: aqui
//! ela continua trabalhando com os DTOs históricos (`ProjetoAnima`,
//! `CenaAnima`, `MaterialAnima`), mas lê primeiro o texto novo via `motor` e
//! converte para o DTO — sem que a engine ou o `motor` dependam da ponte.
//!
//! Arquivos JSON legados continuam sendo lidos pelo caminho antigo
//! (`serde_json`), preservando as mensagens de erro e o formato de saída da
//! ponte.

use crate::erro::{Erro, Resultado};
use crate::formato::{
    BodyAnima, CameraAnima, CenaAnima, CollisionAnima, LightAnima, MaterialAnima, NoAnima,
    PhysicsAnima, PrimitiveAnima, ProjetoAnima, TransformAnima, FORMATO_CENA, FORMATO_MATERIAL,
    FORMATO_PROJETO, VERSAO,
};
use crate::fs_util::{escrever_json, ler_texto};
use crate::variant::formatar_f32;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::Path;

/// Converte um `serde_json::Value` (meta do motor) no mapa de `meta` do DTO.
fn meta_map(valor: &Value) -> Map<String, Value> {
    valor.as_object().cloned().unwrap_or_default()
}

/// Lê um `.tanima` (texto novo do `motor` ou JSON legado).
pub fn ler_projeto(path: &Path) -> Resultado<ProjetoAnima> {
    let texto = ler_texto(path)?;
    if texto.trim_start().starts_with('{') {
        let projeto: ProjetoAnima = serde_json::from_str(&texto)
            .map_err(|e| Erro::json(format!("JSON inválido em {}", path.display()), e))?;
        projeto
            .validar()
            .map_err(|e| Erro::formato(format!("{}: {e}", path.display())))?;
        return Ok(projeto);
    }
    let projeto = motor::Project::load(path).map_err(Erro::formato)?;
    Ok(projeto_do_motor(&projeto))
}

fn projeto_do_motor(p: &motor::Project) -> ProjetoAnima {
    ProjetoAnima {
        format: FORMATO_PROJETO.to_string(),
        version: VERSAO,
        name: p.name.clone(),
        main_scene: p.main_scene.clone(),
        scenes: p.scenes.clone(),
        assets_dir: p.assets_dir.clone(),
        physics: PhysicsAnima {
            gravity: p.physics.gravity,
        },
        meta: meta_map(&p.meta),
    }
}

/// Lê uma `.tcena` (texto novo do `motor` ou JSON legado).
pub fn ler_cena(path: &Path) -> Resultado<CenaAnima> {
    let texto = ler_texto(path)?;
    if texto.trim_start().starts_with('{') {
        let cena: CenaAnima = serde_json::from_str(&texto)
            .map_err(|e| Erro::json(format!("JSON inválido em {}", path.display()), e))?;
        cena.validar()
            .map_err(|e| Erro::formato(format!("{}: {e}", path.display())))?;
        return Ok(cena);
    }
    let cena = motor::Cena::load(path).map_err(Erro::formato)?;
    Ok(cena_do_motor(&cena))
}

fn cena_do_motor(c: &motor::Cena) -> CenaAnima {
    CenaAnima {
        format: FORMATO_CENA.to_string(),
        version: VERSAO,
        name: c.name.clone(),
        nodes: c.nodes.iter().map(no_do_motor).collect(),
        meta: meta_map(&c.meta),
    }
}

fn no_do_motor(n: &motor::Node) -> NoAnima {
    let transform = TransformAnima {
        translation: n.transform.translation,
        rotation: n.transform.rotation,
        scale: n.transform.scale,
    };
    let primitive = n.primitive.as_ref().map(primitiva_do_motor);
    let camera = n.camera.as_ref().map(|c| CameraAnima {
        fov: c.fov,
        near: c.near,
        far: c.far,
        current: c.active,
        projection: c.projection.clone(),
        size: c.size,
    });
    let light = n.light.as_ref().map(|l| {
        let (range, spot_angle) = match n.kind {
            motor::NodeKind::OmniLight => (Some(l.range), None),
            motor::NodeKind::SpotLight => (Some(l.range), Some(l.angle)),
            _ => (None, None),
        };
        LightAnima {
            color: l.color,
            energy: l.energy,
            shadow_enabled: l.shadow_enabled,
            range,
            attenuation: l.attenuation,
            spot_angle,
            spot_angle_attenuation: l.spot_angle_attenuation,
        }
    });
    let collision = n.collision.as_ref().map(|c| CollisionAnima {
        shape: c.shape.as_str().to_string(),
        size: c.size,
        radius: c.radius,
        height: c.height,
        margin: None,
    });
    let body = n.body.as_ref().map(|b| BodyAnima {
        mass: Some(b.mass),
        gravity: b.gravity,
        ..BodyAnima::default()
    });
    NoAnima {
        id: n.id.clone(),
        name: n.name.clone(),
        kind: n.kind.as_str().to_string(),
        parent: n.parent.clone(),
        transform,
        visible: n.visible,
        mesh: n.mesh.clone(),
        material: n.material.clone(),
        primitive,
        script: n.script.clone(),
        camera,
        light,
        collision,
        body,
        meta: meta_map(&n.meta),
    }
}

fn primitiva_do_motor(p: &motor::PrimitiveDef) -> PrimitiveAnima {
    let mut properties = BTreeMap::new();
    let tipo = match p {
        motor::PrimitiveDef::Box { size } => {
            properties.insert(
                "size".to_string(),
                format!(
                    "Vector3({}, {}, {})",
                    formatar_f32(size[0]),
                    formatar_f32(size[1]),
                    formatar_f32(size[2])
                ),
            );
            "BoxMesh"
        }
        motor::PrimitiveDef::Plane { size } => {
            properties.insert(
                "size".to_string(),
                format!(
                    "Vector2({}, {})",
                    formatar_f32(size[0]),
                    formatar_f32(size[1])
                ),
            );
            "PlaneMesh"
        }
        motor::PrimitiveDef::Sphere { radius } => {
            properties.insert("radius".to_string(), formatar_f32(*radius));
            properties.insert("height".to_string(), formatar_f32(2.0 * *radius));
            "SphereMesh"
        }
        motor::PrimitiveDef::Capsule { radius, height } => {
            properties.insert("radius".to_string(), formatar_f32(*radius));
            properties.insert("height".to_string(), formatar_f32(*height));
            "CapsuleMesh"
        }
    };
    PrimitiveAnima {
        tipo: tipo.to_string(),
        properties,
    }
}

/// Lê um `.tmat`/`.trec` de material (texto novo do `motor` ou JSON legado).
pub fn ler_material(path: &Path) -> Resultado<MaterialAnima> {
    let texto = ler_texto(path)?;
    if texto.trim_start().starts_with('{') {
        let material: MaterialAnima = serde_json::from_str(&texto)
            .map_err(|e| Erro::json(format!("JSON inválido em {}", path.display()), e))?;
        material
            .validar()
            .map_err(|e| Erro::formato(format!("{}: {e}", path.display())))?;
        return Ok(material);
    }
    let material = motor::Material::load(path).map_err(Erro::formato)?;
    Ok(material_do_motor(&material))
}

fn material_do_motor(m: &motor::Material) -> MaterialAnima {
    MaterialAnima {
        format: FORMATO_MATERIAL.to_string(),
        version: VERSAO,
        name: m.name.clone(),
        albedo: m.albedo,
        albedo_texture: m.albedo_texture.clone(),
        normal_texture: m.normal_texture.clone(),
        roughness_texture: m.roughness_texture.clone(),
        ao_texture: m.ao_texture.clone(),
        height_texture: m.height_texture.clone(),
        metallic: m.metallic,
        roughness: m.roughness,
        emission: m.emission,
        meta: meta_map(&m.meta),
    }
}

/// Grava um projeto `.tanima` preservando o formato texto novo quando o
/// arquivo atual já é texto (assim `uid`, `settings`, `autoloads`, `input_map`,
/// camadas e rendering não se perdem ao registrar uma cena assada ou uma
/// origem de `.tscn` isolada).
pub fn escrever_projeto(path: &Path, projeto: &ProjetoAnima) -> Resultado<()> {
    let texto_atual = std::fs::read_to_string(path).unwrap_or_default();
    if texto_atual.trim_start().starts_with("[tanima") {
        let mut nativo = motor::Project::load(path).map_err(Erro::formato)?;
        nativo.name = projeto.name.clone();
        nativo.main_scene = projeto.main_scene.clone();
        nativo.scenes = projeto.scenes.clone();
        nativo.assets_dir = projeto.assets_dir.clone();
        nativo.physics.gravity = projeto.physics.gravity;
        nativo.meta = Value::Object(projeto.meta.clone());
        nativo.save(path).map_err(Erro::formato)?;
        return Ok(());
    }
    escrever_json(path, projeto)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(nome: &str) -> std::path::PathBuf {
        let base = std::env::temp_dir().join("opencode");
        std::fs::create_dir_all(&base).unwrap();
        let dir = base.join(format!(
            "godot-nativo-{nome}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn le_projeto_texto_novo_do_motor() {
        let dir = temp_dir("projeto");
        let mut p = motor::Project::new("Cidade");
        p.main_scene = "cenas/main.tcena".into();
        p.scenes = vec!["cenas/main.tcena".into()];
        p.set_setting(
            "application/config/features",
            motor::Variant::PackedStringArray(vec!["4.7".into()]),
        )
        .unwrap();
        p.meta = serde_json::json!({"godot": {"origem": "/tmp/godot"}});
        let path = dir.join("projeto.tanima");
        p.save(&path).unwrap();
        let lido = ler_projeto(&path).unwrap();
        assert_eq!(lido.name, "Cidade");
        assert_eq!(lido.scenes, vec!["cenas/main.tcena"]);
        assert_eq!(lido.meta["godot"]["origem"], "/tmp/godot");
        // escrever de volta como DTO preserva o formato texto e os extras
        let mut alterado = lido.clone();
        alterado.scenes.push("cenas/extra.tcena".into());
        escrever_projeto(&path, &alterado).unwrap();
        let texto = std::fs::read_to_string(&path).unwrap();
        assert!(texto.starts_with("[tanima"));
        let nativo = motor::Project::load(&path).unwrap();
        assert_eq!(nativo.scenes, vec!["cenas/main.tcena", "cenas/extra.tcena"]);
        assert!(nativo.get_setting("application/config/features").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn le_cena_texto_novo_do_motor() {
        let dir = temp_dir("cena");
        let mut c = motor::Cena::new("Mundo");
        let mut n = motor::Node::new("caixa", "Caixa", motor::NodeKind::MeshInstance);
        n.primitive = Some(motor::PrimitiveDef::Box {
            size: [1.0, 2.0, 1.0],
        });
        n.transform.translation = [1.0, 2.0, 3.0];
        c.nodes.push(n);
        c.meta = serde_json::json!({"godot": {"path": "res://main.tscn"}});
        let path = dir.join("main.tcena");
        c.save(&path).unwrap();
        let lido = ler_cena(&path).unwrap();
        assert_eq!(lido.name, "Mundo");
        assert_eq!(lido.nodes.len(), 1);
        let no = &lido.nodes[0];
        assert_eq!(no.kind, "mesh_instance");
        assert_eq!(no.transform.translation, [1.0, 2.0, 3.0]);
        let prim = no.primitive.as_ref().unwrap();
        assert_eq!(prim.tipo, "BoxMesh");
        assert_eq!(prim.properties["size"], "Vector3(1.0, 2.0, 1.0)");
        assert_eq!(lido.meta["godot"]["path"], "res://main.tscn");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn le_material_texto_novo_do_motor() {
        let dir = temp_dir("material");
        let mut m = motor::Material::new("pedra", [0.4, 0.3, 0.2, 1.0]);
        m.albedo_texture = Some("assets/pedra.png".into());
        m.meta = serde_json::json!({"godot": {"path": "res://pedra.tres"}});
        let path = dir.join("pedra.tmat");
        m.save(&path).unwrap();
        let texto = std::fs::read_to_string(&path).unwrap();
        assert!(texto.starts_with("[trec"));
        let lido = ler_material(&path).unwrap();
        assert_eq!(lido.name, "pedra");
        assert_eq!(lido.albedo, [0.4, 0.3, 0.2, 1.0]);
        assert_eq!(lido.albedo_texture.as_deref(), Some("assets/pedra.png"));
        assert_eq!(lido.meta["godot"]["path"], "res://pedra.tres");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
