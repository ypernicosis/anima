// Port of KiCad 10.0.8 pcbnew/router/pns_router.h (ROUTER_IFACE).

use std::collections::{BTreeMap, BTreeSet};

use crate::geom::shape_line_chain::ShapeLineChain;
use crate::geom::vector2d::V2D;

use crate::router::pns_debug_decorator::DebugDecorator;
use crate::router::pns_item::{BoardItemRef, ItemId, ItemRef, NetHandle};
use crate::router::pns_itemset::ItemSet;
use crate::router::pns_layerset::PnsLayerRange;
use crate::router::pns_node::{NodeId, RuleResolver, World};
use crate::router::pns_sizes_settings::SizesSettings;
use crate::router::pns_solid::Solid;
use crate::router::pns_topology_dp::TuningBoardItems;

pub trait RouterIface {
    fn sync_world(&self, world: &mut World<'_>, node: NodeId);

    fn add_item(&self, item: ItemRef<'_>) -> Option<BoardItemRef>;

    fn update_item(&self, item: ItemRef<'_>);

    fn remove_item(&self, item: ItemRef<'_>);

    fn is_any_layer_visible(&self, layer: &PnsLayerRange) -> bool;

    fn is_item_visible(&self, item: ItemRef<'_>) -> bool;

    fn is_flashed_on_layer(&self, item: ItemRef<'_>, layer: i32) -> bool;

    fn is_flashed_on_layer_range(&self, item: ItemRef<'_>, layer: &PnsLayerRange) -> bool;

    fn is_pns_copper_layer(&self, pns_layer: i32) -> bool;

    fn display_item(&self, item: ItemRef<'_>, clearance: i32, edit: bool, flags: i32);

    fn display_path_line(&self, line: &ShapeLineChain, importance: i32);

    fn display_ratline(&self, ratline: &ShapeLineChain, net: NetHandle);

    fn hide_item(&self, item: ItemRef<'_>);

    fn commit(&self);

    fn import_sizes(
        &self,
        world: &World<'_>,
        sizes: &mut SizesSettings,
        start_item: Option<ItemRef<'_>>,
        net: NetHandle,
        start_position: V2D,
    ) -> bool;

    fn stackup_height(&self, first_layer: i32, second_layer: i32) -> i32;

    fn erase_view(&self);

    fn get_net_code(&self, net: NetHandle) -> i32;

    fn get_net_name(&self, net: NetHandle) -> String;

    fn update_net(&self, net: NetHandle);

    fn get_orphaned_net_handle(&self) -> NetHandle;

    fn get_rule_resolver(&self) -> Option<&dyn RuleResolver>;

    fn get_debug_decorator(&self) -> Option<&dyn DebugDecorator>;

    fn calculate_routed_path_length(
        &self,
        world: &World<'_>,
        line: &ItemSet,
        start_pad: Option<&Solid>,
        end_pad: Option<&Solid>,
        net_class: Option<&str>,
    ) -> i64;

    fn calculate_routed_path_delay(
        &self,
        world: &World<'_>,
        line: &ItemSet,
        start_pad: Option<&Solid>,
        end_pad: Option<&Solid>,
        net_class: Option<&str>,
    ) -> i64;

    fn calculate_length_for_delay(
        &self,
        desired_delay: i64,
        width: i32,
        is_diff_pair_coupled: bool,
        diff_pair_coupling_gap: i32,
        pns_layer: i32,
        net_class: Option<&str>,
    ) -> i64;

    fn calculate_delay_for_shape_line_chain(
        &self,
        shape: &ShapeLineChain,
        width: i32,
        is_diff_pair_coupled: bool,
        diff_pair_coupling_gap: i32,
        pns_layer: i32,
        net_class: Option<&str>,
    ) -> i64;

    fn get_board_layer_from_pns_layer(&self, layer: i32) -> i32;

    fn get_pns_layer_from_board_layer(&self, layer: i32) -> i32;

    fn remove_board_connected(&self, _joined: &[ItemRef<'_>], _items: &mut BTreeSet<ItemId>) {}

    fn get_zone_name(&self, zone: &BoardItemRef) -> String;

    fn get_effective_net_class(&self, _item: &BoardItemRef) -> Option<String> {
        None
    }

    fn tuning_board_items(&self) -> &TuningBoardItems {
        &EMPTY_TUNING_BOARD_ITEMS
    }
}

static EMPTY_TUNING_BOARD_ITEMS: TuningBoardItems = TuningBoardItems { pads: BTreeMap::new(), vias: BTreeMap::new() };
