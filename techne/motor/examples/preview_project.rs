//! Renders a preview PNG of any scene of an Anima 3D project.
//!
//! Uso:
//!   cargo run -p motor --example preview_project -- <projeto.tanima> <cena_rel> <saida.png>
//!
//! Exemplo:
//!   cargo run -p motor --example preview_project -- \
//!     /tmp/lady-anima/projeto.tanima cenas/ferradura_assado.tcena /tmp/ferradura.png

use motor::cena::Cena;
use motor::preview3d::render_preview;
use motor::project::{resolve_existing, Project};
use motor::world::World;
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 4 {
        eprintln!("uso: preview_project <projeto.tanima> <cena_rel> <saida.png>");
        std::process::exit(2);
    }
    if let Err(e) = executar(&args[1], &args[2], &args[3]) {
        eprintln!("erro: {e}");
        std::process::exit(1);
    }
}

fn executar(projeto_path: &str, cena_rel: &str, saida: &str) -> Result<(), String> {
    let projeto_path = PathBuf::from(projeto_path);
    let raiz = projeto_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let projeto = Project::load(&projeto_path)?;
    let cena_path = resolve_existing(&raiz, &projeto.assets_dir, cena_rel)
        .ok_or_else(|| format!("cena não encontrada: {cena_rel}"))?;
    let cena = Cena::load(&cena_path)?;
    let w = 960usize;
    let h = 540usize;
    let world = World::from_project_and_scene(projeto, cena, &raiz)?;
    println!(
        "cena {cena_rel}: {} nós, {} malhas, {} faltando",
        world.nodes.len(),
        world.meshes.len(),
        world.missing_assets.len()
    );
    for m in &world.missing_assets {
        println!("  faltando: {m}");
    }
    let inicio = std::time::Instant::now();
    let frame = render_preview(&world, w, h);
    println!("preview {w}x{h} em {:.2}s", inicio.elapsed().as_secs_f64());
    frame
        .write_png(&PathBuf::from(saida))
        .map_err(|e| format!("não consegui gravar {saida}: {e}"))?;
    Ok(())
}
