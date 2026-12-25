use std::path::{Path, PathBuf};

use kelvin_engine::geom::V2;
use kelvin_engine::pcb::board::Board;
use kelvin_engine::pcb::layer::{PcbLayerId, B_CU, F_CU};
use kelvin_engine::pcb::track::{BoardTrack, Track, Via, ViaType};
use kelvin_engine::pcb::{parse_board, write_board};
use techne_eda_edit::{
    apply_board_edits, apply_edits_to_pcb, edit_pcb_file, BoardEdit, EditError, EditReport,
};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tracks_and_vias.kicad_pcb")
}

fn load_board(path: &Path) -> Board {
    let text = std::fs::read_to_string(path).unwrap();
    parse_board(&text).unwrap()
}

fn counts(board: &Board) -> (usize, usize, usize, usize) {
    let mut tracks = 0;
    let mut vias = 0;
    for item in board.tracks.iter() {
        match item {
            BoardTrack::Track(_) => tracks += 1,
            BoardTrack::Via(_) => vias += 1,
        }
    }
    let nets = board.nets.iter().filter(|name| !name.is_empty()).count();
    (board.footprints.len(), tracks, vias, nets)
}

fn report_counts(report: &EditReport) -> (usize, usize, usize, usize) {
    (report.footprints, report.tracks, report.vias, report.nets)
}

fn angle_degrees_eq(a: f64, b: f64) -> bool {
    let mut delta = (a - b) % 360.0;
    if delta > 180.0 {
        delta -= 360.0;
    }
    if delta < -180.0 {
        delta += 360.0;
    }
    delta.abs() < 1e-6
}

fn track_at(board: &Board, start: [i32; 2], end: [i32; 2]) -> Option<&Track> {
    board.tracks.iter().find_map(|item| match item {
        BoardTrack::Track(track)
            if track.start
                == V2 {
                    x: start[0],
                    y: start[1],
                }
                && track.end
                    == V2 {
                        x: end[0],
                        y: end[1],
                    } =>
        {
            Some(track)
        }
        _ => None,
    })
}

fn via_at(board: &Board, at: [i32; 2]) -> Option<&Via> {
    board.tracks.iter().find_map(|item| match item {
        BoardTrack::Via(via) if via.pos == V2 { x: at[0], y: at[1] } => Some(via),
        _ => None,
    })
}

fn apply_one(board: &mut Board, edit: BoardEdit) -> Result<EditReport, EditError> {
    apply_board_edits(board, std::slice::from_ref(&edit))
}

#[test]
fn zero_edicoes_preserva_board_e_contagens() {
    let mut board = load_board(&fixture());
    let before_text = write_board(&board);
    let before = counts(&board);
    assert_eq!(before.0, 1);
    assert!(before.1 > 0 && before.2 > 0);
    assert_eq!(before.3, 2, "redes A e B da fixture");

    let report = apply_board_edits(&mut board, &[]).unwrap();
    assert_eq!(report.schema, "techne.eda.edit/1");
    assert!(report.applied.is_empty());
    assert_eq!(report_counts(&report), before);
    assert_eq!(write_board(&board), before_text);

    let (text, report2) = apply_edits_to_pcb(&fixture(), &[]).unwrap();
    assert_eq!(report2.schema, "techne.eda.edit/1");
    assert!(report2.applied.is_empty());
    assert_eq!(report_counts(&report2), before);
    let reparsed = parse_board(&text).unwrap();
    assert_eq!(counts(&reparsed), before);

    // serde do relatório mantém o schema e os campos públicos.
    let value = serde_json::to_value(&report2).unwrap();
    assert_eq!(value["schema"], "techne.eda.edit/1");
    assert_eq!(value["footprints"], before.0);
}

#[test]
fn move_footprint_posiciona_e_rotaciona_preservando_pads() {
    let mut board = load_board(&fixture());
    let initial = board.footprints[0].clone();
    assert_eq!(initial.reference(), "R1");
    assert_eq!(
        initial.pos,
        V2 {
            x: 20_000_000,
            y: 20_000_000
        }
    );
    assert_eq!(initial.pads.len(), 2);
    let original_rel: Vec<V2> = initial
        .pads
        .iter()
        .map(|pad| V2 {
            x: pad.pos.x - initial.pos.x,
            y: pad.pos.y - initial.pos.y,
        })
        .collect();

    let target = [5_000_000, 7_000_000];
    let edit = BoardEdit::MoveFootprint {
        reference: "R1".into(),
        x_nm: target[0],
        y_nm: target[1],
        rotation_deg: Some(90.0),
    };
    let report = apply_one(&mut board, edit.clone()).unwrap();
    assert_eq!(report.applied.len(), 1);
    assert_eq!(report.applied[0].index, 0);
    assert_eq!(report.applied[0].op, "move_footprint");
    assert!(!report.applied[0].detail.is_empty());

    let fp = &board.footprints[0];
    assert_eq!(
        fp.pos,
        V2 {
            x: target[0],
            y: target[1]
        }
    );
    assert!(
        angle_degrees_eq(fp.orient.degrees(), 90.0),
        "orientação = {}",
        fp.orient.degrees()
    );
    assert_eq!(fp.pads.len(), 2);
    for (pad, rel) in fp.pads.iter().zip(&original_rel) {
        let moved_rel = V2 {
            x: pad.pos.x - fp.pos.x,
            y: pad.pos.y - fp.pos.y,
        };
        let expected_len = rel.x.unsigned_abs() + rel.y.unsigned_abs();
        let actual_len = moved_rel.x.unsigned_abs() + moved_rel.y.unsigned_abs();
        assert!(
            actual_len.abs_diff(expected_len) <= 2,
            "distância do pad mudou: {moved_rel:?} vs {rel:?}"
        );
        assert!(
            moved_rel.x == 0 || moved_rel.y == 0,
            "rotação de 90° deveria alinhar o vetor aos eixos: {moved_rel:?}"
        );
    }
    let (rel_a, rel_b) = (
        V2 {
            x: fp.pads[0].pos.x - fp.pos.x,
            y: fp.pads[0].pos.y - fp.pos.y,
        },
        V2 {
            x: fp.pads[1].pos.x - fp.pos.x,
            y: fp.pads[1].pos.y - fp.pos.y,
        },
    );
    assert_eq!(rel_a.x, -rel_b.x);
    assert_eq!(rel_a.y, -rel_b.y);

    // Reescrita pelo engine e releitura preservam posição, orientação e pads.
    let (text, report2) = apply_edits_to_pcb(&fixture(), &[edit]).unwrap();
    assert_eq!(report2.footprints, 1);
    let reparsed = parse_board(&text).unwrap();
    let reread = &reparsed.footprints[0];
    assert_eq!(
        reread.pos,
        V2 {
            x: target[0],
            y: target[1]
        }
    );
    assert!(
        angle_degrees_eq(reread.orient.degrees(), 90.0),
        "orientação relida = {}",
        reread.orient.degrees()
    );
    assert_eq!(reread.pads.len(), 2);
    let reread_rel: Vec<V2> = reread
        .pads
        .iter()
        .map(|pad| V2 {
            x: pad.pos.x - reread.pos.x,
            y: pad.pos.y - reread.pos.y,
        })
        .collect();
    assert_eq!(reread_rel[0], rel_a);
    assert_eq!(reread_rel[1], rel_b);

    // Sem rotação, move apenas a posição e preserva a orientação.
    let mut board2 = load_board(&fixture());
    let report3 = apply_one(
        &mut board2,
        BoardEdit::MoveFootprint {
            reference: "R1".into(),
            x_nm: 1_000_000,
            y_nm: 2_000_000,
            rotation_deg: None,
        },
    )
    .unwrap();
    assert_eq!(report3.applied[0].op, "move_footprint");
    let fp2 = &board2.footprints[0];
    assert_eq!(
        fp2.pos,
        V2 {
            x: 1_000_000,
            y: 2_000_000
        }
    );
    assert!(angle_degrees_eq(fp2.orient.degrees(), 0.0));
    for (pad, rel) in fp2.pads.iter().zip(&original_rel) {
        assert_eq!(
            pad.pos,
            V2 {
                x: fp2.pos.x + rel.x,
                y: fp2.pos.y + rel.y
            }
        );
    }
}

#[test]
fn set_footprint_value_altera_campo_value() {
    let mut board = load_board(&fixture());
    assert_eq!(board.footprints[0].value(), "V");
    let edit = BoardEdit::SetFootprintValue {
        reference: "R1".into(),
        value: "10k".into(),
    };
    let report = apply_one(&mut board, edit.clone()).unwrap();
    assert_eq!(report.applied[0].op, "set_footprint_value");
    assert_eq!(board.footprints[0].value(), "10k");
    assert_eq!(board.footprints[0].reference(), "R1");

    let (text, _) = apply_edits_to_pcb(&fixture(), &[edit]).unwrap();
    assert!(text.contains("(property \"Value\" \"10k\""));
    let reparsed = parse_board(&text).unwrap();
    assert_eq!(reparsed.footprints[0].value(), "10k");
}

#[test]
fn add_net_add_track_add_via_e_escrita_reparseavel() {
    let mut board = load_board(&fixture());
    let before = counts(&board);
    let before_uuids: Vec<_> = board.tracks.iter().map(|item| item.uuid()).collect();

    let track_f = [1_000_000, 2_000_000];
    let track_t = [3_000_000, 4_000_000];
    let via_at_nm = [5_000_000, 6_000_000];
    let edits = vec![
        BoardEdit::AddNet {
            name: "NOVA".into(),
        },
        BoardEdit::AddTrack {
            layer: "F.Cu".into(),
            start_nm: track_f,
            end_nm: track_t,
            width_nm: 250_000,
            net: Some("NOVA".into()),
        },
        BoardEdit::AddTrack {
            layer: "B.Cu".into(),
            start_nm: [1_000_000, 2_000_000],
            end_nm: [3_000_000, 2_000_000],
            width_nm: 200_000,
            net: None,
        },
        BoardEdit::AddVia {
            at_nm: via_at_nm,
            diameter_nm: 600_000,
            drill_nm: 300_000,
            net: Some("NOVA".into()),
        },
        BoardEdit::AddVia {
            at_nm: [7_000_000, 8_000_000],
            diameter_nm: 500_000,
            drill_nm: 250_000,
            net: None,
        },
    ];
    let report = apply_board_edits(&mut board, &edits).unwrap();
    assert_eq!(report.schema, "techne.eda.edit/1");
    assert_eq!(report.applied.len(), edits.len());
    for (index, (applied, edit)) in report.applied.iter().zip(&edits).enumerate() {
        assert_eq!(applied.index, index);
        assert_eq!(applied.op, edit.op_name());
        assert!(!applied.detail.is_empty());
    }
    assert_eq!(
        report
            .applied
            .iter()
            .map(|a| a.op.as_str())
            .collect::<Vec<_>>(),
        vec!["add_net", "add_track", "add_track", "add_via", "add_via"]
    );
    let expected = (before.0, before.1 + 2, before.2 + 2, before.3 + 1);
    assert_eq!(report_counts(&report), expected);
    assert_eq!(counts(&board), expected);

    let nova_code = board
        .nets
        .iter()
        .position(|name| name == "NOVA")
        .expect("rede NOVA") as i32;
    assert_eq!(board.net_name(nova_code), "NOVA");

    let track = track_at(&board, track_f, track_t).expect("trilha F.Cu");
    assert_eq!(track.layer, F_CU);
    assert_eq!(track.width, 250_000);
    assert_eq!(track.net, nova_code);
    assert!(track.mid.is_none());
    assert!(!before_uuids.contains(&track.uuid));

    let track_b =
        track_at(&board, [1_000_000, 2_000_000], [3_000_000, 2_000_000]).expect("trilha B.Cu");
    assert_eq!(track_b.layer, B_CU);
    assert_eq!(track_b.width, 200_000);
    assert_eq!(track_b.net, 0);
    assert!(!before_uuids.contains(&track_b.uuid));
    assert_ne!(track.uuid, track_b.uuid);

    let via = via_at(&board, via_at_nm).expect("via F.Cu-B.Cu");
    assert_eq!(via.via_type, ViaType::Through);
    assert_eq!(via.net, nova_code);
    assert_eq!(
        via.padstack.drill.size,
        V2 {
            x: 300_000,
            y: 300_000
        }
    );
    assert_eq!(via.padstack.drill.start, F_CU);
    assert_eq!(via.padstack.drill.end, B_CU);
    assert_eq!(
        via.padstack.copper_layer(F_CU).shape.size,
        V2 {
            x: 600_000,
            y: 600_000
        }
    );
    assert_eq!(via.layer_pair(), (F_CU, B_CU));
    assert!(!before_uuids.contains(&via.uuid));
    assert_ne!(via.uuid, track.uuid);

    let via_no_net = via_at(&board, [7_000_000, 8_000_000]).expect("via sem rede");
    assert_eq!(via_no_net.net, 0);
    assert_eq!(via_no_net.padstack.drill.size.y, 250_000);
    assert_eq!(via_no_net.padstack.copper_layer(F_CU).shape.size.x, 500_000);

    // Texto reescrito pelo engine reparseia e mantém as mudanças.
    let (text, report2) = apply_edits_to_pcb(&fixture(), &edits).unwrap();
    let reparsed = parse_board(&text).unwrap();
    assert_eq!(counts(&reparsed), expected);
    assert_eq!(report_counts(&report2), expected);
    assert_eq!(reparsed.footprints[0].reference(), "R1");

    let reparsed_nova = reparsed
        .nets
        .iter()
        .position(|name| name == "NOVA")
        .expect("rede NOVA reparseada") as i32;
    let rt = track_at(&reparsed, track_f, track_t).expect("trilha reparseada");
    assert_eq!(rt.layer, F_CU);
    assert_eq!(rt.width, 250_000);
    assert_eq!(reparsed.net_name(rt.net), "NOVA");
    assert_eq!(rt.net, reparsed_nova);
    let rb = track_at(&reparsed, [1_000_000, 2_000_000], [3_000_000, 2_000_000])
        .expect("trilha B.Cu reparseada");
    assert_eq!(rb.layer, B_CU);
    assert_eq!(rb.net, 0);
    let rv = via_at(&reparsed, via_at_nm).expect("via reparseada");
    assert_eq!(rv.net, reparsed_nova);
    assert_eq!(
        rv.padstack.drill.size,
        V2 {
            x: 300_000,
            y: 300_000
        }
    );
    assert_eq!(
        rv.padstack
            .copper_layer(PcbLayerId::name_to_layer("F.Cu").unwrap())
            .shape
            .size,
        V2 {
            x: 600_000,
            y: 600_000
        }
    );
    let rvn = via_at(&reparsed, [7_000_000, 8_000_000]).expect("via sem rede reparseada");
    assert_eq!(rvn.net, 0);
}

#[test]
fn erros_de_validacao_sao_tipados_e_nao_mutam_o_board() {
    let mut board = load_board(&fixture());
    let baseline = write_board(&board);
    let baseline_counts = counts(&board);

    assert_eq!(
        apply_one(
            &mut board,
            BoardEdit::MoveFootprint {
                reference: "R404".into(),
                x_nm: 0,
                y_nm: 0,
                rotation_deg: None,
            },
        )
        .unwrap_err(),
        EditError::UnknownReference("R404".into())
    );
    assert_eq!(
        apply_one(
            &mut board,
            BoardEdit::SetFootprintValue {
                reference: "R404".into(),
                value: "x".into(),
            },
        )
        .unwrap_err(),
        EditError::UnknownReference("R404".into())
    );

    assert_eq!(
        apply_one(
            &mut board,
            BoardEdit::AddNet {
                name: String::new(),
            },
        )
        .unwrap_err(),
        EditError::InvalidArgument("o nome da rede não pode ser vazio".into())
    );
    assert!(matches!(
        apply_one(&mut board, BoardEdit::AddNet { name: "   ".into() },).unwrap_err(),
        EditError::InvalidArgument(_)
    ));
    assert!(matches!(
        apply_one(&mut board, BoardEdit::AddNet { name: "A".into() },).unwrap_err(),
        EditError::InvalidArgument(_)
    ));

    for bad_layer in ["F.SilkS", "In1.Cu", "NaoExiste.Cu"] {
        let err = apply_one(
            &mut board,
            BoardEdit::AddTrack {
                layer: bad_layer.into(),
                start_nm: [0, 0],
                end_nm: [1, 0],
                width_nm: 100_000,
                net: None,
            },
        )
        .unwrap_err();
        assert_eq!(err, EditError::UnknownLayer(bad_layer.into()));
    }
    assert!(matches!(
        apply_one(
            &mut board,
            BoardEdit::AddTrack {
                layer: "F.Cu".into(),
                start_nm: [0, 0],
                end_nm: [1, 0],
                width_nm: 0,
                net: None,
            },
        )
        .unwrap_err(),
        EditError::InvalidArgument(_)
    ));
    assert!(matches!(
        apply_one(
            &mut board,
            BoardEdit::AddTrack {
                layer: "F.Cu".into(),
                start_nm: [0, 0],
                end_nm: [0, 0],
                width_nm: 100_000,
                net: None,
            },
        )
        .unwrap_err(),
        EditError::InvalidArgument(_)
    ));
    assert_eq!(
        apply_one(
            &mut board,
            BoardEdit::AddTrack {
                layer: "F.Cu".into(),
                start_nm: [0, 0],
                end_nm: [1, 0],
                width_nm: 100_000,
                net: Some("GHOST".into()),
            },
        )
        .unwrap_err(),
        EditError::UnknownNet("GHOST".into())
    );
    assert_eq!(
        apply_one(
            &mut board,
            BoardEdit::AddTrack {
                layer: "F.Cu".into(),
                start_nm: [0, 0],
                end_nm: [1, 0],
                width_nm: 100_000,
                net: Some(String::new()),
            },
        )
        .unwrap_err(),
        EditError::UnknownNet(String::new())
    );

    for (diameter, drill) in [(600_000, 600_000), (500_000, 600_000), (600_000, 0), (0, 0)] {
        let err = apply_one(
            &mut board,
            BoardEdit::AddVia {
                at_nm: [0, 0],
                diameter_nm: diameter,
                drill_nm: drill,
                net: None,
            },
        )
        .unwrap_err();
        assert!(matches!(err, EditError::InvalidArgument(_)), "{err:?}");
    }
    assert_eq!(
        apply_one(
            &mut board,
            BoardEdit::AddVia {
                at_nm: [0, 0],
                diameter_nm: 600_000,
                drill_nm: 300_000,
                net: Some("GHOST".into()),
            },
        )
        .unwrap_err(),
        EditError::UnknownNet("GHOST".into())
    );

    for rotation in [f64::NAN, f64::INFINITY] {
        assert!(matches!(
            apply_one(
                &mut board,
                BoardEdit::MoveFootprint {
                    reference: "R1".into(),
                    x_nm: 0,
                    y_nm: 0,
                    rotation_deg: Some(rotation),
                },
            )
            .unwrap_err(),
            EditError::InvalidArgument(_)
        ));
    }

    assert_eq!(write_board(&board), baseline);
    assert_eq!(counts(&board), baseline_counts);
}

#[test]
fn transacionalidade_mantem_board_original_em_falha() {
    let mut board = load_board(&fixture());
    let baseline = write_board(&board);
    let baseline_counts = counts(&board);
    let original_pos = board.footprints[0].pos;
    let original_orient = board.footprints[0].orient;

    let err = apply_board_edits(
        &mut board,
        &[
            BoardEdit::MoveFootprint {
                reference: "R1".into(),
                x_nm: 1_000_000,
                y_nm: 1_000_000,
                rotation_deg: Some(45.0),
            },
            BoardEdit::SetFootprintValue {
                reference: "R1".into(),
                value: "novo".into(),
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
    assert_eq!(err, EditError::UnknownReference("NAO_EXISTE".into()));
    assert_eq!(board.footprints[0].pos, original_pos);
    assert_eq!(board.footprints[0].orient, original_orient);
    assert_eq!(board.footprints[0].value(), "V");
    assert_eq!(write_board(&board), baseline);
    assert_eq!(counts(&board), baseline_counts);

    let err = apply_board_edits(
        &mut board,
        &[
            BoardEdit::AddNet { name: "TMP".into() },
            BoardEdit::AddTrack {
                layer: "F.Cu".into(),
                start_nm: [0, 0],
                end_nm: [1_000_000, 0],
                width_nm: 150_000,
                net: Some("TMP".into()),
            },
            BoardEdit::AddVia {
                at_nm: [2_000_000, 0],
                diameter_nm: 400_000,
                drill_nm: 400_000,
                net: Some("TMP".into()),
            },
        ],
    )
    .unwrap_err();
    assert!(matches!(err, EditError::InvalidArgument(_)));
    assert!(!board.nets.iter().any(|name| name == "TMP"));
    assert_eq!(write_board(&board), baseline);
    assert_eq!(counts(&board), baseline_counts);
}

#[test]
fn edit_pcb_file_grava_atomicamente_sem_alterar_original() {
    let input = fixture();
    let input_before = std::fs::read(&input).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("saida").join("editado.kicad_pcb");
    let edits = vec![
        BoardEdit::MoveFootprint {
            reference: "R1".into(),
            x_nm: 8_000_000,
            y_nm: 9_000_000,
            rotation_deg: Some(180.0),
        },
        BoardEdit::SetFootprintValue {
            reference: "R1".into(),
            value: "22k".into(),
        },
        BoardEdit::AddNet {
            name: "EDIT".into(),
        },
        BoardEdit::AddTrack {
            layer: "F.Cu".into(),
            start_nm: [1_000_000, 1_000_000],
            end_nm: [4_000_000, 1_000_000],
            width_nm: 300_000,
            net: Some("EDIT".into()),
        },
        BoardEdit::AddVia {
            at_nm: [4_000_000, 1_000_000],
            diameter_nm: 700_000,
            drill_nm: 350_000,
            net: Some("EDIT".into()),
        },
    ];
    let report = edit_pcb_file(&input, &output, &edits).unwrap();
    assert_eq!(report.schema, "techne.eda.edit/1");
    assert_eq!(report.applied.len(), edits.len());
    assert_eq!(std::fs::read(&input).unwrap(), input_before);
    assert!(output.is_file());
    assert_ne!(std::fs::read(&output).unwrap(), input_before);

    // Só o arquivo final; nenhum temporário .tmp sobrou no diretório.
    let names: Vec<String> = std::fs::read_dir(output.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["editado.kicad_pcb".to_string()]);

    let board = load_board(&output);
    assert_eq!(counts(&board), report_counts(&report));
    let fp = &board.footprints[0];
    assert_eq!(
        fp.pos,
        V2 {
            x: 8_000_000,
            y: 9_000_000
        }
    );
    assert!(angle_degrees_eq(fp.orient.degrees(), 180.0));
    assert_eq!(fp.value(), "22k");
    let nova = board.nets.iter().position(|n| n == "EDIT").unwrap() as i32;
    let track = track_at(&board, [1_000_000, 1_000_000], [4_000_000, 1_000_000]).unwrap();
    assert_eq!(track.net, nova);
    assert_eq!(track.width, 300_000);
    let via = via_at(&board, [4_000_000, 1_000_000]).unwrap();
    assert_eq!(via.net, nova);
    assert_eq!(
        via.padstack.drill.size,
        V2 {
            x: 350_000,
            y: 350_000
        }
    );
    assert_eq!(
        via.padstack.copper_layer(F_CU).shape.size,
        V2 {
            x: 700_000,
            y: 700_000
        }
    );

    // Falha não toca no destino existente nem deixa temporário.
    let dir2 = tempfile::tempdir().unwrap();
    let existing = dir2.path().join("existente.kicad_pcb");
    std::fs::write(&existing, b"SENTINELA").unwrap();
    let err = edit_pcb_file(
        &input,
        &existing,
        &[BoardEdit::MoveFootprint {
            reference: "R404".into(),
            x_nm: 0,
            y_nm: 0,
            rotation_deg: None,
        }],
    )
    .unwrap_err();
    assert_eq!(err, EditError::UnknownReference("R404".into()));
    assert_eq!(std::fs::read(&existing).unwrap(), b"SENTINELA");
    let leftovers: Vec<String> = std::fs::read_dir(dir2.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(leftovers, vec!["existente.kicad_pcb".to_string()]);
}

#[test]
fn erros_de_io_e_parse_sao_classificados() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("nao_existe.kicad_pcb");
    assert!(matches!(
        apply_edits_to_pcb(&missing, &[]).unwrap_err(),
        EditError::Io(_)
    ));

    let broken = dir.path().join("quebrado.kicad_pcb");
    std::fs::write(
        &broken,
        "(kicad_pcb (version 20260206) (layers (0 \"F.Cu\")",
    )
    .unwrap();
    assert!(matches!(
        apply_edits_to_pcb(&broken, &[]).unwrap_err(),
        EditError::Parse(_)
    ));
    assert!(matches!(
        edit_pcb_file(&broken, &dir.path().join("saida.kicad_pcb"), &[]).unwrap_err(),
        EditError::Parse(_)
    ));
}

#[test]
fn serde_das_operacoes_tipadas() {
    let edits = [
        BoardEdit::MoveFootprint {
            reference: "R1".into(),
            x_nm: 1,
            y_nm: 2,
            rotation_deg: Some(45.0),
        },
        BoardEdit::SetFootprintValue {
            reference: "R1".into(),
            value: "10k".into(),
        },
        BoardEdit::AddNet { name: "N".into() },
        BoardEdit::AddTrack {
            layer: "F.Cu".into(),
            start_nm: [0, 0],
            end_nm: [1, 1],
            width_nm: 100_000,
            net: Some("N".into()),
        },
        BoardEdit::AddVia {
            at_nm: [0, 0],
            diameter_nm: 600_000,
            drill_nm: 300_000,
            net: None,
        },
    ];
    let expected_ops = [
        "move_footprint",
        "set_footprint_value",
        "add_net",
        "add_track",
        "add_via",
    ];
    for (edit, op) in edits.iter().zip(expected_ops) {
        let value = serde_json::to_value(edit).unwrap();
        assert_eq!(value["op"], op);
        let back: BoardEdit = serde_json::from_value(value).unwrap();
        assert_eq!(&back, edit);
    }
}
