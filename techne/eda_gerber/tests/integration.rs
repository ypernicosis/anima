use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use techne_eda_fab::{export_pcb_fab, FabOptions};
use techne_eda_gerber::{
    inspect_gerber_files, inspect_gerber_input, inspect_gerber_inputs, render_gerber_files,
    render_gerber_input, render_gerber_inputs, GerberError, GerberFormat, GerberInspectReport,
    GerberMeta, GerberRenderOptions, GerberTheme, GERBER_BACKEND, GERBER_SCHEMA,
};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lm2596-to220-5-buck.kicad_pcb")
}

fn make_fab_pack() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let out = temp.path().join("fab");
    let zip = temp.path().join("fab.zip");
    let mut opts = FabOptions::default();
    opts.zip_path = Some(zip.clone());
    let report = export_pcb_fab(&fixture(), &out, &opts).unwrap();
    assert_eq!(report.schema, techne_eda_fab::FAB_SCHEMA);
    assert_eq!(report.zip.as_deref(), Some(zip.to_string_lossy().as_ref()));
    assert!(out.is_dir());
    assert!(zip.is_file());
    (temp, out, zip)
}

fn decode_png(png: &[u8]) -> (u32, u32, png::ColorType, Vec<u8>) {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().unwrap();
    let mut buffer = vec![0u8; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buffer).unwrap();
    let data = buffer[..info.buffer_size()].to_vec();
    (info.width, info.height, info.color_type, data)
}

fn distinct_rgb(png: &[u8]) -> (u32, u32, HashSet<[u8; 3]>) {
    let (width, height, color_type, data) = decode_png(png);
    let mut colors = HashSet::new();
    match color_type {
        png::ColorType::Rgba => {
            for pixel in data.chunks_exact(4) {
                colors.insert([pixel[0], pixel[1], pixel[2]]);
            }
        }
        png::ColorType::Rgb => {
            for pixel in data.chunks_exact(3) {
                colors.insert([pixel[0], pixel[1], pixel[2]]);
            }
        }
        other => panic!("tipo de PNG inesperado nos testes: {other:?}"),
    }
    (width, height, colors)
}

fn has_rgb(colors: &HashSet<[u8; 3]>, rgb: [u8; 3]) -> bool {
    colors.contains(&rgb)
}

#[test]
fn inspecao_pasta_zip_e_arquivos_sao_coerentes_e_detectam_excellon() {
    let (_temp, out, zip) = make_fab_pack();

    let dir = inspect_gerber_input(&out).unwrap();
    let zipped = inspect_gerber_input(&zip).unwrap();
    assert_eq!(dir.schema, GERBER_SCHEMA);
    assert_eq!(zipped.schema, GERBER_SCHEMA);
    assert!(dir.source.ends_with("fab"));
    assert!(zipped.source.ends_with("fab.zip"));
    assert_eq!(dir.images.len(), zipped.images.len());
    assert!(dir.images.len() >= 10, "imagens: {}", dir.images.len());

    let names_dir: Vec<&String> = dir.images.iter().map(|image| &image.name).collect();
    let names_zip: Vec<&String> = zipped.images.iter().map(|image| &image.name).collect();
    assert_eq!(names_dir, names_zip);
    let mut sorted_names = names_dir.clone();
    sorted_names.sort();
    assert_eq!(names_dir, sorted_names, "ordenação determinística");

    // Nenhum artefato não-Gerber pode entrar na inspeção.
    for image in &dir.images {
        let lower = image.name.to_ascii_lowercase();
        for bad in [".csv", ".svg", ".pdf", ".json", ".gbrjob", ".zip"] {
            assert!(!lower.ends_with(bad), "arquivo indevido: {}", image.name);
        }
    }

    let drills: Vec<_> = dir
        .images
        .iter()
        .filter(|image| image.kind == GerberFormat::Excellon)
        .collect();
    assert_eq!(drills.len(), 1, "esperava 1 Excellon");
    assert!(drills[0].name.ends_with(".drl"), "{}", drills[0].name);
    assert_eq!(drills[0].layers, vec!["Drill".to_string()]);
    assert!(drills[0].holes.unwrap_or(0) > 0, "furos: {:?}", drills[0]);
    assert!(drills[0].items > 0);
    assert!(drills[0].metric);
    assert!(!drills[0].is_x2);
    assert!(drills[0].size_mm[0] > 10.0 && drills[0].size_mm[1] > 10.0);

    let gerbers: Vec<_> = dir
        .images
        .iter()
        .filter(|image| image.kind == GerberFormat::Gerber)
        .collect();
    assert_eq!(gerbers.len(), 9, "gerbers: {:?}", names_dir);
    let mut nonempty_gerbers = 0usize;
    for image in &gerbers {
        assert!(image.is_x2, "{} sem X2", image.name);
        assert!(
            image.file_function.is_some(),
            "{} sem FileFunction",
            image.name
        );
        assert!(
            image.layers.len() == 1,
            "{} camadas: {:?}",
            image.name,
            image.layers
        );
        assert!(image.holes.is_none());
        if image.items == 0 {
            assert_eq!(image.size_mm, [0.0, 0.0], "{}", image.name);
            assert!(image
                .warnings
                .iter()
                .any(|warning| warning.contains("nenhum item")));
        } else {
            nonempty_gerbers += 1;
            assert!(image.apertures > 0, "{} sem aperturas", image.name);
            assert!(image.size_mm[0] > 0.0 && image.size_mm[1] > 0.0);
        }
    }
    // O fixture LM2596 é through-hole e não tem pasta de solda; algumas
    // camadas podem vir sem itens, mas cobre, máscara, seda e borda têm.
    assert!(
        nonempty_gerbers >= 6,
        "gerbers com itens: {nonempty_gerbers}"
    );
    assert!(dir
        .images
        .iter()
        .any(|image| image.layers == vec!["F.Cu".to_string()]));
    assert!(dir
        .images
        .iter()
        .any(|image| image.layers == vec!["B.Cu".to_string()]));
    assert!(dir
        .images
        .iter()
        .any(|image| image.layers == vec!["Edge.Cuts".to_string()]));

    // Bounds por imagem e globais coerentes entre pasta e ZIP.
    for (a, b) in dir.images.iter().zip(&zipped.images) {
        assert_eq!(a.name, b.name);
        assert_eq!(a.kind, b.kind);
        assert_eq!(a.layers, b.layers);
        assert_eq!(a.items, b.items);
        assert_eq!(a.holes, b.holes);
        for axis in 0..2 {
            assert!((a.bounds_min_mm[axis] - b.bounds_min_mm[axis]).abs() < 1e-9);
            assert!((a.bounds_max_mm[axis] - b.bounds_max_mm[axis]).abs() < 1e-9);
            assert!((dir.bounds_min_mm[axis] - zipped.bounds_min_mm[axis]).abs() < 1e-9);
            assert!((dir.bounds_max_mm[axis] - zipped.bounds_max_mm[axis]).abs() < 1e-9);
        }
    }
    for axis in 0..2 {
        assert!(dir.size_mm[axis] > 10.0 && dir.size_mm[axis] < 200.0);
        assert!(
            (dir.size_mm[axis] - (dir.bounds_max_mm[axis] - dir.bounds_min_mm[axis])).abs() < 1e-9
        );
    }
    assert!(dir.notes.iter().any(|note| note.contains("diretório")));
    assert!(zipped.notes.iter().any(|note| note.contains("ZIP")));
    assert!(dir.notes.iter().any(|note| note.contains("Gerber")));

    // API de arquivos explícitos produz o mesmo conjunto.
    let paths: Vec<PathBuf> = dir
        .images
        .iter()
        .map(|image| PathBuf::from(image.path.clone().unwrap()))
        .collect();
    assert_eq!(paths.len(), dir.images.len());
    let files = inspect_gerber_files(&paths).unwrap();
    let names_files: Vec<&String> = files.images.iter().map(|image| &image.name).collect();
    assert_eq!(names_files, names_dir);
    for axis in 0..2 {
        assert!((files.bounds_min_mm[axis] - dir.bounds_min_mm[axis]).abs() < 1e-9);
        assert!((files.bounds_max_mm[axis] - dir.bounds_max_mm[axis]).abs() < 1e-9);
    }

    // Entrada única (arquivo avulso) e várias entradas.
    let drill_path = paths
        .iter()
        .find(|path| path.extension().is_some_and(|ext| ext == "drl"))
        .unwrap();
    let single_drill = inspect_gerber_input(drill_path).unwrap();
    assert_eq!(single_drill.images.len(), 1);
    assert_eq!(single_drill.images[0].kind, GerberFormat::Excellon);
    let both = inspect_gerber_inputs(&[paths[0].clone(), paths[1].clone()]).unwrap();
    assert_eq!(both.images.len(), 2);
}

#[test]
fn render_pasta_zip_excellon_e_determinismo() {
    let (_temp, out, zip) = make_fab_pack();
    let report = inspect_gerber_input(&out).unwrap();
    let opts = GerberRenderOptions {
        width: 640,
        height: 480,
        ..Default::default()
    };

    let first = render_gerber_input(&out, &opts).unwrap();
    let second = render_gerber_input(&out, &opts).unwrap();
    assert_eq!(first.png, second.png, "render não determinístico");
    assert_eq!(first.meta.png_sha256, second.meta.png_sha256);
    assert!(first.png.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_eq!(first.meta.png_sha256, techne_teda::sha256_hex(&first.png));
    assert_eq!(first.meta.png_bytes, first.png.len());
    assert_eq!((first.meta.width, first.meta.height), (640, 480));
    assert_eq!(first.meta.theme, "dark");
    assert_eq!(first.meta.background, [10, 12, 16]);
    assert_eq!(first.meta.backend, GERBER_BACKEND);
    assert_eq!(first.meta.image_count, report.images.len());
    assert_eq!(first.meta.files.len(), report.images.len());
    assert!(first.meta.files.iter().any(|name| name.ends_with(".drl")));
    assert!(first.meta.layers.iter().any(|layer| layer == "Drill"));
    assert!(first.meta.layers.iter().any(|layer| layer == "F.Cu"));
    assert!(first.meta.layers.iter().any(|layer| layer == "B.Cu"));
    assert!(first.meta.layers.iter().any(|layer| layer == "Edge.Cuts"));
    assert!(
        first.meta.primitives > 100,
        "primitivas: {}",
        first.meta.primitives
    );
    assert!(first.meta.output_px_per_mm > 1.0);
    assert!(first.meta.load_ms >= 0.0 && first.meta.build_ms >= 0.0 && first.meta.draw_ms >= 0.0);
    assert!(first
        .meta
        .notes
        .iter()
        .any(|note| note.contains("Excellon")));
    assert!(first
        .meta
        .notes
        .iter()
        .any(|note| note.contains("combinadas")));

    // Bounds do render coerentes com os da inspeção.
    for axis in 0..2 {
        assert!((first.meta.bounds_min_mm[axis] - report.bounds_min_mm[axis]).abs() < 0.01);
        assert!((first.meta.bounds_max_mm[axis] - report.bounds_max_mm[axis]).abs() < 0.01);
        assert!((first.meta.size_mm[axis] - report.size_mm[axis]).abs() < 0.01);
    }

    let (width, height, colors) = distinct_rgb(&first.png);
    assert_eq!((width, height), (640, 480));
    assert!(colors.len() > 16, "cores distintas: {}", colors.len());
    assert!(
        has_rgb(&colors, first.meta.background),
        "fundo ausente no PNG"
    );
    // F_Cu escuro = [230, 80, 70] e furos = [120, 220, 240].
    assert!(has_rgb(&colors, [230, 80, 70]), "cor de F_Cu ausente");
    assert!(
        has_rgb(&colors, [120, 220, 240]),
        "cor de Excellon/drill ausente"
    );

    // ZIP e pasta produzem o mesmo PNG (mesmos nomes/ordem/bytes de entrada).
    let from_zip = render_gerber_input(&zip, &opts).unwrap();
    assert_eq!(from_zip.png, first.png, "pasta e ZIP diferiram");
    assert_eq!(from_zip.meta.files, first.meta.files);
    assert_eq!(from_zip.meta.layers, first.meta.layers);
    assert_eq!(from_zip.meta.image_count, first.meta.image_count);
    for axis in 0..2 {
        assert!((from_zip.meta.size_mm[axis] - first.meta.size_mm[axis]).abs() < 1e-6);
    }

    // Renderizar só os Gerbers (sem .drl) muda o PNG e reduz primitivas:
    // confirma que o Excellon entra na cena.
    let gerber_paths: Vec<PathBuf> = report
        .images
        .iter()
        .filter(|image| image.kind == GerberFormat::Gerber)
        .map(|image| PathBuf::from(image.path.clone().unwrap()))
        .collect();
    let without_drill = render_gerber_files(&gerber_paths, &opts).unwrap();
    assert_eq!(without_drill.meta.image_count, 9);
    assert_ne!(without_drill.png, first.png);
    assert!(without_drill.meta.primitives < first.meta.primitives);

    // Entrada múltipla (dois arquivos) e save em subpasta.
    let multiple = render_gerber_files(&gerber_paths[..2], &opts).unwrap();
    assert_eq!(multiple.meta.image_count, 2);
    let temp = tempfile::tempdir().unwrap();
    let saved = temp.path().join("sub/gerber.png");
    first.save(&saved).unwrap();
    assert_eq!(fs::read(&saved).unwrap(), first.png);

    // Junção de entradas via render_gerber_inputs.
    let combined = render_gerber_inputs(&[out.clone(), zip.clone()], &opts).unwrap();
    assert_eq!(combined.meta.image_count, report.images.len() * 2);
}

#[test]
fn arquivo_solto_tema_dcodes_e_fundo_customizado() {
    let temp = tempfile::tempdir().unwrap();
    let gerber_path = temp.path().join("peca-F_Cu.gbr");
    let gerber = "%FSLAX46Y46*%\n%MOMM*%\n%TF.FileFunction,Copper,L1,Top*%\n%ADD10C,5.000000*%\nD10*\nX5000000Y5000000D03*\nM02*\n";
    fs::write(&gerber_path, gerber).unwrap();

    let report = inspect_gerber_input(&gerber_path).unwrap();
    assert_eq!(report.images.len(), 1);
    let info = &report.images[0];
    assert_eq!(info.kind, GerberFormat::Gerber);
    assert_eq!(info.layers, vec!["F.Cu".to_string()]);
    assert_eq!(info.file_function.as_deref(), Some("Copper,L1,Top"));
    assert_eq!(info.items, 1);
    assert!(info.apertures >= 1);
    assert_eq!(info.holes, None);
    assert!(
        (info.size_mm[0] - 5.0).abs() < 0.01,
        "size: {:?}",
        info.size_mm
    );
    assert!(
        (info.size_mm[1] - 5.0).abs() < 0.01,
        "size: {:?}",
        info.size_mm
    );

    let defaults = GerberRenderOptions::default();
    assert_eq!((defaults.width, defaults.height), (1400, 1000));
    assert_eq!(defaults.theme, GerberTheme::Dark);
    assert_eq!(defaults.background, None);
    assert!(!defaults.show_dcodes);
    assert_eq!(defaults.effective_background(), [10, 12, 16]);

    let opts = GerberRenderOptions {
        width: 400,
        height: 300,
        ..Default::default()
    };
    let dark = render_gerber_files(&[gerber_path.clone()], &opts).unwrap();
    let (width, height, dark_colors) = distinct_rgb(&dark.png);
    assert_eq!((width, height), (400, 300));
    assert!(has_rgb(&dark_colors, [10, 12, 16]));
    assert!(has_rgb(&dark_colors, [230, 80, 70]));

    let light = render_gerber_files(
        &[gerber_path.clone()],
        &GerberRenderOptions {
            theme: GerberTheme::Light,
            ..opts.clone()
        },
    )
    .unwrap();
    assert_eq!(light.meta.theme, "light");
    assert_eq!(light.meta.background, [245, 244, 239]);
    assert_ne!(light.png, dark.png);
    let (_, _, light_colors) = distinct_rgb(&light.png);
    assert!(has_rgb(&light_colors, [245, 244, 239]));
    assert!(has_rgb(&light_colors, [190, 40, 40]));

    let dcodes = render_gerber_files(
        &[gerber_path.clone()],
        &GerberRenderOptions {
            show_dcodes: true,
            ..opts.clone()
        },
    )
    .unwrap();
    assert!(dcodes.meta.show_dcodes);
    assert_ne!(dcodes.png, dark.png, "rótulos D-code não apareceram");
    assert!(dcodes.meta.primitives > dark.meta.primitives);

    let custom = render_gerber_files(
        &[gerber_path.clone()],
        &GerberRenderOptions {
            background: Some([1, 2, 3]),
            ..opts.clone()
        },
    )
    .unwrap();
    assert_eq!(custom.meta.background, [1, 2, 3]);
    let (_, _, custom_colors) = distinct_rgb(&custom.png);
    assert!(has_rgb(&custom_colors, [1, 2, 3]));

    // Modo contorno não preenche o disco.
    let outline = render_gerber_files(
        &[gerber_path.clone()],
        &GerberRenderOptions {
            filled: false,
            ..opts
        },
    )
    .unwrap();
    assert_ne!(outline.png, dark.png);
    let (_, _, outline_colors) = distinct_rgb(&outline.png);
    assert!(!has_rgb(&outline_colors, [230, 80, 70]) || outline_colors.len() > 2);

    // Excellon mínimo escrito à mão.
    let drill_path = temp.path().join("furos.drl");
    let drill = "M48\nMETRIC\nT1C0.800\n%\nG90\nG05\nT1\nX10.0Y20.0\nX15.0Y20.0\nM30\n";
    fs::write(&drill_path, drill).unwrap();
    let drill_report = inspect_gerber_input(&drill_path).unwrap();
    assert_eq!(drill_report.images.len(), 1);
    assert_eq!(drill_report.images[0].kind, GerberFormat::Excellon);
    assert_eq!(drill_report.images[0].layers, vec!["Drill".to_string()]);
    assert_eq!(drill_report.images[0].holes, Some(2));
    let drill_png = render_gerber_files(
        &[drill_path],
        &GerberRenderOptions {
            width: 320,
            height: 240,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(drill_png.meta.image_count, 1);
    assert_eq!(drill_png.meta.layers, vec!["Drill".to_string()]);
    let (_, _, drill_colors) = distinct_rgb(&drill_png.png);
    assert!(has_rgb(&drill_colors, [120, 220, 240]));
}

#[test]
fn erros_claros_para_entradas_e_opcoes_invalidas() {
    let empty: &[PathBuf] = &[];
    assert!(matches!(
        inspect_gerber_files(empty),
        Err(GerberError::Empty(_))
    ));
    assert!(matches!(
        render_gerber_files(empty, &GerberRenderOptions::default()),
        Err(GerberError::Empty(_))
    ));
    assert!(matches!(
        inspect_gerber_inputs(empty),
        Err(GerberError::Empty(_))
    ));

    let missing = PathBuf::from("/caminho/que/nao/existe-F_Cu.gbr");
    match inspect_gerber_input(&missing) {
        Err(GerberError::Io(message)) => assert!(message.contains("nao/existe"), "{message}"),
        other => panic!("esperava Io, veio {other:?}"),
    }
    match render_gerber_input(&missing, &GerberRenderOptions::default()) {
        Err(GerberError::Io(message)) => assert!(message.contains("nao/existe"), "{message}"),
        other => panic!("esperava Io, veio {:?}", other.map(|o| o.meta)),
    }

    let temp = tempfile::tempdir().unwrap();
    let empty_dir = temp.path().join("vazia");
    fs::create_dir_all(&empty_dir).unwrap();
    assert!(matches!(
        inspect_gerber_input(&empty_dir),
        Err(GerberError::Empty(_))
    ));
    assert!(matches!(
        render_gerber_input(&empty_dir, &GerberRenderOptions::default()),
        Err(GerberError::Empty(_))
    ));

    let junk_dir = temp.path().join("so_manifesto");
    fs::create_dir_all(&junk_dir).unwrap();
    fs::write(junk_dir.join("manifest.json"), "{}").unwrap();
    fs::write(junk_dir.join("placa-bom.csv"), "a,b\n").unwrap();
    fs::write(junk_dir.join("placa.svg"), "<svg/>").unwrap();
    fs::write(junk_dir.join("placa-job.gbrjob"), "{}").unwrap();
    assert!(matches!(
        inspect_gerber_input(&junk_dir),
        Err(GerberError::Empty(_))
    ));
    match inspect_gerber_files(&[junk_dir.clone()]) {
        Err(GerberError::InvalidArgument(message)) => assert!(message.contains("so_manifesto")),
        other => panic!("esperava InvalidArgument, veio {other:?}"),
    }
    match render_gerber_files(&[junk_dir.clone()], &GerberRenderOptions::default()) {
        Err(GerberError::InvalidArgument(message)) => assert!(message.contains("so_manifesto")),
        other => panic!("esperava InvalidArgument, veio {:?}", other.map(|o| o.meta)),
    }

    let bogus = temp.path().join("lixo-F_Cu.gbr");
    fs::write(&bogus, b"isto nao e gerber\n").unwrap();
    match inspect_gerber_input(&bogus) {
        Err(GerberError::Parse(message)) => assert!(message.contains("lixo-F_Cu.gbr"), "{message}"),
        other => panic!("esperava Parse, veio {other:?}"),
    }
    match render_gerber_input(&bogus, &GerberRenderOptions::default()) {
        Err(GerberError::Parse(message)) => assert!(message.contains("lixo-F_Cu.gbr"), "{message}"),
        other => panic!("esperava Parse, veio {:?}", other.map(|o| o.meta)),
    }
    let bad_ext_dir = temp.path().join("pasta_ruim");
    fs::create_dir_all(&bad_ext_dir).unwrap();
    fs::write(bad_ext_dir.join("ruim-F_Cu.gtl"), b"lixo").unwrap();
    match inspect_gerber_input(&bad_ext_dir) {
        Err(GerberError::Parse(message)) => assert!(message.contains("ruim-F_Cu.gtl"), "{message}"),
        other => panic!("esperava Parse na pasta, veio {other:?}"),
    }

    let bad_zip = temp.path().join("quebrado.zip");
    fs::write(&bad_zip, b"nao e zip").unwrap();
    assert!(matches!(
        inspect_gerber_input(&bad_zip),
        Err(GerberError::Zip(_))
    ));
    let empty_zip = temp.path().join("vazio.zip");
    let zip_bytes =
        techne_core::board::zip::write(&[("manifest.json".to_string(), b"{}".as_slice())]);
    fs::write(&empty_zip, zip_bytes).unwrap();
    assert!(matches!(
        inspect_gerber_input(&empty_zip),
        Err(GerberError::Empty(_))
    ));

    let valid = temp.path().join("ok-F_Cu.gbr");
    fs::write(
        &valid,
        "%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,1.0*%\nD10*\nX1000000Y1000000D03*\nM02*\n",
    )
    .unwrap();
    let invalid_options = [
        GerberRenderOptions {
            width: 8,
            ..Default::default()
        },
        GerberRenderOptions {
            height: 9000,
            ..Default::default()
        },
        GerberRenderOptions {
            margin: 0.9,
            ..Default::default()
        },
        GerberRenderOptions {
            opacity: 1.5,
            ..Default::default()
        },
    ];
    for opts in invalid_options {
        match render_gerber_files(&[valid.clone()], &opts) {
            Err(GerberError::InvalidArgument(message)) => assert!(!message.is_empty()),
            other => panic!("esperava InvalidArgument, veio {:?}", other.map(|o| o.meta)),
        }
    }
    // Validação das opções acontece antes de tocar no disco/GPU.
    assert!(matches!(
        render_gerber_input(
            &empty_dir,
            &GerberRenderOptions {
                width: 1,
                ..Default::default()
            }
        ),
        Err(GerberError::InvalidArgument(_))
    ));
    assert!(GerberTheme::parse("dark").unwrap() == GerberTheme::Dark);
    assert!(GerberTheme::parse("LIGHT").unwrap() == GerberTheme::Light);
    assert!(matches!(
        GerberTheme::parse("roxo"),
        Err(GerberError::InvalidArgument(_))
    ));
}

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_techne-gerber"))
}

#[test]
fn cli_inspect_render_humano_json_e_codigos_de_saida() {
    let (temp, out, zip) = make_fab_pack();

    // inspect --json no ZIP
    let output = cli()
        .args(["inspect", zip.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: GerberInspectReport = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report.schema, GERBER_SCHEMA);
    assert_eq!(report.images.len(), 10);
    assert!(report
        .images
        .iter()
        .any(|image| image.kind == GerberFormat::Excellon));

    // inspect humano na pasta
    let output = cli()
        .args(["inspect", out.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("inspeção:"), "{text}");
    assert!(text.contains("excellon"), "{text}");
    assert!(text.contains("Drill"), "{text}");
    assert!(text.contains("bounds totais:"), "{text}");

    // inspect com múltiplas entradas
    let output = cli()
        .args([
            "inspect",
            out.to_str().unwrap(),
            zip.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let both: GerberInspectReport = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(both.images.len(), 20);

    // render --json no ZIP
    let png_path = temp.path().join("cli-render.png");
    let output = cli()
        .args([
            "render",
            zip.to_str().unwrap(),
            "-o",
            png_path.to_str().unwrap(),
            "--width",
            "360",
            "--height",
            "260",
            "--theme",
            "light",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let meta: GerberMeta = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!((meta.width, meta.height), (360, 260));
    assert_eq!(meta.theme, "light");
    assert_eq!(meta.background, [245, 244, 239]);
    assert_eq!(meta.backend, GERBER_BACKEND);
    assert_eq!(meta.image_count, 10);
    let png_bytes = fs::read(&png_path).unwrap();
    assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_eq!(meta.png_bytes, png_bytes.len());
    assert_eq!(meta.png_sha256, techne_teda::sha256_hex(&png_bytes));
    let (width, height, _, _) = decode_png(&png_bytes);
    assert_eq!((width, height), (360, 260));

    // render humano na pasta, com --show-dcodes
    let png2 = temp.path().join("cli-render2.png");
    let output = cli()
        .args([
            "render",
            out.to_str().unwrap(),
            "-o",
            png2.to_str().unwrap(),
            "--width",
            "420",
            "--height",
            "300",
            "--show-dcodes",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("backend kelvin-wgpu/gerber"), "{text}");
    assert!(text.contains("PNG"), "{text}");
    assert!(text.contains("sha256"), "{text}");
    assert!(text.contains("imagem(ns)"), "{text}");
    assert!(png2.is_file());
    let png2_bytes = fs::read(&png2).unwrap();
    let (width, height, _, _) = decode_png(&png2_bytes);
    assert_eq!((width, height), (420, 300));

    // help e códigos de saída
    let help = cli().arg("--help").output().unwrap();
    assert_eq!(help.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&help.stdout).contains("uso:"));

    let usage_empty = cli().output().unwrap();
    assert_eq!(usage_empty.status.code(), Some(2));
    let usage_no_out = cli()
        .args(["render", out.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(usage_no_out.status.code(), Some(2));
    let usage_bad_width = cli()
        .args([
            "render",
            out.to_str().unwrap(),
            "-o",
            png2.to_str().unwrap(),
            "--width",
            "8",
        ])
        .output()
        .unwrap();
    assert_eq!(usage_bad_width.status.code(), Some(2));
    let usage_bad_flag = cli()
        .args(["inspect", out.to_str().unwrap(), "--nope"])
        .output()
        .unwrap();
    assert_eq!(usage_bad_flag.status.code(), Some(2));
    let usage_bad_cmd = cli().arg("voar").output().unwrap();
    assert_eq!(usage_bad_cmd.status.code(), Some(2));

    let runtime_inspect = cli().args(["inspect", "/nao/existe.gbr"]).output().unwrap();
    assert_eq!(runtime_inspect.status.code(), Some(1));
    let runtime_render = cli()
        .args(["render", "/nao/existe.gbr", "-o", png2.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(runtime_render.status.code(), Some(1));
    // Saída inválida (diretório como arquivo PNG) -> erro de execução 1.
    let write_error = cli()
        .args([
            "render",
            out.to_str().unwrap(),
            "-o",
            out.to_str().unwrap(),
            "--width",
            "200",
            "--height",
            "160",
        ])
        .output()
        .unwrap();
    assert_eq!(write_error.status.code(), Some(1));
    assert!(!Path::new(out.to_str().unwrap()).is_file());
}
