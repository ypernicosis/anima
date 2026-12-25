// Port of KiCad 10.0.8 FOOTPRINT_VARIANT and FOOTPRINT::AddVariant from pcbnew/footprint.h and pcbnew/footprint.cpp, with parseFootprintVariant from pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr_parser.cpp and the variant part of format( const FOOTPRINT* ) of pcb_io_kicad_sexpr.cpp.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use super::footprint::{Footprint, FP_DNP, FP_EXCLUDE_FROM_BOM, FP_EXCLUDE_FROM_POS_FILES};
use super::lexer::{Result, Tok};
use super::out::{quote, Out};
use super::parser::Parser;

const DEFAULT_VARIANT_NAME: &str = "< Default >";

#[derive(Debug, Clone, PartialEq)]
pub struct FootprintVariant {
    pub name: String,
    pub dnp: bool,
    pub excluded_from_bom: bool,
    pub excluded_from_pos_files: bool,
    pub fields: BTreeMap<String, String>,
}

pub fn cmp_no_case(a: &str, b: &str) -> Ordering {
    crate::ctext::cmp_no_case(a, b)
}

impl Footprint {
    pub fn add_variant(&mut self, name: &str) -> Option<&mut FootprintVariant> {
        if name.is_empty() || cmp_no_case(name, DEFAULT_VARIANT_NAME) == Ordering::Equal {
            return None;
        }
        let at = match self.variants.binary_search_by(|variant| cmp_no_case(&variant.name, name)) {
            Ok(at) => at,
            Err(at) => {
                let variant = FootprintVariant {
                    name: name.to_string(),
                    dnp: self.attributes & FP_DNP != 0,
                    excluded_from_bom: self.attributes & FP_EXCLUDE_FROM_BOM != 0,
                    excluded_from_pos_files: self.attributes & FP_EXCLUDE_FROM_POS_FILES != 0,
                    fields: BTreeMap::new(),
                };
                self.variants.insert(at, variant);
                at
            }
        };
        Some(&mut self.variants[at])
    }
}

impl Parser<'_> {
    pub fn parse_footprint_variant(&mut self, fp: &mut Footprint) -> Result<()> {
        let mut name = String::new();
        let (mut dnp, mut excluded_from_bom, mut excluded_from_pos_files) = (None, None, None);
        let mut fields = Vec::new();
        while self.next()? != Tok::Right {
            if self.lx.cur_tok() == Tok::Left {
                self.next()?;
            }
            match self.lx.text() {
                "name" => {
                    self.lx.need_symbol()?;
                    name = self.text();
                    self.need_right()?;
                }
                "dnp" => dnp = Some(self.parse_maybe_absent_bool(true)?),
                "exclude_from_bom" => excluded_from_bom = Some(self.parse_maybe_absent_bool(true)?),
                "exclude_from_pos_files" => excluded_from_pos_files = Some(self.parse_maybe_absent_bool(true)?),
                "field" => {
                    let (mut field_name, mut field_value) = (String::new(), String::new());
                    while self.next()? != Tok::Right {
                        if self.lx.cur_tok() == Tok::Left {
                            self.next()?;
                        }
                        if self.is("name") {
                            self.lx.need_symbol()?;
                            field_name = self.text();
                        } else if self.is("value") {
                            self.lx.need_symbol()?;
                            field_value = self.text();
                        } else {
                            return Err(self.lx.expecting("name or value"));
                        }
                        self.need_right()?;
                    }
                    if !field_name.is_empty() {
                        fields.push((field_name, field_value));
                    }
                }
                _ => return Err(self.lx.expecting("name, dnp, exclude_from_bom, exclude_from_pos_files, or field")),
            }
        }
        let Some(variant) = fp.add_variant(&name) else { return Ok(()) };
        if let Some(dnp) = dnp {
            variant.dnp = dnp;
        }
        if let Some(excluded) = excluded_from_bom {
            variant.excluded_from_bom = excluded;
        }
        if let Some(excluded) = excluded_from_pos_files {
            variant.excluded_from_pos_files = excluded;
        }
        variant.fields.extend(fields);
        Ok(())
    }
}

impl Out<'_> {
    pub fn format_footprint_variants(&mut self, fp: &Footprint) {
        for variant in &fp.variants {
            self.print(&format!("(variant (name {})", quote(&variant.name)));
            if variant.dnp != (fp.attributes & FP_DNP != 0) {
                self.format_bool("dnp", variant.dnp);
            }
            if variant.excluded_from_bom != (fp.attributes & FP_EXCLUDE_FROM_BOM != 0) {
                self.format_bool("exclude_from_bom", variant.excluded_from_bom);
            }
            if variant.excluded_from_pos_files != (fp.attributes & FP_EXCLUDE_FROM_POS_FILES != 0) {
                self.format_bool("exclude_from_pos_files", variant.excluded_from_pos_files);
            }
            for (name, value) in &variant.fields {
                let base = fp.fields.iter().find(|field| field.name() == *name).map_or("", |field| field.text.base.text.as_str());
                if value != base {
                    self.print(&format!("(field (name {}) (value {}))", quote(name), quote(value)));
                }
            }
            self.print(")");
        }
    }
}
