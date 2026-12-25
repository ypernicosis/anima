// Port of SGI libtess (Mesa GLU 9.0.3 src/libtess/geom.c and geom.h), the GLU tessellator that KiCad 10.0.8
// utils/idftools/vrml_layer.cpp calls.
// SGI FREE SOFTWARE LICENSE B (Version 2.0, Sept. 18, 2008). Copyright (C) 1991-2000 Silicon Graphics, Inc. All Rights
// Reserved. See the notice in mod.rs and http://oss.sgi.com/projects/FreeB/.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct St {
    pub s: f64,
    pub t: f64,
}

pub fn vert_eq(u: St, v: St) -> bool {
    u.s == v.s && u.t == v.t
}

pub fn vert_leq(u: St, v: St) -> bool {
    u.s < v.s || (u.s == v.s && u.t <= v.t)
}

pub fn trans_leq(u: St, v: St) -> bool {
    u.t < v.t || (u.t == v.t && u.s <= v.s)
}

fn abs(x: f64) -> f64 {
    if x < 0.0 { -x } else { x }
}

pub fn vert_l1_dist(u: St, v: St) -> f64 {
    abs(u.s - v.s) + abs(u.t - v.t)
}

pub fn edge_eval(u: St, v: St, w: St) -> f64 {
    let gap_l = v.s - u.s;
    let gap_r = w.s - v.s;
    if gap_l + gap_r > 0.0 {
        if gap_l < gap_r {
            return (v.t - u.t) + (u.t - w.t) * (gap_l / (gap_l + gap_r));
        } else {
            return (v.t - w.t) + (w.t - u.t) * (gap_r / (gap_l + gap_r));
        }
    }
    0.0
}

pub fn edge_sign(u: St, v: St, w: St) -> f64 {
    let gap_l = v.s - u.s;
    let gap_r = w.s - v.s;
    if gap_l + gap_r > 0.0 {
        return (v.t - w.t) * gap_l + (v.t - u.t) * gap_r;
    }
    0.0
}

pub fn trans_eval(u: St, v: St, w: St) -> f64 {
    let gap_l = v.t - u.t;
    let gap_r = w.t - v.t;
    if gap_l + gap_r > 0.0 {
        if gap_l < gap_r {
            return (v.s - u.s) + (u.s - w.s) * (gap_l / (gap_l + gap_r));
        } else {
            return (v.s - w.s) + (w.s - u.s) * (gap_r / (gap_l + gap_r));
        }
    }
    0.0
}

pub fn trans_sign(u: St, v: St, w: St) -> f64 {
    let gap_l = v.t - u.t;
    let gap_r = w.t - v.t;
    if gap_l + gap_r > 0.0 {
        return (v.s - w.s) * gap_l + (v.s - u.s) * gap_r;
    }
    0.0
}

fn interpolate(mut a: f64, x: f64, mut b: f64, y: f64) -> f64 {
    a = if a < 0.0 { 0.0 } else { a };
    b = if b < 0.0 { 0.0 } else { b };
    if a <= b {
        if b == 0.0 { (x + y) / 2.0 } else { x + (y - x) * (a / (a + b)) }
    } else {
        y + (x - y) * (b / (a + b))
    }
}

pub fn edge_intersect(mut o1: St, mut d1: St, mut o2: St, mut d2: St) -> St {
    let mut v = St { s: 0.0, t: 0.0 };
    if !vert_leq(o1, d1) {
        std::mem::swap(&mut o1, &mut d1);
    }
    if !vert_leq(o2, d2) {
        std::mem::swap(&mut o2, &mut d2);
    }
    if !vert_leq(o1, o2) {
        std::mem::swap(&mut o1, &mut o2);
        std::mem::swap(&mut d1, &mut d2);
    }
    if !vert_leq(o2, d1) {
        v.s = (o2.s + d1.s) / 2.0;
    } else if vert_leq(d1, d2) {
        let mut z1 = edge_eval(o1, o2, d1);
        let mut z2 = edge_eval(o2, d1, d2);
        if z1 + z2 < 0.0 {
            z1 = -z1;
            z2 = -z2;
        }
        v.s = interpolate(z1, o2.s, z2, d1.s);
    } else {
        let mut z1 = edge_sign(o1, o2, d1);
        let mut z2 = -edge_sign(o1, d2, d1);
        if z1 + z2 < 0.0 {
            z1 = -z1;
            z2 = -z2;
        }
        v.s = interpolate(z1, o2.s, z2, d2.s);
    }

    if !trans_leq(o1, d1) {
        std::mem::swap(&mut o1, &mut d1);
    }
    if !trans_leq(o2, d2) {
        std::mem::swap(&mut o2, &mut d2);
    }
    if !trans_leq(o1, o2) {
        std::mem::swap(&mut o1, &mut o2);
        std::mem::swap(&mut d1, &mut d2);
    }
    if !trans_leq(o2, d1) {
        v.t = (o2.t + d1.t) / 2.0;
    } else if trans_leq(d1, d2) {
        let mut z1 = trans_eval(o1, o2, d1);
        let mut z2 = trans_eval(o2, d1, d2);
        if z1 + z2 < 0.0 {
            z1 = -z1;
            z2 = -z2;
        }
        v.t = interpolate(z1, o2.t, z2, d1.t);
    } else {
        let mut z1 = trans_sign(o1, o2, d1);
        let mut z2 = -trans_sign(o1, d2, d1);
        if z1 + z2 < 0.0 {
            z1 = -z1;
            z2 = -z2;
        }
        v.t = interpolate(z1, o2.t, z2, d2.t);
    }
    v
}
