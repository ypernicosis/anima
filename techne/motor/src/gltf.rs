//! glTF 2.0 (.glb) for the studio's engine: nodes, skin, meshes and animation.
//!
//! Only what the engine needs: the binary chunk, accessors, the scene graph,
//! one skin per primitive and the animation channels sampled per frame. Textures
//! are decoded with `image` and kept small (the character is 100 px tall).

use serde_json::Value;
use std::collections::HashMap;

use super::math::{quat_slerp, v3, M4, V3};

#[inline]
fn num(v: &Value) -> f32 {
    v.as_f64().unwrap_or(0.0) as f32
}

#[derive(Clone, Debug)]
pub struct Node {
    pub name: String,
    pub children: Vec<usize>,
    pub t: V3,
    pub r: [f32; 4],
    pub s: V3,
    pub parent: Option<usize>,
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
        self.px[y * self.w + x]
    }
}

#[derive(Clone, Debug)]
pub struct Prim {
    pub pos: Vec<V3>,
    pub nrm: Vec<V3>,
    pub uv: Vec<[f32; 2]>,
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

fn acc_f32(j: &Value, bin: &[u8], idx: usize) -> (Vec<f32>, usize, usize) {
    let a = &j["accessors"][idx];
    let n = a["count"].as_u64().unwrap_or(0) as usize;
    let ncomp = match a["type"].as_str().unwrap_or("SCALAR") {
        "SCALAR" => 1,
        "VEC2" => 2,
        "VEC3" => 3,
        "VEC4" => 4,
        "MAT4" => 16,
        _ => 1,
    };
    let ctype = a["componentType"].as_u64().unwrap_or(5126);
    let mut out = vec![0.0f32; n * ncomp];
    if let Some(bv_i) = a["bufferView"].as_u64() {
        let bv = &j["bufferViews"][bv_i as usize];
        let off = bv["byteOffset"].as_u64().unwrap_or(0) as usize + a["byteOffset"].as_u64().unwrap_or(0) as usize;
        let stride = bv["byteStride"].as_u64().map(|s| s as usize).unwrap_or(ncomp * if ctype == 5126 { 4 } else { 2 });
        for i in 0..n {
            for c in 0..ncomp {
                let p = off + i * stride + c * if ctype == 5126 { 4 } else { 2 };
                out[i * ncomp + c] = if ctype == 5126 {
                    f32::from_le_bytes([bin[p], bin[p + 1], bin[p + 2], bin[p + 3]])
                } else if ctype == 5123 {
                    u16::from_le_bytes([bin[p], bin[p + 1]]) as f32
                } else if ctype == 5121 {
                    bin[p] as f32
                } else {
                    0.0
                };
            }
        }
    }
    (out, n, ncomp)
}

fn acc_u32(j: &Value, bin: &[u8], idx: usize) -> Vec<u32> {
    let a = &j["accessors"][idx];
    let n = a["count"].as_u64().unwrap_or(0) as usize;
    let ctype = a["componentType"].as_u64().unwrap_or(5125);
    let mut out = vec![0u32; n];
    if let Some(bv_i) = a["bufferView"].as_u64() {
        let bv = &j["bufferViews"][bv_i as usize];
        let off = bv["byteOffset"].as_u64().unwrap_or(0) as usize + a["byteOffset"].as_u64().unwrap_or(0) as usize;
        for i in 0..n {
            out[i] = match ctype {
                5125 => {
                    let p = off + i * 4;
                    u32::from_le_bytes([bin[p], bin[p + 1], bin[p + 2], bin[p + 3]])
                }
                5123 => {
                    let p = off + i * 2;
                    u16::from_le_bytes([bin[p], bin[p + 1]]) as u32
                }
                _ => {
                    let p = off + i;
                    bin[p] as u32
                }
            };
        }
    }
    out
}

impl Glb {
    pub fn parse(bytes: &[u8], img_loader: impl Fn(&[u8], &str) -> Option<Tex>) -> Option<Glb> {
        if bytes.len() < 12 || &bytes[0..4] != b"glTF" {
            return None;
        }
        let mut off = 12usize;
        let mut json: Option<Value> = None;
        let mut bin: &[u8] = &[];
        while off + 8 <= bytes.len() {
            let len = u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]]) as usize;
            let kind = &bytes[off + 4..off + 8];
            let data = &bytes[off + 8..(off + 8 + len).min(bytes.len())];
            if kind == b"JSON" {
                json = serde_json::from_slice(data).ok();
            } else if kind == b"BIN\0" {
                bin = data;
            }
            off += 8 + len + ((4 - len % 4) % 4);
        }
        let j = json?;
        let nodes_json = j["nodes"].as_array()?.clone();
        let mut nodes: Vec<Node> = nodes_json
            .iter()
            .map(|n| Node {
                name: n["name"].as_str().unwrap_or("").to_string(),
                children: n["children"].as_array().map(|c| c.iter().filter_map(|x| x.as_u64()).map(|x| x as usize).collect()).unwrap_or_default(),
                t: n["translation"].as_array().map(|a| v3(num(&a[0]), num(&a[1]), num(&a[2]))).unwrap_or(v3(0.0, 0.0, 0.0)),
                r: n["rotation"].as_array().map(|a| [num(&a[0]), num(&a[1]), num(&a[2]), num(&a[3])]).unwrap_or([0.0, 0.0, 0.0, 1.0]),
                s: n["scale"].as_array().map(|a| v3(num(&a[0]), num(&a[1]), num(&a[2]))).unwrap_or(v3(1.0, 1.0, 1.0)),
                parent: None,
            })
            .collect();
        let root = j["scenes"][j["scene"].as_u64().unwrap_or(0) as usize]["nodes"][0].as_u64().unwrap_or(0) as usize;
        if let Some(matrix) = j["nodes"][root]["matrix"].as_array() {
            let mut m = M4::identity();
            for i in 0..16 {
                m.m[i] = num(&matrix[i]);
            }
            // A root with a baked matrix is rare; keep translation/scale only.
            nodes[root].t = v3(m.m[3], m.m[7], m.m[11]);
        }
        for i in 0..nodes.len() {
            let ch = nodes[i].children.clone();
            for c in ch {
                nodes[c].parent = Some(i);
            }
        }

        let skin = &j["skins"][0];
        let joints: Vec<usize> = skin["joints"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64()).map(|x| x as usize).collect()).unwrap_or_default();
        let mut ibm = vec![M4::identity(); joints.len()];
        if let Some(ib) = skin["inverseBindMatrices"].as_u64() {
            let (v, n, _) = acc_f32(&j, bin, ib as usize);
            for i in 0..n.min(joints.len()) {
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
        for mi in 0..j["meshes"].as_array().map(|a| a.len()).unwrap_or(0) {
            for p in j["meshes"][mi]["primitives"].as_array().cloned().unwrap_or_default() {
                let at = &p["attributes"];
                let (pos_f, npos, _) = acc_f32(&j, bin, at["POSITION"].as_u64()? as usize);
                let pos: Vec<V3> = (0..npos).map(|i| v3(pos_f[i * 3], pos_f[i * 3 + 1], pos_f[i * 3 + 2])).collect();
                let (nrm_f, nn, _) = acc_f32(&j, bin, at["NORMAL"].as_u64().unwrap_or(0) as usize);
                let nrm: Vec<V3> = if nn == npos {
                    (0..npos).map(|i| v3(nrm_f[i * 3], nrm_f[i * 3 + 1], nrm_f[i * 3 + 2]).norm()).collect()
                } else {
                    vec![v3(0.0, 1.0, 0.0); npos]
                };
                let (uv_f, nuv, ncuv) = acc_f32(&j, bin, at["TEXCOORD_0"].as_u64().unwrap_or(0) as usize);
                let uv: Vec<[f32; 2]> = if nuv == npos && ncuv >= 2 {
                    (0..npos).map(|i| [uv_f[i * 2], uv_f[i * 2 + 1]]).collect()
                } else {
                    vec![[0.0, 0.0]; npos]
                };
                let (jf, nj, _) = acc_f32(&j, bin, at["JOINTS_0"].as_u64().unwrap_or(0) as usize);
                let (wf, nw, _) = acc_f32(&j, bin, at["WEIGHTS_0"].as_u64().unwrap_or(0) as usize);
                let joints_v: Vec<[u16; 4]> = if nj == npos {
                    (0..npos).map(|i| [jf[i * 4] as u16, jf[i * 4 + 1] as u16, jf[i * 4 + 2] as u16, jf[i * 4 + 3] as u16]).collect()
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
                let idx = acc_u32(&j, bin, p["indices"].as_u64().unwrap_or(0) as usize);
                let mat = p["material"].as_u64().unwrap_or(0) as usize;
                let mj = &j["materials"][mat];
                let pb = &mj["pbrMetallicRoughness"];
                let color = pb["baseColorFactor"]
                    .as_array()
                    .map(|a| [a[0].as_f64().unwrap_or(1.0) as f32, a[1].as_f64().unwrap_or(1.0) as f32, a[2].as_f64().unwrap_or(1.0) as f32])
                    .unwrap_or([1.0, 1.0, 1.0]);
                let alpha_cut = if mj["alphaMode"].as_str() == Some("MASK") { 0.5 } else { 0.0 };
                let mut tex = None;
                if let Some(ti) = pb["baseColorTexture"]["index"].as_u64() {
                    let src = j["textures"][ti as usize]["source"].as_u64().unwrap_or(0) as usize;
                    if let Some(t) = cache.get(&src) {
                        tex = Some(t.clone());
                    } else if let Some(bv_i) = j["images"][src]["bufferView"].as_u64() {
                        let bv = &j["bufferViews"][bv_i as usize];
                        let o = bv["byteOffset"].as_u64().unwrap_or(0) as usize;
                        let l = bv["byteLength"].as_u64().unwrap_or(0) as usize;
                        let mime = j["images"][src]["mimeType"].as_str().unwrap_or("image/png");
                        if let Some(t) = img_loader(&bin[o..(o + l).min(bin.len())], mime) {
                            cache.insert(src, t.clone());
                            tex = Some(t);
                        }
                    }
                }
                prims.push(Prim { pos, nrm, uv, joints: joints_v, weights: weights_v, idx, tex, color, alpha_cut });
            }
        }

        let mut anims = Vec::new();
        for a in j["animations"].as_array().cloned().unwrap_or_default() {
            let mut anim = Anim { name: a["name"].as_str().unwrap_or("").to_string(), ..Default::default() };
            let samplers = a["samplers"].as_array().cloned().unwrap_or_default();
            for ch in a["channels"].as_array().cloned().unwrap_or_default() {
                let si = ch["sampler"].as_u64().unwrap_or(0) as usize;
                let s = &samplers[si];
                let (times, _, _) = acc_f32(&j, bin, s["input"].as_u64()? as usize);
                let (vals, _, stride) = acc_f32(&j, bin, s["output"].as_u64()? as usize);
                let path = match ch["target"]["path"].as_str().unwrap_or("translation") {
                    "rotation" => Path::R,
                    "scale" => Path::S,
                    _ => Path::T,
                };
                if let Some(t) = times.last() {
                    anim.duration = anim.duration.max(*t);
                }
                anim.channels.push(Channel {
                    node: ch["target"]["node"].as_u64().unwrap_or(0) as usize,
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
        Some(Glb { nodes, joints, ibm, prims, anims, root, height: (hi - lo).abs(), floor: lo })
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
        for i in 0..self.nodes.len() {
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
            world[i] = m;
        }
        world
    }

    pub fn skin(&self, anim: Option<&Anim>, t: f32) -> Vec<M4> {
        let world = self.pose(anim, t);
        self.joints
            .iter()
            .enumerate()
            .map(|(k, n)| world[*n].mul(&self.ibm[k]))
            .collect()
    }

    pub fn anim_by_name(&self, name: &str) -> Option<&Anim> {
        self.anims.iter().find(|a| a.name == name).or_else(|| self.anims.first())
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
