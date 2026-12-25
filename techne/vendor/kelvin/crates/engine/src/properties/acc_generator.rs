// Port of KiCad 10.0.8 pcbnew/pcb_generator.cpp, pcbnew/generators/pcb_tuning_pattern.h: the getters and setters of PCB_GENERATOR and PCB_TUNING_PATTERN.

use crate::pcb::generator::{
    DEFAULT_DELAY_TOLERANCE, DEFAULT_LENGTH_TOLERANCE, DELAY_UNCONSTRAINED, Generator, LENGTH_UNCONSTRAINED, MeanderSide, MinOptMax,
    TuningMode, TuningPattern, skew_target, target,
};
use crate::pcb::layer::PcbLayerId;

use super::access::*;
use super::core::Accessor;
use super::effects::Effect;
use super::item::{ItemMut, ItemRef};
use super::value::Value;

fn generator_of<'a>(item: &'a ItemRef) -> &'a Generator {
    match item {
        ItemRef::TuningPattern(g) => g,
        _ => wrong_item(),
    }
}

fn pattern_of<'a>(item: &'a ItemRef) -> &'a TuningPattern {
    &generator_of(item).pattern
}

fn pattern_mut<'a>(item: &'a mut ItemMut) -> &'a mut TuningPattern {
    match item {
        ItemMut::TuningPattern(g) => &mut g.pattern,
        _ => wrong_item(),
    }
}

fn constrained(range: MinOptMax<i64>, unconstrained: i64) -> Value {
    Value::OptInt((range.opt != unconstrained).then_some(range.opt as i32))
}

pub fn generator(name: &str) -> Option<Accessor> {
    match name {
        "Update Order" => read_write(|_, i| Ok(Value::Int(generator_of(i).update_order)), |_, i, v| {
            match i {
                ItemMut::TuningPattern(g) => g.update_order = int(v),
                _ => wrong_item(),
            }
            Ok(())
        }),
        _ => None,
    }
}

pub fn tuning_pattern(name: &str) -> Option<Accessor> {
    match name {
        "Layer" => read_write(
            |cx, i| Ok(Value::Enum(cx.generator.track.map_or(generator_of(i).layer, |t| t.layer).0)),
            |cx, i, v| {
                let layer = PcbLayerId(int(v));
                match i {
                    ItemMut::TuningPattern(g) => g.layer = layer,
                    _ => wrong_item(),
                }
                cx.emit(Effect::MemberLayer(layer))
            },
        ),
        "Width" => read_write(
            |cx, i| Ok(Value::Int(cx.generator.track.map_or(pattern_of(i).track_width, |t| t.width))),
            |_, i, v| {
                pattern_mut(i).track_width = int(v);
                Ok(())
            },
        ),
        "Net" => read_write(
            |cx, _| Ok(Value::Enum(cx.generator.net)),
            |cx, i, v| {
                let code = int(v);
                pattern_mut(i).last_net_name = usize::try_from(code).ok().and_then(|c| cx.nets.get(c)).cloned().unwrap_or_default();
                cx.emit(Effect::MemberNet(code))
            },
        ),
        "Soldermask" => read_write(
            |cx, _| Ok(Value::Bool(cx.generator.track.is_none_or(|t| t.has_solder_mask))),
            |cx, _, v| cx.emit(Effect::MemberSolderMask(boolean(v))),
        ),
        "Soldermask Margin Override" => read_write(
            |cx, _| Ok(Value::OptInt(cx.generator.track.and_then(|t| t.solder_mask_margin))),
            |cx, _, v| cx.emit(Effect::MemberSolderMaskMargin(opt_int(v))),
        ),
        "End X" => read_write(|_, i| Ok(Value::Int(pattern_of(i).end.x)), |_, i, v| {
            pattern_mut(i).end.x = int(v);
            Ok(())
        }),
        "End Y" => read_write(|_, i| Ok(Value::Int(pattern_of(i).end.y)), |_, i, v| {
            pattern_mut(i).end.y = int(v);
            Ok(())
        }),
        "Tuning Mode" => read_only(|_, i| {
            Ok(Value::Enum(match pattern_of(i).tuning_mode {
                TuningMode::Single => 0,
                TuningMode::DiffPair => 1,
                TuningMode::DiffPairSkew => 2,
            }))
        }),
        "Min Amplitude" => read_write(|_, i| Ok(Value::Int(pattern_of(i).min_amplitude)), |_, i, v| {
            let pattern = pattern_mut(i);
            pattern.min_amplitude = int(v).max(0);
            if pattern.max_amplitude < pattern.min_amplitude {
                pattern.max_amplitude = pattern.min_amplitude;
            }
            Ok(())
        }),
        "Max Amplitude" => read_write(|_, i| Ok(Value::Int(pattern_of(i).max_amplitude)), |_, i, v| {
            let pattern = pattern_mut(i);
            pattern.max_amplitude = int(v).max(0);
            if pattern.max_amplitude < pattern.min_amplitude {
                pattern.min_amplitude = pattern.max_amplitude;
            }
            Ok(())
        }),
        "Initial Side" => read_write(
            |_, i| {
                Ok(Value::Enum(match pattern_of(i).initial_side {
                    MeanderSide::Left => 0,
                    MeanderSide::Right => 1,
                    MeanderSide::Default => 2,
                }))
            },
            |_, i, v| {
                pattern_mut(i).initial_side = match int(v) {
                    0 => MeanderSide::Left,
                    1 => MeanderSide::Right,
                    _ => MeanderSide::Default,
                };
                Ok(())
            },
        ),
        "Min Spacing" => read_write(|_, i| Ok(Value::Int(pattern_of(i).spacing)), |_, i, v| {
            pattern_mut(i).spacing = int(v);
            Ok(())
        }),
        "Corner Radius %" => read_write(|_, i| Ok(Value::Int(pattern_of(i).corner_radius_percent)), |_, i, v| {
            pattern_mut(i).corner_radius_percent = int(v);
            Ok(())
        }),
        "Target Length" => read_write(
            |_, i| Ok(constrained(pattern_of(i).target_length, LENGTH_UNCONSTRAINED)),
            |_, i, v| {
                let pattern = pattern_mut(i);
                pattern.is_time_domain = false;
                let opt = opt_int(v).map_or(LENGTH_UNCONSTRAINED, i64::from);
                pattern.target_length = target(opt, LENGTH_UNCONSTRAINED, DEFAULT_LENGTH_TOLERANCE);
                Ok(())
            },
        ),
        "Target Delay" => read_write(
            |_, i| Ok(constrained(pattern_of(i).target_delay, DELAY_UNCONSTRAINED)),
            |_, i, v| {
                let pattern = pattern_mut(i);
                pattern.is_time_domain = true;
                let opt = opt_int(v).map_or(DELAY_UNCONSTRAINED, i64::from);
                pattern.target_delay = target(opt, DELAY_UNCONSTRAINED, DEFAULT_DELAY_TOLERANCE);
                Ok(())
            },
        ),
        "Target Skew" => read_write(|_, i| Ok(Value::Int(pattern_of(i).target_skew.opt)), |_, i, v| {
            pattern_mut(i).target_skew = skew_target(int(v));
            Ok(())
        }),
        "Target Skew Delay" => read_write(|_, i| Ok(Value::Int(pattern_of(i).target_skew_delay.opt)), |_, i, v| {
            pattern_mut(i).target_skew_delay = skew_target(int(v));
            Ok(())
        }),
        "Override Custom Rules" => read_write(|_, i| Ok(Value::Bool(pattern_of(i).override_custom_rules)), |_, i, v| {
            pattern_mut(i).override_custom_rules = boolean(v);
            Ok(())
        }),
        "Single-sided" => read_write(|_, i| Ok(Value::Bool(pattern_of(i).single_sided)), |_, i, v| {
            pattern_mut(i).single_sided = boolean(v);
            Ok(())
        }),
        "Rounded" => read_write(|_, i| Ok(Value::Bool(pattern_of(i).rounded)), |_, i, v| {
            pattern_mut(i).rounded = boolean(v);
            Ok(())
        }),
        _ => None,
    }
}
