// Port of KiCad 10.0.8 common/text_eval/text_eval_wrapper.cpp (EXPRESSION_EVALUATOR, NUMERIC_EVALUATOR_COMPAT).

pub mod date;
mod grammar;
pub mod parser;
pub mod tokenizer;
pub mod units;
pub mod value;
pub mod vcs;
pub mod visitor;

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use crate::libeval::units::EdaUnits;

use crate::lemon::Parser;
use tokenizer::{Token, Tokenizer};
pub use value::Value;
use value::printf_g;
pub use visitor::{EvalVisitor, VariableCallback};

pub fn evaluate(input: &str) -> String {
    ExpressionEvaluator::new().evaluate(input)
}

pub fn evaluate_expressions(text: &str) -> Cow<'_, str> {
    if text.contains("@{") { Cow::Owned(evaluate(text)) } else { Cow::Borrowed(text) }
}

fn expression_ranges(text: &[char], skip_malformed: bool) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut pos = 0;
    while let Some(start) = find(text, &['@', '{'], pos) {
        let mut brace_count = 1;
        let mut search = start + 2;
        while search < text.len() && brace_count > 0 {
            match text[search] {
                '{' => brace_count += 1,
                '}' => brace_count -= 1,
                _ => {}
            }
            search += 1;
        }
        if brace_count == 0 {
            ranges.push((start, search));
            pos = search;
        } else {
            pos = if skip_malformed { start + 2 } else { search };
        }
    }
    ranges
}

fn find(text: &[char], pattern: &[char], from: usize) -> Option<usize> {
    if from > text.len() {
        return None;
    }
    text[from..].windows(pattern.len()).position(|window| window == pattern).map(|index| from + index)
}

fn evaluate_with_full_parser(input: &str, callback: &VariableCallback, units: EdaUnits, vcs: &Path, errors: &mut Vec<String>) -> (String, bool) {
    if input.is_empty() {
        return (String::new(), false);
    }
    errors.clear();
    let document = {
        let mut grammar = grammar::Document { tokenizer: Tokenizer::new(input, errors, units), document: None };
        let mut parser = Parser::default();
        loop {
            let token = grammar.tokenizer.next_token();
            let ends = token == Token::Ends;
            parser.parse(&mut grammar, grammar::major(&token), grammar::Minor::Token(token));
            if !grammar.tokenizer.errors.is_empty() || ends || !grammar.tokenizer.has_more_tokens() {
                break;
            }
        }
        parser.parse(&mut grammar, 0, grammar::Minor::Empty);
        grammar.document
    };
    let Some(doc) = document.filter(|_| errors.is_empty()) else {
        return (input.to_string(), true);
    };
    let visitor = EvalVisitor { callback: Some(callback), vcs_context: vcs };
    let (result, had_errors) = visitor::process(&doc, &visitor);
    if had_errors { (input.to_string(), true) } else { (result, false) }
}

fn evaluate_with_partial_error_recovery(
    input: &str,
    callback: &VariableCallback,
    units: EdaUnits,
    vcs: &Path,
    errors: &mut Vec<String>,
) -> (String, bool) {
    let mut result: Vec<char> = input.chars().collect();
    let mut had_any_errors = false;
    let ranges = expression_ranges(&result, true);
    for (start, end) in ranges.into_iter().rev() {
        let full_expr: String = result[start..end].iter().collect();
        let mut temp_errors = Vec::new();
        let (value, failed) = evaluate_with_full_parser(&full_expr, callback, units, vcs, &mut temp_errors);
        if failed {
            had_any_errors = true;
            errors.push(format!("Failed to evaluate expression: {full_expr}"));
        } else {
            result.splice(start..end, value.chars());
        }
    }
    (result.into_iter().collect(), had_any_errors)
}

fn evaluate_with_parser(input: &str, callback: &VariableCallback, units: EdaUnits, vcs: &Path, errors: &mut Vec<String>) -> (String, bool) {
    let (partial, had_errors) = evaluate_with_partial_error_recovery(input, callback, units, vcs, errors);
    if partial != input {
        return (partial, had_errors);
    }
    evaluate_with_full_parser(input, callback, units, vcs, errors)
}

pub struct ExpressionEvaluator<'a> {
    variables: BTreeMap<String, Value>,
    last_errors: Vec<String>,
    clear_variables_on_evaluate: bool,
    custom_callback: Option<Box<VariableCallback<'a>>>,
    default_units: EdaUnits,
    vcs_context: PathBuf,
}

impl Default for ExpressionEvaluator<'_> {
    fn default() -> Self {
        ExpressionEvaluator::new()
    }
}

impl<'a> ExpressionEvaluator<'a> {
    pub fn new() -> ExpressionEvaluator<'a> {
        ExpressionEvaluator {
            variables: BTreeMap::new(),
            last_errors: Vec::new(),
            clear_variables_on_evaluate: false,
            custom_callback: None,
            default_units: EdaUnits::Mm,
            vcs_context: PathBuf::from("."),
        }
    }

    pub fn with_units(units: EdaUnits) -> ExpressionEvaluator<'a> {
        ExpressionEvaluator { default_units: units, ..ExpressionEvaluator::new() }
    }

    pub fn with_callback(callback: impl Fn(&str) -> Result<Value, String> + 'a) -> ExpressionEvaluator<'a> {
        ExpressionEvaluator { custom_callback: Some(Box::new(callback)), ..ExpressionEvaluator::new() }
    }

    pub fn has_variable_callback(&self) -> bool {
        self.custom_callback.is_some()
    }

    pub fn set_default_units(&mut self, units: EdaUnits) {
        self.default_units = units;
    }

    pub fn default_units(&self) -> EdaUnits {
        self.default_units
    }

    pub fn set_vcs_context(&mut self, path: &Path) {
        self.vcs_context = path.to_path_buf();
    }

    pub fn set_variable(&mut self, name: &str, value: impl Into<Value>) {
        self.variables.insert(name.to_string(), value.into());
    }

    pub fn remove_variable(&mut self, name: &str) -> bool {
        self.variables.remove(name).is_some()
    }

    pub fn clear_variables(&mut self) {
        self.variables.clear();
    }

    pub fn has_variable(&self, name: &str) -> bool {
        self.variables.contains_key(name)
    }

    pub fn get_variable(&self, name: &str) -> String {
        match self.variables.get(name) {
            Some(Value::Number(value)) if *value == value.floor() && value.abs() < 1e15 => format!("{value:.0}"),
            Some(Value::Number(value)) => printf_g(*value),
            Some(Value::Text(text)) => text.clone(),
            None => String::new(),
        }
    }

    pub fn variable_names(&self) -> Vec<String> {
        self.variables.keys().cloned().collect()
    }

    pub fn evaluate(&mut self, input: &str) -> String {
        self.evaluate_with(input, &HashMap::new(), &HashMap::new())
    }

    pub fn evaluate_with(&mut self, input: &str, numbers: &HashMap<String, f64>, strings: &HashMap<String, String>) -> String {
        self.last_errors.clear();
        let mut errors = std::mem::take(&mut self.last_errors);
        let processed = self.expand_variables_outside_expressions(input, numbers, strings, &mut errors);
        let callback = |name: &str| self.combined_callback(name, numbers, strings);
        let (result, had_errors) = evaluate_with_parser(&processed, &callback, self.default_units, &self.vcs_context, &mut errors);
        if had_errors {
            errors.push("Evaluation failed".to_string());
        }
        self.last_errors = errors;
        if self.clear_variables_on_evaluate {
            self.clear_variables();
        }
        result
    }

    pub fn has_errors(&self) -> bool {
        !self.last_errors.is_empty()
    }

    pub fn error_count(&self) -> usize {
        self.last_errors.len()
    }

    pub fn error_summary(&self) -> String {
        self.last_errors.iter().map(|error| format!("Error: {error}\n")).collect()
    }

    pub fn errors(&self) -> &[String] {
        &self.last_errors
    }

    pub fn clear_errors(&mut self) {
        self.last_errors.clear();
    }

    fn combined_callback(&self, name: &str, numbers: &HashMap<String, f64>, strings: &HashMap<String, String>) -> Result<Value, String> {
        if let Some(callback) = &self.custom_callback
            && let Ok(value) = callback(name)
        {
            return Ok(value);
        }
        if let Some(text) = strings.get(name) {
            return Ok(Value::Text(text.clone()));
        }
        if let Some(number) = numbers.get(name) {
            return Ok(Value::Number(*number));
        }
        if let Some(value) = self.variables.get(name) {
            return Ok(value.clone());
        }
        if let Some(callback) = &self.custom_callback {
            return callback(name);
        }
        Err(format!("Undefined variable: {name}"))
    }

    fn expand_variables_outside_expressions(
        &self,
        input: &str,
        numbers: &HashMap<String, f64>,
        strings: &HashMap<String, String>,
        errors: &mut Vec<String>,
    ) -> String {
        let mut result: Vec<char> = input.chars().collect();
        let ranges = expression_ranges(&result, false);
        let mut pos = 0;
        while let Some(found) = find(&result, &['$', '{'], pos) {
            pos = found;
            let close = find(&result, &['}'], pos + 2);
            if ranges.iter().any(|&(start, end)| pos >= start && pos < end) {
                let Some(close) = close else {
                    pos += 2;
                    continue;
                };
                let after = close + 1;
                let followed_by_unit = after < result.len()
                    && units::all_unit_strings().any(|unit| {
                        let count = unit.len();
                        after + count <= result.len() && result[after..after + count].iter().collect::<String>() == unit
                    });
                if !followed_by_unit {
                    pos += 2;
                    continue;
                }
            }
            let Some(close) = close else {
                pos += 2;
                continue;
            };
            let name: String = result[pos + 2..close].iter().collect();
            let replacement = if let Some(text) = strings.get(&name) {
                Some(text.clone())
            } else if let Some(number) = numbers.get(&name) {
                Some(printf_g(*number))
            } else {
                match self.variables.get(&name) {
                    Some(Value::Text(text)) => Some(text.clone()),
                    Some(Value::Number(number)) => Some(printf_g(*number)),
                    None => None,
                }
            };
            match replacement {
                Some(replacement) => {
                    let replacement: Vec<char> = replacement.chars().collect();
                    let length = replacement.len();
                    result.splice(pos..=close, replacement);
                    pos += length;
                }
                None => {
                    errors.push(format!("Undefined variable: {name}"));
                    pos = close + 1;
                }
            }
        }
        result.into_iter().collect()
    }
}

pub struct NumericEvaluatorCompat<'a> {
    evaluator: ExpressionEvaluator<'a>,
    last_input: String,
    last_result: String,
    last_valid: bool,
}

impl<'a> NumericEvaluatorCompat<'a> {
    pub fn new(units: EdaUnits) -> NumericEvaluatorCompat<'a> {
        NumericEvaluatorCompat { evaluator: ExpressionEvaluator::with_units(units), last_input: String::new(), last_result: String::new(), last_valid: false }
    }

    pub fn clear(&mut self) {
        self.last_input.clear();
        self.last_result.clear();
        self.last_valid = false;
        self.evaluator.clear_errors();
    }

    pub fn set_default_units(&mut self, units: EdaUnits) {
        self.evaluator.set_default_units(units);
    }

    pub fn is_valid(&self) -> bool {
        self.last_valid
    }

    pub fn result(&self) -> &str {
        &self.last_result
    }

    pub fn original_text(&self) -> &str {
        &self.last_input
    }

    pub fn process(&mut self, input: &str) -> bool {
        self.last_input = input.to_string();
        self.evaluator.clear_errors();
        let mut expression: Vec<char> = input.chars().collect();
        let mut names = self.evaluator.variable_names();
        names.sort_by_key(|name| std::cmp::Reverse(name.chars().count()));
        for name in names {
            let pattern: Vec<char> = name.chars().collect();
            let replacement: Vec<char> = format!("${{{name}}}").chars().collect();
            let mut pos = 0;
            while let Some(found) = find(&expression, &pattern, pos) {
                pos = found;
                let word_char = |c: char| c.is_alphanumeric() || c == '_';
                let whole = !(pos > 0 && (word_char(expression[pos - 1]) || expression[pos - 1] == '$'))
                    && !expression.get(pos + pattern.len()).is_some_and(|c| word_char(*c));
                if whole {
                    expression.splice(pos..pos + pattern.len(), replacement.iter().copied());
                    pos += replacement.len();
                } else {
                    pos += pattern.len();
                }
            }
        }
        let wrapped = format!("@{{{}}}", expression.into_iter().collect::<String>());
        self.last_result = self.evaluator.evaluate(&wrapped);
        self.last_valid = !self.evaluator.has_errors() && self.last_result != wrapped;
        if !self.last_valid {
            self.last_result = "NaN".to_string();
        }
        self.last_valid
    }

    pub fn set_var(&mut self, name: &str, value: f64) {
        self.evaluator.set_variable(name, value);
    }

    pub fn get_var(&self, name: &str) -> f64 {
        if !self.evaluator.has_variable(name) {
            return 0.0;
        }
        value::parse_double(&self.evaluator.get_variable(name)).unwrap_or(0.0)
    }

    pub fn remove_var(&mut self, name: &str) {
        self.evaluator.remove_variable(name);
    }

    pub fn clear_var(&mut self) {
        self.evaluator.clear_variables();
    }
}

#[cfg(test)]
mod tests;
