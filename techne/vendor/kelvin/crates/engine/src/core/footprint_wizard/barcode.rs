// Port of KiCad 10.0.8 pcbnew/python/plugins/uss39_barcode.py.

use crate::pcb::layer::{F_CRTYD, F_FAB, F_SILKS};

use super::{Num, Param, Params, Units, WizardDef, from_mm};

pub(super) const USS39: WizardDef = WizardDef {
    name: "BARCODE USS-39",
    description: "USS-39 Barcode",
    reference_prefix: "BARCODE",
    parameters,
    check,
    value,
    build,
};

const PATTERNS: [(char, &str); 43] = [
    ('0', "000110100"),
    ('1', "100100001"),
    ('2', "001100001"),
    ('3', "101100000"),
    ('4', "000110001"),
    ('5', "100110000"),
    ('6', "001110000"),
    ('7', "000100101"),
    ('8', "100100100"),
    ('9', "001100100"),
    ('A', "100001001"),
    ('B', "001001001"),
    ('C', "101001000"),
    ('D', "000011001"),
    ('E', "100011000"),
    ('F', "001011000"),
    ('G', "000001101"),
    ('H', "100001100"),
    ('I', "001001100"),
    ('J', "000011100"),
    ('K', "100000011"),
    ('L', "001000011"),
    ('M', "101000010"),
    ('N', "000010011"),
    ('O', "100010010"),
    ('P', "001010010"),
    ('Q', "000000111"),
    ('R', "100000110"),
    ('S', "001000110"),
    ('T', "000010110"),
    ('U', "110000001"),
    ('V', "011000001"),
    ('W', "111000000"),
    ('X', "010010001"),
    ('Y', "110010000"),
    ('Z', "011010000"),
    ('-', "010000101"),
    ('.', "110000100"),
    (' ', "011000100"),
    ('*', "010010100"),
    ('$', "010101000"),
    ('/', "010100010"),
    ('+', "010001010"),
];

const PERCENT_PATTERN: &str = "000101010";

fn pattern_of(c: char) -> Option<&'static str> {
    if c == '%' {
        return Some(PERCENT_PATTERN);
    }
    PATTERNS.iter().find(|(key, _)| *key == c).map(|(_, bits)| *bits)
}

fn make_printable(text: &str) -> String {
    text.to_uppercase().chars().filter(|&c| pattern_of(c).is_some()).collect()
}

fn bar_pattern(text: &str) -> Vec<u8> {
    let framed = format!("*{}*", make_printable(text));
    let mut bars = Vec::new();
    for (at, c) in framed.chars().enumerate() {
        if at > 0 {
            bars.push(0);
        }
        bars.extend(pattern_of(c).expect("a printable character has a pattern").bytes().map(|bit| bit - b'0'));
    }
    bars
}

fn parameters() -> Vec<Param> {
    vec![
        Param::new("Barcode", "Pixel Width", Units::Mm, "0.2"),
        Param::new("Barcode", "Height", Units::Mm, "3.0"),
        Param::new("Barcode", "Margin", Units::Mm, "2.0"),
        Param::new("Barcode", "Contents", Units::Text, "BARCODE"),
        Param::new("Caption", "Enabled", Units::Bool, "True"),
        Param::new("Caption", "Height", Units::Mm, "1.2"),
        Param::new("Caption", "Thickness", Units::Mm, "0.12"),
    ]
}

fn check(params: &mut Params) {
    params.check_param("Barcode", "Pixel Width", Some(Num::Float(0.000002)), None, None, None);
}

fn value(params: &Params) -> String {
    make_printable(&format!("={}", params.text("Barcode", "Contents")))
}

fn build(params: &Params, draw: &mut super::Draw) {
    let x_unit = params.num("Barcode", "Pixel Width").trunc();
    let height = params.num("Barcode", "Height");
    let quiet = if 10.0 * x_unit > from_mm(6.35) { 10.0 * x_unit } else { from_mm(6.35) };
    let bars = bar_pattern(&value(params));

    draw.set_layer(F_SILKS);
    draw.set_line_thickness(x_unit);
    let mut x = 0.0;
    for index in (0..bars.len()).step_by(2) {
        x += (f64::from(bars[index]) + 1.0) * x_unit;
        if index + 1 < bars.len() {
            let bit = bars[index + 1];
            draw.set_layer(F_SILKS);
            draw.set_line_thickness(x_unit);
            draw.line(x, 0.0, x, height);
            if bit == 1 {
                draw.line(x + x_unit, 0.0, x + x_unit, height);
                draw.line(x + x_unit / 2.0, 0.0, x + x_unit / 2.0, height);
                draw.line(x, 0.0, x + x_unit, 0.0);
                draw.line(x, height, x + x_unit, height);
            }
            x += (f64::from(bit) + 1.0) * x_unit;
        }
    }

    draw.set_layer(F_SILKS);
    draw.set_line_thickness(x_unit);
    let step = (x_unit / 2.0).trunc() as usize;
    for offset in (0..quiet.trunc() as usize).step_by(step) {
        let xoffset = offset as f64 + x_unit;
        let yoffset = offset as f64 + x_unit / 2.0;
        draw.line(-xoffset, -yoffset, x + xoffset, -yoffset);
        draw.line(-xoffset, height + yoffset, x + xoffset, height + yoffset);
        draw.line(-xoffset, -yoffset, -xoffset, height + yoffset);
        draw.line(x + xoffset, -yoffset, x + xoffset, height + yoffset);
    }

    draw.set_layer(F_CRTYD);
    draw.set_line_thickness(from_mm(0.05));
    let ch_lim = from_mm(0.35);
    draw.line(-ch_lim, 0.0, ch_lim, 0.0);
    draw.line(0.0, -ch_lim, 0.0, ch_lim);
    draw.circle(0.0, 0.0, from_mm(0.25), false);
    draw.footprint.fields.iter_mut().find(|field| field.id == crate::pcb::text::FieldId::Value).expect("mandatory fields exist").text.layer = F_FAB;
}
