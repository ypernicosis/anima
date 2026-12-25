// Port of KiCad 10.0.8 plugins/3d/oce/loadmodel.cpp (readIGES and processFace), with truck-meshalgo in place of
// OpenCASCADE: every IGES face is drawn from both sides, as KiCad does for IGES (renderBoth).

mod faces;
mod geometry;
mod records;
#[cfg(test)]
mod tests;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

use super::sg::Scene;
use super::step::{check_finite, mesh_piece, Compressed, Extent, Meshes, StepError};
use geometry::Builder;

pub fn load_iges(path: &Path) -> Result<Scene, StepError> {
    let bytes = std::fs::read(path).map_err(|_| StepError::Unreadable)?;
    load_text(&String::from_utf8_lossy(&bytes))
}

fn load_text(text: &str) -> Result<Scene, StepError> {
    catch_unwind(AssertUnwindSafe(|| build(text))).unwrap_or(Err(StepError::Geometry))
}

fn build(text: &str) -> Result<Scene, StepError> {
    let iges = records::parse(text)?;
    let faces = Builder { iges: &iges }.faces();
    let mut whole = Compressed { vertices: Vec::new(), edges: Vec::new(), faces: Vec::new() };
    for face in &faces {
        let shift = whole.vertices.len();
        whole.vertices.extend(&face.piece.vertices);
        whole.edges.extend(face.piece.edges.iter().map(|edge| truck_topology::compress::CompressedEdge { vertices: (edge.vertices.0 + shift, edge.vertices.1 + shift), curve: edge.curve.clone() }));
    }
    check_finite(&whole)?;
    let extent = Extent::of(&whole, false);
    let tolerance = extent.tolerance();
    let scale = iges.millimetres_per_unit;
    let mut meshes = Meshes::default();
    for mut face in faces {
        let Some((corners, triangles)) = mesh_piece(&mut face.piece, &extent, tolerance) else { continue };
        let positions: Vec<[f64; 3]> = corners.iter().map(|corner| corner.map(|c| c * scale)).collect();
        meshes.push(face.colour, &positions, &triangles, true);
    }
    meshes.into_scene()
}
