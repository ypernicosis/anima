//! CLI: render one still of a `.tcidade` project with the engine, the same chain the dev studio runs.
//!   cargo run -p cinematica --release --example still -- --project cena.tcidade --out saida.png [--width 1280] [--spp 16] [--frame 120] [--no-haze] [--no-grade] [--bits 16] [--maps DIR]
//! Também aceita `--root DIR` (pasta raiz dos `.tmodel` relativos; padrão: a pasta do `.tcidade`),
//! `--progress` (progresso no stderr) e `--help`. OWNER: artista ESTÚDIO.

use cinematica::{Project, StillOpts};
use std::path::PathBuf;
use std::time::Instant;

const USAGE: &str = "uso: still --project cena.tcidade --out saida.png [--width 1280] [--spp 16] [--frame 120] [--no-haze] [--no-grade] [--bits 16] [--maps DIR] [--root DIR] [--progress]\n\
  --project ARQ   projeto .tcidade (obrigatório; .tcena antigo também é lido)\n\
  --out ARQ       PNG de saída (padrão: saida.png)\n\
  --width PX      largura em pixels (padrão: 1280; a altura segue o aspecto do shot)\n\
  --spp N         amostras por pixel (padrão: 16)\n\
  --frame N       quadro 1..=frames (padrão: o quadro do meio do movimento)\n\
  --no-haze       desliga a névoa volumétrica\n\
  --no-grade      desliga o grau de filme\n\
  --bits N        8 ou 16 bits por canal no PNG (padrão: 16)\n\
  --maps DIR      grava também os 15 mapas procedurais em PNG 16-bit em DIR\n\
  --root DIR      pasta raiz dos modelos .tmodel relativos (padrão: a pasta do .tcidade)\n\
  --progress      mostra o progresso no stderr\n\
  --help          mostra esta ajuda";

fn fail(msg: &str, code: i32) -> ! {
    eprintln!("erro: {msg}");
    std::process::exit(code);
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str| {
        a.iter()
            .position(|x| x == k)
            .and_then(|i| a.get(i + 1))
            .cloned()
    };
    let flag = |k: &str| a.iter().any(|x| x == k);
    if flag("--help") || flag("-h") {
        println!("{USAGE}");
        return;
    }
    // Lê um número; valor ausente ou inválido pára com uma mensagem clara.
    let num = |k: &str| -> Option<String> {
        let i = a.iter().position(|x| x == k)?;
        match a.get(i + 1) {
            Some(v) => Some(v.clone()),
            None => fail(&format!("falta o valor de {k}\n{USAGE}"), 2),
        }
    };
    let parse = |k: &str, default: &str| -> String {
        match num(k) {
            Some(v) => v,
            None => default.to_string(),
        }
    };
    let parse_u = |k: &str, default: usize| -> usize {
        match num(k) {
            None => default,
            Some(v) => v
                .parse::<usize>()
                .unwrap_or_else(|_| fail(&format!("valor inválido para {k}: «{v}»"), 2)),
        }
    };
    let parse_f = |k: &str| -> Option<f32> {
        match num(k) {
            None => None,
            Some(v) => Some(
                v.parse::<f32>()
                    .unwrap_or_else(|_| fail(&format!("valor inválido para {k}: «{v}»"), 2)),
            ),
        }
    };

    let Some(proj_arg) = opt("--project") else {
        eprintln!("{USAGE}");
        std::process::exit(2);
    };
    let proj_path = PathBuf::from(&proj_arg);
    let out = PathBuf::from(parse("--out", "saida.png"));
    let mut width = parse_u("--width", 1280);
    if width < 64 {
        eprintln!("aviso: largura {width} é pequena demais; usando 64 px.");
        width = 64;
    }
    if width > 16384 {
        eprintln!("aviso: largura {width} é grande demais; usando 16384 px.");
        width = 16384;
    }
    let mut spp = parse_u("--spp", 16) as u32;
    if spp < 1 {
        eprintln!("aviso: spp 0 vira 1.");
        spp = 1;
    }
    let mut bits = parse_u("--bits", 16) as u8;
    if bits != 8 && bits != 16 {
        eprintln!("aviso: --bits {bits} não existe; usando 16-bit.");
        bits = 16;
    }
    let frame = parse_f("--frame");
    let opts = StillOpts {
        width,
        spp,
        frame,
        haze: !flag("--no-haze"),
        grade: !flag("--no-grade"),
        bits,
        ..Default::default()
    };

    let project = match Project::load(&proj_path) {
        Ok(p) => p,
        Err(e) => fail(
            &format!("não consegui abrir {}: {e}", proj_path.display()),
            1,
        ),
    };
    let root = match opt("--root") {
        Some(r) => PathBuf::from(r),
        None => proj_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from(".")),
    };
    let frames = project.shot.frames.max(1);
    let frame_txt = match opts.frame {
        Some(f) => format!("quadro {:.0} (de 1 a {frames})", f),
        None => format!(
            "quadro do meio ({:.0} de 1 a {frames})",
            project.default_frame()
        ),
    };
    println!(
        "cinemática: «{}» — {} entrada(s) na cena · {}×{} px · {} spp · {frame_txt} · névoa {} · grau {} · PNG {}-bit",
        project.name,
        project.scene.objects.len(),
        opts.width,
        ((opts.width as f32 / project.shot.aspect.max(0.05)).round() as usize).max(8),
        opts.spp,
        if opts.haze { "ligada" } else { "desligada" },
        if opts.grade { "ligado" } else { "desligado" },
        opts.bits
    );
    if let Some(f) = opts.frame {
        if f < 1.0 || f > frames as f32 {
            eprintln!("aviso: o quadro {f:.0} está fora de 1..={frames}; a câmera fica presa no começo ou no fim do movimento.");
        }
    }
    if let Some(d) = opt("--maps") {
        let maps = cinematica::Maps::generate();
        match maps.write_pngs(&PathBuf::from(&d)) {
            Ok(n) => println!("mapas: {n} PNGs em {d}"),
            Err(e) => eprintln!("mapas: {e}"),
        }
    }
    let t0 = Instant::now();
    let show_progress = flag("--progress");
    let res = cinematica::render_still(&project, &root, &opts, &|f, s| {
        if show_progress {
            eprintln!("{:5.1}%  {s}", f * 100.0);
        }
    });
    match res {
        Ok(still) => {
            let secs = t0.elapsed().as_secs_f32();
            if still.w != opts.width {
                println!(
                    "nota: saída {}×{} px (o motor ajustou a largura pedida).",
                    still.w, still.h
                );
            }
            match still.save_png(&out, opts.bits) {
                Ok(()) => {
                    let kb = std::fs::metadata(&out)
                        .map(|m| m.len() as f32 / 1024.0)
                        .unwrap_or(0.0);
                    println!(
                        "ok: {} ({}×{}, {}-bit, {:.0} KB) em {:.1}s",
                        out.display(),
                        still.w,
                        still.h,
                        opts.bits,
                        kb,
                        secs
                    );
                }
                Err(e) => fail(&format!("ao salvar {}: {e}", out.display()), 1),
            }
        }
        Err(e) => fail(&format!("{e} (projeto: {})", proj_path.display()), 1),
    }
}
