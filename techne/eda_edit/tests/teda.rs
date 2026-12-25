use kelvin_engine::pcb::export::Reporter;
use kelvin_engine::pcb::plot::jobs::get_board;
use kelvin_engine::pcb::track::BoardTrack;
use std::path::{Path, PathBuf};
use std::process::Command;
use techne_eda_edit::teda::{
    apply_edit_to_teda, apply_edits_to_teda, clear_teda_edits, current_teda_board_text,
    edits_from_teda, materialize_teda_source, set_teda_edits, teda_board_source_rel,
    write_teda_current_board, BOARD_EDITS_DOC,
};
use techne_eda_edit::{BoardEdit, EditError};
use techne_teda::TedaProject;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tracks_and_vias.kicad_pcb")
}

fn make_teda(dir: &Path) -> (TedaProject, PathBuf) {
    let bytes = std::fs::read(fixture()).unwrap();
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
    let path = dir.join("demo.teda");
    proj.save_atomic(&path).unwrap();
    (proj, path)
}

fn write_board_text(dir: &Path, text: &str) -> PathBuf {
    let path = dir.join("atual.kicad_pcb");
    std::fs::write(&path, text).unwrap();
    path
}

fn board_counts(path: &Path) -> (usize, usize, usize) {
    let mut rep = Reporter::default();
    let loaded = get_board(&path.to_string_lossy(), &mut rep).unwrap();
    let b = &loaded.board;
    let mut tracks = 0;
    let mut vias = 0;
    for t in b.tracks.iter() {
        match t {
            BoardTrack::Track(_) => tracks += 1,
            BoardTrack::Via(_) => vias += 1,
        }
    }
    (b.footprints.len(), tracks, vias)
}

#[test]
fn edita_teda_com_edicoes_tipadas_e_historico_restaura() {
    let d = tempfile::tempdir().unwrap();
    let (_, path) = make_teda(d.path());
    let original_bytes = std::fs::read(fixture()).unwrap();
    let mut proj = TedaProject::load(&path).unwrap();
    assert_eq!(
        teda_board_source_rel(&proj).as_deref(),
        Some("source/demo.kicad_pcb")
    );
    assert!(edits_from_teda(&proj).unwrap().is_empty());
    assert!(proj.documents.get(BOARD_EDITS_DOC).is_none());
    let base_hash = proj.history[0].hash.clone();
    let base_counts = board_counts(&fixture());

    // move + valor + via numa revisão
    let rep = apply_edit_to_teda(
        &mut proj,
        BoardEdit::MoveFootprint {
            reference: "R1".into(),
            x_nm: 25_000_000,
            y_nm: 21_000_000,
            rotation_deg: Some(90.0),
        },
        "ana",
        "2026-12-25T17:01:00Z",
        Some("mover R1"),
    )
    .unwrap();
    assert_eq!(rep.applied.len(), 1);
    assert_eq!(proj.history.len(), 2);
    assert_eq!(proj.history[1].label, "mover R1");
    assert_eq!(edits_from_teda(&proj).unwrap().len(), 1);
    assert!(proj.documents.get(BOARD_EDITS_DOC).is_some());

    let rep = apply_edit_to_teda(
        &mut proj,
        BoardEdit::SetFootprintValue {
            reference: "R1".into(),
            value: "10k".into(),
        },
        "ana",
        "2026-12-25T17:02:00Z",
        None,
    )
    .unwrap();
    assert_eq!(rep.applied[0].op, "set_footprint_value");
    assert_eq!(proj.history.len(), 3);
    assert!(proj.history[2].label.contains("set_footprint_value"));

    // aplica batch com rede nova + trilha + via
    let batch = vec![
        BoardEdit::AddNet {
            name: "NOVA".into(),
        },
        BoardEdit::AddTrack {
            layer: "F.Cu".into(),
            start_nm: [22_000_000, 22_000_000],
            end_nm: [23_000_000, 22_000_000],
            width_nm: 250_000,
            net: Some("NOVA".into()),
        },
        BoardEdit::AddVia {
            at_nm: [24_000_000, 22_000_000],
            diameter_nm: 600_000,
            drill_nm: 300_000,
            net: Some("NOVA".into()),
        },
    ];
    let rep = apply_edits_to_teda(&mut proj, &batch).unwrap();
    assert_eq!(rep.applied.len(), 3);
    assert_eq!(edits_from_teda(&proj).unwrap().len(), 5);
    proj.commit_history("batch", "bia", "2026-12-25T17:03:00Z")
        .unwrap();
    let batch_hash = proj.history.last().unwrap().hash.clone();

    // o blob de origem permanece imutável
    assert_eq!(
        proj.blob("source/demo.kicad_pcb").unwrap(),
        original_bytes.as_slice()
    );
    // documento de edições é canônico e sobrevive a salvar/recarregar
    let saved = d.path().join("editado.teda");
    proj.save_atomic(&saved).unwrap();
    let reloaded = TedaProject::load(&saved).unwrap();
    assert_eq!(
        edits_from_teda(&reloaded).unwrap(),
        edits_from_teda(&proj).unwrap()
    );
    assert_eq!(
        reloaded.blob("source/demo.kicad_pcb").unwrap(),
        original_bytes.as_slice()
    );

    // materializa o board atual e confere com o engine
    let (text, report) = current_teda_board_text(&reloaded).unwrap();
    assert_eq!(report.applied.len(), 5);
    // reaplicar o modelo é determinístico (UUIDs determinísticos, mesmo texto)
    let (text2, _) = current_teda_board_text(&reloaded).unwrap();
    assert_eq!(text, text2);
    assert_eq!(
        techne_teda::sha256_hex(text.as_bytes()),
        techne_teda::sha256_hex(text2.as_bytes())
    );
    assert!(text.contains("(kicad_pcb"));
    let out_pcb = write_board_text(d.path(), &text);
    let mut rep_reader = Reporter::default();
    let loaded = get_board(&out_pcb.to_string_lossy(), &mut rep_reader).unwrap();
    let b = &loaded.board;
    let r1 = b.footprints.iter().find(|f| f.reference() == "R1").unwrap();
    assert_eq!((r1.pos.x, r1.pos.y), (25_000_000, 21_000_000));
    assert!((r1.orient.degrees() - 90.0).abs() < 1e-6);
    assert_eq!(r1.value(), "10k");
    let (fp, tracks, vias) = board_counts(&out_pcb);
    assert_eq!(fp, base_counts.0);
    assert_eq!(tracks, base_counts.1 + 1);
    assert_eq!(vias, base_counts.2 + 1);
    assert!(b.nets.iter().any(|n| n == "NOVA"));
    let new_track = b
        .tracks
        .iter()
        .filter_map(|t| match t {
            BoardTrack::Track(tr) => Some(tr),
            _ => None,
        })
        .find(|tr| tr.start.x == 22_000_000 && tr.end.x == 23_000_000)
        .unwrap();
    assert_eq!(new_track.width, 250_000);
    assert_eq!(new_track.layer.standard_name(), "F.Cu");
    let new_via = b
        .tracks
        .iter()
        .filter_map(|t| match t {
            BoardTrack::Via(v) => Some(v),
            _ => None,
        })
        .find(|v| v.pos.x == 24_000_000 && v.pos.y == 22_000_000)
        .unwrap();
    assert_eq!(new_via.padstack.drill.size.x, 300_000);
    assert_eq!(
        new_via
            .padstack
            .copper_layer(kelvin_engine::pcb::layer::F_CU)
            .shape
            .size
            .x,
        600_000
    );

    // write_teda_current_board também grava e reparseia
    let out2 = d.path().join("sub/atual2.kicad_pcb");
    write_teda_current_board(&reloaded, &out2).unwrap();
    assert_eq!(board_counts(&out2), (fp, tracks, vias));

    // falha transacional: edição seguinte inválida não altera o documento
    let before = edits_from_teda(&proj).unwrap();
    let e = apply_edits_to_teda(
        &mut proj,
        &[
            BoardEdit::AddVia {
                at_nm: [30_000_000, 30_000_000],
                diameter_nm: 600_000,
                drill_nm: 300_000,
                net: None,
            },
            BoardEdit::MoveFootprint {
                reference: "NAO_EXISTE".into(),
                x_nm: 0,
                y_nm: 0,
                rotation_deg: None,
            },
        ],
    )
    .unwrap_err();
    assert!(matches!(e, EditError::UnknownReference(r) if r == "NAO_EXISTE"));
    assert_eq!(edits_from_teda(&proj).unwrap(), before);
    assert_eq!(proj.history.len(), 4);

    // restore de histórico volta edits e board ao estado anterior
    proj.restore_history(&base_hash).unwrap();
    assert!(edits_from_teda(&proj).unwrap().is_empty());
    let (text_base, rep0) = current_teda_board_text(&proj).unwrap();
    assert_eq!(rep0.applied.len(), 0);
    let base_pcb = write_board_text(d.path(), &text_base);
    assert_eq!(board_counts(&base_pcb), base_counts);

    proj.restore_history(&batch_hash).unwrap();
    assert_eq!(edits_from_teda(&proj).unwrap().len(), 5);

    clear_teda_edits(&mut proj).unwrap();
    assert!(edits_from_teda(&proj).unwrap().is_empty());
    assert!(proj.documents.get(BOARD_EDITS_DOC).is_none());
}

#[test]
fn edicoes_invalidas_do_documento_sao_reportadas() {
    let d = tempfile::tempdir().unwrap();
    let (mut proj, _) = make_teda(d.path());
    proj.put_json(
        BOARD_EDITS_DOC,
        serde_json::json!({"schema": "outro/9", "edits": []}),
    )
    .unwrap();
    let e = edits_from_teda(&proj).unwrap_err();
    assert!(matches!(e, EditError::InvalidArgument(_)), "{e:?}");
    assert!(e.to_string().contains("schema"));
    proj.put_json(BOARD_EDITS_DOC, serde_json::json!({"schema": techne_eda_edit::teda::BOARD_EDITS_SCHEMA, "edits": "nao e lista"}))
        .unwrap();
    assert!(edits_from_teda(&proj).is_err());

    // projeto sem placa preservada → erro claro
    let vazio = TedaProject::new("vazio", "teste");
    let e = current_teda_board_text(&vazio).unwrap_err();
    assert!(matches!(e, EditError::InvalidArgument(_)), "{e:?}");
    assert!(e.to_string().contains("placa"));

    // set_teda_edits([]) remove o documento; lista não vazia grava
    let mut proj2 = TedaProject::new("x", "teste");
    set_teda_edits(&mut proj2, &[BoardEdit::AddNet { name: "Z".into() }]).unwrap();
    assert_eq!(edits_from_teda(&proj2).unwrap().len(), 1);
    set_teda_edits(&mut proj2, &[]).unwrap();
    assert!(proj2.documents.get(BOARD_EDITS_DOC).is_none());

    // materializa só source/, ignorando outros blobs
    let dest = d.path().join("src");
    materialize_teda_source(&proj, &dest).unwrap();
    assert!(dest.join("demo.kicad_pcb").is_file());
}

#[test]
fn cli_teda_edit_aplica_mostra_e_materializa() {
    let d = tempfile::tempdir().unwrap();
    let (_, path) = make_teda(d.path());
    let bin = env!("CARGO_BIN_EXE_teda-edit");
    let ops_path = d.path().join("ops.json");
    std::fs::write(
        &ops_path,
        serde_json::to_string(&serde_json::json!({"edits": [{
            "op": "add_via",
            "at_nm": [40_000_000, 40_000_000],
            "diameter_nm": 600_000,
            "drill_nm": 300_000,
            "net": "A"
        }]}))
        .unwrap(),
    )
    .unwrap();
    let out_teda = d.path().join("saida.teda");
    let r = Command::new(bin)
        .args([
            "apply",
            path.to_str().unwrap(),
            ops_path.to_str().unwrap(),
            "--out",
            out_teda.to_str().unwrap(),
            "--time",
            "2026-12-25T18:00:00Z",
            "--author",
            "cli",
            "--label",
            "via via CLI",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        r.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&r.stderr)
    );
    let rep: techne_eda_edit::EditReport = serde_json::from_slice(&r.stdout).unwrap();
    assert_eq!(rep.applied.len(), 1);
    assert_eq!(rep.applied[0].op, "add_via");
    let loaded = TedaProject::load(&out_teda).unwrap();
    assert_eq!(loaded.history.last().unwrap().label, "via via CLI");
    assert_eq!(loaded.history.last().unwrap().author, "cli");
    assert_eq!(loaded.history.len(), 2);
    assert_eq!(edits_from_teda(&loaded).unwrap().len(), 1);
    // entrada original intacta
    assert!(edits_from_teda(&TedaProject::load(&path).unwrap())
        .unwrap()
        .is_empty());

    let r = Command::new(bin)
        .args(["show", out_teda.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(r.status.success());
    let doc: serde_json::Value = serde_json::from_slice(&r.stdout).unwrap();
    assert_eq!(doc["schema"], techne_eda_edit::teda::BOARD_EDITS_SCHEMA);
    assert_eq!(doc["edits"].as_array().unwrap().len(), 1);

    let out_pcb = d.path().join("atual.kicad_pcb");
    let r = Command::new(bin)
        .args([
            "board",
            out_teda.to_str().unwrap(),
            "-o",
            out_pcb.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        r.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&r.stderr)
    );
    let (_, _, vias) = board_counts(&out_pcb);
    assert_eq!(vias, board_counts(&fixture()).2 + 1);

    // ops inválido → código de saída diferente de zero
    let bad = d.path().join("bad.json");
    std::fs::write(
        &bad,
        r#"{"edits":[{"op":"move_footprint","reference":"NOPE","x_nm":0,"y_nm":0}]}"#,
    )
    .unwrap();
    let r = Command::new(bin)
        .args([
            "apply",
            out_teda.to_str().unwrap(),
            bad.to_str().unwrap(),
            "--out",
            d.path().join("nao.teda").to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!r.status.success());
    assert!(!d.path().join("nao.teda").exists());
}
