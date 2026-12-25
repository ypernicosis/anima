// Port of KiCad 10.0.8 pcbnew/exporters/exporter_vrml.cpp (the model transform of
// EXPORTER_PCB_VRML::ExportVrmlFootprint).

use std::f64::consts::PI;

use crate::geom::eda_angle::EdaAngle;
use crate::geom::trigo::rotate_point_d;
use crate::geom::vector2d::V2D;
use crate::pcb::board::Board;
use crate::pcb::footprint::{Footprint, Model3d, FP_SMD, FP_THROUGH_HOLE};
use crate::pcb::layer::B_CU;

const IU_PER_MM: f64 = 1e6;
const MM_PER_IU: f64 = 1.0 / IU_PER_MM;

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ModelInstance {
    pub footprint: usize,
    pub reference: String,
    pub filename: String,
    pub unspecified: bool,
    pub dnp: bool,
    pub rotation_axis: [f64; 3],
    pub rotation_angle: f64,
    pub translation: [f64; 3],
    pub scale: [f64; 3],
    pub opacity: f64,
}

fn build_quat(x: f64, y: f64, z: f64, a: f64) -> [f64; 4] {
    let sina = (a / 2.0).sin();
    [x * sina, y * sina, z * sina, (a / 2.0).cos()]
}

fn compose_quat(q1: [f64; 4], q2: [f64; 4]) -> [f64; 4] {
    [
        q2[3] * q1[0] + q2[0] * q1[3] + q2[1] * q1[2] - q2[2] * q1[1],
        q2[3] * q1[1] + q2[1] * q1[3] + q2[2] * q1[0] - q2[0] * q1[2],
        q2[3] * q1[2] + q2[2] * q1[3] + q2[0] * q1[1] - q2[1] * q1[0],
        q2[3] * q1[3] - q2[0] * q1[0] - q2[1] * q1[1] - q2[2] * q1[2],
    ]
}

fn deg2rad(degrees: f64) -> f64 {
    degrees * PI / 180.0
}

pub fn model_rotation(footprint: &Footprint, model: &Model3d) -> [f64; 4] {
    let (mut rotx, mut roty, mut rotz) = (-model.rotation[0], -model.rotation[1], -model.rotation[2]);
    if footprint.layer == B_CU {
        rotx += 180.0;
        roty = -roty;
        rotz = -rotz;
    }
    let mut q = compose_quat(build_quat(1.0, 0.0, 0.0, deg2rad(rotx)), build_quat(0.0, 1.0, 0.0, deg2rad(roty)));
    q = compose_quat(q, build_quat(0.0, 0.0, 1.0, deg2rad(rotz)));
    q = compose_quat(q, build_quat(0.0, 0.0, 1.0, footprint.orient.as_radians()));
    let angle = q[3].acos() * 2.0;
    let s = (angle / 2.0).sin();
    [q[0] / s, q[1] / s, q[2] / s, angle]
}

pub fn model_offset(footprint: &Footprint, model: &Model3d) -> [f64; 3] {
    let offset_factor = f64::from(1000.0_f32) * (IU_PER_MM * 0.0254) / f64::from(25.4_f32);
    let mut offset = V2D::new(model.offset[0] * offset_factor, model.offset[1] * offset_factor);
    let mut offset_z = model.offset[2] * offset_factor;
    if footprint.layer == B_CU {
        offset_z = -offset_z;
    } else {
        offset.y = -offset.y;
    }
    rotate_point_d(&mut offset, EdaAngle::degrees(footprint.orient.0));
    [offset.x + f64::from(footprint.pos.x), offset.y + f64::from(footprint.pos.y), offset_z]
}

pub fn model_instances(board: &Board, origin_mm: (f64, f64)) -> Vec<ModelInstance> {
    let brd_thickness = f64::from(board.design.board_thickness) * MM_PER_IU;
    let half_thickness = brd_thickness / 2.0;
    let last = f64::from(board.copper_layer_count - 1);
    let bottom_z = half_thickness - brd_thickness * last / last;
    let mut instances = Vec::new();
    for (index, footprint) in board.footprints.iter().enumerate() {
        for model in footprint.models.iter().filter(|m| m.show) {
            let rot = model_rotation(footprint, model);
            let (rotation_axis, rotation_angle) = if rot[3].abs() > 0.0001745 { ([rot[0], rot[1], rot[2]], rot[3]) } else { ([0.0, 0.0, 1.0], 0.0) };
            let offset = model_offset(footprint, model);
            let layer_z = if footprint.layer == B_CU { bottom_z } else { half_thickness };
            instances.push(ModelInstance {
                footprint: index,
                reference: footprint.reference().to_string(),
                filename: model.filename.clone(),
                unspecified: footprint.attributes & (FP_THROUGH_HOLE | FP_SMD) == 0,
                dnp: footprint.is_dnp(),
                rotation_axis,
                rotation_angle,
                translation: [offset[0] * MM_PER_IU - origin_mm.0, -offset[1] * MM_PER_IU + origin_mm.1, offset[2] * MM_PER_IU + layer_z],
                scale: model.scale,
                opacity: model.opacity,
            });
        }
    }
    instances
}
