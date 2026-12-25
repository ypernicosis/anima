//! Sincronização esquema → placa com revisão: preserva posições, preserva
//! pegadas que só existem na placa e mapeia pads por número de pino quando o
//! componente tem uma pegada atribuída (`Comp.footprint`).

use super::*;
use std::collections::HashMap;

/// One pad of a library footprint, already in local mm and numbered.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PadTemplate {
    pub number: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    #[serde(default)]
    pub round: bool,
    #[serde(default)]
    pub rotation: f32,
    #[serde(default)]
    pub kind: PadKind,
    #[serde(default)]
    pub drill: f32,
}

/// Named set of pads for one library footprint.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FootprintTemplate {
    pub name: String,
    pub pads: Vec<PadTemplate>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncKind {
    Added,
    Updated,
    Removed,
    Kept,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SyncChange {
    pub reference: String,
    pub kind: SyncKind,
    pub detail: String,
}

/// What a sync would change / did change. The UI shows this before applying.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SyncReport {
    pub added: Vec<String>,
    pub updated: Vec<String>,
    pub removed: Vec<String>,
    pub kept: Vec<String>,
    pub no_footprint: Vec<String>,
    pub changes: Vec<SyncChange>,
    pub warnings: Vec<String>,
}

impl SyncReport {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.updated.is_empty() && self.removed.is_empty()
    }

    pub fn summary(&self) -> String {
        format!(
            "{} nova{} · {} alterada{} · {} removida{} · {} mantida{}",
            self.added.len(),
            if self.added.len() == 1 { "" } else { "s" },
            self.updated.len(),
            if self.updated.len() == 1 { "" } else { "s" },
            self.removed.len(),
            if self.removed.len() == 1 { "" } else { "s" },
            self.kept.len(),
            if self.kept.len() == 1 { "" } else { "s" },
        )
    }
}

fn generic_pads(c: &Comp, nets: &HashMap<(String, u8), String>) -> Vec<Pad> {
    let mut pads = Vec::new();
    for (pin, px, py) in c.symbol.pins() {
        let net = nets
            .get(&(c.reference.clone(), *pin))
            .cloned()
            .unwrap_or_default();
        let (x, y) = if c.symbol.two_pin() {
            if *pin == 1 {
                (-3.75, 0.0)
            } else {
                (3.75, 0.0)
            }
        } else if c.symbol == Symbol::Ground {
            (0.0, 0.0)
        } else {
            (*px, *py)
        };
        let size = if c.symbol == Symbol::Ground { 2.4 } else { 1.8 };
        pads.push(Pad::smd(
            &pin.to_string(),
            &net,
            x,
            y,
            size,
            size,
            c.symbol == Symbol::Ground,
        ));
    }
    pads
}

fn pin_net(c: &Comp, nets: &HashMap<(String, u8), String>, pad_number: &str) -> Option<String> {
    let pin: u8 = pad_number.trim().parse().ok()?;
    c.symbol.pins().iter().any(|(n, _, _)| *n == pin).then(|| {
        nets.get(&(c.reference.clone(), pin))
            .cloned()
            .unwrap_or_default()
    })
}

fn pads_from_template(
    c: &Comp,
    tpl: &[PadTemplate],
    nets: &HashMap<(String, u8), String>,
) -> Vec<Pad> {
    tpl.iter()
        .map(|t| Pad {
            number: t.number.clone(),
            net: pin_net(c, nets, &t.number).unwrap_or_default(),
            x: t.x,
            y: t.y,
            w: t.w,
            h: t.h,
            round: t.round,
            rotation: t.rotation,
            kind: t.kind,
            drill: t.drill,
        })
        .collect()
}

fn same_layout(a: &[Pad], tpl: &[PadTemplate]) -> bool {
    a.len() == tpl.len()
        && a.iter().zip(tpl).all(|(p, t)| {
            p.number == t.number
                && (p.x - t.x).abs() < 1e-4
                && (p.y - t.y).abs() < 1e-4
                && (p.w - t.w).abs() < 1e-4
                && (p.h - t.h).abs() < 1e-4
                && p.round == t.round
        })
}

fn find_template<'a>(
    templates: &'a BTreeMap<String, Vec<PadTemplate>>,
    name: &str,
) -> Option<&'a Vec<PadTemplate>> {
    if name.is_empty() {
        return None;
    }
    templates.get(name).or_else(|| {
        templates
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v)
    })
}

impl Pcb {
    /// Computes the sync on a copy so the UI can show the review sheet before
    /// applying. Returns the new board and the report.
    pub fn plan_sync(
        &self,
        s: &Schematic,
        templates: &BTreeMap<String, Vec<PadTemplate>>,
    ) -> (Pcb, SyncReport) {
        let mut next = self.clone();
        let report = next.sync_from_schematic(s, templates);
        (next, report)
    }

    /// Creates/updates footprints from the schematic, preserving board
    /// positions and board-only footprints. Returns what changed.
    pub fn sync_from_schematic(
        &mut self,
        s: &Schematic,
        templates: &BTreeMap<String, Vec<PadTemplate>>,
    ) -> SyncReport {
        let nets = s.pin_nets();
        let mut report = SyncReport::default();
        let mut keep: HashSet<String> = HashSet::new();

        for c in &s.comps {
            keep.insert(c.reference.clone());
            let existing = self
                .footprints
                .iter()
                .position(|f| f.reference == c.reference);
            let assigned = c.footprint.trim();
            let tpl = find_template(templates, assigned);

            if let Some(i) = existing {
                let old = self.footprints[i].clone();
                let mut fp = old.clone();
                let mut detail: Vec<&'static str> = Vec::new();
                if fp.value != c.value {
                    fp.value = c.value.clone();
                    detail.push("valor");
                }
                if fp.rotation != c.rotation {
                    fp.rotation = c.rotation;
                    detail.push("rotação");
                }
                let mut nets_changed = false;
                if let Some(tpl) = tpl {
                    if same_layout(&fp.pads, tpl) {
                        for p in &mut fp.pads {
                            if let Some(net) = pin_net(c, &nets, &p.number) {
                                if p.net != net {
                                    p.net = net;
                                    nets_changed = true;
                                }
                            }
                        }
                    } else {
                        fp.pads = pads_from_template(c, tpl, &nets);
                        detail.push("pegada");
                    }
                } else if fp.pads.is_empty() {
                    fp.pads = generic_pads(c, &nets);
                    detail.push("pads");
                } else {
                    // Keep the pads already on the board (generic, imported or
                    // placed by hand) and update only their nets by pin number.
                    for p in &mut fp.pads {
                        if let Some(net) = pin_net(c, &nets, &p.number) {
                            if p.net != net {
                                p.net = net;
                                nets_changed = true;
                            }
                        }
                    }
                    if !assigned.is_empty() {
                        report.warnings.push(format!(
                            "{}: pegada «{}» não está na biblioteca; os pads atuais foram mantidos",
                            c.reference, assigned
                        ));
                    }
                }
                if nets_changed {
                    detail.push("redes");
                }
                let meta = self.meta.entry(c.reference.clone()).or_default();
                if meta.origin.is_empty() {
                    meta.origin = "esquema".into();
                }
                if !assigned.is_empty() {
                    meta.library_id = assigned.to_string();
                }
                if fp.pads.is_empty() {
                    fp.pads = if let Some(tpl) = tpl {
                        pads_from_template(c, tpl, &nets)
                    } else {
                        generic_pads(c, &nets)
                    };
                    detail.push("pads");
                }
                if fp != old {
                    self.footprints[i] = fp;
                    report.updated.push(c.reference.clone());
                    let detail = if detail.is_empty() {
                        "atualizada".to_string()
                    } else {
                        detail.join(", ")
                    };
                    report.changes.push(SyncChange {
                        reference: c.reference.clone(),
                        kind: SyncKind::Updated,
                        detail,
                    });
                } else {
                    report.kept.push(c.reference.clone());
                }
                if assigned.is_empty() {
                    report.no_footprint.push(c.reference.clone());
                }
            } else {
                let (pads, mut origin) = if let Some(tpl) = tpl {
                    (pads_from_template(c, tpl, &nets), "esquema")
                } else {
                    if assigned.is_empty() {
                        report.no_footprint.push(c.reference.clone());
                    } else {
                        report.warnings.push(format!(
                            "{}: pegada «{}» não está na biblioteca; pegada genérica criada",
                            c.reference, assigned
                        ));
                    }
                    (generic_pads(c, &nets), "esquema")
                };
                if origin.is_empty() {
                    origin = "esquema";
                }
                let fp = Footprint {
                    reference: c.reference.clone(),
                    value: c.value.clone(),
                    x: c.x,
                    y: c.y,
                    rotation: c.rotation,
                    pads,
                };
                self.footprints.push(fp);
                let meta = self.meta.entry(c.reference.clone()).or_default();
                meta.origin = origin.to_string();
                if !assigned.is_empty() {
                    meta.library_id = assigned.to_string();
                }
                report.added.push(c.reference.clone());
                report.changes.push(SyncChange {
                    reference: c.reference.clone(),
                    kind: SyncKind::Added,
                    detail: if assigned.is_empty() {
                        "nova (pegada genérica)".into()
                    } else {
                        format!("nova ({assigned})")
                    },
                });
            }
        }

        // Removals: only footprints this board generated from the schematic
        // before. Board-only/library/imported footprints are kept and listed.
        let mut removed = Vec::new();
        for f in &self.footprints {
            if keep.contains(&f.reference) {
                continue;
            }
            let origin = self.footprint_origin(&f.reference);
            if origin == "esquema" {
                removed.push(f.reference.clone());
                report.changes.push(SyncChange {
                    reference: f.reference.clone(),
                    kind: SyncKind::Removed,
                    detail: "saiu do esquema".into(),
                });
            } else {
                report.changes.push(SyncChange {
                    reference: f.reference.clone(),
                    kind: SyncKind::Kept,
                    detail: "fora do esquema (mantida)".into(),
                });
            }
        }
        if !removed.is_empty() {
            self.footprints.retain(|f| !removed.contains(&f.reference));
            for r in &removed {
                self.meta.remove(r);
            }
            report.removed = removed;
            report.warnings.push(format!(
                "{} pegada(s) geradas pelo esquema foram removidas (as da placa foram mantidas)",
                report.removed.len()
            ));
        }
        // Drop meta of footprints that no longer exist.
        let refs: HashSet<String> = self
            .footprints
            .iter()
            .map(|f| f.reference.clone())
            .collect();
        self.meta.retain(|k, _| refs.contains(k));
        report
    }

    /// Marks a footprint inserted by hand/library or imported so sync keeps it.
    pub fn keep_footprint(&mut self, reference: &str, origin: &str) {
        self.meta.entry(reference.to_string()).or_default().origin = origin.to_string();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet() -> Schematic {
        let mut s = Schematic::default();
        let r = s.add(Symbol::Resistor, 20.0, 20.0);
        s.comps[r].value = "1k".into();
        s.comps[r].footprint = "0805".into();
        let g = s.add(Symbol::Ground, 20.0, 30.0);
        s.wires.push(Wire {
            a: (15.0, 20.0),
            b: (25.0, 20.0),
        });
        s.labels.push(Label {
            text: "A".into(),
            x: 25.0,
            y: 20.0,
        });
        let _ = g;
        s
    }

    fn templates() -> BTreeMap<String, Vec<PadTemplate>> {
        let mut m = BTreeMap::new();
        m.insert(
            "0805".to_string(),
            vec![
                PadTemplate {
                    number: "1".into(),
                    x: -1.0,
                    y: 0.0,
                    w: 1.0,
                    h: 1.05,
                    round: false,
                    rotation: 0.0,
                    kind: PadKind::Smd,
                    drill: 0.0,
                },
                PadTemplate {
                    number: "2".into(),
                    x: 1.0,
                    y: 0.0,
                    w: 1.0,
                    h: 1.05,
                    round: false,
                    rotation: 0.0,
                    kind: PadKind::Smd,
                    drill: 0.0,
                },
            ],
        );
        m
    }

    #[test]
    fn sync_usa_a_pegada_atribuida_e_mapeia_redes_por_numero() {
        let s = sheet();
        let mut p = Pcb::new("p", 60.0, 60.0);
        let rep = p.sync_from_schematic(&s, &templates());
        assert_eq!(rep.added.len(), 2);
        let r1 = p.footprints.iter().find(|f| f.reference == "R1").unwrap();
        assert_eq!(r1.pads.len(), 2);
        assert!((r1.pads[0].x + 1.0).abs() < 1e-5);
        assert_eq!(r1.pads[0].net, "A");
        assert_eq!(r1.pads[1].net, "A");
        assert_eq!(p.footprint_origin("R1"), "esquema");
    }

    #[test]
    fn sync_preserva_posicao_e_pegada_da_placa() {
        let s = sheet();
        let mut p = Pcb::new("p", 60.0, 60.0);
        p.sync_from_schematic(&s, &templates());
        p.footprints[0].x = 42.0;
        p.footprints[0].y = 17.0;
        // a library footprint placed by hand, not in the schematic
        p.footprints.push(Footprint {
            reference: "J9".into(),
            value: "MINHA-2P".into(),
            x: 50.0,
            y: 50.0,
            rotation: 0,
            pads: vec![Pad::smd("1", "", 0.0, 0.0, 1.6, 1.6, true)],
        });
        p.keep_footprint("J9", "placa");
        let mut s2 = s.clone();
        s2.comps[0].value = "2k".into();
        let (next, rep) = p.plan_sync(&s2, &templates());
        assert_eq!(rep.updated, vec!["R1".to_string()]);
        assert!(rep.removed.is_empty());
        assert!(next.footprints.iter().any(|f| f.reference == "J9"));
        let r1 = next
            .footprints
            .iter()
            .find(|f| f.reference == "R1")
            .unwrap();
        assert_eq!((r1.x, r1.y), (42.0, 17.0));
        assert_eq!(r1.value, "2k");
        // the plan did not touch the original board
        assert_eq!(
            p.footprints
                .iter()
                .find(|f| f.reference == "R1")
                .unwrap()
                .value,
            "1k"
        );
    }

    #[test]
    fn sync_remove_so_pegadas_geradas_pelo_esquema() {
        let s = sheet();
        let mut p = Pcb::new("p", 60.0, 60.0);
        p.sync_from_schematic(&s, &templates());
        let mut s2 = s.clone();
        s2.comps.retain(|c| c.reference != "R1");
        let rep = p.sync_from_schematic(&s2, &templates());
        assert_eq!(rep.removed, vec!["R1".to_string()]);
        assert!(!p.footprints.iter().any(|f| f.reference == "R1"));
        // ground symbol (no footprint assigned) was generated by the schematic
        assert!(p.footprints.iter().any(|f| f.reference == "GND1"));
    }
}
