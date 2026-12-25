// Port of KiCad 10.0.8, what the schematic item properties read from the symbol that owns an item (eeschema/lib_symbol.cpp: GetUnitDisplayName, GetBodyStyleDescription; eeschema/sch_symbol.cpp).

use std::collections::BTreeMap;

use crate::geom::V2;
use crate::sch::connectivity::design::letter_sub_reference;
use crate::sch::lib_symbol::LibSymbol;
use crate::sch::symbol::Transform;

#[derive(Debug, Clone, Default)]
pub struct SymbolView {
    pub unit_count: i32,
    pub unit_display_names: BTreeMap<i32, String>,
    pub demorgan: bool,
    pub body_style_names: Vec<String>,
    pub body_style_count: i32,
}

impl SymbolView {
    pub fn of(symbol: &LibSymbol) -> SymbolView {
        SymbolView {
            unit_count: symbol.unit_count,
            unit_display_names: symbol.unit_display_names.clone(),
            demorgan: symbol.demorgan,
            body_style_names: symbol.body_style_names.clone(),
            body_style_count: symbol.body_style_count(),
        }
    }

    pub fn is_multi_unit(&self) -> bool {
        self.unit_count > 1
    }

    pub fn is_multi_body_style(&self) -> bool {
        self.body_style_count > 1
    }

    pub fn unit_display_name(&self, unit: i32) -> String {
        self.unit_display_names.get(&unit).cloned().unwrap_or_else(|| letter_sub_reference(unit, u32::from(b'A')))
    }

    pub fn body_style_description(&self, body_style: i32) -> String {
        if self.demorgan {
            match body_style {
                2 => return "Alternate".to_string(),
                1 => return "Standard".to_string(),
                _ => {}
            }
        } else if self.is_multi_body_style() && body_style >= 1 && body_style as usize <= self.body_style_names.len() {
            return self.body_style_names[body_style as usize - 1].clone();
        }
        "?".to_string()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Owner {
    pub position: V2,
    pub transform: Transform,
}

impl Default for Owner {
    fn default() -> Owner {
        Owner { position: V2::ZERO, transform: Transform::IDENTITY }
    }
}
