// Port of KiCad 10.0.8 thirdparty/json_schema_validator/json-uri.cpp.
// Copyright (c) 2016-2019 Patrick Boettcher, SPDX-License-Identifier: MIT.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaError(pub String);

impl fmt::Display for SchemaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for SchemaError {}

#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct JsonUri {
    urn: String,
    scheme: String,
    authority: String,
    path: String,
    pointer: Vec<String>,
    identifier: String,
}

pub fn escape_token(token: &str) -> String {
    token.replace('~', "~0").replace('/', "~1")
}

fn unescape_token(token: &str) -> String {
    token.replace("~1", "/").replace("~0", "~")
}

impl JsonUri {
    pub fn parse(uri: &str) -> Result<JsonUri, SchemaError> {
        let mut parsed = JsonUri::default();
        parsed.update(uri)?;
        Ok(parsed)
    }

    pub fn derive(&self, uri: &str) -> Result<JsonUri, SchemaError> {
        let mut derived = self.clone();
        derived.update(uri)?;
        Ok(derived)
    }

    pub fn append(&self, field: &str) -> JsonUri {
        if !self.identifier.is_empty() {
            return self.clone();
        }
        let mut appended = self.clone();
        appended.pointer.push(field.to_string());
        appended
    }

    pub fn identifier(&self) -> &str {
        &self.identifier
    }

    pub fn pointer_tokens(&self) -> Vec<String> {
        self.pointer.clone()
    }

    pub fn pointer_string(&self) -> String {
        self.pointer.iter().map(|token| format!("/{}", escape_token(token))).collect()
    }

    pub fn fragment(&self) -> String {
        if self.identifier.is_empty() {
            self.pointer_string()
        } else {
            self.identifier.clone()
        }
    }

    pub fn location(&self) -> String {
        if !self.urn.is_empty() {
            return self.urn.clone();
        }
        let mut location = String::new();
        if !self.scheme.is_empty() {
            location.push_str(&self.scheme);
            location.push_str("://");
        }
        location.push_str(&self.authority);
        location.push_str(&self.path);
        location
    }

    fn update(&mut self, uri: &str) -> Result<(), SchemaError> {
        let (location, mut pointer) = match uri.find('#') {
            Some(separator) => (&uri[..separator], uri[separator + 1..].to_string()),
            None => (uri, String::new()),
        };
        decode_percent(&mut pointer);
        if !location.is_empty() {
            self.update_location(location)?;
        }
        self.pointer.clear();
        self.identifier.clear();
        if pointer.starts_with('/') {
            self.pointer = pointer[1..].split('/').map(unescape_token).collect();
        } else {
            self.identifier = pointer;
        }
        Ok(())
    }

    fn update_location(&mut self, location: &str) -> Result<(), SchemaError> {
        if location.starts_with("urn:") {
            self.urn = location.to_string();
            self.scheme.clear();
            self.authority.clear();
            self.path.clear();
            return Ok(());
        }
        let mut position = 0;
        if let Some(protocol) = location.find("://") {
            self.urn.clear();
            self.scheme = location[..protocol].to_string();
            position = protocol + 3;
            if let Some(authority) = location[position..].find('/') {
                self.authority = location[position..position + authority].to_string();
                position += authority;
            }
        }
        let path = &location[position..];
        if !self.urn.is_empty() && !path.is_empty() {
            return Err(SchemaError(format!("Cannot add a path ({path}) to an URN URI ({})", self.urn)));
        }
        if path.starts_with('/') {
            self.path = path.to_string();
        } else if position == 0 {
            let directory = self.path.rfind('/').map_or(self.path.as_str(), |slash| &self.path[..slash]);
            self.path = format!("{directory}/{path}");
        } else {
            self.path.push_str(path);
        }
        Ok(())
    }
}

impl fmt::Display for JsonUri {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} # {}", self.location(), self.fragment())
    }
}

fn decode_percent(pointer: &mut String) {
    let mut bytes = pointer.clone().into_bytes();
    let mut position = bytes.len();
    while position > 0 {
        position -= 1;
        if bytes[position] != b'%' {
            continue;
        }
        if position + 2 >= bytes.len() {
            continue;
        }
        let hex = String::from_utf8_lossy(&bytes[position + 1..position + 3]).into_owned();
        let value = u32::from_str_radix(hex.trim(), 16).unwrap_or(0) as u8;
        bytes.splice(position..position + 3, [value]);
    }
    *pointer = String::from_utf8_lossy(&bytes).into_owned();
}
