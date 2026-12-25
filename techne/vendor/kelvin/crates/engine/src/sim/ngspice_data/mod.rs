// Port of KiCad 10.0.8 eeschema/sim/sim_model_ngspice.h (MODEL_TYPE, MODEL_INFO) and the constructor of
// NGSPICE_MODEL_INFO_MAP in eeschema/sim/sim_model_ngspice.cpp.

mod b3soi;
mod b4soi;
mod bjt;
mod bsim1;
mod bsim2;
mod bsim3;
mod bsim4;
mod diode;
mod hfet;
mod hicum2;
mod hsim;
mod jfet;
mod mes;
mod mos;
mod mos6;
mod mos9;
mod vbic;

pub use crate::sim::model::{Category, Dir};
pub use crate::sim::value::ValueType;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelType {
    None,
    Diode,
    Bjt,
    Vbic,
    Hicum2,
    Jfet,
    Jfet2,
    Mes,
    Mesa,
    Hfet1,
    Hfet2,
    Vdmos,
    Mos1,
    Mos2,
    Mos3,
    Bsim1,
    Bsim2,
    Mos6,
    Bsim3,
    Mos9,
    B4soi,
    Bsim4,
    B3soifd,
    B3soidd,
    B3soipd,
    Hisim2,
    Hisimhv1,
    Hisimhv2,
}

pub struct P(
    pub &'static str,
    pub u32,
    pub Dir,
    pub ValueType,
    pub &'static str,
    pub Category,
    pub &'static str,
    pub &'static str,
    pub &'static str,
    pub bool,
);

pub struct ModelData {
    pub model_type: ModelType,
    pub name: &'static str,
    pub variant1: &'static str,
    pub variant2: &'static str,
    pub pin_names: &'static [&'static str],
    pub description: &'static str,
    pub model_params: &'static [P],
    pub instance_params: &'static [P],
}

pub const MODELS: [&ModelData; 27] = [
    &bjt::BJT,
    &bsim1::BSIM1,
    &bsim2::BSIM2,
    &bsim3::BSIM3,
    &bsim4::BSIM4,
    &b3soi::B3SOIFD,
    &b3soi::B3SOIDD,
    &b3soi::B3SOIPD,
    &b4soi::B4SOI,
    &diode::DIODE,
    &hfet::HFET1,
    &hfet::HFET2,
    &hicum2::HICUM2,
    &hsim::HISIM2,
    &hsim::HISIMHV1,
    &hsim::HISIMHV2,
    &jfet::JFET,
    &jfet::JFET2,
    &mes::MES,
    &mes::MESA,
    &mos::VDMOS,
    &mos::MOS1,
    &mos::MOS2,
    &mos::MOS3,
    &mos6::MOS6,
    &mos9::MOS9,
    &vbic::VBIC,
];
