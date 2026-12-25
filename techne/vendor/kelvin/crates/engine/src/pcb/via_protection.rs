// Port of KiCad 10.0.8 pcbnew/via_protection_ui_mixin.h (the IPC-4761 presets, getViaConfiguration and setViaConfiguration).

use super::track::Via;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Surface {
    FromBoard,
    None,
    Front,
    Back,
    Both,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Drill {
    FromBoard,
    NotSet,
    Set,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Configuration {
    tent: Surface,
    cover: Surface,
    plug: Surface,
    fill: Drill,
    cap: Drill,
}

const NONE: Configuration = Configuration { tent: Surface::None, cover: Surface::None, plug: Surface::None, fill: Drill::NotSet, cap: Drill::NotSet };

const fn tented(tent: Surface) -> Configuration {
    Configuration { tent, ..NONE }
}

pub const KEYS: [&str; 19] = [
    "from_board",
    "none",
    "ia",
    "ib",
    "ia_inverted",
    "iia",
    "iib",
    "iia_inverted",
    "iiia",
    "iiib",
    "iiia_inverted",
    "iva",
    "ivb",
    "iva_inverted",
    "v",
    "via",
    "vib",
    "via_inverted",
    "vii",
];

pub const LABELS: [&str; 19] = [
    "From rules",
    "None",
    "Type I-a (tented top)",
    "Type I-b (tented both sides)",
    "Type I-a (tented bottom)",
    "Type II-a (covered and tented top)",
    "Type II-b (covered and tented both sides)",
    "Type II-a (covered and tented bottom)",
    "Type III-a (plugged top)",
    "Type III-b (plugged both sides)",
    "Type III-a (plugged bottom)",
    "Type IV-a (plugged and tented top)",
    "Type IV-b (plugged and tented both sides)",
    "Type IV-a (plugged and tented bottom)",
    "Type V (filled )",
    "Type VI-a (filled and tented top)",
    "Type VI-b (filled and tented both sides)",
    "Type VI-a (filled and tented bottom)",
    "Type VII (filled and capped)",
];

pub const CUSTOM: &str = "custom";

fn configuration(preset: &str) -> Option<Configuration> {
    use Surface::{Back, Both, Front};
    let filled = Configuration { fill: Drill::Set, ..NONE };
    Some(match preset {
        "from_board" => Configuration { tent: Surface::FromBoard, cover: Surface::FromBoard, plug: Surface::FromBoard, fill: Drill::FromBoard, cap: Drill::FromBoard },
        "none" => NONE,
        "ia" => tented(Front),
        "ib" => tented(Both),
        "ia_inverted" => tented(Back),
        "iia" => Configuration { cover: Front, ..tented(Front) },
        "iib" => Configuration { cover: Both, ..tented(Both) },
        "iia_inverted" => Configuration { cover: Back, ..tented(Back) },
        "iiia" => Configuration { plug: Front, ..NONE },
        "iiib" => Configuration { plug: Both, ..NONE },
        "iiia_inverted" => Configuration { plug: Back, ..NONE },
        "iva" => Configuration { plug: Front, ..tented(Front) },
        "ivb" => Configuration { plug: Both, ..tented(Both) },
        "iva_inverted" => Configuration { plug: Back, ..tented(Back) },
        "v" => filled,
        "via" => Configuration { tent: Front, ..filled },
        "vib" => Configuration { tent: Both, ..filled },
        "via_inverted" => Configuration { tent: Back, ..filled },
        "vii" => Configuration { cap: Drill::Set, ..filled },
        _ => return None,
    })
}

fn surface_of(front: Option<bool>, back: Option<bool>) -> Option<Surface> {
    match (front, back) {
        (None, None) => Some(Surface::FromBoard),
        (Some(false), Some(false)) => Some(Surface::None),
        (Some(true), Some(false)) => Some(Surface::Front),
        (Some(false), Some(true)) => Some(Surface::Back),
        (Some(true), Some(true)) => Some(Surface::Both),
        _ => None,
    }
}

fn drill_of(drill: Option<bool>) -> Drill {
    match drill {
        None => Drill::FromBoard,
        Some(true) => Drill::Set,
        Some(false) => Drill::NotSet,
    }
}

pub fn preset_of(via: &Via) -> &'static str {
    let stack = &via.padstack;
    let (Some(tent), Some(cover), Some(plug)) = (
        surface_of(stack.front_mask, stack.back_mask),
        surface_of(stack.front_covering, stack.back_covering),
        surface_of(stack.front_plugging, stack.back_plugging),
    ) else {
        return CUSTOM;
    };
    let found = Configuration { tent, cover, plug, fill: drill_of(stack.drill.is_filled), cap: drill_of(stack.drill.is_capped) };
    KEYS.iter().copied().find(|key| configuration(key) == Some(found)).unwrap_or(CUSTOM)
}

fn surface_flags(surface: Surface) -> (Option<bool>, Option<bool>) {
    match surface {
        Surface::FromBoard => (None, None),
        Surface::None => (Some(false), Some(false)),
        Surface::Front => (Some(true), Some(false)),
        Surface::Back => (Some(false), Some(true)),
        Surface::Both => (Some(true), Some(true)),
    }
}

fn drill_flag(drill: Drill) -> Option<bool> {
    match drill {
        Drill::FromBoard => None,
        Drill::NotSet => Some(false),
        Drill::Set => Some(true),
    }
}

pub fn set_via_configuration(via: &mut Via, preset: &str) {
    let Some(config) = configuration(preset) else { return };
    let stack = &mut via.padstack;
    (stack.front_mask, stack.back_mask) = surface_flags(config.tent);
    (stack.front_plugging, stack.back_plugging) = surface_flags(config.plug);
    (stack.front_covering, stack.back_covering) = surface_flags(config.cover);
    stack.drill.is_filled = drill_flag(config.fill);
    stack.drill.is_capped = drill_flag(config.cap);
}
