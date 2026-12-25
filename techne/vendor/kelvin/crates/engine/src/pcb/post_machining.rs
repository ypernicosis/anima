// Port of KiCad 10.0.8 pcbnew/pad.cpp and pcbnew/pcb_track.cpp (GetPostMachiningKnockout).

use super::board::Board;
use super::board_stackup::{board_stackup, layer_distance};
use super::layer::{PcbLayerId, B_CU, F_CU};
use super::padstack::{Padstack, PostMachining, PostMachiningMode};

pub fn post_machining_knockout(board: &Board, padstack: &Padstack, layer: PcbLayerId) -> i32 {
    if !layer.is_copper() {
        return 0;
    }
    let stackup = [&padstack.front_post_machining, &padstack.back_post_machining]
        .iter()
        .any(|props| props.mode.is_some())
        .then(|| board_stackup(board));
    for (props, outer) in [(&padstack.front_post_machining, F_CU), (&padstack.back_post_machining, B_CU)] {
        let (Some(mode), Some(stackup)) = (props.mode, stackup.as_ref()) else { continue };
        if props.size <= 0 {
            continue;
        }
        let depth = depth_of(props, mode);
        if depth <= 0 {
            continue;
        }
        let distance = layer_distance(stackup, outer, layer);
        if distance < depth {
            if mode == PostMachiningMode::Countersink && props.angle > 0 {
                let diameter_at_layer = props.size - (2.0 * f64::from(distance) * half_angle(props).tan()) as i32;
                return diameter_at_layer.max(0);
            }
            return props.size;
        }
    }
    0
}

fn half_angle(props: &PostMachining) -> f64 {
    f64::from(props.angle) / 10.0 * std::f64::consts::PI / 180.0 / 2.0
}

fn depth_of(props: &PostMachining, mode: PostMachiningMode) -> i32 {
    if props.depth <= 0 && mode == PostMachiningMode::Countersink && props.angle > 0 {
        return (f64::from(props.size) / 2.0 / half_angle(props).tan()) as i32;
    }
    props.depth
}
