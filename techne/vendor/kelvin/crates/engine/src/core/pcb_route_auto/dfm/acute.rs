use crate::geom::V2;
use crate::pcb::track::Track;

fn acute(u: V2, v: V2) -> bool {
    (u.dot(v) as f64) > 89_f64.to_radians().cos() * f64::from(u.euclidean_norm()) * f64::from(v.euclidean_norm())
}

pub(super) fn octilinear(v: V2) -> bool {
    v.x == 0 || v.y == 0 || v.x.abs() == v.y.abs()
}

pub(super) fn step(v: V2) -> V2 {
    V2::new(v.x.signum(), v.y.signum())
}

fn span(v: V2) -> i32 {
    v.x.abs().max(v.y.abs())
}

pub(super) fn bevel(path: &[V2]) -> Option<Vec<V2>> {
    let mut points = vec![path[0]];
    for triple in path.windows(3) {
        let corner = triple[1];
        let u = triple[0] - corner;
        let v = triple[2] - corner;
        if !acute(u, v) || (octilinear(u) && octilinear(v) && u.cross(v) == 0) {
            points.push(corner);
        } else if octilinear(u) && octilinear(v) {
            let radius = 500_000.min(span(u) / 2).min(span(v) / 2);
            points.extend([corner + step(u) * radius, corner + step(v) * radius]);
        } else {
            let radius = 500_000.min(u.euclidean_norm().min(v.euclidean_norm()) / 2);
            points.extend([corner + u.resize(radius), corner + v.resize(radius)]);
        }
    }
    points.push(*path.last()?);
    points.dedup();
    (points != path && points.windows(3).all(|p| !acute(p[0] - p[1], p[2] - p[1]))).then_some(points)
}

pub(super) fn centre_entry(board: &crate::pcb::board::Board, track: &crate::pcb::track::Track, path: &[V2]) -> Option<Vec<V2>> {
    use crate::pcb::padstack::PadShape;
    use crate::pcb::trigo::rotate_point;

    let mut result = path.to_vec();
    for _ in 0..2 {
        let at = result[0];
        if let Some(pad) = board.footprints.iter().flat_map(|f| &f.pads).find(|pad| {
            pad.net == track.net && pad.pos == at && pad.is_on_layer(track.layer) && matches!(pad.shape(track.layer), PadShape::Rectangle | PadShape::Oval)
        }) {
            let size = pad.size(track.layer);
            let leg = result[1] - at;
            let forward = rotate_point(leg, -pad.padstack.orientation);
            let (along, across) = if size.x > size.y { (forward.x, forward.y) } else { (forward.y, forward.x) };
            let reach = size.x.max(size.y) / 2 + track.width / 2;
            if size.x != size.y && along.abs() > reach && across != 0 && along.abs() >= across.abs() {
                let axis = if size.x > size.y { V2::new(reach, 0) } else { V2::new(0, reach) };
                let point = at + rotate_point(axis * along.signum(), pad.padstack.orientation);
                if octilinear(leg) {
                    if (point.x == at.x || point.y == at.y) && leg.x.abs() == leg.y.abs() {
                        result.insert(1, point);
                        result.insert(2, at + step(leg) * reach);
                    }
                } else if !acute(at - point, result[1] - point) {
                    result.insert(1, point);
                }
            }
        }
        result.reverse();
    }
    let length = |p: &[V2]| p.windows(2).map(|pair| crate::core::pcb_route_limits::apart(pair[0], pair[1])).sum::<f64>();
    (result != path && length(&result) <= 1.05 * length(path)).then_some(result)
}

fn neighbours<'a>(
    board: &'a crate::pcb::board::Board,
    track: &'a crate::pcb::track::Track,
    at: V2,
) -> impl Iterator<Item = (V2, &'a crate::pcb::track::Track)> + 'a {
    use crate::pcb::track::BoardTrack;
    board.tracks.iter().filter_map(move |item| {
        let BoardTrack::Track(t) = item else { return None };
        if t.uuid == track.uuid || t.net != track.net || t.layer != track.layer {
            return None;
        }
        if t.start == at {
            Some((t.mid.unwrap_or(t.end) - at, t))
        } else if t.end == at {
            Some((t.mid.unwrap_or(t.start) - at, t))
        } else {
            None
        }
    })
}

pub(super) fn sharp_joint(board: &crate::pcb::board::Board, track: &crate::pcb::track::Track) -> bool {
    [(track.start, track.end), (track.end, track.start)].into_iter().any(|(at, end)| neighbours(board, track, at).any(|(other, _)| acute(other, end - at)))
}

fn tee(track: &Track, trunk: &Track, end: V2, dir: V2, tracks: &[&Track]) -> Option<super::Edit> {
    let next = tracks.iter().copied().find(|t| t.uuid != track.uuid && t.width == track.width && t.layer == track.layer && (t.start == end || t.end == end))?;
    let far = if next.start == end { next.end } else { next.start };
    let branch = far - end;
    if branch.dot(dir) <= 0 {
        return None;
    }
    let axis = |v: V2| v.x == 0 || v.y == 0;
    let diagonal = |v: V2| v.x.abs() == v.y.abs();
    let scale = if axis(dir) && diagonal(branch) {
        1
    } else if diagonal(dir) && axis(branch) {
        2
    } else {
        return None;
    };
    let remaining = span(trunk.end - trunk.start) - span(dir);
    let shift = (remaining / 2).min(500_000.min(span(branch) / 2) / scale);
    if shift <= 0 {
        return None;
    }
    let start = end + step(dir) * shift;
    let elbow = end + step(branch) * (shift * scale);
    let mut candidate = super::edit("acute", &[track, next], &[start, elbow, far], track.layer);
    candidate.tee = Some((trunk.uuid, start));
    Some(candidate)
}

pub(super) fn branches(board: &crate::pcb::board::Board, tracks: &[&crate::pcb::track::Track]) -> Vec<super::Edit> {
    let mut edits = Vec::new();
    for &track in tracks {
        for (at, end) in [(track.start, track.end), (track.end, track.start)] {
            let dir = end - at;
            let legs: Vec<_> = neighbours(board, track, at).collect();
            let Some(&(other, neighbour)) = legs.iter().find(|&&(v, _)| acute(v, dir)) else { continue };
            if dir.cross(other) == 0 {
                if neighbour.mid.is_none() && neighbour.width == track.width {
                    if dir.dot(other) > other.dot(other) {
                        edits.push(super::edit("acute", &[track], &[at + other, end], track.layer));
                    } else if let Some(edit) = tee(track, neighbour, end, dir, tracks) {
                        edits.push(edit);
                    }
                }
                continue;
            }
            let normal = other.perpendicular();
            if octilinear(dir) && octilinear(other) {
                let scale = if other.x == 0 || other.y == 0 { 1 } else { 2 };
                let shift = 500_000.min(span(dir) / 2) / scale;
                let side = step(normal) * normal.dot(dir).signum() as i32;
                if shift <= 0 || legs.iter().any(|&(leg, _)| acute(leg, side)) {
                    continue;
                }
                edits.push(super::edit("acute", &[track], &[at, at + side * shift, at + step(dir) * (shift * scale), end], track.layer));
                continue;
            }
            let length = 500_000.min(dir.euclidean_norm() / 2).min(other.euclidean_norm() / 2);
            let offset = normal.resize(length * normal.dot(dir).signum() as i32);
            if offset == V2::ZERO || acute(-offset, dir - offset) || legs.iter().any(|&(leg, _)| acute(leg, offset)) {
                continue;
            }
            edits.push(super::edit("acute", &[track], &[at, at + offset, end], track.layer));
        }
    }
    edits
}
