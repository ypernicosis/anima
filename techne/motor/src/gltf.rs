//! glTF 2.0 (.glb) for the studio's engine: nodes, skin, meshes and animation.
//!
//! Only what the engine needs: the binary chunk, accessors, the scene graph,
//! one skin per primitive and the animation channels sampled per frame. Textures
//! are decoded with `image` and kept small (the character is 100 px tall).

use serde_json::Value;
use std::collections::HashMap;

use super::math::{quat_slerp, v3, M4, V3};

/// Limite de segurança para accessors sem `bufferView` (zeros implícitos).
const MAX_ZERO_FLOATS: usize = 4_000_000;

#[derive(Clone, Debug)]
pub struct Node {
    pub name: String,
    pub children: Vec<usize>,
    pub t: V3,
    pub r: [f32; 4],
    pub s: V3,
    pub parent: Option<usize>,
    /// Índice em `meshes` do glTF (0 quando o nó não tem malha própria).
    pub mesh: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct Tex {
    pub w: usize,
    pub h: usize,
    /// RGBA, linear 0..1.
    pub px: Vec<[f32; 4]>,
}

impl Tex {
    pub fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        if self.w == 0 || self.h == 0 {
            return [1.0, 1.0, 1.0, 1.0];
        }
        let u = u - u.floor();
        let v = v - v.floor();
        let x = (u * self.w as f32) as usize % self.w;
        let y = (v * self.h as f32) as usize % self.h;
        self.px
            .get(y * self.w + x)
            .copied()
            .unwrap_or([1.0, 1.0, 1.0, 1.0])
    }

    /// Amostragem bilinear com repetição (a textura ladrilha sem costura).
    pub fn sample_bilinear(&self, u: f32, v: f32) -> [f32; 4] {
        if self.w == 0 || self.h == 0 {
            return [1.0, 1.0, 1.0, 1.0];
        }
        let u = u - u.floor();
        let v = v - v.floor();
        let fx = u * self.w as f32 - 0.5;
        let fy = v * self.h as f32 - 0.5;
        let x0 = fx.floor() as i64;
        let y0 = fy.floor() as i64;
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;
        let get = |x: i64, y: i64| -> [f32; 4] {
            let x = x.rem_euclid(self.w as i64) as usize;
            let y = y.rem_euclid(self.h as i64) as usize;
            self.px
                .get(y * self.w + x)
                .copied()
                .unwrap_or([1.0, 1.0, 1.0, 1.0])
        };
        let c00 = get(x0, y0);
        let c10 = get(x0 + 1, y0);
        let c01 = get(x0, y0 + 1);
        let c11 = get(x0 + 1, y0 + 1);
        let mut out = [0.0f32; 4];
        for k in 0..4 {
            let a = c00[k] * (1.0 - tx) + c10[k] * tx;
            let b = c01[k] * (1.0 - tx) + c11[k] * tx;
            out[k] = a * (1.0 - ty) + b * ty;
        }
        out
    }
}

#[derive(Clone, Debug)]
pub struct Prim {
    /// Índice da malha glTF a que esta primitiva pertence.
    pub mesh: usize,
    pub pos: Vec<V3>,
    pub nrm: Vec<V3>,
    pub uv: Vec<[f32; 2]>,
    /// Cor por vértice (`COLOR_0`), vazia quando o glTF não traz.
    pub vcol: Vec<[f32; 4]>,
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub idx: Vec<u32>,
    pub tex: Option<Tex>,
    pub color: [f32; 3],
    /// Distance from the eye under which the fragment is discarded (texel alpha).
    pub alpha_cut: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Path {
    T,
    R,
    S,
}

#[derive(Clone, Debug)]
pub struct Channel {
    pub node: usize,
    pub path: Path,
    pub times: Vec<f32>,
    pub values: Vec<f32>,
    pub stride: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Anim {
    pub name: String,
    pub channels: Vec<Channel>,
    pub duration: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Glb {
    pub nodes: Vec<Node>,
    pub joints: Vec<usize>,
    pub ibm: Vec<M4>,
    pub prims: Vec<Prim>,
    pub anims: Vec<Anim>,
    pub root: usize,
    pub height: f32,
    pub floor: f32,
}

fn component_size(ctype: u64) -> Option<usize> {
    match ctype {
        5120 | 5121 => Some(1),
        5122 | 5123 => Some(2),
        5125 | 5126 => Some(4),
        _ => None,
    }
}

fn accessor_components(a: &Value) -> Option<usize> {
    match a.get("type").and_then(Value::as_str).unwrap_or("SCALAR") {
        "SCALAR" => Some(1),
        "VEC2" => Some(2),
        "VEC3" => Some(3),
        "VEC4" => Some(4),
        "MAT2" => Some(4),
        "MAT3" => Some(9),
        "MAT4" => Some(16),
        _ => None,
    }
}

fn as_usize(v: &Value) -> Option<usize> {
    usize::try_from(v.as_u64()?).ok()
}

fn optional_usize(v: Option<&Value>, default: usize) -> Option<usize> {
    match v {
        None | Some(Value::Null) => Some(default),
        Some(v) => as_usize(v),
    }
}

struct Layout {
    count: usize,
    ncomp: usize,
    ctype: u64,
    /// `(offset, stride)` no chunk binário; `None` quando o accessor não tem
    /// `bufferView` (todos os componentes são zero).
    data: Option<(usize, usize)>,
}

fn accessor_layout(j: &Value, bin_len: usize, idx: usize, use_byte_stride: bool) -> Option<Layout> {
    let a = j.get("accessors")?.get(idx)?;
    let count = as_usize(a.get("count")?)?;
    let ncomp = accessor_components(a)?;
    let ctype = a
        .get("componentType")
        .and_then(Value::as_u64)
        .unwrap_or(5126);
    let elem = component_size(ctype)?;
    let elem_bytes = ncomp.checked_mul(elem)?;
    let Some(bv_val) = a.get("bufferView").filter(|v| !v.is_null()) else {
        if count.checked_mul(ncomp)? > MAX_ZERO_FLOATS {
            return None;
        }
        return Some(Layout {
            count,
            ncomp,
            ctype,
            data: None,
        });
    };
    let bv_i = as_usize(bv_val)?;
    let bv = j.get("bufferViews")?.get(bv_i)?;
    let bv_off = optional_usize(bv.get("byteOffset"), 0)?;
    let bv_len = optional_usize(bv.get("byteLength"), bin_len)?;
    let bv_end = bv_off.checked_add(bv_len)?;
    if bv_end > bin_len {
        return None;
    }
    let a_off = optional_usize(a.get("byteOffset"), 0)?;
    let off = bv_off.checked_add(a_off)?;
    let stride = if use_byte_stride {
        match bv.get("byteStride").filter(|v| !v.is_null()) {
            Some(v) => as_usize(v)?,
            None => elem_bytes,
        }
    } else {
        elem_bytes
    };
    if count > 1 && stride < elem_bytes {
        return None;
    }
    let stride_eff = if count <= 1 { elem_bytes } else { stride };
    if count > 0 {
        let last = off.checked_add((count - 1).checked_mul(stride_eff)?)?;
        let end = last.checked_add(elem_bytes)?;
        if off > bv_end || end > bv_end || end > bin_len {
            return None;
        }
    } else if off > bv_end {
        return None;
    }
    Some(Layout {
        count,
        ncomp,
        ctype,
        data: Some((off, stride_eff)),
    })
}

fn acc_f32(j: &Value, bin: &[u8], idx: usize) -> Option<(Vec<f32>, usize, usize)> {
    let layout = accessor_layout(j, bin.len(), idx, true)?;
    let total = layout.count.checked_mul(layout.ncomp)?;
    let mut out = vec![0.0f32; total];
    let Some((off, stride)) = layout.data else {
        return Some((out, layout.count, layout.ncomp));
    };
    let elem = component_size(layout.ctype)?;
    for i in 0..layout.count {
        for c in 0..layout.ncomp {
            let p = off
                .checked_add(i.checked_mul(stride)?)?
                .checked_add(c.checked_mul(elem)?)?;
            let val = match layout.ctype {
                5126 => {
                    let b = bin.get(p..p.checked_add(4)?)?;
                    f32::from_le_bytes([b[0], b[1], b[2], b[3]])
                }
                5123 => {
                    let b = bin.get(p..p.checked_add(2)?)?;
                    u16::from_le_bytes([b[0], b[1]]) as f32
                }
                5121 => *bin.get(p)? as f32,
                _ => 0.0,
            };
            if !val.is_finite() {
                return None;
            }
            out[i * layout.ncomp + c] = val;
        }
    }
    Some((out, layout.count, layout.ncomp))
}

fn acc_u32(j: &Value, bin: &[u8], idx: usize) -> Option<Vec<u32>> {
    let layout = accessor_layout(j, bin.len(), idx, false)?;
    if layout.ncomp != 1 {
        return None;
    }
    if layout.data.is_none() {
        return Some(vec![0u32; layout.count]);
    }
    let (off, stride) = layout.data?;
    let mut out = Vec::with_capacity(layout.count);
    for i in 0..layout.count {
        let p = off.checked_add(i.checked_mul(stride)?)?;
        let val = match layout.ctype {
            5125 => {
                let b = bin.get(p..p.checked_add(4)?)?;
                u32::from_le_bytes([b[0], b[1], b[2], b[3]])
            }
            5123 => {
                let b = bin.get(p..p.checked_add(2)?)?;
                u16::from_le_bytes([b[0], b[1]]) as u32
            }
            5121 => *bin.get(p)? as u32,
            _ => return None,
        };
        out.push(val);
    }
    Some(out)
}

fn read_fixed_array<const N: usize>(v: &Value) -> Option<[f32; N]> {
    let a = v.as_array()?;
    if a.len() != N {
        return None;
    }
    let mut out = [0.0f32; N];
    for (slot, item) in out.iter_mut().zip(a) {
        let x = item.as_f64()? as f32;
        if !x.is_finite() {
            return None;
        }
        *slot = x;
    }
    Some(out)
}

fn parse_vec3_opt(v: Option<&Value>, default: V3) -> Option<V3> {
    match v {
        None | Some(Value::Null) => Some(default),
        Some(v) => {
            let a = read_fixed_array::<3>(v)?;
            Some(v3(a[0], a[1], a[2]))
        }
    }
}

/// Decomposes a row-major TRS matrix into translation, quaternion and scale.
fn decompose_trs(m: &M4) -> Option<(V3, [f32; 4], V3)> {
    if !m.m.iter().all(|v| v.is_finite()) {
        return None;
    }
    let t = v3(m.m[3], m.m[7], m.m[11]);
    let c0 = v3(m.m[0], m.m[4], m.m[8]);
    let c1 = v3(m.m[1], m.m[5], m.m[9]);
    let c2 = v3(m.m[2], m.m[6], m.m[10]);
    let mut sx = c0.len();
    let sy = c1.len();
    let sz = c2.len();
    if c0.dot(c1.cross(c2)) < 0.0 {
        sx = -sx;
    }
    let col = |c: V3, s: f32| -> V3 {
        if s.abs() > 1e-12 {
            c * (1.0 / s)
        } else {
            v3(0.0, 0.0, 0.0)
        }
    };
    let r0 = col(c0, sx);
    let r1 = col(c1, sy);
    let r2 = col(c2, sz);
    let r00 = r0.x;
    let r01 = r1.x;
    let r02 = r2.x;
    let r10 = r0.y;
    let r11 = r1.y;
    let r12 = r2.y;
    let r20 = r0.z;
    let r21 = r1.z;
    let r22 = r2.z;
    let trace = r00 + r11 + r22;
    let (qx, qy, qz, qw) = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        ((r21 - r12) / s, (r02 - r20) / s, (r10 - r01) / s, 0.25 * s)
    } else if r00 > r11 && r00 > r22 {
        let s = (1.0 + r00 - r11 - r22).max(0.0).sqrt() * 2.0;
        (0.25 * s, (r01 + r10) / s, (r02 + r20) / s, (r21 - r12) / s)
    } else if r11 > r22 {
        let s = (1.0 + r11 - r00 - r22).max(0.0).sqrt() * 2.0;
        ((r01 + r10) / s, 0.25 * s, (r12 + r21) / s, (r02 - r20) / s)
    } else {
        let s = (1.0 + r22 - r00 - r11).max(0.0).sqrt() * 2.0;
        ((r02 + r20) / s, (r12 + r21) / s, 0.25 * s, (r10 - r01) / s)
    };
    let len = (qx * qx + qy * qy + qz * qz + qw * qw).sqrt();
    let r = if len > 1e-12 && len.is_finite() {
        [qx / len, qy / len, qz / len, qw / len]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    };
    if !r.iter().all(|v| v.is_finite()) || !t.x.is_finite() || !t.y.is_finite() || !t.z.is_finite()
    {
        return None;
    }
    Some((t, r, v3(sx, sy, sz)))
}

fn parse_node(n: &Value) -> Option<Node> {
    let children = match n.get("children").filter(|v| !v.is_null()) {
        None => Vec::new(),
        Some(v) => {
            let arr = v.as_array()?;
            let mut out = Vec::with_capacity(arr.len());
            for c in arr {
                out.push(as_usize(c)?);
            }
            out
        }
    };
    let mesh = match n.get("mesh").filter(|v| !v.is_null()) {
        None => None,
        Some(v) => Some(as_usize(v)?),
    };
    let (t, r, s) = if let Some(matrix) = n.get("matrix").filter(|v| !v.is_null()) {
        let arr = read_fixed_array::<16>(matrix)?;
        // glTF stores matrices column-major; M4 here is row-major.
        let mut m = M4::identity();
        for col in 0..4 {
            for row in 0..4 {
                m.m[row * 4 + col] = arr[col * 4 + row];
            }
        }
        decompose_trs(&m)?
    } else {
        let t = parse_vec3_opt(n.get("translation"), v3(0.0, 0.0, 0.0))?;
        let r = match n.get("rotation").filter(|v| !v.is_null()) {
            None => [0.0, 0.0, 0.0, 1.0],
            Some(v) => read_fixed_array::<4>(v)?,
        };
        let s = parse_vec3_opt(n.get("scale"), v3(1.0, 1.0, 1.0))?;
        (t, r, s)
    };
    Some(Node {
        name: n.get("name").and_then(Value::as_str).unwrap_or("").into(),
        children,
        t,
        r,
        s,
        parent: None,
        mesh,
    })
}

fn f32_json(v: &Value) -> Option<f32> {
    let x = v.as_f64()? as f32;
    x.is_finite().then_some(x)
}

impl Glb {
    pub fn parse(bytes: &[u8], img_loader: impl Fn(&[u8], &str) -> Option<Tex>) -> Option<Glb> {
        if bytes.len() < 12 || &bytes[0..4] != b"glTF" {
            return None;
        }
        let mut off = 12usize;
        let mut json: Option<Value> = None;
        let mut bin: &[u8] = &[];
        while off.checked_add(8)? <= bytes.len() {
            let len =
                u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
                    as usize;
            let kind = bytes.get(off + 4..off + 8)?;
            let data_start = off.checked_add(8)?;
            let data_end = data_start.checked_add(len)?.min(bytes.len());
            let data = bytes.get(data_start..data_end)?;
            if kind == b"JSON" {
                json = serde_json::from_slice(data).ok();
            } else if kind == b"BIN\0" {
                bin = data;
            }
            let pad = (4 - (len % 4)) % 4;
            off = data_start.checked_add(len)?.checked_add(pad)?;
        }
        let j = json?;
        let nodes_json = j.get("nodes")?.as_array()?.clone();
        let mesh_count = j
            .get("meshes")
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0);
        let mut nodes: Vec<Node> = Vec::with_capacity(nodes_json.len());
        for n in &nodes_json {
            let node = parse_node(n)?;
            if let Some(mi) = node.mesh {
                if mi >= mesh_count {
                    return None;
                }
            }
            nodes.push(node);
        }
        let scene_idx = j
            .get("scene")
            .and_then(Value::as_u64)
            .and_then(|x| usize::try_from(x).ok())
            .unwrap_or(0);
        let mut root = 0usize;
        if let Some(scene) = j.get("scenes").and_then(|s| s.get(scene_idx)) {
            if let Some(first) = scene.get("nodes").and_then(|n| n.get(0)) {
                root = as_usize(first)?;
            }
        }
        if !nodes.is_empty() && root >= nodes.len() {
            return None;
        }
        for i in 0..nodes.len() {
            let ch = nodes[i].children.clone();
            for c in ch {
                if c >= nodes.len() || c == i {
                    return None;
                }
                if nodes[c].parent.replace(i).is_some() {
                    return None;
                }
            }
        }
        for i in 0..nodes.len() {
            let mut steps = 0usize;
            let mut cur = nodes[i].parent;
            while let Some(p) = cur {
                if p >= nodes.len() {
                    return None;
                }
                steps += 1;
                if steps > nodes.len() {
                    return None;
                }
                cur = nodes[p].parent;
            }
        }

        let skin = j.get("skins").and_then(|s| s.get(0));
        let skin_joints: Vec<usize> = match skin.and_then(|s| s.get("joints")) {
            None | Some(Value::Null) => Vec::new(),
            Some(v) => {
                let arr = v.as_array()?;
                let mut out = Vec::with_capacity(arr.len());
                for x in arr {
                    let idx = as_usize(x)?;
                    if idx >= nodes.len() {
                        return None;
                    }
                    out.push(idx);
                }
                out
            }
        };
        let mut ibm = vec![M4::identity(); skin_joints.len()];
        if let Some(ib) = skin
            .and_then(|s| s.get("inverseBindMatrices"))
            .and_then(Value::as_u64)
            .and_then(|x| usize::try_from(x).ok())
        {
            let (v, n, nc) = acc_f32(&j, bin, ib)?;
            if nc != 16 {
                return None;
            }
            for i in 0..n.min(skin_joints.len()) {
                let mut m = M4::identity();
                // glTF stores matrices column-major; M4 here is row-major.
                for k in 0..16 {
                    m.m[(k % 4) * 4 + (k / 4)] = v[i * 16 + k];
                }
                ibm[i] = m;
            }
        }

        let mut prims = Vec::new();
        let mut cache: HashMap<usize, Tex> = HashMap::new();
        for mi in 0..mesh_count {
            let prims_json = j
                .get("meshes")?
                .get(mi)?
                .get("primitives")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            for p in prims_json {
                let at = p.get("attributes")?;
                let pos_idx = as_usize(at.get("POSITION")?)?;
                let (pos_f, npos, pos_nc) = acc_f32(&j, bin, pos_idx)?;
                if pos_nc != 3 {
                    return None;
                }
                let pos: Vec<V3> = (0..npos)
                    .map(|i| v3(pos_f[i * 3], pos_f[i * 3 + 1], pos_f[i * 3 + 2]))
                    .collect();
                let nrm: Vec<V3> = match at.get("NORMAL").filter(|v| !v.is_null()) {
                    Some(v) => {
                        let ni = as_usize(v)?;
                        let (nrm_f, nn, nnc) = acc_f32(&j, bin, ni)?;
                        if nnc != 3 {
                            return None;
                        }
                        if nn == npos {
                            (0..npos)
                                .map(|i| {
                                    v3(nrm_f[i * 3], nrm_f[i * 3 + 1], nrm_f[i * 3 + 2]).norm()
                                })
                                .collect()
                        } else {
                            vec![v3(0.0, 1.0, 0.0); npos]
                        }
                    }
                    None => vec![v3(0.0, 1.0, 0.0); npos],
                };
                let uv: Vec<[f32; 2]> = match at.get("TEXCOORD_0").filter(|v| !v.is_null()) {
                    Some(v) => {
                        let ai = as_usize(v)?;
                        let (uv_f, nuv, ncuv) = acc_f32(&j, bin, ai)?;
                        if ncuv != 2 {
                            return None;
                        }
                        if nuv == npos {
                            (0..npos).map(|i| [uv_f[i * 2], uv_f[i * 2 + 1]]).collect()
                        } else {
                            vec![[0.0, 0.0]; npos]
                        }
                    }
                    None => vec![[0.0, 0.0]; npos],
                };
                let vcol: Vec<[f32; 4]> = match at.get("COLOR_0").filter(|v| !v.is_null()) {
                    Some(v) => {
                        let ci = as_usize(v)?;
                        let (cf, nc, ncc) = acc_f32(&j, bin, ci)?;
                        if (ncc == 3 || ncc == 4) && nc == npos {
                            (0..npos)
                                .map(|i| {
                                    let a = if ncc == 4 { cf[i * ncc + 3] } else { 1.0 };
                                    [cf[i * ncc], cf[i * ncc + 1], cf[i * ncc + 2], a]
                                })
                                .collect()
                        } else {
                            Vec::new()
                        }
                    }
                    None => Vec::new(),
                };
                let skin_attrs = match (
                    at.get("JOINTS_0").filter(|v| !v.is_null()),
                    at.get("WEIGHTS_0").filter(|v| !v.is_null()),
                ) {
                    (Some(jv), Some(wv)) => Some((as_usize(jv)?, as_usize(wv)?)),
                    _ => None,
                };
                let (joints_v, weights_v) = if let Some((ji, wi)) = skin_attrs {
                    let (jf, nj, njc) = acc_f32(&j, bin, ji)?;
                    let (wf, nw, nwc) = acc_f32(&j, bin, wi)?;
                    if njc != 4 || nwc != 4 {
                        return None;
                    }
                    let joints_v: Vec<[u16; 4]> = if nj == npos {
                        (0..npos)
                            .map(|i| {
                                [
                                    jf[i * 4] as u16,
                                    jf[i * 4 + 1] as u16,
                                    jf[i * 4 + 2] as u16,
                                    jf[i * 4 + 3] as u16,
                                ]
                            })
                            .collect()
                    } else {
                        vec![[0, 0, 0, 0]; npos]
                    };
                    let weights_v: Vec<[f32; 4]> = if nw == npos {
                        (0..npos)
                            .map(|i| {
                                let w = [wf[i * 4], wf[i * 4 + 1], wf[i * 4 + 2], wf[i * 4 + 3]];
                                let s = (w[0] + w[1] + w[2] + w[3]).max(1e-6);
                                [w[0] / s, w[1] / s, w[2] / s, w[3] / s]
                            })
                            .collect()
                    } else {
                        vec![[1.0, 0.0, 0.0, 0.0]; npos]
                    };
                    (joints_v, weights_v)
                } else {
                    (vec![[0, 0, 0, 0]; npos], vec![[1.0, 0.0, 0.0, 0.0]; npos])
                };
                if !skin_joints.is_empty() {
                    for j4 in &joints_v {
                        for &ji in j4 {
                            if ji as usize >= skin_joints.len() {
                                return None;
                            }
                        }
                    }
                }
                let idx: Vec<u32> = match p.get("indices").filter(|v| !v.is_null()) {
                    Some(v) => {
                        let ii = as_usize(v)?;
                        acc_u32(&j, bin, ii)?
                    }
                    None => (0..npos)
                        .map(|i| u32::try_from(i).ok())
                        .collect::<Option<Vec<_>>>()?,
                };
                if idx.iter().any(|&i| i as usize >= npos) {
                    return None;
                }
                let mat_idx = match p.get("material").filter(|v| !v.is_null()) {
                    None => None,
                    Some(v) => Some(as_usize(v)?),
                };
                let (color, alpha_cut, tex) = if let Some(mi) = mat_idx {
                    let mj = j.get("materials").and_then(|m| m.get(mi))?;
                    let pb = mj.get("pbrMetallicRoughness");
                    let color = match pb
                        .and_then(|x| x.get("baseColorFactor"))
                        .filter(|v| !v.is_null())
                    {
                        Some(v) => {
                            let a = v.as_array()?;
                            if a.len() < 3 {
                                return None;
                            }
                            [f32_json(&a[0])?, f32_json(&a[1])?, f32_json(&a[2])?]
                        }
                        None => [1.0, 1.0, 1.0],
                    };
                    let alpha_cut = if mj.get("alphaMode").and_then(Value::as_str) == Some("MASK") {
                        0.5
                    } else {
                        0.0
                    };
                    let mut tex = None;
                    if let Some(ti) = pb
                        .and_then(|x| x.get("baseColorTexture"))
                        .and_then(|t| t.get("index"))
                        .and_then(Value::as_u64)
                        .and_then(|x| usize::try_from(x).ok())
                    {
                        let src = j
                            .get("textures")
                            .and_then(|t| t.get(ti))
                            .and_then(|t| t.get("source"))
                            .and_then(Value::as_u64)
                            .and_then(|x| usize::try_from(x).ok());
                        if let Some(src) = src {
                            if let Some(t) = cache.get(&src) {
                                tex = Some(t.clone());
                            } else if let Some(bv_i) = j
                                .get("images")
                                .and_then(|im| im.get(src))
                                .and_then(|im| im.get("bufferView"))
                                .and_then(Value::as_u64)
                                .and_then(|x| usize::try_from(x).ok())
                            {
                                if let Some(bv) = j.get("bufferViews").and_then(|bvs| bvs.get(bv_i))
                                {
                                    let o = bv
                                        .get("byteOffset")
                                        .and_then(Value::as_u64)
                                        .and_then(|x| usize::try_from(x).ok())
                                        .unwrap_or(0);
                                    let l = bv
                                        .get("byteLength")
                                        .and_then(Value::as_u64)
                                        .and_then(|x| usize::try_from(x).ok())
                                        .unwrap_or(0);
                                    let end = o.checked_add(l);
                                    if let Some(data) = end.and_then(|e| bin.get(o..e)) {
                                        let mime = j
                                            .get("images")
                                            .and_then(|im| im.get(src))
                                            .and_then(|im| im.get("mimeType"))
                                            .and_then(Value::as_str)
                                            .unwrap_or("image/png");
                                        if let Some(t) = img_loader(data, mime) {
                                            cache.insert(src, t.clone());
                                            tex = Some(t);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    (color, alpha_cut, tex)
                } else {
                    ([1.0, 1.0, 1.0], 0.0, None)
                };
                prims.push(Prim {
                    mesh: mi,
                    pos,
                    nrm,
                    uv,
                    vcol,
                    joints: joints_v,
                    weights: weights_v,
                    idx,
                    tex,
                    color,
                    alpha_cut,
                });
            }
        }

        let mut anims = Vec::new();
        for a in j
            .get("animations")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
        {
            let mut anim = Anim {
                name: a
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                ..Default::default()
            };
            let samplers = a
                .get("samplers")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            for ch in a
                .get("channels")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
            {
                let si = ch
                    .get("sampler")
                    .and_then(Value::as_u64)
                    .and_then(|x| usize::try_from(x).ok())
                    .unwrap_or(0);
                let s = samplers.get(si)?;
                let in_idx = as_usize(s.get("input")?)?;
                let out_idx = as_usize(s.get("output")?)?;
                let (times, n_times, t_ncomp) = acc_f32(&j, bin, in_idx)?;
                if t_ncomp != 1 {
                    return None;
                }
                let (vals, n_vals, stride) = acc_f32(&j, bin, out_idx)?;
                let path = match ch
                    .get("target")
                    .and_then(|t| t.get("path"))
                    .and_then(Value::as_str)
                    .unwrap_or("translation")
                {
                    "rotation" => Path::R,
                    "scale" => Path::S,
                    _ => Path::T,
                };
                let expected = if path == Path::R { 4 } else { 3 };
                if stride != expected || n_times != n_vals {
                    return None;
                }
                let node = ch
                    .get("target")
                    .and_then(|t| t.get("node"))
                    .and_then(Value::as_u64)
                    .and_then(|x| usize::try_from(x).ok())
                    .unwrap_or(0);
                if node >= nodes.len() {
                    return None;
                }
                if let Some(t) = times.last() {
                    anim.duration = anim.duration.max(*t);
                }
                anim.channels.push(Channel {
                    node,
                    path,
                    times,
                    values: vals,
                    stride,
                });
            }
            anims.push(anim);
        }

        // Rest bounds -> height and floor.
        let mut lo = f32::MAX;
        let mut hi = f32::MIN;
        for p in &prims {
            for v in &p.pos {
                lo = lo.min(v.y);
                hi = hi.max(v.y);
            }
        }
        let (height, floor) = if lo <= hi && lo.is_finite() && hi.is_finite() {
            ((hi - lo).abs(), lo)
        } else {
            (0.0, 0.0)
        };
        Some(Glb {
            nodes,
            joints: skin_joints,
            ibm,
            prims,
            anims,
            root,
            height,
            floor,
        })
    }

    /// World matrix of every node at animation time `t`.
    pub fn pose(&self, anim: Option<&Anim>, t: f32) -> Vec<M4> {
        let mut tr: Vec<V3> = self.nodes.iter().map(|n| n.t).collect();
        let mut rot: Vec<[f32; 4]> = self.nodes.iter().map(|n| n.r).collect();
        let mut sc: Vec<V3> = self.nodes.iter().map(|n| n.s).collect();
        if let Some(a) = anim {
            for ch in &a.channels {
                let v = sample_channel(ch, t);
                match ch.path {
                    Path::T => tr[ch.node] = v3(v[0], v[1], v[2]),
                    Path::R => rot[ch.node] = [v[0], v[1], v[2], v[3]],
                    Path::S => sc[ch.node] = v3(v[0], v[1], v[2]),
                }
            }
        }
        let local: Vec<M4> = (0..self.nodes.len())
            .map(|i| M4::trs(tr[i], rot[i], sc[i]))
            .collect();
        let mut world = vec![M4::identity(); self.nodes.len()];
        for (i, slot) in world.iter_mut().enumerate() {
            let mut chain = Vec::new();
            let mut cur = Some(i);
            while let Some(c) = cur {
                chain.push(c);
                cur = self.nodes[c].parent;
            }
            let mut m = M4::identity();
            for c in chain.iter().rev() {
                m = m.mul(&local[*c]);
            }
            *slot = m;
        }
        world
    }

    pub fn skin(&self, anim: Option<&Anim>, t: f32) -> Vec<M4> {
        if self.joints.is_empty() {
            return vec![M4::identity()];
        }
        let world = self.pose(anim, t);
        self.joints
            .iter()
            .enumerate()
            .map(|(k, n)| {
                let w = world.get(*n).copied().unwrap_or_else(M4::identity);
                let ib = self.ibm.get(k).copied().unwrap_or_else(M4::identity);
                w.mul(&ib)
            })
            .collect()
    }

    pub fn anim_by_name(&self, name: &str) -> Option<&Anim> {
        self.anims
            .iter()
            .find(|a| a.name == name)
            .or_else(|| self.anims.first())
    }
}

fn sample_channel(ch: &Channel, t: f32) -> Vec<f32> {
    let s = ch.stride.max(1);
    let n = ch.times.len();
    if n == 0 {
        return vec![0.0; s];
    }
    if t <= ch.times[0] {
        return ch.values[0..s].to_vec();
    }
    if t >= ch.times[n - 1] {
        return ch.values[(n - 1) * s..n * s].to_vec();
    }
    let mut lo = 0usize;
    let mut hi = n - 1;
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if ch.times[mid] <= t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let span = (ch.times[hi] - ch.times[lo]).max(1e-6);
    let f = ((t - ch.times[lo]) / span).clamp(0.0, 1.0);
    let a = &ch.values[lo * s..(lo + 1) * s];
    let b = &ch.values[hi * s..(hi + 1) * s];
    if ch.path == Path::R && s == 4 {
        let q = quat_slerp([a[0], a[1], a[2], a[3]], [b[0], b[1], b[2], b[3]], f);
        return q.to_vec();
    }
    (0..s).map(|k| a[k] + (b[k] - a[k]) * f).collect()
}
