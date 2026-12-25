use kelvin_engine::ax::{Place, SpatialArgs};
use serde::Deserialize;

use super::RenderArgs;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::ax) enum Look {
    Text,
    Grid,
}

impl RenderArgs {
    pub(in crate::ax) fn text_look(&self) -> Option<(Look, SpatialArgs)> {
        let look = self.look?;
        Some((look, SpatialArgs { area: self.area, focus: self.focus.as_ref().map(|name| Place::Name(name.strip_prefix("pcb:").unwrap_or(name).to_owned())) }))
    }
}
