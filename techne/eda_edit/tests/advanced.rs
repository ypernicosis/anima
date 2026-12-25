use std::path::{Path, PathBuf};
use std::process::Command;

use kelvin_engine::geom::point_shapes::PointShapes;
use kelvin_engine::geom::V2;
use kelvin_engine::kiid::Kiid;
use kelvin_engine::pcb::board::Board;
use kelvin_engine::pcb::item::Drawing;
use kelvin_engine::pcb::layer::{Lset, B_CU, F_CU};
use kelvin_engine::pcb::point::Point;
use kelvin_engine::pcb::polyline::LineChain;
use kelvin_engine::pcb::shared::Shared;
use kelvin_engine::pcb::text::FieldId;
use kelvin_engine::pcb::track::BoardTrack;
use kelvin_engine::pcb::zone::Zone;
use kelvin_engine::pcb::{parse_board, write_board};
use techne_eda_edit::teda::{
    apply_edit_to_teda, apply_edits_to_teda, current_teda_board_text, edits_from_teda,
};
use techne_eda_edit::{apply_board_edits, apply_edits_to_pcb, BoardEdit, EditError, EditReport};
use techne_teda::TedaProject;

const TRACK_UUID: &str = "c65a379b-409b-44ba-86b4-e7f68e8dff79";
const TRACK_UUID_SEM_HIFENS: &str = "c65a379b409b44ba86b4e7f68e8dff79";
const OTHER_TRACK_UUID: &str = "b3902df5-271e-40c1-8f35-3dcee61a2579";
const VIA_UUID: &str = "5f57737a-0e95-4b12-8354-aca3bbfa85d0";
const DRAWING_UUID: &str = "0f045777-2cde-481f-874e-6df94f57cd63";
const FOOTPRINT_UUID: &str = "a503c539-8408-4926-839b-b1a4610d1d73";
const SECOND_FOOTPRINT_UUID: &str = "22222222-3333-4444-8555-666666666666";
const ZONE_UUID: &str = "11111111-2222-4333-8444-555555555555";
const POINT_UUID: &str = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee";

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

fn apply_one(board: &mut Board, edit: BoardEdit) -> Result<EditReport, EditError> {
    apply_board_edits(board, std::slice::from_ref(&edit))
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

fn find_track<'a>(board: &'a Board, uuid: &str) -> Option<&'a kelvin_engine::pcb::track::Track> {
    let kiid = Kiid::parse(uuid).unwrap();
    board.tracks.iter().find_map(|item| match item {
        BoardTrack::Track(track) if track.uuid == kiid => Some(track),
        _ => None,
    })
}

fn find_via<'a>(board: &'a Board, uuid: &str) -> Option<&'a kelvin_engine::pcb::track::Via> {
    let kiid = Kiid::parse(uuid).unwrap();
    board.tracks.iter().find_map(|item| match item {
        BoardTrack::Via(via) if via.uuid == kiid => Some(via),
        _ => None,
    })
}

fn net_code(board: &Board, name: &str) -> i32 {
    board
        .nets
        .iter()
        .position(|existing| existing == name)
        .unwrap() as i32
}

fn board_with_zone_and_point() -> Board {
    let mut board = load_board(&fixture());
    let mut zone = Zone::new();
    zone.uuid = Kiid::parse(ZONE_UUID).unwrap();
    zone.layers = Lset::of(&[F_CU]);
    zone.outline.push(LineChain {
        points: vec![
            V2 {
                x: 1_000_000,
                y: 1_000_000,
            },
            V2 {
                x: 4_000_000,
                y: 1_000_000,
            },
            V2 {
                x: 4_000_000,
                y: 4_000_000,
            },
            V2 {
                x: 1_000_000,
                y: 4_000_000,
            },
        ],
        shapes: PointShapes::plain(4),
        arcs: Vec::new(),
        closed: true,
    });
    board.zones.push(Shared::new(zone));
    board.points.push(Point {
        pos: V2 {
            x: 5_000_000,
            y: 5_000_000,
        },
        size: 500_000,
        layer: F_CU,
        locked: false,
        uuid: Kiid::parse(POINT_UUID).unwrap(),
    });
    board
}

#[test]
fn remove_item_por_uuid_remove_trilha_via_desenho_pegada_zona_e_ponto() {
    let mut board = load_board(&fixture());
    let before = counts(&board);
    let drawings_before = board.drawings.len();
    assert_eq!(drawings_before, 4);

    // Trilha com UUID sem hífens (aceito pelo parser do KiCad).
    let rep = apply_one(
        &mut board,
        BoardEdit::RemoveItem {
            uuid: TRACK_UUID_SEM_HIFENS.into(),
        },
    )
    .unwrap();
    assert_eq!(rep.applied[0].op, "remove_item");
    assert_eq!(
        report_counts(&rep),
        (before.0, before.1 - 1, before.2, before.3)
    );
    assert!(find_track(&board, TRACK_UUID).is_none());
    assert_eq!(counts(&board), report_counts(&rep));

    // Via pelo UUID com hífens.
    let rep = apply_one(
        &mut board,
        BoardEdit::RemoveItem {
            uuid: VIA_UUID.into(),
        },
    )
    .unwrap();
    assert_eq!(
        report_counts(&rep),
        (before.0, before.1 - 1, before.2 - 1, before.3)
    );
    assert!(find_via(&board, VIA_UUID).is_none());

    // Desenho da placa.
    let rep = apply_one(
        &mut board,
        BoardEdit::RemoveItem {
            uuid: DRAWING_UUID.into(),
        },
    )
    .unwrap();
    assert_eq!(rep.applied[0].op, "remove_item");
    assert_eq!(board.drawings.len(), drawings_before - 1);
    let removed = Kiid::parse(DRAWING_UUID).unwrap();
    assert!(board
        .drawings
        .iter()
        .all(|drawing| drawing.uuid() != removed));
    assert_eq!(counts(&board), report_counts(&rep));

    // Pegada inteira pelo UUID da pegada.
    let rep = apply_one(
        &mut board,
        BoardEdit::RemoveItem {
            uuid: FOOTPRINT_UUID.into(),
        },
    )
    .unwrap();
    assert_eq!(rep.footprints, 0);
    assert!(board.footprints.is_empty());
    assert_eq!(counts(&board), report_counts(&rep));

    // Zona e ponto (construídos sobre a fixture para exercitar os dois tipos).
    let zoned = board_with_zone_and_point();
    assert_eq!(zoned.zones.len(), 1);
    assert_eq!(zoned.points.len(), 1);
    let text_before = write_board(&zoned);
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("com_zona_ponto.kicad_pcb");
    std::fs::write(&source, text_before).unwrap();
    let (text, rep) = apply_edits_to_pcb(
        &source,
        &[
            BoardEdit::RemoveItem {
                uuid: ZONE_UUID.into(),
            },
            BoardEdit::RemoveItem {
                uuid: POINT_UUID.into(),
            },
        ],
    )
    .unwrap();
    assert_eq!(rep.applied.len(), 2);
    assert_eq!(rep.applied[0].op, "remove_item");
    assert_eq!(rep.applied[1].op, "remove_item");
    let reparsed = parse_board(&text).unwrap();
    assert!(reparsed.zones.is_empty());
    assert!(reparsed.points.is_empty());
    assert_eq!(counts(&reparsed), counts(&zoned));

    // A remoção de trilha/via/desenho/pegada sobrevive à reescrita/reparse.
    let (text, rep) = apply_edits_to_pcb(
        &fixture(),
        &[
            BoardEdit::RemoveItem {
                uuid: TRACK_UUID.into(),
            },
            BoardEdit::RemoveItem {
                uuid: VIA_UUID.into(),
            },
            BoardEdit::RemoveItem {
                uuid: DRAWING_UUID.into(),
            },
            BoardEdit::RemoveItem {
                uuid: FOOTPRINT_UUID.into(),
            },
        ],
    )
    .unwrap();
    let reparsed = parse_board(&text).unwrap();
    assert_eq!(
        report_counts(&rep),
        (before.0 - 1, before.1 - 1, before.2 - 1, before.3)
    );
    assert_eq!(counts(&reparsed), report_counts(&rep));
    assert_eq!(reparsed.drawings.len(), drawings_before - 1);
    assert_eq!(reparsed.drawings.len(), 3);
}

#[test]
fn remove_item_rejeita_uuid_invalido_inexistente_e_batch_falho_nao_muta() {
    let mut board = load_board(&fixture());
    let baseline = write_board(&board);
    let baseline_counts = counts(&board);

    let err = apply_one(
        &mut board,
        BoardEdit::RemoveItem {
            uuid: "nao-e-uuid".into(),
        },
    )
    .unwrap_err();
    assert!(matches!(err, EditError::InvalidArgument(_)), "{err:?}");

    let missing = "deadbeef-dead-4ead-8ead-deadbeefdead";
    let err = apply_one(
        &mut board,
        BoardEdit::RemoveItem {
            uuid: missing.into(),
        },
    )
    .unwrap_err();
    assert_eq!(err, EditError::UnknownItem(missing.into()));
    assert!(err.to_string().contains(missing));

    // UUID interno da pegada (pad) não é removido por RemoveItem.
    let pad_uuid = "7c936473-e5ff-4196-868b-671f90b241e9";
    let err = apply_one(
        &mut board,
        BoardEdit::RemoveItem {
            uuid: pad_uuid.into(),
        },
    )
    .unwrap_err();
    assert_eq!(err, EditError::UnknownItem(pad_uuid.into()));

    let err = apply_board_edits(
        &mut board,
        &[
            BoardEdit::SetTrackWidth {
                uuid: TRACK_UUID.into(),
                width_nm: 500_000,
            },
            BoardEdit::RemoveFootprint {
                reference: "R1".into(),
            },
            BoardEdit::RemoveItem {
                uuid: missing.into(),
            },
        ],
    )
    .unwrap_err();
    assert_eq!(err, EditError::UnknownItem(missing.into()));
    assert_eq!(write_board(&board), baseline);
    assert_eq!(counts(&board), baseline_counts);
    assert_eq!(board.footprints.len(), 1);
}

#[test]
fn remove_footprint_por_referencia_remove_primeira_e_rejeita_desconhecida() {
    let mut board = load_board(&fixture());
    let before = counts(&board);

    let err = apply_one(
        &mut board,
        BoardEdit::RemoveFootprint {
            reference: "R404".into(),
        },
    )
    .unwrap_err();
    assert_eq!(err, EditError::UnknownReference("R404".into()));

    let rep = apply_one(
        &mut board,
        BoardEdit::RemoveFootprint {
            reference: "R1".into(),
        },
    )
    .unwrap();
    assert_eq!(rep.applied[0].op, "remove_footprint");
    assert_eq!(rep.footprints, before.0 - 1);
    assert_eq!(rep.tracks, before.1);
    assert_eq!(rep.vias, before.2);
    assert_eq!(rep.nets, before.3);
    assert!(board.footprints.is_empty());

    let (text, _) = apply_edits_to_pcb(
        &fixture(),
        &[BoardEdit::RemoveFootprint {
            reference: "R1".into(),
        }],
    )
    .unwrap();
    let reparsed = parse_board(&text).unwrap();
    assert!(reparsed.footprints.is_empty());
    assert_eq!(counts(&reparsed).1, before.1);
    assert_eq!(counts(&reparsed).2, before.2);

    // Com referências duplicadas, RemoveFootprint remove a primeira
    // ocorrência (mesma regra de footprint_index).
    let mut dup = load_board(&fixture());
    let mut second = (*dup.footprints[0]).clone();
    second.uuid = Kiid::parse(SECOND_FOOTPRINT_UUID).unwrap();
    dup.footprints.push(second.into());
    assert_eq!(dup.footprints.len(), 2);
    apply_one(
        &mut dup,
        BoardEdit::RemoveFootprint {
            reference: "R1".into(),
        },
    )
    .unwrap();
    assert_eq!(dup.footprints.len(), 1);
    assert_eq!(
        dup.footprints[0].uuid,
        Kiid::parse(SECOND_FOOTPRINT_UUID).unwrap()
    );
}

#[test]
fn set_footprint_reference_renomeia_e_rejeita_vazio_e_duplicada() {
    let mut board = load_board(&fixture());
    let baseline = write_board(&board);

    assert!(matches!(
        apply_one(
            &mut board,
            BoardEdit::SetFootprintReference {
                reference: "R1".into(),
                new_reference: String::new(),
            },
        )
        .unwrap_err(),
        EditError::InvalidArgument(_)
    ));
    assert!(matches!(
        apply_one(
            &mut board,
            BoardEdit::SetFootprintReference {
                reference: "R1".into(),
                new_reference: "   ".into(),
            },
        )
        .unwrap_err(),
        EditError::InvalidArgument(_)
    ));
    assert_eq!(
        apply_one(
            &mut board,
            BoardEdit::SetFootprintReference {
                reference: "R404".into(),
                new_reference: "R2".into(),
            },
        )
        .unwrap_err(),
        EditError::UnknownReference("R404".into())
    );
    assert_eq!(write_board(&board), baseline);

    let edit = BoardEdit::SetFootprintReference {
        reference: "R1".into(),
        new_reference: "R2".into(),
    };
    let rep = apply_one(&mut board, edit.clone()).unwrap();
    assert_eq!(rep.applied[0].op, "set_footprint_reference");
    assert_eq!(board.footprints[0].reference(), "R2");
    assert_eq!(counts(&board).0, 1);

    let (text, _) = apply_edits_to_pcb(&fixture(), &[edit]).unwrap();
    assert!(text.contains("(property \"Reference\" \"R2\""));
    let reparsed = parse_board(&text).unwrap();
    assert_eq!(reparsed.footprints[0].reference(), "R2");

    // Unicidade é case-insensitive entre pegadas diferentes.
    let mut two = load_board(&fixture());
    let mut second = (*two.footprints[0]).clone();
    second.uuid = Kiid::parse(SECOND_FOOTPRINT_UUID).unwrap();
    second
        .fields
        .iter_mut()
        .find(|field| field.id == FieldId::Reference)
        .unwrap()
        .text
        .base
        .text = "R2".into();
    two.footprints.push(second.into());
    assert!(matches!(
        apply_one(
            &mut two,
            BoardEdit::SetFootprintReference {
                reference: "R1".into(),
                new_reference: "r2".into(),
            },
        )
        .unwrap_err(),
        EditError::InvalidArgument(_)
    ));
    assert_eq!(two.footprints[0].reference(), "R1");

    // Mudar apenas maiúsculas/minúsculas da própria pegada é permitido.
    let rep = apply_one(
        &mut two,
        BoardEdit::SetFootprintReference {
            reference: "R1".into(),
            new_reference: "r1".into(),
        },
    )
    .unwrap();
    assert_eq!(rep.applied[0].op, "set_footprint_reference");
    assert_eq!(two.footprints[0].reference(), "r1");
    assert!(matches!(
        apply_one(
            &mut two,
            BoardEdit::SetFootprintReference {
                reference: "R2".into(),
                new_reference: "R1".into(),
            },
        )
        .unwrap_err(),
        EditError::InvalidArgument(_)
    ));
}

#[test]
fn set_track_width_e_set_track_net_validam_e_reparseiam() {
    let mut board = load_board(&fixture());
    let before = counts(&board);
    let b_code = net_code(&board, "B");
    let a_code = net_code(&board, "A");

    // Largura: UUID sem hífens, validação e rejeição de via/desconhecido.
    let rep = apply_one(
        &mut board,
        BoardEdit::SetTrackWidth {
            uuid: TRACK_UUID_SEM_HIFENS.into(),
            width_nm: 400_000,
        },
    )
    .unwrap();
    assert_eq!(rep.applied[0].op, "set_track_width");
    assert_eq!(find_track(&board, TRACK_UUID).unwrap().width, 400_000);
    for width in [0, -1] {
        assert!(matches!(
            apply_one(
                &mut board,
                BoardEdit::SetTrackWidth {
                    uuid: TRACK_UUID.into(),
                    width_nm: width,
                },
            )
            .unwrap_err(),
            EditError::InvalidArgument(_)
        ));
    }
    assert_eq!(
        apply_one(
            &mut board,
            BoardEdit::SetTrackWidth {
                uuid: VIA_UUID.into(),
                width_nm: 100_000,
            },
        )
        .unwrap_err(),
        EditError::UnknownItem(VIA_UUID.into())
    );
    let missing = "deadbeef-dead-4ead-8ead-deadbeefdead";
    assert_eq!(
        apply_one(
            &mut board,
            BoardEdit::SetTrackWidth {
                uuid: missing.into(),
                width_nm: 100_000,
            },
        )
        .unwrap_err(),
        EditError::UnknownItem(missing.into())
    );
    assert!(matches!(
        apply_one(
            &mut board,
            BoardEdit::SetTrackWidth {
                uuid: "xx".into(),
                width_nm: 100_000,
            },
        )
        .unwrap_err(),
        EditError::InvalidArgument(_)
    ));

    // Rede: Some existente, None limpa, Some inexistente dá UnknownNet.
    let rep = apply_one(
        &mut board,
        BoardEdit::SetTrackNet {
            uuid: TRACK_UUID.into(),
            net: Some("B".into()),
        },
    )
    .unwrap();
    assert_eq!(rep.applied[0].op, "set_track_net");
    assert_eq!(find_track(&board, TRACK_UUID).unwrap().net, b_code);
    assert_eq!(
        apply_one(
            &mut board,
            BoardEdit::SetTrackNet {
                uuid: TRACK_UUID.into(),
                net: Some("GHOST".into()),
            },
        )
        .unwrap_err(),
        EditError::UnknownNet("GHOST".into())
    );
    assert_eq!(
        apply_one(
            &mut board,
            BoardEdit::SetTrackNet {
                uuid: TRACK_UUID.into(),
                net: Some(String::new()),
            },
        )
        .unwrap_err(),
        EditError::UnknownNet(String::new())
    );
    assert_eq!(
        apply_one(
            &mut board,
            BoardEdit::SetTrackNet {
                uuid: DRAWING_UUID.into(),
                net: Some("A".into()),
            },
        )
        .unwrap_err(),
        EditError::UnknownItem(DRAWING_UUID.into())
    );
    apply_one(
        &mut board,
        BoardEdit::SetTrackNet {
            uuid: TRACK_UUID.into(),
            net: None,
        },
    )
    .unwrap();
    assert_eq!(find_track(&board, TRACK_UUID).unwrap().net, 0);
    assert_eq!(counts(&board), before);

    // Via também aceita SetTrackNet (Some e None).
    let rep = apply_one(
        &mut board,
        BoardEdit::SetTrackNet {
            uuid: VIA_UUID.into(),
            net: Some("A".into()),
        },
    )
    .unwrap();
    assert_eq!(rep.applied[0].op, "set_track_net");
    assert_eq!(find_via(&board, VIA_UUID).unwrap().net, a_code);
    apply_one(
        &mut board,
        BoardEdit::SetTrackNet {
            uuid: VIA_UUID.into(),
            net: None,
        },
    )
    .unwrap();
    assert_eq!(find_via(&board, VIA_UUID).unwrap().net, 0);

    // Batch reescrito/reparseado e determinístico.
    let edits = vec![
        BoardEdit::SetTrackWidth {
            uuid: TRACK_UUID.into(),
            width_nm: 500_000,
        },
        BoardEdit::SetTrackNet {
            uuid: TRACK_UUID.into(),
            net: Some("B".into()),
        },
        BoardEdit::SetTrackNet {
            uuid: VIA_UUID.into(),
            net: Some("A".into()),
        },
        BoardEdit::SetViaSize {
            uuid: VIA_UUID.into(),
            diameter_nm: 800_000,
            drill_nm: 400_000,
        },
        BoardEdit::SetTrackNet {
            uuid: OTHER_TRACK_UUID.into(),
            net: None,
        },
    ];
    let (text1, rep1) = apply_edits_to_pcb(&fixture(), &edits).unwrap();
    let (text2, _) = apply_edits_to_pcb(&fixture(), &edits).unwrap();
    assert_eq!(text1, text2);
    assert_eq!(rep1.applied.len(), edits.len());
    assert_eq!(counts(&parse_board(&text1).unwrap()), before);

    let reparsed = parse_board(&text1).unwrap();
    let track = find_track(&reparsed, TRACK_UUID).unwrap();
    assert_eq!(track.width, 500_000);
    assert_eq!(reparsed.net_name(track.net), "B");
    let via = find_via(&reparsed, VIA_UUID).unwrap();
    assert_eq!(reparsed.net_name(via.net), "A");
    assert_eq!(
        via.padstack.copper_layer(F_CU).shape.size,
        V2 {
            x: 800_000,
            y: 800_000
        }
    );
    assert_eq!(
        via.padstack.drill.size,
        V2 {
            x: 400_000,
            y: 400_000
        }
    );
    assert_eq!(find_track(&reparsed, OTHER_TRACK_UUID).unwrap().net, 0);
}

#[test]
fn set_via_size_valida_e_reparseia() {
    let mut board = load_board(&fixture());
    let baseline = write_board(&board);
    let before_counts = counts(&board);

    for (diameter, drill) in [
        (600_000, 600_000),
        (500_000, 600_000),
        (600_000, 0),
        (0, 0),
        (-100, -200),
    ] {
        assert!(matches!(
            apply_one(
                &mut board,
                BoardEdit::SetViaSize {
                    uuid: VIA_UUID.into(),
                    diameter_nm: diameter,
                    drill_nm: drill,
                },
            )
            .unwrap_err(),
            EditError::InvalidArgument(_)
        ));
    }
    assert_eq!(
        apply_one(
            &mut board,
            BoardEdit::SetViaSize {
                uuid: TRACK_UUID.into(),
                diameter_nm: 800_000,
                drill_nm: 400_000,
            },
        )
        .unwrap_err(),
        EditError::UnknownItem(TRACK_UUID.into())
    );
    let missing = "deadbeef-dead-4ead-8ead-deadbeefdead";
    assert_eq!(
        apply_one(
            &mut board,
            BoardEdit::SetViaSize {
                uuid: missing.into(),
                diameter_nm: 800_000,
                drill_nm: 400_000,
            },
        )
        .unwrap_err(),
        EditError::UnknownItem(missing.into())
    );
    assert!(matches!(
        apply_one(
            &mut board,
            BoardEdit::SetViaSize {
                uuid: "nao-e-uuid".into(),
                diameter_nm: 800_000,
                drill_nm: 400_000,
            },
        )
        .unwrap_err(),
        EditError::InvalidArgument(_)
    ));
    assert_eq!(write_board(&board), baseline);

    let edit = BoardEdit::SetViaSize {
        uuid: VIA_UUID.into(),
        diameter_nm: 750_000,
        drill_nm: 350_000,
    };
    let rep = apply_one(&mut board, edit.clone()).unwrap();
    assert_eq!(rep.applied[0].op, "set_via_size");
    assert_eq!(counts(&board), before_counts);
    let via = find_via(&board, VIA_UUID).unwrap();
    assert_eq!(
        via.padstack.copper_layer(F_CU).shape.size,
        V2 {
            x: 750_000,
            y: 750_000
        }
    );
    assert_eq!(
        via.padstack.drill.size,
        V2 {
            x: 350_000,
            y: 350_000
        }
    );

    let (text, rep2) = apply_edits_to_pcb(&fixture(), &[edit]).unwrap();
    assert_eq!(rep2.applied[0].op, "set_via_size");
    let reparsed = parse_board(&text).unwrap();
    assert_eq!(counts(&reparsed), before_counts);
    let reread = find_via(&reparsed, VIA_UUID).unwrap();
    assert_eq!(
        reread.padstack.copper_layer(F_CU).shape.size,
        V2 {
            x: 750_000,
            y: 750_000
        }
    );
    assert_eq!(
        reread.padstack.drill.size,
        V2 {
            x: 350_000,
            y: 350_000
        }
    );
    assert_eq!(reread.padstack.drill.start, F_CU);
    assert_eq!(reread.padstack.drill.end, B_CU);
}

#[test]
fn remove_net_so_se_nao_usada_e_reindexa_redes_seguintes() {
    let mut board = load_board(&fixture());
    let baseline = write_board(&board);

    assert_eq!(
        apply_one(&mut board, BoardEdit::RemoveNet { name: "A".into() }).unwrap_err(),
        EditError::InvalidArgument("a rede 'A' está em uso e não pode ser removida".into())
    );
    assert_eq!(
        apply_one(
            &mut board,
            BoardEdit::RemoveNet {
                name: "GHOST".into()
            }
        )
        .unwrap_err(),
        EditError::UnknownNet("GHOST".into())
    );
    assert_eq!(
        apply_one(
            &mut board,
            BoardEdit::RemoveNet {
                name: String::new(),
            },
        )
        .unwrap_err(),
        EditError::UnknownNet(String::new())
    );
    assert_eq!(write_board(&board), baseline);

    let before_counts = counts(&board);
    let edits = vec![
        BoardEdit::AddNet { name: "X".into() },
        BoardEdit::AddNet { name: "Y".into() },
        BoardEdit::SetTrackNet {
            uuid: TRACK_UUID.into(),
            net: Some("Y".into()),
        },
        BoardEdit::RemoveNet { name: "X".into() },
    ];
    let rep = apply_board_edits(&mut board, &edits).unwrap();
    assert_eq!(rep.applied.len(), edits.len());
    assert_eq!(rep.applied[3].op, "remove_net");
    assert_eq!(
        report_counts(&rep),
        (
            before_counts.0,
            before_counts.1,
            before_counts.2,
            before_counts.3 + 1
        )
    );
    assert!(!board.nets.iter().any(|name| name == "X"));
    let y_code = net_code(&board, "Y");
    assert_eq!(board.nets.len(), 4);
    assert_eq!(y_code, 3, "Y deve ser remapeada para o índice de X");
    let track = find_track(&board, TRACK_UUID).unwrap();
    assert_eq!(track.net, y_code);
    assert_eq!(board.net_name(track.net), "Y");
    assert!(matches!(
        apply_one(&mut board, BoardEdit::RemoveNet { name: "Y".into() }).unwrap_err(),
        EditError::InvalidArgument(_)
    ));

    let (text, rep2) = apply_edits_to_pcb(&fixture(), &edits).unwrap();
    assert_eq!(rep2.applied.len(), 4);
    let reparsed = parse_board(&text).unwrap();
    assert!(!reparsed.nets.iter().any(|name| name == "X"));
    assert!(reparsed.nets.iter().any(|name| name == "Y"));
    let reread = find_track(&reparsed, TRACK_UUID).unwrap();
    assert_eq!(reparsed.net_name(reread.net), "Y");
    assert_eq!(counts(&reparsed).3, before_counts.3 + 1);
}

#[test]
fn set_footprint_layer_vira_entre_f_cu_e_b_cu_e_reparseia() {
    let mut board = load_board(&fixture());
    let before = counts(&board);
    assert_eq!(board.footprints[0].layer, F_CU);

    let edit = BoardEdit::SetFootprintLayer {
        reference: "R1".into(),
        layer: "B.Cu".into(),
    };
    let rep = apply_one(&mut board, edit.clone()).unwrap();
    assert_eq!(rep.applied[0].op, "set_footprint_layer");
    let fp = &board.footprints[0];
    assert_eq!(fp.layer, B_CU);
    for pad in &fp.pads {
        assert!(pad.padstack.layer_set.contains(B_CU));
        assert!(!pad.padstack.layer_set.contains(F_CU));
    }
    assert_eq!(
        fp.fields
            .iter()
            .find(|field| field.id == FieldId::Reference)
            .unwrap()
            .text
            .layer,
        kelvin_engine::pcb::layer::B_SILKS
    );

    let (text, _) = apply_edits_to_pcb(&fixture(), &[edit]).unwrap();
    let reparsed = parse_board(&text).unwrap();
    assert_eq!(counts(&reparsed), before);
    let reread = &reparsed.footprints[0];
    assert_eq!(reread.layer, B_CU);
    assert_eq!(reread.reference(), "R1");

    // Já na camada pedida é no-op bem-sucedido.
    let rep = apply_one(
        &mut board,
        BoardEdit::SetFootprintLayer {
            reference: "R1".into(),
            layer: "B.Cu".into(),
        },
    )
    .unwrap();
    assert_eq!(rep.applied[0].op, "set_footprint_layer");
    assert_eq!(board.footprints[0].layer, B_CU);

    // Voltar para F.Cu.
    apply_one(
        &mut board,
        BoardEdit::SetFootprintLayer {
            reference: "R1".into(),
            layer: "F.Cu".into(),
        },
    )
    .unwrap();
    assert_eq!(board.footprints[0].layer, F_CU);

    for bad_layer in ["In1.Cu", "F.SilkS", "NaoExiste"] {
        assert_eq!(
            apply_one(
                &mut board,
                BoardEdit::SetFootprintLayer {
                    reference: "R1".into(),
                    layer: bad_layer.into(),
                },
            )
            .unwrap_err(),
            EditError::UnknownLayer(bad_layer.into())
        );
    }
    assert_eq!(
        apply_one(
            &mut board,
            BoardEdit::SetFootprintLayer {
                reference: "R404".into(),
                layer: "B.Cu".into(),
            },
        )
        .unwrap_err(),
        EditError::UnknownReference("R404".into())
    );
}

#[test]
fn serde_e_display_das_novas_operacoes() {
    let edits = [
        (
            BoardEdit::RemoveItem {
                uuid: TRACK_UUID.into(),
            },
            "remove_item",
        ),
        (
            BoardEdit::RemoveFootprint {
                reference: "R1".into(),
            },
            "remove_footprint",
        ),
        (
            BoardEdit::SetFootprintReference {
                reference: "R1".into(),
                new_reference: "R2".into(),
            },
            "set_footprint_reference",
        ),
        (
            BoardEdit::SetFootprintLayer {
                reference: "R1".into(),
                layer: "B.Cu".into(),
            },
            "set_footprint_layer",
        ),
        (
            BoardEdit::SetTrackWidth {
                uuid: TRACK_UUID.into(),
                width_nm: 250_000,
            },
            "set_track_width",
        ),
        (
            BoardEdit::SetTrackNet {
                uuid: TRACK_UUID.into(),
                net: Some("A".into()),
            },
            "set_track_net",
        ),
        (
            BoardEdit::SetViaSize {
                uuid: VIA_UUID.into(),
                diameter_nm: 600_000,
                drill_nm: 300_000,
            },
            "set_via_size",
        ),
        (BoardEdit::RemoveNet { name: "A".into() }, "remove_net"),
    ];
    for (edit, op) in &edits {
        assert_eq!(edit.op_name(), *op);
        let value = serde_json::to_value(edit).unwrap();
        assert_eq!(value["op"], *op);
        let back: BoardEdit = serde_json::from_value(value).unwrap();
        assert_eq!(&back, edit);
    }
    let display = EditError::UnknownItem(TRACK_UUID.into()).to_string();
    assert!(display.contains(TRACK_UUID), "{display}");
}

#[test]
fn teda_aplica_novas_operacoes_com_historico_e_restore() {
    let d = tempfile::tempdir().unwrap();
    let (_, path) = make_teda(d.path());
    let mut proj = TedaProject::load(&path).unwrap();
    let base_hash = proj.history[0].hash.clone();
    let base_counts = counts(&load_board(&fixture()));

    let rep = apply_edit_to_teda(
        &mut proj,
        BoardEdit::SetTrackNet {
            uuid: TRACK_UUID.into(),
            net: Some("B".into()),
        },
        "ana",
        "2026-12-25T18:01:00Z",
        Some("trilha para B"),
    )
    .unwrap();
    assert_eq!(rep.applied.len(), 1);
    assert_eq!(rep.applied[0].op, "set_track_net");
    assert_eq!(proj.history.len(), 2);
    assert_eq!(edits_from_teda(&proj).unwrap().len(), 1);

    let rep = apply_edit_to_teda(
        &mut proj,
        BoardEdit::SetViaSize {
            uuid: VIA_UUID.into(),
            diameter_nm: 900_000,
            drill_nm: 450_000,
        },
        "ana",
        "2026-12-25T18:02:00Z",
        None,
    )
    .unwrap();
    assert_eq!(rep.applied[0].op, "set_via_size");
    assert_eq!(proj.history.len(), 3);
    assert!(proj.history[2].label.contains("set_via_size"));
    assert_eq!(edits_from_teda(&proj).unwrap().len(), 2);

    let rep = apply_edit_to_teda(
        &mut proj,
        BoardEdit::RemoveFootprint {
            reference: "R1".into(),
        },
        "ana",
        "2026-12-25T18:03:00Z",
        Some("remover R1"),
    )
    .unwrap();
    assert_eq!(rep.applied[0].op, "remove_footprint");
    assert_eq!(rep.footprints, 0);
    assert_eq!(rep.tracks, base_counts.1);
    assert_eq!(rep.vias, base_counts.2);
    assert_eq!(proj.history.len(), 4);
    assert_eq!(edits_from_teda(&proj).unwrap().len(), 3);
    let via_hash = proj.history.last().unwrap().hash.clone();

    let (text, full) = current_teda_board_text(&proj).unwrap();
    assert_eq!(full.applied.len(), 3);
    assert_eq!(full.footprints, 0);
    let (text2, _) = current_teda_board_text(&proj).unwrap();
    assert_eq!(text, text2);
    let board = parse_board(&text).unwrap();
    assert_eq!(
        counts(&board),
        (0, base_counts.1, base_counts.2, base_counts.3)
    );
    let track = find_track(&board, TRACK_UUID).unwrap();
    assert_eq!(board.net_name(track.net), "B");
    let via = find_via(&board, VIA_UUID).unwrap();
    assert_eq!(
        via.padstack.copper_layer(F_CU).shape.size,
        V2 {
            x: 900_000,
            y: 900_000
        }
    );
    assert_eq!(
        via.padstack.drill.size,
        V2 {
            x: 450_000,
            y: 450_000
        }
    );

    // Falha transacional: batch com remoção válida + inválida não altera nada.
    let before_edits = edits_from_teda(&proj).unwrap();
    let err = apply_edits_to_teda(
        &mut proj,
        &[
            BoardEdit::SetTrackWidth {
                uuid: TRACK_UUID.into(),
                width_nm: 600_000,
            },
            BoardEdit::RemoveItem {
                uuid: "deadbeef-dead-4ead-8ead-deadbeefdead".into(),
            },
        ],
    )
    .unwrap_err();
    assert!(matches!(err, EditError::UnknownItem(_)), "{err:?}");
    assert_eq!(edits_from_teda(&proj).unwrap(), before_edits);
    assert_eq!(proj.history.len(), 4);

    proj.restore_history(&base_hash).unwrap();
    assert!(edits_from_teda(&proj).unwrap().is_empty());
    let (base_text, rep0) = current_teda_board_text(&proj).unwrap();
    assert!(rep0.applied.is_empty());
    assert_eq!(counts(&parse_board(&base_text).unwrap()), base_counts);

    proj.restore_history(&via_hash).unwrap();
    assert_eq!(edits_from_teda(&proj).unwrap().len(), 3);
    let (restored, rep3) = current_teda_board_text(&proj).unwrap();
    assert_eq!(rep3.applied.len(), 3);
    assert_eq!(parse_board(&restored).unwrap().footprints.len(), 0);
}

#[test]
fn cli_teda_edit_apply_com_novas_operacoes_e_json() {
    let d = tempfile::tempdir().unwrap();
    let (_, path) = make_teda(d.path());
    let ops_path = d.path().join("ops_novas.json");
    std::fs::write(
        &ops_path,
        serde_json::to_string(&serde_json::json!({
            "schema": "techne.teda.board_edits/1",
            "edits": [
                {
                    "op": "set_track_net",
                    "uuid": TRACK_UUID,
                    "net": "B"
                },
                {
                    "op": "set_via_size",
                    "uuid": VIA_UUID,
                    "diameter_nm": 700_000,
                    "drill_nm": 350_000
                },
                {
                    "op": "remove_item",
                    "uuid": DRAWING_UUID
                },
                {
                    "op": "set_footprint_reference",
                    "reference": "R1",
                    "new_reference": "R9"
                }
            ]
        }))
        .unwrap(),
    )
    .unwrap();
    let out_teda = d.path().join("novo.teda");
    let bin = env!("CARGO_BIN_EXE_teda-edit");
    let r = Command::new(bin)
        .args([
            "apply",
            path.to_str().unwrap(),
            ops_path.to_str().unwrap(),
            "--out",
            out_teda.to_str().unwrap(),
            "--time",
            "2026-12-25T19:00:00Z",
            "--author",
            "cli",
            "--label",
            "novas operações",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        r.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&r.stderr)
    );
    let rep: EditReport = serde_json::from_slice(&r.stdout).unwrap();
    assert_eq!(rep.applied.len(), 4);
    assert_eq!(
        rep.applied
            .iter()
            .map(|a| a.op.as_str())
            .collect::<Vec<_>>(),
        vec![
            "set_track_net",
            "set_via_size",
            "remove_item",
            "set_footprint_reference"
        ]
    );
    let base_counts = counts(&load_board(&fixture()));
    assert_eq!(report_counts(&rep), base_counts);

    let loaded = TedaProject::load(&out_teda).unwrap();
    assert_eq!(loaded.history.last().unwrap().label, "novas operações");
    assert_eq!(edits_from_teda(&loaded).unwrap().len(), 4);
    let (text, full) = current_teda_board_text(&loaded).unwrap();
    assert_eq!(full.applied.len(), 4);
    let board = parse_board(&text).unwrap();
    assert_eq!(counts(&board), base_counts);
    assert_eq!(board.footprints[0].reference(), "R9");
    assert_eq!(board.drawings.len(), 3);
    assert!(board.drawings.iter().all(|drawing| {
        !matches!(drawing, Drawing::Shape(_))
            || drawing.uuid() != Kiid::parse(DRAWING_UUID).unwrap()
    }));
    let track = find_track(&board, TRACK_UUID).unwrap();
    assert_eq!(board.net_name(track.net), "B");
    let via = find_via(&board, VIA_UUID).unwrap();
    assert_eq!(
        via.padstack.copper_layer(F_CU).shape.size,
        V2 {
            x: 700_000,
            y: 700_000
        }
    );
    assert_eq!(
        via.padstack.drill.size,
        V2 {
            x: 350_000,
            y: 350_000
        }
    );

    let r = Command::new(bin)
        .args(["show", out_teda.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(r.status.success());
    let doc: serde_json::Value = serde_json::from_slice(&r.stdout).unwrap();
    assert_eq!(doc["edits"].as_array().unwrap().len(), 4);
}
