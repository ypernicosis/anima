//! The preset library: every material fitted to a Poly Haven scan, compiled in from
//! `presets/*.preset`. Add one with `mapsynth fit`; it appears here on the next build.
use crate::preset::Preset;

include!(concat!(env!("OUT_DIR"), "/presets.rs"));

/// Names of all shipped presets.
pub fn names() -> impl Iterator<Item = &'static str> {
    PRESETS.iter().map(|(n, _)| *n)
}

/// Load a shipped preset by name.
pub fn get(name: &str) -> Option<Preset> {
    PRESETS.iter().find(|(n, _)| *n == name).and_then(|(_, t)| Preset::from_text(t))
}

/// Load every shipped preset.
pub fn all() -> Vec<Preset> {
    PRESETS.iter().filter_map(|(_, t)| Preset::from_text(t)).collect()
}
