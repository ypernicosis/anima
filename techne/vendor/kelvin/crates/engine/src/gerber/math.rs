// Port of KiCad 10.0.8 libs/kimath/src/trigo.cpp, libs/kimath/include/geometry/eda_angle.h and libs/kimath/src/geometry/geometry_utils.cpp.

use crate::geom::V2;

pub const IU_PER_MM: f64 = 1e5;
pub const NM_PER_IU: i64 = 10;

pub fn kiround(value: f64) -> i32 {
    if value.is_nan() {
        return 0;
    }
    (value.round() as i64).clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

pub fn scale_to_iu(coord: f64, metric: bool) -> i32 {
    if metric { kiround(coord * IU_PER_MM) } else { kiround(coord * IU_PER_MM * 25.4) }
}

pub fn add(a: V2, b: V2) -> V2 {
    V2::new(a.x.wrapping_add(b.x), a.y.wrapping_add(b.y))
}

pub fn sub(a: V2, b: V2) -> V2 {
    V2::new(a.x.wrapping_sub(b.x), a.y.wrapping_sub(b.y))
}

pub fn distance(a: V2, b: V2) -> f64 {
    let dx = a.x as f64 - b.x as f64;
    let dy = a.y as f64 - b.y as f64;
    (dx * dx + dy * dy).sqrt()
}

pub fn euclidean_norm(v: V2) -> i32 {
    (((v.x as i64) * (v.x as i64) + (v.y as i64) * (v.y as i64)) as f64).sqrt() as i32
}

pub fn normalize(degrees: f64) -> f64 {
    if !degrees.is_finite() {
        return 0.0;
    }
    if degrees.abs() > 1e6 {
        return degrees.rem_euclid(360.0);
    }
    let mut value = degrees;
    while value < -0.0 {
        value += 360.0;
    }
    while value >= 360.0 {
        value -= 360.0;
    }
    value
}

fn radians(degrees: f64) -> f64 {
    degrees * (std::f64::consts::PI / 180.0)
}

pub fn sin_degrees(degrees: f64) -> f64 {
    let test = normalize(degrees);
    if test == 0.0 || test == 180.0 {
        0.0
    } else if test == 45.0 || test == 135.0 {
        std::f64::consts::FRAC_1_SQRT_2
    } else if test == 225.0 || test == 315.0 {
        -std::f64::consts::FRAC_1_SQRT_2
    } else if test == 90.0 {
        1.0
    } else if test == 270.0 {
        -1.0
    } else {
        radians(degrees).sin()
    }
}

pub fn cos_degrees(degrees: f64) -> f64 {
    let test = normalize(degrees);
    if test == 0.0 {
        1.0
    } else if test == 180.0 {
        -1.0
    } else if test == 90.0 || test == 270.0 {
        0.0
    } else if test == 45.0 || test == 315.0 {
        std::f64::consts::FRAC_1_SQRT_2
    } else if test == 135.0 || test == 225.0 {
        -std::f64::consts::FRAC_1_SQRT_2
    } else {
        radians(degrees).cos()
    }
}

pub fn angle_of(x: f64, y: f64) -> f64 {
    if x == 0.0 && y == 0.0 {
        0.0
    } else if y == 0.0 {
        if x >= 0.0 { 0.0 } else { -180.0 }
    } else if x == 0.0 {
        if y >= 0.0 { 90.0 } else { -90.0 }
    } else if x == y {
        if x >= 0.0 { 45.0 } else { -180.0 + 45.0 }
    } else if x == -y {
        if x >= 0.0 { -45.0 } else { 180.0 - 45.0 }
    } else {
        y.atan2(x) / (std::f64::consts::PI / 180.0)
    }
}

pub fn rotate_point(p: V2, degrees: f64) -> V2 {
    let angle = normalize(degrees);
    if angle == 0.0 {
        p
    } else if angle == 90.0 {
        V2::new(p.y, p.x.wrapping_neg())
    } else if angle == 180.0 {
        V2::new(p.x.wrapping_neg(), p.y.wrapping_neg())
    } else if angle == 270.0 {
        V2::new(p.y.wrapping_neg(), p.x)
    } else {
        let sinus = sin_degrees(angle);
        let cosinus = cos_degrees(angle);
        V2::new(
            kiround(p.y as f64 * sinus + p.x as f64 * cosinus),
            kiround(p.y as f64 * cosinus - p.x as f64 * sinus),
        )
    }
}

pub fn rotate_point_f(x: f64, y: f64, degrees: f64) -> (f64, f64) {
    let angle = normalize(degrees);
    if angle == 0.0 {
        (x, y)
    } else if angle == 90.0 {
        (y, -x)
    } else if angle == 180.0 {
        (-x, -y)
    } else if angle == 270.0 {
        (-y, x)
    } else {
        let sinus = sin_degrees(angle);
        let cosinus = cos_degrees(angle);
        (y * sinus + x * cosinus, y * cosinus - x * sinus)
    }
}

pub fn arc_to_segment_count(radius: i32, error_max: i32, arc_degrees: f64) -> i32 {
    let radius = radius.max(1);
    let error_max = error_max.max(1);
    let rel_error = error_max as f64 / radius as f64;
    let arc_increment = 180.0 / std::f64::consts::PI * (1.0 - rel_error).acos() * 2.0;
    let arc_increment = (360.0 / 8.0f64).min(arc_increment);
    let seg_count = kiround(arc_degrees.abs() / arc_increment);
    seg_count.max(2)
}
