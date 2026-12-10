//! WGSL da engine em GPU: fluidos, volume, personagem e composição.

// (o terreno por facetas está embutido em cada shader: o WGSL não tem include)
const _UNUSED_TERRAIN: &str = r#"
const CELL: f32 = 3.2;

fn cell_hash(ix: i32, iz: i32) -> f32 {
  var h = (u32(ix) * 374761393u) ^ (u32(iz) * 668265263u);
  h = (h ^ (h >> 13u)) * 1274126177u;
  return f32((h ^ (h >> 16u)) & 0x00ffffffu) / 16777215.0;
}

fn cell_h(ix: i32, iz: i32) -> f32 {
  let x = f32(ix) * CELL;
  let z = f32(iz) * CELL;
  let a = sin(x * 0.21) * 1.6 + cos(z * 0.17 + 1.3) * 1.4
        + sin((x * 0.07 + z * 0.11) * 1.6) * 2.6
        + sin(x * 0.45) * cos(z * 0.38) * 0.35;
  // vale onde a nevoa assenta (o Ocarina poe nevoa no fundo dos vales)
  let dx = x - 9.0;
  let dz = z - 7.0;
  let valley = -3.4 * exp(-(dx * dx + dz * dz) / 110.0);
  return a * 0.60 + valley + (cell_hash(ix, iz) - 0.5) * 0.35;
}

fn terrain(x: f32, z: f32) -> f32 {
  let fx = x / CELL;
  let fz = z / CELL;
  let i = i32(floor(fx));
  let j = i32(floor(fz));
  let tx = fx - f32(i);
  let tz = fz - f32(j);
  let h00 = cell_h(i, j);
  let h10 = cell_h(i + 1, j);
  let h01 = cell_h(i, j + 1);
  let h11 = cell_h(i + 1, j + 1);
  return mix(mix(h00, h10, tx), mix(h01, h11, tx), tz);
}

fn facet_normal(x: f32, z: f32) -> vec3<f32> {
  let i = i32(floor(x / CELL));
  let j = i32(floor(z / CELL));
  let h00 = cell_h(i, j);
  let h10 = cell_h(i + 1, j);
  let h01 = cell_h(i, j + 1);
  let h11 = cell_h(i + 1, j + 1);
  let dhx = (h10 + h11) * 0.5 - (h00 + h01) * 0.5;
  let dhz = (h01 + h11) * 0.5 - (h00 + h10) * 0.5;
  return normalize(vec3<f32>(-dhx / CELL, 1.0, -dhz / CELL));
}

fn hash3(x: i32, y: i32, z: i32) -> f32 {
  var h = (u32(x) * 374761393u) ^ (u32(y) * 668265263u) ^ (u32(z) * 2246822519u);
  h = (h ^ (h >> 13u)) * 1274126177u;
  return f32((h ^ (h >> 16u)) & 0x00ffffffu) / 16777215.0;
}
"#;

pub const FLUID: &str = include_str!("fluid.wgsl.txt");

pub const VOLUME_DENS: &str = r#"
struct P {
  nx: u32, ny: u32, nz: u32, frame: u32,
  minx: f32, miny: f32, minz: f32, time: f32,
  sizex: f32, sizey: f32, sizez: f32, fog_h: f32,
  span: f32, windx: f32, windz: f32, stir: f32,
  sunx: f32, suny: f32, sunz: f32, pad: f32, bias: f32,
};
@group(0) @binding(0) var<uniform> p: P;
@group(0) @binding(1) var<storage, read> fluid: array<f32>;
@group(0) @binding(2) var out: texture_storage_3d<rgba8unorm, write>;

const CELL: f32 = 3.2;

fn cell_hash(ix: i32, iz: i32) -> f32 {
  var h = (u32(ix) * 374761393u) ^ (u32(iz) * 668265263u);
  h = (h ^ (h >> 13u)) * 1274126177u;
  return f32((h ^ (h >> 16u)) & 0x00ffffffu) / 16777215.0;
}

fn cell_h(ix: i32, iz: i32) -> f32 {
  let x = f32(ix) * CELL;
  let z = f32(iz) * CELL;
  let a = sin(x * 0.21) * 1.6 + cos(z * 0.17 + 1.3) * 1.4
        + sin((x * 0.07 + z * 0.11) * 1.6) * 2.6
        + sin(x * 0.45) * cos(z * 0.38) * 0.35;
  // vale onde a nevoa assenta (o Ocarina poe nevoa no fundo dos vales)
  let dx = x - 9.0;
  let dz = z - 7.0;
  let valley = -3.4 * exp(-(dx * dx + dz * dz) / 110.0);
  return a * 0.60 + valley + (cell_hash(ix, iz) - 0.5) * 0.35;
}

fn terrain(x: f32, z: f32) -> f32 {
  let fx = x / CELL;
  let fz = z / CELL;
  let i = i32(floor(fx));
  let j = i32(floor(fz));
  let tx = fx - f32(i);
  let tz = fz - f32(j);
  let h00 = cell_h(i, j);
  let h10 = cell_h(i + 1, j);
  let h01 = cell_h(i, j + 1);
  let h11 = cell_h(i + 1, j + 1);
  return mix(mix(h00, h10, tx), mix(h01, h11, tx), tz);
}

fn hash3(x: i32, y: i32, z: i32) -> f32 {
  var h = (u32(x) * 374761393u) ^ (u32(y) * 668265263u) ^ (u32(z) * 2246822519u);
  h = (h ^ (h >> 13u)) * 1274126177u;
  return f32((h ^ (h >> 16u)) & 0x00ffffffu) / 16777215.0;
}

fn noise3(q: vec3<f32>) -> f32 {
  let fl = floor(q);
  let f = q - fl;
  let s = f * f * (3.0 - 2.0 * f);
  let i = vec3<i32>(fl);
  let c000 = mix(hash3(i.x, i.y, i.z), hash3(i.x + 1, i.y, i.z), s.x);
  let c100 = mix(hash3(i.x, i.y + 1, i.z), hash3(i.x + 1, i.y + 1, i.z), s.x);
  let c010 = mix(hash3(i.x, i.y, i.z + 1), hash3(i.x + 1, i.y, i.z + 1), s.x);
  let c110 = mix(hash3(i.x, i.y + 1, i.z + 1), hash3(i.x + 1, i.y + 1, i.z + 1), s.x);
  return mix(mix(c000, c100, s.y), mix(c010, c110, s.y), s.z);
}

fn fbm3(q: vec3<f32>) -> f32 {
  var a = 0.5;
  var f = 1.0;
  var sum = 0.0;
  var norm = 0.0;
  for (var i = 0; i < 4; i = i + 1) {
    sum = sum + noise3(q * f) * a;
    norm = norm + a;
    a = a * 0.5;
    f = f * 2.13;
  }
  return sum / norm;
}

fn dval(i: u32, j: u32) -> f32 { return fluid[j * 160u + i]; }

fn fluid_at(x: f32, z: f32) -> f32 {
  let n = 160.0;
  let fx = clamp(x, 0.0, 1.0) * (n - 1.0);
  let fz = clamp(z, 0.0, 1.0) * (n - 1.0);
  let x0 = u32(floor(fx));
  let z0 = u32(floor(fz));
  let x1 = min(x0 + 1u, 159u);
  let z1 = min(z0 + 1u, 159u);
  let tx = fx - floor(fx);
  let tz = fz - floor(fz);
  return mix(mix(dval(x0, z0), dval(x1, z0), tx), mix(dval(x0, z1), dval(x1, z1), tx), tz);
}

fn density_at(wx: f32, wy: f32, wz: f32) -> f32 {
  // deriva lenta: a 0.85 m/s a nuvem trocava de padrao a cada quadro
  let drift = vec3<f32>(p.time * 0.14, p.time * 0.03, p.time * 0.05);
  // estica no eixo do vento: faixas horizontais em vez de bolha
  let q = vec3<f32>(wx * 0.30, wy * 0.46, wz * 0.30) + drift;
  let warp = fbm3(q * 0.55 + vec3<f32>(3.1, 7.7, 1.3));
  let n0 = fbm3(q + vec3<f32>(warp * 0.9, warp * 0.4, warp * 0.9));
  // segunda oitava: bolhas menores por cima da massa grande
  let n1 = fbm3(q * 2.3 + vec3<f32>(11.0, 3.0, 7.0));
  let n2 = fbm3(q * 7.0 + vec3<f32>(21.0, 5.0, 13.0));
  let n3 = fbm3(q * 10.0 + vec3<f32>(41.0, 17.0, 29.0));
  let n = n0 * 0.56 + n1 * 0.38 + n2 * 0.24 + n3 * 0.10;
  let gx = (wx - p.minx) / p.sizex;
  let gz = (wz - p.minz) / p.sizex;
  if (gx < 0.0 || gx > 1.0 || gz < 0.0 || gz > 1.0) { return 0.0; }
  let sx = gx - p.windx * p.time * 0.02;
  let sz = gz - p.windz * p.time * 0.02;
  let field = fluid_at(sx, sz);
  let ground = terrain(wx, wz);
  // sistema de particulas: 18 puffs 3D, cada um com centro, raio e ALTURA
  // proprios. O topo iluminado de cada puff fica numa altura diferente, que
  // e o que a referencia mostra e a casca unica nao dava.
  var puff = 0.0;
  for (var i = 0; i < 13; i = i + 1) {
    let fi = f32(i);
    let a = fi * 2.399963;
    let rad = 1.5 + 9.5 * fract(fi * 0.618034 + 0.07);
    let px = rad * cos(a) + p.windx;
    let pz = rad * sin(a) + p.windz;
    let ph = 0.30 + 2.6 * fract(fi * 0.381966 + 0.13);
    let pr = 1.0 + 1.9 * fract(fi * 0.754877 + 0.31);
    let dx = wx - px;
    let dy = wy - ground - ph;
    let dz = wz - pz;
    let d2 = (dx * dx + dy * dy + dz * dz) / (pr * pr);
    // peso por puff: quem esta do lado esquerdo da tela pesa mais
    let sl = dot(vec2<f32>(px, pz), vec2<f32>(0.770, 0.638));
    let wgt = clamp(1.0 + p.bias * sl * 0.11, 0.0, 2.4);
    puff = puff + wgt * max(0.0, 1.0 - d2 * 0.35);
  }
  let hscale = 0.85 + 0.55 * n0;
  let h = max(wy - ground, 0.0) / max(p.fog_h * hscale, 0.05);
  if (h > 1.0) { return 0.0; }
  // a nuvem não encosta no chão: sobe, engorda e se dissolve
  let lift = smoothstep(0.01, 0.26, h);
  let fade = 1.0 - smoothstep(0.70, 1.0, h);
  let vert = lift * fade;
  let iso = puff * 0.62 + n * 0.55 - (0.80 + h * 0.30);
  let d = clamp(iso * 6.5, 0.0, 1.0);
  // sem bola no meio: só esmaece nas bordas da caixa
  let local = smoothstep(0.0, 0.14, gx) * smoothstep(0.0, 0.14, 1.0 - gx)
            * smoothstep(0.0, 0.14, gz) * smoothstep(0.0, 0.14, 1.0 - gz);
  return d * vert * local * 0.85 * p.pad;
}

@compute @workgroup_size(4, 4, 4)
fn build(@builtin(global_invocation_id) g: vec3<u32>) {
  if (g.x >= p.nx || g.y >= p.ny || g.z >= p.nz) { return; }
  let wx = p.minx + (f32(g.x) + 0.5) * p.sizex / f32(p.nx);
  let wy = p.miny + (f32(g.y) + 0.5) * p.sizey / f32(p.ny);
  let wz = p.minz + (f32(g.z) + 0.5) * p.sizez / f32(p.nz);
  let d = density_at(wx, wy, wz);
  textureStore(out, vec3<i32>(i32(g.x), i32(g.y), i32(g.z)), vec4<f32>(d, 1.0, 0.0, 0.0));
}
"#;

pub const VOLUME_LIGHT: &str = r#"
struct P {
  nx: u32, ny: u32, nz: u32, frame: u32,
  minx: f32, miny: f32, minz: f32, time: f32,
  sizex: f32, sizey: f32, sizez: f32, fog_h: f32,
  span: f32, windx: f32, windz: f32, stir: f32,
  sunx: f32, suny: f32, sunz: f32, pad: f32,
};
@group(0) @binding(0) var<uniform> p: P;
@group(0) @binding(1) var dens: texture_3d<f32>;
@group(0) @binding(2) var out: texture_storage_3d<rgba8unorm, write>;

@compute @workgroup_size(4, 4, 4)
fn light_pass(@builtin(global_invocation_id) g: vec3<u32>) {
  if (g.x >= p.nx || g.y >= p.ny || g.z >= p.nz) { return; }
  let d0 = textureLoad(dens, vec3<i32>(i32(g.x), i32(g.y), i32(g.z)), 0).r;
  if (d0 <= 0.004) {
    textureStore(out, vec3<i32>(i32(g.x), i32(g.y), i32(g.z)), vec4<f32>(1.0, 0.0, 0.0, 0.0));
    return;
  }
  var occ = 0.0;
  for (var k = 0; k < 4; k = k + 1) {
    let o = 0.85 + f32(k) * 0.65;
    let wp = vec3<f32>(
      p.minx + (f32(g.x) + 0.5) * p.sizex / f32(p.nx),
      p.miny + (f32(g.y) + 0.5) * p.sizey / f32(p.ny),
      p.minz + (f32(g.z) + 0.5) * p.sizez / f32(p.nz))
      + vec3<f32>(p.sunx, p.suny, p.sunz) * o;
    let uvw = (wp - vec3<f32>(p.minx, p.miny, p.minz)) / vec3<f32>(p.sizex, p.sizey, p.sizez);
    var d = 0.0;
    if (all(uvw >= vec3<f32>(0.0)) && all(uvw <= vec3<f32>(1.0))) {
      d = textureLoad(dens, vec3<i32>(uvw * vec3<f32>(f32(p.nx), f32(p.ny), f32(p.nz))), 0).r;
    }
    occ = occ + d;
  }
  let vis = exp(-occ * 1.35);
  textureStore(out, vec3<i32>(i32(g.x), i32(g.y), i32(g.z)), vec4<f32>(vis, d0, 0.0, 0.0));
}
"#;

pub const COMPOSITE: &str = r#"
struct Cam {
  eye: vec4<f32>,     // xyz + fovy (deg)
  focus: vec4<f32>,   // xyz + aspect
  sun: vec4<f32>,     // xyz + time
  sun_color: vec4<f32>,
  sky: vec4<f32>,
  ground: vec4<f32>,
  misc: vec4<f32>,    // fog_height, span, exposure, far
  misc2: vec4<f32>,   // char x, char z, blob radius, stir
  vol: vec4<f32>,     // min xyz, size x
  vol2: vec4<f32>,    // size yz, unused
  misc3: vec4<f32>,   // amb_shade, unused
};
@group(0) @binding(0) var<uniform> u: Cam;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var dens: texture_3d<f32>;
@group(0) @binding(3) var vis: texture_3d<f32>;
@group(0) @binding(8) var vis2: texture_3d<f32>;
@group(0) @binding(9) var vis3: texture_3d<f32>;
@group(0) @binding(4) var char_col: texture_2d<f32>;
@group(0) @binding(5) var char_dep: texture_2d<f32>;
@group(0) @binding(6) var shadow: texture_depth_2d;
@group(0) @binding(7) var<uniform> light_vp: mat4x4<f32>;

const CELL: f32 = 3.2;

fn cell_hash(ix: i32, iz: i32) -> f32 {
  var h = (u32(ix) * 374761393u) ^ (u32(iz) * 668265263u);
  h = (h ^ (h >> 13u)) * 1274126177u;
  return f32((h ^ (h >> 16u)) & 0x00ffffffu) / 16777215.0;
}

fn cell_h(ix: i32, iz: i32) -> f32 {
  let x = f32(ix) * CELL;
  let z = f32(iz) * CELL;
  let a = sin(x * 0.21) * 1.6 + cos(z * 0.17 + 1.3) * 1.4
        + sin((x * 0.07 + z * 0.11) * 1.6) * 2.6
        + sin(x * 0.45) * cos(z * 0.38) * 0.35;
  // vale onde a nevoa assenta (o Ocarina poe nevoa no fundo dos vales)
  let dx = x - 9.0;
  let dz = z - 7.0;
  let valley = -3.4 * exp(-(dx * dx + dz * dz) / 110.0);
  return a * 0.60 + valley + (cell_hash(ix, iz) - 0.5) * 0.35;
}

fn terrain(x: f32, z: f32) -> f32 {
  let fx = x / CELL;
  let fz = z / CELL;
  let i = i32(floor(fx));
  let j = i32(floor(fz));
  let tx = fx - f32(i);
  let tz = fz - f32(j);
  let h00 = cell_h(i, j);
  let h10 = cell_h(i + 1, j);
  let h01 = cell_h(i, j + 1);
  let h11 = cell_h(i + 1, j + 1);
  return mix(mix(h00, h10, tx), mix(h01, h11, tx), tz);
}

fn facet_normal(x: f32, z: f32) -> vec3<f32> {
  let i = i32(floor(x / CELL));
  let j = i32(floor(z / CELL));
  let h00 = cell_h(i, j);
  let h10 = cell_h(i + 1, j);
  let h01 = cell_h(i, j + 1);
  let h11 = cell_h(i + 1, j + 1);
  let dhx = (h10 + h11) * 0.5 - (h00 + h01) * 0.5;
  let dhz = (h01 + h11) * 0.5 - (h00 + h10) * 0.5;
  return normalize(vec3<f32>(-dhx / CELL, 1.0, -dhz / CELL));
}

fn ray_dir(uv: vec2<f32>) -> vec3<f32> {
  let f = normalize(u.focus.xyz - u.eye.xyz);
  let s = normalize(cross(f, vec3<f32>(0.0, 1.0, 0.0)));
  let up = cross(s, f);
  let tanh = tan(radians(u.eye.w) * 0.5);
  let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
  return normalize(s * ndc.x * tanh * u.focus.w + up * ndc.y * tanh + f);
}

// Marcha com passo fixo ate trocar de sinal e depois bisseca: o ponto fixo
// antigo oscilava no chao facetado e desenhava aneis de contorno.
fn trace_floor(eye: vec3<f32>, d: vec3<f32>) -> f32 {
  if (d.y > -0.002) { return u.misc.w; }
  var t = 0.2;
  var prev = eye.y + d.y * t - terrain(eye.x + d.x * t, eye.z + d.z * t);
  for (var i = 0; i < 40; i = i + 1) {
    let t2 = t + 1.6;
    let p2 = eye + d * t2;
    let h2 = p2.y - terrain(p2.x, p2.z);
    if (h2 < 0.0) {
      var a = t;
      var b = t2;
      for (var k = 0; k < 8; k = k + 1) {
        let m = (a + b) * 0.5;
        let pm = eye + d * m;
        if (pm.y - terrain(pm.x, pm.z) < 0.0) { b = m; } else { a = m; }
      }
      return (a + b) * 0.5;
    }
    prev = h2;
    t = t2;
    if (t > u.misc.w) { break; }
  }
  return u.misc.w;
}

fn sun_vis(p: vec3<f32>) -> f32 {
  let c = light_vp * vec4<f32>(p, 1.0);
  let uv = vec2<f32>(c.x * 0.5 + 0.5, 1.0 - (c.y * 0.5 + 0.5));
  if (uv.x < 0.0 || uv.y < 0.0 || uv.x >= 1.0 || uv.y >= 1.0) { return 1.0; }
  let d = textureSampleLevel(shadow, samp, uv, 0.0);
  return select(1.0, 0.0, c.z - 0.02 > d);
}

fn hg(cos_t: f32, g: f32) -> f32 {
  let g2 = g * g;
  return (1.0 - g2) / pow(max(1.0 + g2 - 2.0 * g * cos_t, 1e-4), 1.5);
}

fn vol_dens(p: vec3<f32>) -> f32 {
  let mn = u.vol.xyz;
  let sz = vec3<f32>(u.vol.w, u.vol2.x, u.vol2.y);
  let uvw = (p - mn) / sz;
  if (any(uvw < vec3<f32>(0.0)) || any(uvw > vec3<f32>(1.0))) { return 0.0; }
  return textureSampleLevel(dens, samp, uvw, 0.0).r;
}

fn vol_vis3(p: vec3<f32>) -> f32 {
  let mn = u.vol.xyz;
  let sz = vec3<f32>(u.vol.w, u.vol2.x, u.vol2.y);
  let uvw = (p - mn) / sz;
  if (any(uvw < vec3<f32>(0.0)) || any(uvw > vec3<f32>(1.0))) { return 1.0; }
  return textureSampleLevel(vis3, samp, uvw, 0.0).r;
}

fn vol_vis2(p: vec3<f32>) -> f32 {
  let mn = u.vol.xyz;
  let sz = vec3<f32>(u.vol.w, u.vol2.x, u.vol2.y);
  let uvw = (p - mn) / sz;
  if (any(uvw < vec3<f32>(0.0)) || any(uvw > vec3<f32>(1.0))) { return 1.0; }
  return textureSampleLevel(vis2, samp, uvw, 0.0).r;
}

fn vol_vis(p: vec3<f32>) -> f32 {
  let mn = u.vol.xyz;
  let sz = vec3<f32>(u.vol.w, u.vol2.x, u.vol2.y);
  let uvw = (p - mn) / sz;
  if (any(uvw < vec3<f32>(0.0)) || any(uvw > vec3<f32>(1.0))) { return 1.0; }
  return textureSampleLevel(vis, samp, uvw, 0.0).r;
}

fn hash13(p: vec3<f32>) -> f32 {
  var q = fract(p * 0.3183099 + vec3<f32>(0.1, 0.2, 0.3));
  q = q * 17.0;
  return fract(q.x * q.y * q.z * (q.x + q.y + q.z));
}

fn vnoise(p: vec3<f32>) -> f32 {
  let i = floor(p);
  let f = fract(p);
  let u = f * f * (3.0 - 2.0 * f);
  let a = mix(hash13(i), hash13(i + vec3<f32>(1.0, 0.0, 0.0)), u.x);
  let b = mix(hash13(i + vec3<f32>(0.0, 1.0, 0.0)), hash13(i + vec3<f32>(1.0, 1.0, 0.0)), u.x);
  let c = mix(hash13(i + vec3<f32>(0.0, 0.0, 1.0)), hash13(i + vec3<f32>(1.0, 0.0, 1.0)), u.x);
  let d = mix(hash13(i + vec3<f32>(0.0, 1.0, 1.0)), hash13(i + vec3<f32>(1.0, 1.0, 1.0)), u.x);
  return mix(mix(a, b, u.y), mix(c, d, u.y), u.z);
}

fn fog_noise(q: vec3<f32>) -> f32 {
  var s = 0.0;
  var amp = 0.55;
  var p = q;
  for (var i = 0; i < 4; i = i + 1) {
    s = s + amp * vnoise(p);
    p = p * 2.07 + vec3<f32>(3.1, 1.7, 5.3);
    amp = amp * 0.5;
  }
  return s;
}

fn aces(x: vec3<f32>) -> vec3<f32> {
  let a = 2.51; let b = 0.03; let c = 2.43; let d = 0.59; let e = 0.14;
  return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
  let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
  return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
  let dims = vec2<f32>(textureDimensions(char_col));
  let uv = frag.xy / dims;
  let d = ray_dir(uv);
  let t_floor = trace_floor(u.eye.xyz, d);
  let t_char = textureLoad(char_dep, vec2<i32>(frag.xy), 0).r;
  let far = u.misc.w;
  let t_end = min(min(t_floor, t_char), far);

  // ---- OoT: fog de distancia + planos de nevoa rolando ------------------
  // O N64 nao tinha volumetria: era fog linear por distancia (RDP) mais
  // quads grandes de nevoa com textura rolando. E isso que da o look do
  // Ocarina: bandas macias, sem "casca", e barato.
  let fog_col = u.sky.xyz * u.misc3.w + vec3<f32>(0.02, 0.017, 0.013);
  var fog = 1.0 - exp(-t_end * u.misc3.z);
  if (d.y < -0.02) {
    for (var i = 0; i < 3; i = i + 1) {
      let fi = f32(i);
      let h = -1.9 + fi * 1.30;
      let tp = (u.eye.y - h) / -d.y;
      if (tp > 0.4 && tp < far) {
        let wp = u.eye.xyz + d * tp;
        // a banda so existe onde flutua acima do terreno (nevoa no vale)
        if (wp.y < terrain(wp.x, wp.z) + 0.05) { continue; }
        let sp = 0.16 + fi * 0.035;
        let q = vec3<f32>(wp.x * sp, 3.7 + fi * 11.0, wp.z * sp)
              + vec3<f32>(u.sun.w * (0.05 + fi * 0.02), 0.0, u.sun.w * 0.03);
        let n = fog_noise(q);
        let wisp = smoothstep(0.38, 0.62, n);
        let depth = 1.0 - smoothstep(0.55, 1.0, tp / max(t_end, 0.01));
        fog = fog + wisp * depth * (0.72 - fi * 0.12) * u.misc3.y;
      }
    }
  }
  fog = clamp(fog, 0.0, 0.94);
  let trans = 1.0 - fog;
  let lum = fog_col * fog;

  var surf = vec3<f32>(0.0);
  if (t_char < min(t_floor, far)) {
    surf = textureLoad(char_col, vec2<i32>(frag.xy), 0).rgb;
  } else if (t_floor < far) {
    let p = u.eye.xyz + d * t_floor;
    let n = facet_normal(p.x, p.z);
    let cx = i32(floor(p.x * 0.8 + 1000.0)) & 1;
    let cz = i32(floor(p.z * 0.8 + 1000.0)) & 1;
    let check = select(1.0, 0.58, ((cx ^ cz) != 0));
    let gx = fract(p.x * 0.8 + 1000.0);
    let gz = fract(p.z * 0.8 + 1000.0);
    // junta suave: a faixa de 2,5 cm era sub-pixel e serrilhava
    let edge = min(min(gx, 1.0 - gx), min(gz, 1.0 - gz));
    var wear = check * (0.78 + 0.22 * smoothstep(0.0, 0.06, edge));
    let base = u.ground.xyz * wear;
    let ndl = max(dot(n, u.sun.xyz), 0.0);
    let sv = sun_vis(p + vec3<f32>(0.0, 0.02, 0.0));
    let blob = 1.0 - clamp(length(p.xz - u.misc2.xy) / max(u.misc2.z, 0.1), 0.0, 1.0);
    let ao = 1.0 - 0.30 * blob * blob;
    let sky = (n.y * 0.5 + 0.5) * 0.10;
    let lit = base * (0.55 + 1.75 * ndl * sv + sky * 0.45) + u.sun_color.xyz * ndl * sv * 0.10;
    let aerial = 1.0 - exp(-t_floor * 0.008);
    surf = mix(lit * ao, u.sky.xyz * 1.05, clamp(aerial, 0.0, 1.0));
  } else {
    let up = d.y * 0.5 + 0.5;
    surf = u.sky.xyz * (0.32 + up * 0.85);
    let sun_amt = pow(max(dot(d, u.sun.xyz), 0.0), 6.0);
    surf = surf + u.sun_color.xyz * sun_amt * 0.22;
  }

  var c = surf * trans + lum;
  let v = 1.0 - dot(uv - 0.5, uv - 0.5) * 0.55;
  c = c * v * u.misc.z;
  c = pow(aces(c), vec3<f32>(1.0 / 2.2));
  c = c * vec3<f32>(1.02, 1.0, 0.985) + vec3<f32>(0.006, 0.005, 0.004);
  // curva de tom: levanta so o miolo (0.30-0.44) e comprime o topo (>0.62).
  // O piso (<0.26) e a faixa 0.55 nao se movem.
  let ylum = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
  let mid = 0.020 * smoothstep(0.27, 0.39, ylum) * (1.0 - smoothstep(0.46, 0.60, ylum));
  let top = 0.040 * smoothstep(0.60, 0.95, ylum);
  c = clamp(c + vec3<f32>(mid - top), vec3<f32>(0.0), vec3<f32>(1.0));
  return vec4<f32>(c, 1.0);
}
"#;

pub const CHAR: &str = r#"
struct U {
  vp: mat4x4<f32>,
  model: mat4x4<f32>,
  eye: vec4<f32>,
  sun: vec4<f32>,
  joints: array<mat4x4<f32>, 32>,
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

struct In {
  @location(0) pos: vec3<f32>,
  @location(1) nrm: vec3<f32>,
  @location(2) uv: vec2<f32>,
  @location(3) joint: vec4<u32>,
  @location(4) weight: vec4<f32>,
};
struct Out {
  @builtin(position) clip: vec4<f32>,
  @location(0) uv: vec2<f32>,
  @location(1) nrm: vec3<f32>,
  @location(2) world: vec3<f32>,
};

@vertex
fn vs(v: In) -> Out {
  var skinned = vec3<f32>(0.0);
  var n = vec3<f32>(0.0);
  var wsum = 0.0;
  for (var k = 0; k < 4; k = k + 1) {
    let w = v.weight[k];
    if (w <= 0.0) { continue; }
    let m = u.joints[v.joint[k]];
    skinned = skinned + (m * vec4<f32>(v.pos, 1.0)).xyz * w;
    n = n + (m * vec4<f32>(v.nrm, 0.0)).xyz * w;
    wsum = wsum + w;
  }
  if (wsum < 0.001) { skinned = v.pos; n = v.nrm; }
  let world = (u.model * vec4<f32>(skinned, 1.0)).xyz;
  var o: Out;
  o.clip = u.vp * vec4<f32>(world, 1.0);
  o.uv = v.uv;
  o.nrm = normalize((u.model * vec4<f32>(n, 0.0)).xyz);
  o.world = world;
  return o;
}

struct FragOut {
  @location(0) color: vec4<f32>,
  @location(1) dist: vec4<f32>,
};

@fragment
fn fs(in: Out) -> FragOut {
  let t = textureSampleLevel(tex, samp, in.uv, 0.0);
  if (t.a < 0.5) { discard; }
  let n = normalize(in.nrm);
  let ndl = max(dot(n, u.sun.xyz), 0.0);
  let amb = 0.52 + 0.26 * (n.y * 0.5 + 0.5);
  let fills = max(dot(n, normalize(vec3<f32>(0.3, 0.5, -0.8))), 0.0) * 0.28;
  let c = t.rgb * (amb + ndl * 1.9 + fills);
  var o: FragOut;
  o.color = vec4<f32>(c, 1.0);
  o.dist = vec4<f32>(length(in.world - u.eye.xyz), 0.0, 0.0, 1.0);
  return o;
}
"#;

pub const SHADOW: &str = r#"
struct U { vp: mat4x4<f32>, model: mat4x4<f32>, joints: array<mat4x4<f32>, 32> };
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

struct In {
  @location(0) pos: vec3<f32>,
  @location(1) nrm: vec3<f32>,
  @location(2) uv: vec2<f32>,
  @location(3) joint: vec4<u32>,
  @location(4) weight: vec4<f32>,
};

@vertex
fn vs(v: In) -> @builtin(position) vec4<f32> {
  var skinned = vec3<f32>(0.0);
  var wsum = 0.0;
  for (var k = 0; k < 4; k = k + 1) {
    let w = v.weight[k];
    if (w <= 0.0) { continue; }
    skinned = skinned + (u.joints[v.joint[k]] * vec4<f32>(v.pos, 1.0)).xyz * w;
    wsum = wsum + w;
  }
  if (wsum < 0.001) { skinned = v.pos; }
  let world = (u.model * vec4<f32>(skinned, 1.0)).xyz;
  return u.vp * vec4<f32>(world, 1.0);
}
"#;
