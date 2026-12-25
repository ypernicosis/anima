//! CLI `techne-render`: PNG headless de `.kicad_pcb` e `.teda`.

use std::path::PathBuf;
use std::process::ExitCode;
use techne_render::{
    render_pcb_file, render_sch_file, render_teda_file, render_teda_sch_file, RenderBackend,
    RenderConfig, RenderError, RenderPalette, RenderSide, SchRenderConfig, SchTheme,
};

fn usage() -> ! {
    eprintln!(
        "Uso:
  techne-render pcb <placa.kicad_pcb> -o <saida.png> [opções]
  techne-render teda <projeto.teda> -o <saida.png> [opções]
  techne-render sch <esquema.kicad_sch> -o <saida.png> [opções de esquemático]
  techne-render teda-sch <projeto.teda> -o <saida.png> [opções de esquemático]

Opções de placa:
  -o, --out <arquivo.png>   imagem de saída (obrigatória)
  --width <px>              largura (padrão 1600, 16..=8192)
  --height <px>             altura (padrão 1100, 16..=8192)
  --side front|back         camadas de um lado + Edge.Cuts
  --layers <lista>          camadas explícitas, ex.: F.Cu,B.Cu,Edge.Cuts,*.Cu
  --exclude <lista>         camadas a excluir
  --palette <nome>          kicad (padrão), kelvin, porcelain ou classic
  --backend <modo>          auto (padrão), gpu ou cpu (fallback tiny-skia)
  --margin <fração>         margem em fração do menor lado (padrão 0.06)
  --flipped                 espelha horizontalmente a vista
  --show-fab                não ocultar F.Fab/B.Fab
  --net-names               mostrar nomes de rede
  --pad-numbers             mostrar números de pad
  --page-limits             mostrar limites da página
  --json                    imprimir metadados JSON em vez do resumo
  -h, --help                esta ajuda

Opções de esquemático (modos sch e teda-sch):
  --width/--height/--margin/-o/--json  como acima
  --sheet <página|nome|arquivo>  folha a renderizar (padrão: raiz)
  --theme kicad|kelvin|kelvin-light  tema de cores do esquemático"
    );
    std::process::exit(2);
}

struct Cli {
    mode: String,
    input: PathBuf,
    out: PathBuf,
    config: RenderConfig,
    sch_sheet: Option<String>,
    sch_theme: SchTheme,
    json: bool,
}

fn parse_args() -> Result<Cli, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        usage();
    }
    if args.len() < 2 {
        usage();
    }
    let mode = args[0].clone();
    let sch_mode = matches!(mode.as_str(), "sch" | "teda-sch");
    if !matches!(mode.as_str(), "pcb" | "teda" | "sch" | "teda-sch") {
        return Err(format!(
            "modo desconhecido {mode:?} (use pcb, teda, sch ou teda-sch)"
        ));
    }
    let input = PathBuf::from(&args[1]);
    let mut cfg = RenderConfig::default();
    let mut out: Option<PathBuf> = None;
    let mut json = false;
    let mut sch_sheet: Option<String> = None;
    let mut sch_theme: Option<SchTheme> = None;
    let mut board_only_flag: Option<String> = None;
    let mut sch_only_flag: Option<String> = None;
    let mut i = 2;
    while i < args.len() {
        let a = args[i].as_str();
        let mut value = |name: &str| -> Result<String, String> {
            i += 1;
            args.get(i)
                .cloned()
                .ok_or_else(|| format!("{name} exige um valor"))
        };
        match a {
            "-o" | "--out" => out = Some(PathBuf::from(value(a)?)),
            "--width" => {
                let v = value(a)?;
                cfg.width = v.parse().map_err(|_| format!("--width inválido: {v:?}"))?;
            }
            "--height" => {
                let v = value(a)?;
                cfg.height = v.parse().map_err(|_| format!("--height inválido: {v:?}"))?;
            }
            "--side" => {
                let v = value(a)?;
                cfg.side = Some(RenderSide::parse(&v).map_err(|e| e.to_string())?);
            }
            "--layers" => {
                let v = value(a)?;
                cfg.layers = v
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            "--exclude" => {
                let v = value(a)?;
                cfg.exclude_layers = v
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            "--palette" => {
                let v = value(a)?;
                cfg.palette = RenderPalette::parse(&v).map_err(|e| e.to_string())?;
            }
            "--backend" => {
                let v = value(a)?;
                cfg.backend = RenderBackend::parse(&v).map_err(|e| e.to_string())?;
            }
            "--margin" => {
                let v = value(a)?;
                cfg.margin = v.parse().map_err(|_| format!("--margin inválido: {v:?}"))?;
            }
            "--flipped" => {
                cfg.flipped = true;
                board_only_flag = Some(a.into());
            }
            "--show-fab" => {
                cfg.show_fab_layers = true;
                board_only_flag = Some(a.into());
            }
            "--net-names" => {
                cfg.show_net_names = true;
                board_only_flag = Some(a.into());
            }
            "--pad-numbers" => {
                cfg.show_pad_numbers = true;
                board_only_flag = Some(a.into());
            }
            "--page-limits" => {
                cfg.show_page_limits = true;
                board_only_flag = Some(a.into());
            }
            "--sheet" => {
                let v = value(a)?;
                sch_sheet = Some(v);
                sch_only_flag = Some(a.into());
            }
            "--theme" => {
                let v = value(a)?;
                sch_theme = Some(SchTheme::parse(&v).map_err(|e| e.to_string())?);
                sch_only_flag = Some(a.into());
            }
            "--json" => json = true,
            other => return Err(format!("opção desconhecida {other:?} (use --help)")),
        }
        if matches!(
            a,
            "--side"
                | "--layers"
                | "--exclude"
                | "--palette"
                | "--flipped"
                | "--show-fab"
                | "--net-names"
                | "--pad-numbers"
                | "--page-limits"
        ) {
            board_only_flag = Some(a.into());
        }
        i += 1;
    }
    if sch_mode {
        if let Some(flag) = board_only_flag {
            return Err(format!(
                "{flag} é opção de placa e não vale para esquemático"
            ));
        }
    } else if let Some(flag) = sch_only_flag {
        return Err(format!(
            "{flag} é opção de esquemático e não vale para placa"
        ));
    }
    let out = out.ok_or_else(|| "informe -o <saida.png>".to_string())?;
    cfg.validate().map_err(|e| e.to_string())?;
    Ok(Cli {
        mode,
        input,
        out,
        config: cfg,
        sch_sheet,
        sch_theme: sch_theme.unwrap_or_default(),
        json,
    })
}

fn run() -> Result<(), RenderError> {
    let cli = match parse_args() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("erro: {e}");
            std::process::exit(2);
        }
    };
    if cli.mode == "sch" || cli.mode == "teda-sch" {
        let cfg = SchRenderConfig {
            width: cli.config.width,
            height: cli.config.height,
            margin: cli.config.margin,
            sheet: cli.sch_sheet.clone(),
            theme: cli.sch_theme,
        };
        let out = if cli.mode == "sch" {
            render_sch_file(&cli.input, &cfg)?
        } else {
            render_teda_sch_file(&cli.input, &cfg)?
        };
        out.save(&cli.out)?;
        if cli.json {
            println!(
                "{}",
                serde_json::to_string_pretty(&out.meta).unwrap_or_else(|_| "{}".into())
            );
        } else {
            let m = &out.meta;
            println!(
                "{} → {} ({}×{}, folha {}{}, {}×{} mm, {} primitivas, tema {}, {:.0} ms: carga {:.0} + cena {:.0} + desenho {:.0})",
                m.source,
                cli.out.display(),
                m.width,
                m.height,
                m.page_number,
                m.sheet_name
                    .as_ref()
                    .map(|n| format!(" \"{n}\""))
                    .unwrap_or_default(),
                m.page_mm[0],
                m.page_mm[1],
                m.primitives,
                m.theme,
                m.load_ms + m.build_ms + m.draw_ms,
                m.load_ms,
                m.build_ms,
                m.draw_ms
            );
            println!(
                "PNG {} bytes · sha256 {} · {} folha(s) no esquemático",
                m.png_bytes,
                &m.png_sha256[..16.min(m.png_sha256.len())],
                m.sheet_count
            );
            for w in &m.warnings {
                eprintln!("aviso: {w}");
            }
        }
        return Ok(());
    }
    let out = if cli.mode == "pcb" {
        render_pcb_file(&cli.input, &cli.config)?
    } else {
        render_teda_file(&cli.input, &cli.config)?
    };
    out.save(&cli.out)?;
    if cli.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&out.meta).unwrap_or_else(|_| "{}".into())
        );
    } else {
        let m = &out.meta;
        println!(
            "{} → {} ({}×{}, {:.1} px/mm, {} primitivas, {} camadas, backend {}, {:.0} ms: carga {:.0} + cena {:.0} + desenho {:.0})",
            m.source,
            cli.out.display(),
            m.width,
            m.height,
            m.output_px_per_mm,
            m.primitives,
            m.layers.len(),
            m.backend,
            m.load_ms + m.build_ms + m.draw_ms,
            m.load_ms,
            m.build_ms,
            m.draw_ms
        );
        println!(
            "PNG {} bytes · sha256 {} · limite {:.1}×{:.1} mm",
            m.png_bytes,
            &m.png_sha256[..16.min(m.png_sha256.len())],
            m.bounds_max_mm[0] - m.bounds_min_mm[0],
            m.bounds_max_mm[1] - m.bounds_min_mm[1]
        );
        for w in &m.warnings {
            eprintln!("aviso: {w}");
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("erro: {e}");
            ExitCode::FAILURE
        }
    }
}
