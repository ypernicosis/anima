//! Sprite light: the technique from the "rim lighting on 2D sprites" video.
//!
//! A 2D sprite is lit by a directional light. The rim only exists when the
//! light is behind the sprite (the z of the light is negative against the
//! camera), and on the side whose normal points toward the light. Normals come
//! from a colour-encoded normal map (R=x, G=y, B=z) or from the alpha edge.
//! A soft shadow is cast opposite the light. The same code is used by the
//! visual tool, by the cinema compositor's Rim Light effect and by the shader
//! export for a game engine.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Light azimuth in degrees: 0 is right, 90 is up.
    pub angle: f32,
    /// Light elevation in degrees: negative is behind the sprite.
    pub elevation: f32,
    #[serde(default = "rim_color")]
    pub rim_color: [f32; 4],
    /// Rim width in pixels at the sprite's original size.
    #[serde(default = "rim_width")]
    pub rim_width: f32,
    #[serde(default = "one")]
    pub intensity: f32,
    /// Invert the normal/light dot product (the "rim is flipped" fix).
    #[serde(default)]
    pub flip: bool,
    /// Normal maps made for DirectX have green pointing down. The generated
    /// map is OpenGL (green up); this flips a supplied map's green channel.
    #[serde(default)]
    pub flip_green: bool,
    #[serde(default)]
    pub shadow: bool,
    #[serde(default = "shadow_offset")]
    pub shadow_offset: f32,
    #[serde(default = "shadow_blur")]
    pub shadow_blur: f32,
    #[serde(default = "shadow_opacity")]
    pub shadow_opacity: f32,
}

fn rim_color() -> [f32; 4] { [0.62, 0.85, 1.0, 1.0] }
fn rim_width() -> f32 { 8.0 }
fn one() -> f32 { 1.0 }
fn shadow_offset() -> f32 { 18.0 }
fn shadow_blur() -> f32 { 10.0 }
fn shadow_opacity() -> f32 { 0.55 }

impl Default for Settings {
    fn default() -> Self {
        Settings { angle: 180.0, elevation: -25.0, rim_color: rim_color(), rim_width: rim_width(), intensity: 1.0, flip: false, flip_green: false, shadow: true, shadow_offset: shadow_offset(), shadow_blur: shadow_blur(), shadow_opacity: shadow_opacity() }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Sprite {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Sprite {
    pub fn new(width: u32, height: u32) -> Sprite {
        Sprite { width, height, rgba: vec![0; (width * height * 4) as usize] }
    }

    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Sprite {
        Sprite { width, height, rgba }
    }

    pub fn load(path: &std::path::Path) -> Result<Sprite, String> {
        let img = image::open(path).map_err(|e| e.to_string())?.to_rgba8();
        Ok(Sprite { width: img.width(), height: img.height(), rgba: img.into_raw() })
    }

    pub fn save(&self, path: &std::path::Path) -> Result<(), String> {
        image::save_buffer(path, &self.rgba, self.width, self.height, image::ColorType::Rgba8).map_err(|e| e.to_string())
    }

    fn alpha(&self, x: i32, y: i32) -> f32 {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 { return 0.0; }
        self.rgba[((y as u32 * self.width + x as u32) * 4 + 3) as usize] as f32 / 255.0
    }
}

/// A soft circle to try the tool without loading a file.
pub fn demo() -> Sprite {
    let mut s = Sprite::new(160, 160);
    for y in 0..160 {
        for x in 0..160 {
            let dx = x as f32 - 80.0;
            let dy = y as f32 - 80.0;
            let d = (dx * dx + dy * dy).sqrt();
            let a = (1.0 - ((d - 50.0) / 8.0).clamp(0.0, 1.0)).clamp(0.0, 1.0);
            if a > 0.0 {
                let i = (y * 160 + x) * 4;
                let shade = 0.55 + 0.45 * (1.0 - d / 70.0).clamp(0.0, 1.0);
                s.rgba[i] = (120.0 * shade) as u8;
                s.rgba[i + 1] = (140.0 * shade) as u8;
                s.rgba[i + 2] = (160.0 * shade) as u8;
                s.rgba[i + 3] = (a * 255.0) as u8;
            }
        }
    }
    s
}

fn light_vec(angle: f32, elevation: f32) -> [f32; 3] {
    let a = angle.to_radians();
    let e = elevation.to_radians();
    [a.cos() * e.cos(), a.sin() * e.cos(), e.sin()]
}

/// Distance from every opaque pixel to the nearest transparent pixel, in px.
fn edge_distance(s: &Sprite) -> Vec<f32> {
    let (w, h) = (s.width as usize, s.height as usize);
    let inf = (w + h + 2) as f32;
    let mut d = vec![0.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            d[y * w + x] = if s.alpha(x as i32, y as i32) > 0.5 { inf } else { 0.0 };
        }
    }
    // chamfer 3-4 distance transform
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if d[i] == 0.0 { continue; }
            let mut m = d[i];
            if x > 0 { m = m.min(d[i - 1] + 1.0); }
            if y > 0 { m = m.min(d[i - w] + 1.0); }
            if x > 0 && y > 0 { m = m.min(d[i - w - 1] + 1.4); }
            if x + 1 < w && y > 0 { m = m.min(d[i - w + 1] + 1.4); }
            d[i] = m;
        }
    }
    for y in (0..h).rev() {
        for x in (0..w).rev() {
            let i = y * w + x;
            if d[i] == 0.0 { continue; }
            let mut m = d[i];
            if x + 1 < w { m = m.min(d[i + 1] + 1.0); }
            if y + 1 < h { m = m.min(d[i + w] + 1.0); }
            if x + 1 < w && y + 1 < h { m = m.min(d[i + w + 1] + 1.4); }
            if x > 0 && y + 1 < h { m = m.min(d[i + w - 1] + 1.4); }
            d[i] = m;
        }
    }
    d
}

/// A normal map derived from the alpha silhouette, in the usual RGB encoding.
pub fn normal_map(s: &Sprite) -> Sprite {
    let (w, h) = (s.width as i32, s.height as i32);
    let d = edge_distance(s);
    let at = |x: i32, y: i32| -> f32 {
        if x < 0 || y < 0 || x >= w || y >= h { 0.0 } else { d[(y * w + x) as usize] }
    };
    let mut out = Sprite::new(w as u32, h as u32);
    for y in 0..h {
        for x in 0..w {
            let dx = at(x + 1, y) - at(x - 1, y);
            let dy = at(x, y + 1) - at(x, y - 1);
            // Image y grows down; the normal map is OpenGL (green points up).
            // The x gradient is negated because distance grows inward while
            // the normal points outward; the y gradient is not, for the same
            // reason once the axis is turned upright.
            let n = normalize([-dx, dy, 1.0]);
            let i = ((y as u32 * w as u32 + x as u32) * 4) as usize;
            out.rgba[i] = ((n[0] * 0.5 + 0.5) * 255.0) as u8;
            out.rgba[i + 1] = ((n[1] * 0.5 + 0.5) * 255.0) as u8;
            out.rgba[i + 2] = ((n[2] * 0.5 + 0.5) * 255.0) as u8;
            out.rgba[i + 3] = s.rgba[i + 3];
        }
    }
    out
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
    [v[0] / l, v[1] / l, v[2] / l]
}

fn blur_alpha(a: &[f32], w: usize, h: usize, radius: f32) -> Vec<f32> {
    let r = radius.round().max(0.0) as i32;
    if r < 1 { return a.to_vec(); }
    let mut tmp = vec![0.0f32; a.len()];
    let div = (r * 2 + 1) as f32;
    for y in 0..h {
        let mut acc = 0.0;
        for x in -r..=r { acc += a[y * w + x.clamp(0, w as i32 - 1) as usize]; }
        for x in 0..w {
            tmp[y * w + x] = acc / div;
            let add = (x as i32 + r + 1).clamp(0, w as i32 - 1) as usize;
            let sub = (x as i32 - r).clamp(0, w as i32 - 1) as usize;
            acc += a[y * w + add] - a[y * w + sub];
        }
    }
    let mut out = vec![0.0f32; a.len()];
    for x in 0..w {
        let mut acc = 0.0;
        for y in -r..=r { acc += tmp[y.clamp(0, h as i32 - 1) as usize * w + x]; }
        for y in 0..h {
            out[y * w + x] = acc / div;
            let add = (y as i32 + r + 1).clamp(0, h as i32 - 1) as usize;
            let sub = (y as i32 - r).clamp(0, h as i32 - 1) as usize;
            acc += tmp[add * w + x] - tmp[sub * w + x];
        }
    }
    out
}

/// Renders with transparent padding so a shadow is not clipped.
pub fn render_padded(sprite: &Sprite, normal: Option<&Sprite>, s: &Settings, pad: u32) -> Sprite {
    let pad = pad.max(1);
    let mut big = Sprite::new(sprite.width + pad * 2, sprite.height + pad * 2);
    let mut nbig = Sprite::new(big.width, big.height);
    for y in 0..sprite.height {
        for x in 0..sprite.width {
            let from = ((y * sprite.width + x) * 4) as usize;
            let to = (((y + pad) * big.width + (x + pad)) * 4) as usize;
            big.rgba[to..to + 4].copy_from_slice(&sprite.rgba[from..from + 4]);
            if let Some(n) = normal {
                nbig.rgba[to..to + 4].copy_from_slice(&n.rgba[from..from + 4]);
            }
        }
    }
    render(&big, normal.map(|_| &nbig), s)
}

/// Renders the sprite with rim light and shadow on transparency.
pub fn render(sprite: &Sprite, normal: Option<&Sprite>, s: &Settings) -> Sprite {
    let (w, h) = (sprite.width as usize, sprite.height as usize);
    if w == 0 || h == 0 { return Sprite::default(); }
    let l = light_vec(s.angle, s.elevation);
    let behind = (-l[2]).clamp(0.0, 1.0);
    let dist = edge_distance(sprite);
    let normals = normal.cloned().unwrap_or_else(|| normal_map(sprite));
    let mut out = Sprite::new(sprite.width, sprite.height);
    // shadow first: shifted alpha, blurred, black
    if s.shadow && behind > 0.01 {
        let mut a = vec![0.0f32; w * h];
        let (ox, oy) = (-l[0] * s.shadow_offset, l[1] * s.shadow_offset);
        for y in 0..h {
            for x in 0..w {
                let sx = (x as f32 - ox).round() as i32;
                let sy = (y as f32 - oy).round() as i32;
                a[y * w + x] = sprite.alpha(sx, sy);
            }
        }
        let a = blur_alpha(&a, w, h, s.shadow_blur);
        for i in 0..w * h {
            let alpha = (a[i] * s.shadow_opacity).clamp(0.0, 1.0);
            out.rgba[i * 4] = 0;
            out.rgba[i * 4 + 1] = 0;
            out.rgba[i * 4 + 2] = 0;
            out.rgba[i * 4 + 3] = (alpha * 255.0) as u8;
        }
    }
    // sprite + rim
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let a = sprite.alpha(x as i32, y as i32);
            if a <= 0.0 { continue; }
            // source over the shadow
            let (sr, sg, sb) = (sprite.rgba[i * 4] as f32, sprite.rgba[i * 4 + 1] as f32, sprite.rgba[i * 4 + 2] as f32);
            let da = out.rgba[i * 4 + 3] as f32 / 255.0;
            let oa = a + da * (1.0 - a);
            let or = sr * a + out.rgba[i * 4] as f32 * da * (1.0 - a);
            let og = sg * a + out.rgba[i * 4 + 1] as f32 * da * (1.0 - a);
            let ob = sb * a + out.rgba[i * 4 + 2] as f32 * da * (1.0 - a);
            out.rgba[i * 4] = (or / oa.max(1e-6)) as u8;
            out.rgba[i * 4 + 1] = (og / oa.max(1e-6)) as u8;
            out.rgba[i * 4 + 2] = (ob / oa.max(1e-6)) as u8;
            out.rgba[i * 4 + 3] = (oa * 255.0) as u8;
            // rim
            if dist[i] <= s.rim_width && behind > 0.001 {
                let n = [normals.rgba[i * 4] as f32 / 127.5 - 1.0, normals.rgba[i * 4 + 1] as f32 / 127.5 - 1.0, normals.rgba[i * 4 + 2] as f32 / 127.5 - 1.0];
                let ny = if s.flip_green { -n[1] } else { n[1] };
                let mut d = n[0] * l[0] + ny * l[1];
                if s.flip { d = -d; }
                if d > 0.0 {
                    let edge = (1.0 - dist[i] / s.rim_width.max(1.0)).clamp(0.0, 1.0);
                    let k = d * edge * behind * s.intensity;
                    let rr = (out.rgba[i * 4] as f32 + s.rim_color[0] * 255.0 * k).min(255.0);
                    let rg = (out.rgba[i * 4 + 1] as f32 + s.rim_color[1] * 255.0 * k).min(255.0);
                    let rb = (out.rgba[i * 4 + 2] as f32 + s.rim_color[2] * 255.0 * k).min(255.0);
                    out.rgba[i * 4] = rr as u8;
                    out.rgba[i * 4 + 1] = rg as u8;
                    out.rgba[i * 4 + 2] = rb as u8;
                }
            }
        }
    }
    out
}

/// A GLSL ES fragment shader for a game engine, with the same maths.
pub fn shader_glsl() -> String {
    r#"// techne sprite rim light
uniform sampler2D u_sprite;
uniform sampler2D u_normal;
uniform vec2 u_size;
uniform vec2 u_light;      // xy of the light direction
uniform float u_behind;    // max(0, -light.z)
uniform vec3 u_rim_color;
uniform float u_rim_width;
uniform float u_intensity;
uniform bool u_flip;
uniform bool u_flip_green; // DirectX normal maps: green points down
varying vec2 v_uv;
void main() {
    vec4 c = texture2D(u_sprite, v_uv);
    if (c.a < 0.01) discard;
    vec3 n = texture2D(u_normal, v_uv).rgb * 2.0 - 1.0;
    if (u_flip_green) n.y = -n.y;
    float d = dot(n.xy, u_light);
    if (u_flip) d = -d;
    // distance to the alpha edge, approximated by the sprite alpha gradient
    float edge = smoothstep(0.0, 1.0, 1.0 - length(vec2(dFdx(c.a), dFdy(c.a))) * u_rim_width);
    float rim = max(d, 0.0) * edge * u_behind * u_intensity;
    gl_FragColor = vec4(c.rgb + u_rim_color * rim, c.a);
}
"#.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn circle() -> Sprite {
        let mut s = Sprite::new(64, 64);
        for y in 0..64 {
            for x in 0..64 {
                let dx = x as f32 - 32.0;
                let dy = y as f32 - 32.0;
                if dx * dx + dy * dy < 26.0 * 26.0 {
                    let i = ((y * 64 + x) * 4) as usize;
                    s.rgba[i] = 180;
                    s.rgba[i + 1] = 180;
                    s.rgba[i + 2] = 180;
                    s.rgba[i + 3] = 255;
                }
            }
        }
        s
    }

    #[test]
    fn a_luz_atras_acende_a_borda_do_lado_da_luz() {
        let s = circle();
        let mut set = Settings::default();
        set.angle = 180.0;
        set.elevation = -30.0;
        set.shadow = false;
        set.rim_width = 10.0;
        let out = render(&s, None, &set);
        let at = |x: usize, y: usize| {
            let i = (y * 64 + x) * 4;
            [out.rgba[i], out.rgba[i + 1], out.rgba[i + 2]]
        };
        let left = at(10, 32);
        let right = at(53, 32);
        assert!(left[2] > left[0] + 10, "left rim should be blue: {left:?}");
        assert!(right[2] <= right[0] + 10, "right should not be rim: {right:?}");
    }

    #[test]
    fn a_luz_atras_e_em_cima_acende_a_borda_de_cima() {
        // The normal map is built in image space (y down); the light is in
        // scene space (y up). Getting that sign wrong lights the opposite
        // vertical rim — the bug this test pins.
        let s = circle();
        let mut set = Settings::default();
        set.angle = 90.0;
        set.elevation = -30.0;
        set.shadow = false;
        set.rim_width = 10.0;
        let out = render(&s, None, &set);
        let at = |x: usize, y: usize| {
            let i = (y * 64 + x) * 4;
            [out.rgba[i], out.rgba[i + 1], out.rgba[i + 2]]
        };
        let top = at(32, 10);
        let bottom = at(32, 53);
        assert!(top[2] > top[0] + 10, "top rim should be blue: {top:?}");
        assert!(bottom[2] <= bottom[0] + 10, "bottom should not be rim: {bottom:?}");
    }

    #[test]
    fn o_normal_map_gerado_aponta_para_fora_em_y_up() {
        let n = normal_map(&circle());
        let at = |x: usize, y: usize| {
            let i = (y * 64 + x) * 4;
            (n.rgba[i + 1] as f32 / 255.0) * 2.0 - 1.0
        };
        // top edge points up (green > 0), bottom edge points down
        assert!(at(32, 10) > 0.2, "top green: {}", at(32, 10));
        assert!(at(32, 53) < -0.2, "bottom green: {}", at(32, 53));
    }

    #[test]
    fn luz_na_frente_nao_acende_rim() {
        let s = circle();
        let mut set = Settings::default();
        set.elevation = 40.0;
        set.shadow = false;
        let out = render(&s, None, &set);
        let i = (32 * 64 + 10) * 4;
        assert!(out.rgba[i + 2] <= out.rgba[i] + 5);
    }

    #[test]
    fn a_sombra_cai_para_o_lado_oposto() {
        let s = circle();
        let mut set = Settings::default();
        set.angle = 180.0;
        set.elevation = -30.0;
        set.shadow = true;
        set.shadow_offset = 16.0;
        set.shadow_blur = 2.0;
        let out = render(&s, None, &set);
        // the shadow is to the right of the circle, outside the sprite
        let i = (32 * 64 + 60) * 4;
        assert!(out.rgba[i + 3] > 0, "shadow alpha: {}", out.rgba[i + 3]);
    }

    #[test]
    fn o_shader_tem_a_conta() {
        assert!(shader_glsl().contains("dot(n.xy, u_light)"));
    }
}
