// Port of KiCad 10.0.8 utils/idftools/idf_common.cpp (IDF_POINT, IDF_SEGMENT, IDF_OUTLINE, IDF3::GetOutline, IDF_DRILL_DATA) and idf_helpers.cpp (CompareToken).

use std::f64::consts::{FRAC_PI_2, PI};
use std::fmt::Write;

pub const MIN_ANG: f64 = 0.01;
pub const IDF_THOU_TO_MM: f64 = 0.0254;
pub const IDF_MIN_DIA_MM: f64 = 0.001;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdfUnit {
    Mm,
    Thou,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct IdfPoint {
    pub x: f64,
    pub y: f64,
}

impl IdfPoint {
    pub fn new(x: f64, y: f64) -> IdfPoint {
        IdfPoint { x, y }
    }

    pub fn matches(&self, point: &IdfPoint, radius: f64) -> bool {
        let (dx, dy) = (self.x - point.x, self.y - point.y);
        dx * dx + dy * dy <= radius * radius
    }

    pub fn calc_distance(&self, point: &IdfPoint) -> f64 {
        let (dx, dy) = (point.x - self.x, point.y - self.y);
        (dx * dx + dy * dy).sqrt()
    }
}

pub fn calc_angle_rad(start: &IdfPoint, end: &IdfPoint) -> f64 {
    (end.y - start.y).atan2(end.x - start.x)
}

pub fn calc_angle_deg(start: &IdfPoint, end: &IdfPoint) -> f64 {
    let iang = (calc_angle_rad(start, end) / PI * 1_800_000.0) as i32;
    f64::from(iang) / 10_000.0
}

pub fn is_line_angle(angle: f64) -> bool {
    angle < MIN_ANG && angle > -MIN_ANG
}

fn is_arc_angle(angle: f64) -> bool {
    angle < -MIN_ANG || angle > MIN_ANG
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct IdfSegment {
    pub start_point: IdfPoint,
    pub end_point: IdfPoint,
    pub center: IdfPoint,
    pub angle: f64,
    pub offset_angle: f64,
    pub radius: f64,
}

impl IdfSegment {
    pub fn line(start: IdfPoint, end: IdfPoint) -> IdfSegment {
        IdfSegment { start_point: start, end_point: end, ..IdfSegment::default() }
    }

    pub fn arc(start: IdfPoint, end: IdfPoint, angle: f64, from_kicad: bool) -> IdfSegment {
        let mut seg = IdfSegment::default();
        let diff = angle.abs() - 360.0;
        if is_line_angle(diff) || is_line_angle(angle) || !from_kicad {
            seg.start_point = start;
            seg.end_point = end;
            if is_line_angle(diff) {
                seg.angle = 360.0;
                seg.center = start;
                seg.offset_angle = 0.0;
                seg.radius = start.calc_distance(&end);
            } else if is_arc_angle(angle) {
                seg.angle = angle;
                seg.calc_center_and_radius();
            }
            return seg;
        }
        seg.angle = angle;
        seg.center = start;
        seg.offset_angle = calc_angle_deg(&start, &end);
        seg.radius = start.calc_distance(&end);
        seg.start_point = end;
        let ang = (seg.offset_angle + angle) / 180.0 * PI;
        seg.end_point = IdfPoint::new(seg.radius * ang.cos() + seg.center.x, seg.radius * ang.sin() + seg.center.y);
        seg
    }

    pub fn matches_start(&self, point: &IdfPoint) -> bool {
        self.start_point.matches(point, 1e-3)
    }

    pub fn matches_end(&self, point: &IdfPoint) -> bool {
        self.end_point.matches(point, 1e-3)
    }

    fn calc_center_and_radius(&mut self) {
        let mut off_ang = calc_angle_rad(&self.start_point, &self.end_point);
        let d = self.start_point.calc_distance(&self.end_point) / 2.0;
        let xm = (self.start_point.x + self.end_point.x) * 0.5;
        let ym = (self.start_point.y + self.end_point.y) * 0.5;
        self.radius = (d / (self.angle * PI / 360.0).sin()).abs();
        let dh2 = self.radius * self.radius - d * d;
        let h = if dh2 < 0.0 { 0.0 } else { dh2 }.sqrt();
        if self.angle > 0.0 {
            off_ang += FRAC_PI_2;
        } else {
            off_ang -= FRAC_PI_2;
        }
        if self.angle < -180.0 {
            off_ang += PI;
        } else if self.angle > 180.0 {
            off_ang -= PI;
        }
        self.center = IdfPoint::new(h * off_ang.cos() + xm, h * off_ang.sin() + ym);
        self.offset_angle = calc_angle_deg(&self.center, &self.start_point);
    }

    pub fn is_circle(&self) -> bool {
        is_line_angle(self.angle.abs() - 360.0)
    }

    pub fn get_min_x(&self) -> f64 {
        if self.angle == 0.0 {
            return self.start_point.x.min(self.end_point.x);
        }
        if self.is_circle() {
            return self.center.x - self.radius;
        }
        let around = if self.angle > 0.0 { self.offset_angle + self.angle >= 180.0 } else { self.offset_angle + self.angle <= -180.0 };
        if around { self.center.x - self.radius } else { self.start_point.x.min(self.end_point.x) }
    }

    pub fn swap_ends(&mut self) {
        if self.is_circle() {
            self.angle = -self.angle;
            return;
        }
        std::mem::swap(&mut self.start_point, &mut self.end_point);
        if is_line_angle(self.angle) {
            return;
        }
        self.angle = -self.angle;
        self.offset_angle = calc_angle_deg(&self.center, &self.start_point);
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct IdfOutline {
    pub outline: Vec<IdfSegment>,
    dir: f64,
}

impl IdfOutline {
    pub fn clear(&mut self) {
        self.outline.clear();
        self.dir = 0.0;
    }

    pub fn is_ccw(&self) -> bool {
        match self.outline.as_slice() {
            [] => false,
            [only] => only.is_circle(),
            [first, last] => {
                let (a1, a2) = (first.angle, last.angle);
                if is_arc_angle(a1) && is_arc_angle(a2) {
                    let winding = if (a1 * first.radius).abs() >= (a2 * last.radius).abs() { a1 } else { a2 };
                    return winding >= 0.0;
                }
                if a1 < -MIN_ANG {
                    return false;
                }
                if a1 > MIN_ANG {
                    return true;
                }
                a2 > MIN_ANG
            }
            [first, .., last] => {
                let winding = self.dir + (first.start_point.x - last.end_point.x) * (first.start_point.y + last.end_point.y);
                winding.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater)
            }
        }
    }

    pub fn push(&mut self, item: IdfSegment) -> bool {
        if let Some(back) = self.outline.last() {
            if item.is_circle() || back.is_circle() || !item.matches_start(&back.end_point) {
                return false;
            }
        }
        if is_arc_angle(item.angle) {
            let oang = (item.offset_angle + item.angle / 2.0) * PI / 180.0;
            let midx = item.center.x + item.radius * oang.cos();
            let midy = item.center.y + item.radius * oang.sin();
            self.dir += (item.end_point.x - midx) * (item.end_point.y + midy);
            self.dir += (midx - item.start_point.x) * (midy + item.start_point.y);
        } else {
            self.dir += (item.end_point.x - item.start_point.x) * (item.end_point.y + item.start_point.y);
        }
        self.outline.push(item);
        true
    }
}

pub fn get_outline(lines: &mut Vec<IdfSegment>, outline: &mut IdfOutline) {
    outline.clear();
    let mut idx = 0;
    let mut minx = lines[0].get_min_x();
    for (i, line) in lines.iter().enumerate().skip(1) {
        let curx = line.get_min_x();
        if curx < minx {
            minx = curx;
            idx = i;
        }
    }
    outline.push(lines.remove(idx));
    if outline.outline[0].is_circle() {
        return;
    }
    loop {
        let end = outline.outline.last().expect("one segment").end_point;
        if let Some(i) = lines.iter().position(|seg| seg.matches_start(&end) && !seg.is_circle()) {
            outline.push(lines.remove(i));
        } else if let Some(i) = lines.iter().position(|seg| seg.matches_end(&end) && !seg.is_circle()) {
            let mut seg = lines.remove(i);
            seg.swap_ends();
            outline.push(seg);
        } else {
            let front = outline.outline[0];
            if outline.outline.len() > 1 || is_arc_angle(front.angle) {
                outline.push(IdfSegment::line(end, front.start_point));
                return;
            }
            outline.clear();
            return;
        }
        let back = outline.outline.last().expect("one segment").end_point;
        if outline.outline[0].matches_start(&back) {
            return;
        }
    }
}

pub fn compare_token(token: &str, input: &str) -> bool {
    input.to_ascii_uppercase() == token
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plating {
    Pth,
    Npth,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum KeyRef {
    Board,
    Panel,
    NoRefDes,
    RefDes(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum KeyHole {
    Pin,
    Via,
    Mtg,
    Tool,
    Other(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct IdfDrillData {
    dia: f64,
    x: f64,
    y: f64,
    plating: Plating,
    kref: KeyRef,
    khole: KeyHole,
}

impl IdfDrillData {
    pub fn new(dia: f64, x: f64, y: f64, plating: Plating, ref_des: &str, hole_type: &str) -> IdfDrillData {
        let kref = match ref_des {
            "BOARD" => KeyRef::Board,
            "" | "NOREFDES" => KeyRef::NoRefDes,
            "PANEL" => KeyRef::Panel,
            other => KeyRef::RefDes(other.to_string()),
        };
        let khole = match hole_type {
            "PIN" => KeyHole::Pin,
            "VIA" => KeyHole::Via,
            "" | "MTG" => KeyHole::Mtg,
            "TOOL" => KeyHole::Tool,
            other => KeyHole::Other(other.to_string()),
        };
        IdfDrillData { dia: if dia < 0.3 { 0.3 } else { dia }, x, y, plating, kref, khole }
    }

    pub fn drill_ref_des(&self) -> &str {
        match &self.kref {
            KeyRef::Board => "BOARD",
            KeyRef::Panel => "PANEL",
            KeyRef::NoRefDes => "NOREFDES",
            KeyRef::RefDes(ref_des) => ref_des,
        }
    }

    pub fn write(&self, out: &mut String, unit: IdfUnit) {
        let hole = match &self.khole {
            KeyHole::Pin => "PIN".to_string(),
            KeyHole::Via => "VIA".to_string(),
            KeyHole::Tool => "TOOL".to_string(),
            KeyHole::Other(other) => format!("\"{other}\""),
            KeyHole::Mtg => "MTG".to_string(),
        };
        let reference = match &self.kref {
            KeyRef::RefDes(ref_des) => format!("\"{ref_des}\""),
            _ => self.drill_ref_des().to_string(),
        };
        let plating = if self.plating == Plating::Pth { "PTH" } else { "NPTH" };
        let _ = match unit {
            IdfUnit::Mm => writeln!(out, "{:.3} {:.5} {:.5} {plating} {reference} {hole} ECAD", self.dia, self.x, self.y),
            IdfUnit::Thou => writeln!(out, "{:.1} {:.1} {:.1} {plating} {reference} {hole} ECAD", self.dia / IDF_THOU_TO_MM, self.x / IDF_THOU_TO_MM, self.y / IDF_THOU_TO_MM),
        };
    }
}
