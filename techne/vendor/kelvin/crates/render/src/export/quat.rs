#[derive(Clone, Copy, Debug)]
pub struct Quat(pub [f64; 4]);

pub const IDENTITY: Quat = Quat([0.0, 0.0, 0.0, 1.0]);

fn about(axis: usize, angle: f64) -> Quat {
    let (sine, cosine) = (angle / 2.0).sin_cos();
    let mut out = [0.0, 0.0, 0.0, cosine];
    out[axis] = sine;
    Quat(out)
}

pub fn about_x(angle: f64) -> Quat {
    about(0, angle)
}

pub fn about_y(angle: f64) -> Quat {
    about(1, angle)
}

pub fn about_z(angle: f64) -> Quat {
    about(2, angle)
}

impl Quat {
    pub fn then_after(self, first: Quat) -> Quat {
        let ([ax, ay, az, aw], [bx, by, bz, bw]) = (self.0, first.0);
        let product = [
            aw * bx + ax * bw + ay * bz - az * by,
            aw * by - ax * bz + ay * bw + az * bx,
            aw * bz + ax * by - ay * bx + az * bw,
            aw * bw - ax * bx - ay * by - az * bz,
        ];
        let length = product.iter().map(|v| v * v).sum::<f64>().sqrt();
        Quat(product.map(|v| v / length))
    }

    pub fn rotate(self, v: [f64; 3]) -> [f64; 3] {
        let [x, y, z, w] = self.0;
        let cross = |a: [f64; 3], b: [f64; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let twice = cross([x, y, z], v).map(|c| 2.0 * c);
        let again = cross([x, y, z], twice);
        std::array::from_fn(|i| v[i] + w * twice[i] + again[i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_2;

    #[test]
    fn rotations_compose_right_to_left_and_follow_the_right_hand() {
        let turned = about_y(FRAC_PI_2).then_after(about_x(FRAC_PI_2)).rotate([0.0, 1.0, 0.0]);
        for (value, expected) in turned.into_iter().zip([1.0, 0.0, 0.0]) {
            assert!((value - expected).abs() < 1e-12, "{turned:?}");
        }
    }
}
