use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use techne_eda_3d::{
    render_pcb_3d, render_pcb_bytes_3d, render_teda_3d, Board3dBackground, Board3dError,
    Board3dOptions, Board3dQuality, Board3dRenderer, Board3dSide, BACKEND,
};
use techne_teda::{sha256_hex, TedaProject};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lm2596-to220-5-buck.kicad_pcb")
}

fn opts_240() -> Board3dOptions {
    Board3dOptions {
        width: 240,
        height: 180,
        ..Board3dOptions::default()
    }
}

fn decode_png_rgba(png_bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().expect("PNG válido");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("tamanho do PNG")];
    let info = reader.next_frame(&mut buf).expect("frame PNG");
    assert_eq!(info.color_type, png::ColorType::Rgba, "PNG deve ser RGBA");
    assert_eq!(info.bit_depth, png::BitDepth::Eight);
    let pixels = buf[..info.buffer_size()].to_vec();
    assert_eq!(
        pixels.len(),
        info.width as usize * info.height as usize * 4,
        "buffer RGBA do tamanho esperado"
    );
    (info.width, info.height, pixels)
}

fn distinct_pixels(rgba: &[u8]) -> usize {
    rgba.chunks_exact(4).collect::<HashSet<&[u8]>>().len()
}

fn build_teda(dir: &Path, name: &str) -> PathBuf {
    let bytes = fs::read(fixture()).unwrap();
    let mut proj = TedaProject::new("demo", "teste");
    let (source, hash) = proj.add_source_rel("demo.kicad_pcb", bytes).unwrap();
    proj.put_json(
        "project.json",
        serde_json::json!({
            "name": "demo",
            "source_format": "kicad_pcb",
            "import": {
                "importer": "teste",
                "source": source,
                "source_sha256": hash,
            }
        }),
    )
    .unwrap();
    proj.commit_history("import", "teste", "2026-12-25T17:00:00Z")
        .unwrap();
    let path = dir.join(name);
    proj.save_atomic(&path).unwrap();
    path
}

#[test]
fn render_top_png_valido_meta_e_deterministico() {
    let opts = opts_240();
    let out = render_pcb_3d(&fixture(), &opts).unwrap();
    assert!(out.png.starts_with(b"\x89PNG\r\n\x1a\n"));
    let (w, h, pixels) = decode_png_rgba(&out.png);
    assert_eq!((w, h), (240, 180));
    assert!(out.png.len() > 2_000, "png pequeno: {}", out.png.len());
    assert!(
        distinct_pixels(&pixels) > 8,
        "pixels uniformes demais: {}",
        distinct_pixels(&pixels)
    );

    let meta = &out.meta;
    assert_eq!((meta.width, meta.height), (240, 180));
    assert_eq!(meta.source, fixture().display().to_string());
    assert_eq!(meta.side, Board3dSide::Top);
    assert_eq!(meta.quality, Board3dQuality::Basic);
    assert_eq!(meta.background, Board3dBackground::Default);
    assert!(!meta.perspective);
    assert!(!meta.floor);
    assert_eq!(meta.rotate_deg, [0.0, 0.0, 0.0]);
    assert_eq!(meta.zoom, 1.0);
    assert!(meta.use_board_stackup_colors);
    assert_eq!(meta.backend, BACKEND);
    assert!(meta.triangles > 0, "deveria haver triângulos de modelos 3D");
    assert!(
        meta.synthesized_parts > 0,
        "fixture sem modelos deveria gerar stand-ins (notas: {:?}, avisos: {:?})",
        meta.notes,
        meta.warnings
    );
    assert!(meta.elapsed_ms >= 0.0);
    assert!(meta.load_ms >= 0.0);
    assert!(meta.render_ms >= 0.0);
    assert!(meta.png_bytes == out.png.len());
    assert_eq!(meta.png_sha256, sha256_hex(&out.png));
    assert!(
        meta.notes.iter().any(|n| n.contains("sintetizado")),
        "notas: {:?}",
        meta.notes
    );
    assert!(
        meta.notes.iter().any(|n| n.contains("240x180")),
        "notas: {:?}",
        meta.notes
    );

    let again = render_pcb_3d(&fixture(), &opts).unwrap();
    assert_eq!(out.png, again.png, "raytracing deveria ser determinístico");
    assert_eq!(out.meta.png_sha256, again.meta.png_sha256);
}

#[test]
fn lado_bottom_gera_bytes_diferentes_e_opcoes_invalidas_dao_erro() {
    let top = render_pcb_3d(&fixture(), &opts_240()).unwrap();
    let bottom_opts = Board3dOptions {
        side: Board3dSide::Bottom,
        ..opts_240()
    };
    let bottom = render_pcb_3d(&fixture(), &bottom_opts).unwrap();
    assert_ne!(top.png, bottom.png, "lado bottom deveria diferir do top");
    assert_eq!(bottom.meta.side, Board3dSide::Bottom);
    let (w, h, pixels) = decode_png_rgba(&bottom.png);
    assert_eq!((w, h), (240, 180));
    assert!(distinct_pixels(&pixels) > 8);

    for (name, side) in [
        ("top", Board3dSide::Top),
        ("bottom", Board3dSide::Bottom),
        ("left", Board3dSide::Left),
        ("right", Board3dSide::Right),
        ("front", Board3dSide::Front),
        ("back", Board3dSide::Back),
    ] {
        assert_eq!(Board3dSide::parse(name).unwrap(), side);
        assert_eq!(side.name(), name);
    }
    assert!(Board3dSide::parse("diagonal").is_err());
    assert!(Board3dQuality::parse("ultra").is_err());
    assert!(Board3dBackground::parse("preto").is_err());

    let nonexistent = Path::new("/caminho/que/nao/existe.kicad_pcb");
    let cases = [
        Board3dOptions {
            width: 8,
            ..opts_240()
        },
        Board3dOptions {
            height: 9000,
            ..opts_240()
        },
        Board3dOptions {
            zoom: 0.0,
            ..opts_240()
        },
        Board3dOptions {
            zoom: f64::NAN,
            ..opts_240()
        },
        Board3dOptions {
            rotate_deg: [0.0, f64::INFINITY, 0.0],
            ..opts_240()
        },
    ];
    for bad in cases {
        let err = render_pcb_3d(nonexistent, &bad).unwrap_err();
        assert!(
            matches!(err, Board3dError::InvalidArgument(_)),
            "esperado InvalidArgument, veio {err:?}"
        );
        assert!(!err.to_string().is_empty());
    }

    let too_small = Board3dOptions {
        width: 20,
        height: 20,
        ..opts_240()
    };
    let err = render_pcb_3d(&fixture(), &too_small).unwrap_err();
    assert!(matches!(err, Board3dError::InvalidArgument(_)), "{err:?}");
    assert!(err.to_string().contains("37"), "{err}");
}

#[test]
fn erros_de_arquivo_invalido_teda_vazio_e_api_bytes() {
    let opts = Board3dOptions {
        width: 160,
        height: 128,
        ..Board3dOptions::default()
    };
    let err = render_pcb_3d(Path::new("/nao/existe/placa.kicad_pcb"), &opts).unwrap_err();
    assert!(matches!(err, Board3dError::Load(_)), "{err:?}");
    assert!(!err.to_string().is_empty());

    let dir = tempfile::tempdir().unwrap();
    let invalid = dir.path().join("invalida.kicad_pcb");
    fs::write(&invalid, b"isto nao e um kicad_pcb").unwrap();
    let err = render_pcb_3d(&invalid, &opts).unwrap_err();
    assert!(matches!(err, Board3dError::Load(_)), "{err:?}");

    let err = render_pcb_bytes_3d(b"lixo", "lixo.kicad_pcb", &opts).unwrap_err();
    assert!(matches!(err, Board3dError::Load(_)), "{err:?}");

    let mut renderer = Board3dRenderer::new();
    let err = renderer
        .render_pcb(Path::new("/nao/existe/placa.kicad_pcb"), &opts)
        .unwrap_err();
    assert!(matches!(err, Board3dError::Load(_)), "{err:?}");

    let empty_teda = dir.path().join("vazio.teda");
    TedaProject::new("vazio", "teste")
        .save_atomic(&empty_teda)
        .unwrap();
    let err = render_teda_3d(&empty_teda, &opts).unwrap_err();
    assert!(matches!(err, Board3dError::Teda(_)), "{err:?}");
    assert!(err.to_string().contains("source/"), "{err}");

    let err = render_teda_3d(Path::new("/nao/existe/projeto.teda"), &opts).unwrap_err();
    assert!(
        matches!(err, Board3dError::Io(_) | Board3dError::Teda(_)),
        "{err:?}"
    );

    let invalid_teda = dir.path().join("corrompido.teda");
    fs::write(&invalid_teda, b"nao e um zip teda").unwrap();
    let err = render_teda_3d(&invalid_teda, &opts).unwrap_err();
    assert!(matches!(err, Board3dError::Teda(_)), "{err:?}");
}

#[test]
fn teda_renderiza_source_e_reflete_edicao_tipada() {
    let dir = tempfile::tempdir().unwrap();
    let teda_path = build_teda(dir.path(), "demo.teda");
    let opts = opts_240();

    let before = render_teda_3d(&teda_path, &opts).unwrap();
    assert!(
        before.meta.source.contains("#source/demo.kicad_pcb"),
        "source: {}",
        before.meta.source
    );
    assert_eq!(before.meta.backend, BACKEND);
    let (w, h, pixels) = decode_png_rgba(&before.png);
    assert_eq!((w, h), (240, 180));
    assert!(distinct_pixels(&pixels) > 8);
    assert_eq!(before.meta.png_sha256, sha256_hex(&before.png));
    assert!(!before.meta.notes.iter().any(|n| n.contains("edição")));

    // Edição tipada de valor (texto) em R1 via apply_edits_to_teda + commit/save.
    let mut proj = TedaProject::load(&teda_path).unwrap();
    let value_edits = vec![techne_eda_edit::BoardEdit::SetFootprintValue {
        reference: "R1".into(),
        value: "VALOR-NOVO-3D".into(),
    }];
    let report = techne_eda_edit::teda::apply_edits_to_teda(&mut proj, &value_edits).unwrap();
    assert_eq!(report.applied.len(), 1);
    proj.commit_history("editar valor", "teste", "2026-12-25T17:05:00Z")
        .unwrap();
    proj.save_atomic(&teda_path).unwrap();

    let value_only = render_teda_3d(&teda_path, &opts).unwrap();
    assert!(value_only.meta.source.contains("#source/demo.kicad_pcb"));
    let (w1, h1, pixels1) = decode_png_rgba(&value_only.png);
    assert_eq!((w1, h1), (240, 180));
    assert!(distinct_pixels(&pixels1) > 8);
    assert!(
        value_only
            .meta
            .notes
            .iter()
            .any(|n| n.contains("edição(ões)") && n.contains("edits/board.json")),
        "notas: {:?}",
        value_only.meta.notes
    );
    assert_eq!(value_only.meta.png_sha256, sha256_hex(&value_only.png));
    assert_ne!(
        before.png, value_only.png,
        "edição tipada de valor em R1 deveria mudar o render 3D"
    );

    // Edição geométrica visível: via nova dentro da placa.
    let mut proj = TedaProject::load(&teda_path).unwrap();
    let via_edits = vec![techne_eda_edit::BoardEdit::AddVia {
        at_nm: [50_000_000, 60_000_000],
        diameter_nm: 1_200_000,
        drill_nm: 500_000,
        net: None,
    }];
    let report = techne_eda_edit::teda::apply_edits_to_teda(&mut proj, &via_edits).unwrap();
    assert_eq!(report.applied.len(), 1);
    proj.commit_history("adicionar via", "teste", "2026-12-25T17:06:00Z")
        .unwrap();
    proj.save_atomic(&teda_path).unwrap();

    let after = render_teda_3d(&teda_path, &opts).unwrap();
    assert!(after.meta.source.contains("#source/demo.kicad_pcb"));
    let (w2, h2, pixels2) = decode_png_rgba(&after.png);
    assert_eq!((w2, h2), (240, 180));
    assert!(distinct_pixels(&pixels2) > 8);
    assert!(
        after
            .meta
            .notes
            .iter()
            .any(|n| n.contains("2 edição(ões)") && n.contains("edits/board.json")),
        "notas: {:?}",
        after.meta.notes
    );
    assert_ne!(
        value_only.png, after.png,
        "edição geométrica (via nova) deveria mudar o render 3D"
    );
    assert_eq!(after.meta.png_sha256, sha256_hex(&after.png));
}

#[test]
fn cli_json_humano_teda_e_exit_codes() {
    let bin = env!("CARGO_BIN_EXE_techne-3d");
    let dir = tempfile::tempdir().unwrap();
    let fixture = fixture();
    let fixture_str = fixture.to_str().unwrap();

    let out_json = dir.path().join("sub/top.png");
    let result = Command::new(bin)
        .args([
            "pcb",
            fixture_str,
            "-o",
            out_json.to_str().unwrap(),
            "--width",
            "240",
            "--height",
            "180",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let meta: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(meta["width"], 240);
    assert_eq!(meta["height"], 180);
    assert_eq!(meta["side"], "top");
    assert_eq!(meta["backend"], BACKEND);
    assert_eq!(meta["source"], fixture_str);
    let png_bytes = fs::read(&out_json).unwrap();
    assert_eq!(meta["png_bytes"], png_bytes.len());
    assert_eq!(meta["png_sha256"], sha256_hex(&png_bytes));
    assert_eq!(decode_png_rgba(&png_bytes).0, 240);
    assert_eq!(decode_png_rgba(&png_bytes).1, 180);
    assert_eq!(meta["width"], meta["width"]);

    let out_human = dir.path().join("humano.png");
    let result = Command::new(bin)
        .args([
            "pcb",
            fixture_str,
            "-o",
            out_human.to_str().unwrap(),
            "--width",
            "160",
            "--height",
            "128",
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(stdout.contains("dimensões: 160x128"), "{stdout}");
    assert!(stdout.contains("backend: kelvin-raytrace-3d"), "{stdout}");
    assert!(stdout.contains("sha256"), "{stdout}");
    assert!(stdout.contains("tempos:"), "{stdout}");
    assert!(out_human.is_file());
    let decoded = decode_png_rgba(&fs::read(&out_human).unwrap());
    assert_eq!((decoded.0, decoded.1), (160, 128));

    // .teda pelo CLI
    let teda_path = build_teda(dir.path(), "cli.teda");
    let out_teda = dir.path().join("teda.png");
    let result = Command::new(bin)
        .args([
            "teda",
            teda_path.to_str().unwrap(),
            "-o",
            out_teda.to_str().unwrap(),
            "--width",
            "160",
            "--height",
            "128",
            "--side",
            "bottom",
            "--rotate",
            "25,0,-30",
            "--perspective",
            "--floor",
            "--background",
            "opaque",
            "--no-stackup-colors",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let meta: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(meta["side"], "bottom");
    assert_eq!(meta["quality"], "basic");
    assert_eq!(meta["background"], "opaque");
    assert_eq!(meta["perspective"], true);
    assert_eq!(meta["floor"], true);
    assert_eq!(meta["use_board_stackup_colors"], false);
    assert_eq!(meta["rotate_deg"], serde_json::json!([25.0, 0.0, -30.0]));
    assert!(meta["source"]
        .as_str()
        .unwrap()
        .contains("#source/demo.kicad_pcb"));
    assert_eq!(decode_png_rgba(&fs::read(&out_teda).unwrap()).0, 160);

    // Uso: lado inválido -> exit 2
    let bad = Command::new(bin)
        .args([
            "pcb",
            fixture_str,
            "-o",
            out_json.to_str().unwrap(),
            "--side",
            "diagonal",
        ])
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&bad.stderr).contains("lado desconhecido"));

    // Uso: rotação inválida -> exit 2
    let bad = Command::new(bin)
        .args([
            "pcb",
            fixture_str,
            "-o",
            out_json.to_str().unwrap(),
            "--rotate",
            "1,2",
        ])
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&bad.stderr).contains("rotação"));

    // Uso: largura fora do intervalo -> exit 2
    let bad = Command::new(bin)
        .args([
            "pcb",
            fixture_str,
            "-o",
            out_json.to_str().unwrap(),
            "--width",
            "8",
        ])
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(2));

    // Uso: falta -o -> exit 2
    let bad = Command::new(bin)
        .args(["pcb", fixture_str])
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(2));

    // Uso: sem subcomando -> exit 2
    let bad = Command::new(bin).output().unwrap();
    assert_eq!(bad.status.code(), Some(2));

    // Falha de render/arquivo -> exit 1
    let missing = Command::new(bin)
        .args([
            "pcb",
            "/nao/existe/placa.kicad_pcb",
            "-o",
            out_json.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(1));

    // Ajuda -> exit 0
    let help = Command::new(bin).arg("--help").output().unwrap();
    assert_eq!(help.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&help.stdout).contains("techne-3d pcb"));
}
