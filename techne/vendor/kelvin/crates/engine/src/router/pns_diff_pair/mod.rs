// Port of KiCad 10.0.8 pcbnew/router/pns_diff_pair.h and pns_diff_pair.cpp (DP_GATEWAY, DP_PRIMITIVE_PAIR, DP_GATEWAYS).

mod diff_pair;

pub use diff_pair::{common_parallel_projection, CoupledSegments, CoupledSegmentsVec, DiffPair};

use std::f64::consts::{FRAC_1_SQRT_2, SQRT_2};

use crate::geom::direction45::{AngleType, CornerMode, Direction45};
use crate::geom::seg::Seg;
use crate::geom::shape::ShapeRef;
use crate::geom::shape_line_chain::ShapeLineChain;
use crate::geom::util::ki_round;
use crate::geom::V2;

use super::pns_item::{Item, ItemRef, ARC_T, SEGMENT_T, SOLID_T, VIA_T};

const ANG_OBTUSE: i32 = AngleType::Obtuse as i32;
const ANG_RIGHT: i32 = AngleType::Right as i32;
const ANG_STRAIGHT: i32 = AngleType::Straight as i32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RangedNum {
    pub value: i32,
    pub tolerance_plus: i32,
    pub tolerance_minus: i32,
}

impl RangedNum {
    pub fn new(value: i32, tolerance_plus: i32, tolerance_minus: i32) -> RangedNum {
        RangedNum { value, tolerance_plus, tolerance_minus }
    }

    pub fn matches(&self, other: i32) -> bool {
        other >= self.value - self.tolerance_minus && other <= self.value + self.tolerance_plus
    }
}

impl Default for RangedNum {
    fn default() -> RangedNum {
        RangedNum::new(0, 0, 0)
    }
}

fn build_initial_trace(p0: V2, p1: V2, start_diagonal: bool) -> ShapeLineChain {
    Direction45::default().build_initial_trace(p0, p1, start_diagonal, CornerMode::Mitered45)
}

#[derive(Clone, Debug)]
pub struct DpGateway {
    pub entry_p: ShapeLineChain,
    pub entry_n: ShapeLineChain,
    pub has_entry_lines: bool,
    pub anchor_p: V2,
    pub anchor_n: V2,
    pub is_diagonal: bool,
    pub allowed_entry_angles: i32,
    pub priority: i32,
}

impl DpGateway {
    pub fn new(anchor_p: V2, anchor_n: V2, is_diagonal: bool) -> DpGateway {
        DpGateway::with_angles(anchor_p, anchor_n, is_diagonal, ANG_OBTUSE, 0)
    }

    pub fn with_angles(anchor_p: V2, anchor_n: V2, is_diagonal: bool, allowed_entry_angles: i32, priority: i32) -> DpGateway {
        DpGateway {
            entry_p: ShapeLineChain::new(),
            entry_n: ShapeLineChain::new(),
            has_entry_lines: false,
            anchor_p,
            anchor_n,
            is_diagonal,
            allowed_entry_angles,
            priority,
        }
    }

    pub fn is_diagonal(&self) -> bool {
        self.is_diagonal
    }

    pub fn anchor_p(&self) -> V2 {
        self.anchor_p
    }

    pub fn anchor_n(&self) -> V2 {
        self.anchor_n
    }

    pub fn allowed_angles(&self) -> i32 {
        self.allowed_entry_angles
    }

    pub fn priority(&self) -> i32 {
        self.priority
    }

    pub fn set_priority(&mut self, priority: i32) {
        self.priority = priority;
    }

    pub fn set_entry_lines(&mut self, entry_p: ShapeLineChain, entry_n: ShapeLineChain) {
        self.entry_p = entry_p;
        self.entry_n = entry_n;
        self.has_entry_lines = true;
    }

    pub fn entry_p(&self) -> &ShapeLineChain {
        &self.entry_p
    }

    pub fn entry_n(&self) -> &ShapeLineChain {
        &self.entry_n
    }

    pub fn entry(&self) -> DiffPair {
        DiffPair::from_chains(self.entry_p.clone(), self.entry_n.clone(), 0)
    }

    pub fn reverse(&mut self) {
        self.entry_n = self.entry_n.reverse();
        self.entry_p = self.entry_p.reverse();
    }

    pub fn has_entry_lines(&self) -> bool {
        self.has_entry_lines
    }
}

fn clone_prim(item: ItemRef<'_>) -> Item {
    item.to_item().expect("a primitive pair holds no holes").clone_item()
}

#[derive(Debug, Default)]
pub struct DpPrimitivePair {
    pub prim_p: Option<Item>,
    pub prim_n: Option<Item>,
    pub anchor_p: V2,
    pub anchor_n: V2,
}

impl Clone for DpPrimitivePair {
    fn clone(&self) -> DpPrimitivePair {
        DpPrimitivePair {
            prim_p: self.prim_p.as_ref().map(Item::clone_item),
            prim_n: self.prim_n.as_ref().map(Item::clone_item),
            anchor_p: self.anchor_p,
            anchor_n: self.anchor_n,
        }
    }
}

impl DpPrimitivePair {
    pub fn from_items(prim_p: ItemRef<'_>, prim_n: ItemRef<'_>) -> DpPrimitivePair {
        let prim_p = clone_prim(prim_p);
        let prim_n = clone_prim(prim_n);
        let anchor_p = prim_p.as_ref().anchor(0);
        let anchor_n = prim_n.as_ref().anchor(0);
        DpPrimitivePair { prim_p: Some(prim_p), prim_n: Some(prim_n), anchor_p, anchor_n }
    }

    pub fn assign(&mut self, other: &DpPrimitivePair) {
        if let Some(p) = &other.prim_p {
            self.prim_p = Some(p.clone_item());
        }
        if let Some(n) = &other.prim_n {
            self.prim_n = Some(n.clone_item());
        }
        self.anchor_p = other.anchor_p;
        self.anchor_n = other.anchor_n;
    }

    pub fn set_anchors(&mut self, anchor_p: V2, anchor_n: V2) {
        self.anchor_p = anchor_p;
        self.anchor_n = anchor_n;
    }

    pub fn anchor_p(&self) -> V2 {
        self.anchor_p
    }

    pub fn anchor_n(&self) -> V2 {
        self.anchor_n
    }

    pub fn prim_p(&self) -> Option<ItemRef<'_>> {
        self.prim_p.as_ref().map(Item::as_ref)
    }

    pub fn prim_n(&self) -> Option<ItemRef<'_>> {
        self.prim_n.as_ref().map(Item::as_ref)
    }

    pub fn directional(&self) -> bool {
        match self.prim_p() {
            Some(p) => p.of_kind(SEGMENT_T | ARC_T),
            None => false,
        }
    }

    fn anchor_direction(item: ItemRef<'_>, p: V2) -> Direction45 {
        if !item.of_kind(SEGMENT_T | ARC_T) {
            return Direction45::default();
        }
        if item.anchor(0) == p {
            Direction45::from_vector(item.anchor(0) - item.anchor(1), false)
        } else {
            Direction45::from_vector(item.anchor(1) - item.anchor(0), false)
        }
    }

    pub fn dir_p(&self) -> Direction45 {
        DpPrimitivePair::anchor_direction(self.prim_p().expect("primitive pair has no P item"), self.anchor_p)
    }

    pub fn dir_n(&self) -> Direction45 {
        DpPrimitivePair::anchor_direction(self.prim_n().expect("primitive pair has no N item"), self.anchor_n)
    }

    pub fn cursor_orientation(&self, cursor_pos: V2) -> (V2, V2) {
        let prim_p = self.prim_p().expect("primitive pair has no P item");
        let prim_n = self.prim_n().expect("primitive pair has no N item");
        let a_p;
        let a_n;

        if let (Some(seg_p), Some(seg_n)) = (prim_p.as_segment(), prim_n.as_segment()) {
            a_p = prim_p.anchor(1);
            a_n = prim_n.anchor(1);
            let seg_p = *seg_p.seg();
            let seg_n = *seg_n.seg();
            if seg_p.b != seg_p.a && seg_n.b != seg_n.a && seg_p.approx_parallel(&seg_n, 1) {
                let midpoint = (a_p + a_n) / 2.0;
                let direction = (seg_p.b - seg_p.a).resize((a_p - a_n).euclidean_norm());
                return (midpoint, direction);
            }
        } else {
            a_p = prim_p.anchor(0);
            a_n = prim_n.anchor(0);
        }

        let midpoint = (a_p + a_n) / 2.0;
        let mut direction = (a_p - a_n).perpendicular();
        if direction.dot(cursor_pos - midpoint) < 0 {
            direction = -direction;
        }
        (midpoint, direction)
    }
}

fn angle(a: V2, b: V2) -> AngleType {
    Direction45::from_vector(a, false).angle(&Direction45::from_vector(b, false))
}

fn check_gap(p: &ShapeLineChain, n: &ShapeLineChain, gap: i32, entry_gap: i32, entry_mid: V2, transition_radius: i32) -> bool {
    let gap_sq = Seg::square(gap - 100);
    let relax_entry = entry_gap >= 0 && entry_gap < gap;
    let entry_gap_sq = if relax_entry { Seg::square(entry_gap - 100) } else { gap_sq };
    let radius_sq = Seg::square(transition_radius);

    for i in 0..p.segment_count() {
        let sp = p.csegment(i);
        let p_near_entry = relax_entry && ((sp.a + sp.b) / 2.0 - entry_mid).squared_euclidean_norm() <= radius_sq;

        for j in 0..n.segment_count() {
            let sn = n.csegment(j);
            let dist_sq = sp.squared_distance_seg(&sn);
            let mut limit_sq = gap_sq;
            if p_near_entry && ((sn.a + sn.b) / 2.0 - entry_mid).squared_euclidean_norm() <= radius_sq {
                limit_sq = entry_gap_sq;
            }
            if dist_sq < limit_sq {
                return false;
            }
        }
    }
    true
}

fn make_gap_vector(dir: V2, length: i32) -> V2 {
    let mut l = length / 2;
    if dir.euclidean_norm() == 0 {
        return dir;
    }
    loop {
        let rv = dir.resize(l);
        l += 1;
        if (rv * 2).euclidean_norm() >= length {
            return rv;
        }
    }
}

#[derive(Clone, Debug)]
pub struct DpGateways {
    pub gap: i32,
    pub via_gap: i32,
    pub via_diameter: i32,
    pub fit_vias: bool,
    pub gateways: Vec<DpGateway>,
}

impl DpGateways {
    pub fn new(gap: i32) -> DpGateways {
        DpGateways { gap, via_gap: gap, via_diameter: 0, fit_vias: true, gateways: Vec::new() }
    }

    pub fn clear(&mut self) {
        self.gateways.clear();
    }

    pub fn set_fit_vias(&mut self, enable: bool, diameter: i32, via_gap: i32) {
        self.fit_vias = enable;
        self.via_diameter = diameter;
        self.via_gap = if via_gap < 0 { self.gap } else { via_gap };
    }

    pub fn gateways(&mut self) -> &mut Vec<DpGateway> {
        &mut self.gateways
    }

    pub fn cgateways(&self) -> &[DpGateway] {
        &self.gateways
    }

    pub fn fit_gateways(&self, entry: &DpGateways, target: &DpGateways, pref_diagonal: bool, dp: &mut DiffPair) -> bool {
        let mut best: Option<(ShapeLineChain, ShapeLineChain)> = None;
        let mut best_score = -1000;

        for g_entry in &entry.gateways {
            for g_target in &target.gateways {
                for preferred in [false, true] {
                    let mut score = if preferred { 0 } else { -3 };
                    score += g_entry.priority();
                    score += g_target.priority();

                    if score >= best_score {
                        let mut l = DiffPair::with_gap(self.gap);
                        let diagonal = if preferred { pref_diagonal } else { !pref_diagonal };
                        if l.build_initial(g_entry, g_target, diagonal) {
                            best = Some((l.p, l.n));
                            best_score = score;
                        }
                    }
                }
            }
        }

        match best {
            Some((p, n)) => {
                dp.set_gap(self.gap);
                dp.set_shape(p, n, false);
                true
            }
            None => false,
        }
    }

    fn check_diagonal_alignment(&self, a: V2, b: V2) -> bool {
        let dir = V2::new((a.x - b.x).abs(), (a.y - b.y).abs());
        (dir.x == 0 && dir.y != 0) || dir.x == dir.y || (dir.y == 0 && dir.x != 0)
    }

    pub fn filter_by_orientation(&mut self, angle_mask: i32, ref_orientation: Direction45) {
        self.gateways.retain(|dp| {
            let orient = Direction45::from_vector(dp.anchor_p() - dp.anchor_n(), false);
            orient.angle(&ref_orientation) as i32 & angle_mask == 0
        });
    }

    pub fn build_from_primitive_pair(&mut self, pair: &DpPrimitivePair, prefer_diagonal: bool) {
        let mut p0_p = V2::ZERO;
        let mut p0_n = V2::ZERO;
        let mut ortho_fan_distance = 0;
        let mut diag_fan_distance = 0;
        let mut sh_p: Option<ShapeRef<'_>> = None;

        let (Some(prim_p), Some(prim_n)) = (pair.prim_p(), pair.prim_n()) else {
            self.build_generic(pair.anchor_p(), pair.anchor_n(), true, false);
            return;
        };

        let pv_mask = SOLID_T | VIA_T;

        if prim_p.of_kind(pv_mask) && prim_n.of_kind(pv_mask) {
            p0_p = pair.anchor_p();
            p0_n = pair.anchor_n();
            sh_p = prim_p.shape(-1);
        } else if prim_p.of_kind(SEGMENT_T | ARC_T) && prim_n.of_kind(SEGMENT_T | ARC_T) {
            self.build_dp_continuation(pair, prefer_diagonal);
            return;
        }

        let major_direction = (p0_p - p0_n).perpendicular();

        let Some(sh_p) = sh_p else { return };

        match sh_p {
            ShapeRef::Circle(_) => {
                self.build_generic(p0_p, p0_n, true, false);
                return;
            }
            ShapeRef::Rect(r) => {
                let mut w = r.width();
                let mut h = r.height();
                if w < h {
                    std::mem::swap(&mut w, &mut h);
                }
                ortho_fan_distance = (w + 1) * 3 / 2;
                diag_fan_distance = w - h;
            }
            ShapeRef::Segment(s) => {
                let w = s.width();
                let seg = *s.get_seg();
                ortho_fan_distance = w + (seg.b - seg.a).euclidean_norm();
                diag_fan_distance = (seg.b - seg.a).euclidean_norm();
            }
            ShapeRef::Simple(_) | ShapeRef::Compound(_) => {
                let bbox = sh_p.bbox(0);
                let mut w = bbox.width() as i32;
                let mut h = bbox.height() as i32;
                if w < h {
                    std::mem::swap(&mut w, &mut h);
                }
                ortho_fan_distance = (w + 1) * 3 / 2;
                diag_fan_distance = w - h;
            }
            _ => {}
        }

        if self.check_diagonal_alignment(p0_p, p0_n) {
            let pad_dist = (p0_p - p0_n).euclidean_norm();

            for k in 0..2 {
                let dir = if k == 0 {
                    make_gap_vector(major_direction, ortho_fan_distance)
                } else {
                    make_gap_vector(major_direction, diag_fan_distance)
                };

                let d = 0.max(pad_dist - self.gap);
                let dp = make_gap_vector(dir, d);
                let dv = make_gap_vector(p0_n - p0_p, d);

                for i in 0..2 {
                    let sign = if i != 0 { -1 } else { 1 };

                    let gw_p = p0_p + (dir + dp) * sign + dv;
                    let gw_n = p0_n + (dir + dp) * sign - dv;

                    let entry_p = ShapeLineChain::from_points(&[p0_p, p0_p + dir * sign, gw_p], false);
                    let entry_n = ShapeLineChain::from_points(&[p0_n, p0_n + dir * sign, gw_n], false);

                    let mut gw = DpGateway::new(gw_p, gw_n, false);
                    gw.set_entry_lines(entry_p, entry_n);
                    gw.set_priority(100 - k);
                    self.gateways.push(gw);
                }
            }
        }

        self.build_generic(p0_p, p0_n, true, false);
    }

    pub fn build_for_cursor(&mut self, cursor_pos: V2) {
        let gap = if self.fit_vias { self.via_gap + self.via_diameter } else { self.gap };

        for diagonal in [false, true] {
            for i in 0..4 {
                let mut dir;
                if !diagonal {
                    dir = make_gap_vector(V2::new(gap, gap), gap);
                    if i % 2 == 0 {
                        dir.x = -dir.x;
                    }
                    if i / 2 == 0 {
                        dir.y = -dir.y;
                    }
                } else {
                    let s = if i % 2 != 0 { -1 } else { 1 };
                    if i / 2 == 0 {
                        dir = V2::new((gap + 1) / 2 * s, 0);
                    } else {
                        dir = V2::new(0, (gap + 1) / 2 * s);
                    }
                }

                if self.fit_vias {
                    self.build_generic(cursor_pos + dir, cursor_pos - dir, true, true);
                } else {
                    self.gateways.push(DpGateway::new(cursor_pos + dir, cursor_pos - dir, diagonal));
                }
            }
        }
    }

    fn build_entries(&mut self, p0_p: V2, p0_n: V2) {
        for g in &mut self.gateways {
            if !g.has_entry_lines() {
                let lead_p = build_initial_trace(g.anchor_p(), p0_p, g.is_diagonal()).reverse();
                let lead_n = build_initial_trace(g.anchor_n(), p0_n, g.is_diagonal()).reverse();
                g.set_entry_lines(lead_p, lead_n);
            }
        }
    }

    fn build_dp_continuation(&mut self, pair: &DpPrimitivePair, is_diagonal: bool) {
        let mut gw = DpGateway::new(pair.anchor_p(), pair.anchor_n(), is_diagonal);
        gw.set_priority(100);
        self.gateways.push(gw);

        if !pair.directional() {
            return;
        }

        const EPSILON: i32 = 5;
        const SIN_22_5: f64 = 0.38268;
        const SIN_23_5: f64 = 0.39875;

        let add_angled_gateways = |gateways: &mut Vec<DpGateway>, length: i32, priority: i32| {
            let mut entry_line_p = ShapeLineChain::new();
            entry_line_p.append(pair.anchor_p(), false);
            entry_line_p.append(pair.anchor_p() + pair.dir_p().to_vector().resize(length), false);
            let mut gw_extend_p = DpGateway::new(entry_line_p.clast_point(), pair.anchor_n(), is_diagonal);
            gw_extend_p.set_priority(priority);
            gw_extend_p.set_entry_lines(entry_line_p, ShapeLineChain::new());
            gateways.push(gw_extend_p);

            let mut entry_line_n = ShapeLineChain::new();
            entry_line_n.append(pair.anchor_n(), false);
            entry_line_n.append(pair.anchor_n() + pair.dir_n().to_vector().resize(length), false);
            let mut gw_extend_n = DpGateway::new(pair.anchor_p(), entry_line_n.clast_point(), is_diagonal);
            gw_extend_n.set_priority(priority);
            gw_extend_n.set_entry_lines(ShapeLineChain::new(), entry_line_n);
            gateways.push(gw_extend_n);
        };

        let delta = pair.anchor_p() - pair.anchor_n();

        if delta.x.abs() < EPSILON || delta.y.abs() < EPSILON || (delta.x - delta.y).abs() < EPSILON {
            add_angled_gateways(&mut self.gateways, ki_round(self.gap as f64 * SIN_22_5), 20);
            add_angled_gateways(&mut self.gateways, ki_round(self.gap as f64 * SIN_23_5), 5);
        }
    }

    pub fn build_generic(&mut self, p0_p: V2, p0_n: V2, build_entries: bool, via_mode: bool) {
        const PAD_TO_GAP_THRESHOLD: i32 = 3;
        let pad_dist = (p0_n - p0_p).euclidean_norm();
        let gap = self.gap;

        let st_p = [
            Seg::new(p0_p + V2::new(-100, 0), p0_p + V2::new(100, 0)),
            Seg::new(p0_p + V2::new(0, -100), p0_p + V2::new(0, 100)),
        ];
        let st_n = [
            Seg::new(p0_n + V2::new(-100, 0), p0_n + V2::new(100, 0)),
            Seg::new(p0_n + V2::new(0, -100), p0_n + V2::new(0, 100)),
        ];
        let d_p = [
            Seg::new(p0_p + V2::new(-100, -100), p0_p + V2::new(100, 100)),
            Seg::new(p0_p + V2::new(100, -100), p0_p + V2::new(-100, 100)),
        ];
        let d_n = [
            Seg::new(p0_n + V2::new(-100, -100), p0_n + V2::new(100, 100)),
            Seg::new(p0_n + V2::new(100, -100), p0_n + V2::new(-100, 100)),
        ];

        for i in 0..2 {
            let straight_coll = st_p[i].collinear(&st_n[i]);
            let diag_coll = d_p[i].collinear(&d_n[i]);

            if straight_coll || diag_coll {
                let dir = make_gap_vector(p0_n - p0_p, gap / 2);
                let m = (p0_p + p0_n) / 2.0;
                let prio = if pad_dist > PAD_TO_GAP_THRESHOLD * gap { 2 } else { 1 };

                if !via_mode {
                    self.gateways.push(DpGateway::with_angles(m - dir, m + dir, diag_coll, ANG_RIGHT, prio));

                    let dir = make_gap_vector(p0_n - p0_p, 2 * gap);
                    self.gateways.push(DpGateway::new(p0_p - dir, p0_p - dir + dir.perpendicular(), diag_coll));
                    self.gateways.push(DpGateway::new(p0_p - dir, p0_p - dir - dir.perpendicular(), diag_coll));
                    self.gateways.push(DpGateway::new(p0_n + dir + dir.perpendicular(), p0_n + dir, diag_coll));
                    self.gateways.push(DpGateway::new(p0_n + dir - dir.perpendicular(), p0_n + dir, diag_coll));
                }
            }
        }

        for i in 0..2 {
            for j in 0..2 {
                let mut ips = [d_n[i].intersect_lines(&d_p[j]), st_p[i].intersect_lines(&st_n[j])];

                if d_n[i].collinear(&d_p[j]) {
                    ips[0] = None;
                }
                if st_p[i].collinear(&st_p[j]) {
                    ips[1] = None;
                }

                for (k, ip) in ips.iter().enumerate() {
                    if let Some(m) = *ip {
                        if m != p0_p && m != p0_n {
                            let prio = if pad_dist > PAD_TO_GAP_THRESHOLD * gap { 10 } else { 20 };
                            let len = (gap as f64 * FRAC_1_SQRT_2).ceil() as i32;
                            let g_p = (p0_p - m).resize(len);
                            let g_n = (p0_n - m).resize(len);
                            self.gateways.push(DpGateway::with_angles(m + g_p, m + g_n, k == 0, ANG_OBTUSE, prio));
                        }
                    }
                }

                let ips = [st_n[i].intersect_lines(&d_p[j]), st_p[i].intersect_lines(&d_n[j])];

                for m in ips.iter().flatten() {
                    let m = *m;
                    if !via_mode && m != p0_p && m != p0_n {
                        let g_p = (p0_p - m).resize((gap as f64 * SQRT_2).ceil() as i32);
                        let g_n = (p0_n - m).resize((gap as f64).ceil() as i32);
                        if angle(g_p, g_n) != AngleType::Acute {
                            self.gateways.push(DpGateway::new(m + g_p, m + g_n, true));
                        }

                        let g_p = (p0_p - m).resize(gap);
                        let g_n = (p0_n - m).resize((gap as f64 * SQRT_2).ceil() as i32);
                        if angle(g_p, g_n) != AngleType::Acute {
                            self.gateways.push(DpGateway::new(m + g_p, m + g_n, true));
                        }
                    }
                }
            }
        }

        if build_entries {
            self.build_entries(p0_p, p0_n);
        }
    }
}
