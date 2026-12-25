// Port of KiCad 10.0.8 pcbnew/router/pns_mouse_trail_tracer.h and pns_mouse_trail_tracer.cpp.

use crate::geom::direction45::{AngleType, CornerMode, Direction45, Directions};
use crate::geom::seg::Seg;
use crate::geom::shape_line_chain::ShapeLineChain;
use crate::geom::V2;

#[derive(Clone, Debug)]
pub struct MouseTrailTracer {
    trail: ShapeLineChain,
    tolerance: i32,
    direction: Direction45,
    last_seg_direction: Direction45,
    forced: bool,
    disable_mouse: bool,
    manually_forced: bool,
}

impl Default for MouseTrailTracer {
    fn default() -> MouseTrailTracer {
        MouseTrailTracer::new()
    }
}

impl MouseTrailTracer {
    pub fn new() -> MouseTrailTracer {
        MouseTrailTracer {
            trail: ShapeLineChain::new(),
            tolerance: 0,
            direction: Direction45::default(),
            last_seg_direction: Direction45::default(),
            forced: false,
            disable_mouse: false,
            manually_forced: false,
        }
    }

    pub fn clear(&mut self) {
        self.forced = false;
        self.manually_forced = false;
        self.trail.clear();
    }

    pub fn add_trail_point(&mut self, p: V2) {
        if self.trail.segment_count() == 0 {
            self.trail.append(p, false);
        } else {
            let s_new = Seg::new(self.trail.clast_point(), p);

            if self.trail.segment_count() > 2 {
                let limit = self.tolerance as i64 * self.tolerance as i64;

                for i in 0..self.trail.segment_count() - 2 {
                    let s_trail = self.trail.csegment(i);
                    if s_trail.squared_distance_seg(&s_new) <= limit {
                        self.trail = self.trail.slice(0, i);
                        break;
                    }
                }
            }

            self.trail.append(p, false);
        }

        self.trail.simplify(0);
    }

    pub fn set_tolerance(&mut self, toll: i32) {
        self.tolerance = toll;
    }

    pub fn set_default_directions(&mut self, init_direction: Direction45, last_seg_dir: Direction45) {
        self.direction = init_direction;
        self.last_seg_direction = last_seg_dir;
    }

    pub fn get_posture(&mut self, p: V2) -> Direction45 {
        const AREA_RATIO_THRESHOLD: f64 = 1.3;
        const AREA_RATIO_EPSILON: f64 = 0.25;
        const MIN_AREA_CUTOFF_DISTANCE_FACTOR: f64 = 6.0;
        const LOCK_DISTANCE_FACTOR: i32 = 30;
        const UNLOCK_DISTANCE_FACTOR: i32 = 10;

        let undefined = Direction45::new(Directions::Undefined);

        if self.trail.point_count() < 2 || self.manually_forced {
            if !self.manually_forced && self.last_seg_direction != undefined {
                self.direction = if self.disable_mouse { self.last_seg_direction.right() } else { self.last_seg_direction };
            }
            return self.direction;
        }

        let p0 = self.trail.cpoint(0);
        let ref_length = Seg::new(p0, p).length() as f64;
        let mut straight = Direction45::default().build_initial_trace(p0, p, false, CornerMode::Mitered45);

        straight.set_closed(true);
        straight.append_chain(&self.trail.reverse());
        straight.simplify(0);

        let area_s = straight.area(true);

        let mut diag = Direction45::default().build_initial_trace(p0, p, true, CornerMode::Mitered45);
        diag.append_chain(&self.trail.reverse());
        diag.set_closed(true);
        diag.simplify(0);

        let area_diag = diag.area(true);
        let ratio = area_s / (area_diag + 1.0);

        if self.forced && ref_length < (UNLOCK_DISTANCE_FACTOR * self.tolerance) as f64 {
            self.forced = false;
            self.trail.clear();
            self.trail.append(p0, false);
        }

        let mut area_ok = false;

        if !self.forced && ref_length > MIN_AREA_CUTOFF_DISTANCE_FACTOR * self.tolerance as f64 {
            let area_cutoff = self.tolerance as f64 * ref_length;
            let mut trail = self.trail.clone();
            trail.set_closed(true);

            if trail.area(true) > area_cutoff {
                area_ok = true;
            }
        }

        let straight_direction = Direction45::from_seg(&straight.csegment(0), false);
        let diag_direction = Direction45::from_seg(&diag.csegment(0), false);

        let new_direction = if !self.forced && area_ok && ratio > AREA_RATIO_THRESHOLD + AREA_RATIO_EPSILON {
            diag_direction
        } else if !self.forced && area_ok && ratio < (1.0 / AREA_RATIO_THRESHOLD) - AREA_RATIO_EPSILON {
            straight_direction
        } else if self.direction.is_diagonal() {
            diag_direction
        } else {
            straight_direction
        };

        if !self.disable_mouse && new_direction != self.direction {
            self.direction = new_direction;
        }

        if !self.manually_forced && !self.disable_mouse && self.last_seg_direction != undefined {
            if straight_direction == self.last_seg_direction {
                self.direction = straight_direction;
            } else if diag_direction == self.last_seg_direction {
                self.direction = diag_direction;
            } else {
                match self.direction.angle(&self.last_seg_direction) {
                    AngleType::HalfFull => {
                        self.direction = if self.direction.is_diagonal() { straight_direction } else { diag_direction };
                    }
                    AngleType::Acute => {
                        let candidate = if self.direction.is_diagonal() { straight_direction } else { diag_direction };
                        if candidate.angle(&self.last_seg_direction) == AngleType::Right {
                            self.direction = candidate;
                        }
                    }
                    AngleType::Right => {
                        let candidate = if self.direction.is_diagonal() { straight_direction } else { diag_direction };
                        if candidate.angle(&self.last_seg_direction) == AngleType::Obtuse {
                            self.direction = candidate;
                        }
                    }
                    _ => {}
                }
            }
        }

        if !self.forced && ref_length > (LOCK_DISTANCE_FACTOR * self.tolerance) as f64 {
            self.forced = true;
        }

        self.direction
    }

    pub fn flip_posture(&mut self) {
        self.direction = self.direction.right();
        self.forced = true;
        self.manually_forced = true;
    }

    pub fn set_mouse_disabled(&mut self, disabled: bool) {
        self.disable_mouse = disabled;
    }

    pub fn is_manually_forced(&self) -> bool {
        self.manually_forced
    }

    pub fn get_trail_lead_vector(&self) -> V2 {
        if self.trail.point_count() < 2 {
            V2::ZERO
        } else {
            self.trail.clast_point() - self.trail.cpoint(0)
        }
    }
}
