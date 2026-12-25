//! glTF 2.0 import and export: `.gltf` (JSON) and `.glb` (binary container).
//!
//! The importer reads what the modeling engine can use today:
//!
//! - **materials** — name, `baseColorFactor` (RGB + alpha), `metallicFactor`,
//!   `roughnessFactor`, `doubleSided` and `emissiveFactor`;
//! - **meshes** — triangle primitives (mode 4), POSITION + optional indices
//!   (u8/u16/u32), per primitive material;
//! - **nodes** — TRS or matrix local transforms, children, skin and the world
//!   transform accumulated down the hierarchy (converted to techne's Euler
//!   degrees, XYZ order);
//! - **animations** — transform channels (translation/rotation/scale) and
//!   morph `weights`, imported as clip actions by `anim3d`;
//! - **skins** — joint list and inverse bind matrices (`skins`), with
//!   `JOINTS_0`/`WEIGHTS_0` per primitive for CPU linear-blend skinning;
//! - **morph targets** — position deltas (`primitives[].targets[].POSITION`).
//!
//! Buffers are resolved in this order: the GLB BIN chunk (when the buffer has
//! no `uri`), `data:` URIs (base64 or percent-encoded), and external files
//! relative to the `.gltf` directory. Textures are ignored, not an error. No
//! external crate is needed: `serde_json` reads the JSON and the binary
//! chunks are decoded by hand.

use super::bmesh::BMesh;
use super::io::write_atomic;
use super::scene::{Id, Main, Object, ObjectKind, Transform};
use base64::Engine as _;
use motor::math::{v3, M4, V3};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

const COMPONENT_BYTE: u64 = 5120;
const COMPONENT_UBYTE: u64 = 5121;
const COMPONENT_SHORT: u64 = 5122;
const COMPONENT_USHORT: u64 = 5123;
const COMPONENT_UINT: u64 = 5125;
const COMPONENT_FLOAT: u64 = 5126;

const GLB_MAGIC: u32 = 0x4654_6C67; // "glTF"
const CHUNK_JSON: u32 = 0x4E4F_534A; // "JSON"
const CHUNK_BIN: u32 = 0x004E_4942; // "BIN\0"
const MODE_TRIANGLES: u64 = 4;
const TARGET_ARRAY_BUFFER: u64 = 34962;
const TARGET_ELEMENT_ARRAY_BUFFER: u64 = 34963;

#[derive(Clone, Debug, PartialEq)]
pub struct GltfMaterial {
    pub name: String,
    pub base_color: [f32; 3],
    pub alpha: f32,
    pub metallic: f32,
    pub roughness: f32,
    pub double_sided: bool,
    pub emissive: [f32; 3],
}

impl Default for GltfMaterial {
    fn default() -> Self {
        GltfMaterial {
            name: String::new(),
            base_color: [1.0, 1.0, 1.0],
            alpha: 1.0,
            metallic: 1.0,
            roughness: 1.0,
            double_sided: false,
            emissive: [0.0, 0.0, 0.0],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GltfPrimitive {
    pub positions: Vec<V3>,
    /// Triangle index list (length divisible by 3) into `positions`.
    pub indices: Vec<u32>,
    pub material: Option<usize>,
    /// `JOINTS_0` per vertex (empty when the primitive is not skinned).
    pub joints: Vec<[u16; 4]>,
    /// `WEIGHTS_0` per vertex, normalized to sum ~1.
    pub weights: Vec<[f32; 4]>,
    /// Morph targets: each target has one position delta per vertex.
    pub morph_targets: Vec<Vec<V3>>,
}

impl GltfPrimitive {
    pub fn triangles(&self) -> impl Iterator<Item = [u32; 3]> + '_ {
        self.indices.chunks_exact(3).map(|c| [c[0], c[1], c[2]])
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GltfMesh {
    pub name: String,
    pub primitives: Vec<GltfPrimitive>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GltfNode {
    pub name: String,
    pub mesh: Option<usize>,
    pub skin: Option<usize>,
    pub children: Vec<usize>,
    /// Local transform as written in the file.
    pub local: Transform,
    /// Transform accumulated from the scene roots down to this node.
    pub world: Transform,
    /// Initial morph target weights (`node.weights`).
    pub weights: Vec<f32>,
}

impl Default for GltfNode {
    fn default() -> Self {
        GltfNode {
            name: String::new(),
            mesh: None,
            skin: None,
            children: Vec::new(),
            local: Transform::default(),
            world: Transform::default(),
            weights: Vec::new(),
        }
    }
}

/// A glTF skin: joints (node indices) and the inverse bind matrix of each
/// joint, stored row-major as `[f32; 16]` (motor `M4` layout).
#[derive(Clone, Debug, PartialEq)]
pub struct GltfSkin {
    pub name: String,
    pub joints: Vec<usize>,
    pub inverse_bind: Vec<[f32; 16]>,
    pub skeleton: Option<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct GltfScene {
    pub generator: String,
    pub materials: Vec<GltfMaterial>,
    pub meshes: Vec<GltfMesh>,
    pub nodes: Vec<GltfNode>,
    /// Skins (`glTF.skins`): joints + inverse bind matrices.
    pub skins: Vec<GltfSkin>,
    /// Animation clips (`glTF.animations`): transforms and morph weights.
    pub animations: Vec<GltfAnimation>,
}

/// One animated property of a node inside a glTF animation clip.
#[derive(Clone, Debug, PartialEq)]
pub struct GltfChannel {
    pub node: usize,
    /// `translation`, `rotation` or `scale`.
    pub path: String,
    pub times: Vec<f32>,
    /// Flat component list: 3 per key for translation/scale, 4 for rotation.
    pub values: Vec<f32>,
    pub components: usize,
    /// STEP keeps the previous key until the next one.
    pub step: bool,
}

/// A named clip. A channel may be missing (the node keeps its rest value).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GltfAnimation {
    pub name: String,
    pub channels: Vec<GltfChannel>,
}

// ── small binary helpers ─────────────────────────────────────────────────

fn read_u32(bytes: &[u8], at: usize) -> Option<u32> {
    bytes
        .get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn component_size(ct: u64) -> Option<usize> {
    match ct {
        COMPONENT_BYTE | COMPONENT_UBYTE => Some(1),
        COMPONENT_SHORT | COMPONENT_USHORT => Some(2),
        COMPONENT_UINT | COMPONENT_FLOAT => Some(4),
        _ => None,
    }
}

fn type_components(t: &str) -> Option<usize> {
    match t {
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

fn decode_data_uri(uri: &str) -> Result<Vec<u8>, String> {
    let rest = uri
        .strip_prefix("data:")
        .ok_or_else(|| "uri não é data:".to_string())?;
    let (meta, data) = rest
        .split_once(',')
        .ok_or_else(|| "data uri sem vírgula".to_string())?;
    if meta.ends_with(";base64") {
        let clean: String = data.chars().filter(|c| !c.is_whitespace()).collect();
        base64::engine::general_purpose::STANDARD
            .decode(clean.as_bytes())
            .or_else(|_| {
                base64::engine::general_purpose::STANDARD_NO_PAD
                    .decode(clean.trim_end_matches('=').as_bytes())
            })
            .map_err(|e| format!("data uri base64 inválido: {e}"))
    } else {
        Ok(percent_encoding::percent_decode_str(data).collect::<Vec<u8>>())
    }
}

fn load_buffers(
    doc: &Value,
    bin: Option<&[u8]>,
    base_dir: Option<&Path>,
) -> Result<Vec<Vec<u8>>, String> {
    let mut out = Vec::new();
    let Some(arr) = doc["buffers"].as_array() else {
        return Ok(out);
    };
    for (i, b) in arr.iter().enumerate() {
        let bytes = match b["uri"].as_str() {
            None => bin
                .ok_or_else(|| format!("buffer {i} sem uri e sem bloco binário (glb)"))?
                .to_vec(),
            Some(uri) if uri.starts_with("data:") => decode_data_uri(uri)?,
            Some(uri) => {
                let dir = base_dir
                    .ok_or_else(|| format!("buffer {i} externo ({uri}) sem diretório base"))?;
                std::fs::read(dir.join(uri)).map_err(|e| format!("buffer {i} ({uri}): {e}"))?
            }
        };
        if let Some(declared) = b["byteLength"].as_u64() {
            if (bytes.len() as u64) < declared {
                return Err(format!(
                    "buffer {i} tem {} bytes, o arquivo declara {declared}",
                    bytes.len()
                ));
            }
        }
        out.push(bytes);
    }
    Ok(out)
}

/// Reads one accessor as a flat `f32` list. Returns `(values, components, component_type)`.
fn read_accessor(
    doc: &Value,
    buffers: &[Vec<u8>],
    index: usize,
) -> Result<(Vec<f32>, usize, u64), String> {
    let acc = doc["accessors"]
        .get(index)
        .ok_or_else(|| format!("acessório {index} não existe"))?;
    let count = acc["count"]
        .as_u64()
        .ok_or_else(|| format!("acessório {index} sem count"))? as usize;
    let ty = acc["type"]
        .as_str()
        .ok_or_else(|| format!("acessório {index} sem type"))?;
    let comps =
        type_components(ty).ok_or_else(|| format!("acessório {index}: tipo {ty} desconhecido"))?;
    let ct = acc["componentType"]
        .as_u64()
        .ok_or_else(|| format!("acessório {index} sem componentType"))?;
    let csize = component_size(ct)
        .ok_or_else(|| format!("acessório {index}: componentType {ct} desconhecido"))?;
    let Some(view_idx) = acc["bufferView"].as_u64() else {
        // sparse / empty accessor: zero-filled per the spec
        return Ok((vec![0.0; count * comps], comps, ct));
    };
    let view = doc["bufferViews"]
        .get(view_idx as usize)
        .ok_or_else(|| format!("bufferView {view_idx} não existe"))?;
    let buf_idx = view["buffer"]
        .as_u64()
        .ok_or_else(|| format!("bufferView {view_idx} sem buffer"))? as usize;
    let buf = buffers
        .get(buf_idx)
        .ok_or_else(|| format!("buffer {buf_idx} não foi carregado"))?;
    let view_off = view["byteOffset"].as_u64().unwrap_or(0) as usize;
    let acc_off = acc["byteOffset"].as_u64().unwrap_or(0) as usize;
    let stride = view["byteStride"]
        .as_u64()
        .map(|s| s as usize)
        .filter(|s| *s > 0)
        .unwrap_or(comps * csize);
    let elem = comps * csize;
    if stride < elem {
        return Err(format!(
            "acessório {index}: byteStride {stride} menor que o elemento ({elem})"
        ));
    }
    let start = view_off + acc_off;
    let need = if count == 0 {
        0
    } else {
        start + (count - 1) * stride + elem
    };
    if need > buf.len() {
        return Err(format!(
            "acessório {index} passa do fim do buffer (precisa {need}, tem {})",
            buf.len()
        ));
    }
    let mut out = Vec::with_capacity(count * comps);
    for i in 0..count {
        let base = start + i * stride;
        for c in 0..comps {
            let o = base + c * csize;
            let v = match ct {
                COMPONENT_FLOAT => f32::from_le_bytes([buf[o], buf[o + 1], buf[o + 2], buf[o + 3]]),
                COMPONENT_UBYTE => buf[o] as f32,
                COMPONENT_BYTE => buf[o] as i8 as f32,
                COMPONENT_USHORT => u16::from_le_bytes([buf[o], buf[o + 1]]) as f32,
                COMPONENT_SHORT => i16::from_le_bytes([buf[o], buf[o + 1]]) as f32,
                COMPONENT_UINT => {
                    u32::from_le_bytes([buf[o], buf[o + 1], buf[o + 2], buf[o + 3]]) as f32
                }
                _ => unreachable!("component_size validated the type"),
            };
            out.push(v);
        }
    }
    Ok((out, comps, ct))
}

// ── transforms ───────────────────────────────────────────────────────────

fn arr_f32(v: &Value, n: usize) -> Option<Vec<f32>> {
    let a = v.as_array()?;
    if a.len() < n {
        return None;
    }
    Some(
        a.iter()
            .take(n)
            .map(|x| x.as_f64().unwrap_or(0.0) as f32)
            .collect(),
    )
}

/// glTF column-major 16-float matrix → `M4`.
fn matrix_from_gltf(m: &[f32]) -> M4 {
    let mut cols = [[0.0f32; 4]; 4];
    for c in 0..4 {
        for r in 0..4 {
            cols[c][r] = m[c * 4 + r];
        }
    }
    cols[3] = [cols[3][0], cols[3][1], cols[3][2], 1.0];
    M4::from_cols(cols)
}

fn local_matrix(node: &Value) -> M4 {
    if let Some(m) = arr_f32(&node["matrix"], 16) {
        return matrix_from_gltf(&m);
    }
    let t = arr_f32(&node["translation"], 3)
        .map(|v| v3(v[0], v[1], v[2]))
        .unwrap_or_default();
    let q = arr_f32(&node["rotation"], 4).unwrap_or_else(|| vec![0.0, 0.0, 0.0, 1.0]);
    let s = arr_f32(&node["scale"], 3)
        .map(|v| v3(v[0], v[1], v[2]))
        .unwrap_or_else(|| v3(1.0, 1.0, 1.0));
    M4::trs(t, [q[0], q[1], q[2], q[3]], s)
}

/// Decomposes a world matrix into techne's `Transform` (translation, Euler
/// XYZ in degrees with `R = Rz·Ry·Rx`, scale). Shears are not represented.
pub fn transform_from_matrix(m: &M4) -> Transform {
    let t = v3(m.m[3], m.m[7], m.m[11]);
    let sx = (m.m[0] * m.m[0] + m.m[4] * m.m[4] + m.m[8] * m.m[8]).sqrt();
    let sy = (m.m[1] * m.m[1] + m.m[5] * m.m[5] + m.m[9] * m.m[9]).sqrt();
    let sz = (m.m[2] * m.m[2] + m.m[6] * m.m[6] + m.m[10] * m.m[10]).sqrt();
    let sx = if sx > 1e-9 { sx } else { 1.0 };
    let sy = if sy > 1e-9 { sy } else { 1.0 };
    let sz = if sz > 1e-9 { sz } else { 1.0 };
    // rotation rows divided by the column scales (R = [c0/sx, c1/sy, c2/sz])
    let r00 = m.m[0] / sx;
    let r10 = m.m[4] / sx;
    let r20 = m.m[8] / sx;
    let r11 = m.m[5] / sy;
    let r21 = m.m[9] / sy;
    let r12 = m.m[6] / sz;
    let r22 = m.m[10] / sz;
    let sin_y = (-r20).clamp(-1.0, 1.0);
    let ry = sin_y.asin();
    let (rx, rz) = if sin_y.abs() < 0.999_999 {
        (r21.atan2(r22), r10.atan2(r00))
    } else {
        ((-r12).atan2(r11), 0.0)
    };
    Transform {
        location: t,
        rotation: v3(rx.to_degrees(), ry.to_degrees(), rz.to_degrees()),
        scale: v3(sx, sy, sz),
    }
}

// ── JSON document → GltfScene ────────────────────────────────────────────

fn parse_materials(doc: &Value) -> Vec<GltfMaterial> {
    let mut out = Vec::new();
    let Some(arr) = doc["materials"].as_array() else {
        return out;
    };
    for (i, m) in arr.iter().enumerate() {
        let pbr = &m["pbrMetallicRoughness"];
        let bcf = arr_f32(&pbr["baseColorFactor"], 4).unwrap_or_else(|| vec![1.0, 1.0, 1.0, 1.0]);
        let emissive = arr_f32(&m["emissiveFactor"], 3)
            .map(|v| [v[0], v[1], v[2]])
            .unwrap_or([0.0, 0.0, 0.0]);
        out.push(GltfMaterial {
            name: m["name"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| format!("material {i}")),
            base_color: [bcf[0], bcf[1], bcf[2]],
            alpha: bcf[3],
            metallic: pbr["metallicFactor"]
                .as_f64()
                .map(|x| x as f32)
                .unwrap_or(1.0),
            roughness: pbr["roughnessFactor"]
                .as_f64()
                .map(|x| x as f32)
                .unwrap_or(1.0),
            double_sided: m["doubleSided"].as_bool().unwrap_or(false),
            emissive,
        });
    }
    out
}

fn parse_meshes(
    doc: &Value,
    buffers: &[Vec<u8>],
    material_count: usize,
) -> Result<Vec<GltfMesh>, String> {
    let mut out = Vec::new();
    let Some(arr) = doc["meshes"].as_array() else {
        return Ok(out);
    };
    for (mi, m) in arr.iter().enumerate() {
        let mut mesh = GltfMesh {
            name: m["name"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| format!("malha {mi}")),
            primitives: Vec::new(),
        };
        let Some(prims) = m["primitives"].as_array() else {
            out.push(mesh);
            continue;
        };
        for (pi, p) in prims.iter().enumerate() {
            let mode = p["mode"].as_u64().unwrap_or(MODE_TRIANGLES);
            if mode != MODE_TRIANGLES {
                // points / lines / strips are not representable as faces here
                continue;
            }
            let Some(pos_idx) = p["attributes"]["POSITION"].as_u64() else {
                return Err(format!("malha {mi} primitiva {pi} sem POSITION"));
            };
            let (pos_flat, comps, ct) = read_accessor(doc, buffers, pos_idx as usize)?;
            if comps != 3 || ct != COMPONENT_FLOAT {
                return Err(format!(
                    "malha {mi} primitiva {pi}: POSITION deve ser VEC3 float"
                ));
            }
            let positions: Vec<V3> = pos_flat
                .chunks_exact(3)
                .map(|c| v3(c[0], c[1], c[2]))
                .collect();
            let indices: Vec<u32> = match p["indices"].as_u64() {
                Some(ii) => {
                    let (idx_flat, ic, ict) = read_accessor(doc, buffers, ii as usize)?;
                    if ic != 1
                        || !matches!(ict, COMPONENT_UBYTE | COMPONENT_USHORT | COMPONENT_UINT)
                    {
                        return Err(format!(
                            "malha {mi} primitiva {pi}: índices devem ser escalares sem sinal"
                        ));
                    }
                    idx_flat.iter().map(|x| *x as u32).collect()
                }
                None => (0..positions.len() as u32).collect(),
            };
            for &i in &indices {
                if i as usize >= positions.len() {
                    return Err(format!(
                        "malha {mi} primitiva {pi}: índice {i} fora da lista de {} vértices",
                        positions.len()
                    ));
                }
            }
            let n = indices.len() / 3 * 3;
            let material = p["material"]
                .as_u64()
                .map(|x| x as usize)
                .filter(|x| *x < material_count);
            // JOINTS_0 / WEIGHTS_0 (optional)
            let vertex_count = positions.len();
            let mut joints: Vec<[u16; 4]> = Vec::new();
            let mut weights: Vec<[f32; 4]> = Vec::new();
            if let (Some(ji), Some(wi)) = (
                p["attributes"]["JOINTS_0"].as_u64(),
                p["attributes"]["WEIGHTS_0"].as_u64(),
            ) {
                if let (Ok((jf, jc, _)), Ok((wf, wc, _))) = (
                    read_accessor(doc, buffers, ji as usize),
                    read_accessor(doc, buffers, wi as usize),
                ) {
                    if jc == 4 && wc == 4 && jf.len() == vertex_count * 4 && wf.len() == vertex_count * 4 {
                        let wct = doc["accessors"]
                            .get(wi as usize)
                            .and_then(|a| a["componentType"].as_u64())
                            .unwrap_or(COMPONENT_FLOAT);
                        let wdiv = match wct {
                            COMPONENT_UBYTE => 255.0,
                            COMPONENT_USHORT => 65535.0,
                            _ => 1.0,
                        };
                        for i in 0..vertex_count {
                            let mut j4 = [0u16; 4];
                            for c in 0..4 {
                                j4[c] = jf[i * 4 + c].round().clamp(0.0, 65535.0) as u16;
                            }
                            let mut w4 = [0.0f32; 4];
                            let mut sum = 0.0f32;
                            for c in 0..4 {
                                w4[c] = (wf[i * 4 + c] / wdiv).max(0.0);
                                sum += w4[c];
                            }
                            if sum > 1e-6 {
                                for c in 0..4 {
                                    w4[c] /= sum;
                                }
                            } else {
                                w4 = [1.0, 0.0, 0.0, 0.0];
                            }
                            joints.push(j4);
                            weights.push(w4);
                        }
                    }
                }
            }
            // morph targets (position deltas only)
            let mut morph_targets: Vec<Vec<V3>> = Vec::new();
            if let Some(targets) = p["targets"].as_array() {
                for t in targets {
                    let Some(pos_idx) = t["POSITION"].as_u64() else {
                        morph_targets.push(vec![V3::default(); vertex_count]);
                        continue;
                    };
                    let Ok((flat, comps, ct)) = read_accessor(doc, buffers, pos_idx as usize) else {
                        morph_targets.push(vec![V3::default(); vertex_count]);
                        continue;
                    };
                    if comps != 3 || ct != COMPONENT_FLOAT || flat.len() < vertex_count * 3 {
                        morph_targets.push(vec![V3::default(); vertex_count]);
                        continue;
                    }
                    morph_targets.push(
                        flat[..vertex_count * 3]
                            .chunks_exact(3)
                            .map(|c| v3(c[0], c[1], c[2]))
                            .collect(),
                    );
                }
            }
            mesh.primitives.push(GltfPrimitive {
                positions,
                indices: indices[..n].to_vec(),
                material,
                joints,
                weights,
                morph_targets,
            });
        }
        out.push(mesh);
    }
    Ok(out)
}

fn parse_nodes(doc: &Value) -> Vec<GltfNode> {
    let Some(arr) = doc["nodes"].as_array() else {
        return Vec::new();
    };
    let mut nodes: Vec<GltfNode> = arr
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let children: Vec<usize> = n["children"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_u64().map(|v| v as usize))
                        .filter(|c| *c < arr.len())
                        .collect()
                })
                .unwrap_or_default();
            let local = transform_from_matrix(&local_matrix(n));
            GltfNode {
                name: n["name"]
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("nó {i}")),
                mesh: n["mesh"].as_u64().map(|x| x as usize),
                skin: n["skin"].as_u64().map(|x| x as usize),
                children,
                local: local.clone(),
                world: local,
                weights: n["weights"]
                    .as_array()
                    .map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect())
                    .unwrap_or_default(),
            }
        })
        .collect();
    // world transforms: walk from the scene roots (or from parentless nodes)
    let mut roots: Vec<usize> = Vec::new();
    let scenes = doc["scenes"].as_array();
    if let Some(scene) = scenes.and_then(|s| s.get(doc["scene"].as_u64().unwrap_or(0) as usize)) {
        if let Some(list) = scene["nodes"].as_array() {
            roots.extend(
                list.iter()
                    .filter_map(|x| x.as_u64().map(|v| v as usize))
                    .filter(|r| *r < nodes.len()),
            );
        }
    }
    if roots.is_empty() {
        let mut is_child = vec![false; nodes.len()];
        for n in arr {
            if let Some(list) = n["children"].as_array() {
                for c in list.iter().filter_map(|x| x.as_u64().map(|v| v as usize)) {
                    if c < is_child.len() {
                        is_child[c] = true;
                    }
                }
            }
        }
        roots = (0..nodes.len()).filter(|i| !is_child[*i]).collect();
    }
    let mut seen = vec![false; nodes.len()];
    let mut stack: Vec<(usize, M4)> = roots.iter().map(|r| (*r, local_matrix(&arr[*r]))).collect();
    while let Some((i, world)) = stack.pop() {
        if seen[i] {
            continue;
        }
        seen[i] = true;
        nodes[i].world = transform_from_matrix(&world);
        for &c in &nodes[i].children {
            stack.push((c, world.mul(&local_matrix(&arr[c]))));
        }
    }
    nodes
}

fn parse_skins(doc: &Value, buffers: &[Vec<u8>]) -> Vec<GltfSkin> {
    let mut out = Vec::new();
    let Some(arr) = doc["skins"].as_array() else { return out };
    for (si, sk) in arr.iter().enumerate() {
        let name = sk["name"]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| format!("skin {si}"));
        let joints: Vec<usize> = sk["joints"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_u64().map(|v| v as usize))
                    .collect()
            })
            .unwrap_or_default();
        let mut inverse_bind: Vec<[f32; 16]> = Vec::new();
        if let Some(ibm) = sk["inverseBindMatrices"].as_u64() {
            if let Ok((flat, comps, _)) = read_accessor(doc, buffers, ibm as usize) {
                if comps == 16 {
                    for chunk in flat.chunks_exact(16) {
                        // accessor stores 16 floats per matrix; glTF matrices
                        // are column-major, motor M4 is row-major.
                        let cols = [
                            [chunk[0], chunk[1], chunk[2], chunk[3]],
                            [chunk[4], chunk[5], chunk[6], chunk[7]],
                            [chunk[8], chunk[9], chunk[10], chunk[11]],
                            [chunk[12], chunk[13], chunk[14], chunk[15]],
                        ];
                        let m = M4::from_cols(cols);
                        inverse_bind.push(m.m);
                    }
                }
            }
        }
        while inverse_bind.len() < joints.len() {
            inverse_bind.push(M4::identity().m);
        }
        inverse_bind.truncate(joints.len());
        out.push(GltfSkin {
            name,
            joints,
            inverse_bind,
            skeleton: sk["skeleton"].as_u64().map(|x| x as usize),
        });
    }
    out
}

fn parse_animations(doc: &Value, buffers: &[Vec<u8>]) -> Vec<GltfAnimation> {
    let mut out = Vec::new();
    let Some(arr) = doc["animations"].as_array() else { return out };
    for (ai, anim) in arr.iter().enumerate() {
        let name = anim["name"]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| format!("animação {}", ai + 1));
        let Some(samplers) = anim["samplers"].as_array() else { continue };
        let Some(channels) = anim["channels"].as_array() else { continue };
        let mut clip = GltfAnimation { name, channels: Vec::new() };
        for ch in channels {
            let path = ch["target"]["path"].as_str().unwrap_or("").to_string();
            if !matches!(path.as_str(), "translation" | "rotation" | "scale" | "weights") {
                continue;
            }
            let Some(node) = ch["target"]["node"].as_u64() else { continue };
            let Some(si) = ch["sampler"].as_u64().and_then(|i| samplers.get(i as usize)) else { continue };
            let (Some(input), Some(output)) = (si["input"].as_u64(), si["output"].as_u64()) else { continue };
            let Ok((times, _, _)) = read_accessor(doc, buffers, input as usize) else { continue };
            let Ok((raw, comps, _)) = read_accessor(doc, buffers, output as usize) else { continue };
            let interp = si["interpolation"].as_str().unwrap_or("LINEAR");
            let cubic = interp == "CUBICSPLINE";
            if path == "weights" {
                // SCALAR accessor with times.len() * target_count values; a
                // CUBICSPLINE accessor repeats that triple per key.
                let n = times.len();
                if n == 0 {
                    continue;
                }
                let per_key = raw.len() / if cubic { n * 3 } else { n };
                if per_key == 0 || raw.len() < per_key * n * if cubic { 3 } else { 1 } {
                    continue;
                }
                let mut values = Vec::with_capacity(per_key * n);
                for k in 0..n {
                    let base = if cubic { (k * 3 + 1) * per_key } else { k * per_key };
                    values.extend_from_slice(&raw[base..base + per_key]);
                }
                clip.channels.push(GltfChannel {
                    node: node as usize,
                    path,
                    times: times.clone(),
                    values,
                    components: per_key,
                    step: interp == "STEP",
                });
                continue;
            }
            let want = if path == "rotation" { 4 } else { 3 };
            if comps != want {
                continue;
            }
            // CUBICSPLINE stores [in_tangent, value, out_tangent] per key;
            // this importer keeps the key value (a linear clip at the keys).
            let values: Vec<f32> = if cubic {
                raw.chunks(comps * 3)
                    .flat_map(|chunk| chunk.get(comps..comps * 2).unwrap_or(&[]).iter().copied())
                    .collect()
            } else {
                raw
            };
            let keys = values.len() / comps;
            let n = times.len().min(keys);
            if n == 0 {
                continue;
            }
            clip.channels.push(GltfChannel {
                node: node as usize,
                path,
                times: times[..n].to_vec(),
                values: values[..n * comps].to_vec(),
                components: comps,
                step: interp == "STEP",
            });
        }
        if !clip.channels.is_empty() {
            out.push(clip);
        }
    }
    out
}

fn parse_document(doc: &Value, buffers: Vec<Vec<u8>>) -> Result<GltfScene, String> {
    let materials = parse_materials(doc);
    let meshes = parse_meshes(doc, &buffers, materials.len())?;
    let nodes = parse_nodes(doc);
    let skins = parse_skins(doc, &buffers);
    let animations = parse_animations(doc, &buffers);
    Ok(GltfScene {
        generator: doc["asset"]["generator"].as_str().unwrap_or("").to_string(),
        materials,
        meshes,
        nodes,
        skins,
        animations,
    })
}

fn quat_normalize(q: [f32; 4]) -> [f32; 4] {
    let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if l > 1e-12 { [q[0] / l, q[1] / l, q[2] / l, q[3] / l] } else { [0.0, 0.0, 0.0, 1.0] }
}

fn quat_slerp(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let a = quat_normalize(a);
    let mut b = quat_normalize(b);
    let mut dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    if dot < 0.0 {
        dot = -dot;
        b = [-b[0], -b[1], -b[2], -b[3]];
    }
    if dot > 0.9995 {
        return quat_normalize([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t]);
    }
    let theta0 = dot.clamp(-1.0, 1.0).acos();
    let theta = theta0 * t;
    let sin0 = theta0.sin();
    let s0 = (theta0 - theta).sin() / sin0;
    let s1 = theta.sin() / sin0;
    [a[0] * s0 + b[0] * s1, a[1] * s0 + b[1] * s1, a[2] * s0 + b[2] * s1, a[3] * s0 + b[3] * s1]
}

fn channel_at(ch: &GltfChannel, time: f32) -> Vec<f32> {
    let n = ch.times.len().min(ch.values.len() / ch.components.max(1));
    if n == 0 {
        return vec![0.0; ch.components];
    }
    let slice = |i: usize| -> &[f32] { &ch.values[i * ch.components..(i + 1) * ch.components] };
    if time <= ch.times[0] {
        return slice(0).to_vec();
    }
    if time >= ch.times[n - 1] {
        return slice(n - 1).to_vec();
    }
    let mut i = 0;
    while i + 1 < n && ch.times[i + 1] <= time {
        i += 1;
    }
    let a = slice(i);
    let b = slice(i + 1);
    if ch.step {
        return a.to_vec();
    }
    let span = (ch.times[i + 1] - ch.times[i]).max(1e-6);
    let t = ((time - ch.times[i]) / span).clamp(0.0, 1.0);
    if ch.path == "rotation" && ch.components == 4 {
        let q = quat_slerp([a[0], a[1], a[2], a[3]], [b[0], b[1], b[2], b[3]], t);
        return q.to_vec();
    }
    a.iter().zip(b.iter()).map(|(x, y)| x + (y - x) * t).collect()
}

/// The clip's channels baked into one `AnimTrack` per node, starting from the
/// node's rest transform (local TRS). Sorted by node index.
pub fn animation_tracks(scene: &GltfScene, anim_index: usize) -> Vec<(usize, crate::model::AnimTrack)> {
    use crate::model::anim::{AnimTrack, Interp, Keyframe};
    use crate::model::scene::Transform;
    use std::collections::BTreeMap;
    let Some(anim) = scene.animations.get(anim_index) else { return Vec::new() };
    let mut by_node: BTreeMap<usize, Vec<&GltfChannel>> = BTreeMap::new();
    for ch in &anim.channels {
        if ch.path == "weights" {
            continue;
        }
        if ch.node < scene.nodes.len() && ch.times.len() >= 1 {
            by_node.entry(ch.node).or_default().push(ch);
        }
    }
    let mut out = Vec::new();
    for (node, channels) in by_node {
        let mut times: Vec<f32> = channels.iter().flat_map(|c| c.times.iter().copied()).collect();
        times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        times.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
        let base = scene.nodes[node].local.clone();
        let mut track = AnimTrack::new();
        for t in times {
            let mut tf: Transform = base.clone();
            for ch in &channels {
                let v = channel_at(ch, t);
                match ch.path.as_str() {
                    "translation" if v.len() >= 3 => tf.location = v3(v[0], v[1], v[2]),
                    "scale" if v.len() >= 3 => tf.scale = v3(v[0], v[1], v[2]),
                    "rotation" if v.len() >= 4 => {
                        let m = M4::trs(v3(0.0, 0.0, 0.0), [v[0], v[1], v[2], v[3]], v3(1.0, 1.0, 1.0));
                        tf.rotation = transform_from_matrix(&m).rotation;
                    }
                    _ => {}
                }
            }
            let interp = if channels.iter().all(|c| c.step) { Interp::Constant } else { Interp::Linear };
            track.insert(Keyframe::from_transform(t, &tf, interp));
        }
        out.push((node, track));
    }
    out
}

/// The clip's morph `weights` channels baked into scalar `Track<f32>` per
/// target, grouped by node index. Used by `anim3d` for shape-key animation.
pub fn morph_tracks(scene: &GltfScene, anim_index: usize) -> Vec<(usize, Vec<crate::anim::Track<f32>>)> {
    use crate::anim::{Interp as TInterp, Track, TrackKey};
    use std::collections::BTreeMap;
    let Some(anim) = scene.animations.get(anim_index) else { return Vec::new() };
    let mut by_node: BTreeMap<usize, Vec<&GltfChannel>> = BTreeMap::new();
    for ch in &anim.channels {
        if ch.path == "weights" && ch.node < scene.nodes.len() && !ch.times.is_empty() {
            by_node.entry(ch.node).or_default().push(ch);
        }
    }
    let mut out = Vec::new();
    for (node, channels) in by_node {
        let mut times: Vec<f32> = channels.iter().flat_map(|c| c.times.iter().copied()).collect();
        times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        times.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
        let n_targets = channels.iter().map(|c| c.components).max().unwrap_or(0);
        if n_targets == 0 {
            continue;
        }
        let mut tracks: Vec<Track<f32>> = (0..n_targets).map(|_| Track::new()).collect();
        for t in times {
            for ch in &channels {
                let v = channel_at(ch, t);
                for i in 0..n_targets {
                    let val = v.get(i).copied().unwrap_or(0.0);
                    let interp = if ch.step { TInterp::Constant } else { TInterp::Linear };
                    tracks[i].insert(TrackKey::new(t, val, interp));
                }
            }
        }
        out.push((node, tracks));
    }
    out
}

/// Parses a `.gltf` JSON document. External buffers are read from `base_dir`.
pub fn parse_gltf(text: &str, base_dir: Option<&Path>) -> Result<GltfScene, String> {
    let doc: Value = serde_json::from_str(text).map_err(|e| format!("gltf inválido: {e}"))?;
    if let Some(v) = doc["asset"]["version"].as_str() {
        if !v.starts_with('2') {
            return Err(format!("glTF versão {v} não suportada (só 2.x)"));
        }
    } else if doc["asset"].is_null() {
        return Err("gltf sem bloco asset".into());
    }
    let buffers = load_buffers(&doc, None, base_dir)?;
    parse_document(&doc, buffers)
}

/// Parses a `.glb` binary container: 12-byte header, JSON chunk and optional
/// BIN chunk.
pub fn parse_glb(bytes: &[u8], base_dir: Option<&Path>) -> Result<GltfScene, String> {
    if bytes.len() < 12 {
        return Err("glb truncado: menos de 12 bytes".into());
    }
    let magic = read_u32(bytes, 0).unwrap();
    if magic != GLB_MAGIC {
        return Err("não é um glb (magic inválido)".into());
    }
    let version = read_u32(bytes, 4).unwrap();
    if version != 2 {
        return Err(format!("glb versão {version} não suportada (só 2)"));
    }
    let total = read_u32(bytes, 8).unwrap() as usize;
    if total > bytes.len() {
        return Err(format!(
            "glb truncado: declara {total} bytes, tem {}",
            bytes.len()
        ));
    }
    let mut off = 12usize;
    let mut json_bytes: Option<&[u8]> = None;
    let mut bin: Option<&[u8]> = None;
    while off + 8 <= total {
        let len = read_u32(bytes, off).unwrap() as usize;
        let ty = read_u32(bytes, off + 4).unwrap();
        let start = off + 8;
        let end = start
            .checked_add(len)
            .ok_or_else(|| "glb: chunk com tamanho estourado".to_string())?;
        if end > total {
            return Err("glb truncado: chunk passa do fim do arquivo".into());
        }
        let data = &bytes[start..end];
        match ty {
            CHUNK_JSON if json_bytes.is_none() => json_bytes = Some(data),
            CHUNK_BIN if bin.is_none() => bin = Some(data),
            _ => {} // unknown chunks are skipped per spec
        }
        off = end;
    }
    let json_bytes = json_bytes.ok_or_else(|| "glb sem chunk JSON".to_string())?;
    let text = std::str::from_utf8(json_bytes)
        .map_err(|e| format!("glb: chunk JSON não é utf-8: {e}"))?
        .trim_end_matches(|c: char| c == '\0' || c == ' ')
        .to_string();
    let doc: Value = serde_json::from_str(&text).map_err(|e| format!("glb: JSON inválido: {e}"))?;
    if doc["asset"]["version"]
        .as_str()
        .is_none_or(|v| !v.starts_with('2'))
    {
        return Err("glb: glTF versão diferente de 2.x".into());
    }
    let buffers = load_buffers(&doc, bin, base_dir)?;
    parse_document(&doc, buffers)
}

/// Detects the container by its magic (`glTF` for `.glb`, JSON otherwise).
pub fn parse_bytes(bytes: &[u8], base_dir: Option<&Path>) -> Result<GltfScene, String> {
    if bytes.len() >= 4 && read_u32(bytes, 0) == Some(GLB_MAGIC) {
        parse_glb(bytes, base_dir)
    } else {
        let text =
            std::str::from_utf8(bytes).map_err(|e| format!("gltf: arquivo não é utf-8: {e}"))?;
        parse_gltf(text, base_dir)
    }
}

/// One mesh node imported into `Main` (the node index in the glTF scene and
/// the data-block id created).
#[derive(Clone, Debug, PartialEq)]
pub struct ImportedNode {
    pub node: usize,
    pub id: Id,
    pub name: String,
}

/// Adds every imported mesh node to `main` as an object and returns the
/// node/id/name mapping (used by `anim3d` to attach skins and morph targets).
pub fn import_scene_rich(main: &mut Main, scene: &GltfScene) -> Vec<ImportedNode> {
    // glTF materials become techne materials (one data-block each)
    let mut gltf_mats: Vec<Id> = Vec::new();
    for m in &scene.materials {
        let id = main.add_material(m.name.clone(), m.base_color);
        if let Some(slot) = main.materials.iter_mut().find(|x| x.id == id) {
            slot.metallic = m.metallic.clamp(0.0, 1.0);
            slot.roughness = m.roughness.clamp(0.0, 1.0);
        }
        gltf_mats.push(id);
    }
    let fallback = main.default_material();
    let mut ids: Vec<ImportedNode> = Vec::new();
    for (node_idx, node) in scene.nodes.iter().enumerate() {
        let Some(mi) = node.mesh else { continue };
        let Some(mesh) = scene.meshes.get(mi) else {
            continue;
        };
        let mut verts: Vec<V3> = Vec::new();
        let mut faces: Vec<Vec<u32>> = Vec::new();
        let mut face_mats: Vec<u16> = Vec::new();
        let mut slots: Vec<Id> = Vec::new();
        for prim in mesh.primitives.iter() {
            if prim.indices.len() < 3 || prim.positions.is_empty() {
                continue;
            }
            let base = verts.len() as u32;
            verts.extend(prim.positions.iter().copied());
            let slot = slots.len() as u16;
            slots.push(
                prim.material
                    .and_then(|m| gltf_mats.get(m).copied())
                    .unwrap_or(fallback),
            );
            for tri in prim.triangles() {
                faces.push(vec![base + tri[0], base + tri[1], base + tri[2]]);
                face_mats.push(slot);
            }
        }
        if faces.is_empty() {
            continue;
        }
        if slots.is_empty() {
            slots.push(fallback);
        }
        let bm = BMesh::from_parts(verts, faces, Some(face_mats));
        let name = if node.name.is_empty() {
            mesh.name.clone()
        } else {
            node.name.clone()
        };
        let mut mats = slots;
        if mats.is_empty() {
            mats.push(fallback);
        }
        let id = main.add_mesh_object_with_materials(name.clone(), bm, mats);
        if let Some(o) = main.object_mut(id) {
            o.kind = ObjectKind::Mesh;
            o.transform = node.world.clone();
        }
        ids.push(ImportedNode { node: node_idx, id, name });
    }
    if let Some(last) = ids.last() {
        main.select_only(last.id);
    }
    main.touch_geometry();
    ids
}

/// Adds every imported mesh node to `main` as an object (one merged BMesh per
/// node, one material slot per primitive) with its world transform. Returns
/// the new object ids; the caller pushes undo and marks the document dirty.
pub fn import_scene(main: &mut Main, scene: &GltfScene) -> Vec<Id> {
    import_scene_rich(main, scene).into_iter().map(|n| n.id).collect()
}

/// Reads a `.gltf` or `.glb` file and imports its meshes and materials.
pub fn import_file(main: &mut Main, path: &Path) -> Result<Vec<Id>, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let scene = parse_bytes(&bytes, path.parent())?;
    let ids = import_scene(main, &scene);
    if ids.is_empty() {
        return Err("o arquivo glTF não tem malhas triangulares para importar".into());
    }
    Ok(ids)
}

// ── GLB 2.0 export ───────────────────────────────────────────────────────

fn quat_mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let (ax, ay, az, aw) = (a[0], a[1], a[2], a[3]);
    let (bx, by, bz, bw) = (b[0], b[1], b[2], b[3]);
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

/// Converts techne's Euler XYZ degrees (`R = Rz·Ry·Rx`) to a glTF quaternion
/// `[x, y, z, w]`.
fn quat_from_euler_xyz_deg(rotation: V3) -> [f32; 4] {
    let half = |deg: f32| (deg.to_radians() * 0.5).sin_cos();
    let (sx, cx) = half(rotation.x);
    let (sy, cy) = half(rotation.y);
    let (sz, cz) = half(rotation.z);
    let qx = [sx, 0.0, 0.0, cx];
    let qy = [0.0, sy, 0.0, cy];
    let qz = [0.0, 0.0, sz, cz];
    let q = quat_mul(quat_mul(qz, qy), qx);
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if len > 1e-12 {
        [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

struct GlbBin {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl GlbBin {
    fn new() -> GlbBin {
        GlbBin {
            bytes: Vec::new(),
            views: Vec::new(),
            accessors: Vec::new(),
        }
    }

    fn add_view(&mut self, data: &[u8], target: Option<u64>) -> usize {
        while self.bytes.len() % 4 != 0 {
            self.bytes.push(0);
        }
        let offset = self.bytes.len();
        self.bytes.extend_from_slice(data);
        let mut view = serde_json::Map::new();
        view.insert("buffer".into(), json!(0));
        view.insert("byteOffset".into(), json!(offset));
        view.insert("byteLength".into(), json!(data.len()));
        if let Some(target) = target {
            view.insert("target".into(), json!(target));
        }
        self.views.push(Value::Object(view));
        self.views.len() - 1
    }

    fn add_accessor(
        &mut self,
        view: usize,
        component_type: u64,
        count: usize,
        ty: &str,
        min: Option<&[f32]>,
        max: Option<&[f32]>,
    ) -> usize {
        let mut acc = serde_json::Map::new();
        acc.insert("bufferView".into(), json!(view));
        acc.insert("componentType".into(), json!(component_type));
        acc.insert("count".into(), json!(count));
        acc.insert("type".into(), json!(ty));
        if let (Some(lo), Some(hi)) = (min, max) {
            acc.insert("min".into(), json!(lo));
            acc.insert("max".into(), json!(hi));
        }
        self.accessors.push(Value::Object(acc));
        self.accessors.len() - 1
    }
}

fn encode_indices(indices: &[u32], vertex_count: usize) -> (u64, Vec<u8>) {
    if vertex_count <= u16::MAX as usize + 1 {
        let mut bytes = Vec::with_capacity(indices.len() * 2);
        for &i in indices {
            bytes.extend_from_slice(&(i as u16).to_le_bytes());
        }
        (COMPONENT_USHORT, bytes)
    } else {
        let mut bytes = Vec::with_capacity(indices.len() * 4);
        for &i in indices {
            bytes.extend_from_slice(&i.to_le_bytes());
        }
        (COMPONENT_UINT, bytes)
    }
}

fn gltf_material_json(name: &str, color: [f32; 3], metallic: f32, roughness: f32) -> Value {
    json!({
        "name": name,
        "pbrMetallicRoughness": {
            "baseColorFactor": [
                color[0].clamp(0.0, 1.0),
                color[1].clamp(0.0, 1.0),
                color[2].clamp(0.0, 1.0),
                1.0
            ],
            "metallicFactor": metallic.clamp(0.0, 1.0),
            "roughnessFactor": roughness.clamp(0.0, 1.0)
        }
    })
}

fn ensure_material_index(
    main: &Main,
    material_id: Option<Id>,
    material_map: &mut HashMap<Id, usize>,
    materials: &mut Vec<Value>,
    default_material: &mut Option<usize>,
) -> usize {
    if let Some(id) = material_id {
        if let Some(&index) = material_map.get(&id) {
            return index;
        }
        if let Some(m) = main.materials.iter().find(|m| m.id == id) {
            let index = materials.len();
            materials.push(gltf_material_json(
                &m.name,
                m.base_color,
                m.metallic,
                m.roughness,
            ));
            material_map.insert(id, index);
            return index;
        }
    }
    if let Some(index) = *default_material {
        return index;
    }
    let index = materials.len();
    materials.push(gltf_material_json(
        "Padrão",
        [0.8, 0.8, 0.8],
        0.0,
        0.55,
    ));
    *default_material = Some(index);
    index
}

fn node_json(name: &str, mesh: Option<usize>, transform: &Transform) -> Value {
    let q = quat_from_euler_xyz_deg(transform.rotation);
    let mut node = serde_json::Map::new();
    node.insert("name".into(), json!(name));
    if let Some(mesh) = mesh {
        node.insert("mesh".into(), json!(mesh));
    }
    node.insert(
        "translation".into(),
        json!(transform.location.to_arr()),
    );
    node.insert("rotation".into(), json!([q[0], q[1], q[2], q[3]]));
    node.insert("scale".into(), json!(transform.scale.to_arr()));
    Value::Object(node)
}

fn build_primitives(
    main: &Main,
    obj: &Object,
    bm: &BMesh,
    bin: &mut GlbBin,
    materials: &mut Vec<Value>,
    material_map: &mut HashMap<Id, usize>,
    default_material: &mut Option<usize>,
) -> Vec<Value> {
    if bm.verts.is_empty() || bm.faces.is_empty() {
        return Vec::new();
    }
    let normals = bm.vert_normals();
    let has_uvs = !bm.uvs.is_empty() && bm.uvs.len() == bm.verts.len();
    let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
    for (fi, face) in bm.faces.iter().enumerate() {
        if face.verts.len() < 3 {
            continue;
        }
        if face.verts.iter().any(|&v| v as usize >= bm.verts.len()) {
            continue;
        }
        let material_id = obj.materials.get(face.material as usize).copied();
        let mat_index = ensure_material_index(
            main,
            material_id,
            material_map,
            materials,
            default_material,
        );
        if let Some((_, faces)) = groups.iter_mut().find(|(m, _)| *m == mat_index) {
            faces.push(fi);
        } else {
            groups.push((mat_index, vec![fi]));
        }
    }
    let mut primitives = Vec::new();
    for (mat_index, face_indices) in groups {
        let mut remap = vec![u32::MAX; bm.verts.len()];
        let mut positions: Vec<V3> = Vec::new();
        let mut normal_out: Vec<V3> = Vec::new();
        let mut uv_out: Vec<[f32; 2]> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        for fi in face_indices {
            let face = &bm.faces[fi];
            let mut loop_idx = Vec::with_capacity(face.verts.len());
            for &orig in &face.verts {
                let oi = orig as usize;
                let local = if remap[oi] == u32::MAX {
                    let idx = positions.len() as u32;
                    remap[oi] = idx;
                    positions.push(bm.verts[oi].co);
                    normal_out.push(normals[oi]);
                    if has_uvs {
                        uv_out.push(bm.uvs[oi]);
                    }
                    idx
                } else {
                    remap[oi]
                };
                loop_idx.push(local);
            }
            for k in 1..loop_idx.len() - 1 {
                indices.push(loop_idx[0]);
                indices.push(loop_idx[k]);
                indices.push(loop_idx[k + 1]);
            }
        }
        if positions.is_empty() || indices.is_empty() {
            continue;
        }
        let mut pos_bytes = Vec::with_capacity(positions.len() * 12);
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for p in &positions {
            let arr = p.to_arr();
            for c in 0..3 {
                lo[c] = lo[c].min(arr[c]);
                hi[c] = hi[c].max(arr[c]);
                pos_bytes.extend_from_slice(&arr[c].to_le_bytes());
            }
        }
        let pos_view = bin.add_view(&pos_bytes, Some(TARGET_ARRAY_BUFFER));
        let pos_acc = bin.add_accessor(
            pos_view,
            COMPONENT_FLOAT,
            positions.len(),
            "VEC3",
            Some(&lo),
            Some(&hi),
        );
        let mut normal_bytes = Vec::with_capacity(normal_out.len() * 12);
        for n in &normal_out {
            for x in n.to_arr() {
                normal_bytes.extend_from_slice(&x.to_le_bytes());
            }
        }
        let normal_view = bin.add_view(&normal_bytes, Some(TARGET_ARRAY_BUFFER));
        let normal_acc = bin.add_accessor(
            normal_view,
            COMPONENT_FLOAT,
            normal_out.len(),
            "VEC3",
            None,
            None,
        );
        let mut attrs = serde_json::Map::new();
        attrs.insert("POSITION".into(), json!(pos_acc));
        attrs.insert("NORMAL".into(), json!(normal_acc));
        if has_uvs {
            let mut uv_bytes = Vec::with_capacity(uv_out.len() * 8);
            for uv in &uv_out {
                uv_bytes.extend_from_slice(&uv[0].to_le_bytes());
                uv_bytes.extend_from_slice(&uv[1].to_le_bytes());
            }
            let uv_view = bin.add_view(&uv_bytes, Some(TARGET_ARRAY_BUFFER));
            let uv_acc = bin.add_accessor(
                uv_view,
                COMPONENT_FLOAT,
                uv_out.len(),
                "VEC2",
                None,
                None,
            );
            attrs.insert("TEXCOORD_0".into(), json!(uv_acc));
        }
        let (index_ct, index_bytes) = encode_indices(&indices, positions.len());
        let index_view = bin.add_view(&index_bytes, Some(TARGET_ELEMENT_ARRAY_BUFFER));
        let index_acc = bin.add_accessor(
            index_view,
            index_ct,
            indices.len(),
            "SCALAR",
            None,
            None,
        );
        primitives.push(json!({
            "attributes": Value::Object(attrs),
            "indices": index_acc,
            "material": mat_index,
            "mode": MODE_TRIANGLES
        }));
    }
    primitives
}

/// Exports the evaluated scene as a binary glTF 2.0 (`.glb`).
///
/// Visible mesh objects are written with their evaluated mesh (modifier stack
/// applied), triangulated and grouped by material; the object transform lives
/// on the glTF node. Visible empties become mesh-less nodes; cameras and lights
/// are skipped. Returns an error when there is no visible mesh geometry.
pub fn export_glb(main: &Main, path: &Path) -> Result<(), String> {
    if path.as_os_str().is_empty() || path.file_name().is_none() {
        return Err("caminho de saída inválido para o GLB".into());
    }
    if path.is_dir() {
        return Err(format!(
            "o caminho de saída é um diretório: {}",
            path.display()
        ));
    }
    let mut materials: Vec<Value> = Vec::new();
    let mut material_map: HashMap<Id, usize> = HashMap::new();
    let mut default_material: Option<usize> = None;
    let mut bin = GlbBin::new();
    let mut meshes: Vec<Value> = Vec::new();
    let mut nodes: Vec<Value> = Vec::new();
    let mut exported_meshes = 0usize;
    for obj in &main.objects {
        if !obj.visible {
            continue;
        }
        match obj.kind {
            ObjectKind::Mesh => {
                let Some(bm) = main.eval_mesh(obj.id) else {
                    continue;
                };
                let primitives = build_primitives(
                    main,
                    obj,
                    &bm,
                    &mut bin,
                    &mut materials,
                    &mut material_map,
                    &mut default_material,
                );
                if primitives.is_empty() {
                    continue;
                }
                let mesh_index = meshes.len();
                meshes.push(json!({
                    "name": obj.name,
                    "primitives": primitives
                }));
                nodes.push(node_json(&obj.name, Some(mesh_index), &obj.transform));
                exported_meshes += 1;
            }
            ObjectKind::Empty => {
                nodes.push(node_json(&obj.name, None, &obj.transform));
            }
            ObjectKind::Camera | ObjectKind::Light => {}
        }
    }
    if exported_meshes == 0 {
        return Err("a cena não tem malhas visíveis para exportar em GLB".into());
    }
    let bin_len = bin.bytes.len();
    let mut bin_chunk = bin.bytes;
    while bin_chunk.len() % 4 != 0 {
        bin_chunk.push(0);
    }
    let doc = json!({
        "asset": {
            "version": "2.0",
            "generator": "techne — exportador GLB"
        },
        "scene": 0,
        "scenes": [{
            "name": "Cena",
            "nodes": (0..nodes.len()).collect::<Vec<_>>()
        }],
        "nodes": nodes,
        "meshes": meshes,
        "materials": materials,
        "buffers": [{ "byteLength": bin_len }],
        "bufferViews": bin.views,
        "accessors": bin.accessors
    });
    let mut json_bytes = serde_json::to_vec(&doc)
        .map_err(|e| format!("falha ao serializar o documento glTF: {e}"))?;
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }
    let total = 12 + 8 + json_bytes.len() + 8 + bin_chunk.len();
    let total_u32 =
        u32::try_from(total).map_err(|_| "GLB grande demais para o formato".to_string())?;
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&GLB_MAGIC.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&total_u32.to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&CHUNK_JSON.to_le_bytes());
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin_chunk.len() as u32).to_le_bytes());
    out.extend_from_slice(&CHUNK_BIN.to_le_bytes());
    out.extend_from_slice(&bin_chunk);
    write_atomic(path, &out).map_err(|e| {
        format!(
            "não foi possível gravar o GLB em {}: {e}",
            path.display()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Modifier, Primitive, UvProjection};
    use base64::engine::general_purpose::STANDARD as B64;
    use serde_json::json;

    /// Three vertices (0,0,0) (1,0,0) (0,1,0) and indices [0,1,2] as one buffer.
    fn triangle_buffer() -> Vec<u8> {
        let mut buf = Vec::new();
        for f in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
            buf.extend_from_slice(&f.to_le_bytes());
        }
        for i in [0u16, 1, 2] {
            buf.extend_from_slice(&i.to_le_bytes());
        }
        buf
    }

    fn triangle_doc(uri: Option<String>, extra_nodes: Value) -> Value {
        let mut buf = json!({
            "asset": {"version": "2.0", "generator": "teste techne"},
            "buffers": [{"byteLength": 42}],
            "bufferViews": [
                {"buffer": 0, "byteOffset": 0, "byteLength": 36},
                {"buffer": 0, "byteOffset": 36, "byteLength": 6}
            ],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"},
                {"bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR"}
            ],
            "materials": [{
                "name": "dourado",
                "pbrMetallicRoughness": {"baseColorFactor": [0.9, 0.7, 0.2, 1.0], "metallicFactor": 0.8, "roughnessFactor": 0.3},
                "doubleSided": true
            }],
            "meshes": [{
                "name": "triângulo",
                "primitives": [{"attributes": {"POSITION": 0}, "indices": 1, "material": 0, "mode": 4}]
            }],
            "nodes": extra_nodes,
            "scenes": [{"nodes": [0]}]
        });
        if let Some(uri) = uri {
            buf["buffers"][0]["uri"] = json!(uri);
        }
        buf
    }

    #[test]
    fn gltf_json_com_data_uri_extrai_malha_no_material_e_transform() {
        let bin = triangle_buffer();
        let uri = format!("data:application/octet-stream;base64,{}", B64.encode(&bin));
        let doc = triangle_doc(
            Some(uri),
            json!([{"name": "nó", "mesh": 0, "translation": [2.0, 3.0, 4.0]}]),
        );
        let sc = parse_gltf(&doc.to_string(), None).unwrap();
        assert_eq!(sc.generator, "teste techne");
        assert_eq!(sc.meshes.len(), 1);
        assert_eq!(sc.meshes[0].name, "triângulo");
        let prim = &sc.meshes[0].primitives[0];
        assert_eq!(prim.positions.len(), 3);
        assert_eq!(prim.positions[1], v3(1.0, 0.0, 0.0));
        assert_eq!(prim.indices, vec![0, 1, 2]);
        assert_eq!(prim.material, Some(0));
        assert_eq!(sc.materials.len(), 1);
        let m = &sc.materials[0];
        assert_eq!(m.name, "dourado");
        assert_eq!(m.base_color, [0.9, 0.7, 0.2]);
        assert_eq!(m.alpha, 1.0);
        assert!((m.metallic - 0.8).abs() < 1e-5);
        assert!((m.roughness - 0.3).abs() < 1e-5);
        assert!(m.double_sided);
        assert_eq!(sc.nodes.len(), 1);
        assert_eq!(sc.nodes[0].mesh, Some(0));
        assert!((sc.nodes[0].world.location.x - 2.0).abs() < 1e-5);
        assert!((sc.nodes[0].world.location.y - 3.0).abs() < 1e-5);
        assert!((sc.nodes[0].world.location.z - 4.0).abs() < 1e-5);
    }

    #[test]
    fn importar_gltf_para_a_cena_cria_objeto_material_e_transform() {
        let bin = triangle_buffer();
        let uri = format!("data:application/octet-stream;base64,{}", B64.encode(&bin));
        let doc = triangle_doc(
            Some(uri),
            json!([{"name": "nó", "mesh": 0, "translation": [2.0, 3.0, 4.0]}]),
        );
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("tri.gltf");
        std::fs::write(&path, doc.to_string()).unwrap();
        let mut main = Main::new();
        let ids = import_file(&mut main, &path).unwrap();
        assert_eq!(ids.len(), 1);
        let o = main.object(ids[0]).unwrap();
        assert_eq!(o.name, "nó");
        assert_eq!(o.kind, ObjectKind::Mesh);
        assert!((o.transform.location.x - 2.0).abs() < 1e-5);
        assert!((o.transform.location.z - 4.0).abs() < 1e-5);
        let bm = main.object_mesh(ids[0]).unwrap();
        assert_eq!(bm.verts.len(), 3);
        assert_eq!(bm.faces.len(), 1);
        assert_eq!(bm.faces[0].material, 0);
        let mat_id = o.materials[0];
        let mat = main.materials.iter().find(|m| m.id == mat_id).unwrap();
        assert_eq!(mat.name, "dourado");
        assert_eq!(mat.base_color, [0.9, 0.7, 0.2]);
        assert!((mat.metallic - 0.8).abs() < 1e-5);
        assert!((mat.roughness - 0.3).abs() < 1e-5);
        assert_eq!(o.face_color(&main, 0), [0.9, 0.7, 0.2]);
    }

    fn build_glb(doc: &Value, bin: &[u8]) -> Vec<u8> {
        let mut json_bytes = serde_json::to_vec(doc).unwrap();
        while json_bytes.len() % 4 != 0 {
            json_bytes.push(b' ');
        }
        let mut bin_padded = bin.to_vec();
        while bin_padded.len() % 4 != 0 {
            bin_padded.push(0);
        }
        let total = 12 + 8 + json_bytes.len() + 8 + bin_padded.len();
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(&GLB_MAGIC.to_le_bytes());
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&(total as u32).to_le_bytes());
        out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&CHUNK_JSON.to_le_bytes());
        out.extend_from_slice(&json_bytes);
        out.extend_from_slice(&(bin_padded.len() as u32).to_le_bytes());
        out.extend_from_slice(&CHUNK_BIN.to_le_bytes());
        out.extend_from_slice(&bin_padded);
        out
    }

    #[test]
    fn glb_binario_extrai_hierarquia_rotacao_e_importa_no_engine() {
        // parent (translation 1,0,0) -> child (mesh, translation 0,2,0, rotation 90° around z)
        let nodes = json!([
            {"name": "pai", "translation": [1.0, 0.0, 0.0], "children": [1]},
            {"name": "filho", "mesh": 0, "translation": [0.0, 2.0, 0.0], "rotation": [0.0, 0.0, 0.70710678, 0.70710678]}
        ]);
        let doc = triangle_doc(None, nodes);
        let glb = build_glb(&doc, &triangle_buffer());
        let sc = parse_bytes(&glb, None).unwrap();
        assert_eq!(sc.meshes.len(), 1);
        assert_eq!(sc.materials.len(), 1);
        assert_eq!(sc.nodes.len(), 2);
        assert_eq!(sc.nodes[1].mesh, Some(0));
        assert_eq!(sc.nodes[0].children, vec![1]);
        // world: parent's translation plus the child's offset (the child's
        // own translation is not rotated by itself), and the 90° rotation
        let w = &sc.nodes[1].world;
        assert!((w.location.x - 1.0).abs() < 1e-4, "{:?}", w.location);
        assert!((w.location.y - 2.0).abs() < 1e-4, "{:?}", w.location);
        assert!((w.rotation.z - 90.0).abs() < 1e-3, "{:?}", w.rotation);

        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("cena.glb");
        std::fs::write(&path, &glb).unwrap();
        let mut main = Main::new();
        let ids = import_file(&mut main, &path).unwrap();
        assert_eq!(ids.len(), 1);
        let o = main.object(ids[0]).unwrap();
        assert_eq!(o.name, "filho");
        // the world transform rotates a point the way a 90° z turn should
        let p = o.transform.matrix().point(v3(1.0, 0.0, 0.0));
        assert!(
            (p.x - 1.0).abs() < 1e-3 && (p.y - 3.0).abs() < 1e-3,
            "{p:?}"
        );
        let mat = main
            .materials
            .iter()
            .find(|m| m.id == o.materials[0])
            .unwrap();
        assert_eq!(mat.base_color, [0.9, 0.7, 0.2]);
    }

    #[test]
    fn primitivas_multiplas_viram_vao_slots_de_material_por_face() {
        // two primitives (one per material) in one node
        let mut buf = Vec::new();
        for f in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
            buf.extend_from_slice(&f.to_le_bytes()); // tri A: bytes 0..36
        }
        for f in [0.0f32, 0.0, 1.0, 1.0, 0.0, 1.0, 0.0, 1.0, 1.0] {
            buf.extend_from_slice(&f.to_le_bytes()); // tri B: bytes 36..72
        }
        let b64 = B64.encode(&buf);
        let doc = json!({
            "asset": {"version": "2.0"},
            "buffers": [{"byteLength": 72, "uri": format!("data:application/octet-stream;base64,{b64}")}],
            "bufferViews": [{"buffer": 0, "byteOffset": 0, "byteLength": 72}],
            "accessors": [
                {"bufferView": 0, "byteOffset": 0, "componentType": 5126, "count": 3, "type": "VEC3"},
                {"bufferView": 0, "byteOffset": 36, "componentType": 5126, "count": 3, "type": "VEC3"}
            ],
            "materials": [{"name": "vermelho", "pbrMetallicRoughness": {"baseColorFactor": [1, 0, 0, 1]}}],
            "meshes": [{"name": "duas", "primitives": [
                {"attributes": {"POSITION": 0}, "material": 0},
                {"attributes": {"POSITION": 1}}
            ]}],
            "nodes": [{"name": "objeto", "mesh": 0}]
        });
        let sc = parse_gltf(&doc.to_string(), None).unwrap();
        assert_eq!(sc.meshes[0].primitives.len(), 2);
        let mut main = Main::new();
        let ids = import_scene(&mut main, &sc);
        assert_eq!(ids.len(), 1);
        let id = ids[0];
        let bm = main.object_mesh(id).unwrap();
        assert_eq!(bm.verts.len(), 6);
        assert_eq!(bm.faces.len(), 2);
        assert_eq!(bm.faces[0].material, 0);
        assert_eq!(
            bm.faces[1].material, 1,
            "segunda primitiva sem material cai no slot padrão"
        );
        let o = main.object(id).unwrap();
        assert_eq!(o.materials.len(), 2);
        let m0 = main
            .materials
            .iter()
            .find(|m| m.id == o.materials[0])
            .unwrap();
        assert_eq!(m0.name, "vermelho");
        assert_eq!(o.face_color(&main, 0), [1.0, 0.0, 0.0]);
    }

    #[test]
    fn buffer_externo_relativo_ao_arquivo_e_lido() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("tri.bin"), triangle_buffer()).unwrap();
        let doc = triangle_doc(Some("tri.bin".into()), json!([{"name": "nó", "mesh": 0}]));
        let sc = parse_gltf(&doc.to_string(), Some(d.path())).unwrap();
        assert_eq!(sc.meshes[0].primitives[0].positions.len(), 3);
        // without a base dir the external buffer cannot be resolved
        assert!(parse_gltf(&doc.to_string(), None).is_err());
    }

    #[test]
    fn malformados_dao_erro_claro() {
        assert!(parse_bytes("isto não é gltf".as_bytes(), None).is_err());
        assert!(
            parse_bytes(&[0x67, 0x6c, 0x54, 0x46], None).is_err(),
            "glb truncado"
        );
        let mut bad = build_glb(
            &triangle_doc(None, json!([{"name": "nó", "mesh": 0}])),
            &triangle_buffer(),
        );
        bad.truncate(30);
        let err = parse_bytes(&bad, None).unwrap_err();
        assert!(err.contains("truncado") || err.contains("glb"), "{err}");
        // index out of range
        let mut doc = triangle_doc(
            Some(format!(
                "data:application/octet-stream;base64,{}",
                B64.encode(triangle_buffer())
            )),
            json!([{"name": "nó", "mesh": 0}]),
        );
        doc["accessors"][1] =
            json!({"bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR"});
        let mut buf = triangle_buffer();
        buf[36..42].copy_from_slice(&[0u8, 0, 1, 0, 9, 0]);
        doc["buffers"][0]["uri"] = json!(format!(
            "data:application/octet-stream;base64,{}",
            B64.encode(&buf)
        ));
        let err = parse_gltf(&doc.to_string(), None).unwrap_err();
        assert!(err.contains("fora"), "{err}");
        // buffer shorter than the accessor claims
        let mut short = triangle_doc(
            Some(format!(
                "data:application/octet-stream;base64,{}",
                B64.encode([0u8; 20])
            )),
            json!([{"name": "nó", "mesh": 0}]),
        );
        short["buffers"][0]["byteLength"] = json!(20);
        let err = parse_gltf(&short.to_string(), None).unwrap_err();
        assert!(
            err.contains("fim do buffer") || err.contains("declara"),
            "{err}"
        );
    }

    #[test]
    fn gltf_sem_malha_nao_adiciona_nada_ao_main() {
        let doc = json!({"asset": {"version": "2.0"}, "scenes": [{"nodes": []}]});
        let sc = parse_gltf(&doc.to_string(), None).unwrap();
        let mut main = Main::new();
        let id = main.add_primitive(Primitive::Cube, 2.0);
        let _ = id;
        let before = main.objects.len();
        assert!(import_scene(&mut main, &sc).is_empty());
        assert_eq!(main.objects.len(), before);
    }

    fn glb_json_and_bin(bytes: &[u8]) -> (Value, Vec<u8>) {
        assert!(bytes.len() >= 20, "glb pequeno demais");
        assert_eq!(read_u32(bytes, 0), Some(GLB_MAGIC));
        assert_eq!(read_u32(bytes, 4), Some(2));
        assert_eq!(read_u32(bytes, 8).unwrap() as usize, bytes.len());
        let mut off = 12usize;
        let mut json_bytes: Option<&[u8]> = None;
        let mut bin_bytes: Option<&[u8]> = None;
        while off + 8 <= bytes.len() {
            let len = read_u32(bytes, off).unwrap() as usize;
            let ty = read_u32(bytes, off + 4).unwrap();
            assert_eq!(len % 4, 0, "chunk deve ser múltiplo de 4 bytes");
            let start = off + 8;
            let end = start + len;
            assert!(end <= bytes.len(), "chunk passa do fim");
            match ty {
                CHUNK_JSON => json_bytes = Some(&bytes[start..end]),
                CHUNK_BIN => bin_bytes = Some(&bytes[start..end]),
                _ => {}
            }
            off = end;
        }
        assert_eq!(off, bytes.len(), "os chunks devem cobrir o arquivo");
        let json_bytes = json_bytes.expect("chunk JSON");
        let doc: Value = serde_json::from_slice(json_bytes).unwrap();
        (doc, bin_bytes.expect("chunk BIN").to_vec())
    }

    fn mesh_volume(bm: &BMesh) -> f32 {
        let mut vol = 0.0f32;
        for f in &bm.faces {
            if f.verts.len() < 3 {
                continue;
            }
            let a = bm.verts[f.verts[0] as usize].co;
            for k in 1..f.verts.len() - 1 {
                let b = bm.verts[f.verts[k] as usize].co;
                let c = bm.verts[f.verts[k + 1] as usize].co;
                vol += a.dot(b.cross(c)) / 6.0;
            }
        }
        vol
    }

    #[test]
    fn glb_exportado_tem_cabecalho_e_chunks_validos() {
        let mut main = Main::new();
        main.add_primitive(Primitive::Cube, 2.0);
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("cubo.glb");
        export_glb(&main, &path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let (doc, bin) = glb_json_and_bin(&bytes);
        assert_eq!(doc["asset"]["version"], "2.0");
        assert_eq!(doc["asset"]["generator"], "techne — exportador GLB");
        assert_eq!(doc["scene"], 0);
        assert_eq!(doc["scenes"][0]["nodes"].as_array().unwrap().len(), 1);
        let declared = doc["buffers"][0]["byteLength"].as_u64().unwrap() as usize;
        assert!(
            declared <= bin.len() && bin.len() - declared < 4,
            "byteLength {declared} deve caber no chunk BIN de {} bytes",
            bin.len()
        );
        let views = doc["bufferViews"].as_array().unwrap();
        assert!(!views.is_empty());
        for view in views {
            let off = view["byteOffset"].as_u64().unwrap();
            assert_eq!(off % 4, 0, "bufferView desalinhado: {view}");
            assert_eq!(view["buffer"].as_u64(), Some(0));
        }
        let prim = &doc["meshes"][0]["primitives"][0];
        let pos_acc =
            &doc["accessors"][prim["attributes"]["POSITION"].as_u64().unwrap() as usize];
        assert_eq!(pos_acc["type"], "VEC3");
        assert_eq!(pos_acc["componentType"], COMPONENT_FLOAT);
        assert_eq!(pos_acc["min"].as_array().unwrap().len(), 3);
        assert_eq!(pos_acc["max"].as_array().unwrap().len(), 3);
        let nrm_acc = &doc["accessors"][prim["attributes"]["NORMAL"].as_u64().unwrap() as usize];
        assert_eq!(nrm_acc["type"], "VEC3");
        let idx_acc = &doc["accessors"][prim["indices"].as_u64().unwrap() as usize];
        assert_eq!(idx_acc["type"], "SCALAR");
        assert_eq!(idx_acc["count"].as_u64(), Some(36));
    }

    #[test]
    fn glb_exporta_cubo_e_reimporta_com_volume_material_e_triangulos() {
        let mut main = Main::new();
        main.add_primitive(Primitive::Cube, 2.0);
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("cubo.glb");
        std::fs::write(&path, b"antigo").unwrap();
        export_glb(&main, &path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[0..4], b"glTF");
        let leftovers = std::fs::read_dir(d.path())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(".techne-"))
            .count();
        assert_eq!(leftovers, 0, "write_atomic não deve deixar temporários");
        let sc = parse_bytes(&bytes, None).unwrap();
        let mut re = Main::new();
        let ids = import_scene(&mut re, &sc);
        assert_eq!(ids.len(), 1);
        let bm = re.object_mesh(ids[0]).unwrap();
        assert_eq!(bm.faces.len(), 12);
        let vol = mesh_volume(bm).abs();
        assert!((vol - 8.0).abs() < 1e-3, "volume {vol}");
        let o = re.object(ids[0]).unwrap();
        assert_eq!(o.name, "cubo");
        let mat = re
            .materials
            .iter()
            .find(|m| m.id == o.materials[0])
            .unwrap();
        assert_eq!(mat.name, "Papel");
        for (got, want) in mat.base_color.iter().zip([0.64f32, 0.68, 0.74]) {
            assert!((got - want).abs() < 1e-4, "{:?}", mat.base_color);
        }
        assert!(o.face_color(&re, 0)[0] > 0.5);
    }

    #[test]
    fn glb_exporta_varios_objetos_materiais_transform_e_vazio() {
        let mut main = Main::new();
        let red = main.add_material("vermelho", [1.0, 0.0, 0.0]);
        let blue = main.add_material("azul", [0.0, 0.0, 1.0]);
        let green = main.add_material("verde", [0.0, 1.0, 0.0]);

        let a = main.add_primitive(Primitive::Cube, 2.0);
        main.rename_object(a, "caixa_a");
        main.object_mut(a).unwrap().materials = vec![red, blue];
        {
            let bm = main.object_mesh_mut(a).unwrap();
            bm.faces[0].material = 0;
            bm.faces[1].material = 1;
            bm.faces[2].material = 1;
        }
        let b = main.add_primitive(Primitive::Cube, 1.0);
        main.rename_object(b, "caixa_b");
        main.object_mut(b).unwrap().materials = vec![green];
        {
            let o = main.object_mut(b).unwrap();
            o.transform.location = v3(3.0, -2.0, 1.5);
            o.transform.rotation = v3(20.0, -35.0, 50.0);
            o.transform.scale = v3(2.0, 1.5, 0.75);
        }
        let b_before = main.object(b).unwrap().transform.clone();
        let hidden = main.add_primitive(Primitive::Cube, 1.0);
        main.rename_object(hidden, "oculta");
        main.object_mut(hidden).unwrap().visible = false;
        let marker = main.add_empty("marcador", v3(1.0, 2.0, 3.0));
        assert!(main.object(marker).is_some());

        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("cena.glb");
        export_glb(&main, &path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let sc = parse_bytes(&bytes, None).unwrap();
        assert_eq!(sc.meshes.len(), 2);
        assert!(!sc.meshes.iter().any(|m| m.name == "oculta"));
        assert!(!sc.nodes.iter().any(|n| n.name == "oculta"));
        let mut names: Vec<&str> = sc.materials.iter().map(|m| m.name.as_str()).collect();
        names.sort();
        assert_eq!(names, vec!["azul", "verde", "vermelho"]);
        let mesh_a = sc.meshes.iter().find(|m| m.name == "caixa_a").unwrap();
        assert_eq!(mesh_a.primitives.len(), 2);
        let node_a = sc.nodes.iter().find(|n| n.name == "caixa_a").unwrap();
        assert_eq!(node_a.mesh, Some(0));
        let node_b = sc.nodes.iter().find(|n| n.name == "caixa_b").unwrap();
        assert_eq!(node_b.mesh, Some(1));
        assert!((node_b.world.location.x - 3.0).abs() < 1e-4);
        assert!((node_b.world.location.y + 2.0).abs() < 1e-4);
        assert!((node_b.world.location.z - 1.5).abs() < 1e-4);
        assert!((node_b.world.scale.x - 2.0).abs() < 1e-4);
        assert!((node_b.world.scale.y - 1.5).abs() < 1e-4);
        assert!((node_b.world.scale.z - 0.75).abs() < 1e-4);
        let marker_node = sc.nodes.iter().find(|n| n.name == "marcador").unwrap();
        assert_eq!(marker_node.mesh, None);
        assert!((marker_node.world.location.x - 1.0).abs() < 1e-4);
        assert!((marker_node.world.location.y - 2.0).abs() < 1e-4);
        assert!((marker_node.world.location.z - 3.0).abs() < 1e-4);

        let mut re = Main::new();
        let ids = import_scene(&mut re, &sc);
        assert_eq!(ids.len(), 2);
        let re_b = re.objects.iter().find(|o| o.name == "caixa_b").unwrap();
        let probe = v3(1.0, 0.5, -0.25);
        let before = b_before.matrix().point(probe);
        let after = re_b.transform.matrix().point(probe);
        assert!((before.x - after.x).abs() < 1e-3, "{before:?} vs {after:?}");
        assert!((before.y - after.y).abs() < 1e-3, "{before:?} vs {after:?}");
        assert!((before.z - after.z).abs() < 1e-3, "{before:?} vs {after:?}");
        let re_a = re.objects.iter().find(|o| o.name == "caixa_a").unwrap();
        let bm_a = re.object_mesh(re_a.id).unwrap();
        assert_eq!(bm_a.faces.len(), 12);
        let colors: Vec<[f32; 3]> = bm_a
            .faces
            .iter()
            .map(|f| re_a.face_color(&re, f.material))
            .collect();
        assert!(colors
            .iter()
            .any(|c| c[0] > 0.9 && c[1] < 0.1 && c[2] < 0.1));
        assert!(colors
            .iter()
            .any(|c| c[2] > 0.9 && c[0] < 0.1 && c[1] < 0.1));
    }

    #[test]
    fn glb_exporta_malha_avaliada_com_modificador() {
        let mut main = Main::new();
        let id = main.add_primitive(Primitive::Cube, 2.0);
        main.add_modifier(id, Modifier::Subsurf { levels: 1 });
        let eval = main.eval_mesh(id).unwrap();
        let expected: usize = eval
            .faces
            .iter()
            .map(|f| f.verts.len().saturating_sub(2))
            .sum();
        assert!(expected > 12);
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("sub.glb");
        export_glb(&main, &path).unwrap();
        let sc = parse_bytes(&std::fs::read(&path).unwrap(), None).unwrap();
        let tris: usize = sc
            .meshes
            .iter()
            .flat_map(|m| &m.primitives)
            .map(|p| p.indices.len() / 3)
            .sum();
        assert_eq!(tris, expected, "o modificador deve ser avaliado na exportação");
        let mut re = Main::new();
        let ids = import_scene(&mut re, &sc);
        assert_eq!(re.object_mesh(ids[0]).unwrap().faces.len(), expected);
    }

    #[test]
    fn glb_exporta_texcoord_quando_a_malha_tem_uvs() {
        let mut main = Main::new();
        let id = main.add_primitive(Primitive::Cube, 2.0);
        main.object_mesh_mut(id)
            .unwrap()
            .uv_project(UvProjection::Sphere);
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("uv.glb");
        export_glb(&main, &path).unwrap();
        let (doc, _) = glb_json_and_bin(&std::fs::read(&path).unwrap());
        let attrs = &doc["meshes"][0]["primitives"][0]["attributes"];
        let uv_idx = attrs["TEXCOORD_0"]
            .as_u64()
            .expect("TEXCOORD_0 deve existir quando há UVs");
        let uv_acc = &doc["accessors"][uv_idx as usize];
        assert_eq!(uv_acc["type"], "VEC2");
        assert_eq!(uv_acc["componentType"], COMPONENT_FLOAT);
        assert_eq!(uv_acc["count"], 8);

        let mut plain = Main::new();
        plain.add_primitive(Primitive::Cube, 2.0);
        let path2 = d.path().join("sem_uv.glb");
        export_glb(&plain, &path2).unwrap();
        let (doc2, _) = glb_json_and_bin(&std::fs::read(&path2).unwrap());
        assert!(doc2["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_0"].is_null());
    }

    #[test]
    fn glb_exporta_erros_para_cena_sem_malha_e_caminho_invalido() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("vazia.glb");
        let empty = Main::new();
        let err = export_glb(&empty, &path).unwrap_err();
        assert!(err.contains("malha"), "{err}");
        assert!(!path.exists());

        let mut hidden_only = Main::new();
        let id = hidden_only.add_primitive(Primitive::Cube, 2.0);
        hidden_only.object_mut(id).unwrap().visible = false;
        let err = export_glb(&hidden_only, &path).unwrap_err();
        assert!(err.contains("malha"), "{err}");
        assert!(!path.exists());

        let mut main = Main::new();
        main.add_primitive(Primitive::Cube, 2.0);
        let err = export_glb(&main, Path::new("")).unwrap_err();
        assert!(err.contains("caminho") || err.contains("inválido"), "{err}");
        let err = export_glb(&main, d.path()).unwrap_err();
        assert!(err.contains("diretório") || err.contains("caminho"), "{err}");
    }

    #[test]
    fn indices_usam_u16_ate_65536_vertices_e_u32_depois() {
        let (ct, bytes) = encode_indices(&[0, 1, 2], 3);
        assert_eq!(ct, COMPONENT_USHORT);
        assert_eq!(bytes.len(), 6);
        let (ct, bytes) = encode_indices(&[0, 65535], 65536);
        assert_eq!(ct, COMPONENT_USHORT);
        assert_eq!(bytes.len(), 4);
        let (ct, bytes) = encode_indices(&[0, 65536], 65537);
        assert_eq!(ct, COMPONENT_UINT);
        assert_eq!(bytes.len(), 8);
        assert_eq!(&bytes[4..], &65536u32.to_le_bytes());
    }
}
