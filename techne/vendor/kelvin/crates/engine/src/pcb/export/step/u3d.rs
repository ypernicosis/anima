// Port of KiCad 10.0.8 pcbnew/exporters/u3d/writer.cpp (WRITER::Perform and its block builders).

use std::collections::HashMap;

use super::mesh_formats::body_parts;
use super::model::Body;
use super::u3d_stream::{
    BitStreamWriter, DataBlock, BLOCK_FILE_HEADER, BLOCK_GROUP_NODE, BLOCK_LIT_TEXTURE_SHADER, BLOCK_MATERIAL_RESOURCE, BLOCK_MESH_CONTINUATION, BLOCK_MESH_DECLARATION, BLOCK_MODEL_NODE,
    BLOCK_MODIFIER_CHAIN, BLOCK_SHADING_MODIFIER,
};
use crate::geom::V2;

const BOARD_NAME: &str = "Board";
const COMPONENTS_NAME: &str = "Components";
const STATIC_FULL: u32 = 0x400;
const CONTEXT_BASE_SHADING_ID: u32 = 1;
const ALPHA_TEST_ALWAYS: u32 = 0x617;
const COLOR_BLEND_ALPHA_BLEND: u32 = 0x606;
const SHADING_ALL: u32 = 0x1 | 0x2 | 0x4 | 0x8;
const MATERIAL_ATTRIBUTES: u32 = 0x20 | 0x4 | 0x2 | 0x10;
const IDENTITY: [f32; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

struct Mesh {
    name: String,
    parent_name: String,
    diffuse: [f32; 4],
    coords: Vec<[f64; 3]>,
    indices: Vec<u32>,
}

struct GroupNode {
    name: String,
    parent: Option<&'static str>,
}

pub struct U3d {
    pub bytes: Vec<u8>,
    pub center: [f64; 3],
    pub square_extent: f64,
}

fn write_matrix(stream: &mut BitStreamWriter, matrix: &[f32]) {
    for value in matrix {
        stream.write_f32(*value);
    }
}

fn group_node_block(name: &str, parent: Option<&str>) -> DataBlock {
    let mut w = BitStreamWriter::new();
    w.write_string(name);
    w.write_u32(u32::from(parent.is_some()));
    if let Some(parent) = parent {
        w.write_string(parent);
        write_matrix(&mut w, &IDENTITY);
    }
    w.into_data_block(BLOCK_GROUP_NODE)
}

fn model_node_block(model_node: &str, parent: &str, resource: &str) -> DataBlock {
    let mut w = BitStreamWriter::new();
    w.write_string(model_node);
    w.write_u32(u32::from(!parent.is_empty()));
    if !parent.is_empty() {
        w.write_string(parent);
        write_matrix(&mut w, &IDENTITY);
    }
    w.write_string(resource);
    w.write_u32(3);
    w.into_data_block(BLOCK_MODEL_NODE)
}

fn shading_modifier_block(name: &str, shader: &str) -> DataBlock {
    let mut w = BitStreamWriter::new();
    w.write_string(name);
    w.write_u32(1);
    w.write_u32(SHADING_ALL);
    w.write_u32(1);
    w.write_u32(1);
    w.write_string(shader);
    w.into_data_block(BLOCK_SHADING_MODIFIER)
}

fn chain_header(w: &mut BitStreamWriter, name: &str, chain_type: u32, count: u32) {
    w.write_string(name);
    w.write_u32(chain_type);
    w.write_u32(0);
    w.align_to_4_byte();
    w.write_u32(count);
}

fn mesh_declaration_block(mesh: &Mesh, name: &str) -> DataBlock {
    let mut w = BitStreamWriter::new();
    w.write_string(name);
    w.write_u32(0);
    w.write_u32(1);
    w.write_u32(mesh.indices.len() as u32 / 3);
    w.write_u32(mesh.coords.len() as u32);
    for _ in 0..3 {
        w.write_u32(0);
    }
    w.write_u32(0);
    w.write_u32(1);
    w.write_u32(0);
    w.write_u32(0);
    w.write_u32(0);
    w.write_u32(0);
    w.write_u32(mesh.coords.len() as u32);
    for _ in 0..3 {
        w.write_u32(300);
    }
    for _ in 0..5 {
        w.write_f32(0.001);
    }
    w.write_f32(0.9);
    w.write_f32(0.5);
    w.write_f32(0.985);
    w.write_u32(0);
    w.into_data_block(BLOCK_MESH_DECLARATION)
}

fn mesh_continuation_block(mesh: &Mesh, name: &str) -> DataBlock {
    let mut w = BitStreamWriter::new();
    w.write_string(name);
    w.write_u32(0);
    w.write_u32(mesh.indices.len() as u32 / 3);
    w.write_u32(mesh.coords.len() as u32);
    for _ in 0..4 {
        w.write_u32(0);
    }
    for coordinate in &mesh.coords {
        for value in coordinate {
            w.write_f32(*value as f32);
        }
    }
    for triangle in mesh.indices.chunks_exact(3) {
        w.write_compressed_u32(CONTEXT_BASE_SHADING_ID, 0);
        for index in triangle {
            w.write_compressed_u32(STATIC_FULL + mesh.coords.len() as u32, *index);
        }
    }
    w.into_data_block(BLOCK_MESH_CONTINUATION)
}

fn lit_texture_shader_block(shader: &str, material: &str) -> DataBlock {
    let mut w = BitStreamWriter::new();
    w.write_string(shader);
    w.write_u32(1);
    w.write_f32(0.0);
    w.write_u32(ALPHA_TEST_ALWAYS);
    w.write_u32(COLOR_BLEND_ALPHA_BLEND);
    w.write_u32(1);
    w.write_u32(0);
    w.write_u32(0);
    w.write_string(material);
    w.into_data_block(BLOCK_LIT_TEXTURE_SHADER)
}

fn material_resource_block(material: &str, diffuse: [f32; 4]) -> DataBlock {
    let mut w = BitStreamWriter::new();
    w.write_string(material);
    w.write_u32(MATERIAL_ATTRIBUTES);
    for _ in 0..3 {
        w.write_f32(0.0);
    }
    for channel in &diffuse[..3] {
        w.write_f32(*channel);
    }
    for _ in 0..3 {
        w.write_f32(0.2);
    }
    for _ in 0..3 {
        w.write_f32(0.0);
    }
    w.write_f32(0.32);
    w.write_f32(diffuse[3]);
    w.into_data_block(BLOCK_MATERIAL_RESOURCE)
}

fn header_block(declaration_size: u32, continuation_size: u32) -> DataBlock {
    const HEADER_BLOCK_SIZE: u32 = 36;
    let mut w = BitStreamWriter::new();
    w.write_u16(256);
    w.write_u16(0);
    w.write_u32(0x8);
    w.write_u32(HEADER_BLOCK_SIZE + declaration_size);
    w.write_u64(u64::from(HEADER_BLOCK_SIZE + declaration_size + continuation_size));
    w.write_u32(106);
    w.write_f64(f64::from(0.001f32));
    w.into_data_block(BLOCK_FILE_HEADER)
}

fn block_bytes(block: &DataBlock) -> Vec<u8> {
    let words = block.data_size.div_ceil(4) as usize;
    let mut out = Vec::with_capacity(12 + 4 * words);
    out.extend_from_slice(&block.block_type.to_le_bytes());
    out.extend_from_slice(&block.data_size.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for word in &block.data[..words] {
        out.extend_from_slice(&word.to_le_bytes());
    }
    out
}

fn unique_name(dedup: &mut HashMap<String, u32>, name: &str) -> String {
    let name = if name.is_empty() { "NoName" } else { name };
    match dedup.get_mut(name) {
        Some(count) => {
            *count += 1;
            format!("{name}{count}")
        }
        None => {
            dedup.insert(name.to_string(), 1);
            name.to_string()
        }
    }
}

struct Collected {
    meshes: Vec<Mesh>,
    groups: Vec<GroupNode>,
    minimum: [f64; 3],
    maximum: [f64; 3],
}

fn collect(bodies: &[Body], origin: V2) -> Collected {
    let mut collected = Collected { meshes: Vec::new(), groups: Vec::new(), minimum: [f64::MAX; 3], maximum: [f64::MIN; 3] };
    let mut dedup: HashMap<String, u32> = HashMap::new();
    for body in bodies {
        let top_name = unique_name(&mut dedup, if body.label == "Component" { &body.name } else { body.label });
        let root = if body.label == "Component" { COMPONENTS_NAME } else { BOARD_NAME };
        collected.groups.push(GroupNode { parent: (top_name != root).then_some(root), name: top_name.clone() });
        let mut by_colour: Vec<([u32; 4], usize)> = Vec::new();
        let mut vertex_index: HashMap<(usize, [u32; 3]), u32> = HashMap::new();
        for (material, triangles) in body_parts(body, origin) {
            if triangles.is_empty() {
                continue;
            }
            let key = material.color.map(f32::to_bits);
            let mesh_index = match by_colour.iter().find(|(existing, _)| *existing == key) {
                Some((_, index)) => *index,
                None => {
                    collected.meshes.push(Mesh { name: format!("{top_name}_{}", by_colour.len()), parent_name: top_name.clone(), diffuse: material.color, coords: Vec::new(), indices: Vec::new() });
                    by_colour.push((key, collected.meshes.len() - 1));
                    collected.meshes.len() - 1
                }
            };
            for triangle in triangles {
                for vertex in triangle {
                    for axis in 0..3 {
                        collected.minimum[axis] = collected.minimum[axis].min(vertex[axis]);
                        collected.maximum[axis] = collected.maximum[axis].max(vertex[axis]);
                    }
                    let key = (mesh_index, vertex.map(|value| (value as f32).to_bits()));
                    let mesh = &mut collected.meshes[mesh_index];
                    let next = mesh.coords.len() as u32;
                    let index = *vertex_index.entry(key).or_insert_with(|| {
                        mesh.coords.push(vertex);
                        next
                    });
                    mesh.indices.push(index);
                }
            }
        }
    }
    collected.meshes.sort_by(|a, b| a.name.cmp(&b.name));
    collected
}

pub fn write_u3d(bodies: &[Body], origin: V2) -> U3d {
    let collected = collect(bodies, origin);
    let mut declarations: Vec<u8> = Vec::new();
    let mut continuations: Vec<u8> = Vec::new();
    let mut groups = BitStreamWriter::new();
    let nodes: Vec<(&str, Option<&str>)> = [(BOARD_NAME, None), (COMPONENTS_NAME, None)].into_iter().chain(collected.groups.iter().map(|group| (group.name.as_str(), group.parent))).collect();
    chain_header(&mut groups, "groups", 0, nodes.len() as u32);
    for (name, parent) in &nodes {
        groups.write_data_block(&group_node_block(name, *parent));
    }
    declarations.extend(block_bytes(&groups.into_data_block(BLOCK_MODIFIER_CHAIN)));
    for mesh in collected.meshes.iter().filter(|mesh| !mesh.coords.is_empty() && !mesh.indices.is_empty()) {
        let mesh_name = format!("n_{}", mesh.name);
        let material = format!("m_{}", mesh.name);
        let shader = format!("s_{}", mesh.name);
        let mut node_chain = BitStreamWriter::new();
        chain_header(&mut node_chain, &mesh_name, 0, 2);
        node_chain.write_data_block(&model_node_block(&mesh.name, &mesh.parent_name, &mesh_name));
        node_chain.write_data_block(&shading_modifier_block(&mesh_name, &shader));
        declarations.extend(block_bytes(&node_chain.into_data_block(BLOCK_MODIFIER_CHAIN)));
        let mut resource_chain = BitStreamWriter::new();
        chain_header(&mut resource_chain, &mesh_name, 1, 1);
        resource_chain.write_data_block(&mesh_declaration_block(mesh, &mesh_name));
        declarations.extend(block_bytes(&resource_chain.into_data_block(BLOCK_MODIFIER_CHAIN)));
        declarations.extend(block_bytes(&lit_texture_shader_block(&shader, &material)));
        declarations.extend(block_bytes(&material_resource_block(&material, mesh.diffuse)));
        continuations.extend(block_bytes(&mesh_continuation_block(mesh, &mesh_name)));
    }
    let mut bytes = block_bytes(&header_block(declarations.len() as u32, continuations.len() as u32));
    bytes.extend(declarations);
    bytes.extend(continuations);
    let center = std::array::from_fn(|axis| (collected.minimum[axis] + collected.maximum[axis]) / 2.0);
    let square_extent = (0..3).map(|axis| (collected.maximum[axis] - collected.minimum[axis]).powi(2)).sum();
    U3d { bytes, center, square_extent }
}
