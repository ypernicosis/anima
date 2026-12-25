// Port of KiCad 10.0.8 3d-viewer/3d_rendering/raytracing/accelerators/container_3d.cpp (CONTAINER_3D_BASE and
// CONTAINER_3D).

use super::bbox_3d::BoundingBox3d;
use super::hit_info::HitInfo;
use super::object_3d::Object3d;
use super::ray::Ray;

#[derive(Debug, Clone, Default)]
pub struct Container3d {
    pub objects: Vec<Object3d>,
    pub bbox: BoundingBox3d,
}

impl Container3d {
    pub fn new() -> Container3d {
        Container3d::default()
    }

    pub fn add(&mut self, object: Object3d) {
        self.bbox.union(&object.bbox);
        self.objects.push(object);
    }

    pub fn clear(&mut self) {
        self.objects.clear();
        self.bbox = BoundingBox3d::reset();
    }

    pub fn intersect(&self, ray: &Ray, hit_info: &mut HitInfo) -> bool {
        if !self.bbox.hits(ray) {
            return false;
        }
        let mut hitted = false;
        for (index, object) in self.objects.iter().enumerate() {
            if object.intersect(index, ray, hit_info) {
                hitted = true;
            }
        }
        hitted
    }

    pub fn intersect_p(&self, ray: &Ray, max_distance: f32) -> bool {
        self.objects.iter().any(|object| object.intersect_p(ray, max_distance))
    }
}
