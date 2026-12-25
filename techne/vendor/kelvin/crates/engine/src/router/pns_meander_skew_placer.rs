// Port of KiCad 10.0.8 pcbnew/router/pns_meander_skew_placer.h and pns_meander_skew_placer.cpp.

use crate::geom::V2;

use super::pns_algo_base::AlgoCtx;
use super::pns_diff_pair::DiffPair;
use super::pns_item::ItemId;
use super::pns_itemset::ItemSet;
use super::pns_link_holder::LinkHolder;
use super::pns_meander_placer::MeanderPlacer;
use super::pns_meander_placer_base::{line_delay, line_length, pad_to_die};
use super::pns_node::World;
use super::pns_topology::Topology;

pub struct MeanderSkewPlacer {
    pub base: MeanderPlacer,
    origin_pair: DiffPair,
    tuned_path_p: ItemSet,
    tuned_path_n: ItemSet,
    coupled_length: i64,
    coupled_delay: i64,
    pad_to_die_length_n: i32,
    pad_to_die_length_p: i32,
    pad_to_die_delay_n: i64,
    pad_to_die_delay_p: i64,
}

impl Default for MeanderSkewPlacer {
    fn default() -> MeanderSkewPlacer {
        MeanderSkewPlacer::new()
    }
}

impl MeanderSkewPlacer {
    pub fn new() -> MeanderSkewPlacer {
        MeanderSkewPlacer {
            base: MeanderPlacer::new(),
            origin_pair: DiffPair::default(),
            tuned_path_p: ItemSet::new(),
            tuned_path_n: ItemSet::new(),
            coupled_length: 0,
            coupled_delay: 0,
            pad_to_die_length_n: 0,
            pad_to_die_length_p: 0,
            pad_to_die_delay_n: 0,
            pad_to_die_delay_p: 0,
        }
    }

    pub fn start(&mut self, ctx: &mut AlgoCtx<'_, '_>, p: V2, start_item: Option<ItemId>) -> bool {
        let Some(start) = self.base.begin(ctx, p, start_item, "Please select a differential pair track you want to tune.") else {
            return false;
        };
        let world = self.base.node_world();
        let iface = ctx.world.iface().expect("meander placer needs a router interface");

        let topo = Topology::new(world, Some(iface));
        self.base.tuned_path = topo.assemble_trivial_path(ctx.world, start, None, true);

        if !topo.assemble_diff_pair(ctx.world, start, &mut self.origin_pair) {
            ctx.set_failure_reason(
                "Unable to find complementary differential pair net for skew tuning. Make sure the names of the nets \
                 belonging to a differential pair end with either _N/_P or +/-.",
            );
            return false;
        }

        if self.origin_pair.gap() < 0 {
            self.origin_pair.set_gap(self.base.sizes.diff_pair_gap);
        }

        if self.origin_pair.pline().segment_count() == 0 || self.origin_pair.nline().segment_count() == 0 {
            return false;
        }

        let items = iface.tuning_board_items();
        let first_p = self.origin_pair.pline().get_link(0);
        let (mut start_pad, mut end_pad) = (None, None);
        self.tuned_path_p = topo.assemble_tuning_path(ctx.world, iface, items, first_p, Some(&mut start_pad), Some(&mut end_pad));
        (self.base.start_pad_p, self.base.end_pad_p) = (start_pad, end_pad);
        (self.pad_to_die_length_p, self.pad_to_die_delay_p) = pad_to_die(ctx.world, [start_pad, end_pad]);

        let first_n = self.origin_pair.nline().get_link(0);
        let (mut start_pad, mut end_pad) = (None, None);
        self.tuned_path_n = topo.assemble_tuning_path(ctx.world, iface, items, first_n, Some(&mut start_pad), Some(&mut end_pad));
        (self.base.start_pad_n, self.base.end_pad_n) = (start_pad, end_pad);
        (self.pad_to_die_length_n, self.pad_to_die_delay_n) = pad_to_die(ctx.world, [start_pad, end_pad]);

        ctx.world.remove_line(world, &mut self.base.origin_line);

        self.base.current_width = self.base.origin_line.width();
        self.base.current_end = V2::ZERO;

        self.base.net_class = self.base.start_net_class(ctx.world, start);
        self.base.settings.net_class = self.base.net_class.clone();

        let net_class = self.base.settings.net_class.as_deref();
        let len_p = self.pad_to_die_length_p as i64
            + line_length(ctx.world, &self.tuned_path_p, self.base.start_pad_p, self.base.end_pad_p, net_class);
        let len_n = self.pad_to_die_length_n as i64
            + line_length(ctx.world, &self.tuned_path_n, self.base.start_pad_n, self.base.end_pad_n, net_class);
        let delay_p =
            self.pad_to_die_delay_p + line_delay(ctx.world, &self.tuned_path_p, self.base.start_pad_p, self.base.end_pad_p, net_class);
        let delay_n =
            self.pad_to_die_delay_n + line_delay(ctx.world, &self.tuned_path_n, self.base.start_pad_n, self.base.end_pad_n, net_class);

        if self.is_positive() {
            (self.coupled_length, self.base.last_length) = (len_n, len_p);
            (self.coupled_delay, self.base.last_delay) = (delay_n, delay_p);
            self.base.tuned_path = self.tuned_path_p.clone();
        } else {
            (self.coupled_length, self.base.last_length) = (len_p, len_n);
            (self.coupled_delay, self.base.last_delay) = (delay_p, delay_n);
            self.base.tuned_path = self.tuned_path_n.clone();
        }

        self.calculate_time_domain_targets(ctx.world);
        true
    }

    fn is_positive(&self) -> bool {
        self.origin_pair.net_p() == self.base.origin_line.base.net
    }

    pub fn orig_path_length(&self, world: &World<'_>) -> i64 {
        let net_class = self.base.settings.net_class.as_deref();
        if self.is_positive() {
            return self.pad_to_die_length_p as i64
                + line_length(world, &self.base.tuned_path, self.base.start_pad_p, self.base.end_pad_p, net_class);
        }
        self.pad_to_die_length_n as i64 + line_length(world, &self.base.tuned_path, self.base.start_pad_n, self.base.end_pad_n, net_class)
    }

    pub fn orig_path_delay(&self, world: &World<'_>) -> i64 {
        let net_class = self.base.settings.net_class.as_deref();
        if self.is_positive() {
            return self.pad_to_die_delay_p
                + line_delay(world, &self.base.tuned_path, self.base.start_pad_p, self.base.end_pad_p, net_class);
        }
        self.pad_to_die_delay_n + line_delay(world, &self.base.tuned_path, self.base.start_pad_n, self.base.end_pad_n, net_class)
    }

    pub fn current_skew(&self) -> i64 {
        self.base.last_length - self.coupled_length
    }

    pub fn move_to(&mut self, ctx: &mut AlgoCtx<'_, '_>, p: V2, end_item: Option<ItemId>) -> bool {
        self.calculate_time_domain_targets(ctx.world);

        let is_positive = self.is_positive();
        let iface = ctx.world.iface().expect("meander placer needs a router interface");
        for (path, importance) in [(&self.tuned_path_p, is_positive as i32), (&self.tuned_path_n, !is_positive as i32)] {
            for entry in &path.items {
                if let Some(l) = entry.get(ctx.world).as_line() {
                    iface.display_path_line(&l.line, importance);
                }
            }
        }

        let skew = self.base.settings.target_skew;
        let orig = (self.orig_path_length(ctx.world), self.orig_path_delay(ctx.world));
        self.base.do_move(
            ctx,
            p,
            end_item,
            self.coupled_length + skew.opt() as i64,
            self.coupled_length + skew.min() as i64,
            self.coupled_length + skew.max() as i64,
            orig,
        )
    }

    pub fn tuning_length_result(&self) -> i64 {
        self.base.last_length - self.coupled_length
    }

    pub fn tuning_delay_result(&self) -> i64 {
        self.base.last_delay - self.coupled_delay
    }

    fn calculate_time_domain_targets(&mut self, world: &World<'_>) {
        if !self.base.settings.is_time_domain {
            return;
        }
        let iface = world.iface().expect("meander placer needs a router interface");
        let layer = self.base.current_layer(world);

        let calculate_target_skew = |target_skew_delay: i64| -> i32 {
            let cur_skew_delay = self.base.last_delay - self.coupled_delay;
            let skew_delay_difference = target_skew_delay - cur_skew_delay;

            let mut skew_length_diff = iface.calculate_length_for_delay(
                skew_delay_difference.abs(),
                self.origin_pair.width(),
                true,
                self.origin_pair.gap(),
                layer,
                self.base.net_class.as_deref(),
            );

            let cur_skew = self.current_skew();
            skew_length_diff = if skew_delay_difference > 0 { skew_length_diff } else { -skew_length_diff };

            (cur_skew + skew_length_diff) as i32
        };

        let delay = self.base.settings.target_skew_delay;
        let min_skew = calculate_target_skew(delay.min() as i64);
        let opt_skew = calculate_target_skew(delay.opt() as i64);
        let max_skew = calculate_target_skew(delay.max() as i64);
        self.base.settings.target_skew.set_min(min_skew);
        self.base.settings.target_skew.set_opt(opt_skew);
        self.base.settings.target_skew.set_max(max_skew);
    }
}
