//! Regras de DRC configuráveis do modo placa: persistência em
//! `Dev/drc-regras.json` e relatório agrupado por regra.

use std::path::Path;
use techne_core::eda::{DrcReport, DrcRules, Pcb};

pub const RULES_REL: &str = "Dev/drc-regras.json";

/// Loads the project's rules; missing or broken file falls back to defaults.
pub fn load(root: &Path) -> DrcRules {
    DrcRules::load(root, RULES_REL).unwrap_or_default()
}

pub fn save(root: &Path, rules: &DrcRules) -> Result<(), String> {
    rules.save(root, RULES_REL)
}

/// Runs the DRC with the configured rules.
pub fn run(pcb: &Pcb, rules: &DrcRules) -> DrcReport {
    pcb.drc_report(rules)
}

/// Human-readable label (lowercase, house voice) for each rule id.
#[allow(dead_code)]
pub fn rule_label(rule: &str) -> &'static str {
    match rule {
        "fora_da_placa" => "fora da placa",
        "clearance_trilha_trilha" => "clearance trilha-trilha",
        "clearance_trilha_pad" => "clearance trilha-pad",
        "clearance_pad_pad" => "clearance pad-pad",
        "largura_trilha" => "largura mínima de trilha",
        "via_tamanho" => "tamanho mínimo de via",
        "via_furo" => "furo mínimo de via",
        "via_anel" => "anel mínimo de via",
        "pad_tamanho" => "tamanho mínimo de pad",
        "borda" => "distância da borda",
        "ratsnest" | "conexoes_abertas" => "conexões abertas",
        "curto" => "curto entre redes",
        "clearance_trilha_via" => "clearance trilha-via",
        "clearance_via_pad" => "clearance via-pad",
        "clearance_via_via" => "clearance via-via",
        "furo" => "furo de pad inválido",
        "furo_furo" => "clearance furo-furo",
        "ref_duplicada" => "referência duplicada",
        "pino_solto" => "pino solto",
        "fio_solto" => "fio solto",
        "rotulo_solto" => "rótulo solto",
        "conflito_de_driver" => "conflito de driver",
        "rede_sem_driver" => "rede sem driver",
        "paridade_sem_pegada" => "componente sem pegada",
        "paridade_extra" => "pegada fora do esquema",
        "paridade_rede" => "rede divergente",
        "paridade_valor" => "valor divergente",
        _ => "outra regra",
    }
}

/// One line per rule with at least one violation, sorted by rule id.
#[allow(dead_code)]
pub fn report_lines(report: &DrcReport) -> Vec<String> {
    report
        .by_rule
        .iter()
        .map(|(rule, n)| format!("{n} × {}", rule_label(rule)))
        .collect()
}

/// Short summary of the active rules for the panel header.
#[allow(dead_code)]
pub fn rules_summary(rules: &DrcRules) -> String {
    format!(
        "clearance {:.2} · trilha {:.2} · via {:.2}/{:.2} · pad {:.2} · borda {:.2} · furos {:.2} mm",
        rules.clearance,
        rules.min_track_width,
        rules.min_via_size,
        rules.min_via_drill,
        rules.min_pad_size,
        rules.edge_clearance,
        rules.min_hole_clearance
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use techne_core::eda::{Layer, Pcb, Track};

    #[test]
    fn as_regras_persistem_em_json_e_o_padrao_volta_quando_falta() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(load(d.path()), DrcRules::default());
        let mut rules = DrcRules::default();
        rules.clearance = 0.35;
        rules.min_track_width = 0.3;
        rules.edge_clearance = 0.5;
        save(d.path(), &rules).unwrap();
        assert!(d.path().join(RULES_REL).is_file());
        let text = std::fs::read_to_string(d.path().join(RULES_REL)).unwrap();
        assert!(text.contains("\"clearance\": 0.35"), "{text}");
        assert_eq!(load(d.path()), rules);
        // partial JSON fills the missing fields with defaults
        std::fs::write(d.path().join(RULES_REL), r#"{"clearance": 0.4}"#).unwrap();
        let partial = load(d.path());
        assert_eq!(partial.clearance, 0.4);
        assert_eq!(partial.min_track_width, DrcRules::default().min_track_width);
    }

    #[test]
    fn o_relatorio_agrupa_por_regra() {
        let mut pcb = Pcb::new("t", 50.0, 50.0);
        pcb.tracks.push(Track {
            a: (10.0, 10.0),
            b: (20.0, 10.0),
            width: 0.1,
            layer: Layer::Top,
            net: "A".into(),
        });
        let mut rules = DrcRules::default();
        rules.min_track_width = 0.25;
        let report = run(&pcb, &rules);
        assert_eq!(report.count("largura_trilha"), 1);
        let lines = report_lines(&report);
        assert!(
            lines.iter().any(|l| l.contains("largura mínima de trilha")),
            "{lines:?}"
        );
        assert!(rules_summary(&rules).contains("trilha 0.25"));
        assert_eq!(rule_label("desconhecida"), "outra regra");
        assert_eq!(report.errors(), 1);
    }
}
