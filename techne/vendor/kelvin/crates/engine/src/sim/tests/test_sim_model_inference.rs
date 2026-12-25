// Port of KiCad 10.0.8 qa/tests/spice/test_sim_model_inference.cpp.

use crate::sim::infer::infer_sim_model;
use crate::sim::model::{SIM_REFERENCE_FIELD, SIM_VALUE_FIELD, SimField};
use crate::sim::value::Notation;

#[test]
fn infer_passive_values() {
    let cases = [
        ("C1", "33M", "c=\"33Meg\""),
        ("C2", "33m", "c=\"33m\""),
        ("C3", "33Meg", "c=\"33Meg\""),
        ("C4", "33,000uF", "c=\"33000u\""),
        ("C5", "3,300uF", "c=\"3300u\""),
        ("C6", "33000uF", "c=\"33000u\""),
        ("C7", "3300uF", "c=\"3300u\""),
        ("C8", "3.3uF", "c=\"3.3u\""),
        ("C9", "3,3uF", "c=\"3.3u\""),
        ("C10", "3,32uF", "c=\"3.32u\""),
        ("C11", "3u3", "c=\"3.3u\""),
        ("C12", "3p3", "c=\"3.3p\""),
        ("C13", "3u32", "c=\"3.32u\""),
        ("R1", "3R3", "r=\"3.3\""),
        ("R2", "3K3", "r=\"3.3K\""),
        ("R3", "3K32", "r=\"3.32K\""),
        ("R4", "3,000.5", "r=\"3000.5\""),
        ("R5", "3.000,5", "r=\"3000.5\""),
        ("R6", "3000.5", "r=\"3000.5\""),
        ("R7", "3,000K", "r=\"3000K\""),
        ("R8", "3.000K", "r=\"3.000K\""),
        ("R9", "3.0,000,000", ""),
        ("X1", "3.3K", ""),
        ("C14", "33,000,000uF", "c=\"33000000u\""),
        ("C15", "33 000 000uF", "c=\"33000000u\""),
        ("C16", "33.000,000uF", "c=\"33000.000u\""),
    ];
    let pins = vec![String::new(), String::new()];
    for (reference, value, result) in cases {
        let mut reference_field = SimField::new(SIM_REFERENCE_FIELD, reference);
        reference_field.is_reference = true;
        let fields = [reference_field, SimField::new(SIM_VALUE_FIELD, value)];
        let prefix = reference.trim_end_matches(|c: char| c.is_ascii_digit() || c == '?');
        let params = infer_sim_model(prefix, &pins, &fields, None, 0, Notation::Spice).map(|i| i.model_params).unwrap_or_default();
        assert_eq!(params, result, "passive model inference {reference} {value}");
    }
}
