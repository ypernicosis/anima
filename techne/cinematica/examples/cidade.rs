//! Escreve os projetos de exemplo do motor em `cinematica/exemplos/`:
//!   cargo run -p cinematica --example cidade [-- DIR]
//!
//! - `cidade.tcidade` — o gerador `cidade` (4×4 quarteirões, avenida desligada, praça central),
//!   look de dia do kit (sol 27°, força 6.9, céu 0.115 / 0.52, grau e névoa padrão)
//! - `cidade_hora_azul.tcidade` — a mesma cidade com o look de hora azul (sol abaixo do horizonte)
//! - `quarteirao.tcidade` — o quarteirão inicial do kit, de dia
//!
//! OWNER: artista ESTÚDIO. Determinístico: os mesmos arquivos saem iguais a cada execução.

use cinematica::project::{Look, Project, SceneEntry, Shot};
use std::path::{Path, PathBuf};

fn params_cidade() -> serde_json::Value {
    serde_json::json!({
        "colunas": 4,
        "filas": 4,
        "quarteirao": 70.0,
        "rua": 16.0,
        "andares_min": 4,
        "andares_max": 18,
        "andar": 3.6,
        "recuo": 0.4,
        "avenida": 0.0,
        "praca": 1,
        "semente": 11
    })
}

/// A cidade de dia; com `azul`, o mesmo shot vira hora azul.
fn cidade(name: &str, azul: bool) -> Project {
    let mut p = Project::default();
    p.format = cinematica::FORMAT.into();
    p.name = name.to_string();
    p.shot = Shot::default();
    p.look = Look::default();
    p.scene.objects = vec![SceneEntry {
        name: "cidade".into(),
        generator: Some("cidade".into()),
        model: None,
        seed: 11,
        location: [0.0; 3],
        rotation: [0.0; 3],
        scale: [1.0; 3],
        visible: true,
        params: params_cidade(),
    }];
    if azul {
        // o mesmo preset «hora azul» do modo motor (câmera & luz)
        p.shot.sun.elevation = -2.5;
        p.shot.sun.shadow_direction = -57.5;
        p.shot.sun.strength = 0.45;
        p.shot.sun.color = [1.0, 0.55, 0.36];
        p.shot.sky.strength = 0.42;
        p.shot.sky.saturation = 0.78;
        p.look.haze.sun = [1.2, 0.85, 0.65];
        p.look.haze.sky = [0.16, 0.20, 0.30];
        p.look.grade.exposure = 2.3;
    }
    p
}

fn quarteirao() -> Project {
    let mut p = Project::default();
    p.format = cinematica::FORMAT.into();
    p.name = "quarteirão do cais".into();
    p.shot = Shot::default();
    p.look = Look::default();
    p.scene.objects = vec![SceneEntry {
        name: "quarteirão".into(),
        generator: Some("quarteirao".into()),
        model: None,
        seed: 7,
        location: [0.0; 3],
        rotation: [0.0; 3],
        scale: [1.0; 3],
        visible: true,
        params: serde_json::json!({}),
    }];
    p
}

fn main() {
    let dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("exemplos"));
    let files = [
        ("cidade.tcidade", cidade("cidade do cais", false)),
        (
            "cidade_hora_azul.tcidade",
            cidade("cidade — hora azul", true),
        ),
        ("quarteirao.tcidade", quarteirao()),
    ];
    for (name, p) in &files {
        let path = dir.join(name);
        match p.save(&path) {
            Ok(()) => println!(
                "ok: {} — «{}», {} entrada(s), {} chave(s) de câmera, sol {:.1}° · força {:.2} · céu {:.3} / {:.2}",
                path.display(),
                p.name,
                p.scene.objects.len(),
                p.shot.camera_keys.len(),
                p.shot.sun.elevation,
                p.shot.sun.strength,
                p.shot.sky.strength,
                p.shot.sky.saturation
            ),
            Err(e) => {
                eprintln!("erro: {}: {e}", path.display());
                std::process::exit(1);
            }
        }
    }
}
