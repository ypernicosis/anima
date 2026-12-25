// Port of KiCad 10.0.8 pcbnew/router/pns_meander.h and pns_meander.cpp.

use std::f64::consts::PI;

use crate::geom::eda_angle::{EdaAngle, ANGLE_90};
use crate::geom::seg::{Ecoord, Seg};
use crate::geom::shape_arc::ShapeArc;
use crate::geom::shape_line_chain::ShapeLineChain;
use crate::geom::trigo::rotate_point_d;
use crate::geom::vector2d::V2D;
use crate::geom::V2;
use crate::libeval::drc_rule::MinOptMax;

use super::pns_meander_placer_base::MeanderPlacerBase;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeanderType {
    Single,
    Start,
    Finish,
    Turn,
    CheckStart,
    CheckFinish,
    Corner,
    Arc,
    Empty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeanderStyle {
    Round = 1,
    Chamfer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeanderSide {
    Left = -1,
    Default = 0,
    Right = 1,
}

impl MeanderSide {
    fn flipped(self) -> MeanderSide {
        match self {
            MeanderSide::Left => MeanderSide::Right,
            MeanderSide::Default => MeanderSide::Default,
            MeanderSide::Right => MeanderSide::Left,
        }
    }
}

fn deg2rad(deg: f64) -> f64 {
    deg * PI / 180.0
}

#[derive(Clone, Debug, PartialEq)]
pub struct MeanderSettings {
    pub min_amplitude: i32,
    pub max_amplitude: i32,
    pub spacing: i32,
    pub step: i32,
    pub len_pad_to_die: i32,
    pub target_length: MinOptMax<i64>,
    pub target_length_delay: MinOptMax<i64>,
    pub target_skew: MinOptMax<i32>,
    pub target_skew_delay: MinOptMax<i32>,
    pub override_custom_rules: bool,
    pub corner_style: MeanderStyle,
    pub corner_radius_percentage: i32,
    pub single_sided: bool,
    pub initial_side: MeanderSide,
    pub length_tolerance: i32,
    pub keep_endpoints: bool,
    pub is_time_domain: bool,
    pub net_class: Option<String>,
}

impl MeanderSettings {
    pub const DEFAULT_LENGTH_TOLERANCE: i64 = 100_000;
    pub const LENGTH_UNCONSTRAINED: i64 = 1_000_000 * 1_000_000;
    pub const DEFAULT_DELAY_TOLERANCE: i64 = 100_000;
    pub const DELAY_UNCONSTRAINED: i64 = 1_000_000 * 1_000_000;
    pub const SKEW_UNCONSTRAINED: i32 = i32::MAX;

    pub fn set_target_length(&mut self, opt: i64) {
        self.target_length.set_opt(opt);
        if opt == MeanderSettings::LENGTH_UNCONSTRAINED {
            self.target_length.set_min(0);
            self.target_length.set_max(opt);
        } else {
            self.target_length.set_min(opt - MeanderSettings::DEFAULT_LENGTH_TOLERANCE);
            self.target_length.set_max(opt + MeanderSettings::DEFAULT_LENGTH_TOLERANCE);
        }
    }

    pub fn set_target_length_constraint(&mut self, constraint: &MinOptMax<i32>) {
        self.set_target_length(constraint.opt() as i64);
        if constraint.has_min() {
            self.target_length.set_min(constraint.min() as i64);
        }
        if constraint.has_max() {
            self.target_length.set_max(constraint.max() as i64);
        }
    }

    pub fn set_target_length_delay(&mut self, opt: i64) {
        self.target_length_delay.set_opt(opt);
        if opt == MeanderSettings::DELAY_UNCONSTRAINED {
            self.target_length_delay.set_min(0);
            self.target_length_delay.set_max(opt);
        } else {
            self.target_length_delay.set_min(opt - MeanderSettings::DEFAULT_DELAY_TOLERANCE);
            self.target_length_delay.set_max(opt + MeanderSettings::DEFAULT_DELAY_TOLERANCE);
        }
    }

    pub fn set_target_length_delay_constraint(&mut self, constraint: &MinOptMax<i32>) {
        self.set_target_length_delay(constraint.opt() as i64);
        if constraint.has_min() {
            self.target_length_delay.set_min(constraint.min() as i64);
        }
        if constraint.has_max() {
            self.target_length_delay.set_max(constraint.max() as i64);
        }
    }

    pub fn set_target_skew(&mut self, opt: i32) {
        self.target_skew.set_opt(opt);
        if opt == MeanderSettings::SKEW_UNCONSTRAINED {
            self.target_skew.set_min(0);
            self.target_skew.set_max(opt);
        } else {
            self.target_skew.set_min((opt as i64 - MeanderSettings::DEFAULT_LENGTH_TOLERANCE) as i32);
            self.target_skew.set_max((opt as i64 + MeanderSettings::DEFAULT_LENGTH_TOLERANCE) as i32);
        }
    }

    pub fn set_target_skew_constraint(&mut self, constraint: &MinOptMax<i32>) {
        self.set_target_skew(constraint.opt());
        if constraint.has_min() {
            self.target_skew.set_min(constraint.min());
        }
        if constraint.has_max() {
            self.target_skew.set_max(constraint.max());
        }
    }

    pub fn set_target_skew_delay(&mut self, opt: i32) {
        self.target_skew_delay.set_opt(opt);
        if opt == MeanderSettings::SKEW_UNCONSTRAINED {
            self.target_skew_delay.set_min(0);
            self.target_skew_delay.set_max(opt);
        } else {
            self.target_skew_delay.set_min((opt as i64 - MeanderSettings::DEFAULT_LENGTH_TOLERANCE) as i32);
            self.target_skew_delay.set_max((opt as i64 + MeanderSettings::DEFAULT_LENGTH_TOLERANCE) as i32);
        }
    }

    pub fn set_target_skew_delay_constraint(&mut self, constraint: &MinOptMax<i32>) {
        self.set_target_skew_delay(constraint.opt());
        if constraint.has_min() {
            self.target_skew_delay.set_min(constraint.min());
        }
        if constraint.has_max() {
            self.target_skew_delay.set_max(constraint.max());
        }
    }
}

impl Default for MeanderSettings {
    fn default() -> MeanderSettings {
        let mut s = MeanderSettings {
            min_amplitude: 200000,
            max_amplitude: 1000000,
            spacing: 600000,
            step: 50000,
            len_pad_to_die: 0,
            target_length: MinOptMax::default(),
            target_length_delay: MinOptMax::default(),
            target_skew: MinOptMax::default(),
            target_skew_delay: MinOptMax::default(),
            override_custom_rules: false,
            corner_style: MeanderStyle::Round,
            corner_radius_percentage: 80,
            single_sided: false,
            initial_side: MeanderSide::Left,
            length_tolerance: 0,
            keep_endpoints: false,
            is_time_domain: false,
            net_class: None,
        };
        s.set_target_length(MeanderSettings::LENGTH_UNCONSTRAINED);
        s.set_target_length_delay(MeanderSettings::DELAY_UNCONSTRAINED);
        s.set_target_skew(0);
        s.set_target_skew_delay(0);
        s
    }
}

#[derive(Clone, Debug)]
pub struct MeanderShape {
    pub type_: MeanderType,
    pub dual: bool,
    pub width: i32,
    pub amplitude: i32,
    pub baseline_offset: i32,
    pub mean_corner_radius: i32,
    pub target_base_len: i32,
    pub p0: V2,
    pub base_seg: Seg,
    pub clipped_base_seg: Seg,
    pub side: bool,
    pub shapes: [ShapeLineChain; 2],
    pub base_index: i32,
    pub current_dir: V2D,
    pub current_pos: V2D,
}

impl MeanderShape {
    pub fn new(width: i32, is_dual: bool) -> MeanderShape {
        MeanderShape {
            type_: MeanderType::Single,
            dual: is_dual,
            width,
            amplitude: 0,
            baseline_offset: 0,
            mean_corner_radius: 0,
            target_base_len: 0,
            p0: V2::ZERO,
            base_seg: Seg::default(),
            clipped_base_seg: Seg::default(),
            side: false,
            shapes: [ShapeLineChain::new(), ShapeLineChain::new()],
            base_index: 0,
            current_dir: V2D::new(0.0, 0.0),
            current_pos: V2D::new(0.0, 0.0),
        }
    }

    pub fn set_type(&mut self, type_: MeanderType) {
        self.type_ = type_;
    }

    pub fn type_(&self) -> MeanderType {
        self.type_
    }

    pub fn set_base_index(&mut self, index: i32) {
        self.base_index = index;
    }

    pub fn base_index(&self) -> i32 {
        self.base_index
    }

    pub fn amplitude(&self) -> i32 {
        self.amplitude
    }

    pub fn is_dual(&self) -> bool {
        self.dual
    }

    pub fn side(&self) -> bool {
        self.side
    }

    pub fn end(&self) -> V2 {
        self.clipped_base_seg.b
    }

    pub fn cline(&self, shape: usize) -> &ShapeLineChain {
        &self.shapes[shape]
    }

    pub fn base_segment(&self) -> &Seg {
        &self.clipped_base_seg
    }

    pub fn width(&self) -> i32 {
        self.width
    }

    pub fn set_baseline_offset(&mut self, offset: i32) {
        self.baseline_offset = offset;
    }

    pub fn set_target_baseline_length(&mut self, length: i32) {
        self.target_base_len = length;
    }

    pub fn min_amplitude(&self, placer: &dyn MeanderPlacerBase) -> i32 {
        let mut min_amplitude = placer.meander_settings().min_amplitude;
        if placer.meander_settings().corner_style == MeanderStyle::Round {
            min_amplitude = min_amplitude.max(self.baseline_offset.abs() + self.width);
        } else {
            let correction = (self.width as f64 * (1.0 - deg2rad(22.5).tan()).tan()) as i32;
            min_amplitude = min_amplitude.max(self.baseline_offset.abs() + correction);
        }
        min_amplitude
    }

    fn corner_radius(&self, placer: &dyn MeanderPlacerBase) -> i32 {
        if self.amplitude == 0 {
            return 0;
        }
        let min_cr = if placer.meander_settings().corner_style == MeanderStyle::Round {
            self.baseline_offset.abs() + self.width / 2
        } else {
            (self.baseline_offset.abs() as f64 + (self.width / 2) as f64 * (1.0 - deg2rad(22.5).tan())) as i32
        };

        let max_cr1 = (self.amplitude + self.baseline_offset.abs()) / 2;
        let max_cr2 = self.spacing(placer) / 2;
        let max_cr = max_cr1.min(max_cr2);

        if max_cr < min_cr {
            return max_cr;
        }

        let r_percent = placer.meander_settings().corner_radius_percentage;
        let opt_cr = (self.spacing(placer) as Ecoord * r_percent as Ecoord / 200) as i32;

        opt_cr.clamp(min_cr, max_cr)
    }

    fn spacing(&self, placer: &dyn MeanderPlacerBase) -> i32 {
        if !self.dual {
            (self.width + placer.clearance()).max(placer.meander_settings().spacing)
        } else {
            let sp = self.width + placer.clearance() + 2 * self.baseline_offset.abs();
            sp.max(placer.meander_settings().spacing)
        }
    }

    fn make_miter_shape(&self, placer: &dyn MeanderPlacerBase, p: V2D, dir: V2D, side: bool) -> ShapeLineChain {
        let mut lc = ShapeLineChain::new();

        if dir.euclidean_norm() == 0.0 {
            lc.append(p.to_v2(), false);
            return lc;
        }

        let dir_u = dir;
        let dir_v = dir.perpendicular();
        let side_sign = if side { -1.0 } else { 1.0 };

        let end_point = p + dir_u + dir_v * side_sign;
        let mut pt = p;
        lc.append_xy(pt.x as i32, pt.y as i32);

        match placer.meander_settings().corner_style {
            MeanderStyle::Round => {
                let arc_end = V2::new(end_point.x as i32, end_point.y as i32);
                let mut arc = ShapeArc::default();
                arc.construct_from_start_end_angle(p.to_v2(), arc_end, if side { -ANGLE_90 } else { ANGLE_90 }, 0.0);
                lc.append_arc(&arc);
            }
            MeanderStyle::Chamfer => {
                let radius = dir.euclidean_norm();
                let mut correction = 0.0;
                if self.dual && radius > self.mean_corner_radius as f64 {
                    correction = (-2 * self.baseline_offset.abs()) as f64 * deg2rad(22.5).tan();
                }
                let dir_cu = dir_u.resize(correction);
                let dir_cv = dir_v.resize(correction);

                pt = p - dir_cu;
                lc.append_xy(pt.x as i32, pt.y as i32);
                pt = p + dir_u + (dir_v + dir_cv) * side_sign;
                lc.append_xy(pt.x as i32, pt.y as i32);
                pt = end_point;
                lc.append_xy(pt.x as i32, pt.y as i32);
            }
        }
        lc
    }

    fn start(&mut self, target: &mut ShapeLineChain, where_: V2D, dir: V2D) {
        target.clear();
        target.append(where_.to_v2(), false);
        self.current_dir = dir;
        self.current_pos = where_;
    }

    fn forward(&mut self, target: &mut ShapeLineChain, length: i32) {
        if length < 5 {
            return;
        }
        self.current_pos += self.current_dir.resize(length as f64);
        target.append(self.current_pos.to_v2(), false);
    }

    fn turn(&mut self, angle: EdaAngle) {
        rotate_point_d(&mut self.current_dir, angle);
    }

    fn miter(&mut self, placer: &dyn MeanderPlacerBase, target: &mut ShapeLineChain, radius: i32, side: bool) {
        if radius <= 0 {
            self.turn(if side { ANGLE_90 } else { -ANGLE_90 });
            return;
        }
        let dir = self.current_dir.resize(radius as f64);
        let lc = self.make_miter_shape(placer, self.current_pos, dir, side);
        self.current_pos = lc.clast_point().to_v2d();
        self.turn(if side { ANGLE_90 } else { -ANGLE_90 });
        target.append_chain(&lc);
    }

    fn u_shape(&mut self, placer: &dyn MeanderPlacerBase, target: &mut ShapeLineChain, sides: i32, corner: i32, top: i32) {
        self.forward(target, sides);
        self.miter(placer, target, corner, true);
        self.forward(target, top);
        self.miter(placer, target, corner, true);
        self.forward(target, sides);
    }

    fn gen_meander_shape(
        &mut self,
        placer: &dyn MeanderPlacerBase,
        p: V2D,
        dir: V2D,
        side: bool,
        type_: MeanderType,
        baseline_offset: i32,
    ) -> ShapeLineChain {
        let mut cr = self.corner_radius(placer);
        let mut offset = baseline_offset;
        let spc = self.spacing(placer);
        let amplitude = self.amplitude;
        let target_base_len = self.target_base_len;

        if side {
            offset *= -1;
        }

        let dir_u_b = dir.resize(offset as f64);
        let dir_v_b = dir_u_b.perpendicular();

        if 2 * cr > amplitude + offset.abs() {
            cr = (amplitude + offset.abs()) / 2;
        }
        if 2 * cr > spc {
            cr = spc / 2;
        }
        if cr - offset < 0 {
            cr = offset;
        }

        self.mean_corner_radius = cr;

        let s_corner = cr - offset;
        let u_corner = cr + offset;
        let start_side = amplitude - 2 * cr + offset.abs();
        let turn_side = amplitude - cr;
        let mut top = spc - 2 * cr;

        let mut lc = ShapeLineChain::new();

        self.start(&mut lc, p + dir_v_b, dir);

        match type_ {
            MeanderType::Empty => {
                lc.append((p + dir_v_b + dir).to_v2(), false);
            }
            MeanderType::Start => {
                if target_base_len != 0 {
                    top = top.max(target_base_len - s_corner - u_corner * 2 + offset);
                }
                self.miter(placer, &mut lc, s_corner, false);
                self.u_shape(placer, &mut lc, start_side, u_corner, top);
                self.forward(&mut lc, s_corner.min(u_corner));
                self.forward(&mut lc, offset.abs());
            }
            MeanderType::Finish => {
                if target_base_len != 0 {
                    top = top.max(target_base_len - cr - spc);
                }
                self.start(&mut lc, p - dir_u_b, dir);
                self.turn(-ANGLE_90);
                self.forward(&mut lc, s_corner.min(u_corner));
                self.forward(&mut lc, offset.abs());
                self.u_shape(placer, &mut lc, start_side, u_corner, top);
                self.miter(placer, &mut lc, s_corner, false);

                if target_base_len >= spc + cr {
                    lc.append((p + dir_v_b + dir.resize(target_base_len as f64)).to_v2(), false);
                } else {
                    lc.append((p + dir_v_b + dir.resize((2 * spc - cr) as f64)).to_v2(), false);
                }
            }
            MeanderType::Turn => {
                if target_base_len != 0 {
                    top = top.max(target_base_len - u_corner * 2 + offset * 2);
                }
                self.start(&mut lc, p - dir_u_b, dir);
                self.turn(-ANGLE_90);
                self.forward(&mut lc, offset.abs());
                self.u_shape(placer, &mut lc, turn_side, u_corner, top);
                self.forward(&mut lc, offset.abs());
            }
            MeanderType::Single => {
                if target_base_len != 0 {
                    top = top.max((target_base_len - s_corner * 2 - u_corner * 2) / 2);
                }
                self.miter(placer, &mut lc, s_corner, false);
                self.u_shape(placer, &mut lc, start_side, u_corner, top);
                self.miter(placer, &mut lc, s_corner, false);
                lc.append((p + dir_v_b + dir.resize((2 * spc) as f64)).to_v2(), false);
            }
            _ => {}
        }

        if side {
            let axis = Seg::new(p.to_v2(), (p + dir).to_v2());
            lc.mirror_seg(&axis);
        }

        lc
    }

    pub fn fit(
        &mut self,
        placer: &dyn MeanderPlacerBase,
        result: &MeanderedLine,
        type_: MeanderType,
        seg: &Seg,
        p: V2,
        side: bool,
    ) -> bool {
        let mut check_mode = false;
        let mut prim1 = MeanderType::Empty;
        let mut prim2 = MeanderType::Empty;

        if type_ == MeanderType::CheckStart {
            prim1 = MeanderType::Start;
            prim2 = MeanderType::Turn;
            check_mode = true;
        } else if type_ == MeanderType::CheckFinish {
            prim1 = MeanderType::Turn;
            prim2 = MeanderType::Finish;
            check_mode = true;
        }

        if check_mode {
            let mut m1 = MeanderShape::new(self.width, self.dual);
            let mut m2 = MeanderShape::new(self.width, self.dual);
            m1.set_baseline_offset(self.baseline_offset);
            m2.set_baseline_offset(self.baseline_offset);

            let c1 = m1.fit(placer, result, prim1, seg, p, side);
            let mut c2 = false;
            if c1 {
                c2 = m2.fit(placer, result, prim2, seg, m1.end(), !side);
            }

            if c1 && c2 {
                self.type_ = prim1;
                self.shapes[0] = m1.shapes[0].clone();
                self.shapes[1] = m1.shapes[1].clone();
                self.base_seg = *seg;
                self.p0 = p;
                self.side = side;
                self.amplitude = m1.amplitude();
                self.dual = m1.dual;
                self.base_seg = m1.base_seg;
                self.base_index = m1.base_index;
                self.update_base_segment();
                self.baseline_offset = m1.baseline_offset;
                return true;
            }
            return false;
        }

        let st_max_amplitude = placer.meander_settings().max_amplitude;
        let st_step = placer.meander_settings().step;
        let min_ampl = self.min_amplitude(placer);
        let max_ampl = st_max_amplitude.max(min_ampl);
        let min_corner_radius = self.width / 2;

        let mut ampl = max_ampl;
        while ampl >= min_ampl {
            self.amplitude = ampl;
            let dir = (seg.b - seg.a).to_v2d();

            if self.dual {
                self.shapes[0] = self.gen_meander_shape(placer, p.to_v2d(), dir, side, type_, self.baseline_offset);
                self.shapes[1] = self.gen_meander_shape(placer, p.to_v2d(), dir, side, type_, -self.baseline_offset);
            } else {
                self.shapes[0] = self.gen_meander_shape(placer, p.to_v2d(), dir, side, type_, 0);
            }

            self.type_ = type_;
            self.base_seg = *seg;
            self.p0 = p;
            self.side = side;

            self.update_base_segment();

            if self.mean_corner_radius >= min_corner_radius && placer.check_fit(result, self) {
                return true;
            }
            ampl -= st_step;
        }
        false
    }

    pub fn recalculate(&mut self, placer: &dyn MeanderPlacerBase) {
        let dir = (self.base_seg.b - self.base_seg.a).to_v2d();
        let offset = if self.dual { self.baseline_offset } else { 0 };
        self.shapes[0] = self.gen_meander_shape(placer, self.p0.to_v2d(), dir, self.side, self.type_, offset);
        if self.dual {
            self.shapes[1] = self.gen_meander_shape(placer, self.p0.to_v2d(), dir, self.side, self.type_, -self.baseline_offset);
        }
        self.update_base_segment();
    }

    pub fn resize(&mut self, placer: &dyn MeanderPlacerBase, ampl: i32) {
        if ampl < 0 {
            return;
        }
        let min_ampl = self.min_amplitude(placer);
        self.amplitude = ampl.max(min_ampl);
        self.recalculate(placer);
    }

    pub fn make_empty(&mut self, placer: &dyn MeanderPlacerBase) {
        self.update_base_segment();

        let dir = (self.clipped_base_seg.b - self.clipped_base_seg.a).to_v2d();

        self.type_ = MeanderType::Empty;
        self.amplitude = 0;

        let offset = if self.dual { self.baseline_offset } else { 0 };
        self.shapes[0] = self.gen_meander_shape(placer, self.p0.to_v2d(), dir, self.side, self.type_, offset);
        if self.dual {
            self.shapes[1] = self.gen_meander_shape(placer, self.p0.to_v2d(), dir, self.side, self.type_, -self.baseline_offset);
        }
    }

    pub fn make_corner(&mut self, p1: V2, p2: V2) {
        self.set_type(MeanderType::Corner);
        self.shapes[0].clear();
        self.shapes[1].clear();
        self.shapes[0].append(p1, false);
        self.shapes[1].append(p2, false);
        self.clipped_base_seg.a = p1;
        self.clipped_base_seg.b = p1;
    }

    pub fn make_arc(&mut self, arc1: &ShapeArc, arc2: &ShapeArc) {
        self.set_type(MeanderType::Corner);
        self.shapes[0].clear();
        self.shapes[1].clear();
        self.shapes[0].append_arc(arc1);
        self.shapes[1].append_arc(arc2);
        self.clipped_base_seg.a = arc1.p1();
        self.clipped_base_seg.b = arc1.p1();
    }

    pub fn baseline_length(&self) -> i32 {
        self.clipped_base_seg.length()
    }

    pub fn current_length(&self) -> i64 {
        self.cline(0).length()
    }

    pub fn min_tunable_length(&self, placer: &dyn MeanderPlacerBase) -> i64 {
        let mut copy = self.clone();
        copy.set_target_baseline_length(self.baseline_length());
        let min_amplitude = copy.min_amplitude(placer);
        copy.resize(placer, min_amplitude);
        copy.current_length()
    }

    fn update_base_segment(&mut self) {
        if self.dual {
            let midp_a = (self.cline(0).cpoint(0) + self.cline(1).cpoint(0)) / 2.0;
            let midp_b = (self.cline(0).clast_point() + self.cline(1).clast_point()) / 2.0;
            self.clipped_base_seg.a = self.base_seg.line_project(midp_a);
            self.clipped_base_seg.b = self.base_seg.line_project(midp_b);
        } else {
            self.clipped_base_seg.a = self.base_seg.line_project(self.cline(0).cpoint(0));
            self.clipped_base_seg.b = self.base_seg.line_project(self.cline(0).clast_point());
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct MeanderedLine {
    pub last: V2,
    pub meanders: Vec<MeanderShape>,
    pub dual: bool,
    pub width: i32,
    pub baseline_offset: i32,
}

impl MeanderedLine {
    pub fn new(is_dual: bool) -> MeanderedLine {
        MeanderedLine { dual: is_dual, ..MeanderedLine::default() }
    }

    pub fn add_corner(&mut self, a: V2, b: V2) {
        let mut m = MeanderShape::new(self.width, self.dual);
        m.make_corner(a, b);
        self.last = a;
        self.meanders.push(m);
    }

    pub fn add_arc(&mut self, arc1: &ShapeArc, arc2: &ShapeArc) {
        let mut m = MeanderShape::new(self.width, self.dual);
        m.make_arc(arc1, arc2);
        self.last = arc1.p1();
        self.meanders.push(m);
    }

    pub fn add_meander(&mut self, shape: MeanderShape) {
        self.last = shape.base_segment().b;
        self.meanders.push(shape);
    }

    pub fn clear(&mut self) {
        self.meanders.clear();
    }

    pub fn set_width(&mut self, width: i32) {
        self.width = width;
    }

    pub fn set_baseline_offset(&mut self, offset: i32) {
        self.baseline_offset = offset;
    }

    pub fn meanders(&mut self) -> &mut Vec<MeanderShape> {
        &mut self.meanders
    }

    fn flip_initial_side(placer: &mut dyn MeanderPlacerBase) {
        let mut settings = placer.meander_settings().clone();
        settings.initial_side = settings.initial_side.flipped();
        placer.update_settings(&settings);
    }

    fn add_single_if_fits(
        &mut self,
        placer: &mut dyn MeanderPlacerBase,
        m: &mut MeanderShape,
        base: &Seg,
        single_sided: bool,
        side: &mut bool,
        started: &mut bool,
    ) -> bool {
        let mut fail = true;

        if m.fit(&*placer, self, MeanderType::Single, base, self.last, *side) {
            self.add_meander(m.clone());
            fail = false;
            *started = false;
        }

        if fail && !single_sided && m.fit(&*placer, self, MeanderType::Single, base, self.last, !*side) {
            if !*started {
                MeanderedLine::flip_initial_side(placer);
            }
            self.add_meander(m.clone());
            fail = false;
            *started = false;
            *side = !*side;
        }
        fail
    }

    pub fn meander_segment(&mut self, placer: &mut dyn MeanderPlacerBase, base: &Seg, side_in: bool, base_index: i32) {
        let base_len = base.length() as f64;

        let single_sided = placer.meander_settings().single_sided;
        let mut side = side_in;
        let dir = (base.b - base.a).to_v2d();

        if !self.dual {
            self.add_corner(base.a, V2::ZERO);
        }

        let mut turning = false;
        let mut started = false;

        self.last = base.a;

        loop {
            let mut m = MeanderShape::new(self.width, self.dual);
            m.set_baseline_offset(self.baseline_offset);
            m.set_base_index(base_index);

            let thr = m.spacing(&*placer) as f64;

            let mut fail = false;
            let remaining = base_len - (self.last - base.a).euclidean_norm() as f64;

            if remaining < placer.meander_settings().step as f64 {
                break;
            }

            if !single_sided && remaining > 3.0 * thr {
                if !turning {
                    for i in 0..2 {
                        let check_side = if i == 0 { side } else { !side };
                        if m.fit(&*placer, self, MeanderType::CheckStart, base, self.last, check_side) {
                            if !started && check_side != side {
                                MeanderedLine::flip_initial_side(placer);
                            }
                            turning = true;
                            self.add_meander(m.clone());
                            side = !check_side;
                            started = true;
                            break;
                        }
                    }

                    if !turning {
                        fail = self.add_single_if_fits(placer, &mut m, base, single_sided, &mut side, &mut started);
                    }
                } else {
                    let rv = m.fit(&*placer, self, MeanderType::CheckFinish, base, self.last, side);
                    if rv {
                        m.fit(&*placer, self, MeanderType::Turn, base, self.last, side);
                        self.add_meander(m.clone());
                        side = !side;
                        started = true;
                    } else {
                        m.fit(&*placer, self, MeanderType::Finish, base, self.last, side);
                        started = false;
                        self.add_meander(m.clone());
                        turning = false;
                    }
                }
            } else if !single_sided && started {
                let rv = m.fit(&*placer, self, MeanderType::Finish, base, self.last, side);
                if rv {
                    self.add_meander(m.clone());
                }
                break;
            } else if !turning && remaining > thr * 2.0 {
                fail = self.add_single_if_fits(placer, &mut m, base, single_sided, &mut side, &mut started);
            } else {
                fail = true;
            }

            let remaining = base_len - (self.last - base.a).euclidean_norm() as f64;

            if remaining < placer.meander_settings().step as f64 {
                break;
            }

            if fail {
                let mut tmp = MeanderShape::new(self.width, self.dual);
                tmp.set_baseline_offset(self.baseline_offset);
                tmp.set_base_index(base_index);

                let next_p = tmp.spacing(&*placer) - 2 * tmp.corner_radius(&*placer) + placer.meander_settings().step;
                let pn = (self.last.to_v2d() + dir.resize(next_p as f64)).to_v2();

                if base.contains(pn) && !self.dual {
                    self.add_corner(pn, V2::ZERO);
                } else {
                    break;
                }
            }
        }

        if !self.dual {
            self.add_corner(base.b, V2::ZERO);
        }
    }

    pub fn check_self_intersections(&self, shape: &MeanderShape, clearance: i32) -> bool {
        for m in self.meanders.iter().rev() {
            if m.type_() == MeanderType::Empty || m.type_() == MeanderType::Corner {
                continue;
            }
            let b1 = shape.base_segment();
            let b2 = m.base_segment();
            if b1.approx_parallel(b2, 1) {
                continue;
            }
            let n = m.cline(0).segment_count();
            for j in (0..n).rev() {
                if shape.cline(0).collide_seg(&m.cline(0).csegment(j), clearance, None, None) {
                    return false;
                }
            }
        }
        true
    }
}
