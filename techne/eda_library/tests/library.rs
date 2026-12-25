mod common;

use common::{assert_valid_png, fixture};
use std::fs;
use std::path::PathBuf;
use techne_eda_library::{
    render_footprint_file, render_symbol_file, render_teda_footprint, render_teda_symbol,
    FootprintRenderOptions, LibPalette, LibRenderError, LibraryKind, SymbolRenderOptions,
    SymbolTheme,
};
use techne_teda::{sha256_hex, TedaProject};

fn fp_opts(width: u32, height: u32, palette: LibPalette) -> FootprintRenderOptions {
    FootprintRenderOptions {
        width,
        height,
        palette,
    }
}

fn sym_opts(width: u32, height: u32, theme: SymbolTheme) -> SymbolRenderOptions {
    SymbolRenderOptions {
        width,
        height,
        theme,
        ..SymbolRenderOptions::default()
    }
}

fn teda_project(dir: &std::path::Path, with_libs: bool) -> PathBuf {
    let mut proj = TedaProject::new("projeto-teste", "techne_eda_library tests");
    if with_libs {
        let fp = fs::read(fixture("sample.kicad_mod")).unwrap();
        proj.add_source_rel("footprints/proj.pretty/R_0603.kicad_mod", fp)
            .unwrap();
        let sym = fs::read(fixture("sample.kicad_sym")).unwrap();
        proj.add_source_rel("symbols/proj.kicad_sym", sym).unwrap();
        let mut doc = proj.documents["project.json"].clone();
        doc.as_object_mut()
            .unwrap()
            .insert("source_format".into(), "kicad".into());
        proj.put_json("project.json", doc).unwrap();
    }
    let path = dir.join("projeto.teda");
    proj.save_atomic(&path).unwrap();
    path
}

#[test]
fn defaults_e_parse_de_enums() {
    let fp = FootprintRenderOptions::default();
    assert_eq!((fp.width, fp.height), (800, 800));
    assert_eq!(fp.palette, LibPalette::Kicad);
    assert_eq!(fp.palette.name(), "kicad");
    assert_eq!(
        LibPalette::parse("classic").unwrap(),
        LibPalette::KicadClassic
    );
    assert_eq!(
        LibPalette::parse("kicad-classic").unwrap().name(),
        "kicad-classic"
    );
    assert_eq!(LibPalette::parse("KELVIN").unwrap(), LibPalette::Kelvin);
    assert_eq!(LibPalette::parse("porcelain").unwrap().name(), "porcelain");
    assert!(matches!(
        LibPalette::parse("nope"),
        Err(LibRenderError::InvalidArgument(_))
    ));

    let sym = SymbolRenderOptions::default();
    assert_eq!((sym.width, sym.height), (800, 800));
    assert_eq!(sym.symbol, None);
    assert_eq!((sym.unit, sym.body_style), (1, 1));
    assert_eq!(sym.theme, SymbolTheme::Kicad);
    assert_eq!(
        SymbolTheme::parse("kelvin").unwrap(),
        SymbolTheme::KelvinDark
    );
    assert_eq!(SymbolTheme::parse("kelvin-dark").unwrap().name(), "kelvin");
    assert_eq!(
        SymbolTheme::parse("kelvin-light").unwrap(),
        SymbolTheme::KelvinLight
    );
    assert_eq!(
        SymbolTheme::parse("porcelain").unwrap().name(),
        "kelvin-light"
    );
    assert!(matches!(
        SymbolTheme::parse("solarizado"),
        Err(LibRenderError::InvalidArgument(_))
    ));

    assert_eq!(
        LibraryKind::parse("footprint").unwrap(),
        LibraryKind::Footprint
    );
    assert_eq!(LibraryKind::parse("symbol").unwrap().name(), "symbol");
    assert!(matches!(
        LibraryKind::parse("placa"),
        Err(LibRenderError::InvalidArgument(_))
    ));
}

#[test]
fn renderiza_pegada_com_png_valido_e_meta() {
    let opts = fp_opts(256, 256, LibPalette::Kicad);
    let out = render_footprint_file(&fixture("sample.kicad_mod"), &opts).unwrap();
    assert_valid_png(&out.png, 256, 256);
    let m = &out.meta;
    assert_eq!(m.source, fixture("sample.kicad_mod").display().to_string());
    assert_eq!((m.width, m.height), (256, 256));
    assert_eq!(m.footprint.as_deref(), Some("R_0603_1608Metric_DNP_R4"));
    assert_eq!(m.pads, 2);
    assert!(m.drawings >= 10, "desenhos: {}", m.drawings);
    assert_eq!(m.palette, LibPalette::Kicad);
    assert_eq!(m.backend, "kelvin-wgpu/library");
    assert!(m.primitives > 0, "sem primitivas");
    assert!(m.elapsed_ms >= 0.0 && m.elapsed_ms.is_finite());
    assert_eq!(m.png_bytes, out.png.len());
    assert_eq!(m.png_sha256, sha256_hex(&out.png));
    assert!(m.warnings.is_empty(), "avisos: {:?}", m.warnings);
}

#[test]
fn renderiza_simbolo_com_png_valido_e_meta() {
    let opts = sym_opts(256, 256, SymbolTheme::Kicad);
    let out = render_symbol_file(&fixture("sample.kicad_sym"), &opts).unwrap();
    assert_valid_png(&out.png, 256, 256);
    let m = &out.meta;
    assert_eq!(m.symbols, vec!["Reference_lm25017_wson8_flybuck"]);
    assert_eq!(m.symbol, "Reference_lm25017_wson8_flybuck");
    assert_eq!((m.unit, m.body_style, m.unit_count), (1, 1, 1));
    assert_eq!(m.pins, 9, "pinos do LM25017");
    assert!(m.drawings >= 1, "desenhos: {}", m.drawings);
    assert_eq!(m.theme, SymbolTheme::Kicad);
    assert_eq!(m.backend, "kelvin-wgpu/library");
    assert!(m.primitives > 0);
    assert_eq!(m.png_bytes, out.png.len());
    assert_eq!(m.png_sha256, sha256_hex(&out.png));
    assert!(m.warnings.is_empty(), "avisos: {:?}", m.warnings);

    let explicit = render_symbol_file(
        &fixture("sample.kicad_sym"),
        &SymbolRenderOptions {
            symbol: Some("Reference_lm25017_wson8_flybuck".into()),
            ..opts.clone()
        },
    )
    .unwrap();
    assert_eq!(explicit.meta.symbol, "Reference_lm25017_wson8_flybuck");
    assert_eq!(explicit.png, out.png);
}

#[test]
fn determinismo_de_pegada_e_simbolo() {
    let fopts = fp_opts(160, 160, LibPalette::Kicad);
    let a = render_footprint_file(&fixture("sample.kicad_mod"), &fopts).unwrap();
    let b = render_footprint_file(&fixture("sample.kicad_mod"), &fopts).unwrap();
    assert_eq!(a.png, b.png, "render de pegada não determinístico");
    assert_eq!(a.meta.png_sha256, b.meta.png_sha256);

    let sopts = sym_opts(160, 160, SymbolTheme::Kicad);
    let c = render_symbol_file(&fixture("sample.kicad_sym"), &sopts).unwrap();
    let d = render_symbol_file(&fixture("sample.kicad_sym"), &sopts).unwrap();
    assert_eq!(c.png, d.png, "render de símbolo não determinístico");
    assert_eq!(c.meta.png_sha256, d.meta.png_sha256);
}

#[test]
fn paletas_mudam_os_bytes_da_pegada() {
    let base = render_footprint_file(
        &fixture("sample.kicad_mod"),
        &fp_opts(192, 192, LibPalette::Kicad),
    )
    .unwrap();
    let kelvin = render_footprint_file(
        &fixture("sample.kicad_mod"),
        &fp_opts(192, 192, LibPalette::Kelvin),
    )
    .unwrap();
    let porcelain = render_footprint_file(
        &fixture("sample.kicad_mod"),
        &fp_opts(192, 192, LibPalette::Porcelain),
    )
    .unwrap();
    let classic = render_footprint_file(
        &fixture("sample.kicad_mod"),
        &fp_opts(192, 192, LibPalette::KicadClassic),
    )
    .unwrap();
    assert_ne!(base.png, kelvin.png);
    assert_ne!(base.png, porcelain.png);
    assert_ne!(base.png, classic.png);
    assert_ne!(kelvin.png, porcelain.png);
    assert_eq!(kelvin.meta.palette.name(), "kelvin");
    assert_eq!(porcelain.meta.palette.name(), "porcelain");
    assert_eq!(classic.meta.palette.name(), "kicad-classic");
    for out in [&base, &kelvin, &porcelain, &classic] {
        assert_valid_png(&out.png, 192, 192);
    }
}

#[test]
fn temas_mudam_os_bytes_do_simbolo() {
    let base = render_symbol_file(
        &fixture("sample.kicad_sym"),
        &sym_opts(192, 192, SymbolTheme::Kicad),
    )
    .unwrap();
    let dark = render_symbol_file(
        &fixture("sample.kicad_sym"),
        &sym_opts(192, 192, SymbolTheme::KelvinDark),
    )
    .unwrap();
    let light = render_symbol_file(
        &fixture("sample.kicad_sym"),
        &sym_opts(192, 192, SymbolTheme::KelvinLight),
    )
    .unwrap();
    assert_ne!(base.png, dark.png);
    assert_ne!(base.png, light.png);
    assert_ne!(dark.png, light.png);
    assert_eq!(dark.meta.theme.name(), "kelvin");
    assert_eq!(light.meta.theme.name(), "kelvin-light");
}

#[test]
fn selecao_de_simbolo_unidade_e_estilo_de_corpo() {
    let path = fixture("multi.kicad_sym");
    let base = sym_opts(160, 160, SymbolTheme::Kicad);
    let alpha = render_symbol_file(&path, &base).unwrap();
    assert_eq!(
        alpha.meta.symbols,
        vec!["Alpha", "Dual", "Empty"],
        "lista de símbolos disponíveis"
    );
    assert_eq!(alpha.meta.symbol, "Alpha");
    assert_eq!(alpha.meta.pins, 2);

    let dual = render_symbol_file(
        &path,
        &SymbolRenderOptions {
            symbol: Some("Dual".into()),
            ..base.clone()
        },
    )
    .unwrap();
    assert_eq!(dual.meta.symbol, "Dual");
    assert_eq!(dual.meta.unit_count, 2);
    assert_eq!(dual.meta.pins, 2, "unidade 1 do Dual tem 2 pinos");
    assert_ne!(dual.png, alpha.png);

    let unit2 = render_symbol_file(
        &path,
        &SymbolRenderOptions {
            symbol: Some("Dual".into()),
            unit: 2,
            ..base.clone()
        },
    )
    .unwrap();
    assert_eq!(unit2.meta.unit, 2);
    assert_eq!(unit2.meta.pins, 2);
    assert_ne!(
        unit2.png, dual.png,
        "unidade 2 deveria diferir da unidade 1"
    );

    let demorgan = render_symbol_file(
        &path,
        &SymbolRenderOptions {
            symbol: Some("Dual".into()),
            body_style: 2,
            ..base.clone()
        },
    )
    .unwrap();
    assert_eq!(demorgan.meta.body_style, 2);
    assert_eq!(demorgan.meta.pins, 0, "estilo 2 só tem a polilinha");
    assert_ne!(
        demorgan.png, dual.png,
        "De Morgan deveria diferir do normal"
    );

    let tema = render_symbol_file(
        &path,
        &SymbolRenderOptions {
            symbol: Some("Dual".into()),
            theme: SymbolTheme::KelvinDark,
            ..base.clone()
        },
    )
    .unwrap();
    assert_eq!(tema.meta.theme, SymbolTheme::KelvinDark);
    assert_ne!(tema.png, dual.png);

    let e = render_symbol_file(
        &path,
        &SymbolRenderOptions {
            symbol: Some("Empty".into()),
            ..base.clone()
        },
    )
    .unwrap_err();
    assert!(matches!(e, LibRenderError::Render(_)), "{e:?}");
}

#[test]
fn simbolo_inexistente_lista_disponiveis() {
    let err = render_symbol_file(
        &fixture("sample.kicad_sym"),
        &SymbolRenderOptions {
            symbol: Some("NaoExiste".into()),
            ..sym_opts(128, 128, SymbolTheme::Kicad)
        },
    )
    .unwrap_err();
    assert!(matches!(err, LibRenderError::NotFound(_)), "{err:?}");
    let msg = err.to_string();
    assert!(msg.contains("NaoExiste"), "{msg}");
    assert!(msg.contains("Reference_lm25017_wson8_flybuck"), "{msg}");

    let err_multi = render_symbol_file(
        &fixture("multi.kicad_sym"),
        &SymbolRenderOptions {
            symbol: Some("NaoExiste".into()),
            ..sym_opts(128, 128, SymbolTheme::Kicad)
        },
    )
    .unwrap_err();
    let msg = err_multi.to_string();
    assert!(
        msg.contains("Alpha") && msg.contains("Dual") && msg.contains("Empty"),
        "{msg}"
    );
}

#[test]
fn arquivos_invalidos_ou_inexistentes() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("nao-existe.kicad_mod");
    let err = render_footprint_file(&missing, &fp_opts(64, 64, LibPalette::Kicad)).unwrap_err();
    assert!(matches!(err, LibRenderError::Io(_)), "{err:?}");

    let missing_sym = dir.path().join("nao-existe.kicad_sym");
    let err = render_symbol_file(&missing_sym, &sym_opts(64, 64, SymbolTheme::Kicad)).unwrap_err();
    assert!(matches!(err, LibRenderError::Io(_)), "{err:?}");

    let bad_fp = dir.path().join("ruim.kicad_mod");
    fs::write(&bad_fp, "(isto nao e uma pegada").unwrap();
    let err = render_footprint_file(&bad_fp, &fp_opts(64, 64, LibPalette::Kicad)).unwrap_err();
    assert!(matches!(err, LibRenderError::Parse(_)), "{err:?}");

    let bad_sym = dir.path().join("ruim.kicad_sym");
    fs::write(&bad_sym, "(kicad_symbol_lib (version 20251024) (symbol").unwrap();
    let err = render_symbol_file(&bad_sym, &sym_opts(64, 64, SymbolTheme::Kicad)).unwrap_err();
    assert!(matches!(err, LibRenderError::Parse(_)), "{err:?}");

    let wrong_root = dir.path().join("raiz-errada.kicad_sym");
    fs::write(&wrong_root, "(footprint \"X\" (layer \"F.Cu\"))").unwrap();
    let err = render_symbol_file(&wrong_root, &sym_opts(64, 64, SymbolTheme::Kicad)).unwrap_err();
    assert!(matches!(err, LibRenderError::Parse(_)), "{err:?}");
}

#[test]
fn simulacao_sem_geometria_devolve_erro_render() {
    let err = render_symbol_file(
        &fixture("multi.kicad_sym"),
        &SymbolRenderOptions {
            symbol: Some("Empty".into()),
            ..sym_opts(96, 96, SymbolTheme::Kicad)
        },
    )
    .unwrap_err();
    assert!(matches!(err, LibRenderError::Render(_)), "{err:?}");
    assert!(err.to_string().contains("não desenha nada"), "{err}");
}

#[test]
fn opcoes_invalidas_sao_rejeitadas() {
    let path = fixture("sample.kicad_mod");
    for (w, h) in [(15u32, 64u32), (64, 15), (8193, 64), (64, 8193), (0, 0)] {
        let err = render_footprint_file(&path, &fp_opts(w, h, LibPalette::Kicad)).unwrap_err();
        assert!(
            matches!(err, LibRenderError::InvalidArgument(_)),
            "{w}x{h}: {err:?}"
        );
        assert!(err.to_string().contains("intervalo"), "{err}");
    }
    let sym_path = fixture("sample.kicad_sym");
    let base = sym_opts(64, 64, SymbolTheme::Kicad);
    let err = render_symbol_file(
        &sym_path,
        &SymbolRenderOptions {
            unit: -1,
            ..base.clone()
        },
    )
    .unwrap_err();
    assert!(matches!(err, LibRenderError::InvalidArgument(_)), "{err:?}");
    let err = render_symbol_file(
        &sym_path,
        &SymbolRenderOptions {
            body_style: 0,
            ..base.clone()
        },
    )
    .unwrap_err();
    assert!(matches!(err, LibRenderError::InvalidArgument(_)), "{err:?}");
    let err = render_symbol_file(
        &sym_path,
        &SymbolRenderOptions {
            body_style: -2,
            ..base.clone()
        },
    )
    .unwrap_err();
    assert!(matches!(err, LibRenderError::InvalidArgument(_)), "{err:?}");
    let err = render_symbol_file(
        &fixture("multi.kicad_sym"),
        &SymbolRenderOptions {
            symbol: Some("Dual".into()),
            unit: 3,
            ..base
        },
    )
    .unwrap_err();
    assert!(matches!(err, LibRenderError::InvalidArgument(_)), "{err:?}");
}

#[test]
fn teda_renderiza_bibliotecas_preservadas() {
    let dir = tempfile::tempdir().unwrap();
    let teda = teda_project(dir.path(), true);
    let fopts = fp_opts(160, 160, LibPalette::Kelvin);

    let quick = render_footprint_file(&fixture("sample.kicad_mod"), &fopts).unwrap();
    let a = render_teda_footprint(&teda, None, &fopts).unwrap();
    assert_valid_png(&a.png, 160, 160);
    assert_eq!(
        a.meta.source,
        format!(
            "{}#source/footprints/proj.pretty/R_0603.kicad_mod",
            teda.display()
        )
    );
    assert_eq!(a.meta.backend, "kelvin-wgpu/library/teda");
    assert_eq!(
        a.meta.footprint.as_deref(),
        Some("R_0603_1608Metric_DNP_R4")
    );
    assert_eq!(a.meta.pads, 2);
    assert!(a.meta.warnings.is_empty(), "{:?}", a.meta.warnings);
    assert_eq!(
        a.png, quick.png,
        "teda e arquivo direto devem renderizar igual"
    );

    let by_file = render_teda_footprint(&teda, Some("R_0603.kicad_mod"), &fopts).unwrap();
    assert_eq!(by_file.png, a.png);
    let by_path = render_teda_footprint(
        &teda,
        Some("source/footprints/proj.pretty/R_0603.kicad_mod"),
        &fopts,
    )
    .unwrap();
    assert_eq!(by_path.png, a.png);
    let by_stem = render_teda_footprint(&teda, Some("R_0603"), &fopts).unwrap();
    assert_eq!(by_stem.png, a.png);
    let by_lib_item = render_teda_footprint(&teda, Some("proj:R_0603"), &fopts).unwrap();
    assert_eq!(by_lib_item.png, a.png);

    let not_found = render_teda_footprint(&teda, Some("OutraPegada"), &fopts).unwrap_err();
    assert!(
        matches!(not_found, LibRenderError::NotFound(_)),
        "{not_found:?}"
    );
    let msg = not_found.to_string();
    assert!(msg.contains("R_0603.kicad_mod"), "{msg}");

    let sopts = sym_opts(160, 160, SymbolTheme::KelvinDark);
    let sym_direct = render_symbol_file(&fixture("sample.kicad_sym"), &sopts).unwrap();
    let b = render_teda_symbol(&teda, None, &sopts).unwrap();
    assert_valid_png(&b.png, 160, 160);
    assert_eq!(
        b.meta.source,
        format!("{}#source/symbols/proj.kicad_sym", teda.display())
    );
    assert_eq!(b.meta.backend, "kelvin-wgpu/library/teda");
    assert_eq!(b.meta.symbol, "Reference_lm25017_wson8_flybuck");
    assert_eq!(b.meta.pins, 9);
    assert_eq!(b.meta.theme, SymbolTheme::KelvinDark);
    assert_eq!(b.png, sym_direct.png);

    let by_file = render_teda_symbol(&teda, Some("proj.kicad_sym"), &sopts).unwrap();
    assert_eq!(by_file.png, b.png);
    let by_lib_item =
        render_teda_symbol(&teda, Some("proj:Reference_lm25017_wson8_flybuck"), &sopts).unwrap();
    assert_eq!(by_lib_item.png, b.png);
    let by_symbol_name =
        render_teda_symbol(&teda, Some("Reference_lm25017_wson8_flybuck"), &sopts).unwrap();
    assert_eq!(by_symbol_name.png, b.png);
    let by_symbol_only = render_teda_symbol(
        &teda,
        Some("proj.kicad_sym"),
        &SymbolRenderOptions {
            symbol: Some("Reference_lm25017_wson8_flybuck".into()),
            ..sopts.clone()
        },
    )
    .unwrap();
    assert_eq!(by_symbol_only.png, b.png);

    let not_found = render_teda_symbol(&teda, Some("Nada"), &sopts).unwrap_err();
    assert!(
        matches!(not_found, LibRenderError::NotFound(_)),
        "{not_found:?}"
    );
    let msg = not_found.to_string();
    assert!(msg.contains("proj.kicad_sym"), "{msg}");
    assert!(msg.contains("Reference_lm25017_wson8_flybuck"), "{msg}");
}

#[test]
fn teda_multiplas_bibliotecas_e_erro_sem_biblioteca() {
    let dir = tempfile::tempdir().unwrap();
    let teda = teda_project(dir.path(), true);
    let mut proj = TedaProject::load(&teda).unwrap();
    let multi = fs::read(fixture("multi.kicad_sym")).unwrap();
    proj.add_source_rel("symbols/outra.kicad_sym", multi)
        .unwrap();
    proj.put_json("project.json", proj.documents["project.json"].clone())
        .unwrap();
    let teda_multi = dir.path().join("projeto-multi.teda");
    proj.save_atomic(&teda_multi).unwrap();

    let sopts = sym_opts(128, 128, SymbolTheme::Kicad);
    let first = render_teda_symbol(&teda_multi, None, &sopts).unwrap();
    assert_eq!(
        first.meta.source,
        format!("{}#source/symbols/outra.kicad_sym", teda_multi.display())
    );
    assert_eq!(first.meta.symbol, "Alpha");
    assert_eq!(first.meta.warnings.len(), 1, "{:?}", first.meta.warnings);
    assert!(first.meta.warnings[0].contains("outra.kicad_sym"));

    let by_nick = render_teda_symbol(
        &teda_multi,
        Some("outra:Dual"),
        &SymbolRenderOptions {
            symbol: None,
            unit: 1,
            ..sopts.clone()
        },
    )
    .unwrap();
    assert_eq!(by_nick.meta.symbol, "Dual");
    assert_eq!(
        by_nick.meta.source,
        format!("{}#source/symbols/outra.kicad_sym", teda_multi.display())
    );
    assert!(
        by_nick.meta.warnings.is_empty(),
        "{:?}",
        by_nick.meta.warnings
    );

    let by_symbol = render_teda_symbol(&teda_multi, Some("Dual"), &sopts).unwrap();
    assert_eq!(by_symbol.meta.symbol, "Dual");

    let missing_sym = render_teda_symbol(&teda_multi, Some("proj:kicad"), &sopts).unwrap_err();
    assert!(
        matches!(missing_sym, LibRenderError::NotFound(_)),
        "{missing_sym:?}"
    );

    let empty_teda = teda_project(dir.path(), false);
    let err =
        render_teda_footprint(&empty_teda, None, &fp_opts(64, 64, LibPalette::Kicad)).unwrap_err();
    assert!(matches!(err, LibRenderError::NotFound(_)), "{err:?}");
    assert!(err.to_string().contains(".kicad_mod"), "{err}");
    let err =
        render_teda_symbol(&empty_teda, None, &sym_opts(64, 64, SymbolTheme::Kicad)).unwrap_err();
    assert!(matches!(err, LibRenderError::NotFound(_)), "{err:?}");
    assert!(err.to_string().contains(".kicad_sym"), "{err}");

    // Um .teda que não é zip/valido dá erro de parse, não panic.
    let garbage = dir.path().join("lixo.teda");
    fs::write(&garbage, b"nao e um zip").unwrap();
    let err =
        render_teda_footprint(&garbage, None, &fp_opts(64, 64, LibPalette::Kicad)).unwrap_err();
    assert!(matches!(err, LibRenderError::Parse(_)), "{err:?}");
}
