// Port of KiCad 10.0.8 3d-viewer/3d_rendering/raytracing/shapes3D/plane_3d.cpp (XY_PLANE).

use crate::model3d::glm::Vec3;
use crate::model3d::raytracing::bbox_3d::BoundingBox3d;
use crate::model3d::raytracing::hit_info::HitInfo;
use crate::model3d::raytracing::object_3d::{Object3d, Shape3d};
use crate::model3d::raytracing::ray::Ray;

#[derive(Debug, Clone)]
pub struct XyPlane {
    pub center_point: Vec3,
    pub xsize: f32,
    pub ysize: f32,
    pub diffuse_color: Vec3,
}

impl XyPlane {
    pub fn from_center(center_point: Vec3, xsize: f32, ysize: f32) -> Object3d {
        let bbox = BoundingBox3d::new(
            [center_point[0] - xsize / 2.0, center_point[1] - ysize / 2.0, center_point[2]],
            [center_point[0] + xsize / 2.0, center_point[1] + ysize / 2.0, center_point[2]],
        );
        Object3d::new(Shape3d::XyPlane(XyPlane { center_point, xsize, ysize, diffuse_color: [0.0; 3] }), bbox, center_point)
    }

    fn hit_distance(&self, ray: &Ray, limit: f32) -> Option<f32> {
        let t = (self.center_point[2] - ray.origin[2]) * ray.inv_dir[2];
        if t < f32::EPSILON || t >= limit {
            return None;
        }
        let v_su = t * ray.dir[0] + ray.origin[0] - self.center_point[0];
        if v_su < -self.xsize || v_su > self.xsize {
            return None;
        }
        let v_sv = t * ray.dir[1] + ray.origin[1] - self.center_point[1];
        if v_sv < -self.ysize || v_sv > self.ysize {
            return None;
        }
        Some(t)
    }

    pub fn intersect(&self, object: &Object3d, index: usize, ray: &Ray, hit_info: &mut HitInfo) -> bool {
        let Some(t) = self.hit_distance(ray, hit_info.t_hit) else { return false };
        hit_info.t_hit = t;
        hit_info.hit_point = ray.at(t);
        hit_info.hit_object = Some(index);
        hit_info.hit_normal = if ray.dir_is_neg[2] { [0.0, 0.0, 1.0] } else { [0.0, 0.0, -1.0] };
        let mut normal = hit_info.hit_normal;
        object.material.generate(&mut normal, ray, hit_info);
        hit_info.hit_normal = normal;
        true
    }

    pub fn intersect_p(&self, ray: &Ray, max_distance: f32) -> bool {
        self.hit_distance(ray, max_distance).is_some()
    }
}
