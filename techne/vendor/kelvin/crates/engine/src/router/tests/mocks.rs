// Port of KiCad 10.0.8 qa/tests/pcbnew/test_pns_basics.cpp (MOCK_RULE_RESOLVER, NETCODE_RULE_RESOLVER,
// MOCK_PNS_KICAD_IFACE) and pcbnew/router/pns_kicad_iface.cpp (PNS_KICAD_IFACE_BASE::IsFlashedOnLayer).

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;

use crate::geom::shape_line_chain::ShapeLineChain;
use crate::geom::vector2d::V2D;
use crate::geom::V2;
use crate::router::pns_debug_decorator::DebugDecorator;
use crate::router::pns_item::{BoardItemRef, Item, ItemId, ItemRef, NetHandle, HOLE_T};
use crate::router::pns_itemset::ItemSet;
use crate::router::pns_layerset::PnsLayerRange;
use crate::router::pns_node::{Constraint, ConstraintType, NodeId, RuleResolver, World};
use crate::router::pns_router::RouterIface;
use crate::router::pns_sizes_settings::SizesSettings;
use crate::router::pns_solid::Solid;
use crate::settings::layer_ids::{EDGE_CUTS, MARGIN, PCB_LAYER_ID_COUNT};

fn is_copper(_item: Option<ItemRef<'_>>) -> bool {
    true
}

fn is_hole(item: Option<ItemRef<'_>>) -> bool {
    item.is_some_and(|i| i.of_kind(HOLE_T))
}

fn is_edge(item: Option<ItemRef<'_>>) -> bool {
    item.and_then(|i| i.board_item()).is_some_and(|p| p.layer == EDGE_CUTS || p.layer == MARGIN)
}

pub struct MockRuleResolver {
    pub default_clearance: Cell<i32>,
    pub default_hole2hole: Cell<i32>,
    pub default_hole2copper: Cell<i32>,
    pub default_physical_clearance: Cell<i32>,
    pub default_physical_hole_clearance: Cell<i32>,
    pub has_user_physical_rules: Cell<bool>,
    pub netcode_from_handle: bool,
    pub dp_nets: Option<(NetHandle, NetHandle)>,
    clearance_epsilon: i32,
}

impl Default for MockRuleResolver {
    fn default() -> MockRuleResolver {
        MockRuleResolver {
            default_clearance: Cell::new(200000),
            default_hole2hole: Cell::new(220000),
            default_hole2copper: Cell::new(210000),
            default_physical_clearance: Cell::new(0),
            default_physical_hole_clearance: Cell::new(0),
            has_user_physical_rules: Cell::new(false),
            netcode_from_handle: false,
            dp_nets: None,
            clearance_epsilon: 10,
        }
    }
}

impl MockRuleResolver {
    pub fn netcode() -> MockRuleResolver {
        MockRuleResolver { netcode_from_handle: true, ..MockRuleResolver::default() }
    }

    pub fn diff_pair(net_p: NetHandle, net_n: NetHandle) -> MockRuleResolver {
        MockRuleResolver { dp_nets: Some((net_p, net_n)), ..MockRuleResolver::default() }
    }

    fn query_max(&self, ty: ConstraintType, a: ItemRef<'_>, b: Option<ItemRef<'_>>, layer: i32, rv: &mut i32) {
        let mut constraint = Constraint::default();
        if self.query_constraint(ty, Some(a), b, layer, &mut constraint) && constraint.value.min() > *rv {
            *rv = constraint.value.min();
        }
    }
}

impl RuleResolver for MockRuleResolver {
    fn clearance(&self, a: ItemRef<'_>, b: Option<ItemRef<'_>>, _use_clearance_epsilon: bool) -> i32 {
        let mut rv = 0;

        let layers = match b {
            None => a.layers(),
            Some(b) if is_edge(Some(a)) => b.layers(),
            Some(b) if is_edge(Some(b)) => a.layers(),
            Some(b) => a.layers().intersection(&b.layers()),
        };
        let layers = layers.intersection(&PnsLayerRange::new(0, PCB_LAYER_ID_COUNT - 1));

        let same_net = b.is_some_and(|b| !a.net().is_null() && a.net() == b.net());
        let free_pad = b.is_some_and(|b| a.is_free_pad() || b.is_free_pad());

        for layer in layers.start()..=layers.end() {
            if !same_net && !free_pad {
                if is_hole(Some(a)) && is_hole(b) {
                    self.query_max(ConstraintType::HoleToHole, a, b, layer, &mut rv);
                } else if is_hole(Some(a)) || is_hole(b) {
                    self.query_max(ConstraintType::HoleClearance, a, b, layer, &mut rv);
                } else if is_copper(Some(a)) && (b.is_none() || is_copper(b)) {
                    self.query_max(ConstraintType::Clearance, a, b, layer, &mut rv);
                } else if is_edge(Some(a)) || is_edge(b) {
                    self.query_max(ConstraintType::EdgeClearance, a, b, layer, &mut rv);
                }
            }

            if is_hole(Some(a)) || is_hole(b) {
                self.query_max(ConstraintType::PhysicalHoleClearance, a, b, layer, &mut rv);
            }

            self.query_max(ConstraintType::PhysicalClearance, a, b, layer, &mut rv);
        }

        if (same_net || free_pad) && rv == 0 {
            rv = -1;
        }
        rv
    }

    fn has_user_defined_physical_constraint(&self) -> bool {
        self.has_user_physical_rules.get()
    }

    fn dp_coupled_net(&self, net: NetHandle) -> NetHandle {
        match self.dp_nets {
            Some((p, n)) if net == p => n,
            Some((p, n)) if net == n => p,
            _ => NetHandle::NULL,
        }
    }

    fn dp_net_polarity(&self, net: NetHandle) -> i32 {
        if self.dp_nets.is_some_and(|(p, _)| net == p) { 1 } else { -1 }
    }

    fn dp_net_pair(&self, item: ItemRef<'_>, net_p: &mut NetHandle, net_n: &mut NetHandle) -> bool {
        let net = item.net();
        let coupled = self.dp_coupled_net(net);
        if coupled.is_null() {
            return false;
        }
        if self.dp_net_polarity(net) == 1 {
            *net_p = net;
            *net_n = coupled;
        } else {
            *net_p = coupled;
            *net_n = net;
        }
        true
    }

    fn net_code(&self, net: NetHandle) -> i32 {
        if self.netcode_from_handle && !net.is_null() { 1 } else { -1 }
    }

    fn net_name(&self, _net: NetHandle) -> String {
        String::new()
    }

    fn is_in_net_tie(&self, _a: ItemRef<'_>) -> bool {
        false
    }

    fn is_net_tie_exclusion(&self, _item: ItemRef<'_>, _collision_pos: V2, _colliding_item: ItemRef<'_>) -> bool {
        false
    }

    fn is_drilled_hole(&self, _item: ItemRef<'_>) -> bool {
        false
    }

    fn is_non_plated_slot(&self, _item: ItemRef<'_>) -> bool {
        false
    }

    fn is_keepout(&self, _obstacle: ItemRef<'_>, _item: ItemRef<'_>, _enforce: &mut bool) -> bool {
        false
    }

    fn query_constraint(
        &self,
        ty: ConstraintType,
        _item_a: Option<ItemRef<'_>>,
        _item_b: Option<ItemRef<'_>>,
        _layer: i32,
        constraint: &mut Constraint,
    ) -> bool {
        let cl = match ty {
            ConstraintType::Clearance => self.default_clearance.get(),
            ConstraintType::HoleToHole => self.default_hole2hole.get(),
            ConstraintType::HoleClearance => self.default_hole2copper.get(),
            ConstraintType::PhysicalClearance => {
                if self.default_physical_clearance.get() == 0 {
                    return false;
                }
                self.default_physical_clearance.get()
            }
            ConstraintType::PhysicalHoleClearance => {
                if self.default_physical_hole_clearance.get() == 0 {
                    return false;
                }
                self.default_physical_hole_clearance.get()
            }
            _ => return false,
        };
        constraint.ty = ty;
        constraint.value.set_min(cl);
        true
    }

    fn clearance_epsilon(&self) -> i32 {
        self.clearance_epsilon
    }
}

pub struct MockIface<'a> {
    pub resolver: &'a MockRuleResolver,
    pub sync_items: Vec<Item>,
    pub displayed: RefCell<Vec<(i32, bool)>>,
}

impl MockIface<'_> {
    pub fn new(resolver: &MockRuleResolver) -> MockIface<'_> {
        MockIface { resolver, sync_items: Vec::new(), displayed: RefCell::new(Vec::new()) }
    }
}

impl RouterIface for MockIface<'_> {
    fn sync_world(&self, world: &mut World<'_>, node: NodeId) {
        world.set_max_clearance(node, 10000000);

        for item in &self.sync_items {
            world.add_raw(node, item.clone_item());
        }
    }

    fn add_item(&self, _item: ItemRef<'_>) -> Option<BoardItemRef> {
        None
    }

    fn update_item(&self, _item: ItemRef<'_>) {}

    fn remove_item(&self, _item: ItemRef<'_>) {}

    fn is_any_layer_visible(&self, _layer: &PnsLayerRange) -> bool {
        true
    }

    fn is_item_visible(&self, _item: ItemRef<'_>) -> bool {
        true
    }

    fn is_flashed_on_layer(&self, item: ItemRef<'_>, layer: i32) -> bool {
        if layer < 0 {
            return true;
        }
        if let Some(via) = item.as_via() {
            return via.connects_layer(layer);
        }
        item.layers().overlaps_layer(layer)
    }

    fn is_flashed_on_layer_range(&self, item: ItemRef<'_>, layer: &PnsLayerRange) -> bool {
        let test = item.layers().intersection(layer);
        if let Some(via) = item.as_via() {
            return (test.start()..=test.end()).any(|l| via.connects_layer(l));
        }
        test.start() <= test.end()
    }

    fn is_pns_copper_layer(&self, _pns_layer: i32) -> bool {
        true
    }

    fn display_item(&self, item: ItemRef<'_>, _clearance: i32, _edit: bool, _flags: i32) {
        self.displayed.borrow_mut().push((item.kind(), item.shape(-1).is_some()));
    }

    fn display_path_line(&self, _line: &ShapeLineChain, _importance: i32) {}

    fn display_ratline(&self, _ratline: &ShapeLineChain, _net: NetHandle) {}

    fn hide_item(&self, _item: ItemRef<'_>) {}

    fn commit(&self) {}

    fn import_sizes(
        &self,
        _world: &World<'_>,
        _sizes: &mut SizesSettings,
        _start_item: Option<ItemRef<'_>>,
        _net: NetHandle,
        _start_position: V2D,
    ) -> bool {
        false
    }

    fn stackup_height(&self, _first_layer: i32, _second_layer: i32) -> i32 {
        0
    }

    fn erase_view(&self) {}

    fn get_net_code(&self, _net: NetHandle) -> i32 {
        -1
    }

    fn get_net_name(&self, _net: NetHandle) -> String {
        String::new()
    }

    fn update_net(&self, _net: NetHandle) {}

    fn get_orphaned_net_handle(&self) -> NetHandle {
        NetHandle::NULL
    }

    fn get_rule_resolver(&self) -> Option<&dyn RuleResolver> {
        Some(self.resolver)
    }

    fn get_debug_decorator(&self) -> Option<&dyn DebugDecorator> {
        None
    }

    fn calculate_routed_path_length(
        &self,
        world: &World<'_>,
        line: &ItemSet,
        _start_pad: Option<&Solid>,
        _end_pad: Option<&Solid>,
        _net_class: Option<&str>,
    ) -> i64 {
        line.items.iter().filter_map(|entry| entry.get(world).as_line().map(|l| l.line.length())).sum()
    }

    fn calculate_routed_path_delay(
        &self,
        _world: &World<'_>,
        _line: &ItemSet,
        _start_pad: Option<&Solid>,
        _end_pad: Option<&Solid>,
        _net_class: Option<&str>,
    ) -> i64 {
        0
    }

    fn calculate_length_for_delay(
        &self,
        _desired_delay: i64,
        _width: i32,
        _is_diff_pair_coupled: bool,
        _diff_pair_coupling_gap: i32,
        _pns_layer: i32,
        _net_class: Option<&str>,
    ) -> i64 {
        0
    }

    fn calculate_delay_for_shape_line_chain(
        &self,
        _shape: &ShapeLineChain,
        _width: i32,
        _is_diff_pair_coupled: bool,
        _diff_pair_coupling_gap: i32,
        _pns_layer: i32,
        _net_class: Option<&str>,
    ) -> i64 {
        0
    }

    fn get_board_layer_from_pns_layer(&self, layer: i32) -> i32 {
        layer
    }

    fn get_pns_layer_from_board_layer(&self, layer: i32) -> i32 {
        layer
    }

    fn remove_board_connected(&self, _joined: &[ItemRef<'_>], _items: &mut BTreeSet<ItemId>) {}

    fn get_zone_name(&self, _zone: &BoardItemRef) -> String {
        String::new()
    }
}
