use std::collections::BTreeSet;

use kelvin_engine::gerber::{GerberImage, IU_PER_MM, Shape};

pub(super) fn open_ends(image: &GerberImage) -> Option<String> {
    let mut odd = BTreeSet::new();
    for item in &image.items {
        let (Shape::Line { start, end } | Shape::Arc { start, end, .. }) = item.shape else {
            continue;
        };
        if image.is_clear(item) {
            continue;
        }
        let params = image.params_of(item);
        for point in [start, end] {
            let p = image.ab_position(&params, point);
            if !odd.insert((p.x, p.y)) {
                odd.remove(&(p.x, p.y));
            }
        }
    }
    let tolerance = (0.01 * IU_PER_MM) as i32;
    let mut unmatched = Vec::new();
    while let Some((x, y)) = odd.pop_first() {
        let closest = odd
            .range((x, y)..=(x.saturating_add(tolerance), i32::MAX))
            .filter(|(_, cy)| cy.abs_diff(y) <= tolerance as u32)
            .map(|&(cx, cy)| ((cx - x).pow(2) + (cy - y).pow(2), (cx, cy)))
            .filter(|&(sq, _)| sq <= tolerance * tolerance)
            .min();
        if let Some((_, pair)) = closest {
            odd.remove(&pair);
        } else {
            unmatched.push((x, y));
        }
    }
    if unmatched.is_empty() {
        return None;
    }
    let points = unmatched
        .iter()
        .take(4)
        .map(|&(x, y)| {
            format!(
                "({:.5}, {:.5})",
                f64::from(x) / IU_PER_MM,
                f64::from(y) / IU_PER_MM
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    Some(format!(
        "{} unmatched outline endpoints in Gerber mm, starting at {points}",
        unmatched.len()
    ))
}
