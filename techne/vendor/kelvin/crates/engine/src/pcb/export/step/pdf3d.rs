// Port of KiCad 10.0.8 pcbnew/exporters/step/step_pcb_model.cpp (WritePDF) and common/plotters/PDF_plotter.cpp (CreateC2WMatrixFromAngles).

use super::model::Body;
use super::u3d::write_u3d;
use crate::geom::{V2, V2D};
use crate::pcb::export::DateTime;
use crate::plot::pdf::PdfPlotter;
use crate::plot::pdf_document::Pdf3dView;
use crate::plot::plotter::{PageSettings, Plotter};

const DEGREES_TO_RADIANS: f32 = 0.017_453_292_519_943_295_769_236_907_684_89;
const FIELD_OF_VIEW_DEGREES: f32 = 16.5;

fn camera_to_world(target: [f64; 3], distance: f32, yaw_degrees: f32, pitch_degrees: f32, roll_degrees: f32) -> [f32; 12] {
    let (yaw, pitch, roll) = (yaw_degrees * DEGREES_TO_RADIANS, pitch_degrees * DEGREES_TO_RADIANS, roll_degrees * DEGREES_TO_RADIANS);
    let (sin_yaw, cos_yaw) = (yaw.sin(), yaw.cos());
    let (sin_pitch, cos_pitch) = (pitch.sin(), pitch.cos());
    let (sin_roll, cos_roll) = (roll.sin(), roll.cos());
    let columns: [[f32; 3]; 3] = [
        [cos_yaw * cos_roll + sin_yaw * sin_pitch * sin_roll, sin_roll * cos_pitch, -sin_yaw * cos_roll + cos_yaw * sin_pitch * sin_roll],
        [-cos_yaw * sin_roll + sin_yaw * sin_pitch * cos_roll, cos_roll * cos_pitch, sin_roll * sin_yaw + cos_yaw * sin_pitch * cos_roll],
        [sin_yaw * cos_pitch, -sin_pitch, cos_yaw * cos_pitch],
    ];
    let offset = columns[2].map(|component| component * distance);
    let mut result = [0.0f32; 12];
    for (column, values) in columns.iter().enumerate() {
        result[column * 3..column * 3 + 3].copy_from_slice(values);
    }
    for axis in 0..3 {
        result[9 + axis] = target[axis] as f32 - offset[axis];
    }
    result
}

pub fn write_pdf(bodies: &[Body], origin: V2, file_name: &str) -> Vec<u8> {
    let u3d = write_u3d(bodies, origin);
    let date = DateTime::now();
    let mut pdf = PdfPlotter::new();
    pdf.creation_date = format!("D:{:04}:{:02}:{:02}:{:02}:{:02}:{:02}", date.year, date.month, date.day, date.hour, date.minute, date.second);
    pdf.export_3d_mode = true;
    pdf.set_color_mode(true);
    pdf.set_creator("Mark's awesome 3d exporter");
    pdf.base.filename = file_name.to_string();
    pdf.base.page_info = PageSettings { size_mils: V2D { x: 16535.0, y: 11693.0 }, type_name: "A3".to_string(), portrait: false };
    pdf.start_plot_named("1", "3D Model");
    let distance = (u3d.square_extent.sqrt() * 3.0) as f32;
    let view = |name: &'static str, yaw: f32, pitch: f32, roll: f32| Pdf3dView { name, camera_matrix: camera_to_world(u3d.center, distance, yaw, pitch, roll), camera_center: distance, fov: FIELD_OF_VIEW_DEGREES };
    let views = [view("Default", 180.0, -75.0, 25.0), view("Top", 180.0, 0.0, 0.0), view("Bottom", 0.0, 0.0, 0.0), view("Front", 90.0, -90.0, 90.0)];
    pdf.plot_3d_model(&u3d.bytes, &views);
    pdf.end_plot();
    pdf.output
}
