use super::leaded::{dimple, label};
use super::local::{Local, LocalPad, Rect};
use super::mesh::{Builder, Frame, V2f};
use super::names::Name;
use super::palette;

fn nearest_edge(pad: &LocalPad, body: Rect) -> Option<(V2f, f32, f32)> {
    let [px, py] = pad.center();
    let gaps = [
        ([1.0f32, 0.0], body.max[0] - pad.area.max[0], px, py, body.max[0]),
        ([-1.0, 0.0], pad.area.min[0] - body.min[0], px, py, body.min[0]),
        ([0.0, 1.0], body.max[1] - pad.area.max[1], px, py, body.max[1]),
        ([0.0, -1.0], pad.area.min[1] - body.min[1], px, py, body.min[1]),
    ];
    let (outward, gap, x, y, edge) = gaps.into_iter().min_by(|a, b| a.1.total_cmp(&b.1))?;
    if gap > 0.35 {
        return None;
    }
    let along = if outward[0] != 0.0 { y } else { x };
    Some((outward, along, edge))
}

pub fn height_of(name: &Name<'_>) -> f32 {
    name.height().filter(|value| *value > 0.2 && *value < 3.0).unwrap_or_else(|| {
        if name.has("xson") || name.has("x2son") || name.has("xdfn") {
            0.4
        } else if name.has("uson") || name.has("uqfn") || name.has("udfn") {
            0.55
        } else if name.has("wqfn") || name.has("wdfn") || name.has("wson") {
            0.75
        } else if name.has("lga") {
            0.85
        } else {
            0.88
        }
    })
}

pub fn quad_flat_no_lead(builder: &mut Builder, local: &Local, name: &Name<'_>) -> Option<()> {
    let body = local.body()?;
    let height = height_of(name);
    let standoff = 0.02;
    builder.body(palette::EPOXY, &Frame::IDENTITY, body.center(), body.size(), [standoff, height], 0.06, 0.07);
    let metal = (height * 0.26).clamp(0.1, 0.22);
    for pad in local.electrical().filter(|pad| !pad.through_hole) {
        let Some((outward, along, edge)) = nearest_edge(pad, body) else { continue };
        let width = if outward[0] != 0.0 { pad.size()[1] } else { pad.size()[0] } * 0.88;
        let depth = 0.35f32.min(body.width().min(body.height()) * 0.25);
        let (inner, outer) = (edge - (outward[0] + outward[1]) * depth, edge + (outward[0] + outward[1]) * 0.014);
        let (low, high) = (inner.min(outer), inner.max(outer));
        let (min, max) = if outward[0] != 0.0 {
            ([low, along - width / 2.0, 0.0], [high, along + width / 2.0, metal])
        } else {
            ([along - width / 2.0, low, 0.0], [along + width / 2.0, high, metal])
        };
        builder.boxed(palette::TIN, &Frame::IDENTITY, min, max);
    }
    dimple(builder, local, body, height);
    label(builder, local, body, height);
    Some(())
}

pub fn ball_grid(builder: &mut Builder, local: &Local, name: &Name<'_>) -> Option<()> {
    let body = local.body()?;
    let pads: Vec<&LocalPad> = local.electrical().filter(|pad| !pad.through_hole).collect();
    if pads.len() < 4 {
        return None;
    }
    let pad_size = pads.iter().map(|pad| pad.size()[0].min(pad.size()[1])).fold(f32::MAX, f32::min);
    let radius = (pad_size * 0.6).clamp(0.07, 0.4);
    let ball = radius * 1.4;
    let wafer = name.has("wlcsp") || name.has("wlp");
    let total = name.height().filter(|value| *value > 0.3 && *value < 5.0).unwrap_or_else(|| {
        builder.estimate();
        if wafer { ball + 0.35 } else { (ball + 1.05).min(2.6) }
    });
    let segments = if pads.len() > 900 { 6 } else { 10 };
    for pad in &pads {
        let [x, y] = pad.center();
        let profile = [[radius * 0.55, 0.0], [radius * 0.95, ball * 0.28], [radius, ball * 0.55], [radius * 0.78, ball * 0.86], [radius * 0.4, ball + 0.01]];
        builder.revolve(palette::TIN, &Frame::at([x, y, 0.0]), &profile, segments);
    }
    if wafer {
        builder.body(palette::EPOXY, &Frame::IDENTITY, body.center(), body.size(), [ball, total], 0.04, 0.04);
    } else {
        let substrate = ball + ((total - ball) * 0.35).min(0.45);
        builder.body(palette::SUBSTRATE, &Frame::IDENTITY, body.center(), body.size(), [ball, substrate], 0.1, 0.02);
        let inset = (body.width().min(body.height()) * 0.025).clamp(0.12, 0.6);
        builder.body(palette::EPOXY, &Frame::IDENTITY, body.center(), [body.width() - 2.0 * inset, body.height() - 2.0 * inset], [substrate, total], 0.5, 0.18);
    }
    let marked = Rect { min: [body.min[0] + 0.5, body.min[1] + 0.5], max: [body.max[0] - 0.5, body.max[1] - 0.5] };
    if marked.width() > 0.5 && marked.height() > 0.5 {
        dimple(builder, local, marked, total);
        label(builder, local, marked, total);
    }
    Some(())
}
