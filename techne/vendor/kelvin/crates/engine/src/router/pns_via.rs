// Port of KiCad 10.0.8 pcbnew/router/pns_via.h and pns_via.cpp.

use std::collections::BTreeMap;
use std::f64::consts::FRAC_1_SQRT_2;

use crate::geom::box2::Box2I;
use crate::geom::shape::ShapeRef;
use crate::geom::shape_circle::ShapeCircle;
use crate::geom::shape_line_chain::ShapeLineChain;
use crate::geom::V2;
use crate::settings::color4d::EdaColor;

use super::pns_debug_decorator::pns_dbg;
use super::pns_hole::Hole;
use super::pns_item::{ItemBase, ItemRef, NetHandle};
use super::pns_layerset::PnsLayerRange;
use super::pns_linked_item::UniqId;
use super::pns_node::{CollisionSearchOptions, NodeId, World};
use super::pns_router::RouterIface;
use super::pns_utils::octagonal_hull;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViaType {
    Through = 4,
    Buried = 3,
    Blind = 2,
    Microvia = 1,
    NotDefined = 0,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadDrillPostMachiningMode {
    Unknown,
    NotPostMachined,
    Counterbore,
    Countersink,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnconnectedLayerMode {
    KeepAll,
    StartEndOnly,
    RemoveAll,
    RemoveExceptStartAndEnd,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViaHandle {
    pub valid: bool,
    pub pos: V2,
    pub layers: PnsLayerRange,
    pub net: NetHandle,
}

impl ViaHandle {
    pub fn new(pos: V2, layers: PnsLayerRange, net: NetHandle) -> ViaHandle {
        ViaHandle { valid: true, pos, layers, net }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StackMode {
    Normal,
    FrontInnerBack,
    Custom,
}

#[derive(Debug)]
pub struct Via {
    pub base: ItemBase,
    pub uid: UniqId,
    pub stack_mode: StackMode,
    pub diameters: BTreeMap<i32, i32>,
    pub shapes: BTreeMap<i32, ShapeCircle>,
    pub drill: i32,
    pub pos: V2,
    pub via_type: ViaType,
    pub unconnected_layer_mode: UnconnectedLayerMode,
    pub is_free: bool,
    pub hole: Hole,
    pub hole_layers: PnsLayerRange,
    pub secondary_hole_layers: Option<PnsLayerRange>,
    pub secondary_drill: Option<i32>,
    pub primary_post_machining: Option<PadDrillPostMachiningMode>,
    pub secondary_post_machining: Option<PadDrillPostMachiningMode>,
    pub vvia: bool,
}

pub const ALL_LAYERS: i32 = 0;
pub const INNER_LAYERS: i32 = 1;

impl Default for Via {
    fn default() -> Via {
        let mut v = Via {
            base: ItemBase::default(),
            uid: 0,
            stack_mode: StackMode::Normal,
            diameters: BTreeMap::from([(0, 2)]),
            shapes: BTreeMap::new(),
            drill: 1,
            pos: V2::ZERO,
            via_type: ViaType::Through,
            unconnected_layer_mode: UnconnectedLayerMode::KeepAll,
            is_free: false,
            hole: Hole::make_circular_hole(V2::ZERO, 0, PnsLayerRange::default()),
            hole_layers: PnsLayerRange::default(),
            secondary_hole_layers: None,
            secondary_drill: None,
            primary_post_machining: None,
            secondary_post_machining: None,
            vvia: false,
        };
        v.set_hole(Hole::make_circular_hole(v.pos, v.drill / 2, PnsLayerRange::default()));
        v
    }
}

impl Clone for Via {
    fn clone(&self) -> Via {
        let mut v = Via {
            base: self.base.clone(),
            uid: self.uid,
            stack_mode: self.stack_mode,
            diameters: self.diameters.clone(),
            shapes: self.shapes.iter().map(|(l, s)| (*l, ShapeCircle::new(self.pos, s.radius()))).collect(),
            drill: self.drill,
            pos: self.pos,
            via_type: self.via_type,
            unconnected_layer_mode: self.unconnected_layer_mode,
            is_free: self.is_free,
            hole: Hole::make_circular_hole(self.pos, self.drill / 2, PnsLayerRange::default()),
            hole_layers: self.hole_layers,
            secondary_hole_layers: self.secondary_hole_layers,
            secondary_drill: self.secondary_drill,
            primary_post_machining: self.primary_post_machining,
            secondary_post_machining: self.secondary_post_machining,
            vvia: self.vvia,
        };
        v.hole.base.layers = v.hole_layers;
        v
    }
}

impl Via {
    pub fn new(pos: V2, layers: PnsLayerRange, diameter: i32, drill: i32, net: NetHandle, via_type: ViaType) -> Via {
        let mut v = Via {
            base: ItemBase { net, layers, ..ItemBase::default() },
            uid: 0,
            stack_mode: StackMode::Normal,
            diameters: BTreeMap::from([(0, diameter)]),
            shapes: BTreeMap::from([(0, ShapeCircle::new(pos, diameter / 2))]),
            drill,
            pos,
            via_type,
            unconnected_layer_mode: UnconnectedLayerMode::KeepAll,
            is_free: false,
            hole: Hole::make_circular_hole(pos, drill / 2, PnsLayerRange::default()),
            hole_layers: layers,
            secondary_hole_layers: None,
            secondary_drill: None,
            primary_post_machining: None,
            secondary_post_machining: None,
            vvia: false,
        };
        v.hole.base.layers = v.hole_layers;
        v
    }

    pub fn new_vvia(pos: V2, layer: i32, diameter: i32, net: NetHandle) -> Via {
        let mut v = Via::new(pos, PnsLayerRange::new(layer, layer), diameter, diameter / 2, net, ViaType::Through);
        v.base.is_virtual = true;
        v.vvia = true;
        v
    }

    pub fn set_stack_mode(&mut self, stack_mode: StackMode) {
        self.stack_mode = stack_mode;
    }

    pub fn effective_layer(&self, layer: i32) -> i32 {
        match self.stack_mode {
            StackMode::Normal => ALL_LAYERS,
            StackMode::FrontInnerBack => {
                let layers = self.base.layers;
                if layer == layers.start() || layer == layers.end() {
                    return layer;
                }
                if layers.start() + 1 < layers.end() {
                    return layers.start() + 1;
                }
                layers.start()
            }
            StackMode::Custom => {
                if self.base.layers.overlaps_layer(layer) { layer } else { self.base.layers.start() }
            }
        }
    }

    pub fn unique_shape_layers(&self) -> Vec<i32> {
        match self.stack_mode {
            StackMode::Normal => vec![ALL_LAYERS],
            StackMode::FrontInnerBack => vec![ALL_LAYERS, INNER_LAYERS, self.base.layers.end()],
            StackMode::Custom => (self.base.layers.start()..=self.base.layers.end()).collect(),
        }
    }

    pub fn set_pos(&mut self, pos: V2) {
        self.pos = pos;
        for shape in self.shapes.values_mut() {
            shape.set_center(pos);
        }
        self.hole.set_center(pos);
    }

    pub fn connects_layer(&self, layer: i32) -> bool {
        if self.unconnected_layer_mode == UnconnectedLayerMode::StartEndOnly {
            return layer == self.base.layers.start() || layer == self.base.layers.end();
        }
        self.base.layers.overlaps_layer(layer)
    }

    pub fn diameter(&self, layer: i32) -> i32 {
        let layer = self.effective_layer(layer);
        match self.diameters.get(&layer) {
            Some(d) => *d,
            None => *self.diameters.values().next().expect("via without diameters"),
        }
    }

    pub fn set_diameter(&mut self, layer: i32, diameter: i32) {
        let layer = self.effective_layer(layer);
        self.diameters.insert(layer, diameter);
        match self.shapes.get_mut(&layer) {
            Some(shape) => shape.set_radius(diameter / 2),
            None => {
                self.shapes.insert(layer, ShapeCircle::new(self.pos, diameter / 2));
            }
        }
    }

    pub fn padstack_matches(&self, other: &Via) -> bool {
        let my_layers = self.unique_shape_layers();
        let other_layers = other.unique_shape_layers();
        if !my_layers.iter().zip(other_layers.iter()).all(|(a, b)| a == b) || other_layers.len() < my_layers.len() {
            return false;
        }
        my_layers.iter().all(|i| self.diameter(*i) == other.diameter(*i))
    }

    pub fn set_drill(&mut self, drill: i32) {
        self.drill = drill;
        self.hole.set_radius(self.drill / 2);
    }

    pub fn set_hole_layers(&mut self, layers: PnsLayerRange) {
        self.hole_layers = layers;
        self.hole.base.layers = layers;
    }

    pub fn set_hole(&mut self, mut hole: Hole) {
        hole.base.layers = self.hole_layers;
        self.hole = hole;
    }

    pub fn has_hole(&self) -> bool {
        !self.vvia
    }

    pub fn shape(&self, layer: i32) -> Option<ShapeRef<'_>> {
        self.shapes.get(&self.effective_layer(layer)).map(ShapeRef::Circle)
    }

    pub fn clone_item(&self) -> Via {
        let mut v = Via::default();
        v.uid = self.uid;
        v.base.parent = self.base.parent;
        v.base.source_item = self.base.source_item;
        v.base.net = self.base.net;
        v.base.layers = self.base.layers;
        v.base.movable = self.base.movable;
        v.pos = self.pos;
        v.stack_mode = self.stack_mode;
        v.diameters = self.diameters.clone();
        v.drill = self.drill;
        for (layer, shape) in &self.shapes {
            v.shapes.insert(*layer, ShapeCircle::new(self.pos, shape.radius()));
        }
        v.set_hole_layers(self.hole_layers);
        v.unconnected_layer_mode = self.unconnected_layer_mode;
        v.secondary_hole_layers = self.secondary_hole_layers;
        v.secondary_drill = self.secondary_drill;
        v.primary_post_machining = self.primary_post_machining;
        v.secondary_post_machining = self.secondary_post_machining;
        v.set_hole(Hole::make_circular_hole(self.pos, self.drill / 2, PnsLayerRange::default()));
        v.base.rank = self.base.rank;
        v.base.marker = self.base.marker;
        v.base.routable = self.base.routable;
        v.via_type = self.via_type;
        v.is_free = self.is_free;
        v.base.is_virtual = self.base.is_virtual;
        v
    }

    pub fn hull(&self, clearance: i32, walkaround_thickness: i32, layer: i32, iface: Option<&dyn RouterIface>) -> ShapeLineChain {
        let cl = clearance + walkaround_thickness / 2;
        let mut width = self.diameter(layer);
        if iface.is_some_and(|i| !i.is_flashed_on_layer(ItemRef::from(self), layer)) {
            width = self.hole.radius() * 2;
        }
        octagonal_hull(
            self.pos - V2::new(width / 2, width / 2),
            V2::new(width, width),
            cl,
            ((2 * cl + width) as f64 * (1.0 - FRAC_1_SQRT_2)) as i32,
        )
    }

    pub fn changed_area(&self, other: &Via) -> Option<Box2I> {
        if other.pos == self.pos {
            return None;
        }
        let mut tmp = Box2I::default();
        for layer in self.unique_shape_layers() {
            tmp.merge(&self.shape(layer).expect("via shape").bbox(0));
        }
        for layer in other.unique_shape_layers() {
            tmp.merge(&other.shape(layer).expect("via shape").bbox(0));
        }
        Some(tmp)
    }

    pub fn make_handle(&self) -> ViaHandle {
        ViaHandle { valid: true, pos: self.pos, layers: self.base.layers, net: self.base.net }
    }

    pub fn pushout_force_from(&self, world: &World<'_>, other: ItemRef<'_>, force: &mut V2) -> bool {
        let this = ItemRef::from(self);
        let clearance = world.get_clearance(this, other, false);
        let mut element_force = V2::ZERO;
        for layer in this.relevant_shape_layers(&other) {
            let (Some(other_shape), Some(my_shape)) = (other.shape(layer), self.shape(layer)) else { continue };
            other_shape.collide_mtv(&my_shape, clearance, Some(&mut element_force));
            if element_force.squared_euclidean_norm() > force.squared_euclidean_norm() {
                *force = element_force;
            }
        }
        if let Some(hole) = this.hole().filter(|_| self.has_hole()) {
            let hole_clearance = world.get_clearance(hole, other, false);
            if hole_clearance >= 0 {
                for layer in hole.relevant_shape_layers(&other) {
                    let (Some(other_shape), Some(hole_shape)) = (other.shape(layer), hole.shape(layer)) else { continue };
                    let mut hole_force = V2::ZERO;
                    other_shape.collide_mtv(&hole_shape, hole_clearance, Some(&mut hole_force));
                    if hole_force.squared_euclidean_norm() > force.squared_euclidean_norm() {
                        *force = hole_force;
                    }
                }
            }
        }
        *force != V2::ZERO
    }

    pub fn pushout_force(
        &self,
        world: &World<'_>,
        node: NodeId,
        direction: V2,
        force: &mut V2,
        collision_mask: i32,
        max_iterations: i32,
    ) -> bool {
        let mut iter = 0;
        let mut mv = self.clone();
        let mut total_force = V2::ZERO;
        let dbg = pns_dbg(world.iface().and_then(|i| i.get_debug_decorator()));
        if let Some(dbg) = dbg {
            dbg.add_point(self.pos, EdaColor::Yellow, 100000, &format!("via-force-init-pos, iter {max_iterations}"));
        }

        while iter < max_iterations {
            let opt = CollisionSearchOptions {
                limit_count: 1,
                kind_mask: collision_mask,
                use_clearance_epsilon: false,
                ..CollisionSearchOptions::default()
            };
            let Some(obs) = world.check_colliding_opts(node, ItemRef::from(&mv), &opt) else { break };

            let mut f = V2::ZERO;
            let obstacle = world.resolve(obs.item, ItemRef::from(&mv));
            let coll_found = mv.pushout_force_from(world, obstacle, &mut f);
            if !coll_found {
                return false;
            }

            let threshold = self.diameter(self.effective_layer(0)) / 4;
            let force_mag = f.euclidean_norm();

            if iter > max_iterations / 2 && force_mag > threshold {
                let l = direction.resize(threshold);
                total_force += l;
                let mut ff = ShapeLineChain::new();
                ff.append(mv.pos, false);
                ff.append(mv.pos + l, false);
                mv.set_pos(mv.pos + l);
                if let Some(dbg) = dbg {
                    dbg.add_shape(ShapeRef::LineChain(&ff), EdaColor::Yellow, 100000, "via-force-lead");
                }
            } else {
                if force_mag > threshold {
                    f = f.resize(threshold);
                }
                total_force += f;
                let mut ff = ShapeLineChain::new();
                ff.append(mv.pos, false);
                ff.append(mv.pos + f, false);
                mv.set_pos(mv.pos + f);
                if let Some(dbg) = dbg {
                    dbg.add_shape(ShapeRef::LineChain(&ff), EdaColor::White, 100000, "via-force-coll");
                }
            }
            iter += 1;
        }

        if iter == max_iterations {
            return false;
        }
        if let Some(dbg) = dbg {
            dbg.add_point(self.pos + total_force, EdaColor::White, 1000000, "via-force-new");
        }
        *force = total_force;
        true
    }

}
