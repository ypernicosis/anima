// Port of KiCad 10.0.8 include/plotters/plotter.h (shared plot types) and common/plotters/common_plot_functions.cpp.

pub mod drawing_sheet;
pub mod dxf;
pub mod dxf_colors;
pub mod fmt;
pub mod gerber;
pub mod gerber_metadata;
pub mod plotter;
pub mod pdf;
pub mod pdf_detached;
pub mod pdf_document;
pub mod pdf_outline_font;
pub mod pdf_stroke_font;
mod pdf_text;
pub mod png;
pub mod ps;
pub mod ps_font_widths;
pub mod pslike;
pub mod render_settings;
pub mod svg;

pub use plotter::{FillT, PageSettings, PlotData, PlotFormat, PlotTextMode, Plotter, PlotterBase, TextSpec};
pub use render_settings::RenderSettings;

pub const DO_NOT_SET_LINE_WIDTH: i32 = -2;
pub const USE_DEFAULT_LINE_WIDTH: i32 = -1;

pub fn default_plot_extension(format: PlotFormat) -> &'static str {
    match format {
        PlotFormat::Dxf => "dxf",
        PlotFormat::Post => "ps",
        PlotFormat::Pdf => "pdf",
        PlotFormat::Gerber => "gbr",
        PlotFormat::Svg => "svg",
        PlotFormat::Hpgl => "",
    }
}
