use crate::core::setup::tuning::{BoardParameters, DielectricInfo, averaged, copper_thickness, line_width};

use super::Preset;

const SINGLE_OHM: f64 = 50.0;
const DIFFERENTIAL_OHM: [f64; 2] = [90.0, 100.0];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Differential {
    pub ohm: f64,
    pub width: Option<i32>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    Microstrip { reference: usize, height: i32 },
    Stripline { above: usize, below: usize, height_above: i32, height_below: i32 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub index: usize,
    pub line: Line,
    pub epsilon_r: f64,
    pub single: Option<i32>,
    pub differential: [Differential; 2],
}

pub fn default_planes(copper: usize) -> Vec<usize> {
    match copper {
        0..=2 => Vec::new(),
        count => vec![1, count - 2],
    }
}

fn dielectric(preset: &Preset, from: usize, to: usize) -> impl Iterator<Item = (i32, f64, f64)> + '_ {
    preset.between[from.min(to)..from.max(to)].iter().map(|layer| (layer.thickness, layer.epsilon_r, 0.0))
}

fn height(info: &DielectricInfo) -> i32 {
    (info.height * 1e9).round() as i32
}

fn solved(parameters: &BoardParameters, gap: i32, microstrip: bool) -> (Option<i32>, [Differential; 2]) {
    let single = line_width(parameters, SINGLE_OHM, None, microstrip);
    (single, DIFFERENTIAL_OHM.map(|ohm| Differential { ohm, width: line_width(parameters, ohm, Some(gap), microstrip) }))
}

pub fn widths(preset: &Preset, planes: &[usize], gap: i32) -> Vec<Layer> {
    let count = preset.copper.len();
    let signals = (0..count).filter(|index| !planes.contains(index));
    signals
        .filter_map(|index| {
            let signal_thickness = copper_thickness(preset.copper[index]);
            let plane = |other: &usize| planes.contains(other) || count == 2 && planes.is_empty();
            let above = (0..index).rev().find(plane);
            let below = (index + 1..count).find(plane);
            if index == 0 || index == count - 1 {
                let reference = below.or(above)?;
                let info = averaged(dielectric(preset, index, reference));
                let parameters = BoardParameters { dielectric_constant: info.e_r, top_dielectric_thickness: info.height, bottom_dielectric_thickness: 0.0, signal_thickness, loss_tangent: info.loss_tangent };
                let (single, differential) = solved(&parameters, gap, true);
                return Some(Layer { index, line: Line::Microstrip { reference, height: height(&info) }, epsilon_r: info.e_r, single, differential });
            }
            let (above, below) = (above?, below?);
            let (upper, lower) = (averaged(dielectric(preset, index, above)), averaged(dielectric(preset, index, below)));
            let all = averaged(dielectric(preset, index, above).chain(dielectric(preset, index, below)));
            let parameters = BoardParameters { dielectric_constant: all.e_r, top_dielectric_thickness: upper.height, bottom_dielectric_thickness: lower.height, signal_thickness, loss_tangent: all.loss_tangent };
            let (single, differential) = solved(&parameters, gap, false);
            Some(Layer { index, line: Line::Stripline { above, below, height_above: height(&upper), height_below: height(&lower) }, epsilon_r: all.e_r, single, differential })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jlc_four_layer_outer_widths_are_near_the_published_ones() {
        let preset = Preset::find("jlcpcb-4-7628").expect("preset");
        let layers = widths(preset, &default_planes(4), 150_000);
        assert_eq!(layers.iter().map(|layer| layer.index).collect::<Vec<_>>(), [0, 3]);
        let single = layers[0].single.expect("50 ohm width");
        assert!((300_000..450_000).contains(&single), "{single}");
        let pair: Vec<i32> = layers[0].differential.iter().map(|found| found.width.expect("pair width")).collect();
        assert!(pair[0] > pair[1] && pair[0] < single, "{pair:?} {single}");
    }

    #[test]
    fn inner_layers_of_six_are_stripline_between_their_planes() {
        let preset = Preset::find("jlcpcb-6-3313").expect("preset");
        let layers = widths(preset, &default_planes(6), 150_000);
        assert_eq!(layers.iter().map(|layer| layer.index).collect::<Vec<_>>(), [0, 2, 3, 5]);
        assert_eq!(layers[1].line, Line::Stripline { above: 1, below: 4, height_above: 550_000, height_below: 658_800 });
        assert!(layers[1].single.is_some());
    }
}
