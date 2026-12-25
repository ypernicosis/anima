// Port of KiCad 10.0.8 pcbnew/pcb_io/ipc2581/pcb_io_ipc2581.cpp (generateBOMSection, generateAvlSection).

use std::collections::{BTreeMap, BTreeSet};

use crate::pcb::footprint::{FP_DNP, FP_EXCLUDE_FROM_BOM};
use crate::pcb::text::FieldId;
use crate::pcb::text_vars::shown_text;

use super::super::Severity;
use super::package::normalized_shell;
use super::xml::NodeId;
use super::Ipc2581Writer;

struct RefDes {
    name: String,
    pkg: String,
    populate: bool,
    layer: String,
}

struct BomEntry {
    count: usize,
    pads: usize,
    category: &'static str,
    description: String,
    refdes: Vec<RefDes>,
    props: BTreeMap<String, String>,
}

impl Ipc2581Writer<'_> {
    pub(super) fn generate_bom_section(&mut self, ecad: NodeId) -> Option<NodeId> {
        let board = self.board;
        let mut entries: BTreeMap<String, BomEntry> = BTreeMap::new();
        for (index, fp_it) in board.footprints.iter().enumerate() {
            if !self.footprint_dict.contains_key(&self.package_digests[index]) {
                self.report(format!("Footprint {} not found in dictionary; BOM data may be incomplete.", fp_it.fpid.item), Severity::Warning);
                continue;
            }
            let fp = normalized_shell(board, fp_it);
            let oem_design_ref = match self.oem_ref_dict.get(&index) {
                Some(name) => name.clone(),
                None => {
                    self.report(format!("Component \"{}\" missing OEM reference; BOM entry will be skipped.", fp.fpid.item), Severity::Warning);
                    String::new()
                }
            };
            let key = self.gen_string(&oem_design_ref, Some("REF"));
            let pads = fp.pads.len();
            let excluded = fp_it.attributes & FP_EXCLUDE_FROM_BOM != 0;
            let category = if pads == 0 || excluded { "DOCUMENT" } else { "ELECTRICAL" };
            let description = fp_it
                .fields
                .iter()
                .find(|f| f.id == FieldId::Description)
                .map(|f| shown_text(board, Some(fp_it), &f.text, 0))
                .unwrap_or_default();
            let refdes = RefDes {
                name: self.component_name(index),
                pkg: fp.fpid.item.clone(),
                populate: fp.attributes & FP_DNP == 0 && !excluded,
                layer: self.layer_name_map.entry(fp_it.layer).or_default().clone(),
            };
            let props: Vec<(String, String)> = fp
                .fields
                .iter()
                .filter(|f| !f.is_mandatory() || f.id == FieldId::Value)
                .map(|f| (f.name(), shown_text(board, Some(&fp), &f.text, 0)))
                .collect();
            let entry = entries.entry(key).or_insert_with(|| BomEntry {
                count: 0,
                pads,
                category,
                description,
                refdes: Vec::new(),
                props: BTreeMap::new(),
            });
            entry.count += 1;
            entry.refdes.push(refdes);
            for (name, value) in props {
                entry.props.entry(name).or_insert(value);
            }
        }
        if entries.is_empty() {
            return None;
        }
        let bom = self.doc.new_node("Bom");
        self.doc.insert_before(self.root, bom, ecad);
        let board_name = self.board_name.clone();
        let name = self.gen_string(&board_name, Some("BOM"));
        self.add_attribute(bom, "name", &name);
        let header = self.append_node(bom, "BomHeader");
        let mut revision = self.bom_rev.clone();
        if revision.is_empty() {
            revision = board.title_block.revision.clone();
        }
        if revision.is_empty() {
            revision = "1.0".into();
        }
        self.add_attribute(header, "revision", &revision);
        let assembly = self.gen_string(&board_name, None);
        self.add_attribute(header, "assembly", &assembly);
        let step_ref = self.append_node(header, "StepRef");
        let step_name = self.gen_string(&board_name, Some("BOARD"));
        self.add_attribute(step_ref, "name", &step_name);
        for (oem_design_ref, entry) in &entries {
            let item = self.append_node(bom, "BomItem");
            self.add_attribute(item, "OEMDesignNumberRef", oem_design_ref);
            self.add_attribute(item, "quantity", &entry.count.to_string());
            self.add_attribute(item, "pinCount", &entry.pads.to_string());
            self.add_attribute(item, "category", entry.category);
            if !entry.description.is_empty() {
                self.add_attribute(item, "description", &entry.description);
            }
            for refdes in &entry.refdes {
                let node = self.append_node(item, "RefDes");
                self.add_attribute(node, "name", &refdes.name);
                let package_ref = self.gen_string(&refdes.pkg, Some("PKG"));
                self.add_attribute(node, "packageRef", &package_ref);
                self.add_attribute(node, "populate", if refdes.populate { "true" } else { "false" });
                self.add_attribute(node, "layerRef", &refdes.layer);
            }
            let characteristics = self.append_node(item, "Characteristics");
            self.add_attribute(characteristics, "category", entry.category);
            for (name, value) in &entry.props {
                let textual = self.append_node(characteristics, "Textual");
                self.add_attribute(textual, "definitionSource", "KICAD");
                self.add_attribute(textual, "textualCharacteristicName", name);
                self.add_attribute(textual, "textualCharacteristicValue", value);
            }
        }
        Some(bom)
    }

    pub(super) fn generate_avl_section(&mut self) -> Option<NodeId> {
        if self.oem_ref_dict.is_empty() {
            return None;
        }
        let board = self.board;
        let avl = self.append_node(self.root, "Avl");
        self.add_attribute(avl, "name", "Primary_Vendor_List");
        let header = self.append_node(avl, "AvlHeader");
        self.add_attribute(header, "title", "BOM");
        self.add_attribute(header, "source", "KiCad");
        self.add_attribute(header, "author", "OWNER");
        let now = self.now.clone();
        self.add_attribute(header, "datetime", &now);
        self.add_attribute(header, "version", "1");
        let mut unique_parts = BTreeSet::new();
        let mut unique_vendors: BTreeMap<String, String> = BTreeMap::new();
        let oem_refs: Vec<(usize, String)> = self.oem_ref_dict.iter().map(|(&i, n)| (i, n.clone())).collect();
        for (index, name) in oem_refs {
            if !unique_parts.insert(name.clone()) {
                continue;
            }
            let fp = &board.footprints[index];
            let part = self.append_node(avl, "AvlItem");
            let number = self.gen_string(&name, Some("REF"));
            self.add_attribute(part, "OEMDesignNumber", &number);
            let field = |field_name: &str| fp.fields.iter().find(|f| f.name() == field_name);
            let nums = [field(&self.mpn), field(&self.distpn)];
            let company = [field(&self.mfg), None];
            let company_name = [self.mfg.clone(), self.dist.clone()];
            for ii in 0..2 {
                let Some(num) = nums[ii] else { continue };
                let mpn_name = shown_text(board, Some(fp), &num.text, 0);
                if mpn_name.is_empty() {
                    continue;
                }
                let vmpn = self.append_node(part, "AvlVmpn");
                self.add_attribute(vmpn, "qualified", "false");
                self.add_attribute(vmpn, "chosen", "false");
                let mpn = self.append_node(vmpn, "AvlMpn");
                self.add_attribute(mpn, "name", &mpn_name);
                let vendor = self.append_node(vmpn, "AvlVendor");
                let mut vendor_name = String::from("UNKNOWN");
                if ii == 0 && company[ii].is_some() {
                    let text = shown_text(board, Some(fp), &company[ii].expect("checked").text, 0);
                    if !text.is_empty() {
                        vendor_name = text;
                    }
                } else if ii == 0 && !company_name[ii].is_empty() {
                    vendor_name = company_name[ii].clone();
                } else if ii == 1 && !self.dist.is_empty() {
                    vendor_name = self.dist.clone();
                }
                let next_id = format!("VENDOR_{}", unique_vendors.len());
                let inserted = !unique_vendors.contains_key(&vendor_name);
                let vendor_id = unique_vendors.entry(vendor_name.clone()).or_insert(next_id).clone();
                self.add_attribute(vendor, "enterpriseRef", &vendor_id);
                if inserted {
                    let enterprise = self.doc.new_node("Enterprise");
                    self.add_attribute(enterprise, "id", &vendor_id);
                    self.add_attribute(enterprise, "name", &vendor_name);
                    self.add_attribute(enterprise, "code", "NONE");
                    self.doc.insert_after(self.enterprise_node, enterprise);
                    self.enterprise_node = enterprise;
                }
            }
        }
        Some(avl)
    }
}
