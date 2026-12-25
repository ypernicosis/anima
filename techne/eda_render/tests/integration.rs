use std::path::PathBuf;
use techne_render::{
    board_source_rel, decode_png_rgba, png_dimensions, render_pcb_file, render_sch_file,
    render_teda_sch_file, schematic_source_rel, PcbRenderer, PcbScene, RenderBackend, RenderConfig,
    RenderError, RenderPalette, RenderSide, SchRenderConfig, SchTheme,
};
use techne_teda::{sha256_hex, TedaProject};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lm2596-to220-5-buck.kicad_pcb")
}

#[test]
fn renderiza_placa_real_com_metadados_e_png_valido() {
    let cfg = RenderConfig::default().with_size(640, 480);
    let out = render_pcb_file(&fixture(), &cfg).unwrap();
    assert_eq!(png_dimensions(&out.png), Some((640, 480)));
    assert!(out.png.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert!(out.png.len() > 8_000, "png pequeno: {}", out.png.len());
    let m = &out.meta;
    assert_eq!((m.width, m.height), (640, 480));
    assert_eq!(m.palette, "kicad");
    assert_eq!(m.backend, "kelvin-wgpu");
    assert!(m.primitives > 500, "primitivas: {}", m.primitives);
    assert!(m.output_px_per_mm > 1.0);
    let w = m.bounds_max_mm[0] - m.bounds_min_mm[0];
    let h = m.bounds_max_mm[1] - m.bounds_min_mm[1];
    assert!((20.0..200.0).contains(&w), "largura inesperada {w}");
    assert!((20.0..200.0).contains(&h), "altura inesperada {h}");
    assert_eq!(m.png_bytes, out.png.len());
    assert_eq!(m.png_sha256, sha256_hex(&out.png));
    assert!(m.layers.contains(&"F.Cu".to_string()));
    assert!(m.layers.contains(&"Edge.Cuts".to_string()));
    assert!(!m.layers.contains(&"F.Fab".to_string()));
    assert!(m.layers.len() < 40, "camadas demais: {:?}", m.layers);
    assert!(
        !m.layers.iter().any(|l| l.starts_with("In1")),
        "camadas fantasma: {:?}",
        m.layers
    );

    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("sub/placa.png");
    out.save(&path).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), out.png);
}

#[test]
fn render_repetivel_e_variantes_mudam_a_imagem() {
    let mut r = PcbRenderer::new().unwrap();
    let base = RenderConfig::default().with_size(480, 360);
    let a = r.render_pcb(&fixture(), &base).unwrap();
    let b = r.render_pcb(&fixture(), &base).unwrap();
    assert_eq!(a.png, b.png, "render não determinístico");
    assert_eq!(a.meta.png_sha256, b.meta.png_sha256);

    let front = r
        .render_pcb(&fixture(), &base.clone().with_side(RenderSide::Front))
        .unwrap();
    let back = r
        .render_pcb(&fixture(), &base.clone().with_side(RenderSide::Back))
        .unwrap();
    assert_ne!(front.png, back.png);
    assert_ne!(front.meta.layers, back.meta.layers);
    assert_eq!(front.meta.side.as_deref(), Some("front"));
    assert_eq!(back.meta.side.as_deref(), Some("back"));
    assert!(front.meta.layers.contains(&"F.Cu".to_string()));
    assert!(!front.meta.layers.contains(&"B.Cu".to_string()));
    assert!(back.meta.layers.contains(&"B.Cu".to_string()));

    let kelvin = r
        .render_pcb(
            &fixture(),
            &base.clone().with_palette(RenderPalette::Kelvin),
        )
        .unwrap();
    assert_ne!(kelvin.png, a.png);
    assert_eq!(kelvin.meta.palette, "kelvin");

    let edges = r
        .render_pcb(
            &fixture(),
            &base.clone().with_layers(["Edge.Cuts".to_string()]),
        )
        .unwrap();
    assert_eq!(edges.meta.layers, vec!["Edge.Cuts".to_string()]);
    assert_ne!(edges.png, a.png);
    let w_edges = edges.meta.bounds_max_mm[0] - edges.meta.bounds_min_mm[0];
    let w_all = a.meta.bounds_max_mm[0] - a.meta.bounds_min_mm[0];
    assert!(w_edges > 0.0 && w_all > 0.0);

    let flipped = r
        .render_pcb(
            &fixture(),
            &RenderConfig {
                flipped: true,
                ..base.clone()
            },
        )
        .unwrap();
    assert_ne!(flipped.png, a.png);
}

#[test]
fn configuracao_invalida_e_camadas_desconhecidas_dao_erro_claro() {
    let mut r = PcbRenderer::new().unwrap();
    let base = RenderConfig::default().with_size(320, 240);
    let e = r
        .render_pcb(&fixture(), &base.clone().with_layers(["Nao.Existe"]))
        .unwrap_err();
    assert!(matches!(e, RenderError::InvalidConfig(_)), "{e:?}");
    assert!(e.to_string().contains("Nao.Existe"));

    let e = r
        .render_pcb(
            &fixture(),
            &base
                .clone()
                .with_side(RenderSide::Front)
                .with_layers(["B.Cu"]),
        )
        .unwrap_err();
    assert!(matches!(e, RenderError::InvalidConfig(_)), "{e:?}");
    assert!(e.to_string().contains("fora do lado front"));

    let e = r
        .render_pcb(&fixture(), &RenderConfig::default().with_size(8, 8))
        .unwrap_err();
    assert!(matches!(e, RenderError::InvalidConfig(_)), "{e:?}");

    let sem_camadas = RenderConfig {
        exclude_layers: vec!["Edge.Cuts".into()],
        ..base.clone().with_layers(["Edge.Cuts"])
    };
    let e = r.render_pcb(&fixture(), &sem_camadas).unwrap_err();
    assert!(matches!(e, RenderError::InvalidConfig(_)), "{e:?}");
    assert!(e.to_string().contains("nenhuma camada"));

    let excluir_desconhecida = RenderConfig {
        exclude_layers: vec!["*".into()],
        ..base.clone()
    };
    let e = r.render_pcb(&fixture(), &excluir_desconhecida).unwrap_err();
    assert!(matches!(e, RenderError::InvalidConfig(_)), "{e:?}");

    let e = r
        .render_pcb(std::path::Path::new("/nao/existe/placa.kicad_pcb"), &base)
        .unwrap_err();
    assert!(matches!(e, RenderError::Load(_)), "{e:?}");
}

#[test]
fn renderiza_placa_preservada_dentro_de_um_teda() {
    let d = tempfile::tempdir().unwrap();
    let src = fixture();
    let bytes = std::fs::read(&src).unwrap();
    let mut proj = TedaProject::new("demo", "teste");
    let (source, hash) = proj
        .add_source_rel("demo.kicad_pcb", bytes.clone())
        .unwrap();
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
    let teda_path = d.path().join("demo.teda");
    proj.save_atomic(&teda_path).unwrap();

    let loaded = TedaProject::load(&teda_path).unwrap();
    assert_eq!(
        board_source_rel(&loaded).as_deref(),
        Some("source/demo.kicad_pcb")
    );

    let cfg = RenderConfig::default().with_size(400, 300);
    let out = render_pcb_file(&src, &cfg).unwrap();
    let mut r = PcbRenderer::new().unwrap();
    let out_teda = r.render_teda(&teda_path, &cfg).unwrap();
    assert_eq!(png_dimensions(&out_teda.png), Some((400, 300)));
    assert!(out_teda.meta.source.contains("#source/demo.kicad_pcb"));
    assert!(out_teda.meta.backend.contains("teda"));
    assert_eq!(out_teda.meta.png_sha256, sha256_hex(&out_teda.png));
    assert_eq!(out_teda.meta.primitives, out.meta.primitives);
    // mesmo board ⇒ mesmo enquadramento e desenho
    assert_eq!(out_teda.png, out.png);

    // formato de projeto importado: import.files.board.source
    let mut proj2 = TedaProject::new("proj", "teste");
    let (source2, _) = proj2.add_source_rel("proj.kicad_pcb", bytes).unwrap();
    proj2
        .put_json(
            "project.json",
            serde_json::json!({
                "name": "proj",
                "source_format": "kicad_project",
                "import": {"files": {"board": {"source": source2}}}
            }),
        )
        .unwrap();
    assert_eq!(
        board_source_rel(&proj2).as_deref(),
        Some("source/proj.kicad_pcb")
    );

    // .teda sem placa preservada → erro de .teda, não panic
    let vazio = TedaProject::new("vazio", "teste");
    let p_vazio = d.path().join("vazio.teda");
    vazio.save_atomic(&p_vazio).unwrap();
    let e = r.render_teda(&p_vazio, &cfg).unwrap_err();
    assert!(matches!(e, RenderError::Teda(_)), "{e:?}");
}

#[test]
fn render_pcb_bytes_equivale_ao_arquivo() {
    let bytes = std::fs::read(fixture()).unwrap();
    let cfg = RenderConfig::default().with_size(320, 240);
    let mut r = PcbRenderer::new().unwrap();
    let from_file = r.render_pcb(&fixture(), &cfg).unwrap();
    let from_bytes = r.render_pcb_bytes(&bytes, "copia.kicad_pcb", &cfg).unwrap();
    assert_eq!(from_file.png, from_bytes.png);
    assert_ne!(from_file.meta.source, from_bytes.meta.source);
}

#[test]
fn cena_interativa_pan_zoom_fit_redimensiona_e_reconfigura() {
    let cfg = RenderConfig::default().with_size(400, 300);
    let mut scene = PcbScene::open(&fixture(), &cfg).unwrap();
    assert_eq!(scene.size(), (400, 300));
    assert_eq!(scene.layers(), scene.layers());
    assert!(!scene.is_teda());
    let out0 = scene.render().unwrap();
    let ppn0 = scene.camera().pixels_per_nm;
    assert!((out0.meta.output_px_per_mm / 1e6 - ppn0).abs() < 1e-12);
    assert_eq!(png_dimensions(&out0.png), Some((400, 300)));

    // RGBA decodificado confere com o PNG determinístico
    let (img, meta) = scene.render_rgba().unwrap();
    assert_eq!((img.width, img.height), (400, 300));
    assert_eq!(img.pixels.len(), 400 * 300 * 4);
    assert_eq!(meta.png_sha256, out0.meta.png_sha256);
    // pixels não são todos iguais (não é fundo liso)
    let first = &img.pixels[..4];
    assert!(img.pixels.chunks_exact(4).any(|px| px != first));

    // zoom 2x no centro: escala dobra, imagem muda
    scene.zoom_at([200.0, 150.0], 2.0);
    let out_zoom = scene.render().unwrap();
    let ratio = out_zoom.meta.output_px_per_mm / out0.meta.output_px_per_mm;
    assert!((ratio - 2.0).abs() < 1e-6, "razão de zoom {ratio}");
    assert_ne!(out_zoom.png, out0.png);

    // pan muda a imagem sem mudar o zoom
    scene.pan_px(25.0, -10.0);
    let out_pan = scene.render().unwrap();
    assert_ne!(out_pan.png, out_zoom.png);
    assert_eq!(
        out_pan.meta.output_px_per_mm,
        out_zoom.meta.output_px_per_mm
    );

    // fit volta à escala inicial
    scene.fit();
    let out_fit = scene.render().unwrap();
    assert!((out_fit.meta.output_px_per_mm - out0.meta.output_px_per_mm).abs() < 1e-6);
    assert_eq!(out_fit.png, out0.png);

    // redimensionar com refit
    scene.resize(500, 350, true).unwrap();
    assert_eq!(scene.size(), (500, 350));
    let out_resize = scene.render().unwrap();
    assert_eq!((out_resize.meta.width, out_resize.meta.height), (500, 350));
    assert_eq!(png_dimensions(&out_resize.png), Some((500, 350)));

    // reconfigurar camadas/paleta sem recarregar
    let cfg2 = RenderConfig {
        layers: vec!["Edge.Cuts".into()],
        ..cfg
            .clone()
            .with_size(500, 350)
            .with_palette(RenderPalette::Kelvin)
    };
    scene.reconfigure(cfg2).unwrap();
    let out2 = scene.render().unwrap();
    assert_eq!(out2.meta.palette, "kelvin");
    assert_eq!(out2.meta.layers, vec!["Edge.Cuts".to_string()]);
    assert_ne!(out2.png, out_resize.png);

    // zoom absurdo é limitado e não entra em pânico
    scene.zoom_by(1e12);
    assert!(scene.camera().pixels_per_nm.is_finite());
    scene.zoom_by(1e-12);
    assert!(scene.camera().pixels_per_nm.is_finite());
    assert!(matches!(
        scene.resize(8, 8, true),
        Err(RenderError::InvalidConfig(_))
    ));
}

#[test]
fn cena_teda_e_decode_png_rgba() {
    let d = tempfile::tempdir().unwrap();
    let bytes = std::fs::read(fixture()).unwrap();
    let mut proj = TedaProject::new("cena", "teste");
    let (source, hash) = proj.add_source_rel("cena.kicad_pcb", bytes).unwrap();
    proj.put_json(
        "project.json",
        serde_json::json!({
            "source_format": "kicad_pcb",
            "import": {"source": source, "source_sha256": hash}
        }),
    )
    .unwrap();
    let teda = d.path().join("cena.teda");
    proj.save_atomic(&teda).unwrap();

    let cfg = RenderConfig::default().with_size(320, 240);
    let mut scene = PcbScene::open_teda(&teda, &cfg).unwrap();
    assert!(scene.is_teda());
    assert!(scene.source().contains("#source/cena.kicad_pcb"));
    let (img, meta) = scene.render_rgba().unwrap();
    assert_eq!((img.width, img.height), (320, 240));
    assert_eq!(img.pixels.len(), 320 * 240 * 4);
    assert!(meta.backend.contains("teda"));

    let direct = decode_png_rgba(&scene.render().unwrap().png).unwrap();
    assert_eq!(direct, img);
    assert!(decode_png_rgba(b"nao e png").is_err());
    assert!(decode_png_rgba(&[0u8; 30]).is_err());

    match PcbScene::open(std::path::Path::new("/nao/existe.kicad_pcb"), &cfg) {
        Err(RenderError::Load(e)) => assert!(e.contains("nao/existe")),
        Err(e) => panic!("erro inesperado: {e}"),
        Ok(_) => panic!("abriu placa inexistente"),
    }
}

#[test]
fn fallback_cpu_renderiza_placa_e_teda_sem_gpu() {
    let cfg = RenderConfig::default()
        .with_size(480, 360)
        .with_backend(RenderBackend::Cpu);
    let mut r = PcbRenderer::new_cpu();
    assert!(!r.has_gpu());
    let out = r.render_pcb(&fixture(), &cfg).unwrap();
    assert_eq!(png_dimensions(&out.png), Some((480, 360)));
    assert_eq!(out.meta.backend, "cpu-tiny-skia");
    assert!(
        out.meta.primitives > 200,
        "primitivas CPU: {}",
        out.meta.primitives
    );
    assert!(out.meta.output_px_per_mm > 1.0);
    let w = out.meta.bounds_max_mm[0] - out.meta.bounds_min_mm[0];
    let h = out.meta.bounds_max_mm[1] - out.meta.bounds_min_mm[1];
    assert!((20.0..200.0).contains(&w) && (20.0..200.0).contains(&h));
    assert_eq!(out.meta.png_sha256, sha256_hex(&out.png));
    assert_eq!(
        out.meta.layers,
        render_pcb_file(&fixture(), &cfg.clone().with_backend(RenderBackend::Gpu))
            .map(|o| o.meta.layers)
            .unwrap_or(out.meta.layers.clone())
    );

    // Auto com renderizador só-CPU cai para CPU e é determinístico
    let auto = RenderConfig {
        backend: RenderBackend::Auto,
        ..cfg.clone()
    };
    let a = r.render_pcb(&fixture(), &auto).unwrap();
    let b = r.render_pcb(&fixture(), &auto).unwrap();
    assert_eq!(a.png, out.png);
    assert_eq!(b.png, a.png);
    assert_eq!(a.meta.backend, "cpu-tiny-skia");

    // backend gpu pedido num renderizador sem GPU → erro claro
    let e = r
        .render_pcb(&fixture(), &cfg.clone().with_backend(RenderBackend::Gpu))
        .unwrap_err();
    assert!(matches!(e, RenderError::Gpu(_)), "{e:?}");

    // CPU também renderiza placa preservada em .teda
    let d = tempfile::tempdir().unwrap();
    let bytes = std::fs::read(fixture()).unwrap();
    let mut proj = TedaProject::new("cpu", "teste");
    let (source, hash) = proj.add_source_rel("cpu.kicad_pcb", bytes).unwrap();
    proj.put_json(
        "project.json",
        serde_json::json!({
            "source_format": "kicad_pcb",
            "import": {"source": source, "source_sha256": hash}
        }),
    )
    .unwrap();
    let teda = d.path().join("cpu.teda");
    proj.save_atomic(&teda).unwrap();
    let t = r.render_teda(&teda, &cfg).unwrap();
    assert_eq!(t.meta.backend, "cpu-tiny-skia/teda");
    assert_eq!(png_dimensions(&t.png), Some((480, 360)));
    assert_eq!(t.meta.png_sha256, sha256_hex(&t.png));

    // esquemático não tem fallback CPU: erro de GPU, não pânico
    let sch_cfg = SchRenderConfig::default().with_size(400, 300);
    let e = r
        .render_sch(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../eda_kicad/tests/fixtures/llc-converter.kicad_sch"),
            &sch_cfg,
        )
        .unwrap_err();
    assert!(matches!(e, RenderError::Gpu(_)), "{e:?}");
    assert!(e.to_string().contains("wgpu"));
}

#[test]
fn cpu_e_gpu_concordam_em_camadas_e_limites() {
    let gpu_cfg = RenderConfig::default().with_size(400, 300);
    let mut gpu = PcbRenderer::new_gpu().unwrap();
    let g = gpu.render_pcb(&fixture(), &gpu_cfg).unwrap();
    assert_eq!(g.meta.backend, "kelvin-wgpu");
    let cpu_cfg = RenderConfig {
        backend: RenderBackend::Cpu,
        ..gpu_cfg
    };
    let c = gpu.render_pcb(&fixture(), &cpu_cfg).unwrap();
    assert_eq!(c.meta.backend, "cpu-tiny-skia");
    assert_eq!(g.meta.layers, c.meta.layers);
    for i in 0..2 {
        assert!((g.meta.bounds_min_mm[i] - c.meta.bounds_min_mm[i]).abs() < 0.05);
        assert!((g.meta.bounds_max_mm[i] - c.meta.bounds_max_mm[i]).abs() < 0.05);
    }
    assert!((g.meta.output_px_per_mm - c.meta.output_px_per_mm).abs() < 0.05);
    assert_eq!(png_dimensions(&c.png), Some((400, 300)));
    assert_ne!(
        g.png, c.png,
        "rasterizações diferentes devem gerar bytes diferentes"
    );
}

#[test]
fn renderiza_esquematico_e_folhas_com_tema() {
    let sch = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../eda_kicad/tests/fixtures/llc-converter.kicad_sch");
    let cfg = SchRenderConfig::default().with_size(1000, 800);
    let a = render_sch_file(&sch, &cfg).unwrap();
    assert_eq!(png_dimensions(&a.png), Some((1000, 800)));
    let m = &a.meta;
    assert_eq!(m.page_number, "1");
    assert_eq!(m.sheet_file.as_deref(), Some("llc-converter.kicad_sch"));
    assert_eq!(m.sheet_path, "/");
    assert!((m.page_mm[0] - 297.0).abs() < 2.0 && (m.page_mm[1] - 210.0).abs() < 2.0);
    assert!(m.primitives > 5_000, "primitivas: {}", m.primitives);
    assert_eq!(m.backend, "kelvin-wgpu/sch");
    assert_eq!(m.theme, "kicad");
    assert_eq!(m.png_sha256, sha256_hex(&a.png));
    assert!(!m.sheets.is_empty());
    assert!(m.output_px_per_mm > 1.0);

    let b = render_sch_file(&sch, &cfg).unwrap();
    assert_eq!(a.png, b.png, "render de esquemático não determinístico");

    // tema kelvin escuro muda a imagem
    let dark = render_sch_file(&sch, &cfg.clone().with_theme(SchTheme::KelvinDark)).unwrap();
    assert_eq!(dark.meta.theme, "kelvin");
    assert_ne!(dark.png, a.png);

    // folha inexistente → erro de configuração com lista
    let e = render_sch_file(&sch, &cfg.clone().with_sheet("Nao Existe")).unwrap_err();
    assert!(matches!(e, RenderError::InvalidConfig(_)), "{e:?}");
    assert!(e.to_string().contains("páginas"));
    assert!(SchTheme::parse("kelvin-light").is_ok());
    assert!(SchTheme::parse("nada").is_err());

    // seleção por página em um esquema com hierarquia real do OpenPE não é
    // possível na fixture isolada; validamos a lista de folhas e o caminho de erro.
    assert!(m.sheet_count >= 1);
}

#[test]
fn renderiza_esquematico_preservado_em_teda_e_escolhe_raiz() {
    let d = tempfile::tempdir().unwrap();
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../eda_kicad/tests/fixtures/llc-converter.kicad_sch");
    let bytes = std::fs::read(&src).unwrap();
    let mut proj = TedaProject::new("sch", "teste");
    let (source, hash) = proj
        .add_source_rel("llc-converter.kicad_sch", bytes.clone())
        .unwrap();
    proj.put_json(
        "project.json",
        serde_json::json!({
            "source_format": "kicad_sch",
            "import": {"source": source, "source_sha256": hash}
        }),
    )
    .unwrap();
    let teda = d.path().join("sch.teda");
    proj.save_atomic(&teda).unwrap();
    assert_eq!(
        schematic_source_rel(&TedaProject::load(&teda).unwrap()).as_deref(),
        Some("source/llc-converter.kicad_sch")
    );

    let cfg = SchRenderConfig::default().with_size(800, 600);
    let direct = render_sch_file(&src, &cfg).unwrap();
    let out = render_teda_sch_file(&teda, &cfg).unwrap();
    assert_eq!(png_dimensions(&out.png), Some((800, 600)));
    assert!(out.meta.source.contains("#source/llc-converter.kicad_sch"));
    assert_eq!(out.meta.backend, "kelvin-wgpu/sch/teda");
    assert_eq!(out.meta.page_number, "1");
    assert_eq!(
        out.png, direct.png,
        "esquemático do .teda deve ser idêntico ao arquivo direto"
    );

    // projeto importado: prefere o doc schematic.json em import.files.schematics
    let mut proj2 = TedaProject::new("multi", "teste");
    let (a, _) = proj2.add_source_rel("a.kicad_sch", b"a".to_vec()).unwrap();
    let (b, _) = proj2.add_source_rel("b.kicad_sch", bytes).unwrap();
    proj2
        .put_json(
            "project.json",
            serde_json::json!({
                "source_format": "kicad_project",
                "import": {"files": {"schematics": {
                    "a.kicad_sch": {"source": a, "doc": "sheets/a.json"},
                    "b.kicad_sch": {"source": b, "doc": "schematic.json"}
                }}}
            }),
        )
        .unwrap();
    assert_eq!(
        schematic_source_rel(&proj2).as_deref(),
        Some("source/b.kicad_sch")
    );
    let vazio = TedaProject::new("vazio", "teste");
    assert_eq!(schematic_source_rel(&vazio), None);
}

#[test]
fn render_teda_reflete_edicoes_tipadas_em_gpu_e_cpu() {
    let d = tempfile::tempdir().unwrap();
    let bytes = std::fs::read(fixture()).unwrap();
    let mut proj = TedaProject::new("editavel", "teste");
    let (source, hash) = proj.add_source_rel("editavel.kicad_pcb", bytes).unwrap();
    proj.put_json(
        "project.json",
        serde_json::json!({
            "source_format": "kicad_pcb",
            "import": {"source": source, "source_sha256": hash}
        }),
    )
    .unwrap();
    proj.commit_history("import", "teste", "2026-12-25T17:00:00Z")
        .unwrap();
    let teda = d.path().join("editavel.teda");
    proj.save_atomic(&teda).unwrap();

    let cfg_gpu = RenderConfig::default()
        .with_size(480, 360)
        .with_backend(RenderBackend::Gpu);
    let cfg_cpu = RenderConfig {
        backend: RenderBackend::Cpu,
        ..cfg_gpu.clone()
    };
    let mut r = PcbRenderer::new_gpu().unwrap();
    let antes_gpu = r.render_teda(&teda, &cfg_gpu).unwrap();
    let antes_cpu = r.render_teda(&teda, &cfg_cpu).unwrap();

    // aplica edições no .teda: valor visível + via nova
    let mut proj = TedaProject::load(&teda).unwrap();
    let edits = vec![
        techne_eda_edit::BoardEdit::SetFootprintValue {
            reference: "R1".into(),
            value: "VALOR-NOVO".into(),
        },
        techne_eda_edit::BoardEdit::AddVia {
            at_nm: [30_000_000, 30_000_000],
            diameter_nm: 800_000,
            drill_nm: 300_000,
            net: None,
        },
    ];
    let rep = techne_eda_edit::teda::apply_edits_to_teda(&mut proj, &edits).unwrap();
    assert_eq!(rep.applied.len(), 2);
    proj.commit_history("editar", "teste", "2026-12-25T17:05:00Z")
        .unwrap();
    proj.save_atomic(&teda).unwrap();

    let depois_gpu = r.render_teda(&teda, &cfg_gpu).unwrap();
    let depois_cpu = r.render_teda(&teda, &cfg_cpu).unwrap();
    assert_ne!(
        depois_gpu.png, antes_gpu.png,
        "edição não apareceu no render GPU"
    );
    assert_ne!(
        depois_cpu.png, antes_cpu.png,
        "edição não apareceu no render CPU"
    );
    assert_eq!(depois_gpu.meta.layers, antes_gpu.meta.layers);
    assert_eq!(depois_gpu.meta.source, antes_gpu.meta.source);
    assert_eq!(png_dimensions(&depois_gpu.png), Some((480, 360)));
    assert_eq!(png_dimensions(&depois_cpu.png), Some((480, 360)));

    // o render do .teda editado é idêntico ao do texto atual materializado
    let proj = TedaProject::load(&teda).unwrap();
    let (texto, _) = techne_eda_edit::teda::current_teda_board_text(&proj).unwrap();
    assert!(texto.contains("VALOR-NOVO"));
    let pcb_dir = tempfile::tempdir().unwrap();
    let pcb = pcb_dir.path().join("atual.kicad_pcb");
    std::fs::write(&pcb, &texto).unwrap();
    let direto_gpu = r.render_pcb(&pcb, &cfg_gpu).unwrap();
    let direto_cpu = r.render_pcb(&pcb, &cfg_cpu).unwrap();
    assert_eq!(depois_gpu.png, direto_gpu.png);
    assert_eq!(depois_cpu.png, direto_cpu.png);
}

#[test]
fn cena_abre_placa_de_bytes_em_memoria() {
    let bytes = std::fs::read(fixture()).unwrap();
    let cfg = RenderConfig::default().with_size(360, 280);
    let direct = PcbScene::open(&fixture(), &cfg).unwrap();
    let mut from_bytes = PcbScene::open_bytes(&bytes, "exportada.kicad_pcb", &cfg).unwrap();
    let (img, meta) = from_bytes.render_rgba().unwrap();
    assert_eq!((img.width, img.height), (360, 280));
    assert_eq!(img.pixels.len(), 360 * 280 * 4);
    assert!(meta.source.starts_with("memoria:exportada.kicad_pcb"));
    assert!(meta.backend.contains("bytes"));
    assert!(meta.primitives > 500);
    assert!(!from_bytes.is_teda());
    // mesmo board ⇒ mesmos limites e mesmas camadas
    assert_eq!(from_bytes.layers(), direct.layers());
    assert_eq!(from_bytes.bounds_nm(), direct.bounds_nm());
    // bytes inválidos dão erro de carga, sem pânico
    match PcbScene::open_bytes(b"isto nao e kicad", "ruim.kicad_pcb", &cfg) {
        Err(RenderError::Load(_)) => {}
        Err(e) => panic!("erro inesperado: {e}"),
        Ok(_) => panic!("abriu placa inválida"),
    }
}
