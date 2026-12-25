use serde::Deserialize;

const FABRICATION_MM: f64 = 0.1;
const PLACEMENT_MM: f64 = 0.05;
const ROUND_MM: f64 = 0.05;
const FINE_PITCH_MM: f64 = 0.625;
const SMALL_CHIP_LENGTH_MM: f64 = 1.6;

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(from = "RangeText")]
pub struct Range {
    pub min: f64,
    pub max: f64,
}

#[derive(Deserialize)]
#[serde(untagged, expecting = "a size in mm, or [min, max]")]
enum RangeText {
    Exact(f64),
    Limits([f64; 2]),
}

impl From<RangeText> for Range {
    fn from(text: RangeText) -> Range {
        match text {
            RangeText::Exact(value) => Range::exact(value),
            RangeText::Limits([min, max]) => Range { min, max },
        }
    }
}

impl Range {
    pub fn exact(value: f64) -> Range {
        Range { min: value, max: value }
    }

    pub fn nominal(self) -> f64 {
        (self.min + self.max) / 2.0
    }

    pub fn tolerance(self) -> f64 {
        self.max - self.min
    }

    pub fn valid(self) -> bool {
        self.min > 0.0 && self.max >= self.min && self.max.is_finite()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Density {
    Most,
    #[default]
    Nominal,
    Least,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeadKind {
    GullWing,
    NoLead,
    Chip,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fillets {
    pub toe: f64,
    pub heel: f64,
    pub side: f64,
    pub courtyard: f64,
}

pub fn fillets(kind: LeadKind, density: Density, pitch_or_length: f64) -> Fillets {
    let pick = |most: [f64; 4], nominal: [f64; 4], least: [f64; 4]| {
        let [toe, heel, side, courtyard] = match density {
            Density::Most => most,
            Density::Nominal => nominal,
            Density::Least => least,
        };
        Fillets { toe, heel, side, courtyard }
    };
    match kind {
        LeadKind::GullWing if pitch_or_length > FINE_PITCH_MM => pick([0.55, 0.45, 0.05, 0.5], [0.35, 0.35, 0.03, 0.25], [0.15, 0.25, 0.01, 0.1]),
        LeadKind::GullWing => pick([0.55, 0.45, 0.01, 0.5], [0.35, 0.35, -0.02, 0.25], [0.15, 0.25, -0.04, 0.1]),
        LeadKind::NoLead => pick([0.4, 0.0, -0.04, 0.5], [0.3, 0.0, -0.04, 0.25], [0.2, 0.0, -0.04, 0.1]),
        LeadKind::Chip if pitch_or_length >= SMALL_CHIP_LENGTH_MM => pick([0.55, 0.0, 0.05, 0.5], [0.35, 0.0, 0.0, 0.25], [0.15, 0.0, -0.05, 0.1]),
        LeadKind::Chip => pick([0.3, 0.0, 0.05, 0.2], [0.2, 0.0, 0.0, 0.15], [0.1, 0.0, -0.05, 0.1]),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Row {
    pub outer: f64,
    pub inner: f64,
    pub width: f64,
}

impl Row {
    pub fn length(self) -> f64 {
        (self.outer - self.inner) / 2.0
    }

    pub fn centre(self) -> f64 {
        (self.outer + self.inner) / 4.0
    }
}

pub fn round_to(value: f64, step: f64) -> f64 {
    let rounded = (value / step).round() * step;
    (rounded * 10_000.0).round() / 10_000.0
}

fn spread(tolerance: f64) -> f64 {
    (tolerance.powi(2) + FABRICATION_MM.powi(2) + PLACEMENT_MM.powi(2)).sqrt()
}

pub fn row(span: Range, terminal: Range, width: Range, fillets: Fillets) -> Row {
    let widest_gap = span.max - 2.0 * terminal.min;
    let narrowest_gap = span.min - 2.0 * terminal.max;
    let combined = (span.tolerance().powi(2) + 2.0 * terminal.tolerance().powi(2)).sqrt();
    let gap_max = widest_gap - (widest_gap - narrowest_gap - combined) / 2.0;
    let outer = span.min + 2.0 * fillets.toe + spread(span.tolerance());
    let inner = gap_max - 2.0 * fillets.heel - spread(combined);
    let pad_width = width.min + 2.0 * fillets.side + spread(width.tolerance());
    Row { outer: round_to(outer, ROUND_MM), inner: round_to(inner, ROUND_MM), width: round_to(pad_width, ROUND_MM) }
}

pub fn bga_pad(ball: f64) -> f64 {
    let reduced = if ball > 0.52 { ball * 0.75 } else { ball * 0.8 };
    round_to(reduced, ROUND_MM)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gull(span: [f64; 2], terminal: [f64; 2], width: [f64; 2], pitch: f64) -> (f64, f64, f64) {
        let range = |[min, max]: [f64; 2]| Range { min, max };
        let found = row(range(span), range(terminal), range(width), fillets(LeadKind::GullWing, Density::Nominal, pitch));
        (round_to(found.centre(), 0.0001), round_to(found.length(), 0.0001), found.width)
    }

    #[test]
    fn the_rows_equal_the_pads_of_kicads_stock_footprints() {
        assert_eq!(gull([5.8, 6.2], [0.4, 1.27], [0.31, 0.51], 1.27), (2.475, 1.95, 0.6), "SOIC-8_3.9x4.9mm_P1.27mm");
        assert_eq!(gull([2.1, 2.64], [0.3, 0.6], [0.3, 0.5], 0.95), (0.9375, 1.475, 0.6), "SOT-23");
        assert_eq!(gull([9.0, 9.0], [0.45, 0.75], [0.17, 0.27], 0.5), (4.1625, 1.475, 0.3), "LQFP-48_7x7mm_P0.5mm");
        assert_eq!(gull([6.4, 6.4], [0.45, 0.75], [0.19, 0.3], 0.65), (2.8625, 1.475, 0.4), "TSSOP-16_4.4x5mm_P0.65mm");
    }

    #[test]
    fn ball_pads_follow_the_ball() {
        assert_eq!([bga_pad(0.75), bga_pad(0.5), bga_pad(0.45), bga_pad(0.3), bga_pad(0.25)], [0.55, 0.4, 0.35, 0.25, 0.2]);
    }
}
