// Port of KiCad 10.0.8 pcbnew/python/plugins/FootprintWizardBase.py (FootprintWizard.BuildFootprint) and of
// FootprintWizardPlugin.Show of pcbnew/python/scripting: a footprint wizard builds a footprint from its parameters.

use crate::pcb::footprint::{FP_SMD, FP_THROUGH_HOLE, Footprint, LibId};
use crate::pcb::text::FieldId;

mod barcode;
mod bga;
mod circular;
mod draw;
mod fpc;
mod micromatch;
mod pads;
mod params;
mod qfn;
mod qfp;
mod qr_encoder;
mod qrcode;
mod rowed;
mod scrollwheel;
mod touch;
mod zip;
#[cfg(test)]
mod tests;

pub use params::{Num, Param, Params, Units};

use draw::Draw;

pub struct WizardDef {
    pub name: &'static str,
    pub description: &'static str,
    pub reference_prefix: &'static str,
    pub parameters: fn() -> Vec<Param>,
    pub check: fn(&mut Params),
    pub value: fn(&Params) -> String,
    pub build: fn(&Params, &mut Draw),
}

pub const WIZARDS: &[&WizardDef] = &[&bga::BGA, &circular::CIRCULAR, &fpc::FPC, &micromatch::MICROMATCH, &qfn::QFN, &qfp::QFP, &rowed::SDIP, &rowed::SOIC, &touch::MUTUALCAP, &touch::SLIDER, &zip::ZIP, &zip::ZOIC, &barcode::USS39, &scrollwheel::SCROLLWHEEL, &qrcode::QRCODE];

pub const WIZARD_COUNT: usize = WIZARDS.len();

pub const WIZARD_NAMES: [&str; WIZARD_COUNT] = wizard_names();

const fn wizard_names() -> [&'static str; WIZARD_COUNT] {
    let mut names = [""; WIZARD_COUNT];
    let mut at = 0;
    while at < WIZARD_COUNT {
        names[at] = WIZARDS[at].name;
        at += 1;
    }
    names
}

pub fn wizard(name: &str) -> Option<&'static WizardDef> {
    WIZARDS.iter().copied().find(|wizard| wizard.name == name)
}

pub struct Built {
    pub footprint: Option<Footprint>,
    pub messages: String,
}

pub(super) fn from_mm(mm: f64) -> f64 {
    (mm * 1e6).trunc()
}

pub(super) fn to_mm(iu: f64) -> f64 {
    iu / 1e6
}

pub(super) fn put_on_grid_mm(value: f64, grid_mm: f64) -> f64 {
    let thresh = from_mm(grid_mm);
    round_half_even(value / thresh) * thresh
}

fn round_half_even(value: f64) -> f64 {
    let rounded = value.round();
    if (value - value.trunc()).abs() == 0.5 && rounded % 2.0 != 0.0 { rounded - value.signum() } else { rounded }
}

pub(super) const TEXT_SIZE: f64 = 1_000_000.0;
pub(super) const TEXT_THICKNESS: f64 = 150_000.0;
pub(super) const REFERENCE_PREFIX: &str = "REF";

impl WizardDef {
    pub fn params(&self) -> Params {
        let mut params = Params::default();
        for param in (self.parameters)() {
            params.add(param);
        }
        params
    }

    fn show(&self, params: &Params) -> String {
        let mut text = format!("Footprint Wizard Name:        {}\nFootprint Wizard Description: {}\n", self.name, self.description);
        let pages = params.pages();
        text.push_str(&format!("Pages: {}\n", pages.len()));
        for page in pages {
            text.push_str(&format!("{page}\n"));
            for param in params.on_page(page) {
                text.push_str(&format!("\t{}{}\n", param.display(), if param.errors.is_empty() { "" } else { " *" }));
            }
        }
        if params.any_errors() {
            text.push_str(" * Errors exist for these parameters");
        }
        text
    }

    pub fn build_footprint(&self, params: &mut Params) -> Built {
        for param in &mut params.list {
            param.errors.clear();
            param.check(None, None, None, None);
        }
        (self.check)(params);
        if params.any_errors() {
            let mut messages = "Cannot build footprint: Parameters have errors:\n".to_string();
            for param in params.list.iter().filter(|param| !param.errors.is_empty()) {
                messages.push_str(&format!("['{}']['{}']:\n", param.page, param.name));
                for error in &param.errors {
                    messages.push_str(&format!("\t{error}\n"));
                }
            }
            return Built { footprint: None, messages };
        }
        let mut messages = "Building new KiCad FP Wizard footprint with the following parameters:\n".to_string();
        messages.push_str(&self.show(params));
        let value = (self.value)(params);
        let mut footprint = Footprint::new();
        set_field(&mut footprint, FieldId::Value, &value);
        set_field(&mut footprint, FieldId::Reference, &format!("{}**", self.reference_prefix));
        footprint.fpid = LibId { library: String::new(), item: value };
        for field in footprint.fields.iter_mut().filter(|field| matches!(field.id, FieldId::Reference | FieldId::Value)) {
            field.text.base.stroke_width = TEXT_THICKNESS as i32;
        }
        let mut draw = Draw::new(footprint);
        (self.build)(params, &mut draw);
        if let Some(error) = draw.error {
            return Built { footprint: None, messages: format!("{messages}\n{error}\n") };
        }
        Built { footprint: Some(draw.footprint), messages }
    }
}

fn set_field(footprint: &mut Footprint, id: FieldId, text: &str) {
    footprint.fields.iter_mut().find(|field| field.id == id).expect("mandatory fields exist").text.base.text = text.to_string();
}

pub(super) fn set_attributes(draw: &mut Draw, smd: bool) {
    draw.footprint.attributes = if smd { FP_SMD } else { FP_THROUGH_HOLE };
}
