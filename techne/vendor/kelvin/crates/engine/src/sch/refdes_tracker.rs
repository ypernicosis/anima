// Port of KiCad 10.0.8 eeschema/refdes_tracker.cpp.

use std::collections::{BTreeMap, BTreeSet};

use super::annotate::Reference;

#[derive(Debug, Clone, PartialEq)]
pub struct RefDesTracker {
    pub reuse_ref_des: bool,
    all_ref_des: BTreeSet<String>,
    prefix_data: BTreeMap<String, BTreeSet<i32>>,
}

impl Default for RefDesTracker {
    fn default() -> RefDesTracker {
        RefDesTracker { reuse_ref_des: true, all_ref_des: BTreeSet::new(), prefix_data: BTreeMap::new() }
    }
}

pub fn units_available(target: &Reference, users: &[usize], list: &[Reference], required: &[i32]) -> bool {
    !required.iter().any(|&unit| {
        users.iter().map(|&user| &list[user]).any(|reference| reference.compare_lib_name(target) != 0 || reference.compare_value(target) != 0 || reference.unit == unit)
    })
}

fn parse_ref_des(ref_des: &str) -> (String, i32) {
    let digits = ref_des.bytes().rev().take_while(u8::is_ascii_digit).count();
    let pos = ref_des.len() - digits;
    if ref_des.is_empty() || pos == 0 || pos == ref_des.len() {
        return (ref_des.to_string(), 0);
    }
    match ref_des[pos..].parse::<i32>() {
        Ok(number) => (ref_des[..pos].to_string(), number),
        Err(_) => (ref_des.to_string(), 0),
    }
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for c in text.chars() {
        if matches!(c, '\\' | ',' | '-') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut escaped = false;
    for c in text.chars() {
        if escaped {
            out.push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else {
            out.push(c);
        }
    }
    out
}

fn split_string(text: &str, delimiter: char) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut escaped = false;
    for c in text.chars() {
        if escaped {
            current.push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
            current.push(c);
        } else if c == delimiter {
            parts.push(std::mem::take(&mut current));
        } else {
            current.push(c);
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

fn positive_int(digits: &str) -> Option<i32> {
    digits.parse::<i32>().ok().filter(|&value| value > 0)
}

fn trailing_digits(text: &str) -> usize {
    text.bytes().rev().take_while(u8::is_ascii_digit).count()
}

impl RefDesTracker {
    pub fn insert(&mut self, ref_des: &str) -> bool {
        if self.all_ref_des.contains(ref_des) {
            return false;
        }
        let (prefix, number) = parse_ref_des(ref_des);
        self.all_ref_des.insert(ref_des.to_string());
        self.insert_number(&prefix, number)
    }

    fn insert_number(&mut self, prefix: &str, number: i32) -> bool {
        self.prefix_data.entry(prefix.to_string()).or_default().insert(number)
    }

    pub fn contains(&self, ref_des: &str) -> bool {
        self.all_ref_des.contains(ref_des)
    }

    pub fn size(&self) -> usize {
        self.all_ref_des.len()
    }

    pub fn clear(&mut self) {
        self.prefix_data.clear();
        self.all_ref_des.clear();
    }

    pub fn next_ref_des_for_units(&mut self, target: &Reference, by_number: &BTreeMap<i32, Vec<usize>>, list: &[Reference], required_units: &[i32], min_value: i32) -> i32 {
        let required: Vec<i32> = required_units.iter().copied().filter(|&unit| unit >= 0).collect();
        let mut candidate = min_value;
        loop {
            match by_number.get(&candidate) {
                None => {
                    let name = format!("{}{candidate}", target.reference);
                    if self.reuse_ref_des || !self.contains(&name) {
                        self.insert_number(&target.reference, candidate);
                        self.all_ref_des.insert(name);
                        return candidate;
                    }
                }
                Some(users) if !required.is_empty() && units_available(target, users, list, &required) => return candidate,
                Some(_) => {}
            }
            candidate += 1;
        }
    }

    pub fn serialize(&self) -> String {
        let mut out = String::new();
        let mut first = true;
        for (prefix, numbers) in &self.prefix_data {
            if !first {
                out.push(',');
            }
            first = false;
            let escaped = escape(prefix);
            let positive: Vec<i32> = numbers.iter().copied().filter(|&number| number > 0).collect();
            let has_prefix = numbers.contains(&0);
            if positive.is_empty() && !has_prefix {
                continue;
            }
            let mut ranges: Vec<(i32, i32)> = Vec::new();
            for number in positive {
                match ranges.last_mut() {
                    Some((_, end)) if number == *end + 1 => *end = number,
                    _ => ranges.push((number, number)),
                }
            }
            let mut first_range = true;
            for (start, end) in &ranges {
                if !first_range {
                    out.push(',');
                }
                first_range = false;
                out.push_str(&escaped);
                if start == end {
                    out.push_str(&start.to_string());
                } else {
                    out.push_str(&format!("{start}-{end}"));
                }
            }
            if has_prefix {
                if !first_range {
                    out.push(',');
                }
                out.push_str(&escaped);
            }
        }
        out
    }

    pub fn deserialize(&mut self, data: &str) -> bool {
        self.clear();
        for part in split_string(data, ',') {
            let text = unescape(&part);
            let end_digits = trailing_digits(&text);
            let head = &text[..text.len() - end_digits];
            let range = (end_digits > 0 && head.ends_with('-')).then(|| {
                let before = &head[..head.len() - 1];
                let start_digits = trailing_digits(before);
                (start_digits > 0 && start_digits < before.len()).then(|| {
                    let prefix = &before[..before.len() - start_digits];
                    (prefix.to_string(), &before[prefix.len()..], &text[head.len()..])
                })
            });
            if let Some(Some((prefix, start, end))) = range {
                let (Some(start), Some(end)) = (positive_int(start), positive_int(end)) else {
                    self.clear();
                    return false;
                };
                for number in start..=end {
                    self.insert(&format!("{prefix}{number}"));
                }
            } else if end_digits > 0 && !head.is_empty() {
                let Some(number) = positive_int(&text[head.len()..]) else {
                    self.clear();
                    return false;
                };
                self.insert(&format!("{head}{number}"));
            } else if !text.is_empty() {
                self.insert(&text);
            } else {
                self.clear();
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests;
