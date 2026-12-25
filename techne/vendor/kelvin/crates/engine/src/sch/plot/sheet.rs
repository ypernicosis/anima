// Port of KiCad 10.0.8 eeschema/sch_sheet.cpp (Plot, GetPenWidth, GetDNP).

use crate::geom::V2;
use crate::plot::{FillT, Plotter};
use crate::sch::sheet::Sheet;
use crate::sch::symbol::Transform;
use crate::settings::color4d::Color4d;
use crate::settings::layer_ids::*;

use super::bbox::{sheet_bbox, sheet_body_bbox};
use super::field::plot_field;
use super::label::plot_sheet_pin;
use super::resolve::FieldOwner;
use super::symbol::plot_dnp_cross;
use super::{PlotContext, color4d, effective_pen_width};

pub fn sheet_pen_width(sheet: &Sheet, ctx: &PlotContext) -> i32 {
    if sheet.border_width > 0 { sheet.border_width } else { ctx.settings.default_line_width }
}

fn sheet_dnp(sheet: &Sheet, ctx: &PlotContext) -> bool {
    if ctx.variant().is_empty() {
        return sheet.dnp;
    }
    sheet
        .instances
        .iter()
        .find(|instance| instance.path == ctx.sheet().path)
        .and_then(|instance| instance.variants.get(ctx.variant()))
        .map_or(sheet.dnp, |variant| variant.dnp)
}

pub fn plot_sheet(plotter: &mut dyn Plotter, sheet: &Sheet, background: bool, ctx: &PlotContext) {
    if background && !plotter.color_mode() {
        return;
    }
    let dnp = sheet_dnp(sheet, ctx);
    let mut border_color = color4d(sheet.border_color);
    let mut background_color = color4d(sheet.background_color);
    if ctx.render.override_item_colors || border_color == Color4d::UNSPECIFIED {
        border_color = ctx.render.layer_color(LAYER_SHEET);
    }
    if ctx.render.override_item_colors || background_color == Color4d::UNSPECIFIED {
        background_color = ctx.render.layer_color(LAYER_SHEET_BACKGROUND);
    }
    if dnp {
        border_color.desaturate();
        border_color = border_color.mix(&background_color, 0.5);
    }
    let end = sheet.position + sheet.size;
    if background && background_color.a > 0.0 {
        plotter.set_color(&background_color);
        plotter.rect(sheet.position, end, FillT::FilledShape, 1, 0);
    } else {
        plotter.set_color(&border_color);
        let pen_width = effective_pen_width(sheet_pen_width(sheet, ctx), ctx.render);
        plotter.rect(sheet.position, end, FillT::NoFill, pen_width, 0);
    }
    let own_page = ctx.child_page_number(sheet.uuid);
    if ctx.opts.pdf_hierarchical_links {
        plotter.hyperlink_box(sheet_bbox(sheet, ctx), &format!("#{own_page}"));
    } else if ctx.opts.pdf_property_popups {
        let mut properties = vec![format!("#{own_page}")];
        for field in &sheet.fields {
            properties.push(format!("!{} = {}", field.display_name(), ctx.field_shown_text(field, FieldOwner::Sheet(sheet), false, 0)));
        }
        plotter.hyperlink_menu(sheet_bbox(sheet, ctx), &properties);
    }
    for pin in &sheet.pins {
        plot_sheet_pin(plotter, pin, sheet.uuid, background, dnp, &own_page, ctx);
    }
    for field in &sheet.fields {
        plot_field(plotter, field, FieldOwner::Sheet(sheet), background, &Transform::IDENTITY, V2::ZERO, dnp, ctx);
    }
    if dnp {
        plot_dnp_cross(plotter, sheet_body_bbox(sheet, ctx), &sheet_bbox(sheet, ctx), ctx);
    }
}
