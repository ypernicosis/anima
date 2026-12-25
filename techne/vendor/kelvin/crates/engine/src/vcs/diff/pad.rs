use std::collections::BTreeSet;

use crate::kiid::Kiid;
use crate::pcb::layer::{PcbLayerId, F_CU};
use crate::pcb::pad::{Pad, PadAttrib, PadProp};
use crate::pcb::padstack::{CopperLayerProps, DrillProps, DrillShape, PadstackMode, PostMachining, PostMachiningMode, UnconnectedLayerMode};

use super::board::{layer_name, layer_names, length, Boards};
use super::{degrees, Property};

pub(super) fn pad_label(pad: &Pad) -> String {
    if pad.number.is_empty() { "unnumbered pad".into() } else { format!("pad {}", pad.number) }
}

pub(super) fn inherited(value: Option<i32>) -> String {
    value.map_or_else(|| "inherited".to_string(), length)
}

pub(super) fn percent(ratio: f64) -> String {
    let text = format!("{:.1}", ratio * 100.0);
    format!("{} %", text.trim_end_matches(".0"))
}

pub(super) fn ratio(value: Option<f64>) -> String {
    value.map_or_else(|| "inherited".to_string(), percent)
}

pub(super) fn zone_connection(value: i32) -> String {
    match value {
        -1 => "inherited",
        0 => "none",
        1 => "thermal reliefs",
        2 => "solid",
        3 => "thermal reliefs on through-hole",
        _ => return value.to_string(),
    }
    .to_string()
}

fn answer(value: Option<bool>) -> &'static str {
    match value {
        None => "inherited",
        Some(true) => "yes",
        Some(false) => "no",
    }
}

fn dimensions(x: i32, y: i32) -> String {
    format!("{} \u{d7} {}", length(x).trim_end_matches(" mm"), length(y))
}

fn shape_words(props: &CopperLayerProps) -> String {
    format!("{} {}", format!("{:?}", props.shape.shape).to_lowercase(), dimensions(props.shape.size.x, props.shape.size.y))
}

fn attribute(value: PadAttrib) -> &'static str {
    match value {
        PadAttrib::Pth => "through hole",
        PadAttrib::Smd => "SMD",
        PadAttrib::Conn => "edge connector",
        PadAttrib::Npth => "unplated hole",
    }
}

fn fabrication(value: PadProp) -> &'static str {
    match value {
        PadProp::None => "none",
        PadProp::Bga => "BGA",
        PadProp::FiducialGlbl => "global fiducial",
        PadProp::FiducialLocal => "local fiducial",
        PadProp::Testpoint => "test point",
        PadProp::Heatsink => "heatsink",
        PadProp::Castellated => "castellated",
        PadProp::Mechanical => "mechanical",
        PadProp::Pressfit => "press fit",
    }
}

fn drill_words(drill: &DrillProps) -> String {
    if drill.size.x <= 0 {
        "none".into()
    } else if drill.shape == DrillShape::Oblong && drill.size.x != drill.size.y {
        format!("slot {}", dimensions(drill.size.x, drill.size.y))
    } else {
        length(drill.size.x)
    }
}

fn machining(value: &PostMachining) -> String {
    match value.mode {
        None => "none".into(),
        Some(mode) => {
            let name = match mode {
                PostMachiningMode::Counterbore => "counterbore",
                PostMachiningMode::Countersink => "countersink",
            };
            format!("{name} {}, {} deep, {}", length(value.size), length(value.depth), degrees(f64::from(value.angle) / 10.0))
        }
    }
}

fn unused_layers(value: UnconnectedLayerMode) -> &'static str {
    match value {
        UnconnectedLayerMode::KeepAll => "all kept",
        UnconnectedLayerMode::StartEndOnly => "start and end only",
        UnconnectedLayerMode::RemoveAll => "removed",
        UnconnectedLayerMode::RemoveExceptStartAndEnd => "removed except start and end",
    }
}

fn stack_mode(value: PadstackMode) -> &'static str {
    match value {
        PadstackMode::Normal => "one shape",
        PadstackMode::FrontInnerBack => "front, inner, back",
        PadstackMode::Custom => "per layer",
    }
}

struct Found {
    label: String,
    properties: Vec<Property>,
}

impl Found {
    fn differ(&mut self, what: &str, before: impl Into<String>, after: impl Into<String>) {
        let (before, after) = (before.into(), after.into());
        if before != after {
            self.properties.push(Property::new(format!("{} {what}", self.label), before, after));
        }
    }

    fn flag(&mut self, what: &str, differs: bool) {
        if differs {
            self.properties.push(Property::new(format!("{} {what}", self.label), "", ""));
        }
    }
}

fn copper_layer(found: &mut Found, suffix: &str, a: &CopperLayerProps, b: &CopperLayerProps) {
    let mut differ = |what: &str, before: String, after: String| found.differ(&format!("{what}{suffix}"), before, after);
    differ("shape", shape_words(a), shape_words(b));
    differ("anchor shape", format!("{:?}", a.shape.anchor_shape).to_lowercase(), format!("{:?}", b.shape.anchor_shape).to_lowercase());
    differ("shape offset", dimensions(a.shape.offset.x, a.shape.offset.y), dimensions(b.shape.offset.x, b.shape.offset.y));
    differ("corner ratio", percent(a.shape.round_rect_radius_ratio), percent(b.shape.round_rect_radius_ratio));
    differ("chamfer ratio", percent(a.shape.chamfered_rect_ratio), percent(b.shape.chamfered_rect_ratio));
    differ("trapezoid delta", dimensions(a.shape.trapezoid_delta_size.x, a.shape.trapezoid_delta_size.y), dimensions(b.shape.trapezoid_delta_size.x, b.shape.trapezoid_delta_size.y));
    differ("clearance", inherited(a.clearance), inherited(b.clearance));
    differ("zone connection", a.zone_connection.map_or_else(|| "inherited".into(), zone_connection), b.zone_connection.map_or_else(|| "inherited".into(), zone_connection));
    differ("thermal gap", inherited(a.thermal_gap), inherited(b.thermal_gap));
    differ("thermal spoke width", inherited(a.thermal_spoke_width), inherited(b.thermal_spoke_width));
    let angle = |props: &CopperLayerProps| props.thermal_spoke_angle.map_or_else(|| "inherited".to_string(), |angle| degrees(angle.degrees()));
    differ("thermal spoke angle", angle(a), angle(b));
    found.flag(&format!("chamfered corners{suffix}"), a.shape.chamfered_rect_positions != b.shape.chamfered_rect_positions);
    let outline = |props: &CopperLayerProps| {
        let mut shapes = props.custom_shapes.clone();
        shapes.iter_mut().for_each(|primitive| primitive.shape.uuid = Kiid::NIL);
        shapes
    };
    found.flag(&format!("custom shape outline{suffix}"), outline(a) != outline(b));
}

pub(super) fn pad_properties(boards: &Boards, flipped: bool, original: &Pad, placed: &Pad, now: &Pad) -> Vec<Property> {
    let mut found = Found { label: pad_label(now), properties: Vec::new() };
    found.differ("type", attribute(original.attribute), attribute(now.attribute));
    found.differ("fabrication property", fabrication(original.property), fabrication(now.property));
    let (a, b) = (&placed.padstack, &now.padstack);
    found.differ("padstack mode", stack_mode(a.mode), stack_mode(b.mode));
    let layers: BTreeSet<PcbLayerId> = a.copper_props.keys().chain(b.copper_props.keys()).copied().collect();
    for &layer in &layers {
        let suffix = if layers.len() == 1 && layer == F_CU { String::new() } else { format!(" on {}", layer_name(boards.after, layer)) };
        match (a.copper_props.get(&layer), b.copper_props.get(&layer)) {
            (Some(a), Some(b)) => copper_layer(&mut found, &suffix, a, b),
            (a, b) => found.differ(&format!("shape{suffix}"), a.map_or_else(|| "none".into(), shape_words), b.map_or_else(|| "none".into(), shape_words)),
        }
    }
    found.differ("drill", drill_words(&a.drill), drill_words(&b.drill));
    found.differ("drill filled", answer(a.drill.is_filled), answer(b.drill.is_filled));
    found.differ("drill capped", answer(a.drill.is_capped), answer(b.drill.is_capped));
    for (what, a, b) in [("backdrill", &a.secondary_drill, &b.secondary_drill), ("second backdrill", &a.tertiary_drill, &b.tertiary_drill)] {
        let words = |drill: &DrillProps| {
            if drill.size.x <= 0 {
                "none".to_string()
            } else {
                format!("{} {}\u{2013}{}", drill_words(drill), layer_name(boards.after, drill.start), layer_name(boards.after, drill.end))
            }
        };
        found.differ(what, words(a), words(b));
    }
    found.differ("front machining", machining(&a.front_post_machining), machining(&b.front_post_machining));
    found.differ("back machining", machining(&a.back_post_machining), machining(&b.back_post_machining));
    found.differ("solder mask margin", inherited(a.solder_mask_margin), inherited(b.solder_mask_margin));
    found.differ("solder paste margin", inherited(a.solder_paste_margin), inherited(b.solder_paste_margin));
    found.differ("solder paste ratio", ratio(a.solder_paste_margin_ratio), ratio(b.solder_paste_margin_ratio));
    found.differ("back solder mask margin", inherited(a.back_solder_mask_margin), inherited(b.back_solder_mask_margin));
    found.differ("back solder paste margin", inherited(a.back_solder_paste_margin), inherited(b.back_solder_paste_margin));
    found.differ("back solder paste ratio", ratio(a.back_solder_paste_margin_ratio), ratio(b.back_solder_paste_margin_ratio));
    for (what, a, b) in [
        ("front tenting", a.front_mask, b.front_mask),
        ("back tenting", a.back_mask, b.back_mask),
        ("front covering", a.front_covering, b.front_covering),
        ("back covering", a.back_covering, b.back_covering),
        ("front plugging", a.front_plugging, b.front_plugging),
        ("back plugging", a.back_plugging, b.back_plugging),
    ] {
        found.differ(what, answer(a), answer(b));
    }
    found.differ("unused layers", unused_layers(a.unconnected_layer_mode), unused_layers(b.unconnected_layer_mode));
    found.flag("custom shape clearance in zones", a.custom_shape_in_zone_convexhull != b.custom_shape_in_zone_convexhull);
    if !flipped && original.padstack.layer_set != now.padstack.layer_set {
        found.properties.push(Property::new(format!("{} layers", found.label), layer_names(boards.before, original.padstack.layer_set), layer_names(boards.after, now.padstack.layer_set)));
    }
    let pin = |pad: &Pad| format!("{} {}", pad.pin_function, pad.pin_type).trim().to_string();
    found.differ("pin", pin(original), pin(now));
    found.differ("length to die", length(original.pad_to_die_length), length(now.pad_to_die_length));
    found.flag("delay to die", original.pad_to_die_delay != now.pad_to_die_delay);
    found.flag("zone layer connections", placed.zone_layer_overrides != now.zone_layer_overrides);
    found.flag("teardrop settings", original.teardrop != now.teardrop);
    found.properties
}
