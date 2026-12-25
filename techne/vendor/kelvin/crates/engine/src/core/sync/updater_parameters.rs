// Port of KiCad 10.0.8 pcbnew/netlist_reader/board_netlist_updater.cpp (updateFootprintParameters).

use crate::pcb::footprint::{FP_DNP, FP_EXCLUDE_FROM_BOM, FP_EXCLUDE_FROM_POS_FILES};
use crate::pcb::layer::{B_FAB, F_CU, F_FAB};
use crate::pcb::netlist_reader::{Component, ComponentVariant, ordered_insert};
use crate::pcb::text::{Field, FieldId, Text};
use crate::sch::common::KiidPath;

use super::super::pcb_text::is_back_layer;
use super::board_netlist_updater::{Fp, ReportRow, Severity, Updater};
use super::similarity::is_mandatory;

impl Updater<'_> {
    fn footprint_fields(&self, fp: Fp) -> Vec<(String, String)> {
        let mut fields = Vec::new();
        for field in &self.fp(fp).fields {
            if matches!(field.id, FieldId::Reference | FieldId::Value) || field.name() == "Component Class" {
                continue;
            }
            ordered_insert(&mut fields, &field.name(), field.text.base.text.clone());
        }
        fields
    }

    fn update_attribute(&mut self, fp: Fp, flag: i32, target: bool, name: &str, kind: &'static str) {
        let footprint = self.fp(fp);
        if !self.options.update_fields || target == (footprint.attributes & flag > 0) {
            return;
        }
        let reference = footprint.reference().to_string();
        let message = match (self.dry_run, target) {
            (true, true) => format!("Add {reference} '{name}' fabrication attribute."),
            (true, false) => format!("Remove {reference} '{name}' fabrication attribute."),
            (false, true) => format!("Added {reference} '{name}' fabrication attribute."),
            (false, false) => format!("Removed {reference} '{name}' fabrication attribute."),
        };
        let row = ReportRow::new(Severity::Action, kind, message).on(footprint).change(if target { "" } else { name }, if target { name } else { "" });
        if !self.dry_run {
            let footprint = self.fp_mut(fp);
            if target {
                footprint.attributes |= flag;
            } else {
                footprint.attributes &= !flag;
            }
        }
        self.report(row);
    }

    pub(super) fn update_footprint_parameters(&mut self, fp: Fp, component: &Component) {
        let footprint = self.fp(fp);
        let mut first_associated_variant: Option<&ComponentVariant> = None;
        if footprint.fpid != component.fpid {
            let fpid = footprint.fpid.format();
            first_associated_variant =
                component.variants.iter().find(|variant| variant.fields.iter().any(|(name, value)| name == "Footprint" && *value == fpid));
        }
        let variant_field = |name: &str| first_associated_variant.and_then(|variant| variant.fields.iter().find(|(n, _)| n == name)).map(|(_, v)| v.clone());

        let (old_reference, new_reference) = (footprint.reference().to_string(), component.reference.clone());
        if old_reference != new_reference {
            let message =
                self.verb(format!("Change {old_reference} reference designator to {new_reference}."), format!("Changed {old_reference} reference designator to {new_reference}."));
            let row = ReportRow::new(Severity::Action, "change_reference", message).on(self.fp(fp)).change(old_reference, new_reference.clone());
            if !self.dry_run {
                set_field_text(self.fp_mut(fp).fields.iter_mut().find(|field| field.id == FieldId::Reference), &new_reference);
            }
            self.report(row);
        }

        let netlist_value = variant_field("Value").unwrap_or_else(|| component.value.clone());
        let footprint = self.fp(fp);
        if footprint.value() != netlist_value {
            let (reference, old) = (footprint.reference().to_string(), footprint.value().to_string());
            let message =
                self.verb(format!("Change {reference} value from {old} to {netlist_value}."), format!("Changed {reference} value from {old} to {netlist_value}."));
            let row = ReportRow::new(Severity::Action, "change_value", message).on(footprint).change(old, netlist_value.clone());
            if !self.dry_run {
                set_field_text(self.fp_mut(fp).fields.iter_mut().find(|field| field.id == FieldId::Value), &netlist_value);
            }
            self.report(row);
        }

        let new_path = component.footprint_path();
        let current_path = match fp {
            Fp::Board(index) => self.paths[index].clone(),
            _ => KiidPath::parse(&self.fp(fp).path),
        };
        if current_path != new_path {
            let reference = self.fp(fp).reference().to_string();
            let (old, new) = (current_path.as_string(), new_path.as_string());
            let message = self.verb(
                format!("Update {reference} symbol association from {old} to {new}."),
                format!("Updated {reference} symbol association from {old} to {new}."),
            );
            let row = ReportRow::new(Severity::Action, "update_symbol_association", message).on(self.fp(fp)).change(old, new.clone());
            if !self.dry_run {
                self.fp_mut(fp).path = new;
                if let Fp::Board(index) = fp {
                    self.paths[index] = new_path;
                }
            }
            self.report(row);
        }

        self.update_fields(fp, component, first_associated_variant);

        let human_sheet_path = &component.human_readable_path;
        let property = |name: &str| component.properties.get(name).cloned().unwrap_or_default();
        let sheetname = if !human_sheet_path.is_empty() { human_sheet_path.clone() } else { property("Sheetname") };
        let sheetfile = property("Sheetfile");
        let filters = property("ki_fp_filters");
        for (value, kind, what) in [(sheetname, "update_sheetname", "sheetname"), (sheetfile, "update_sheetfile", "sheetfile"), (filters, "update_footprint_filters", "footprint filters")] {
            let footprint = self.fp(fp);
            let current = match kind {
                "update_sheetname" => &footprint.sheetname,
                "update_sheetfile" => &footprint.sheetfile,
                _ => &footprint.filters,
            };
            if *current == value {
                continue;
            }
            let reference = footprint.reference().to_string();
            let message = self.verb(format!("Update {reference} {what} to '{value}'."), format!("Updated {reference} {what} to '{value}'."));
            let row = ReportRow::new(Severity::Action, kind, message).on(footprint).change(current.clone(), value.clone());
            if !self.dry_run {
                let footprint = self.fp_mut(fp);
                match kind {
                    "update_sheetname" => footprint.sheetname = value,
                    "update_sheetfile" => footprint.sheetfile = value,
                    _ => footprint.filters = value,
                }
            }
            self.report(row);
        }

        let flag = |property: &str, has: fn(&ComponentVariant) -> Option<bool>| {
            first_associated_variant.and_then(has).unwrap_or_else(|| component.properties.contains_key(property))
        };
        let exclude_from_bom = flag("exclude_from_bom", |v| v.has_excluded_from_bom.then_some(v.excluded_from_bom));
        self.update_attribute(fp, FP_EXCLUDE_FROM_BOM, exclude_from_bom, "exclude from BOM", "exclude_from_bom");
        let dnp = flag("dnp", |v| v.has_dnp.then_some(v.dnp));
        self.update_attribute(fp, FP_DNP, dnp, "Do not place", "dnp");
        let exclude_from_pos_files = flag("exclude_from_pos_files", |v| v.has_excluded_from_pos_files.then_some(v.excluded_from_pos_files));
        self.update_attribute(fp, FP_EXCLUDE_FROM_POS_FILES, exclude_from_pos_files, "exclude from position files", "exclude_from_pos_files");

        let footprint = self.fp(fp);
        if self.options.update_fields && component.duplicate_pad_numbers_are_jumpers != footprint.duplicate_pad_numbers_are_jumpers {
            let value = component.duplicate_pad_numbers_are_jumpers;
            let reference = footprint.reference().to_string();
            let message = match (self.dry_run, value) {
                (false, true) => format!("Added {reference} 'duplicate pad numbers are jumpers' attribute."),
                (false, false) => format!("Removed {reference} 'duplicate pad numbers are jumpers' attribute."),
                (true, true) => format!("Add {reference} 'duplicate pad numbers are jumpers' attribute."),
                (true, false) => format!("Remove {reference} 'duplicate pad numbers are jumpers' attribute."),
            };
            let row = ReportRow::new(Severity::Action, "duplicate_pad_numbers_are_jumpers", message)
                .on(footprint)
                .change(footprint.duplicate_pad_numbers_are_jumpers.to_string(), value.to_string());
            if !self.dry_run {
                self.fp_mut(fp).duplicate_pad_numbers_are_jumpers = value;
            }
            self.report(row);
        }

        let footprint = self.fp(fp);
        if self.options.update_fields && component.jumper_pad_groups != footprint.jumper_pad_groups {
            let reference = footprint.reference().to_string();
            let message = self.verb(format!("Update {reference} jumper pad groups"), format!("Updated {reference} jumper pad groups"));
            let row = ReportRow::new(Severity::Action, "update_jumper_pad_groups", message).on(footprint);
            if !self.dry_run {
                self.fp_mut(fp).jumper_pad_groups = component.jumper_pad_groups.clone();
            }
            self.report(row);
        }
    }

    fn update_fields(&mut self, fp: Fp, component: &Component, first_associated_variant: Option<&ComponentVariant>) {
        let fp_fields = self.footprint_fields(fp);
        let mut comp_fields: Vec<(String, String)> =
            component.fields.iter().filter(|(name, _)| !matches!(name.as_str(), "Reference" | "Value" | "Footprint" | "Component Class")).cloned().collect();
        if let Some(variant) = first_associated_variant {
            for (name, value) in &variant.fields {
                ordered_insert(&mut comp_fields, name, value.clone());
            }
        }
        let lookup = |map: &[(String, String)], name: &str| map.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone());
        let mut same = true;
        let mut remove_only = true;
        for (name, value) in &comp_fields {
            if lookup(&fp_fields, name).as_ref() != Some(value) {
                same = false;
                remove_only = false;
                break;
            }
        }
        if fp_fields.iter().any(|(name, _)| lookup(&comp_fields, name).is_none()) {
            same = false;
        }
        if same {
            return;
        }
        let reference = self.fp(fp).reference().to_string();
        let update = self.options.update_fields && (!remove_only || self.options.remove_extra_fields);
        let extra = |updater: &Updater, comp_fields: &[(String, String)]| {
            updater.fp(fp).fields.iter().filter(|field| !is_mandatory(field) && lookup(comp_fields, &field.name()).is_none()).map(Field::name).collect::<Vec<_>>()
        };
        if self.dry_run {
            if update {
                let row = ReportRow::new(Severity::Action, "update_fields", format!("Update {reference} fields.")).on(self.fp(fp));
                self.report(row);
            }
            if !extra(self, &comp_fields).is_empty() && self.options.remove_extra_fields {
                let message = format!("Remove {reference} footprint fields not in symbol.");
                let row = ReportRow::new(Severity::Action, "remove_extra_fields", message).on(self.fp(fp));
                self.report(row);
            }
            return;
        }
        if update {
            let row = ReportRow::new(Severity::Action, "update_fields", format!("Updated {reference} fields.")).on(self.fp(fp));
            self.report(row);
            for (name, value) in &comp_fields {
                let footprint = self.fp(fp);
                if let Some(index) = footprint.fields.iter().position(|field| field.name() == *name) {
                    set_field_text(self.fp_mut(fp).fields.get_mut(index), value);
                    continue;
                }
                let layer = if footprint.layer == F_CU { F_FAB } else { B_FAB };
                let style = self.text_style(layer);
                let mirrored = is_back_layer(&self.board, layer);
                let footprint = self.fp(fp);
                let mut text = Text::new_in_footprint(footprint.pos, footprint.layer);
                text.base.text = value.clone();
                text.base.visible = false;
                text.layer = layer;
                text.rotate(footprint.pos, footprint.orient);
                text.base.size = style.size;
                text.base.stroke_width = style.thickness;
                text.base.italic = style.italic;
                text.base.keep_upright = style.upright;
                text.base.mirrored = mirrored;
                let field = Field { text, id: FieldId::User, ordinal: footprint.next_field_ordinal(), name: name.clone() };
                self.fp_mut(fp).fields.push(field);
            }
        }
        if self.options.remove_extra_fields {
            let removed = extra(self, &comp_fields);
            if !removed.is_empty() {
                let message = format!("Removed {reference} footprint fields not in symbol.");
                let row = ReportRow::new(Severity::Action, "remove_extra_fields", message).on(self.fp(fp));
                self.report(row);
                self.fp_mut(fp).fields.retain(|field| is_mandatory(field) || !removed.contains(&field.name()));
            }
        }
    }
}

fn set_field_text(field: Option<&mut Field>, text: &str) {
    if let Some(field) = field {
        field.text.base.text = text.to_string();
    }
}
