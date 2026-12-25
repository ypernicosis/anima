// Port of KiCad 10.0.8 include/printout.h, common/printout.cpp and common/dialogs/dialog_print_generic.cpp (the scale rules).

pub mod board;
pub mod gerber;
pub mod printer_list;
pub mod sch;

use crate::settings::app_settings_params::AppSettingsParams;

pub const MIN_SCALE: f64 = 0.01;
pub const MAX_SCALE: f64 = 100.0;
pub const SMALL_DRILL_MARK_SIZE_MM: f64 = 0.35;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PrintoutSettings {
    pub scale: f64,
    pub title_block: bool,
    pub black_white: bool,
    pub page_count: usize,
    pub background: bool,
}

impl Default for PrintoutSettings {
    fn default() -> PrintoutSettings {
        PrintoutSettings { scale: 1.0, title_block: false, black_white: true, page_count: 0, background: false }
    }
}

impl PrintoutSettings {
    pub fn load(&mut self, config: &AppSettingsParams) {
        self.black_white = config.printing_monochrome;
        self.title_block = config.printing_title_block;
        self.scale = config.printing_scale;
    }

    pub fn save(&self, config: &mut AppSettingsParams) {
        config.printing_monochrome = self.black_white;
        config.printing_title_block = self.title_block;
        config.printing_scale = self.scale;
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScaleChoice {
    One,
    Fit,
    Custom(f64),
}

impl ScaleChoice {
    pub fn from_value(value: f64) -> ScaleChoice {
        if value == 0.0 {
            ScaleChoice::Fit
        } else if value == 1.0 {
            ScaleChoice::One
        } else {
            ScaleChoice::Custom(value.clamp(MIN_SCALE, MAX_SCALE))
        }
    }

    pub fn value(self) -> f64 {
        match self {
            ScaleChoice::One => 1.0,
            ScaleChoice::Fit => 0.0,
            ScaleChoice::Custom(scale) => scale.clamp(MIN_SCALE, MAX_SCALE),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaperSize {
    pub width_inches: f64,
    pub height_inches: f64,
}

pub fn fit_scale(paper: (f64, f64), area: (i64, i64)) -> Option<f64> {
    if area.0 == 0 || area.1 == 0 {
        return None;
    }
    Some((paper.0 / area.0 as f64).min(paper.1 / area.1 as f64))
}

#[cfg(test)]
mod tests;
