// Port of KiCad 10.0.8 common/io/cadstar/cadstar_parts_lib_grammar.h and cadstar_parts_lib_parser.cpp: the grammar rules.

use std::collections::BTreeMap;
use std::mem::take;

use super::archive_parts::{CadstarPinPosition, CadstarPinType};
use super::parts_lib_model::*;
use super::parts_lib_parser::{Match, ParseError, Parser, State, RESERVED_WORDS_STAR_LINES};

impl Parser {
    pub(super) fn hierarchy_node_index(&mut self) -> Match {
        self.rule(
            |p| Ok(p.digits()),
            |p, start| {
                p.s.current_long = p.long_at(start);
                Ok(())
            },
        )
    }

    pub(super) fn hierarchy_current_node(&mut self) -> Match {
        self.rule(
            |p| Ok(p.one(b"N") && p.hierarchy_node_index()?),
            |p, _| {
                p.s.current_node_idx = p.s.current_long;
                Ok(())
            },
        )
    }

    pub(super) fn hierarchy_parent_node(&mut self) -> Match {
        self.rule(
            |p| Ok(p.one(b"N") && p.hierarchy_node_index()?),
            |p, _| {
                p.s.current_node.parent_node_idx = Some(p.s.current_long);
                Ok(())
            },
        )
    }

    pub(super) fn hierarchy_node_name(&mut self) -> Match {
        self.rule(Parser::single_quoted_string, |p, _| {
            p.s.current_node.name = p.take_string();
            Ok(())
        })
    }

    pub(super) fn hierarchy_part_name(&mut self) -> Match {
        self.rule(Parser::single_quoted_string, |p, _| {
            let name = p.take_string();
            p.s.current_node.part_names.push(name);
            Ok(())
        })
    }

    pub(super) fn hierarchy_node_entry(&mut self) -> Match {
        self.rule(
            |p| {
                if !(p.bol() && p.one(b"+") && p.hierarchy_current_node()? && p.plus(Parser::whitespace_or_continuation)?) {
                    return Ok(false);
                }
                p.opt(Parser::hierarchy_parent_node)?;
                p.star(Parser::whitespace_or_continuation)?;
                if !p.hierarchy_node_name()? {
                    return Ok(false);
                }
                p.star(Parser::whitespace_or_continuation)?;
                p.star(|p| Ok(p.hierarchy_part_name()? && p.star(Parser::whitespace_or_continuation)?))?;
                p.eol();
                Ok(true)
            },
            |p, _| {
                let node = take(&mut p.s.current_node);
                p.s.parsed_model.hierarchy_nodes.entry(p.s.current_node_idx).or_insert(node);
                Ok(())
            },
        )
    }

    pub(super) fn string_rule(
        &mut self,
        body: impl FnOnce(&mut Parser) -> Match,
        store: impl FnOnce(&mut State, String),
    ) -> Match {
        self.rule(body, |p, _| {
            let text = p.take_string();
            store(&mut p.s, text);
            Ok(())
        })
    }

    pub(super) fn part_name_filter(&mut self) -> Match {
        Ok(self.spaced_ch(b"(")? || self.spaced_ch(b":")? || self.spaced_ch(b";")?)
    }

    pub(super) fn part_header(&mut self) -> Match {
        self.attempt(|p| {
            if !(p.bol() && p.one(b".")) {
                return Ok(false);
            }
            p.must(
                |p| p.string_rule(|p| p.string_excluding(Parser::part_name_filter), |s, t| s.current_part.name = t),
                "CADSTAR_PARTS_LIB::PART_NAME",
            )?;
            p.opt(|p| p.string_rule(Parser::string_in_brackets, |s, t| s.current_part.number = Some(t)))?;
            p.opt(|p| {
                Ok(p.spaced_ch(b":")?
                    && p.string_rule(|p| p.string_excluding(|p| p.spaced_ch(b";")), |s, t| s.current_part.version = Some(t))?)
            })?;
            p.opt(|p| {
                Ok(p.spaced_ch(b";")?
                    && p.string_rule(|p| p.string_excluding(|_| Ok(false)), |s, t| s.current_part.description = Some(t))?)
            })?;
            p.eol();
            Ok(true)
        })
    }

    pub(super) fn part_pcb_component(&mut self) -> Match {
        self.attempt(|p| {
            if !(p.bol()
                && p.string_rule(|p| p.string_excluding(|p| p.spaced_ch(b"(")), |s, t| s.current_part.pcb_component = t)?)
            {
                return Ok(false);
            }
            p.opt(|p| p.string_rule(Parser::string_in_brackets, |s, t| s.current_part.pcb_alternate = Some(t)))?;
            p.eol();
            Ok(true)
        })
    }

    pub(super) fn single_match_rule(
        &mut self,
        name: &'static str,
        body: impl FnOnce(&mut Parser) -> Match,
        extra: impl FnOnce(&mut State),
    ) -> Match {
        self.rule(body, |p, start| {
            if !p.s.current_elements_parsed.insert(name) {
                return Err(Parser::error(format!("{name} was already defined for this part!"), start));
            }
            extra(&mut p.s);
            Ok(())
        })
    }

    pub(super) fn keyword_value_line(&mut self, keyword: &str, store: fn(&mut State, String)) -> Match {
        if !(self.bol() && self.istring(keyword) && self.plus_whitespace()) {
            return Ok(false);
        }
        if !self.string_rule(|p| p.string_excluding(|_| Ok(false)), store)? {
            return Ok(false);
        }
        self.eol();
        Ok(true)
    }

    pub(super) fn part_value(&mut self) -> Match {
        self.single_match_rule("PART_VALUE", |p| p.keyword_value_line("*VALUE", |s, t| s.current_part.value = Some(t)), |_| {})
    }

    pub(super) fn pinnum(&mut self) -> Match {
        self.hierarchy_node_index()
    }

    pub(super) fn alnum(&mut self) -> Match {
        Ok(self.class(|c| c.is_ascii_alphanumeric()))
    }

    pub(super) fn pin_names_list(&mut self) -> Match {
        self.attempt(|p| {
            if !(p.bol() && p.istring("*PNM")) {
                return Ok(false);
            }
            let entries = p.plus(|p| {
                p.rule(
                    |p| {
                        Ok(p.plus(Parser::whitespace_or_continuation)?
                            && p.pinnum()?
                            && p.one(b"=")
                            && p.rule(
                                |p| p.rep_min_max(1, 10, Parser::alnum),
                                |p, start| {
                                    p.s.current_string = p.text(start);
                                    Ok(())
                                },
                            )?)
                    },
                    |p, _| {
                        let name = p.take_string();
                        p.s.current_part.pin_names_map.entry(p.s.current_long).or_insert(name);
                        Ok(())
                    },
                )
            })?;
            p.eol();
            Ok(entries)
        })
    }

    pub(super) fn pin_labels_list(&mut self) -> Match {
        self.attempt(|p| {
            if !(p.bol() && p.istring("*PLB")) {
                return Ok(false);
            }
            let entries = p.plus(|p| {
                p.rule(
                    |p| {
                        Ok(p.plus(Parser::whitespace_or_continuation)?
                            && p.pinnum()?
                            && p.one(b"=")
                            && (p.quoted_string()? || p.string_excluding(|p| Ok(p.whitespace()))?))
                    },
                    |p, _| {
                        let label = p.take_string();
                        p.s.current_part.pin_labels_map.entry(p.s.current_long).or_insert(label);
                        Ok(())
                    },
                )
            })?;
            p.eol();
            Ok(entries)
        })
    }

    pub(super) fn equivalent_pin(&mut self) -> Match {
        self.rule(
            |p| Ok(p.digits()),
            |p, start| {
                let pin = p.long_at(start);
                p.s.current_pin_equivalence_group.push(pin);
                Ok(())
            },
        )
    }

    pub(super) fn equivalent_pins_group(&mut self) -> Match {
        self.rule(
            |p| {
                Ok(p.plus(Parser::whitespace_or_continuation)?
                    && p.equivalent_pin()?
                    && p.plus(|p| Ok(p.one(b"=") && p.star(Parser::whitespace_or_continuation)? && p.equivalent_pin()?))?)
            },
            |p, _| {
                let group = take(&mut p.s.current_pin_equivalence_group);
                p.s.current_part.pin_equivalences.push(group);
                Ok(())
            },
        )
    }

    pub(super) fn pin_equivalences(&mut self) -> Match {
        self.attempt(|p| {
            if !(p.bol() && p.istring("*EQU") && p.equivalent_pins_group()?) {
                return Ok(false);
            }
            p.star(|p| Ok(p.one(b",") && p.equivalent_pins_group()?))?;
            p.eol();
            Ok(true)
        })
    }

    pub(super) fn sym_line(&mut self) -> Match {
        self.attempt(|p| {
            if !(p.bol() && p.istring("*SYM")) {
                return Ok(false);
            }
            p.star_whitespace();
            p.opt(|p| p.string_rule(|p| p.string_excluding(|_| Ok(false)), |s, t| s.current_swap_group.name = Some(t)))?;
            p.eol();
            Ok(true)
        })
    }

    pub(super) fn gate_pins_list(&mut self) -> Match {
        self.attempt(|p| {
            Ok(p.plus_whitespace()
                && p.equivalent_pin()?
                && p.star(|p| Ok(p.plus(Parser::whitespace_or_continuation)? && p.equivalent_pin()?))?)
        })
    }

    pub(super) fn swap_gate(&mut self, keyword: &str) -> Match {
        self.rule(
            |p| {
                if !(p.bol() && p.istring(keyword) && p.gate_pins_list()?) {
                    return Ok(false);
                }
                p.eol();
                Ok(true)
            },
            |p, _| {
                let gate = take(&mut p.s.current_pin_equivalence_group);
                p.s.current_swap_group.gates.push(gate);
                Ok(())
            },
        )
    }

    pub(super) fn swap_group(&mut self, keyword: &'static str, store: fn(&mut CadstarPartEntry) -> &mut Vec<CadstarSwapGroup>) -> Match {
        self.rule(
            |p| Ok(p.sym_line()? && p.plus(|p| p.swap_gate(keyword))?),
            |p, _| {
                let group = take(&mut p.s.current_swap_group);
                store(&mut p.s.current_part).push(group);
                Ok(())
            },
        )
    }

    pub(super) fn flag_line(&mut self, name: &'static str, keyword: &str, extra: fn(&mut State)) -> Match {
        self.single_match_rule(
            name,
            |p| {
                if !(p.bol() && p.istring(keyword)) {
                    return Ok(false);
                }
                p.eol();
                Ok(true)
            },
            extra,
        )
    }

    pub(super) fn mxp_line(&mut self) -> Match {
        self.single_match_rule(
            "MXP_LINE",
            |p| {
                if !(p.bol() && p.istring("*MXP") && p.plus_whitespace()) {
                    return Ok(false);
                }
                let count = p.rule(
                    |p| Ok(p.digits()),
                    |p, start| {
                        p.s.current_part.max_pin_count = Some(p.long_at(start));
                        Ok(())
                    },
                )?;
                if count {
                    p.eol();
                }
                Ok(count)
            },
            |_| {},
        )
    }

    pub(super) fn spi_line(&mut self) -> Match {
        self.single_match_rule(
            "SPI_LINE",
            |p| {
                if !(p.bol() && p.istring("*SPI") && p.plus_whitespace()) {
                    return Ok(false);
                }
                p.opt(|p| p.string_rule(Parser::string_in_brackets, |s, t| s.current_part.spice_part_name = Some(t)))?;
                p.star_whitespace();
                let model = p.string_rule(
                    |p| Ok(p.quoted_string()? || p.string_excluding(|_| Ok(false))?),
                    |s, t| s.current_part.spice_model = Some(t),
                )?;
                if model {
                    p.eol();
                }
                Ok(model)
            },
            |_| {},
        )
    }

    pub(super) fn pac_line(&mut self) -> Match {
        self.single_match_rule(
            "PAC_LINE",
            |p| {
                if !(p.bol() && p.istring("*PAC") && p.plus_whitespace()) {
                    return Ok(false);
                }
                p.opt(|p| p.string_rule(Parser::string_in_brackets, |s, t| s.current_part.acceptance_part_name = Some(t)))?;
                if !(p.plus_whitespace()
                    && p.string_rule(|p| p.string_excluding(|_| Ok(false)), |s, t| s.current_part.acceptance_text = Some(t))?)
                {
                    return Ok(false);
                }
                p.eol();
                Ok(true)
            },
            |_| {},
        )
    }

    pub(super) fn user_part_attribute(&mut self) -> Match {
        self.rule(
            |p| {
                if !(p.bol()
                    && p.one(b"*")
                    && p.string_rule(
                        |p| Ok(p.quoted_string()? || p.string_excluding(|p| Ok(p.whitespace()))?),
                        |s, t| s.current_attr_name = t,
                    )?
                    && p.plus_whitespace()
                    && p.string_excluding(|_| Ok(false))?)
                {
                    return Ok(false);
                }
                p.eol();
                Ok(true)
            },
            |p, start| {
                let name = p.s.current_attr_name.clone();
                if p.s.current_part.user_attributes.contains_key(&name) {
                    return Err(Parser::error(format!("Duplicate attribute name '{name}'"), start));
                }
                if RESERVED_WORDS_STAR_LINES.contains(&name.as_str()) {
                    return Err(Parser::error(
                        format!(
                            "Invalid use of in-built attribute name '{name}'. Either the attribute was already defined \
                             for this part or it has an unexpected syntax."
                        ),
                        start,
                    ));
                }
                let value = p.take_string();
                p.s.current_part.user_attributes.insert(name, value);
                p.s.current_attr_name.clear();
                Ok(())
            },
        )
    }

    pub(super) fn generic_attribute(
        &mut self,
        start_token: u8,
        store: fn(&mut CadstarPartEntry) -> &mut BTreeMap<String, CadstarAttributeValue>,
    ) -> Match {
        self.rule(
            |p| {
                Ok(p.bol()
                    && p.one(&[start_token])
                    && p.opt(|p| {
                        p.rule(
                            |p| Ok(p.one(b"!")),
                            |p, _| {
                                p.s.read_only = true;
                                Ok(())
                            },
                        )
                    })?
                    && p.string_rule(
                        |p| Ok(p.quoted_string()? || p.string_excluding(|p| p.spaced_ch(b"("))?),
                        |s, t| s.current_attr_name = t,
                    )?
                    && p.string_in_brackets_eolf()?)
            },
            |p, start| {
                let name = take(&mut p.s.current_attr_name);
                if store(&mut p.s.current_part).contains_key(&name) {
                    return Err(Parser::error(format!("Duplicate attribute name '{name}'"), start));
                }
                let value = CadstarAttributeValue { read_only: p.s.read_only, value: p.take_string() };
                store(&mut p.s.current_part).insert(name, value);
                p.s.read_only = false;
                Ok(())
            },
        )
    }

    pub(super) fn pin_type(&mut self) -> Match {
        self.rule(
            |p| {
                while p.class(|c| c.is_ascii_alphabetic()) {}
                Ok(true)
            },
            |p, start| {
                let token = p.text(start);
                p.s.current_pin.pin_type = match token.as_str() {
                    "U" => CadstarPinType::Uncommitted,
                    "I" => CadstarPinType::PinInput,
                    "N" => CadstarPinType::OutputNotOr,
                    "Y" => CadstarPinType::OutputOr,
                    "Q" => CadstarPinType::OutputNotNormOr,
                    "P" => CadstarPinType::Power,
                    "G" => CadstarPinType::Ground,
                    "T" => CadstarPinType::TristateBidir,
                    "TI" => CadstarPinType::TristateInput,
                    "TD" => CadstarPinType::TristateDriver,
                    _ => return Err(Parser::error(format!("Unexpected pin type '{token}'"), start)),
                };
                Ok(())
            },
        )
    }

    pub(super) fn pin_entry(&mut self) -> Match {
        self.rule(
            |p| {
                let identifier = p.rule(
                    |p| Ok(p.digits()),
                    |p, start| {
                        p.s.current_pin.identifier = p.long_at(start);
                        Ok(())
                    },
                )?;
                if !(identifier && p.one(b".")) {
                    return Ok(false);
                }
                let position = p.rule(
                    |p| Ok(p.class(|c| (b'0'..=b'3').contains(&c))),
                    |p, start| {
                        p.s.current_pin.position = CadstarPinPosition::from_long(p.long_at(start));
                        Ok(())
                    },
                )?;
                if !position {
                    return Ok(false);
                }
                p.opt(|p| Ok(p.one(b"!") && p.pin_type()?))?;
                p.opt(|p| {
                    Ok(p.one(b":")
                        && p.rule(
                            |p| Ok(p.digits()),
                            |p, start| {
                                p.s.current_pin.loading = Some(p.long_at(start));
                                Ok(())
                            },
                        )?)
                })?;
                Ok(true)
            },
            |p, _| {
                let pin = take(&mut p.s.current_pin);
                p.s.current_pin_list.push(pin);
                Ok(())
            },
        )
    }

    pub(super) fn pin_list(&mut self) -> Match {
        self.plus(|p| {
            if !p.pin_entry()? {
                return Ok(false);
            }
            p.star_whitespace();
            p.opt(Parser::line_continuation)
        })
    }

    pub(super) fn symbol_entry(&mut self) -> Match {
        self.rule(
            |p| {
                let name = p.string_rule(
                    |p| Ok(p.quoted_string()? || p.string_excluding(|p| p.spaced_ch(b"("))?),
                    |s, t| s.current_symbol.symbol_name = t,
                )?;
                if !name {
                    return Ok(false);
                }
                p.opt(|p| p.string_rule(Parser::string_in_brackets, |s, t| s.current_symbol.symbol_alternate_name = Some(t)))?;
                p.eol();
                if !p.pin_list()? {
                    return Ok(false);
                }
                p.eol();
                Ok(true)
            },
            |p, _| {
                p.s.current_symbol.pins = take(&mut p.s.current_pin_list);
                let symbol = take(&mut p.s.current_symbol);
                p.s.current_part.symbols.push(symbol);
                Ok(())
            },
        )
    }

    pub(super) fn hidden_pin_entry(&mut self) -> Match {
        self.rule(
            |p| {
                let signal = p.string_rule(
                    |p| Ok(p.one(b"/") && p.string_excluding(|p| Ok(p.whitespace()))?),
                    |s, t| s.current_signal_name = t,
                )?;
                if !(signal && p.plus_whitespace() && p.pin_list()?) {
                    return Ok(false);
                }
                p.eol();
                Ok(true)
            },
            |p, _| {
                let signal = take(&mut p.s.current_signal_name);
                let pins = take(&mut p.s.current_pin_list);
                p.s.current_part.hidden_pins.entry(signal).or_insert(pins);
                Ok(())
            },
        )
    }

    pub(super) fn part_line(&mut self) -> Match {
        Ok(self.part_value()?
            || self.pin_names_list()?
            || self.pin_labels_list()?
            || self.pin_equivalences()?
            || self.swap_group("*INT", |part| &mut part.internal_swap_group)?
            || self.swap_group("*EXT", |part| &mut part.external_swap_group)?
            || self.single_match_rule("DFN_LINE", |p| p.keyword_value_line("*DFN", |s, t| s.current_part.part_definition_name = Some(t)), |_| {})?
            || self.flag_line("NGS_LINE", "*NGS", |s| s.current_part.gate_swapping_allowed = false)?
            || self.flag_line("NPV_LINE", "*NPV", |s| s.current_part.pins_visible = false)?
            || self.single_match_rule("STM_LINE", |p| p.keyword_value_line("*STM", |s, t| s.current_part.component_stem = t), |_| {})?
            || self.mxp_line()?
            || self.spi_line()?
            || self.pac_line()?
            || self.user_part_attribute()?
            || self.generic_attribute(b'$', |part| &mut part.sch_attributes)?
            || self.generic_attribute(b'%', |part| &mut part.pcb_attributes)?
            || self.generic_attribute(b'~', |part| &mut part.part_attributes)?
            || self.generic_attribute(b'@', |part| &mut part.sch_and_pcb_attributes)?)
    }

    pub(super) fn part_entry(&mut self) -> Match {
        self.rule(
            |p| {
                if !(p.part_header()? && p.part_pcb_component()?) {
                    return Ok(false);
                }
                p.star(Parser::part_line)?;
                p.star(Parser::symbol_entry)?;
                p.star(Parser::hidden_pin_entry)
            },
            |p, _| {
                let part = take(&mut p.s.current_part);
                p.s.parsed_model.part_entries.push(part);
                p.s.current_elements_parsed.clear();
                Ok(())
            },
        )
    }

    pub(super) fn grammar(&mut self) -> Result<(), ParseError> {
        self.opt(Parser::format)?;
        self.star(|p| Ok(p.star(Parser::empty_line)? && p.hierarchy_node_entry()?))?;
        self.must(
            |p| {
                p.plus(|p| {
                    if !(p.part_entry()? || p.empty_line()?) {
                        return Ok(false);
                    }
                    p.eol();
                    Ok(true)
                })
            },
            "tao::pegtl::plus<tao::pegtl::sor<CADSTAR_PARTS_LIB::PART_ENTRY,CADSTAR_PARTS_LIB::EMPTY_LINE>,tao::pegtl::opt<tao::pegtl::ascii::eol>>",
        )?;
        self.opt(|p| {
            if !p.istring(".END") {
                return Ok(false);
            }
            p.eol();
            Ok(true)
        })?;
        self.star(Parser::empty_line)?;
        self.must(|p| Ok(p.eof()), "tao::pegtl::eof")
    }

    pub(super) fn valid_header(&mut self) -> Match {
        Ok(self.format()? || self.attempt(|p| Ok(p.rep_min_max(0, 5, Parser::empty_line)? && p.part_header()?))?)
    }

    pub(super) fn error_report(&self, error: &ParseError) -> String {
        let line_start = self.input[..error.position].iter().rposition(|&c| c == b'\n').map_or(0, |i| i + 1);
        let line = 1 + self.input[..error.position].iter().filter(|&&c| c == b'\n').count();
        let column = error.position - line_start + 1;
        let mut line_end = line_start;
        while line_end < self.input.len()
            && self.input[line_end] != b'\n'
            && self.input.get(line_end..line_end + 2) != Some(b"\r\n")
        {
            line_end += 1;
        }
        let text = String::from_utf8_lossy(&self.input[line_start..line_end]);
        format!("Error at line {line}, column {column}\n{text}\n{:>column$}\n{}\n", "^", error.message)
    }
}
