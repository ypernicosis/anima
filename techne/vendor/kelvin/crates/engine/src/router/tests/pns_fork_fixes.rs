use crate::geom::eda_angle::EdaAngle;
use crate::geom::shape_arc::ShapeArc;
use crate::geom::trigo::rotate_point_d_around;
use crate::geom::V2;
use crate::router::pns_algo_base::AlgoCtx;
use crate::router::pns_dragger::Dragger;
use crate::router::pns_item::{Item, NetHandle, VIA_T};
use crate::router::pns_itemset::ItemSet;
use crate::router::pns_layerset::PnsLayerRange;
use crate::router::pns_node::World;
use crate::router::pns_placement_algo::Placer;
use crate::router::pns_router::{Router, RouterMode, DM_VIA};
use crate::router::pns_routing_settings::{PnsMode, RoutingSettings};
use crate::router::pns_sizes_settings::SizesSettings;
use crate::router::pns_utils::arc_hull;
use crate::router::pns_via::{Via, ViaType};
use crate::geom::box2::Box2I;

use super::fixtures::{self, segment};
use super::mocks::{MockIface, MockRuleResolver};

const OTHER_NET: NetHandle = NetHandle(2);

fn walkaround_settings() -> RoutingSettings {
    let mut settings = RoutingSettings::default();
    settings.set_mode(PnsMode::Walkaround);
    settings
}

fn routing_router<'r>(iface: &'r MockIface<'r>, sizes: &SizesSettings) -> Router<'r> {
    let mut router = Router::new(iface);
    router.load_settings(walkaround_settings());
    router.set_mode(RouterMode::RouteSingle);
    router.update_sizes(sizes);
    router.sync_world();
    router
}

#[test]
fn walkaround_head_follows_a_cursor_over_the_obstacle_beyond_46_um() {
    let resolver = MockRuleResolver::default();
    resolver.default_clearance.set(90000);
    let mut iface = MockIface::new(&resolver);
    for (a, b) in [((-40000000, 50000000), (10000000, 0)), ((10000000, 0), (60000000, 0))] {
        iface.sync_items.push(Item::Segment(segment(a, b, 0, OTHER_NET, 127000)));
    }

    let mut sizes = SizesSettings::default();
    sizes.track_width = 127000;
    sizes.board_min_track_width = 100000;
    let mut router = routing_router(&iface, &sizes);

    let reach = 127000 + 90000;
    let cursor_x = 30000000;
    assert!(router.start_routing(V2::new(-1000000, 10000000), None, 0));

    let mut routed_end = |cursor: V2| {
        router.move_to(cursor, None);
        router.placer().expect("a placer while routing").current_end()
    };

    assert_eq!(routed_end(V2::new(12000000, -500000)), V2::new(12000000, -500000));
    assert_eq!(routed_end(V2::new(cursor_x, -400000)), V2::new(cursor_x, -400000));

    let mut y = -reach + 5000;
    while y < reach - 5000 {
        let end = routed_end(V2::new(cursor_x, y));
        assert_eq!(end.x, cursor_x, "cursor at y = {y}");
        assert!(end.y <= -reach && end.y >= -reach - 10000, "cursor at y = {y}: the routed end is at y = {}", end.y);
        y += 5000;
    }

    router.stop_routing();
}

#[test]
fn arc_hull_keeps_the_clearance_to_the_arc() {
    let arc_width = 200000;
    let clearance = 200000;
    let track_width = 200000;
    let min_distance = arc_width / 2 + clearance + track_width / 2;

    for radius in [500000, 1000000, 3000000, 10000000] {
        for sweep in [20.0, 45.0, 90.0, 135.0, 170.0, -90.0] {
            for start in (0..360).step_by(35) {
                let mut p0 = V2::new(radius, 0).to_v2d();
                rotate_point_d_around(&mut p0, V2::ZERO.to_v2d(), EdaAngle::degrees(start as f64));

                let arc = ShapeArc::from_center(V2::ZERO, p0.round(), EdaAngle::degrees(sweep), arc_width);
                let hull = arc_hull(&arc, clearance, track_width);
                let mut distance = i32::MAX;

                for i in 0..=500 {
                    let mut pt = arc.p0().to_v2d();
                    rotate_point_d_around(&mut pt, arc.center().to_v2d(), EdaAngle::degrees(-sweep * (i as f64 / 500.0)));
                    let pt = pt.round();

                    for j in 0..hull.segment_count() {
                        distance = distance.min(hull.csegment(j).distance(pt));
                    }
                }

                let label = format!("radius {radius} sweep {sweep} start {start}: distance {distance}");
                assert!(distance >= min_distance, "{label}");
                assert!(distance <= min_distance + ShapeArc::default_accuracy_for_pcb(), "{label}");
            }
        }
    }
}

const TRACK_X: i32 = 1000000;
const TRACK_WIDTH: i32 = 100000;
const OTHER_VIA_X: i32 = -1000000;
const VIA_DIAMETER: i32 = 250000;
const VIA_DRILL: i32 = 150000;
const TOP: i32 = 0;
const BOTTOM: i32 = 1;

struct ViaClearances {
    copper: i32,
    hole_to_copper: i32,
    hole_to_hole: i32,
}

impl ViaClearances {
    fn track_distance(&self) -> i32 {
        TRACK_WIDTH / 2 + (VIA_DIAMETER / 2 + self.copper).max(VIA_DRILL / 2 + self.hole_to_copper)
    }

    fn via_distance(&self) -> i32 {
        (VIA_DIAMETER + self.copper).max(VIA_DIAMETER / 2 + VIA_DRILL / 2 + self.hole_to_copper).max(VIA_DRILL + self.hole_to_hole)
    }

    fn set_on(&self, resolver: &MockRuleResolver) {
        resolver.default_clearance.set(self.copper);
        resolver.default_hole2copper.set(self.hole_to_copper);
        resolver.default_hole2hole.set(self.hole_to_hole);
    }
}

const VIA_CLEARANCES: [ViaClearances; 3] = [
    ViaClearances { copper: 200000, hole_to_copper: 200000, hole_to_hole: 200000 },
    ViaClearances { copper: 90000, hole_to_copper: 200000, hole_to_hole: 200000 },
    ViaClearances { copper: 90000, hole_to_copper: 200000, hole_to_hole: 450000 },
];

fn via_neighbours(iface: &mut MockIface<'_>) {
    iface.sync_items.push(Item::Segment(segment((TRACK_X, -5000000), (TRACK_X, 5000000), BOTTOM, OTHER_NET, TRACK_WIDTH)));
    iface.sync_items.push(Item::Via(Via::new(
        V2::new(OTHER_VIA_X, 0),
        PnsLayerRange::new(TOP, BOTTOM),
        VIA_DIAMETER,
        VIA_DRILL,
        NetHandle(3),
        ViaType::Through,
    )));
}

#[test]
fn dragged_via_slides_along_neighbours_at_hole_clearance() {
    for cl in &VIA_CLEARANCES {
        let resolver = MockRuleResolver::default();
        cl.set_on(&resolver);
        let mut iface = MockIface::new(&resolver);
        via_neighbours(&mut iface);

        let mut world = fixtures::world(&resolver);
        world.set_iface(&iface);
        for item in iface.sync_items.clone() {
            world.add_raw(World::ROOT, item);
        }
        let via = Via::new(V2::ZERO, PnsLayerRange::new(TOP, BOTTOM), VIA_DIAMETER, VIA_DRILL, NetHandle(1), ViaType::Through);
        let via = world.add_raw(World::ROOT, Item::Via(via));

        let settings = walkaround_settings();
        let mut dragger = Dragger::new(World::ROOT);
        dragger.set_world(World::ROOT);
        dragger.set_mode(DM_VIA);

        let mut items = ItemSet::new();
        items.add(via);
        let mut failure_reason = String::new();
        let mut ctx = AlgoCtx { world: &mut world, settings: &settings, visible_view_area: Box2I::default(), failure_reason: &mut failure_reason };
        assert!(dragger.start(&mut ctx, V2::ZERO, &items));
        assert!(dragger.drag(&mut ctx, V2::ZERO));

        let copper = cl.copper;
        let mut drag_to = |cursor: V2, ctx: &mut AlgoCtx<'_, '_>| {
            assert!(dragger.drag(ctx, cursor), "{copper}: the drag to {cursor:?} found no position");
            let id = *ctx.world.all_items_in_net(dragger.current_node(), NetHandle(1), VIA_T).iter().next().expect("the dragged via");
            ctx.world.item(id).anchor(0)
        };

        let track_limit = TRACK_X - cl.track_distance();
        for over in (0..=250000).step_by(10000) {
            let y = 500000 + over;
            let pos = drag_to(V2::new(track_limit + over, y), &mut ctx);
            assert!((pos.x - track_limit).abs() <= 10, "{}: {over} too close to the track: via at {pos:?}", cl.copper);
            assert!((pos.y - y).abs() <= 10, "{}: {over} too close to the track: via at {pos:?}", cl.copper);
        }

        let via_limit = OTHER_VIA_X + cl.via_distance();
        for over in (0..=300000).step_by(10000) {
            let pos = drag_to(V2::new(via_limit - over, 0), &mut ctx);
            assert!((pos.x - via_limit).abs() <= 10, "{}: {over} too close to the via: via at {pos:?}", cl.copper);
            assert!(pos.y.abs() <= 10, "{}: {over} too close to the via: via at {pos:?}", cl.copper);
        }

        world.kill_children(World::ROOT);
    }
}

#[test]
fn placed_via_slides_along_the_track_at_hole_clearance() {
    for cl in &VIA_CLEARANCES {
        let resolver = MockRuleResolver::default();
        cl.set_on(&resolver);
        let mut iface = MockIface::new(&resolver);
        via_neighbours(&mut iface);

        let mut sizes = SizesSettings::default();
        sizes.track_width = TRACK_WIDTH;
        sizes.board_min_track_width = TRACK_WIDTH;
        sizes.via_diameter = VIA_DIAMETER;
        sizes.via_drill = VIA_DRILL;
        let mut router = routing_router(&iface, &sizes);

        assert!(router.start_routing(V2::new(0, -2000000), None, TOP));
        router.toggle_via_placement();

        let track_limit = TRACK_X - cl.track_distance();
        for over in (0..=250000).step_by(10000) {
            let cursor = V2::new(track_limit + over, 500000 + over);
            router.move_to(cursor, None);

            let Some(Placer::Line(placer)) = router.placer() else { panic!("the router is not placing a track") };
            let trace = placer.trace();
            assert!(trace.ends_with_via(), "{}: {over} too close to the track: no via", cl.copper);
            let pos = trace.via().pos;
            assert!((pos.x - track_limit).abs() <= 10, "{}: {over} too close to the track: via at {pos:?}", cl.copper);
            assert!((pos.y - cursor.y).abs() <= 10, "{}: {over} too close to the track: via at {pos:?}", cl.copper);
        }

        router.stop_routing();
    }
}
