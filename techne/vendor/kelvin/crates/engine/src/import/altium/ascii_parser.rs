// Port of KiCad 10.0.8 common/io/altium/altium_ascii_parser.cpp.

use super::binary_parser::parse_property_tokens;
use super::parser_utils::{altium_property_to_kicad_string, wx_trim_end};
use super::props_utils::Props;

pub struct AltiumAsciiParser<'a> {
    input: &'a [u8],
    pos: usize,
    error: bool,
}

impl<'a> AltiumAsciiParser<'a> {
    pub fn new(input: &'a [u8]) -> AltiumAsciiParser<'a> {
        AltiumAsciiParser { input, pos: 0, error: false }
    }

    fn getline(&mut self) -> Option<&'a [u8]> {
        if self.pos >= self.input.len() {
            return None;
        }
        let rest = &self.input[self.pos..];
        match rest.iter().position(|&b| b == b'\n') {
            Some(at) => {
                self.pos += at + 1;
                Some(&rest[..at])
            }
            None => {
                self.pos = self.input.len();
                Some(rest)
            }
        }
    }

    pub fn read_properties(&mut self) -> Props {
        let mut kv = Props::new();
        let mut text = Vec::new();
        loop {
            let Some(line) = self.getline() else {
                self.error = true;
                return kv;
            };
            if line.len() > 2 && line.ends_with(b"|>") {
                text.extend_from_slice(&line[..line.len() - 2]);
            } else {
                text.extend_from_slice(line);
                break;
            }
        }
        let binary = text.starts_with(b"|BINARY");
        parse_property_tokens(&text, |key, mut value| {
            if !binary && matches!(key.as_str(), "DESIGNATOR" | "NAME" | "TEXT") {
                let record = kv.entry("RECORD".to_string()).or_default().clone();
                if record != "4" && record != "33" {
                    value = altium_property_to_kicad_string(&value);
                }
            }
            kv.entry(key).or_insert_with(|| wx_trim_end(&value).to_string());
        });
        kv
    }

    pub fn can_read(&self) -> bool {
        self.pos < self.input.len()
    }

    pub fn has_parsing_error(&self) -> bool {
        self.error
    }
}
