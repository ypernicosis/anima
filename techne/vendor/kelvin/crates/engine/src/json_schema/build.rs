// Port of KiCad 10.0.8 thirdparty/json_schema_validator/json-validator.cpp (the constructors of the schema classes).
// Copyright (c) 2016-2019 Patrick Boettcher, SPDX-License-Identifier: MIT.

use std::collections::BTreeSet;

use regex::Regex;
use serde_json::{Map, Value};

use crate::import::easyedapro::json::type_name;

use super::rules::{ArrayRules, Combination, IntegerSlot, Node, Number, Numeric, ObjectRules, StringRules, Typed};
use super::uri::{JsonUri, SchemaError};
use super::JsonSchemaValidator;

const TYPES: [&str; 7] = ["null", "object", "array", "string", "boolean", "integer", "number"];

pub fn as_string(value: &Value) -> Result<String, SchemaError> {
    value.as_str().map(str::to_string).ok_or_else(|| SchemaError(format!("type must be string, but is {}", type_name(value))))
}

fn as_strings(value: &Value) -> Result<Vec<String>, SchemaError> {
    match value {
        Value::Array(items) => items.iter().map(as_string).collect(),
        other => Err(SchemaError(format!("type must be array, but is {}", type_name(other)))),
    }
}

fn as_usize(value: &Value) -> Result<usize, SchemaError> {
    let number = value.as_number().ok_or_else(|| SchemaError(format!("type must be number, but is {}", type_name(value))))?;
    Ok(number.as_u64().or_else(|| number.as_i64().map(|signed| signed as u64)).or_else(|| number.as_f64().map(|float| float as u64)).unwrap_or_default() as usize)
}

pub fn items_mut(value: &mut Value) -> Vec<(String, &mut Value)> {
    match value {
        Value::Object(map) => map.iter_mut().map(|(key, item)| (key.clone(), item)).collect(),
        Value::Array(items) => items.iter_mut().enumerate().map(|(index, item)| (index.to_string(), item)).collect(),
        _ => Vec::new(),
    }
}

fn numeric<T: Number>(schema: &Map<String, Value>, keywords: &mut BTreeSet<&'static str>) -> Result<Numeric<T>, SchemaError> {
    let mut rules = Numeric::<T>::default();
    let read = |key: &str| -> Result<Option<T>, SchemaError> {
        schema.get(key).map(|value| T::from_value(value).ok_or_else(|| SchemaError(format!("type must be number, but is {}", type_name(value))))).transpose()
    };
    if let Some(maximum) = read("maximum")? {
        rules.maximum = Some(maximum);
        keywords.insert("maximum");
    }
    if let Some(minimum) = read("minimum")? {
        rules.minimum = Some(minimum);
        keywords.insert("minimum");
    }
    if let Some(maximum) = read("exclusiveMaximum")? {
        rules.exclusive_maximum = true;
        rules.maximum = Some(maximum);
        keywords.insert("exclusiveMaximum");
    }
    if let Some(minimum) = read("exclusiveMinimum")? {
        rules.exclusive_minimum = true;
        rules.minimum = Some(minimum);
        keywords.insert("exclusiveMinimum");
    }
    if let Some(value) = schema.get("multipleOf") {
        rules.multiple_of = Some(f64::from_value(value).ok_or_else(|| SchemaError(format!("type must be number, but is {}", type_name(value))))?);
        keywords.insert("multipleOf");
    }
    Ok(rules)
}

fn string_rules(schema: &mut Map<String, Value>) -> Result<StringRules, SchemaError> {
    let mut rules = StringRules::default();
    if let Some(value) = schema.remove("maxLength") {
        rules.max_length = Some(as_usize(&value)?);
    }
    if let Some(value) = schema.remove("minLength") {
        rules.min_length = Some(as_usize(&value)?);
    }
    let encoding = schema.remove("contentEncoding").map(|value| as_string(&value)).transpose()?;
    let media_type = schema.remove("contentMediaType").map(|value| as_string(&value)).transpose()?;
    if encoding.is_some() || media_type.is_some() {
        return Err(SchemaError("schema contains contentEncoding/contentMediaType but content checker was not set".to_string()));
    }
    if let Some(value) = schema.remove("pattern") {
        let source = as_string(&value)?;
        let regex = Regex::new(&source).map_err(|error| SchemaError(format!("regex_error: {error}")))?;
        rules.pattern = Some((regex, source));
    }
    if schema.contains_key("format") {
        return Err(SchemaError("a format checker was not provided but a format keyword for this string is present: ".to_string()));
    }
    Ok(rules)
}

impl JsonSchemaValidator {
    pub(super) fn typed(&mut self, schema: &mut Map<String, Value>, uris: &[JsonUri]) -> Result<Typed, SchemaError> {
        let mut typed = Typed::default();
        let mut keywords = BTreeSet::new();
        let selected: Vec<String> = match schema.remove("type") {
            None => TYPES.iter().map(|name| name.to_string()).collect(),
            Some(Value::String(name)) => vec![name],
            Some(Value::Array(names)) => names.iter().map(as_string).collect::<Result<_, _>>()?,
            Some(_) => Vec::new(),
        };
        for name in &selected {
            match name.as_str() {
                "null" => typed.null = true,
                "boolean" => typed.boolean = true,
                "object" => typed.object = Some(self.object_rules(schema, uris)?),
                "array" => typed.array = Some(self.array_rules(schema, uris)?),
                "string" => typed.string = Some(string_rules(schema)?),
                "integer" => typed.integer = Some(IntegerSlot::Own(numeric::<i64>(schema, &mut keywords)?)),
                "number" => typed.float = Some(numeric::<f64>(schema, &mut keywords)?),
                _ => {}
            }
        }
        schema.remove("default");
        for keyword in keywords {
            schema.remove(keyword);
        }
        if typed.float.is_some() && typed.integer.is_none() {
            typed.integer = Some(IntegerSlot::AsFloat);
        }
        if let Some(value) = schema.remove("enum") {
            typed.enumeration = Some(match value {
                Value::Array(items) => items,
                Value::Object(map) => map.into_iter().map(|(_, item)| item).collect(),
                other => vec![other],
            });
        }
        typed.constant = schema.remove("const");
        if let Some(mut value) = schema.remove("not") {
            let subschema = self.make(&mut value, &["not"], uris.to_vec())?;
            typed.logic.push(self.add(Node::Not(subschema)));
        }
        for (key, kind) in [("allOf", Combination::AllOf), ("anyOf", Combination::AnyOf), ("oneOf", Combination::OneOf)] {
            if let Some(mut value) = schema.remove(key) {
                let mut subschemata = Vec::new();
                for (index, subschema) in items_mut(&mut value) {
                    subschemata.push(self.make(subschema, &[key, &index], uris.to_vec())?);
                }
                typed.logic.push(self.add(Node::Combination { kind, subschemata }));
            }
        }
        if let Some(mut condition) = schema.remove("if") {
            let mut then_value = schema.remove("then");
            let mut else_value = schema.remove("else");
            if then_value.is_some() || else_value.is_some() {
                typed.condition = Some(self.make(&mut condition, &["if"], uris.to_vec())?);
                if let Some(value) = then_value.as_mut() {
                    typed.then_branch = Some(self.make(value, &["then"], uris.to_vec())?);
                }
                if let Some(value) = else_value.as_mut() {
                    typed.else_branch = Some(self.make(value, &["else"], uris.to_vec())?);
                }
            }
        }
        Ok(typed)
    }

    fn object_rules(&mut self, schema: &mut Map<String, Value>, uris: &[JsonUri]) -> Result<ObjectRules, SchemaError> {
        let mut rules = ObjectRules::default();
        if let Some(value) = schema.remove("maxProperties") {
            rules.max_properties = Some(as_usize(&value)?);
        }
        if let Some(value) = schema.remove("minProperties") {
            rules.min_properties = Some(as_usize(&value)?);
        }
        if let Some(value) = schema.remove("required") {
            rules.required = as_strings(&value)?;
        }
        if let Some(mut value) = schema.remove("properties") {
            for (name, property) in items_mut(&mut value) {
                let node = self.make(property, &["properties", &name], uris.to_vec())?;
                rules.properties.insert(name, node);
            }
        }
        if let Some(mut value) = schema.remove("patternProperties") {
            for (pattern, property) in items_mut(&mut value) {
                let regex = Regex::new(&pattern).map_err(|error| SchemaError(format!("regex_error: {error}")))?;
                let node = self.make(property, &[&pattern], uris.to_vec())?;
                rules.pattern_properties.push((regex, node));
            }
        }
        if let Some(mut value) = schema.remove("additionalProperties") {
            rules.additional_properties = Some(self.make(&mut value, &["additionalProperties"], uris.to_vec())?);
        }
        if let Some(mut value) = schema.remove("dependencies") {
            for (name, dependency) in items_mut(&mut value) {
                let node = match dependency {
                    Value::Array(_) => self.add(Node::Required(as_strings(dependency)?)),
                    _ => self.make(dependency, &["dependencies", &name], uris.to_vec())?,
                };
                rules.dependencies.entry(name).or_insert(node);
            }
        }
        if let Some(mut value) = schema.remove("propertyNames") {
            rules.property_names = Some(self.make(&mut value, &["propertyNames"], uris.to_vec())?);
        }
        Ok(rules)
    }

    fn array_rules(&mut self, schema: &mut Map<String, Value>, uris: &[JsonUri]) -> Result<ArrayRules, SchemaError> {
        let mut rules = ArrayRules::default();
        if let Some(value) = schema.remove("maxItems") {
            rules.max_items = Some(as_usize(&value)?);
        }
        if let Some(value) = schema.remove("minItems") {
            rules.min_items = Some(as_usize(&value)?);
        }
        if let Some(value) = schema.remove("uniqueItems") {
            rules.unique_items = value.as_bool().ok_or_else(|| SchemaError(format!("type must be boolean, but is {}", type_name(&value))))?;
        }
        if let Some(mut value) = schema.remove("items") {
            match &mut value {
                Value::Array(subschemata) => {
                    for (index, subschema) in subschemata.iter_mut().enumerate() {
                        rules.items.push(self.make(subschema, &["items", &index.to_string()], uris.to_vec())?);
                    }
                    if let Some(mut additional) = schema.remove("additionalItems") {
                        rules.additional_items = Some(self.make(&mut additional, &["additionalItems"], uris.to_vec())?);
                    }
                }
                Value::Object(_) | Value::Bool(_) => rules.items_schema = Some(self.make(&mut value, &["items"], uris.to_vec())?),
                _ => {}
            }
        }
        if let Some(mut value) = schema.remove("contains") {
            rules.contains = Some(self.make(&mut value, &["contains"], uris.to_vec())?);
        }
        Ok(rules)
    }
}
