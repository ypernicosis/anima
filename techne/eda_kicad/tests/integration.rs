use std::path::PathBuf;
use techne_eda_kicad::{import_kicad_pcb, load_kicad_pcb, roundtrip_normalize};
use techne_teda::TedaProject;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tracks_and_vias.kicad_pcb")
}

#[test]
fn le_board_kicad10_e_resume_em_nm() {
    let p = fixture();
    let loaded = load_kicad_pcb(&p.to_string_lossy()).unwrap();
    let s = &loaded.summary;
    assert_eq!(s.schema, "techne.teda.board/1");
    assert_eq!(s.units, "nm");
    assert_eq!(s.file_format_version, 20260206);
    assert_eq!(s.copper_layers, vec!["F.Cu", "B.Cu"]);
    assert!(s.tracks > 0, "{s:?}");
    assert!(s.vias > 0, "{s:?}");
    assert!(!s.footprints.is_empty(), "{s:?}");
    assert!(s.pads > 0);
    // posições são inteiros em nm; o resumo normalizado reabre com o mesmo parser
    assert!(s.footprints.iter().all(|f| f.x_nm.abs() < 1_000_000_000));
    assert!(loaded.normalized.contains("(kicad_pcb"));
}

#[test]
fn importa_para_teda_preserva_origem_e_roundtrip_normalizado() {
    let d = tempfile::tempdir().unwrap();
    let input = fixture();
    let out = d.path().join("proj").join("placa.teda");
    let proj = import_kicad_pcb(&input, &out, Some("demo-kicad"), "2026-12-25T16:30:00Z").unwrap();
    assert!(out.is_file());
    let raw = std::fs::read(&input).unwrap();
    let back = TedaProject::load(&out).unwrap();
    assert_eq!(back.name(), "demo-kicad");
    assert_eq!(back.history.len(), 1);
    assert_eq!(
        back.documents["board.json"]["schema"],
        "techne.teda.board/1"
    );
    // origem intacta e idêntica byte a byte
    let source_path = back.documents["project.json"]["import"]["source"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(back.blob(&source_path), Some(raw.as_slice()));
    assert_eq!(
        back.documents["project.json"]["import"]["source_sha256"],
        techne_teda::sha256_hex(&raw)
    );
    assert_eq!(proj.history[0].label, "import KiCad PCB");

    // reescrita normalizada pelo engine mantém contagens ao reler
    let norm = d.path().join("norm.kicad_pcb");
    let s2 = roundtrip_normalize(&input, &norm).unwrap();
    let s1 = load_kicad_pcb(&input.to_string_lossy()).unwrap().summary;
    assert_eq!(s2.tracks, s1.tracks);
    assert_eq!(s2.vias, s1.vias);
    assert_eq!(s2.footprints.len(), s1.footprints.len());
    assert!(norm.is_file());
}

#[test]
fn le_esquema_kicad10_e_importa_para_teda_com_roundtrip() {
    let input =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/llc-converter.kicad_sch");
    let loaded = techne_eda_kicad::load_kicad_sch(&input.to_string_lossy()).unwrap();
    let s = &loaded.summary;
    assert_eq!(s.schema, "techne.teda.schematic/1");
    assert_eq!(s.units, "nm");
    assert!(s.lib_symbols > 0, "{s:?}");
    assert!(!s.symbols.is_empty(), "{s:?}");
    assert!(!s.wires.is_empty(), "{s:?}");
    assert!(!s.labels.is_empty(), "{s:?}");
    // posições em nm inteiros (100 nm por unidade interna do KiCad)
    assert!(s
        .symbols
        .iter()
        .any(|x| x.x_nm % 100 == 0 && x.y_nm % 100 == 0));
    assert!(s.symbols.iter().any(|x| !x.reference.is_empty()));

    let d = tempfile::tempdir().unwrap();
    let out = d.path().join("esquema.teda");
    let proj =
        techne_eda_kicad::import_kicad_sch(&input, &out, Some("llc-sch"), "2026-12-25T16:50:00Z")
            .unwrap();
    assert_eq!(proj.history.len(), 1);
    let raw = std::fs::read(&input).unwrap();
    let back = TedaProject::load(&out).unwrap();
    assert_eq!(back.name(), "llc-sch");
    let source_path = back.documents["project.json"]["import"]["source"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(back.blob(&source_path), Some(raw.as_slice()));
    assert_eq!(
        back.documents["schematic.json"]["schema"],
        "techne.teda.schematic/1"
    );

    let norm = d.path().join("norm.kicad_sch");
    let s2 = techne_eda_kicad::roundtrip_normalize_sch(&input, &norm).unwrap();
    assert_eq!(s2.symbols.len(), s.symbols.len());
    assert_eq!(s2.wires.len(), s.wires.len());
    assert_eq!(s2.labels.len(), s.labels.len());
    assert!(norm.is_file());
}

#[test]
fn le_bibliotecas_kicad_sym_mod_e_projeto_completo() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let sym =
        techne_eda_kicad::load_kicad_sym(&dir.join("sample.kicad_sym").to_string_lossy()).unwrap();
    assert_eq!(sym.summary.schema, "techne.teda.symlib/1");
    assert!(!sym.summary.symbols.is_empty(), "{:?}", sym.summary);
    assert!(sym.summary.symbols[0].pins.len() >= 2);
    assert!(sym.normalized.contains("kicad_symbol_lib"));

    let m =
        techne_eda_kicad::load_kicad_mod(&dir.join("sample.kicad_mod").to_string_lossy()).unwrap();
    assert_eq!(m.summary.schema, "techne.teda.footprint/1");
    assert_eq!(m.summary.pads.len(), 2);
    assert!(m.summary.pads.iter().all(|p| p.w_nm > 0 && p.h_nm > 0));
    assert!(m.normalized.contains("footprint"));

    // projeto temporário: .kicad_pro + board + sch + dru irmãos
    let d = tempfile::tempdir().unwrap();
    let pro = d.path().join("proj.kicad_pro");
    std::fs::write(&pro, r#"{"meta":{"filename":"proj.kicad_pro"},"net_settings":{"classes":[{"name":"Default"},{"name":"Power","track_width":0.5}]},"text_variables":{"VIN":"12V"}}"#).unwrap();
    std::fs::copy(
        dir.join("tracks_and_vias.kicad_pcb"),
        d.path().join("proj.kicad_pcb"),
    )
    .unwrap();
    std::fs::copy(
        dir.join("llc-converter.kicad_sch"),
        d.path().join("proj.kicad_sch"),
    )
    .unwrap();
    std::fs::write(
        d.path().join("proj.kicad_dru"),
        "(version 1)\n(rule power_track (constraint track_width (min 0.5mm)))\n",
    )
    .unwrap();
    let (psum, _) = techne_eda_kicad::load_kicad_pro(&pro).unwrap();
    assert_eq!(psum.net_classes, vec!["Default", "Power"]);
    assert_eq!(psum.text_variables, vec!["VIN"]);
    let out = d.path().join("proj.teda");
    let p = techne_eda_kicad::import_kicad_project(&pro, &out, "2026-12-25T17:00:00Z").unwrap();
    assert!(p.documents.contains_key("board.json"));
    assert!(p.documents.contains_key("schematic.json"));
    assert!(p.documents.contains_key("kicad_pro.json"));
    assert!(p.documents.contains_key("kicad_dru.json"));
    assert_eq!(
        p.blobs.keys().filter(|k| k.starts_with("source/")).count(),
        4
    );
    assert_eq!(p.history.len(), 1);
    let back = TedaProject::load(&out).unwrap();
    assert_eq!(back.name(), "proj");
    assert_eq!(
        back.documents["project.json"]["source_format"],
        "kicad_project"
    );
}

#[test]
fn exporta_projeto_teda_de_volta_para_kicad_byte_a_byte_e_normalizado() {
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("origem");
    std::fs::create_dir_all(src.join("footprints/proj.pretty")).unwrap();
    std::fs::create_dir_all(src.join("symbols")).unwrap();
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tracks_and_vias.kicad_pcb"),
        src.join("proj.kicad_pcb"),
    )
    .unwrap();
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/llc-converter.kicad_sch"),
        src.join("proj.kicad_sch"),
    )
    .unwrap();
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample.kicad_mod"),
        src.join("footprints/proj.pretty/sample.kicad_mod"),
    )
    .unwrap();
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample.kicad_sym"),
        src.join("symbols/sample.kicad_sym"),
    )
    .unwrap();
    let pro = src.join("proj.kicad_pro");
    std::fs::write(
        &pro,
        r#"{"meta":{"filename":"proj.kicad_pro"},"net_settings":{"classes":[{"name":"Default"}]}}"#,
    )
    .unwrap();
    std::fs::write(src.join("proj.kicad_dru"), "(version 1)\n").unwrap();

    let teda = d.path().join("proj.teda");
    let p = techne_eda_kicad::import_kicad_project(&pro, &teda, "t1").unwrap();
    assert!(p
        .blobs
        .keys()
        .any(|k| k == "source/footprints/proj.pretty/sample.kicad_mod"));
    assert!(p
        .blobs
        .keys()
        .any(|k| k == "source/symbols/sample.kicad_sym"));
    assert!(p
        .documents
        .keys()
        .any(|k| k.starts_with("libraries/footprints/")));
    assert!(p
        .documents
        .keys()
        .any(|k| k.starts_with("libraries/symbols/")));

    // export sem normalizar: bytes idênticos aos originais
    let raw_out = d.path().join("saida-raw");
    let rep = techne_eda_kicad::export_kicad_project(&teda, &raw_out, false).unwrap();
    assert!(!rep.normalized);
    for rel in [
        "proj.kicad_pro",
        "proj.kicad_pcb",
        "proj.kicad_sch",
        "proj.kicad_dru",
        "footprints/proj.pretty/sample.kicad_mod",
        "symbols/sample.kicad_sym",
    ] {
        assert_eq!(
            std::fs::read(src.join(rel)).unwrap(),
            std::fs::read(raw_out.join(rel)).unwrap(),
            "roundtrip byte a byte falhou em {rel}"
        );
    }

    // export normalizado: engine relê e reescreve todos os arquivos kicad
    let norm_out = d.path().join("saida-norm");
    let rep2 = techne_eda_kicad::export_kicad_project(&teda, &norm_out, true).unwrap();
    assert!(rep2.normalized);
    assert!(rep2.files.iter().filter(|f| f.normalized).count() >= 4);
    assert!(norm_out.join("proj.kicad_pcb").is_file());
    assert!(norm_out
        .join("footprints/proj.pretty/sample.kicad_mod")
        .is_file());
    let _ = techne_eda_kicad::load_kicad_pcb(&norm_out.join("proj.kicad_pcb").to_string_lossy())
        .unwrap();
    let _ = techne_eda_kicad::load_kicad_sch(&norm_out.join("proj.kicad_sch").to_string_lossy())
        .unwrap();
}

#[test]
fn exporta_placa_gerada_do_modelo_tipado_e_preserva_demais_origens() {
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("origem");
    std::fs::create_dir_all(src.join("footprints/proj.pretty")).unwrap();
    std::fs::create_dir_all(src.join("symbols")).unwrap();
    let pcb_bytes = std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tracks_and_vias.kicad_pcb"),
    )
    .unwrap();
    std::fs::write(src.join("proj.kicad_pcb"), &pcb_bytes).unwrap();
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/llc-converter.kicad_sch"),
        src.join("proj.kicad_sch"),
    )
    .unwrap();
    let pro = src.join("proj.kicad_pro");
    std::fs::write(
        &pro,
        r#"{"meta":{"filename":"proj.kicad_pro"},"net_settings":{"classes":[{"name":"Default"}]}}"#,
    )
    .unwrap();
    let teda = d.path().join("proj.teda");
    techne_eda_kicad::import_kicad_project(&pro, &teda, "t1").unwrap();
    let before = techne_eda_kicad::load_kicad_pcb(&src.join("proj.kicad_pcb").to_string_lossy())
        .unwrap()
        .summary;

    // adiciona uma via e um valor pelo modelo tipado (sem tocar em source/)
    let mut proj = TedaProject::load(&teda).unwrap();
    let edits = vec![
        techne_eda_edit::BoardEdit::AddVia {
            at_nm: [40_000_000, 40_000_000],
            diameter_nm: 600_000,
            drill_nm: 300_000,
            net: None,
        },
        techne_eda_edit::BoardEdit::SetFootprintValue {
            reference: "R1".into(),
            value: "22k".into(),
        },
    ];
    techne_eda_edit::teda::apply_edits_to_teda(&mut proj, &edits).unwrap();
    proj.commit_history("modelo tipado", "teste", "2026-12-25T18:00:00Z")
        .unwrap();
    proj.save_atomic(&teda).unwrap();
    let proj = TedaProject::load(&teda).unwrap();
    assert_eq!(
        proj.blob("source/proj.kicad_pcb").unwrap(),
        pcb_bytes.as_slice()
    );

    // export raw: placa vem de source + edits; demais origens byte a byte
    let out = d.path().join("saida");
    let rep = techne_eda_kicad::export_kicad_project(&teda, &out, false).unwrap();
    assert!(rep.had_edits);
    assert!(!rep.normalized);
    let f = rep
        .files
        .iter()
        .find(|f| f.path == "proj.kicad_pcb")
        .unwrap();
    assert!(f.edited && f.normalized);
    let exported = std::fs::read(out.join("proj.kicad_pcb")).unwrap();
    assert_ne!(exported, pcb_bytes, "placa editada difere da origem");
    assert_eq!(
        std::fs::read(out.join("proj.kicad_pro")).unwrap(),
        std::fs::read(&pro).unwrap()
    );
    assert_eq!(
        std::fs::read(out.join("proj.kicad_sch")).unwrap(),
        std::fs::read(src.join("proj.kicad_sch")).unwrap()
    );
    let after =
        techne_eda_kicad::load_kicad_pcb(&out.join("proj.kicad_pcb").to_string_lossy()).unwrap();
    assert_eq!(after.summary.vias, before.vias + 1);
    assert_eq!(after.summary.tracks, before.tracks);
    assert_eq!(after.summary.footprints.len(), before.footprints.len());
    let r1 = after
        .summary
        .footprints
        .iter()
        .find(|f| f.reference == "R1")
        .unwrap();
    assert_eq!(r1.value, "22k");

    // export normalizado também funciona sobre o modelo editado
    let out_norm = d.path().join("saida-norm");
    let rep2 = techne_eda_kicad::export_kicad_project(&teda, &out_norm, true).unwrap();
    assert!(rep2.had_edits && rep2.normalized);
    let after2 =
        techne_eda_kicad::load_kicad_pcb(&out_norm.join("proj.kicad_pcb").to_string_lossy())
            .unwrap();
    assert_eq!(after2.summary.vias, before.vias + 1);
    assert_eq!(
        after2
            .summary
            .footprints
            .iter()
            .find(|f| f.reference == "R1")
            .unwrap()
            .value,
        "22k"
    );

    // sem edições o relatório não marca had_edits e o roundtrip raw segue idêntico
    let teda_limpo = d.path().join("limpo.teda");
    let mut limpo = TedaProject::load(&teda).unwrap();
    techne_eda_edit::teda::clear_teda_edits(&mut limpo).unwrap();
    limpo.save_atomic(&teda_limpo).unwrap();
    let rep3 = techne_eda_kicad::export_kicad_project(&teda_limpo, &d.path().join("limpo"), false)
        .unwrap();
    assert!(!rep3.had_edits);
    assert!(rep3.files.iter().all(|f| !f.edited));
    assert_eq!(
        std::fs::read(d.path().join("limpo/proj.kicad_pcb")).unwrap(),
        pcb_bytes
    );
}

#[test]
fn projeto_importa_tabelas_de_biblioteca_e_modelos_de_apoio() {
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("origem");
    std::fs::create_dir_all(src.join("models")).unwrap();
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tracks_and_vias.kicad_pcb"),
        src.join("proj.kicad_pcb"),
    )
    .unwrap();
    let pro = src.join("proj.kicad_pro");
    std::fs::write(
        &pro,
        r#"{"meta":{"filename":"proj.kicad_pro"},"text_variables":{"SIM_MODEL":"models/foo.lib"}}"#,
    )
    .unwrap();
    std::fs::write(
        src.join("fp-lib-table"),
        "(fp_lib_table\n  (version 7)\n  (lib (name \"L\")(type \"KiCad\")(uri \"${KIPRJMOD}/footprints\")(options \"\")(descr \"\")))\n",
    )
    .unwrap();
    std::fs::write(
        src.join("sym-lib-table"),
        "(sym_lib_table\n  (version 7)\n  (lib (name \"S\")(type \"KiCad\")(uri \"${KIPRJMOD}/symbols\")(options \"\")(descr \"\")))\n",
    )
    .unwrap();
    std::fs::write(src.join("proj.kicad_prl"), "{\"board\":{}}").unwrap();
    std::fs::write(
        src.join("models/foo.lib"),
        "* modelo spice\n.subckt foo a b\nR1 a b 1k\n.ends\n",
    )
    .unwrap();

    let teda = d.path().join("proj.teda");
    let proj = techne_eda_kicad::import_kicad_project(&pro, &teda, "t1").unwrap();
    for rel in [
        "source/fp-lib-table",
        "source/sym-lib-table",
        "source/proj.kicad_prl",
        "source/models/foo.lib",
    ] {
        assert!(proj.blobs.contains_key(rel), "faltou {rel}");
    }
    let support = proj.documents["project.json"]["import"]["files"]["support"]
        .as_array()
        .unwrap();
    let paths: Vec<&str> = support
        .iter()
        .filter_map(|e| e.get("path").and_then(|p| p.as_str()))
        .collect();
    for rel in [
        "fp-lib-table",
        "sym-lib-table",
        "proj.kicad_prl",
        "models/foo.lib",
    ] {
        assert!(paths.contains(&rel), "support sem {rel}: {paths:?}");
    }

    // export raw preserva os arquivos de apoio byte a byte
    let out = d.path().join("saida");
    let rep = techne_eda_kicad::export_kicad_project(&teda, &out, false).unwrap();
    assert!(!rep.had_edits);
    for rel in [
        "fp-lib-table",
        "sym-lib-table",
        "proj.kicad_prl",
        "models/foo.lib",
    ] {
        assert_eq!(
            std::fs::read(src.join(rel)).unwrap(),
            std::fs::read(out.join(rel)).unwrap(),
            "roundtrip de apoio falhou em {rel}"
        );
    }
}
