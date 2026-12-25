// Port of KiCad 10.0.8 eeschema/sch_painter.cpp (draw( SCH_MARKER )), eeschema/sch_marker.cpp (ViewGetLayers,
// GetColorLayer, SCALING_FACTOR) and common/marker_base.cpp (MarkerShapeCorners, ShapeToPolygon).

use kelvin_engine::geom::{V2, V2D};
use kelvin_engine::jobs::RPT_SEVERITY_WARNING;
use kelvin_engine::kiid::Kiid;
use kelvin_engine::sch::erc::item::{Marker, RPT_SEVERITY_IGNORE};
use kelvin_engine::sch::erc::settings::ErcSettings;
use kelvin_engine::settings::layer_ids::*;

use super::gal::Prim;
use super::painter::{ColorKey, Painter};

const MARKER_SCALE: i32 = 1500;

const MARKER_SHAPE_CORNERS: [(i32, i32); 9] = [(0, 0), (8, 1), (4, 3), (13, 8), (9, 9), (8, 13), (3, 4), (1, 8), (0, 0)];

#[derive(Clone, Debug, PartialEq)]
pub struct ErcMarker {
    pub uuid: Kiid,
    pub position: V2,
    pub layer: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScreenMarker {
    pub screen: usize,
    pub specific_sheet: Option<usize>,
    pub marker: ErcMarker,
}

impl ScreenMarker {
    pub fn new(marker: &Marker, settings: &ErcSettings) -> Option<ScreenMarker> {
        let layer = match settings.severity(marker.item.code) {
            _ if marker.excluded => LAYER_ERC_EXCLUSION,
            RPT_SEVERITY_IGNORE => return None,
            RPT_SEVERITY_WARNING => LAYER_ERC_WARN,
            _ => LAYER_ERC_ERR,
        };
        let drawn = ErcMarker { uuid: Kiid::random(), position: marker.position, layer };
        Some(ScreenMarker { screen: marker.screen, specific_sheet: marker.item.specific_sheet, marker: drawn })
    }

    pub fn on_sheet(&self, sheet: usize, screen: usize) -> bool {
        self.screen == screen && self.specific_sheet.is_none_or(|specific| specific == sheet)
    }
}

impl Painter<'_> {
    pub fn marker_view_layers(&self, marker: &ErcMarker) -> Vec<i32> {
        let shown = match marker.layer {
            LAYER_ERC_ERR => self.settings.show_erc_errors,
            LAYER_ERC_WARN => self.settings.show_erc_warnings,
            _ => self.settings.show_erc_exclusions,
        };
        if shown { vec![marker.layer, LAYER_SELECTION_SHADOWS] } else { Vec::new() }
    }

    pub fn draw_marker(&self, out: &mut Vec<Prim>, item: usize, marker: &ErcMarker, layer: i32) {
        let shadows = layer == LAYER_SELECTION_SHADOWS;
        let state = self.state(marker.uuid);
        if (self.settings.is_printing && shadows) || (shadows && !(state.brightened || state.selected)) {
            return;
        }
        let color = self.render_color(&ColorKey::Plain, marker.layer, state, shadows, false, false);
        let points: Vec<V2D> =
            MARKER_SHAPE_CORNERS.iter().map(|&(x, y)| V2D::from(marker.position + V2::new(x * MARKER_SCALE, y * MARKER_SCALE))).collect();
        let mut gal = self.gal(out, layer, item);
        gal.is_fill = !shadows;
        gal.fill_color = color.clone();
        gal.is_stroke = shadows;
        gal.line_width = self.line_width(self.effective_pen_width(0, false), state, shadows);
        gal.stroke_color = color;
        gal.draw_polygon(&points);
    }
}
