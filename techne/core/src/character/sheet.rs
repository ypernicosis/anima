//! The reference sheet the tutorial starts from.
//!
//! Two photographs (front and side) are measured at the same landmarks and
//! reduced to head units: chin = 0, crown = 1. The sheet drives the head cage
//! and the proportion checks. The measurement itself can come from the
//! MediaPipe FaceMesh tool (`tools/lowpoly/reference.py`) or from points
//! picked by hand in the image.

use super::head::HeadSpec;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Point {
    /// 0..1 from the left edge.
    pub x: f32,
    /// 0..1 from the top edge.
    pub y: f32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FaceLandmarks {
    pub image_width: u32,
    pub image_height: u32,
    pub head_top: Point,
    pub chin: Point,
    pub eye_left: Point,
    pub eye_right: Point,
    pub nose_tip: Point,
    pub nose_base: Point,
    pub mouth_left: Point,
    pub mouth_right: Point,
    pub cheek_left: Point,
    pub cheek_right: Point,
    pub ear_left: Point,
    pub ear_right: Point,
    /// Back of the skull, only meaningful in the side photograph.
    pub profile_back: Point,
    /// Front of the eye, only meaningful in the side photograph.
    pub profile_eye: Point,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RefSheet {
    pub name: String,
    /// The front photograph, measured.
    pub front: Option<FaceLandmarks>,
    /// The side photograph, measured.
    pub side: Option<FaceLandmarks>,
    /// Millimetres per head height, when the sheet has a known scale.
    pub mm_per_head: Option<f32>,
    pub notes: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SheetMeasures {
    pub eye_line: f32,
    pub nose_base: f32,
    pub mouth_line: f32,
    pub brow_line: f32,
    pub width: f32,
    pub depth: Option<f32>,
    pub interpupillary: f32,
    pub head_height_px: f32,
    pub head_width_px: f32,
    pub depth_px: Option<f32>,
    /// The canonical comparisons, for the report.
    pub width_height: f32,
    pub depth_height: Option<f32>,
    pub eye_half: f32,
}

fn dist(a: Point, b: Point) -> f32 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
}

impl FaceLandmarks {
    /// Height of the head in pixels (chin to crown).
    pub fn height_px(&self) -> f32 {
        (self.chin.y - self.head_top.y).abs().max(1e-5)
    }

    /// A landmark's height above the chin, in head units.
    pub fn from_chin(&self, p: Point) -> f32 {
        (self.chin.y - p.y) / self.height_px()
    }

    pub fn width_px(&self) -> f32 {
        (self.cheek_right.x - self.cheek_left.x).abs()
    }

    /// Is the face looking to the left of the image? Used to read the profile.
    pub fn facing_left(&self) -> bool {
        self.nose_tip.x < self.head_top.x
    }
}

impl RefSheet {
    /// Measure the front and side views into head units. The front view sets
    /// the feature lines; the side view sets the depth.
    pub fn measure(&self) -> Option<SheetMeasures> {
        let f = self.front.as_ref()?;
        let h = f.height_px();
        let eye = (f.from_chin(f.eye_left) + f.from_chin(f.eye_right)) * 0.5;
        let nose = f.from_chin(f.nose_base);
        let mouth = (f.from_chin(f.mouth_left) + f.from_chin(f.mouth_right)) * 0.5;
        let width = f.width_px() / h;
        let inter = dist(f.eye_left, f.eye_right) / h;
        let depth_px = self
            .side
            .as_ref()
            .map(|s| (s.profile_back.x - s.nose_tip.x).abs());
        let depth = depth_px.map(|d| d / h);
        Some(SheetMeasures {
            eye_line: eye,
            nose_base: nose,
            mouth_line: mouth,
            brow_line: (eye + 0.085).min(0.78),
            width,
            depth,
            interpupillary: inter,
            head_height_px: h,
            head_width_px: f.width_px(),
            depth_px,
            width_height: width,
            depth_height: depth,
            eye_half: inter * 0.5,
        })
    }

    /// Build a head spec from the sheet, falling back to the canonical head
    /// for anything the photographs do not measure.
    pub fn head_spec(&self) -> HeadSpec {
        let mut s = HeadSpec::default();
        if let Some(m) = self.measure() {
            s.eye_line = m.eye_line;
            s.nose_base = m.nose_base;
            s.mouth_line = m.mouth_line;
            s.brow_line = m.brow_line;
            s.width = m.width;
            if let Some(d) = m.depth {
                // `depth` is already a fraction of head height, the same unit
                // as `HeadSpec.depth`; do not rescale it by the width.
                s.depth = d;
            }
        }
        s.sanitized()
    }

    /// Compare a spec against the sheet: positive = the model is above the
    /// reference. Values in head units.
    pub fn compare(&self, s: &HeadSpec) -> Option<[f32; 4]> {
        let m = self.measure()?;
        Some([
            s.eye_line - m.eye_line,
            s.nose_base - m.nose_base,
            s.mouth_line - m.mouth_line,
            s.width - m.width,
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f32, y: f32) -> Point {
        Point { x, y }
    }

    #[test]
    fn a_front_sheet_sets_the_feature_lines() {
        let f = FaceLandmarks {
            image_width: 1000,
            image_height: 1000,
            head_top: p(500.0, 100.0),
            chin: p(500.0, 900.0),
            eye_left: p(420.0, 500.0),
            eye_right: p(580.0, 500.0),
            nose_base: p(500.0, 640.0),
            mouth_left: p(450.0, 725.0),
            mouth_right: p(550.0, 725.0),
            cheek_left: p(340.0, 560.0),
            cheek_right: p(660.0, 560.0),
            ..Default::default()
        };
        let sheet = RefSheet {
            front: Some(f),
            ..Default::default()
        };
        let m = sheet.measure().expect("front measurements");
        assert!((m.eye_line - 0.5).abs() < 0.01, "{}", m.eye_line);
        assert!((m.mouth_line - 0.21875).abs() < 0.01, "{}", m.mouth_line);
        assert!((m.width - 0.4).abs() < 0.01, "{}", m.width);
        let spec = sheet.head_spec();
        assert!((spec.eye_line - 0.5).abs() < 0.02);
    }

    #[test]
    fn no_front_sheet_falls_back_to_canonical() {
        let sheet = RefSheet::default();
        assert!(sheet.measure().is_none());
        let s = sheet.head_spec();
        assert!(s.eye_line > 0.4 && s.eye_line < 0.6);
    }
}
