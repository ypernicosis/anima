// Port of KiCad 10.0.8 pcbnew/generators/pcb_tuning_pattern.cpp (the property registrations).

use crate::properties::prelude::*;
use crate::pcb::generator::TuningMode;

pub static PCB_TUNING_PATTERN: Class = Class {
    name: "PCB_TUNING_PATTERN",
    bases: &["PCB_GENERATOR", "BOARD_ITEM"],
    props: &[
        Property { name: "Layer", kind: K::Enum(Choices::AllLayers), ..D },
        Property { name: "Width", kind: K::Int, display: Display::Size, ..D },
        Property { name: "Net", kind: K::Enum(Choices::Nets), display: Display::Net, ..D },
        Property { name: "Soldermask", group: "Technical Layers", kind: K::Bool, ..D },
        Property { name: "Soldermask Margin Override", group: "Technical Layers", kind: K::OptInt, display: Display::Size, ..D },
        Property { name: "End X", group: "Pattern Properties", kind: K::Int, display: Display::Size, coord: CoordType::AbsX, ..D },
        Property { name: "End Y", group: "Pattern Properties", kind: K::Int, display: Display::Size, coord: CoordType::AbsY, ..D },
        Property { name: "Tuning Mode", group: "Pattern Properties", kind: K::Enum(Choices::Fixed(crate::properties::enums::LENGTH_TUNING_MODE)), read_only: true, ..D },
        Property { name: "Min Amplitude", group: "Pattern Properties", kind: K::Int, display: Display::Size, coord: CoordType::AbsX, ..D },
        Property { name: "Max Amplitude", group: "Pattern Properties", kind: K::Int, display: Display::Size, coord: CoordType::AbsX, ..D },
        Property { name: "Initial Side", group: "Pattern Properties", kind: K::Enum(Choices::Fixed(crate::properties::enums::PNS_MEANDER_SIDE)), ..D },
        Property { name: "Min Spacing", group: "Pattern Properties", kind: K::Int, display: Display::Size, coord: CoordType::AbsX, ..D },
        Property { name: "Corner Radius %", group: "Pattern Properties", kind: K::Int, ..D },
        Property { name: "Target Length", group: "Pattern Properties", kind: K::OptInt, display: Display::Size, coord: CoordType::AbsX, avail: Some(is_length_is_space_domain), ..D },
        Property { name: "Target Delay", group: "Pattern Properties", kind: K::OptInt, display: Display::Time, avail: Some(is_length_is_time_domain), ..D },
        Property { name: "Target Skew", group: "Pattern Properties", kind: K::Int, display: Display::Size, coord: CoordType::AbsX, avail: Some(is_skew_is_space_domain), ..D },
        Property { name: "Target Skew Delay", group: "Pattern Properties", kind: K::Int, display: Display::Time, avail: Some(is_skew_is_time_domain), ..D },
        Property { name: "Override Custom Rules", group: "Pattern Properties", kind: K::Bool, ..D },
        Property { name: "Single-sided", group: "Pattern Properties", kind: K::Bool, ..D },
        Property { name: "Rounded", group: "Pattern Properties", kind: K::Bool, ..D },
    ],
    replaced: &[("BOARD_ITEM", "Layer")],
    masked: &[],
    avail_overrides: &[],
    write_overrides: &[],
};

fn is_length_is_space_domain(_: &Cx, item: &ItemRef) -> bool {
    matches!(item, ItemRef::TuningPattern(g) if g.pattern.tuning_mode != TuningMode::DiffPairSkew && !g.pattern.is_time_domain)
}

fn is_length_is_time_domain(_: &Cx, item: &ItemRef) -> bool {
    matches!(item, ItemRef::TuningPattern(g) if g.pattern.tuning_mode != TuningMode::DiffPairSkew && g.pattern.is_time_domain)
}

fn is_skew_is_space_domain(_: &Cx, item: &ItemRef) -> bool {
    matches!(item, ItemRef::TuningPattern(g) if g.pattern.tuning_mode == TuningMode::DiffPairSkew && !g.pattern.is_time_domain)
}

fn is_skew_is_time_domain(_: &Cx, item: &ItemRef) -> bool {
    matches!(item, ItemRef::TuningPattern(g) if g.pattern.tuning_mode == TuningMode::DiffPairSkew && g.pattern.is_time_domain)
}

