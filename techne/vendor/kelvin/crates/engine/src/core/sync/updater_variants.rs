// Port of KiCad 10.0.8 pcbnew/netlist_reader/board_netlist_updater.cpp (applyComponentVariants and the design
// variant part of UpdateNetlist) with the variant registry of pcbnew/board.cpp (AddVariant, DeleteVariant,
// SetVariantDescription, SetVariantNames).

use std::collections::BTreeSet;

use crate::pcb::board::BoardVariant;
use crate::pcb::footprint::{FP_DNP, FP_EXCLUDE_FROM_BOM, FP_EXCLUDE_FROM_POS_FILES, LibId};
use crate::pcb::netlist_reader::{Component, ComponentVariant, Netlist};

use super::board_netlist_updater::{Fp, ReportRow, Severity, Updater, fpids_equivalent, lib_id_empty};

const DEFAULT_VARIANT_NAME: &str = "< Default >";

use crate::ctext::eq_ignore_case as same_name;

impl Updater<'_> {
    fn attribute_message(&self, fp: Fp, add: bool, attribute: &str, variant: &str, several: bool) -> String {
        let footprint = self.fp(fp);
        let (reference, fpid) = (footprint.reference(), footprint.fpid.format());
        match (self.dry_run, add, several) {
            (true, true, true) => format!("Add {reference} '{attribute}' attribute to variant {variant} (footprint {fpid})."),
            (true, false, true) => format!("Remove {reference} '{attribute}' attribute from variant {variant} (footprint {fpid})."),
            (true, true, false) => format!("Add {reference} '{attribute}' attribute to variant {variant}."),
            (true, false, false) => format!("Remove {reference} '{attribute}' attribute from variant {variant}."),
            (false, true, true) => format!("Added {reference} '{attribute}' attribute to variant {variant} (footprint {fpid})."),
            (false, false, true) => format!("Removed {reference} '{attribute}' attribute from variant {variant} (footprint {fpid})."),
            (false, true, false) => format!("Added {reference} '{attribute}' attribute to variant {variant}."),
            (false, false, false) => format!("Removed {reference} '{attribute}' attribute from variant {variant}."),
        }
    }

    fn set_variant_flag(&mut self, fp: Fp, variant: &str, attribute: &'static str, target: bool, several: bool, set: fn(&mut crate::pcb::footprint_variant::FootprintVariant, bool)) {
        let message = self.attribute_message(fp, target, attribute, variant, several);
        if !self.dry_run
            && let Some(fp_variant) = self.fp_mut(fp).add_variant(variant)
        {
            set(fp_variant, target);
        }
        let row = ReportRow::new(Severity::Action, "variant_attribute", message).on(self.fp(fp)).change(variant, attribute);
        self.report(row);
    }

    pub(super) fn apply_component_variants(&mut self, component: &Component, footprints: &[Fp], base_fpid: &LibId) {
        if lib_id_empty(base_fpid) {
            return;
        }
        let variant_info: Vec<(&ComponentVariant, LibId)> = component
            .variants
            .iter()
            .map(|variant| {
                let fpid = match variant.fields.iter().find(|(name, _)| name == "Footprint") {
                    Some((_, value)) if !value.is_empty() => LibId::parse(value),
                    _ => base_fpid.clone(),
                };
                (variant, fpid)
            })
            .collect();
        let several = footprints.len() > 1;
        for &fp in footprints {
            let footprint = self.fp(fp);
            let is_base_footprint = fpids_equivalent(&footprint.fpid, base_fpid);
            let base_footprint_dnp = footprint.attributes & FP_DNP != 0;
            let mut effective_footprint_dnp = base_footprint_dnp;
            if !is_base_footprint && !effective_footprint_dnp {
                let reference = footprint.reference().to_string();
                let message = self.verb(format!("Add {reference} 'Do not place' fabrication attribute."), format!("Added {reference} 'Do not place' fabrication attribute."));
                let row = ReportRow::new(Severity::Action, "dnp", message).on(self.fp(fp)).change("", "Do not place");
                self.report(row);
                if !self.dry_run {
                    self.fp_mut(fp).attributes |= FP_DNP;
                }
                effective_footprint_dnp = true;
            }
            let mut excess: BTreeSet<String> = self.fp(fp).variants.iter().map(|variant| variant.name.clone()).collect();
            for (variant, variant_fpid) in &variant_info {
                let name = variant.name.as_str();
                let footprint = self.fp(fp);
                let current = footprint.variants.iter().find(|candidate| same_name(&candidate.name, name)).cloned();
                if !fpids_equivalent(&footprint.fpid, variant_fpid) {
                    if several {
                        excess.remove(name);
                        let current_dnp = current.as_ref().map_or(effective_footprint_dnp, |current| current.dnp);
                        if !current_dnp {
                            self.set_variant_flag(fp, name, "Do not place", true, several, |v, flag| v.dnp = flag);
                        }
                    }
                    continue;
                }
                excess.remove(name);
                let target_dnp = if variant.has_dnp { variant.dnp } else { base_footprint_dnp };
                let current_dnp = current.as_ref().map_or(effective_footprint_dnp, |current| current.dnp);
                if current_dnp != target_dnp {
                    self.set_variant_flag(fp, name, "Do not place", target_dnp, several, |v, flag| v.dnp = flag);
                }
                let attributes = self.fp(fp).attributes;
                let excluded_from_bom = attributes & FP_EXCLUDE_FROM_BOM != 0;
                let target = if variant.has_excluded_from_bom { variant.excluded_from_bom } else { excluded_from_bom };
                if current.as_ref().map_or(excluded_from_bom, |current| current.excluded_from_bom) != target {
                    self.set_variant_flag(fp, name, "exclude from BOM", target, several, |v, flag| v.excluded_from_bom = flag);
                }
                let attributes = self.fp(fp).attributes;
                let excluded_from_pos = attributes & FP_EXCLUDE_FROM_POS_FILES != 0;
                let target = if variant.has_excluded_from_pos_files { variant.excluded_from_pos_files } else { excluded_from_pos };
                if current.as_ref().map_or(excluded_from_pos, |current| current.excluded_from_pos_files) != target {
                    self.set_variant_flag(fp, name, "exclude from position files", target, several, |v, flag| v.excluded_from_pos_files = flag);
                }
                for (field_name, field_value) in &variant.fields {
                    if same_name(field_name, "Footprint") {
                        continue;
                    }
                    let current_value = current.as_ref().and_then(|current| current.fields.get(field_name)).cloned().unwrap_or_default();
                    if current_value == *field_value {
                        continue;
                    }
                    let footprint = self.fp(fp);
                    let (reference, fpid) = (footprint.reference().to_string(), footprint.fpid.format());
                    let message = match (self.dry_run, several) {
                        (true, true) => format!("Change {reference} field '{field_name}' to '{field_value}' on variant {name} (footprint {fpid})."),
                        (true, false) => format!("Change {reference} field '{field_name}' to '{field_value}' on variant {name}."),
                        (false, true) => format!("Changed {reference} field '{field_name}' to '{field_value}' on variant {name} (footprint {fpid})."),
                        (false, false) => format!("Changed {reference} field '{field_name}' to '{field_value}' on variant {name}."),
                    };
                    let row = ReportRow::new(Severity::Action, "variant_field", message).on(footprint).change(current_value, field_value.clone());
                    if !self.dry_run
                        && let Some(fp_variant) = self.fp_mut(fp).add_variant(name)
                    {
                        fp_variant.fields.insert(field_name.clone(), field_value.clone());
                    }
                    self.report(row);
                }
            }
            for name in excess {
                let footprint = self.fp(fp);
                let (reference, fpid) = (footprint.reference().to_string(), footprint.fpid.format());
                let message = self.verb(
                    format!("Remove variant {reference}:{name} no longer associated with footprint {fpid}."),
                    format!("Removed variant {reference}:{name} no longer associated with footprint {fpid}."),
                );
                let row = ReportRow::new(Severity::Action, "remove_footprint_variant", message).on(footprint).change(name.clone(), "");
                if !self.dry_run {
                    self.fp_mut(fp).variants.retain(|variant| !same_name(&variant.name, &name));
                }
                self.report(row);
            }
        }
    }

    pub(super) fn update_variant_registry(&mut self, netlist: &Netlist) {
        if netlist.variant_names.is_empty() && self.board.variants.is_empty() {
            return;
        }
        self.report(ReportRow::new(Severity::Info, "updating_variants", "Updating design variants…".to_string()));
        let find = |variants: &[BoardVariant], name: &str| variants.iter().position(|variant| same_name(&variant.name, name));
        let mut updated: Vec<String> = Vec::new();
        for name in &netlist.variant_names {
            let mut actual = find(&self.board.variants, name);
            if actual.is_none() && !name.is_empty() && !same_name(name, DEFAULT_VARIANT_NAME) {
                self.board.variants.push(BoardVariant { name: name.clone(), description: String::new() });
                actual = Some(self.board.variants.len() - 1);
                self.report(ReportRow::new(Severity::Action, "add_variant", format!("Added variant '{name}'.")).change("", name.clone()));
            }
            let Some(actual) = actual else { continue };
            let new_description = netlist.variant_description(name);
            let variant = &mut self.board.variants[actual];
            if new_description != variant.description {
                let old = std::mem::replace(&mut variant.description, new_description.clone());
                let message = format!("Updated description for variant '{}'.", variant.name);
                self.report(ReportRow::new(Severity::Action, "update_variant_description", message).change(old, new_description));
            }
            updated.push(self.board.variants[actual].name.clone());
        }
        let to_remove: Vec<String> = self
            .board
            .variants
            .iter()
            .filter(|variant| !netlist.variant_names.iter().any(|name| same_name(&variant.name, name)))
            .map(|variant| variant.name.clone())
            .collect();
        for name in to_remove {
            self.board.variants.retain(|variant| !same_name(&variant.name, &name));
            for footprint in &mut self.board.footprints {
                footprint.variants.retain(|variant| !same_name(&variant.name, &name));
            }
            self.report(ReportRow::new(Severity::Action, "remove_variant", format!("Removed variant '{name}'.")).change(name.clone(), ""));
        }
        if !updated.is_empty() {
            let variants = std::mem::take(&mut self.board.variants);
            self.board.variants = updated
                .into_iter()
                .map(|name| {
                    let description = variants.iter().find(|variant| variant.name == name).map(|variant| variant.description.clone()).unwrap_or_default();
                    BoardVariant { name, description }
                })
                .collect();
        }
    }
}
