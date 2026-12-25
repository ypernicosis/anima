use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::json;
use techne_eda_check::{
    check_pcb, check_schematic, check_teda, check_teda_schematic, CheckError, CheckKind,
    CheckReport,
};
use techne_teda::TedaProject;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn assert_invariants(report: &CheckReport) {
    assert_eq!(report.schema, "techne.eda.check/1");
    assert_eq!(
        report
            .violations
            .iter()
            .map(|violation| violation.index)
            .collect::<Vec<_>>(),
        (1..=report.violations.len()).collect::<Vec<_>>()
    );
    assert_eq!(
        report.counts_by_rule.values().sum::<usize>(),
        report.violations.len()
    );
    for (rule, count) in &report.counts_by_rule {
        let actual = report
            .violations
            .iter()
            .filter(|violation| &violation.rule == rule)
            .count();
        assert_eq!(*count, actual, "regra {rule}");
    }
    let errors = report
        .violations
        .iter()
        .filter(|violation| violation.severity == "error")
        .count();
    let warnings = report
        .violations
        .iter()
        .filter(|violation| violation.severity == "warning")
        .count();
    assert_eq!(report.errors, errors);
    assert_eq!(report.warnings, warnings);
    assert_eq!(report.errors + report.warnings, report.violations.len());
    for violation in &report.violations {
        assert!(!violation.rule.is_empty());
        assert!(!violation.message.is_empty());
        if let Some([x, y]) = violation.at_mm {
            assert!(x.is_finite() && y.is_finite());
        }
        let mut refs = violation.refs.clone();
        refs.sort();
        refs.dedup();
        assert_eq!(refs, violation.refs);
    }
    assert!(report.elapsed_ms.is_finite() && report.elapsed_ms >= 0.0);
}

fn assert_same_findings(a: &CheckReport, b: &CheckReport) {
    assert_eq!(a.violations, b.violations);
    assert_eq!(a.counts_by_rule, b.counts_by_rule);
    assert_eq!(a.errors, b.errors);
    assert_eq!(a.warnings, b.warnings);
    assert_eq!(a.unconnected, b.unconnected);
}

#[test]
fn pcb_tracks_and_vias_reporta_drc_e_nao_conectados() {
    let path = fixture("tracks_and_vias.kicad_pcb");
    let report = check_pcb(&path).unwrap();
    assert_eq!(report.kind, CheckKind::Drc);
    assert_eq!(report.source, path.display().to_string());
    assert_invariants(&report);
    assert!(!report.violations.is_empty());
    assert!(report.unconnected > 0);
    assert_eq!(
        report
            .counts_by_rule
            .get("unconnected_items")
            .copied()
            .unwrap_or(0),
        report.unconnected
    );
    assert!(report
        .notes
        .iter()
        .any(|note| note.contains("não-conectados")));
    assert!(report
        .notes
        .iter()
        .any(|note| note.contains("unconnected_items")));

    let again = check_pcb(&path).unwrap();
    assert_same_findings(&report, &again);
    assert_eq!(report.notes, again.notes);
    assert!(!report.violations[0].rule.is_empty());
    assert!(!report.violations[0].severity.is_empty());
}

#[test]
fn pcb_lm2596_reporta_drc_sem_nao_conectados() {
    let path = fixture("lm2596-to220-5-buck.kicad_pcb");
    let report = check_pcb(&path).unwrap();
    assert_eq!(report.kind, CheckKind::Drc);
    assert_invariants(&report);
    assert!(!report.violations.is_empty());
    assert_eq!(report.unconnected, 0);
    assert!(report.counts_by_rule.contains_key("starved_thermal"));
    assert!(report
        .violations
        .iter()
        .any(|violation| !violation.refs.is_empty()));

    let again = check_pcb(&path).unwrap();
    assert_same_findings(&report, &again);
}

#[test]
fn pcb_arquivo_invalido_e_inexistente_dao_erro() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("nao-existe.kicad_pcb");
    assert!(matches!(check_pcb(&missing), Err(CheckError::Io(_))));

    let invalid = dir.path().join("invalido.kicad_pcb");
    fs::write(&invalid, b"isto nao e uma placa kicad").unwrap();
    assert!(matches!(check_pcb(&invalid), Err(CheckError::Load(_))));
}

fn teda_from_board(bytes: &[u8], path: &Path, rel: &str, with_project: bool) {
    let mut project = TedaProject::new("teste", "techne_eda_check testes");
    let (source, _) = project
        .add_source_rel(rel, bytes.to_vec())
        .expect("add_source_rel");
    if with_project {
        let mut project_json = project.documents["project.json"].clone();
        let object = project_json.as_object_mut().unwrap();
        object.insert("source_format".into(), json!("kicad_pcb"));
        object.insert("import".into(), json!({ "source": source }));
        project.put_json("project.json", project_json).unwrap();
    }
    project.save_atomic(path).unwrap();
}

#[test]
fn teda_com_placa_preservada_bate_com_check_pcb() {
    let fixture_path = fixture("tracks_and_vias.kicad_pcb");
    let bytes = fs::read(&fixture_path).unwrap();
    let pcb_report = check_pcb(&fixture_path).unwrap();

    let dir = tempfile::tempdir().unwrap();
    let teda_path = dir.path().join("demo.teda");
    teda_from_board(&bytes, &teda_path, "sub/placa.kicad_pcb", true);

    let report = check_teda(&teda_path).unwrap();
    assert_eq!(report.kind, CheckKind::Drc);
    assert_invariants(&report);
    assert_eq!(
        report.source,
        format!("{}#source/sub/placa.kicad_pcb", teda_path.display())
    );
    assert_same_findings(&report, &pcb_report);
    assert!(report
        .notes
        .iter()
        .any(|note| note.contains("source/sub/placa.kicad_pcb")));

    // Sem project.json importado: cai no primeiro blob source/*.kicad_pcb.
    let fallback_path = dir.path().join("fallback.teda");
    teda_from_board(&bytes, &fallback_path, "placa.kicad_pcb", false);
    let fallback = check_teda(&fallback_path).unwrap();
    assert_eq!(
        fallback.source,
        format!("{}#source/placa.kicad_pcb", fallback_path.display())
    );
    assert_same_findings(&fallback, &pcb_report);
}

#[test]
fn teda_sem_placa_e_arquivos_invalidos_dao_erro() {
    let dir = tempfile::tempdir().unwrap();

    let empty_path = dir.path().join("vazio.teda");
    let mut empty = TedaProject::new("vazio", "techne_eda_check testes");
    empty
        .put_json("board.json", json!({ "schema": "x" }))
        .unwrap();
    empty.save_atomic(&empty_path).unwrap();
    match check_teda(&empty_path) {
        Err(CheckError::Teda(message)) => assert!(message.contains("source/")),
        other => panic!("esperado CheckError::Teda, veio {other:?}"),
    }

    let missing_blob_path = dir.path().join("sem-blob.teda");
    let mut missing_blob = TedaProject::new("sem-blob", "techne_eda_check testes");
    let mut project_json = missing_blob.documents["project.json"].clone();
    let object = project_json.as_object_mut().unwrap();
    object.insert("source_format".into(), json!("kicad_pcb"));
    object.insert("import".into(), json!({ "source": "nao-existe.kicad_pcb" }));
    missing_blob.put_json("project.json", project_json).unwrap();
    missing_blob.save_atomic(&missing_blob_path).unwrap();
    match check_teda(&missing_blob_path) {
        Err(CheckError::Teda(message)) => assert!(message.contains("ausente")),
        other => panic!("esperado CheckError::Teda, veio {other:?}"),
    }

    let invalid_path = dir.path().join("invalido.teda");
    fs::write(&invalid_path, b"isto nao e um zip teda").unwrap();
    assert!(matches!(
        check_teda(&invalid_path),
        Err(CheckError::Teda(_))
    ));

    let missing_path = dir.path().join("nao-existe.teda");
    assert!(matches!(check_teda(&missing_path), Err(CheckError::Io(_))));
}

#[test]
fn schematic_erc_estruturado_e_deterministico() {
    let path = fixture("sim-divider.kicad_sch");
    let report = check_schematic(&path).unwrap();
    assert_eq!(report.kind, CheckKind::Erc);
    assert_eq!(report.source, path.display().to_string());
    assert_invariants(&report);
    assert_eq!(report.unconnected, 0);
    assert!(!report.violations.is_empty());
    assert!(report.notes.iter().any(|note| note.contains("ERC")));
    assert!(report
        .violations
        .iter()
        .any(|violation| !violation.refs.is_empty()));

    let again = check_schematic(&path).unwrap();
    assert_same_findings(&report, &again);
    assert_eq!(report.notes, again.notes);
}

#[test]
fn schematic_invalido_e_inexistente_dao_erro() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("nao-existe.kicad_sch");
    assert!(matches!(check_schematic(&missing), Err(CheckError::Io(_))));

    let invalid = dir.path().join("invalido.kicad_sch");
    fs::write(&invalid, b"isto nao e um esquematico").unwrap();
    assert!(matches!(
        check_schematic(&invalid),
        Err(CheckError::Load(_))
    ));
}

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_teda-check"))
}

#[test]
fn cli_json_e_humano() {
    let pcb = fixture("lm2596-to220-5-buck.kicad_pcb");
    let output = cli().arg("pcb").arg(&pcb).arg("--json").output().unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: CheckReport = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report.kind, CheckKind::Drc);
    assert_invariants(&report);
    assert!(!report.violations.is_empty());

    let human = cli().arg("pcb").arg(&pcb).output().unwrap();
    assert!(human.status.success());
    let stdout = String::from_utf8(human.stdout).unwrap();
    assert!(stdout.contains("DRC:"));
    assert!(stdout.contains("total:"));
    assert!(stdout.contains("por regra:"));
    assert!(stdout.contains("starved_thermal"));

    let sch = fixture("sim-divider.kicad_sch");
    let output = cli().arg("sch").arg(&sch).arg("--json").output().unwrap();
    assert!(output.status.success());
    let report: CheckReport = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report.kind, CheckKind::Erc);
    assert_invariants(&report);
}

#[test]
fn cli_teda_json() {
    let fixture_path = fixture("tracks_and_vias.kicad_pcb");
    let bytes = fs::read(&fixture_path).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let teda_path = dir.path().join("cli.teda");
    teda_from_board(&bytes, &teda_path, "placa.kicad_pcb", true);
    let output = cli()
        .arg("teda")
        .arg(&teda_path)
        .arg("--json")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: CheckReport = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report.kind, CheckKind::Drc);
    assert_eq!(
        report.source,
        format!("{}#source/placa.kicad_pcb", teda_path.display())
    );
    assert_invariants(&report);
}

#[test]
fn cli_codigos_de_saida() {
    let invalid_usage = cli().output().unwrap();
    assert_eq!(invalid_usage.status.code(), Some(2));
    let unknown = cli().args(["bogus", "arquivo"]).output().unwrap();
    assert_eq!(unknown.status.code(), Some(2));
    let unknown_flag = cli().args(["pcb", "arquivo", "--nope"]).output().unwrap();
    assert_eq!(unknown_flag.status.code(), Some(2));
    let missing = cli()
        .args(["pcb", "/nao/existe.kicad_pcb"])
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(1));
    let missing_teda = cli().args(["teda", "/nao/existe.teda"]).output().unwrap();
    assert_eq!(missing_teda.status.code(), Some(1));
}

#[test]
fn teda_com_edicoes_tipadas_verifica_a_placa_atual() {
    let fixture_path = fixture("tracks_and_vias.kicad_pcb");
    let bytes = fs::read(&fixture_path).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let teda_path = dir.path().join("editado.teda");
    teda_from_board(&bytes, &teda_path, "placa.kicad_pcb", true);
    // revisão inicial (sem edições) para poder restaurar depois
    let mut initial = TedaProject::load(&teda_path).unwrap();
    initial
        .commit_history("import", "teste", "2026-12-25T17:00:00Z")
        .unwrap();
    initial.save_atomic(&teda_path).unwrap();
    let base = check_teda(&teda_path).unwrap();
    assert_invariants(&base);
    assert!(!base.notes.iter().any(|n| n.contains("tipadas")));

    // adiciona uma trilha no F.Cu atravessando a placa e uma via
    let mut project = TedaProject::load(&teda_path).unwrap();
    let edits = vec![
        techne_eda_edit::BoardEdit::AddTrack {
            layer: "F.Cu".into(),
            start_nm: [2_000_000, 2_000_000],
            end_nm: [98_000_000, 78_000_000],
            width_nm: 300_000,
            net: Some("A".into()),
        },
        techne_eda_edit::BoardEdit::AddVia {
            at_nm: [20_000_000, 20_000_000],
            diameter_nm: 700_000,
            drill_nm: 300_000,
            net: Some("B".into()),
        },
    ];
    let rep = techne_eda_edit::teda::apply_edits_to_teda(&mut project, &edits).unwrap();
    assert_eq!(rep.applied.len(), 2);
    project
        .commit_history("editar", "teste", "2026-12-25T18:00:00Z")
        .unwrap();
    project.save_atomic(&teda_path).unwrap();

    let reloaded = TedaProject::load(&teda_path).unwrap();
    assert_eq!(
        reloaded.blob("source/placa.kicad_pcb").unwrap(),
        bytes.as_slice()
    );
    assert_eq!(
        techne_eda_edit::teda::edits_from_teda(&reloaded)
            .unwrap()
            .len(),
        2
    );
    let (text, rep_txt) = techne_eda_edit::teda::current_teda_board_text(&reloaded).unwrap();
    assert_eq!(rep_txt.applied.len(), 2);
    let pcb_path = dir.path().join("atual.kicad_pcb");
    fs::write(&pcb_path, &text).unwrap();
    let direct = check_pcb(&pcb_path).unwrap();
    let edited = check_teda(&teda_path).unwrap();
    assert_invariants(&edited);
    assert!(edited
        .notes
        .iter()
        .any(|n| n.contains("2 edição(ões) tipadas")));
    assert_same_findings(&edited, &direct);
    // e reflete a edição (a trilha diagonal adiciona violações)
    assert_ne!(
        (edited.violations.len(), edited.errors, edited.warnings),
        (base.violations.len(), base.errors, base.warnings)
    );

    // o histórico restaura o estado sem edições → relatório igual ao original
    let base_hash = project.history[0].hash.clone();
    project.restore_history(&base_hash).unwrap();
    project.save_atomic(&teda_path).unwrap();
    let restored = check_teda(&teda_path).unwrap();
    assert_same_findings(&restored, &base);
}

#[test]
fn teda_com_esquematico_preservado_bate_com_check_schematic() {
    let fixture_path = fixture("sim-divider.kicad_sch");
    let bytes = fs::read(&fixture_path).unwrap();
    let erc = check_schematic(&fixture_path).unwrap();
    let dir = tempfile::tempdir().unwrap();

    // import direto de .kicad_sch
    let teda_path = dir.path().join("sch.teda");
    let mut project = TedaProject::new("esquema", "teste");
    let (source, _) = project
        .add_source_rel("sim-divider.kicad_sch", bytes.clone())
        .unwrap();
    project
        .put_json(
            "project.json",
            json!({"name":"esquema","source_format":"kicad_sch","import":{"source":source}}),
        )
        .unwrap();
    project.save_atomic(&teda_path).unwrap();
    let report = check_teda_schematic(&teda_path).unwrap();
    assert_eq!(report.kind, CheckKind::Erc);
    assert_and_eq(&report, &erc);
    assert_eq!(
        report.source,
        format!("{}#source/sim-divider.kicad_sch", teda_path.display())
    );
    assert!(report
        .notes
        .iter()
        .any(|n| n.contains("esquemático extraído do .teda")));

    // projeto importado: prefere a folha cujo doc é schematic.json
    let proj_teda = dir.path().join("proj.teda");
    let mut project = TedaProject::new("proj", "teste");
    let (src_other, _) = project
        .add_source_rel(
            "outra.kicad_sch",
            b"(kicad_sch (version 20260306))".to_vec(),
        )
        .unwrap();
    let (src_root, _) = project
        .add_source_rel("raiz.kicad_sch", bytes.clone())
        .unwrap();
    project
        .put_json(
            "project.json",
            json!({
                "name":"proj",
                "source_format":"kicad_project",
                "import":{"files":{"schematics":{
                    "outra.kicad_sch":{"source":src_other,"doc":"sheets/outra.json"},
                    "raiz.kicad_sch":{"source":src_root,"doc":"schematic.json"}
                }}}
            }),
        )
        .unwrap();
    project.save_atomic(&proj_teda).unwrap();
    let report = check_teda_schematic(&proj_teda).unwrap();
    assert_and_eq(&report, &erc);
    assert_eq!(
        report.source,
        format!("{}#source/raiz.kicad_sch", proj_teda.display())
    );

    // fallback: primeiro source/*.kicad_sch quando não há metadados
    let fallback_path = dir.path().join("fallback.teda");
    let mut project = TedaProject::new("fallback", "teste");
    project
        .add_source_rel("unica.kicad_sch", bytes.clone())
        .unwrap();
    project.save_atomic(&fallback_path).unwrap();
    let report = check_teda_schematic(&fallback_path).unwrap();
    assert_and_eq(&report, &erc);
    assert_eq!(
        report.source,
        format!("{}#source/unica.kicad_sch", fallback_path.display())
    );

    // .teda sem esquemático → erro claro
    let empty_path = dir.path().join("vazio.teda");
    let mut empty = TedaProject::new("vazio", "teste");
    empty
        .put_json("project.json", json!({"name":"vazio"}))
        .unwrap();
    empty.save_atomic(&empty_path).unwrap();
    match check_teda_schematic(&empty_path) {
        Err(CheckError::Teda(msg)) => assert!(msg.contains("esquemático")),
        other => panic!("esperado CheckError::Teda, veio {other:?}"),
    }
    // blob listado mas ausente → erro claro
    let broken_path = dir.path().join("quebrado.teda");
    let mut broken = TedaProject::new("quebrado", "teste");
    broken
        .put_json(
            "project.json",
            json!({"source_format":"kicad_sch","import":{"source":"source/sumiu.kicad_sch"}}),
        )
        .unwrap();
    broken.save_atomic(&broken_path).unwrap();
    match check_teda_schematic(&broken_path) {
        Err(CheckError::Teda(msg)) => assert!(msg.contains("ausente")),
        other => panic!("esperado CheckError::Teda, veio {other:?}"),
    }
}

fn assert_and_eq(a: &CheckReport, b: &CheckReport) {
    assert_invariants(a);
    assert_same_findings(a, b);
}

#[test]
fn cli_teda_sch_json() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = fs::read(fixture("sim-divider.kicad_sch")).unwrap();
    let teda_path = dir.path().join("sch.teda");
    let mut project = TedaProject::new("esquema", "teste");
    let (source, _) = project
        .add_source_rel("sim-divider.kicad_sch", bytes)
        .unwrap();
    project
        .put_json(
            "project.json",
            json!({"source_format":"kicad_sch","import":{"source":source}}),
        )
        .unwrap();
    project.save_atomic(&teda_path).unwrap();
    let out = cli()
        .args(["teda-sch", teda_path.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: CheckReport = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report.kind, CheckKind::Erc);
    assert_invariants(&report);
    assert!(report.source.contains("#source/sim-divider.kicad_sch"));
}
