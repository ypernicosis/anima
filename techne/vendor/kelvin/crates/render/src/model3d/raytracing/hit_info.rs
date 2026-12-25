// Port of KiCad 10.0.8 3d-viewer/3d_rendering/raytracing/hitinfo.h.

use crate::model3d::glm::Vec3;

#[derive(Debug, Clone, Copy)]
pub struct HitInfo {
    pub hit_normal: Vec3,
    pub t_hit: f32,
    pub hit_object: Option<usize>,
    pub uv: [f32; 2],
    pub acc_node_info: u32,
    pub hit_point: Vec3,
    pub shadow_factor: f32,
}

impl Default for HitInfo {
    fn default() -> HitInfo {
        HitInfo { hit_normal: [0.0; 3], t_hit: 0.0, hit_object: None, uv: [0.0; 2], acc_node_info: 0, hit_point: [0.0; 3], shadow_factor: 0.0 }
    }
}
