// Port of KiCad 10.0.8 3d-viewer/3d_rendering/raytracing/shapes3D/object_3d.cpp (OBJECT_3D). The object classes of
// shapes3D are the variants of `Shape3d`; each variant file holds its geometry and its tests.

use std::sync::Arc;

use crate::model3d::glm::Vec3;

use kelvin_engine::pcb::model3d::viewer::board_item_ref::BoardItemRef;

use super::bbox_3d::BoundingBox3d;
use super::hit_info::HitInfo;
use super::material::{Material, MaterialDefaults};
use super::ray::Ray;
use super::shapes_3d::cylinder::Cylinder;
use super::shapes_3d::dummy_block::DummyBlock;
use super::shapes_3d::frustum::TruncatedCone;
use super::shapes_3d::layer_item::LayerItem;
use super::shapes_3d::plane::XyPlane;
use super::shapes_3d::round_segment::RoundSegment;
use super::shapes_3d::triangle::Triangle;

#[derive(Debug, Clone)]
pub enum Shape3d {
    Cylinder(Cylinder),
    LayerItem(LayerItem),
    RoundSegment(RoundSegment),
    DummyBlock(DummyBlock),
    XyPlane(XyPlane),
    Triangle(Triangle),
    TruncatedCone(TruncatedCone),
}

#[derive(Debug, Clone)]
pub struct Object3d {
    pub shape: Shape3d,
    pub bbox: BoundingBox3d,
    pub centroid: Vec3,
    pub material: Arc<Material>,
    pub model_transparency: f32,
    pub board_item: Option<BoardItemRef>,
}

impl Object3d {
    pub fn new(shape: Shape3d, bbox: BoundingBox3d, centroid: Vec3) -> Object3d {
        Object3d { shape, bbox, centroid, material: Arc::new(Material::default_material(&MaterialDefaults::default())), model_transparency: 0.0, board_item: None }
    }

    pub fn set_material(&mut self, material: Arc<Material>) {
        self.model_transparency = material.transparency;
        self.material = material;
    }

    pub fn set_color(&mut self, color: Vec3) {
        match &mut self.shape {
            Shape3d::Cylinder(cylinder) => cylinder.diffuse_color = color,
            Shape3d::LayerItem(item) => item.diffuse_color = color,
            Shape3d::RoundSegment(segment) => segment.diffuse_color = color,
            Shape3d::DummyBlock(block) => block.diffuse_color = color,
            Shape3d::XyPlane(plane) => plane.diffuse_color = color,
            Shape3d::Triangle(triangle) => triangle.set_color(color),
            Shape3d::TruncatedCone(cone) => cone.diffuse_color = color,
        }
    }

    pub fn diffuse_color(&self, hit_info: &HitInfo) -> Vec3 {
        match &self.shape {
            Shape3d::Cylinder(cylinder) => cylinder.diffuse_color,
            Shape3d::LayerItem(item) => item.diffuse_color,
            Shape3d::RoundSegment(segment) => segment.diffuse_color,
            Shape3d::DummyBlock(block) => block.diffuse_color,
            Shape3d::XyPlane(plane) => plane.diffuse_color,
            Shape3d::Triangle(triangle) => triangle.diffuse_color(hit_info),
            Shape3d::TruncatedCone(cone) => cone.diffuse_color,
        }
    }

    pub fn intersects(&self, bbox: &BoundingBox3d) -> bool {
        match &self.shape {
            Shape3d::LayerItem(item) => item.intersects(self, bbox),
            _ => self.bbox.intersects(bbox),
        }
    }

    pub fn intersect(&self, index: usize, ray: &Ray, hit_info: &mut HitInfo) -> bool {
        match &self.shape {
            Shape3d::Cylinder(cylinder) => cylinder.intersect(self, index, ray, hit_info),
            Shape3d::LayerItem(item) => item.intersect(self, index, ray, hit_info),
            Shape3d::RoundSegment(segment) => segment.intersect(self, index, ray, hit_info),
            Shape3d::DummyBlock(block) => block.intersect(self, index, ray, hit_info),
            Shape3d::XyPlane(plane) => plane.intersect(self, index, ray, hit_info),
            Shape3d::Triangle(triangle) => triangle.intersect(self, index, ray, hit_info),
            Shape3d::TruncatedCone(cone) => cone.intersect(self, index, ray, hit_info),
        }
    }

    pub fn intersect_p(&self, ray: &Ray, max_distance: f32) -> bool {
        match &self.shape {
            Shape3d::Cylinder(cylinder) => cylinder.intersect_p(self, ray, max_distance),
            Shape3d::LayerItem(item) => item.intersect_p(self, ray, max_distance),
            Shape3d::RoundSegment(segment) => segment.intersect_p(self, ray, max_distance),
            Shape3d::DummyBlock(block) => block.intersect_p(self, ray, max_distance),
            Shape3d::XyPlane(plane) => plane.intersect_p(ray, max_distance),
            Shape3d::Triangle(triangle) => triangle.intersect_p(ray, max_distance),
            Shape3d::TruncatedCone(cone) => cone.intersect_p(ray, max_distance),
        }
    }
}
