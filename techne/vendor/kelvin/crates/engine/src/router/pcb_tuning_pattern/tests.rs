use std::path::Path;

use super::*;

#[test]
fn recover_baseline_follows_moved_layer() {
    let reference = std::env::var("KELVIN_REF").expect("KELVIN_REF names the reference directory");
    let path = Path::new(&reference).join("kicad/qa/data/pcbnew/issue17971/issue17971.kicad_pcb");
    let mut board = crate::pcb::parse_board(&std::fs::read_to_string(path).unwrap()).unwrap();
    let in2_cu = PcbLayerId(6);
    board.generators[0].layer = in2_cu;
    let members = board.generators[0].members.clone();
    for track in &mut board.tracks {
        if let BoardTrack::Track(track) = track
            && members.contains(&track.uuid)
        {
            track.layer = in2_cu;
        }
    }
    let generator = board.generators[0].clone();
    let pattern = PcbTuningPattern::new(&generator);

    let mut tool =
        ToolBase::new(&board, None, None, |board, rules| Ok(KicadIface::new(board, rules, None, true)?.into_generator(generator.uuid)))
            .unwrap();
    let layers: Vec<PcbLayerId> = tool.with(|iface, router| {
        iface.clear_generator_changes();
        let pns_layer = iface.get_pns_layer_from_board_layer(pattern.layer.0);
        assert!(pattern.recover_baseline(&board, router, pns_layer));
        let session = iface.generator_changes();
        session.created.values().map(BoardTrack::layer).collect()
    });

    assert!(!layers.is_empty());
    assert!(layers.iter().all(|layer| *layer == in2_cu));
}
