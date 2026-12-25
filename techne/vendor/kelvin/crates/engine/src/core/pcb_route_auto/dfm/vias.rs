use crate::core::pcb_route_limits::apart;
use crate::geom::V2;
use crate::pcb::layer::PcbLayerId;
use crate::pcb::track::{Track, Via};

pub(super) fn bridge(run: &[&Track], vias: &[&Via], path: &[V2], all: &[&Track]) -> Option<PcbLayerId> {
    if path.windows(2).map(|p| apart(p[0], p[1])).sum::<f64>() > 10e6 {
        return None;
    }
    let layer = run.first()?.layer;
    let to = |at| {
        let via = vias.iter().find(|via| via.pos == at)?;
        let (top, bottom) = via.layer_pair();
        let other = if layer == top {
            bottom
        } else if layer == bottom {
            top
        } else {
            return None;
        };
        let mut joined = all.iter().filter(|track| track.start == at || track.end == at);
        let a = joined.next()?.layer;
        let b = joined.next()?.layer;
        (joined.next().is_none() && ((a, b) == (layer, other) || (b, a) == (layer, other))).then_some(other)
    };
    let other = to(path[0])?;
    (to(*path.last()?)? == other).then_some(other)
}
