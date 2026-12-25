// Port of KiCad 10.0.8 3d-viewer/3d_rendering/raytracing/shapes3D/dummy_block_3d.cpp.

use crate::model3d::glm::Vec3;
use crate::model3d::raytracing::bbox_3d::BoundingBox3d;
use crate::model3d::raytracing::hit_info::HitInfo;
use crate::model3d::raytracing::object_3d::{Object3d, Shape3d};
use crate::model3d::raytracing::ray::Ray;

#[derive(Debug, Clone)]
pub struct DummyBlock {
    pub diffuse_color: Vec3,
}

impl DummyBlock {
    pub fn object(bbox: &BoundingBox3d) -> Object3d {
        Object3d::new(Shape3d::DummyBlock(DummyBlock { diffuse_color: [0.0; 3] }), *bbox, bbox.center())
    }

    pub fn intersect(&self, object: &Object3d, index: usize, ray: &Ray, hit_info: &mut HitInfo) -> bool {
        let Some(t) = object.bbox.intersect(ray) else { return false };
        if t < hit_info.t_hit {
            hit_info.t_hit = t;
            hit_info.hit_point = ray.at(t);
            hit_info.hit_normal = if ray.dir_is_neg[2] { [0.0, 0.0, 1.0] } else { [0.0, 0.0, -1.0] };
            let mut normal = hit_info.hit_normal;
            object.material.generate(&mut normal, ray, hit_info);
            hit_info.hit_normal = normal;
            hit_info.hit_object = Some(index);
            return true;
        }
        false
    }

    pub fn intersect_p(&self, object: &Object3d, ray: &Ray, max_distance: f32) -> bool {
        object.bbox.intersect(ray).is_some_and(|t| t < max_distance)
    }
}
