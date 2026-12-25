use std::collections::BTreeSet;

use crate::geom::V2;
use crate::pcb::drc::dp_suffix::match_dp_suffix;

use super::pcb_route_auto::Connection;

const MATCH_REACH: i64 = 8_000_000;

pub(super) struct PairLeg {
    pub p: usize,
    pub n: usize,
    pub n_from: V2,
    pub n_to: V2,
}

pub(super) fn match_pairs(connections: &[Connection], nets: &[String]) -> Vec<PairLeg> {
    let mut taken = BTreeSet::new();
    let mut legs = Vec::new();
    let distance = |a: V2, b: V2| i64::from((a.x - b.x).abs()) + i64::from((a.y - b.y).abs());
    for (p, conn) in connections.iter().enumerate() {
        let (polarity, partner, _) = match_dp_suffix(&nets[conn.net as usize]);
        if polarity != 1 {
            continue;
        }
        let mut best: Option<(i64, usize, bool)> = None;
        for (n, other) in connections.iter().enumerate() {
            if taken.contains(&n) || nets[other.net as usize] != partner {
                continue;
            }
            let straight = (distance(conn.from, other.from), distance(conn.to, other.to));
            let swapped = (distance(conn.from, other.to), distance(conn.to, other.from));
            for (ends, flipped) in [(straight, false), (swapped, true)] {
                if ends.0 <= MATCH_REACH && ends.1 <= MATCH_REACH && best.is_none_or(|(cost, ..)| ends.0 + ends.1 < cost) {
                    best = Some((ends.0 + ends.1, n, flipped));
                }
            }
        }
        if let Some((_, n, flipped)) = best {
            taken.insert(n);
            let other = &connections[n];
            let (n_from, n_to) = if flipped { (other.to, other.from) } else { (other.from, other.to) };
            legs.push(PairLeg { p, n, n_from, n_to });
        }
    }
    legs
}
