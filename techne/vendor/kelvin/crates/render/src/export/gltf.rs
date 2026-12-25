use serde_json::{json, Map, Value};

use super::materials::Material;
use super::mesh::{Mesh, Primitive};

const FLOAT: u32 = 5126;
const UNSIGNED_SHORT: u32 = 5123;
const UNSIGNED_INT: u32 = 5125;
const ARRAY_BUFFER: u32 = 34962;
const ELEMENT_ARRAY_BUFFER: u32 = 34963;
const CLEARCOAT: &str = "KHR_materials_clearcoat";
const _: () = assert!(cfg!(target_endian = "little"));

#[derive(Debug, Clone)]
pub struct Image {
    pub name: String,
    pub png: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct Node {
    pub name: String,
    pub translation: [f64; 3],
    pub rotation: [f64; 4],
    pub scale: [f64; 3],
    pub mesh: Option<usize>,
    pub children: Vec<usize>,
    pub extras: Map<String, Value>,
}

impl Node {
    pub fn named(name: impl Into<String>) -> Node {
        Node { name: name.into(), translation: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3], mesh: None, children: Vec::new(), extras: Map::new() }
    }
}

#[derive(Default)]
pub struct Document {
    pub materials: Vec<Material>,
    pub images: Vec<Image>,
    pub meshes: Vec<Mesh>,
    pub nodes: Vec<Node>,
    pub root: usize,
}

impl Document {
    pub fn node(&mut self, node: Node) -> usize {
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    pub fn mesh(&mut self, mesh: Mesh) -> usize {
        self.meshes.push(mesh);
        self.meshes.len() - 1
    }
}

#[derive(Default)]
struct Buffer {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Buffer {
    fn view(&mut self, bytes: &[u8], target: Option<u32>) -> usize {
        self.view_written(target, |out| out.extend_from_slice(bytes))
    }

    fn view_written(&mut self, target: Option<u32>, write: impl FnOnce(&mut Vec<u8>)) -> usize {
        while self.bytes.len() % 4 != 0 {
            self.bytes.push(0);
        }
        let offset = self.bytes.len();
        write(&mut self.bytes);
        let mut view = json!({ "buffer": 0, "byteOffset": offset, "byteLength": self.bytes.len() - offset });
        if let Some(target) = target {
            view["target"] = target.into();
        }
        self.views.push(view);
        self.views.len() - 1
    }

    fn floats<const N: usize>(&mut self, values: &[[f32; N]], kind: &str, bounded: bool) -> usize {
        let view = self.view(bytemuck::cast_slice(values.as_flattened()), Some(ARRAY_BUFFER));
        let mut accessor = json!({ "bufferView": view, "componentType": FLOAT, "count": values.len(), "type": kind });
        if bounded {
            let (mut low, mut high) = ([f32::MAX; N], [f32::MIN; N]);
            for value in values {
                for i in 0..N {
                    low[i] = low[i].min(value[i]);
                    high[i] = high[i].max(value[i]);
                }
            }
            accessor["min"] = low.map(f64::from).to_vec().into();
            accessor["max"] = high.map(f64::from).to_vec().into();
        }
        self.accessors.push(accessor);
        self.accessors.len() - 1
    }

    fn indices(&mut self, indices: &[u32], vertices: usize) -> usize {
        let (kind, view) = if vertices < usize::from(u16::MAX) {
            let narrow = self.view_written(Some(ELEMENT_ARRAY_BUFFER), |out| {
                out.reserve(indices.len() * 2);
                indices.iter().for_each(|&i| out.extend_from_slice(&(i as u16).to_le_bytes()));
            });
            (UNSIGNED_SHORT, narrow)
        } else {
            (UNSIGNED_INT, self.view(bytemuck::cast_slice(indices), Some(ELEMENT_ARRAY_BUFFER)))
        };
        self.accessors.push(json!({ "bufferView": view, "componentType": kind, "count": indices.len(), "type": "SCALAR" }));
        self.accessors.len() - 1
    }

    fn primitive(&mut self, primitive: &Primitive) -> Value {
        let mut attributes = Map::new();
        attributes.insert("POSITION".into(), self.floats(&primitive.positions, "VEC3", true).into());
        attributes.insert("NORMAL".into(), self.floats(&primitive.normals, "VEC3", false).into());
        if !primitive.uvs.is_empty() {
            attributes.insert("TEXCOORD_0".into(), self.floats(&primitive.uvs, "VEC2", false).into());
        }
        if !primitive.tangents.is_empty() {
            attributes.insert("TANGENT".into(), self.floats(&primitive.tangents, "VEC4", false).into());
        }
        if !primitive.colors.is_empty() {
            attributes.insert("COLOR_0".into(), self.floats(&primitive.colors, "VEC4", false).into());
        }
        let indices = self.indices(&primitive.indices, primitive.positions.len());
        json!({ "attributes": attributes, "indices": indices, "material": primitive.material })
    }
}

fn material(material: &Material) -> Value {
    let mut pbr = json!({ "baseColorFactor": material.base_color, "metallicFactor": material.metallic, "roughnessFactor": material.roughness });
    let mut out = json!({ "name": material.name });
    if let Some(textures) = material.textures {
        pbr["baseColorTexture"] = json!({ "index": textures.base_color });
        pbr["metallicRoughnessTexture"] = json!({ "index": textures.metallic_roughness });
        out["normalTexture"] = json!({ "index": textures.normal });
    }
    out["pbrMetallicRoughness"] = pbr;
    if material.double_sided {
        out["doubleSided"] = true.into();
    }
    if material.base_color[3] < 1.0 {
        out["alphaMode"] = "BLEND".into();
    }
    if let Some(coat) = material.clearcoat {
        let mut extension = json!({ "clearcoatFactor": coat.factor, "clearcoatRoughnessFactor": coat.roughness });
        if let Some(textures) = material.textures {
            extension["clearcoatTexture"] = json!({ "index": textures.metallic_roughness });
        }
        out["extensions"] = json!({ CLEARCOAT: extension });
    }
    out
}

fn node(node: &Node) -> Value {
    let mut out = json!({ "name": node.name });
    if node.translation != [0.0; 3] {
        out["translation"] = node.translation.to_vec().into();
    }
    if node.rotation != [0.0, 0.0, 0.0, 1.0] {
        out["rotation"] = node.rotation.to_vec().into();
    }
    if node.scale != [1.0; 3] {
        out["scale"] = node.scale.to_vec().into();
    }
    if let Some(mesh) = node.mesh {
        out["mesh"] = mesh.into();
    }
    if !node.children.is_empty() {
        out["children"] = node.children.clone().into();
    }
    if !node.extras.is_empty() {
        out["extras"] = Value::Object(node.extras.clone());
    }
    out
}

pub fn write_glb(document: &Document) -> Vec<u8> {
    let mut buffer = Buffer::default();
    let meshes: Vec<Value> = document
        .meshes
        .iter()
        .map(|mesh| {
            let primitives: Vec<Value> = mesh.primitives.iter().map(|primitive| buffer.primitive(primitive)).collect();
            json!({ "name": mesh.name, "primitives": primitives })
        })
        .collect();
    let images: Vec<Value> = document.images.iter().map(|image| json!({ "name": image.name, "mimeType": "image/png", "bufferView": buffer.view(&image.png, None) })).collect();
    let mut root = Map::new();
    root.insert("asset".into(), json!({ "version": "2.0", "generator": format!("Kelvin {}", env!("CARGO_PKG_VERSION")) }));
    root.insert("scene".into(), 0.into());
    root.insert("scenes".into(), json!([{ "nodes": [document.root] }]));
    root.insert("nodes".into(), document.nodes.iter().map(node).collect::<Vec<_>>().into());
    if !meshes.is_empty() {
        root.insert("meshes".into(), meshes.into());
    }
    if !document.materials.is_empty() {
        root.insert("materials".into(), document.materials.iter().map(material).collect::<Vec<_>>().into());
    }
    if !images.is_empty() {
        root.insert("textures".into(), (0..images.len()).map(|index| json!({ "sampler": 0, "source": index })).collect::<Vec<_>>().into());
        root.insert("samplers".into(), json!([{ "magFilter": 9729, "minFilter": 9987, "wrapS": 33071, "wrapT": 33071 }]));
        root.insert("images".into(), images.into());
    }
    if document.materials.iter().any(|material| material.clearcoat.is_some()) {
        root.insert("extensionsUsed".into(), json!([CLEARCOAT]));
    }
    if !buffer.accessors.is_empty() {
        root.insert("accessors".into(), std::mem::take(&mut buffer.accessors).into());
    }
    if !buffer.views.is_empty() {
        root.insert("bufferViews".into(), std::mem::take(&mut buffer.views).into());
        while buffer.bytes.len() % 4 != 0 {
            buffer.bytes.push(0);
        }
        root.insert("buffers".into(), json!([{ "byteLength": buffer.bytes.len() }]));
    }
    container(Value::Object(root).to_string().into_bytes(), buffer.bytes)
}

fn container(mut text: Vec<u8>, binary: Vec<u8>) -> Vec<u8> {
    while text.len() % 4 != 0 {
        text.push(b' ');
    }
    let binary_chunk = if binary.is_empty() { 0 } else { 8 + binary.len() };
    let total = 12 + 8 + text.len() + binary_chunk;
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&text);
    if !binary.is_empty() {
        out.extend_from_slice(&(binary.len() as u32).to_le_bytes());
        out.extend_from_slice(b"BIN\0");
        out.extend_from_slice(&binary);
    }
    out
}
