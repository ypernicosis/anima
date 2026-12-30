//! Biblioteca de símbolos e pegadas do modo placa.
//!
//! A biblioteca embutida (`LIB_SYMBOLS`, `LIB_FOOTPRINTS`) é estática e cobre
//! os componentes e encapsulamentos comuns. A biblioteca do usuário
//! (`UserLibrary`) é JSON no projeto (`Dev/biblioteca.json`) e soma entradas
//! próprias (símbolos com nome/valor padrão e pegadas com pads em mm) às
//! embutidas. A busca ignora caixa e acentos.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use techne_core::eda::{Footprint, Pad, PadKind, PadTemplate, Symbol};

/// One built-in symbol row.
#[derive(Clone, Copy, Debug)]
pub struct LibSymbol {
    pub symbol: Symbol,
    pub name: &'static str,
    pub tags: &'static str,
    pub value: &'static str,
}

/// Built-in symbols (12).
pub static LIB_SYMBOLS: &[LibSymbol] = &[
    LibSymbol {
        symbol: Symbol::Resistor,
        name: "resistor",
        tags: "r resistor resistencia ohm",
        value: "1k",
    },
    LibSymbol {
        symbol: Symbol::Capacitor,
        name: "capacitor",
        tags: "c capacitor capacitancia farad",
        value: "100n",
    },
    LibSymbol {
        symbol: Symbol::Inductor,
        name: "indutor",
        tags: "l indutor bobina henry",
        value: "10u",
    },
    LibSymbol {
        symbol: Symbol::Diode,
        name: "diodo",
        tags: "d diodo retificador 1n4148",
        value: "1N4148",
    },
    LibSymbol {
        symbol: Symbol::Led,
        name: "led",
        tags: "led diodo emissor luz",
        value: "LED",
    },
    LibSymbol {
        symbol: Symbol::Transistor,
        name: "transistor",
        tags: "q bjt npn bc547 transistor",
        value: "BC547",
    },
    LibSymbol {
        symbol: Symbol::Pnp,
        name: "transistor pnp",
        tags: "q bjt pnp bc557 transistor",
        value: "BC557",
    },
    LibSymbol {
        symbol: Symbol::Ic,
        name: "CI",
        tags: "u circuito integrado chip ic",
        value: "CI",
    },
    LibSymbol {
        symbol: Symbol::Crystal,
        name: "cristal",
        tags: "y cristal oscilador quartz xtal",
        value: "16MHz",
    },
    LibSymbol {
        symbol: Symbol::Connector,
        name: "conector",
        tags: "j conector header plug soquete",
        value: "2P",
    },
    LibSymbol {
        symbol: Symbol::Source,
        name: "fonte",
        tags: "v fonte tensao bateria alimentacao",
        value: "5V",
    },
    LibSymbol {
        symbol: Symbol::Ground,
        name: "terra",
        tags: "gnd terra ground referencia 0",
        value: "GND",
    },
];

/// A pad of a library footprint, in mm and local to the footprint.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct PadSpec {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    #[serde(default)]
    pub round: bool,
}

/// One built-in footprint row.
#[derive(Clone, Copy, Debug)]
pub struct LibFootprint {
    pub name: &'static str,
    pub prefix: &'static str,
    pub tags: &'static str,
    pub pads: &'static [PadSpec],
}

const LIB_0402: [PadSpec; 2] = [
    PadSpec {
        x: -0.5,
        y: 0.0,
        w: 0.6,
        h: 0.65,
        round: false,
    },
    PadSpec {
        x: 0.5,
        y: 0.0,
        w: 0.6,
        h: 0.65,
        round: false,
    },
];
const LIB_0603: [PadSpec; 2] = [
    PadSpec {
        x: -0.8,
        y: 0.0,
        w: 0.9,
        h: 0.95,
        round: false,
    },
    PadSpec {
        x: 0.8,
        y: 0.0,
        w: 0.9,
        h: 0.95,
        round: false,
    },
];
const LIB_0805: [PadSpec; 2] = [
    PadSpec {
        x: -1.0,
        y: 0.0,
        w: 1.0,
        h: 1.05,
        round: false,
    },
    PadSpec {
        x: 1.0,
        y: 0.0,
        w: 1.0,
        h: 1.05,
        round: false,
    },
];
const LIB_1206: [PadSpec; 2] = [
    PadSpec {
        x: -1.6,
        y: 0.0,
        w: 1.2,
        h: 1.6,
        round: false,
    },
    PadSpec {
        x: 1.6,
        y: 0.0,
        w: 1.2,
        h: 1.6,
        round: false,
    },
];
const LIB_SOT23: [PadSpec; 3] = [
    PadSpec {
        x: -0.95,
        y: -0.95,
        w: 0.6,
        h: 1.0,
        round: false,
    },
    PadSpec {
        x: -0.95,
        y: 0.95,
        w: 0.6,
        h: 1.0,
        round: false,
    },
    PadSpec {
        x: 0.95,
        y: 0.0,
        w: 0.6,
        h: 1.0,
        round: false,
    },
];
const LIB_SOIC8: [PadSpec; 8] = [
    PadSpec {
        x: -2.7,
        y: -1.905,
        w: 1.5,
        h: 0.6,
        round: false,
    },
    PadSpec {
        x: -2.7,
        y: -0.635,
        w: 1.5,
        h: 0.6,
        round: false,
    },
    PadSpec {
        x: -2.7,
        y: 0.635,
        w: 1.5,
        h: 0.6,
        round: false,
    },
    PadSpec {
        x: -2.7,
        y: 1.905,
        w: 1.5,
        h: 0.6,
        round: false,
    },
    PadSpec {
        x: 2.7,
        y: 1.905,
        w: 1.5,
        h: 0.6,
        round: false,
    },
    PadSpec {
        x: 2.7,
        y: 0.635,
        w: 1.5,
        h: 0.6,
        round: false,
    },
    PadSpec {
        x: 2.7,
        y: -0.635,
        w: 1.5,
        h: 0.6,
        round: false,
    },
    PadSpec {
        x: 2.7,
        y: -1.905,
        w: 1.5,
        h: 0.6,
        round: false,
    },
];
const LIB_DIP8: [PadSpec; 8] = [
    PadSpec {
        x: -3.81,
        y: -3.81,
        w: 1.6,
        h: 1.6,
        round: true,
    },
    PadSpec {
        x: -3.81,
        y: -1.27,
        w: 1.6,
        h: 1.6,
        round: true,
    },
    PadSpec {
        x: -3.81,
        y: 1.27,
        w: 1.6,
        h: 1.6,
        round: true,
    },
    PadSpec {
        x: -3.81,
        y: 3.81,
        w: 1.6,
        h: 1.6,
        round: true,
    },
    PadSpec {
        x: 3.81,
        y: 3.81,
        w: 1.6,
        h: 1.6,
        round: true,
    },
    PadSpec {
        x: 3.81,
        y: 1.27,
        w: 1.6,
        h: 1.6,
        round: true,
    },
    PadSpec {
        x: 3.81,
        y: -1.27,
        w: 1.6,
        h: 1.6,
        round: true,
    },
    PadSpec {
        x: 3.81,
        y: -3.81,
        w: 1.6,
        h: 1.6,
        round: true,
    },
];
const LIB_QFP32: [PadSpec; 32] = [
    PadSpec {
        x: -4.2,
        y: -3e+00,
        w: 1.4,
        h: 0.5,
        round: false,
    },
    PadSpec {
        x: -4.2,
        y: -2e+00,
        w: 1.4,
        h: 0.5,
        round: false,
    },
    PadSpec {
        x: -4.2,
        y: -1e+00,
        w: 1.4,
        h: 0.5,
        round: false,
    },
    PadSpec {
        x: -4.2,
        y: -0.4,
        w: 1.4,
        h: 0.5,
        round: false,
    },
    PadSpec {
        x: -4.2,
        y: 0.4,
        w: 1.4,
        h: 0.5,
        round: false,
    },
    PadSpec {
        x: -4.2,
        y: 1e+00,
        w: 1.4,
        h: 0.5,
        round: false,
    },
    PadSpec {
        x: -4.2,
        y: 2e+00,
        w: 1.4,
        h: 0.5,
        round: false,
    },
    PadSpec {
        x: -4.2,
        y: 3e+00,
        w: 1.4,
        h: 0.5,
        round: false,
    },
    PadSpec {
        x: -3e+00,
        y: 4.2,
        w: 0.5,
        h: 1.4,
        round: false,
    },
    PadSpec {
        x: -2e+00,
        y: 4.2,
        w: 0.5,
        h: 1.4,
        round: false,
    },
    PadSpec {
        x: -1e+00,
        y: 4.2,
        w: 0.5,
        h: 1.4,
        round: false,
    },
    PadSpec {
        x: -0.4,
        y: 4.2,
        w: 0.5,
        h: 1.4,
        round: false,
    },
    PadSpec {
        x: 0.4,
        y: 4.2,
        w: 0.5,
        h: 1.4,
        round: false,
    },
    PadSpec {
        x: 1e+00,
        y: 4.2,
        w: 0.5,
        h: 1.4,
        round: false,
    },
    PadSpec {
        x: 2e+00,
        y: 4.2,
        w: 0.5,
        h: 1.4,
        round: false,
    },
    PadSpec {
        x: 3e+00,
        y: 4.2,
        w: 0.5,
        h: 1.4,
        round: false,
    },
    PadSpec {
        x: 4.2,
        y: 3e+00,
        w: 1.4,
        h: 0.5,
        round: false,
    },
    PadSpec {
        x: 4.2,
        y: 2e+00,
        w: 1.4,
        h: 0.5,
        round: false,
    },
    PadSpec {
        x: 4.2,
        y: 1e+00,
        w: 1.4,
        h: 0.5,
        round: false,
    },
    PadSpec {
        x: 4.2,
        y: 0.4,
        w: 1.4,
        h: 0.5,
        round: false,
    },
    PadSpec {
        x: 4.2,
        y: -0.4,
        w: 1.4,
        h: 0.5,
        round: false,
    },
    PadSpec {
        x: 4.2,
        y: -1e+00,
        w: 1.4,
        h: 0.5,
        round: false,
    },
    PadSpec {
        x: 4.2,
        y: -2e+00,
        w: 1.4,
        h: 0.5,
        round: false,
    },
    PadSpec {
        x: 4.2,
        y: -3e+00,
        w: 1.4,
        h: 0.5,
        round: false,
    },
    PadSpec {
        x: 3e+00,
        y: -4.2,
        w: 0.5,
        h: 1.4,
        round: false,
    },
    PadSpec {
        x: 2e+00,
        y: -4.2,
        w: 0.5,
        h: 1.4,
        round: false,
    },
    PadSpec {
        x: 1e+00,
        y: -4.2,
        w: 0.5,
        h: 1.4,
        round: false,
    },
    PadSpec {
        x: 0.4,
        y: -4.2,
        w: 0.5,
        h: 1.4,
        round: false,
    },
    PadSpec {
        x: -0.4,
        y: -4.2,
        w: 0.5,
        h: 1.4,
        round: false,
    },
    PadSpec {
        x: -1e+00,
        y: -4.2,
        w: 0.5,
        h: 1.4,
        round: false,
    },
    PadSpec {
        x: -2e+00,
        y: -4.2,
        w: 0.5,
        h: 1.4,
        round: false,
    },
    PadSpec {
        x: -3e+00,
        y: -4.2,
        w: 0.5,
        h: 1.4,
        round: false,
    },
];
const LIB_PAD1X1: [PadSpec; 1] = [PadSpec {
    x: 0.0,
    y: 0.0,
    w: 1.0,
    h: 1.0,
    round: true,
}];
const LIB_HC49: [PadSpec; 2] = [
    PadSpec {
        x: -2.44,
        y: 0.0,
        w: 1.5,
        h: 1.5,
        round: true,
    },
    PadSpec {
        x: 2.44,
        y: 0.0,
        w: 1.5,
        h: 1.5,
        round: true,
    },
];

/// Built-in footprints (10).
pub static LIB_FOOTPRINTS: &[LibFootprint] = &[
    LibFootprint {
        name: "0402",
        prefix: "R",
        tags: "smd resistor capacitor 1005 0402",
        pads: &LIB_0402,
    },
    LibFootprint {
        name: "0603",
        prefix: "R",
        tags: "smd resistor capacitor 1608",
        pads: &LIB_0603,
    },
    LibFootprint {
        name: "0805",
        prefix: "R",
        tags: "smd resistor capacitor 2012",
        pads: &LIB_0805,
    },
    LibFootprint {
        name: "1206",
        prefix: "R",
        tags: "smd resistor capacitor 3216",
        pads: &LIB_1206,
    },
    LibFootprint {
        name: "SOT-23",
        prefix: "Q",
        tags: "smd transistor sot23 3 pinos",
        pads: &LIB_SOT23,
    },
    LibFootprint {
        name: "SOIC-8",
        prefix: "U",
        tags: "smd ci integrado 8 pinos",
        pads: &LIB_SOIC8,
    },
    LibFootprint {
        name: "DIP-8",
        prefix: "U",
        tags: "tht ci integrado 8 pinos",
        pads: &LIB_DIP8,
    },
    LibFootprint {
        name: "QFP-32",
        prefix: "U",
        tags: "smd ci integrado qfp 32 pinos",
        pads: &LIB_QFP32,
    },
    LibFootprint {
        name: "PAD-1x1",
        prefix: "TP",
        tags: "pad 1x1 teste test point ponto",
        pads: &LIB_PAD1X1,
    },
    LibFootprint {
        name: "HC-49",
        prefix: "Y",
        tags: "cristal oscilador quartz tht 2 pinos",
        pads: &LIB_HC49,
    },
];

fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let lc = c.to_ascii_lowercase();
        let mapped = match lc {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            other => other,
        };
        out.push(mapped);
    }
    out
}

/// Case/accent-insensitive search of the library rows.
pub fn library_match(query: &str, name: &str, tags: &str) -> bool {
    let q = fold(query.trim());
    if q.is_empty() {
        return true;
    }
    fold(name).contains(&q) || fold(tags).contains(&q)
}

/// A custom symbol: a built-in glyph with its own name, tags and default value.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CustomSymbol {
    pub name: String,
    pub symbol: Symbol,
    #[serde(default)]
    pub tags: String,
    #[serde(default)]
    pub value: String,
}

/// A custom footprint persisted in the project library.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CustomFootprint {
    pub name: String,
    #[serde(default = "default_prefix")]
    pub prefix: String,
    #[serde(default)]
    pub tags: String,
    pub pads: Vec<PadSpec>,
}

fn default_prefix() -> String {
    "U".into()
}

/// The project's own library (`Dev/biblioteca.json`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UserLibrary {
    pub symbols: Vec<CustomSymbol>,
    pub footprints: Vec<CustomFootprint>,
}

impl UserLibrary {
    pub const REL: &'static str = "Dev/biblioteca.json";

    /// Loads the project library; a missing or broken file is an empty library.
    pub fn load(root: &Path) -> UserLibrary {
        std::fs::read_to_string(root.join(Self::REL))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, root: &Path) -> Result<(), String> {
        let path = root.join(Self::REL);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        techne_core::vault::write_atomic(&path, &text).map_err(|e| e.to_string())
    }

    #[allow(dead_code)]
    pub fn add_footprint(&mut self, fp: CustomFootprint) -> Result<(), String> {
        let name = fp.name.trim();
        if name.is_empty() {
            return Err("a pegada precisa de um nome".into());
        }
        if fp.pads.is_empty() {
            return Err("a pegada precisa de pelo menos um pad".into());
        }
        if fp.pads.iter().any(|p| p.w <= 0.0 || p.h <= 0.0) {
            return Err("todo pad precisa de largura e altura maiores que zero".into());
        }
        if LIB_FOOTPRINTS
            .iter()
            .any(|b| b.name.eq_ignore_ascii_case(name))
            || self
                .footprints
                .iter()
                .any(|f| f.name.eq_ignore_ascii_case(name))
        {
            return Err(format!("já existe pegada chamada {name}"));
        }
        let prefix = if fp.prefix.trim().is_empty() {
            "U".to_string()
        } else {
            fp.prefix.trim().to_string()
        };
        self.footprints.push(CustomFootprint {
            name: name.to_string(),
            prefix,
            tags: fp.tags.clone(),
            pads: fp.pads,
        });
        Ok(())
    }

    #[allow(dead_code)]
    pub fn add_symbol(&mut self, sym: CustomSymbol) -> Result<(), String> {
        let name = sym.name.trim();
        if name.is_empty() {
            return Err("o símbolo precisa de um nome".into());
        }
        if LIB_SYMBOLS
            .iter()
            .any(|b| b.name.eq_ignore_ascii_case(name))
            || self
                .symbols
                .iter()
                .any(|s| s.name.eq_ignore_ascii_case(name))
        {
            return Err(format!("já existe símbolo chamado {name}"));
        }
        self.symbols.push(CustomSymbol {
            name: name.to_string(),
            symbol: sym.symbol,
            tags: sym.tags.clone(),
            value: if sym.value.trim().is_empty() {
                "1".into()
            } else {
                sym.value.trim().to_string()
            },
        });
        Ok(())
    }

    #[allow(dead_code)]
    pub fn remove_footprint(&mut self, name: &str) -> bool {
        let before = self.footprints.len();
        self.footprints
            .retain(|f| !f.name.eq_ignore_ascii_case(name));
        self.footprints.len() < before
    }

    #[allow(dead_code)]
    pub fn remove_symbol(&mut self, name: &str) -> bool {
        let before = self.symbols.len();
        self.symbols.retain(|s| !s.name.eq_ignore_ascii_case(name));
        self.symbols.len() < before
    }
}

/// Owned symbol row for the UI (built-in + custom).
#[derive(Clone, Debug, PartialEq)]
pub struct SymbolView {
    pub symbol: Symbol,
    pub name: String,
    pub tags: String,
    pub value: String,
    pub custom: bool,
}

/// Owned footprint row for the UI (built-in + custom).
#[derive(Clone, Debug, PartialEq)]
pub struct FootprintView {
    pub name: String,
    pub prefix: String,
    pub tags: String,
    pub pads: Vec<PadSpec>,
    pub custom: bool,
}

pub fn symbol_views(lib: &UserLibrary) -> Vec<SymbolView> {
    let mut out: Vec<SymbolView> = LIB_SYMBOLS
        .iter()
        .map(|s| SymbolView {
            symbol: s.symbol,
            name: s.name.into(),
            tags: s.tags.into(),
            value: s.value.into(),
            custom: false,
        })
        .collect();
    for s in &lib.symbols {
        out.push(SymbolView {
            symbol: s.symbol,
            name: s.name.clone(),
            tags: s.tags.clone(),
            value: s.value.clone(),
            custom: true,
        });
    }
    out
}

pub fn footprint_views(lib: &UserLibrary) -> Vec<FootprintView> {
    let mut out: Vec<FootprintView> = LIB_FOOTPRINTS
        .iter()
        .map(|f| FootprintView {
            name: f.name.into(),
            prefix: f.prefix.into(),
            tags: f.tags.into(),
            pads: f.pads.to_vec(),
            custom: false,
        })
        .collect();
    for f in &lib.footprints {
        out.push(FootprintView {
            name: f.name.clone(),
            prefix: f.prefix.clone(),
            tags: f.tags.clone(),
            pads: f.pads.clone(),
            custom: true,
        });
    }
    out
}

#[allow(dead_code)]
pub fn search_symbols(lib: &UserLibrary, query: &str) -> Vec<SymbolView> {
    symbol_views(lib)
        .into_iter()
        .filter(|s| library_match(query, &s.name, &s.tags))
        .collect()
}

#[allow(dead_code)]
pub fn search_footprints(lib: &UserLibrary, query: &str) -> Vec<FootprintView> {
    footprint_views(lib)
        .into_iter()
        .filter(|f| library_match(query, &f.name, &f.tags))
        .collect()
}

pub fn find_footprint(lib: &UserLibrary, name: &str) -> Option<FootprintView> {
    footprint_views(lib)
        .into_iter()
        .find(|f| f.name.eq_ignore_ascii_case(name.trim()))
}

#[allow(dead_code)]
pub fn find_symbol(lib: &UserLibrary, name: &str) -> Option<SymbolView> {
    symbol_views(lib)
        .into_iter()
        .find(|s| s.name.eq_ignore_ascii_case(name.trim()))
}

/// Pads of a library row as numbered templates for the sync engine.
pub fn templates_for(view: &FootprintView) -> Vec<PadTemplate> {
    view.pads
        .iter()
        .enumerate()
        .map(|(i, p)| PadTemplate {
            number: (i + 1).to_string(),
            x: p.x,
            y: p.y,
            w: p.w,
            h: p.h,
            round: p.round,
            rotation: 0.0,
            kind: PadKind::Smd,
            drill: 0.0,
        })
        .collect()
}

/// Every footprint in the library (built-in + user) keyed by name for the
/// schematic → board sync. Names are matched case-insensitively by the engine.
pub fn template_map(lib: &UserLibrary) -> BTreeMap<String, Vec<PadTemplate>> {
    footprint_views(lib)
        .iter()
        .map(|v| (v.name.clone(), templates_for(v)))
        .collect()
}

/// Builds a board footprint from a library row, numbering the pads 1..n.
pub fn make_footprint(view: &FootprintView, reference: &str, x: f32, y: f32) -> Footprint {
    let pads = view
        .pads
        .iter()
        .enumerate()
        .map(|(i, p)| Pad {
            number: (i + 1).to_string(),
            net: String::new(),
            x: p.x,
            y: p.y,
            w: p.w,
            h: p.h,
            round: p.round,
            ..Pad::default()
        })
        .collect();
    Footprint {
        reference: reference.into(),
        value: view.name.clone(),
        x,
        y,
        rotation: 0,
        pads,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_biblioteca_embutida_tem_os_componentes_e_pegadas_pedidos() {
        assert!(LIB_SYMBOLS.len() >= 12, "{}", LIB_SYMBOLS.len());
        let nomes: Vec<&str> = LIB_SYMBOLS.iter().map(|s| s.name).collect();
        for n in [
            "resistor",
            "capacitor",
            "indutor",
            "diodo",
            "led",
            "transistor",
            "transistor pnp",
            "CI",
            "cristal",
            "conector",
            "fonte",
            "terra",
        ] {
            assert!(nomes.contains(&n), "falta símbolo {n}");
        }
        let fps: Vec<&str> = LIB_FOOTPRINTS.iter().map(|f| f.name).collect();
        for n in [
            "0402", "0603", "0805", "1206", "SOT-23", "SOIC-8", "DIP-8", "QFP-32", "PAD-1x1",
            "HC-49",
        ] {
            assert!(fps.contains(&n), "falta pegada {n}");
        }
        assert_eq!(
            LIB_FOOTPRINTS
                .iter()
                .find(|f| f.name == "QFP-32")
                .unwrap()
                .pads
                .len(),
            32
        );
        assert_eq!(
            LIB_FOOTPRINTS
                .iter()
                .find(|f| f.name == "PAD-1x1")
                .unwrap()
                .pads
                .len(),
            1
        );
        assert_eq!(
            LIB_FOOTPRINTS
                .iter()
                .find(|f| f.name == "SOT-23")
                .unwrap()
                .pads
                .len(),
            3
        );
    }

    #[test]
    fn a_busca_ignora_caixa_e_acentos_e_acha_por_tag() {
        let lib = UserLibrary::default();
        assert!(library_match("", "led", "luz"));
        assert!(library_match("RESISTOR", "resistor", "ohm"));
        assert!(library_match(
            "RESISTENCIA",
            "resistor",
            "r resistor resistencia ohm"
        ));
        assert!(library_match(
            "resistência",
            "resistor",
            "r resistor resistencia ohm"
        ));
        assert!(library_match("soic", "SOIC-8", "smd ci"));
        assert!(library_match(
            "oscilador",
            "cristal",
            "y cristal oscilador quartz"
        ));
        assert!(!library_match("transistor", "resistor", "ohm"));
        assert_eq!(search_symbols(&lib, "cristal").len(), 1);
        assert_eq!(search_footprints(&lib, "1206").len(), 1);
        assert!(search_footprints(&lib, "soic")
            .iter()
            .any(|f| f.name == "SOIC-8"));
        assert!(search_footprints(&lib, "inexistente").is_empty());
    }

    #[test]
    fn a_biblioteca_do_usuario_valida_salva_e_reabre() {
        let d = tempfile::tempdir().unwrap();
        let mut lib = UserLibrary::default();
        assert!(lib
            .add_footprint(CustomFootprint {
                name: "".into(),
                prefix: "J".into(),
                tags: "".into(),
                pads: vec![]
            })
            .is_err());
        assert!(lib
            .add_footprint(CustomFootprint {
                name: "X".into(),
                prefix: "J".into(),
                tags: "".into(),
                pads: vec![]
            })
            .is_err());
        assert!(lib
            .add_footprint(CustomFootprint {
                name: "X".into(),
                prefix: "J".into(),
                tags: "".into(),
                pads: vec![PadSpec {
                    x: 0.0,
                    y: 0.0,
                    w: 0.0,
                    h: 1.0,
                    round: false
                }]
            })
            .is_err());
        let fp = CustomFootprint {
            name: "MEU-2P".into(),
            prefix: "J".into(),
            tags: "custom conector 2 pinos".into(),
            pads: vec![
                PadSpec {
                    x: -1.27,
                    y: 0.0,
                    w: 1.6,
                    h: 1.6,
                    round: true,
                },
                PadSpec {
                    x: 1.27,
                    y: 0.0,
                    w: 1.6,
                    h: 1.6,
                    round: true,
                },
            ],
        };
        lib.add_footprint(fp.clone()).unwrap();
        assert!(lib.add_footprint(fp).is_err(), "nome duplicado");
        assert!(
            lib.add_footprint(CustomFootprint {
                name: "SOIC-8".into(),
                prefix: "U".into(),
                tags: "".into(),
                pads: vec![PadSpec {
                    x: 0.0,
                    y: 0.0,
                    w: 1.0,
                    h: 1.0,
                    round: false
                }]
            })
            .is_err(),
            "não sombreia embutida"
        );
        lib.add_symbol(CustomSymbol {
            name: "resistor 10k".into(),
            symbol: Symbol::Resistor,
            tags: "r resistor 10k padrao".into(),
            value: "10k".into(),
        })
        .unwrap();
        lib.save(d.path()).unwrap();
        assert!(d.path().join(UserLibrary::REL).is_file());
        let mut back = UserLibrary::load(d.path());
        assert_eq!(back, lib);
        assert_eq!(find_footprint(&back, "meu-2p").unwrap().pads.len(), 2);
        assert_eq!(find_symbol(&back, "resistor 10k").unwrap().value, "10k");
        assert_eq!(footprint_views(&back).len(), LIB_FOOTPRINTS.len() + 1);
        assert_eq!(symbol_views(&back).len(), LIB_SYMBOLS.len() + 1);
        let fp = make_footprint(&find_footprint(&back, "MEU-2P").unwrap(), "J1", 10.0, 20.0);
        assert_eq!(fp.pads.len(), 2);
        assert_eq!(fp.pads[1].number, "2");
        assert_eq!(fp.value, "MEU-2P");
        assert!(back.remove_footprint("MEU-2P"));
        assert!(find_footprint(&back, "MEU-2P").is_none());
    }
}
