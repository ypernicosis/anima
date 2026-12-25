// Port of KiCad 10.0.8 libs/kimath/src/geometry/ellipse.cpp and include/geometry/ellipse.h.

use super::eda_angle::EdaAngle;
use super::vector2d::V2D;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ellipse {
    pub center: V2D,
    pub major_radius: f64,
    pub minor_radius: f64,
    pub rotation: EdaAngle,
    pub start_angle: EdaAngle,
    pub end_angle: EdaAngle,
}

impl Ellipse {
    pub fn from_major_axis(center: V2D, major: V2D, ratio: f64, start_angle: EdaAngle, end_angle: EdaAngle) -> Ellipse {
        let major_radius = major.euclidean_norm();
        Ellipse {
            center,
            major_radius,
            minor_radius: major_radius * ratio,
            rotation: EdaAngle::radians(major.y.atan2(major.x)),
            start_angle,
            end_angle,
        }
    }
}
