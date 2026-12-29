//! Response cards: small rules, one per effect, that say how each layer of a grown stack
//! answers the world. A card reads the stack (height, porosity, cavity, curvature, joints)
//! and the conditions (how wet, how worn, how mossy) and rewrites albedo, roughness and
//! height. Because every card reads the same self-consistent stack, the effects land where
//! physics puts them: water soaks the porous grout first and pools in hollows, traffic
//! polishes the crowns, moss takes the damp shaded joints.
//!
//! The conditions can come from anywhere: a weather system, an aging slider, or the game's
//! event stream (tyres, boots, rain), so a material changes live instead of being a fixed
//! picture.
use crate::field::{par_rows, Field};
use crate::material::Material;
use crate::noise::{fbm, smooth};
use crate::stack::Extra;

/// What the world has done to the surface, each 0..1.
#[derive(Debug, Clone, Copy, Default)]
pub struct Conditions {
    /// Water: 0 dry, 0.3 damp, 0.6 soaked, 1 standing puddles.
    pub wet: f32,
    /// Traffic and weather wear: 0 fresh, 1 decades of feet and tyres.
    pub wear: f32,
    /// Moss and algae: 0 none, 1 an old shaded courtyard.
    pub moss: f32,
}

/// Apply every card. `joint` (1 = joint) comes from the stone ids when there are stones.
pub fn apply(m: &Material, e: &Extra, joint: Option<&Field>, c: Conditions, seed: u32) -> Material {
    let n = m.n;
    let nf = n as f32;
    let mut out = m.clone();
    // Wear card, first (it changes the shape the others read): round and polish the crowns.
    if c.wear > 0.0 {
        let r = ((2.0 * nf / 1024.0).round() as usize).max(1);
        let soft = m.height.blur(r, 2);
        for i in 0..n * n {
            let convex = smooth(0.5, 0.75, e.curvature.d[i]);
            let k = c.wear * convex;
            out.height.d[i] += (soft.d[i] - m.height.d[i]) * k.min(1.0);
            out.rough.d[i] -= 0.35 * k;
            for ch in 0..3 {
                // Fresh stone under the grime: a little lighter.
                out.albedo[i][ch] *= 1.0 + 0.18 * k;
            }
        }
    }
    // Moss card: damp, shut-in, unworn places, in colonies.
    let mut moss_cover = vec![0.0f32; n * n];
    if c.moss > 0.0 {
        let moss_col = [0.055f32, 0.085, 0.022];
        let mut cover = vec![0.0f32; n * n];
        par_rows(&mut cover, n, |y, row| {
            for (x, o) in row.iter_mut().enumerate() {
                let i = y * n + x;
                let (u, v) = (x as f32 / nf, y as f32 / nf);
                let j = joint.map(|j| j.d[i]).unwrap_or(0.0);
                let damp = 0.55 * e.porosity.d[i] + 0.45 * (1.0 - e.cavity.d[i]) * 3.0 + 0.35 * j;
                let worn = c.wear * smooth(0.5, 0.75, e.curvature.d[i]);
                let colony = 0.5 + 0.5 * fbm(u, v, 6, 4, 0.6, seed ^ 0x6055);
                let grain = 0.5 + 0.5 * fbm(u, v, 96, 3, 0.5, seed ^ 0x6056);
                let want = damp * (0.6 + 0.8 * colony) * (0.7 + 0.6 * grain) - worn;
                *o = smooth(1.15 - c.moss, 1.35 - c.moss, want);
            }
        });
        for i in 0..n * n {
            let k = cover[i];
            for ch in 0..3 {
                out.albedo[i][ch] += (moss_col[ch] * (0.8 + 0.4 * out.albedo[i][ch] / 0.3) - out.albedo[i][ch]) * k;
            }
            out.rough.d[i] += (0.92 - out.rough.d[i]) * k;
            out.height.d[i] += 0.0006 * k;
        }
        moss_cover = cover;
    }
    // Wet card, last (water sits on whatever is there): porous parts darken as they soak,
    // the film makes everything glossier, and above 0.6 water pools in the hollows.
    if c.wet > 0.0 {
        let r = ((24.0 * nf / 1024.0).round() as usize).max(1);
        let basin = out.height.blur(r, 3);
        let (lo, hi) = out.height.range();
        let depth_full = (hi - lo) * 0.35;
        for i in 0..n * n {
            let soak = (c.wet * 1.6 * (0.35 + 0.65 * e.porosity.d[i])).min(1.0);
            // Water-filled pores scatter less: darker, more saturated (Lekner and Dorf 1988).
            let dark = 1.0 - 0.5 * soak;
            let a = out.albedo[i];
            let mean = (a[0] + a[1] + a[2]) / 3.0;
            for ch in 0..3 {
                out.albedo[i][ch] = (mean + (a[ch] - mean) * (1.0 + 0.35 * soak)).max(0.0) * dark;
            }
            // Porous grout drinks the water until it is saturated; only then does a film
            // stand on it. Dense stone gets its film at once.
            let film = smooth(0.15, 0.6, c.wet) * (1.0 - 0.85 * e.porosity.d[i] * (1.0 - smooth(0.6, 0.9, c.wet)));
            // Moss holds water inside its leaves and stays matte.
            out.rough.d[i] += (0.12 - out.rough.d[i]) * film * (1.0 - 0.8 * moss_cover[i]);
            // Puddles: water rises in each local basin as it gets wetter, from a fixed depth
            // below the basin rim (0.6) up to just under it (1.0). The level only rises with
            // wetness, so more rain never uncovers ground.
            let fill = smooth(0.6, 1.0, c.wet);
            if fill > 0.0 {
                let level = basin.d[i] - depth_full * (1.0 - 0.9 * fill);
                let under = level - out.height.d[i];
                if under > 0.0 {
                    let p = smooth(0.0, 0.0004, under);
                    out.rough.d[i] += (0.02 - out.rough.d[i]) * p;
                    out.height.d[i] += under * p;
                    for ch in 0..3 {
                        out.albedo[i][ch] *= 1.0 - 0.3 * p;
                    }
                }
            }
        }
    }
    for r in out.rough.d.iter_mut() {
        *r = r.clamp(0.02, 1.0);
    }
    out
}

/// Shade a stack seen from `view` (elevation degrees, looking toward the sun when `azim`
/// matches the sun's) under a low sun, with a GGX highlight so wet and polished parts read.
/// Texture-space and orthographic: a look at the layers, not a scene render.
pub fn render(m: &Material, cav: &Field, sun_elev: f32, sun_azim: f32, view_elev: f32) -> Vec<[f32; 3]> {
    let n = m.n;
    let nor = m.normals();
    let (e, a) = (sun_elev.to_radians(), sun_azim.to_radians());
    let l = [e.cos() * a.cos(), -e.cos() * a.sin(), e.sin()];
    // Viewer on the far side, looking back toward the sun: grazing highlights.
    let ve = view_elev.to_radians();
    let v = [-ve.cos() * a.cos(), ve.cos() * a.sin(), ve.sin()];
    let hv = {
        let h = [l[0] + v[0], l[1] + v[1], l[2] + v[2]];
        let s = (h[0] * h[0] + h[1] * h[1] + h[2] * h[2]).sqrt();
        [h[0] / s, h[1] / s, h[2] / s]
    };
    let shadow = crate::stack::render_grazing(&vec![[1.0; 3]; n * n], &nor, &m.height, m.size_m, &Field::new(n, 0.0), sun_elev, sun_azim);
    let mut out = vec![[0.0f32; 3]; n * n];
    par_rows(&mut out, n, |y, row| {
        for (x, o) in row.iter_mut().enumerate() {
            let i = y * n + x;
            let nn = nor[i];
            let nl = (nn[0] * l[0] + nn[1] * l[1] + nn[2] * l[2]).max(0.0);
            let lit = if nl > 1e-4 { (shadow[i][0] / (1.6 * nl)).clamp(0.0, 1.0) } else { 0.0 };
            let nv = (nn[0] * v[0] + nn[1] * v[1] + nn[2] * v[2]).max(1e-3);
            let nh = (nn[0] * hv[0] + nn[1] * hv[1] + nn[2] * hv[2]).max(0.0);
            let r = m.rough.d[i].max(0.04);
            let a2 = (r * r) * (r * r);
            let d = a2 / (std::f32::consts::PI * (nh * nh * (a2 - 1.0) + 1.0).powi(2));
            let k = (r + 1.0) * (r + 1.0) / 8.0;
            let g = nl / (nl * (1.0 - k) + k) * nv / (nv * (1.0 - k) + k);
            let vh = (v[0] * hv[0] + v[1] * hv[1] + v[2] * hv[2]).max(0.0);
            let f = 0.04 + 0.96 * (1.0 - vh).powi(5);
            let spec = (d * g * f / (4.0 * nl.max(1e-3) * nv)).min(30.0) * nl * lit * 1.6;
            let diff = 1.6 * nl * lit + 0.22 * cav.d[i];
            // Sky seen in the surface: Fresnel at the view angle, fading with roughness.
            let fv = 0.04 + 0.96 * (1.0 - nv).powi(5);
            let env = fv * (1.0 - r).powi(3) * cav.d[i];
            let sky = [0.42 * env, 0.55 * env, 0.75 * env];
            let al = m.albedo[i];
            *o = [al[0] * diff + spec + sky[0], al[1] * diff + spec + sky[1], al[2] * diff + spec + sky[2]];
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_land_where_physics_puts_them() {
        let p = crate::presets::get("cobblestone_square").unwrap();
        let crate::preset::Engine::Masonry(mp) = &p.engine else { panic!() };
        let n = 128;
        let st = crate::masonry::grow_stack(mp, n);
        let m = p.grow(n);
        let joint = Field { n, d: st.id.iter().map(|i| if *i == 0 { 1.0 } else { 0.0 }).collect() };
        let e = crate::stack::extra(&m, Some(&joint));
        let wet = apply(&m, &e, Some(&joint), Conditions { wet: 0.5, ..Default::default() }, 1);
        let mean = |f: &dyn Fn(usize) -> f32, sel: &dyn Fn(usize) -> bool| {
            let v: Vec<f32> = (0..n * n).filter(|i| sel(*i)).map(f).collect();
            v.iter().sum::<f32>() / v.len().max(1) as f32
        };
        let lum = |mm: &Material, i: usize| mm.albedo[i].iter().sum::<f32>();
        let is_joint = |i: usize| joint.d[i] > 0.5;
        let is_stone = |i: usize| joint.d[i] < 0.5;
        // Grout darkens more than stone when damp.
        let dj = mean(&|i| lum(&wet, i) / lum(&m, i).max(1e-4), &is_joint);
        let ds = mean(&|i| lum(&wet, i) / lum(&m, i).max(1e-4), &is_stone);
        assert!(dj < ds, "joint {dj} stone {ds}");
        // Wet is glossier.
        assert!(wet.rough.mean() < m.rough.mean() - 0.1);
        // Moss prefers joints.
        let mossy = apply(&m, &e, Some(&joint), Conditions { moss: 0.6, ..Default::default() }, 1);
        let gj = mean(&|i| mossy.albedo[i][1] / mossy.albedo[i].iter().sum::<f32>().max(1e-4), &is_joint);
        let gs = mean(&|i| mossy.albedo[i][1] / mossy.albedo[i].iter().sum::<f32>().max(1e-4), &is_stone);
        assert!(gj > gs, "joint green {gj} stone green {gs}");
        // More rain never drains a puddle: covered area and water height only grow.
        let mut last_cover = 0usize;
        let mut last_h = m.height.clone();
        for w in [0.7f32, 0.8, 0.9, 1.0] {
            let r = apply(&m, &e, Some(&joint), Conditions { wet: w, ..Default::default() }, 1);
            let cover = r.rough.d.iter().filter(|v| **v < 0.05).count();
            assert!(cover >= last_cover, "wet {w}: puddles {cover} < {last_cover}");
            assert!(r.height.d.iter().zip(&last_h.d).all(|(a, b)| *a >= *b - 1e-7), "wet {w}: water fell");
            last_cover = cover;
            last_h = r.height;
        }
    }
}
