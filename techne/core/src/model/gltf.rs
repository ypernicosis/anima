//! glTF 2.0 import: `.gltf` (JSON) and `.glb` (binary container).
//!
//! The importer reads what the modeling engine can use today:
//!
//! - **materials** — name, `baseColorFactor` (RGB + alpha), `metallicFactor`,
//!   `roughnessFactor`, `doubleSided` and `emissiveFactor`;
//! - **meshes** — triangle primitives (mode 4), POSITION + optional indices
//!   (u8/u16/u32), per primitive material;
//! - **nodes** — TRS or matrix local transforms, children and the world
//!   transform accumulated down the hierarchy (converted to techne's Euler
//!   degrees, XYZ order).
//!
//! Buffers are resolved in this order: the GLB BIN chunk (when the buffer has
//! no `uri`), `data:` URIs (base64 or percent-encoded), and external files
//! relative to the `.gltf` directory. Textures and animations in the file are
//! ignored, not an error. No external crate is needed: `serde_json` reads the
//! JSON and the binary chunks are decoded by hand.

use super::bmesh::BMesh;
use super::scene::{Id, Main, ObjectKind, Transform};
use base64::Engine as _;
use motor::math::{v3, M4, V3};
use serde_json::Value;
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
    pub children: Vec<usize>,
    /// Local transform as written in the file.
    pub local: Transform,
    /// Transform accumulated from the scene roots down to this node.
    pub world: Transform,
}

impl Default for GltfNode {
    fn default() -> Self {
        GltfNode {
            name: String::new(),
            mesh: None,
            children: Vec::new(),
            local: Transform::default(),
            world: Transform::default(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct GltfScene {
    pub generator: String,
    pub materials: Vec<GltfMaterial>,
    pub meshes: Vec<GltfMesh>,
    pub nodes: Vec<GltfNode>,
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
            mesh.primitives.push(GltfPrimitive {
                positions,
                indices: indices[..n].to_vec(),
                material,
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
                children,
                local: local.clone(),
                world: local,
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

fn parse_document(doc: &Value, buffers: Vec<Vec<u8>>) -> Result<GltfScene, String> {
    let materials = parse_materials(doc);
    let meshes = parse_meshes(doc, &buffers, materials.len())?;
    let nodes = parse_nodes(doc);
    Ok(GltfScene {
        generator: doc["asset"]["generator"].as_str().unwrap_or("").to_string(),
        materials,
        meshes,
        nodes,
    })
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

/// Adds every imported mesh node to `main` as an object (one merged BMesh per
/// node, one material slot per primitive) with its world transform. Returns
/// the new object ids; the caller pushes undo and marks the document dirty.
pub fn import_scene(main: &mut Main, scene: &GltfScene) -> Vec<Id> {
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
    let mut ids = Vec::new();
    for node in &scene.nodes {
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
        let id = main.add_mesh_object_with_materials(name, bm, mats);
        if let Some(o) = main.object_mut(id) {
            o.kind = ObjectKind::Mesh;
            o.transform = node.world.clone();
        }
        ids.push(id);
    }
    if let Some(last) = ids.last() {
        main.select_only(*last);
    }
    main.touch_geometry();
    ids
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Primitive;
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
}
