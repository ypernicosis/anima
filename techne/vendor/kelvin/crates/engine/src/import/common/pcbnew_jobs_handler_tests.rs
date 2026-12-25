use super::pcbnew_jobs_handler::saved_footprint;
use crate::geom::V2;
use crate::pcb::footprint::Footprint;
use crate::pcb::layer::{B_CU, F_CU};
use crate::pcb::pad::Pad;

#[test]
fn a_footprint_on_the_back_side_is_saved_on_the_front_side_where_kicad_crashes_in_the_flip() {
    let mut footprint = Footprint::new();
    footprint.layer = B_CU;
    footprint.pos = V2 { x: 1_000_000, y: 2_000_000 };
    let mut pad = Pad::new(footprint.pos, 2);
    pad.number = "1".to_string();
    pad.pos = V2 { x: 1_500_000, y: 2_000_000 };
    footprint.pads.push(pad);

    let saved = saved_footprint(footprint);

    assert_eq!(saved.layer, F_CU);
    assert_eq!(saved.pads.len(), 1);
    assert_eq!(saved.pads[0].pos, V2 { x: 500_000, y: 2_000_000 });
}
