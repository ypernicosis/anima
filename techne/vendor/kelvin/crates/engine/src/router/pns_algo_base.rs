// Port of KiCad 10.0.8 pcbnew/router/pns_algo_base.h and pns_algo_base.cpp.

use crate::geom::box2::Box2I;

use super::pns_node::World;
use super::pns_routing_settings::RoutingSettings;

pub struct AlgoCtx<'a, 'r> {
    pub world: &'a mut World<'r>,
    pub settings: &'a RoutingSettings,
    pub visible_view_area: Box2I,
    pub failure_reason: &'a mut String,
}

impl AlgoCtx<'_, '_> {
    pub fn settings(&self) -> &RoutingSettings {
        self.settings
    }

    pub fn visible_view_area(&self) -> &Box2I {
        &self.visible_view_area
    }

    pub fn set_failure_reason(&mut self, reason: &str) {
        *self.failure_reason = reason.to_string();
    }
}
