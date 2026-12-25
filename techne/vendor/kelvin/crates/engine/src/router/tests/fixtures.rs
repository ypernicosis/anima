use crate::geom::seg::Seg;
use crate::geom::shape::Shape;
use crate::geom::shape_circle::ShapeCircle;
use crate::geom::shape_line_chain::ShapeLineChain;
use crate::geom::V2;
use crate::router::pns_item::NetHandle;
use crate::router::pns_layerset::PnsLayerRange;
use crate::router::pns_line::Line;
use crate::router::pns_node::World;
use crate::router::pns_segment::Segment;
use crate::router::pns_solid::Solid;
use crate::router::pns_via::{Via, ViaType};
use crate::settings::layer_ids::{B_CU, F_CU};

use super::mocks::MockRuleResolver;

pub const NET: NetHandle = NetHandle(1);

pub fn world(resolver: &MockRuleResolver) -> World<'_> {
    let mut world = World::new();
    world.set_max_clearance(World::ROOT, 10000000);
    world.set_rule_resolver(resolver);
    world
}

pub fn segment(a: (i32, i32), b: (i32, i32), layer: i32, net: NetHandle, width: i32) -> Segment {
    let mut s = Segment::new(Seg::new(V2::new(a.0, a.1), V2::new(b.0, b.1)), net);
    s.set_width(width);
    s.base.layers = PnsLayerRange::single(layer);
    s
}

pub fn through_via(pos: (i32, i32), net: NetHandle) -> Via {
    Via::new(V2::new(pos.0, pos.1), PnsLayerRange::new(F_CU, B_CU), 500000, 100000, net, ViaType::Through)
}

pub fn round_pad(center: (i32, i32), radius: i32, net: NetHandle) -> Solid {
    let center = V2::new(center.0, center.1);
    let mut s = Solid::default();
    s.set_shape(Shape::Circle(ShapeCircle::new(center, radius)));
    s.set_pos(center);
    s.base.layers = PnsLayerRange::single(F_CU);
    s.base.net = net;
    s
}

pub fn line(points: &[(i32, i32)], width: i32) -> Line {
    let mut line = Line::default();
    line.base.layers = PnsLayerRange::single(F_CU);
    line.base.net = NET;
    line.set_width(width);
    for p in points {
        line.line.append(V2::new(p.0, p.1), false);
    }
    line
}

pub fn points(chain: &ShapeLineChain) -> Vec<(i32, i32)> {
    (0..chain.point_count()).map(|i| chain.cpoint(i)).map(|p| (p.x, p.y)).collect()
}
