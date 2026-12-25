use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use techne_eda_edit::teda::apply_edits_to_teda;
use techne_eda_edit::BoardEdit;
use techne_eda_fab::{
    export_pcb_fab, export_teda_fab, FabError, FabFile, FabFileKind, FabManifest, FabOptions,
    FabReport, FabSide, FAB_SCHEMA,
};
use techne_teda::{sha256_hex, TedaProject};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

const LM2596: &str = "lm2596-to220-5-buck.kicad_pcb";

fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cell.push('"');
                } else {
                    quoted = false;
                }
            } else {
                cell.push(c);
            }
        } else {
            match c {
                '"' => quoted = true,
                ',' => row.push(std::mem::take(&mut cell)),
                '\n' => {
                    row.push(std::mem::take(&mut cell));
                    if !(row.len() == 1 && row[0].is_empty()) {
                        rows.push(std::mem::take(&mut row));
                    }
                }
                '\r' => {}
                _ => cell.push(c),
            }
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

fn find<'a>(report: &'a FabReport, kind: FabFileKind) -> Vec<&'a FabFile> {
    report
        .files
        .iter()
        .filter(|file| file.kind == kind)
        .collect()
}

fn one<'a>(report: &'a FabReport, kind: FabFileKind) -> &'a FabFile {
    let found = find(report, kind);
    assert_eq!(
        found.len(),
        1,
        "esperava 1 arquivo {kind:?}, veio {found:?}"
    );
    found[0]
}

#[test]
fn export_pcb_gera_artefatos_esperados_e_manifesto_coerente() {
    let temp = tempfile::tempdir().unwrap();
    let out = temp.path().join("out");
    let report = export_pcb_fab(&fixture(LM2596), &out, &FabOptions::default()).unwrap();

    assert_eq!(report.schema, FAB_SCHEMA);
    assert!(report.source.ends_with(LM2596), "{}", report.source);
    assert!(report.zip.is_none());
    assert!(report.manifest_sha256.is_some());

    for kind in [
        FabFileKind::Gerber,
        FabFileKind::Drill,
        FabFileKind::Pos,
        FabFileKind::Bom,
        FabFileKind::Cpl,
        FabFileKind::Svg,
    ] {
        assert!(!find(&report, kind).is_empty(), "faltou {kind:?}");
    }
    assert!(find(&report, FabFileKind::Pdf).is_empty());

    // Todo arquivo listado existe, não é vazio, tem tamanho e sha256 corretos.
    let mut previous: Option<&str> = None;
    for file in &report.files {
        assert!(file.bytes > 0, "{}", file.path);
        let bytes = fs::read(out.join(file.path.as_str())).unwrap();
        assert_eq!(bytes.len(), file.bytes, "{}", file.path);
        assert_eq!(sha256_hex(&bytes), file.sha256, "{}", file.path);
        if let Some(prev) = previous {
            assert!(prev < file.path.as_str(), "ordem: {prev} vs {}", file.path);
        }
        previous = Some(file.path.as_str());
    }

    // Manifesto canônico, ordenado, coerente com o relatório e com os bytes.
    let manifest_bytes = fs::read(out.join("manifest.json")).unwrap();
    assert_eq!(
        sha256_hex(&manifest_bytes),
        report.manifest_sha256.clone().unwrap()
    );
    let manifest: FabManifest = serde_json::from_slice(&manifest_bytes).unwrap();
    assert_eq!(manifest.schema, FAB_SCHEMA);
    assert_eq!(manifest.source, report.source);
    assert_eq!(manifest.files, report.files);
    assert_eq!(
        manifest_bytes,
        techne_teda::canonical_json(&manifest).unwrap()
    );

    // Gerbers X2 com cabeçalho/terminação reconhecíveis, camadas esperadas e
    // timestamp normalizado.
    let gerbers = find(&report, FabFileKind::Gerber);
    assert!(gerbers.len() >= 9, "gerbers: {:?}", gerbers);
    for file in &gerbers {
        let bytes = fs::read(out.join(file.path.as_str())).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("%FSLAX"), "{}", file.path);
        assert!(text.contains("%MOMM*%"), "{}", file.path);
        assert!(text.contains("M02*"), "{}", file.path);
        assert!(
            text.contains("1970-01-01T00:00:00+00:00"),
            "{} sem timestamp normalizado",
            file.path
        );
    }
    for suffix in [
        ".gtl", ".gbl", ".gts", ".gbs", ".gtp", ".gbp", ".gto", ".gbo", ".gm1",
    ] {
        assert!(
            gerbers.iter().any(|file| file.path.ends_with(suffix)),
            "faltou Gerber {suffix}: {:?}",
            gerbers.iter().map(|f| &f.path).collect::<Vec<_>>()
        );
    }
    assert!(report
        .files
        .iter()
        .any(|file| file.path.ends_with(".gbrjob") && file.kind == FabFileKind::Other));

    // Furos Excellon.
    let drills = find(&report, FabFileKind::Drill);
    assert!(!drills.is_empty());
    for file in &drills {
        assert!(file.path.ends_with(".drl"), "{}", file.path);
        let bytes = fs::read(out.join(file.path.as_str())).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("M48"), "{}", file.path);
        assert!(text.contains("METRIC"), "{}", file.path);
        assert!(text.contains("1970-01-01T00:00:00"), "{}", file.path);
    }

    // Posição do engine em CSV mm.
    let pos = one(&report, FabFileKind::Pos);
    let pos_text = fs::read_to_string(out.join(pos.path.as_str())).unwrap();
    assert!(pos_text.starts_with("Ref,Val,Package,PosX,PosY,Rot,Side\n"));
    let pos_rows = parse_csv(&pos_text);
    assert_eq!(pos_rows[0][0], "Ref");
    for reference in ["U1", "L1", "C1", "C2", "D1", "J1", "J2", "R1", "R2"] {
        assert!(
            pos_rows.iter().skip(1).any(|row| row[0] == reference),
            "posição sem {reference}: {pos_text}"
        );
    }

    // BOM determinística com referências esperadas.
    let bom = one(&report, FabFileKind::Bom);
    assert_eq!(bom.path, format!("{}-bom.csv", "lm2596-to220-5-buck"));
    let bom_text = fs::read_to_string(out.join(bom.path.as_str())).unwrap();
    assert!(bom_text.starts_with("Reference,Value,Footprint,Layer,Quantity,DNP\n"));
    let bom_rows = parse_csv(&bom_text);
    assert_eq!(
        bom_rows[0],
        [
            "Reference",
            "Value",
            "Footprint",
            "Layer",
            "Quantity",
            "DNP"
        ]
    );
    let all_refs: Vec<String> = bom_rows
        .iter()
        .skip(1)
        .flat_map(|row| row[0].split(", ").map(str::to_string).collect::<Vec<_>>())
        .collect();
    for reference in ["U1", "L1", "C1", "C2", "D1", "J1", "J2", "R1", "R2"] {
        assert!(
            all_refs.contains(&reference.to_string()),
            "BOM sem {reference}: {bom_text}"
        );
    }
    let r1_row = bom_rows
        .iter()
        .find(|row| row[0].split(", ").any(|r| r == "R1"))
        .unwrap();
    assert_eq!(r1_row[1], "3.09k");
    assert_eq!(r1_row[3], "top");
    assert_eq!(r1_row[4], "1");
    assert_eq!(r1_row[5], "no");
    let quantity_total: usize = bom_rows
        .iter()
        .skip(1)
        .map(|row| row[4].parse::<usize>().unwrap())
        .sum();
    assert_eq!(quantity_total, 9);

    // CPL determinístico, ordenado, com posições em mm derivadas dos nm.
    let cpl = one(&report, FabFileKind::Cpl);
    let cpl_text = fs::read_to_string(out.join(cpl.path.as_str())).unwrap();
    assert!(cpl_text.starts_with("Reference,Value,Package,PosX(mm),PosY(mm),Rot,Layer\n"));
    let cpl_rows = parse_csv(&cpl_text);
    assert_eq!(
        cpl_rows[0],
        [
            "Reference",
            "Value",
            "Package",
            "PosX(mm)",
            "PosY(mm)",
            "Rot",
            "Layer"
        ]
    );
    let cpl_refs: Vec<&str> = cpl_rows.iter().skip(1).map(|row| row[0].as_str()).collect();
    assert_eq!(
        cpl_refs,
        ["C1", "C2", "D1", "J1", "J2", "L1", "R1", "R2", "U1"]
    );
    let r1 = cpl_rows.iter().skip(1).find(|row| row[0] == "R1").unwrap();
    assert_eq!(r1[1], "3.09k");
    assert_eq!(r1[2], "R_0805_2012Metric");
    assert_eq!(r1[3], "44.125");
    assert_eq!(r1[4], "-65.55");
    assert_eq!(r1[5], "180");
    assert_eq!(r1[6], "top");

    // SVG não vazio e com título normalizado.
    let svg = one(&report, FabFileKind::Svg);
    let svg_text = fs::read_to_string(out.join(svg.path.as_str())).unwrap();
    assert!(svg_text.contains("<svg"), "{}", svg.path);
    assert!(svg_text.contains("</svg>"), "{}", svg.path);
    assert!(svg_text.contains("1970-01-01T00:00:00"), "{}", svg.path);
}

#[test]
fn zip_deterministico_contem_manifesto_e_arquivos() {
    let temp = tempfile::tempdir().unwrap();
    let zip1_path = temp.path().join("pkg1.zip");
    let zip2_path = temp.path().join("pkg2.zip");
    let out1 = temp.path().join("out1");
    let out2 = temp.path().join("out2");

    let mut opts1 = FabOptions::default();
    opts1.zip = true;
    opts1.zip_path = Some(zip1_path.clone());
    let report1 = export_pcb_fab(&fixture(LM2596), &out1, &opts1).unwrap();

    let mut opts2 = FabOptions::default();
    opts2.zip_path = Some(zip2_path.clone());
    let report2 = export_pcb_fab(&fixture(LM2596), &out2, &opts2).unwrap();

    assert_eq!(report1.files, report2.files);
    assert_eq!(report1.manifest_sha256, report2.manifest_sha256);
    assert_eq!(
        report1.zip.as_deref(),
        Some(zip1_path.to_string_lossy().as_ref())
    );
    assert_eq!(
        report2.zip.as_deref(),
        Some(zip2_path.to_string_lossy().as_ref())
    );

    let zip1 = fs::read(&zip1_path).unwrap();
    let zip2 = fs::read(&zip2_path).unwrap();
    assert_eq!(
        zip1, zip2,
        "ZIP deve ser determinístico para a mesma entrada"
    );

    let entries = techne_core::board::zip::read(&zip1).unwrap();
    let names: Vec<String> = entries.iter().map(|(name, _)| name.clone()).collect();
    let mut expected: Vec<String> = report1.files.iter().map(|file| file.path.clone()).collect();
    expected.push("manifest.json".to_string());
    expected.sort();
    assert_eq!(
        names, expected,
        "ZIP deve conter arquivos + manifest.json ordenados"
    );

    for (name, bytes) in &entries {
        let on_disk = fs::read(out1.join(name)).unwrap();
        assert_eq!(bytes, &on_disk, "{name}");
        if name == "manifest.json" {
            assert_eq!(sha256_hex(bytes), report1.manifest_sha256.clone().unwrap());
            let manifest: FabManifest = serde_json::from_slice(bytes).unwrap();
            assert_eq!(manifest.files, report1.files);
        }
    }
}

#[test]
fn bom_e_cpl_respeitam_dnp_exclusoes_variante_e_lado() {
    let board = r#"(kicad_pcb (version 20260206) (generator "pcbnew") (generator_version "10.0")
  (general (thickness 1.6))
  (paper "A4")
  (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
  (net 0 "")
  (net 1 "A")
  (gr_rect (start 0 0) (end 40 30) (stroke (width 0.1) (type default)) (fill no) (layer "Edge.Cuts") (uuid "00000000-0000-4000-8000-000000000001"))
  (footprint "R_0603" (layer "F.Cu") (uuid "00000000-0000-4000-8000-000000000002") (at 10 10)
    (attr smd)
    (property "Reference" "R1" (at 0 -1 0) (layer "F.SilkS") (uuid "00000000-0000-4000-8000-000000000003") (effects (font (size 1 1))))
    (property "Value" "10k" (at 0 1 0) (layer "F.Fab") (uuid "00000000-0000-4000-8000-000000000004") (effects (font (size 1 1))))
    (variant (name "lite") (field (name "Value") (value "22k")))
    (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu" "F.Mask") (net 1 "A") (uuid "00000000-0000-4000-8000-000000000005"))
  )
  (footprint "R_0603" (layer "B.Cu") (uuid "00000000-0000-4000-8000-000000000006") (at 20 10)
    (attr smd dnp)
    (property "Reference" "R2" (at 0 -1 0) (layer "B.SilkS") (uuid "00000000-0000-4000-8000-000000000007") (effects (font (size 1 1))))
    (property "Value" "10k" (at 0 1 0) (layer "B.Fab") (uuid "00000000-0000-4000-8000-000000000008") (effects (font (size 1 1))))
    (pad "1" smd rect (at 0 0) (size 1 1) (layers "B.Cu" "B.Mask") (net 1 "A") (uuid "00000000-0000-4000-8000-000000000009"))
  )
  (footprint "C_0603" (layer "F.Cu") (uuid "00000000-0000-4000-8000-000000000010") (at 30 10)
    (attr smd exclude_from_bom exclude_from_pos_files)
    (property "Reference" "C1" (at 0 -1 0) (layer "F.SilkS") (uuid "00000000-0000-4000-8000-000000000011") (effects (font (size 1 1))))
    (property "Value" "100n" (at 0 1 0) (layer "F.Fab") (uuid "00000000-0000-4000-8000-000000000012") (effects (font (size 1 1))))
    (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu" "F.Mask") (net 1 "A") (uuid "00000000-0000-4000-8000-000000000013"))
  )
  (footprint "R_0603" (layer "B.Cu") (uuid "00000000-0000-4000-8000-000000000014") (at 20 20)
    (attr smd)
    (property "Reference" "R3" (at 0 -1 0) (layer "B.SilkS") (uuid "00000000-0000-4000-8000-000000000015") (effects (font (size 1 1))))
    (property "Value" "1k" (at 0 1 0) (layer "B.Fab") (uuid "00000000-0000-4000-8000-000000000016") (effects (font (size 1 1))))
    (pad "1" smd rect (at 0 0) (size 1 1) (layers "B.Cu" "B.Mask") (net 1 "A") (uuid "00000000-0000-4000-8000-000000000017"))
  )
)"#;
    let temp = tempfile::tempdir().unwrap();
    let board_path = temp.path().join("mini.kicad_pcb");
    fs::write(&board_path, board).unwrap();

    let mut opts = FabOptions::default();
    opts.gerbers = false;
    opts.drill = false;
    opts.pos = false;
    opts.svg = false;
    opts.bom = true;
    opts.cpl = true;
    let out = temp.path().join("out");
    let report = export_pcb_fab(&board_path, &out, &opts).unwrap();
    let bom = fs::read_to_string(out.join(one(&report, FabFileKind::Bom).path.as_str())).unwrap();
    let rows = parse_csv(&bom);
    assert_eq!(
        rows[0],
        [
            "Reference",
            "Value",
            "Footprint",
            "Layer",
            "Quantity",
            "DNP"
        ]
    );
    // R2 é DNP e continua no BOM com DNP=yes; C1 é exclude_from_bom e some.
    assert!(
        rows.iter()
            .skip(1)
            .any(|r| r[0] == "R2" && r[5] == "yes" && r[3] == "bottom"),
        "{bom}"
    );
    assert!(!rows.iter().skip(1).any(|r| r[0] == "C1"), "{bom}");
    assert!(
        rows.iter()
            .skip(1)
            .any(|r| r[0] == "R1" && r[1] == "10k" && r[3] == "top"),
        "{bom}"
    );
    assert!(
        rows.iter()
            .skip(1)
            .any(|r| r[0] == "R3" && r[3] == "bottom"),
        "{bom}"
    );

    let cpl = fs::read_to_string(out.join(one(&report, FabFileKind::Cpl).path.as_str())).unwrap();
    let crows = parse_csv(&cpl);
    let refs: Vec<&str> = crows.iter().skip(1).map(|r| r[0].as_str()).collect();
    // R2 (DNP) e C1 (exclusões) ficam fora do CPL.
    assert_eq!(refs, ["R1", "R3"], "{cpl}");
    let r1 = crows.iter().skip(1).find(|r| r[0] == "R1").unwrap();
    assert_eq!(r1[3], "10");
    assert_eq!(r1[4], "-10");
    assert_eq!(r1[6], "top");
    let r3 = crows.iter().skip(1).find(|r| r[0] == "R3").unwrap();
    assert_eq!(r3[6], "bottom");

    // Variante altera o Value no BOM e no CPL.
    let mut vopts = opts.clone();
    vopts.variant = "lite".into();
    let vout = temp.path().join("vout");
    let vreport = export_pcb_fab(&board_path, &vout, &vopts).unwrap();
    let vbom =
        fs::read_to_string(vout.join(one(&vreport, FabFileKind::Bom).path.as_str())).unwrap();
    assert!(vbom.contains("R1,22k,R_0603,top,1,no"), "{vbom}");
    assert!(!vbom.contains("R1,10k,"), "{vbom}");
    let vcpl =
        fs::read_to_string(vout.join(one(&vreport, FabFileKind::Cpl).path.as_str())).unwrap();
    assert!(vcpl.contains("R1,22k,"), "{vcpl}");

    // Filtro de lado.
    let mut fopts = opts.clone();
    fopts.side = FabSide::Front;
    let fout = temp.path().join("fout");
    let freport = export_pcb_fab(&board_path, &fout, &fopts).unwrap();
    let fcpl =
        fs::read_to_string(fout.join(one(&freport, FabFileKind::Cpl).path.as_str())).unwrap();
    let fcpl_rows = parse_csv(&fcpl);
    let frefs: Vec<&str> = fcpl_rows.iter().skip(1).map(|r| r[0].as_str()).collect();
    assert_eq!(frefs, ["R1"], "{fcpl}");

    let mut bopts = opts.clone();
    bopts.side = FabSide::Back;
    let bout = temp.path().join("bout");
    let breport = export_pcb_fab(&board_path, &bout, &bopts).unwrap();
    let bcpl =
        fs::read_to_string(bout.join(one(&breport, FabFileKind::Cpl).path.as_str())).unwrap();
    let bcpl_rows = parse_csv(&bcpl);
    let brefs: Vec<&str> = bcpl_rows.iter().skip(1).map(|r| r[0].as_str()).collect();
    assert_eq!(brefs, ["R3"], "{bcpl}");
}

fn make_teda(dir: &Path, name: &str) -> PathBuf {
    let bytes = fs::read(fixture(LM2596)).unwrap();
    let mut project = TedaProject::new(name, "teste-fab");
    let (source, hash) = project.add_source_rel("lm2596.kicad_pcb", bytes).unwrap();
    project
        .put_json(
            "project.json",
            serde_json::json!({
                "name": name,
                "source_format": "kicad_pcb",
                "import": {
                    "importer": "teste",
                    "source": source,
                    "source_sha256": hash,
                }
            }),
        )
        .unwrap();
    project
        .commit_history("import", "teste", "2026-12-25T17:00:00Z")
        .unwrap();
    let path = dir.join(format!("{name}.teda"));
    project.save_atomic(&path).unwrap();
    path
}

#[test]
fn teda_sem_edicoes_exporta_e_com_edicao_reflete_no_bom_e_no_gerber() {
    let temp = tempfile::tempdir().unwrap();
    let teda = make_teda(temp.path(), "lm2596");
    let opts = FabOptions::default();

    let out_orig = temp.path().join("orig");
    let report_orig = export_teda_fab(&teda, &out_orig, &opts).unwrap();
    assert_eq!(report_orig.schema, FAB_SCHEMA);
    assert!(report_orig.source.ends_with("lm2596.teda"));
    let bom_orig =
        fs::read_to_string(out_orig.join(one(&report_orig, FabFileKind::Bom).path.as_str()))
            .unwrap();
    assert!(bom_orig.contains("3.09k"), "{bom_orig}");
    let cpl_orig =
        fs::read_to_string(out_orig.join(one(&report_orig, FabFileKind::Cpl).path.as_str()))
            .unwrap();
    assert!(cpl_orig.contains("3.09k"), "{cpl_orig}");
    let cu_orig = find(&report_orig, FabFileKind::Gerber)
        .into_iter()
        .find(|file| file.path.ends_with(".gtl"))
        .unwrap();
    let cu_orig_bytes = fs::read(out_orig.join(cu_orig.path.as_str())).unwrap();

    // Aplica edição tipada (valor de R1 -> 4.7k + trilha nova em F.Cu),
    // commita no histórico e grava outro .teda.
    let mut project = TedaProject::load(&teda).unwrap();
    apply_edits_to_teda(
        &mut project,
        &[
            BoardEdit::SetFootprintValue {
                reference: "R1".into(),
                value: "4.7k".into(),
            },
            BoardEdit::AddTrack {
                layer: "F.Cu".into(),
                start_nm: [44_125_000, 65_550_000],
                end_nm: [46_125_000, 65_550_000],
                width_nm: 250_000,
                net: None,
            },
        ],
    )
    .unwrap();
    project
        .commit_history("edicao r1", "teste", "2026-12-25T17:01:00Z")
        .unwrap();
    let edited = temp.path().join("lm2596-editado.teda");
    project.save_atomic(&edited).unwrap();

    let out_edit = temp.path().join("edit");
    let report_edit = export_teda_fab(&edited, &out_edit, &opts).unwrap();
    let bom_edit =
        fs::read_to_string(out_edit.join(one(&report_edit, FabFileKind::Bom).path.as_str()))
            .unwrap();
    assert!(bom_edit.contains("4.7k"), "{bom_edit}");
    assert!(!bom_edit.contains("3.09k"), "{bom_edit}");
    let cpl_edit =
        fs::read_to_string(out_edit.join(one(&report_edit, FabFileKind::Cpl).path.as_str()))
            .unwrap();
    assert!(cpl_edit.contains("4.7k"), "{cpl_edit}");
    let cu_edit = find(&report_edit, FabFileKind::Gerber)
        .into_iter()
        .find(|file| file.path.ends_with(".gtl"))
        .unwrap();
    let cu_edit_bytes = fs::read(out_edit.join(cu_edit.path.as_str())).unwrap();
    assert_ne!(
        cu_orig_bytes, cu_edit_bytes,
        "Gerber F.Cu deve refletir a edição"
    );
    assert_ne!(
        report_orig
            .files
            .iter()
            .map(|f| &f.sha256)
            .collect::<Vec<_>>(),
        report_edit
            .files
            .iter()
            .map(|f| &f.sha256)
            .collect::<Vec<_>>()
    );
}

#[test]
fn teda_sem_placa_e_erro_teda() {
    let temp = tempfile::tempdir().unwrap();
    let mut project = TedaProject::new("vazio", "teste");
    project
        .put_json("project.json", serde_json::json!({"name": "vazio"}))
        .unwrap();
    project
        .commit_history("inicial", "teste", "2026-12-25T17:00:00Z")
        .unwrap();
    let path = temp.path().join("vazio.teda");
    project.save_atomic(&path).unwrap();
    let err = export_teda_fab(&path, &temp.path().join("out"), &FabOptions::default()).unwrap_err();
    assert!(matches!(err, FabError::Teda(_)), "{err:?}");
    assert!(err.to_string().contains(".teda"));
    assert!(
        !temp.path().join("out").exists(),
        "não deve deixar saída parcial"
    );
}

#[test]
fn pdf_opcional_e_gerado_com_timestamp_normalizado() {
    let temp = tempfile::tempdir().unwrap();
    let out = temp.path().join("out-pdf");
    let mut opts = FabOptions::default();
    opts.gerbers = false;
    opts.drill = false;
    opts.pos = false;
    opts.bom = false;
    opts.cpl = false;
    opts.svg = false;
    opts.pdf = true;
    opts.zip = true;
    let report = export_pcb_fab(&fixture(LM2596), &out, &opts).unwrap();
    let pdf = one(&report, FabFileKind::Pdf);
    assert!(pdf.path.ends_with(".pdf"));
    let bytes = fs::read(out.join(pdf.path.as_str())).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    assert!(contains_subslice(&bytes, b"1970:01:01:00:00:00"));
    assert!(report.zip.is_some());
    let zip_path = report.zip.as_ref().unwrap();
    assert!(Path::new(zip_path).is_file());
    let entries = techne_core::board::zip::read(&fs::read(zip_path).unwrap()).unwrap();
    assert!(entries.iter().any(|(name, _)| name == pdf.path.as_str()));
}

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

#[test]
fn opts_name_renomeia_prefixo_e_copia_projeto_para_temporario() {
    let temp = tempfile::tempdir().unwrap();
    let project_dir = temp.path().join("proj");
    fs::create_dir_all(&project_dir).unwrap();
    let board = project_dir.join("origem.kicad_pcb");
    fs::copy(fixture(LM2596), &board).unwrap();
    let pro_file = project_dir.join("origem.kicad_pro");
    fs::write(&pro_file, "{}").unwrap();

    let out = temp.path().join("out");
    let mut opts = FabOptions::default();
    opts.gerbers = false;
    opts.drill = false;
    opts.pos = false;
    opts.svg = false;
    opts.bom = true;
    opts.cpl = true;
    opts.name = Some("meu projeto".into());
    let report = export_pcb_fab(&board, &out, &opts).unwrap();
    let paths: Vec<&str> = report.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["meu_projeto-bom.csv", "meu_projeto-cpl.csv"]);
    assert!(out.join("meu_projeto-bom.csv").is_file());
    // O projeto original não foi alterado.
    assert!(board.is_file());
    assert_eq!(fs::read_to_string(&pro_file).unwrap(), "{}");
    // O temporário (com a cópia renomeada) é limpo ao fim.
    assert!(!temp.path().join("project").exists());
}

#[test]
fn cli_json_humano_e_codigos_de_saida() {
    let bin = env!("CARGO_BIN_EXE_teda-fab");
    let temp = tempfile::tempdir().unwrap();
    let fixture_str = fixture(LM2596).to_string_lossy().into_owned();

    // --json: sucesso, relatório parseável e arquivos no disco.
    let out_json = temp.path().join("out-json");
    let output = Command::new(bin)
        .args([
            "pcb",
            &fixture_str,
            "-o",
            &out_json.to_string_lossy(),
            "--no-gerbers",
            "--no-drill",
            "--no-pos",
            "--no-svg",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: FabReport = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report.schema, FAB_SCHEMA);
    assert!(find(&report, FabFileKind::Bom).len() == 1);
    assert!(find(&report, FabFileKind::Cpl).len() == 1);
    assert!(out_json.join("manifest.json").is_file());

    // Modo humano + --zip + .teda.
    let teda = make_teda(temp.path(), "cli");
    let out_human = temp.path().join("out-human");
    let zip_path = temp.path().join("cli.zip");
    let output = Command::new(bin)
        .args([
            "teda",
            &teda.to_string_lossy(),
            "-o",
            &out_human.to_string_lossy(),
            "--zip",
            &zip_path.to_string_lossy(),
            "--no-gerbers",
            "--no-drill",
            "--no-pos",
            "--no-svg",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("arquivos:") && stdout.contains("-bom.csv"),
        "{stdout}"
    );
    assert!(stdout.contains("manifesto sha256:"), "{stdout}");
    assert!(stdout.contains("cli.zip"), "{stdout}");
    assert!(zip_path.is_file());
    let entries = techne_core::board::zip::read(&fs::read(&zip_path).unwrap()).unwrap();
    assert!(entries.iter().any(|(name, _)| name == "manifest.json"));

    // Uso inválido -> exit 2.
    let output = Command::new(bin).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("uso:"), "{stderr}");
    let output = Command::new(bin)
        .args(["pcb", &fixture_str])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));

    // Erro de exportação -> exit 1.
    let output = Command::new(bin)
        .args([
            "pcb",
            &temp.path().join("nao-existe.kicad_pcb").to_string_lossy(),
            "-o",
            &temp.path().join("x").to_string_lossy(),
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("erro:"), "{stderr}");
}
