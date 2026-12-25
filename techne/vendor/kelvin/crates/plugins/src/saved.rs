use std::path::Path;

use serde_json::{Value, json};

use crate::error::Failure;
use crate::manifest::{ParamKind, Runtime};
use crate::scaffold::{Scaffolded, write_plugin};

const MOST_PARAMS: usize = 4;
const LONGEST_TEXT: usize = 80;
const LENGTH_WORDS: [&str; 14] = ["spacing", "gap", "pitch", "width", "size", "radius", "offset", "clearance", "length", "height", "diameter", "distance", "margin", "thickness"];

struct Found {
    name: String,
    kind: ParamKind,
    value: Value,
}

fn number_param(name: &str, text: &str) -> Option<(ParamKind, Value)> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let whole = !digits.is_empty() && digits.len() < 16 && digits.bytes().all(|byte| byte.is_ascii_digit());
    let decimal = digits.split_once('.').is_some_and(|(whole, fraction)| !whole.is_empty() && whole.len() < 16 && !fraction.is_empty() && whole.bytes().chain(fraction.bytes()).all(|byte| byte.is_ascii_digit()));
    if !whole && !decimal {
        return None;
    }
    let lower = name.to_ascii_lowercase();
    if lower.ends_with("mm") || LENGTH_WORDS.iter().any(|word| lower.contains(word)) {
        return Some((ParamKind::LengthMm, json!(text.parse::<f64>().ok()?)));
    }
    whole.then(|| text.parse::<i64>().ok()).flatten().map(|value| (ParamKind::Int, json!(value)))
}

fn text_param(text: &str) -> Option<Value> {
    let quote = text.chars().next().filter(|quote| matches!(quote, '"' | '\''))?;
    let inside = text.strip_prefix(quote)?.strip_suffix(quote)?;
    (inside.len() <= LONGEST_TEXT && !inside.contains([quote, '\\', '\n'])).then(|| json!(inside))
}

fn constant(line: &str) -> Option<Found> {
    let rest = line.strip_prefix("const ").or_else(|| line.strip_prefix("let "))?;
    let (name, value) = rest.split_once(" = ")?;
    let value = value.trim_end();
    let value = value.strip_suffix(';').unwrap_or(value);
    let identifier = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !identifier || matches!(name, "params" | "kelvin") {
        return None;
    }
    let (kind, value) = match value {
        "true" | "false" => (ParamKind::Bool, json!(value == "true")),
        _ => number_param(name, value).or_else(|| text_param(value).map(|text| (ParamKind::String, text)))?,
    };
    Some(Found { name: name.to_owned(), kind, value })
}

fn lifted(source: &str) -> (String, Vec<Found>) {
    let mut found: Vec<Found> = Vec::new();
    let mut lines = Vec::new();
    for line in source.lines() {
        match constant(line).filter(|param| found.len() < MOST_PARAMS && found.iter().all(|taken| taken.name != param.name)) {
            Some(param) => {
                let keyword = if line.starts_with("let ") { "let" } else { "const" };
                lines.push(format!("{keyword} {name} = params.{name};", name = param.name));
                found.push(param);
            }
            None => lines.push(line.to_owned()),
        }
    }
    (lines.join("\n") + "\n", found)
}

fn params_toml(found: &[Found]) -> String {
    let quoted = |text: &str| toml::Value::String(text.to_owned()).to_string();
    found
        .iter()
        .map(|param| {
            let default = match &param.value {
                Value::Bool(value) => value.to_string(),
                Value::String(text) => quoted(text),
                Value::Number(number) if param.kind == ParamKind::Int => number.to_string(),
                other => toml::Value::Float(other.as_f64().unwrap_or_default()).to_string(),
            };
            format!("\n[[params]]\nname = {}\nkind = \"{}\"\ndefault = {default}\ndescription = {}\n", quoted(&param.name), param.kind.name(), quoted(&format!("Was {} in the agent's script.", was(&param.value))))
        })
        .collect()
}

fn was(value: &Value) -> String {
    match value {
        Value::String(text) => format!("\"{text}\""),
        other => other.to_string(),
    }
}

fn steps(scripts: &[String]) -> String {
    let mut source = String::from("const steps = [\n");
    for script in scripts {
        source.push_str("async () => {\n");
        source.push_str(script.trim_end());
        source.push_str("\n},\n");
    }
    source.push_str("];\nconst results = [];\nfor (const step of steps) results.push(await step());\nreturn results;\n");
    source
}

pub fn command_id(root: &Path, name: &str) -> String {
    let mut slug = String::new();
    for letter in name.chars().flat_map(char::to_lowercase) {
        match letter {
            'a'..='z' | '0'..='9' => slug.push(letter),
            _ if !slug.ends_with('-') && !slug.is_empty() => slug.push('-'),
            _ => {}
        }
    }
    slug.truncate(40);
    let base = match slug.trim_end_matches('-') {
        "" => "agent-command".to_owned(),
        trimmed => trimmed.to_owned(),
    };
    let mut id = base.clone();
    let mut next = 2;
    while root.join(&id).exists() {
        id = format!("{base}-{next}");
        next += 1;
    }
    id
}

pub fn save_command(root: &Path, id: &str, name: &str, description: &str, scripts: &[String]) -> Result<Scaffolded, Failure> {
    if scripts.is_empty() {
        return Err(Failure::new("nothing to save", id, "the run applied no script", "ask the agent for a change that it makes with a script"));
    }
    let (source, found) = match scripts {
        [one] => lifted(one),
        many => (steps(many), Vec::new()),
    };
    let params = params_toml(&found);
    write_plugin(root, id, Some(name), description, Runtime::Js, &params, &source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{FILE_NAME, Manifest};

    #[test]
    fn contract_a_saved_command_lifts_only_the_plain_constants_and_keeps_every_other_line() {
        let root = crate::testing::scratch("saved-command");
        let script = "const spacing = 2.5;\nconst prefix = 'R_';\nconst count = 3;\nconst ratio = 0.5;\nlet on = true;\nconst fixed = mm(1);\nconst pitch_mm = 4;\nreturn [spacing, prefix, count, ratio, on, fixed];";
        let made = save_command(&root, "ring", "Ring", "Put LEDs on a ring", &[script.to_owned()]).unwrap();
        let manifest = Manifest::parse(&std::fs::read_to_string(made.dir.join(FILE_NAME)).unwrap()).unwrap();
        let lifted: Vec<(&str, ParamKind, Option<Value>)> = manifest.params.iter().map(|param| (param.name.as_str(), param.kind, param.default.clone())).collect();
        assert_eq!(lifted, vec![("spacing", ParamKind::LengthMm, Some(json!(2.5))), ("prefix", ParamKind::String, Some(json!("R_"))), ("count", ParamKind::Int, Some(json!(3))), ("on", ParamKind::Bool, Some(json!(true)))]);
        assert_eq!(
            std::fs::read_to_string(made.dir.join("index.js")).unwrap(),
            "const spacing = params.spacing;\nconst prefix = params.prefix;\nconst count = params.count;\nconst ratio = 0.5;\nlet on = params.on;\nconst fixed = mm(1);\nconst pitch_mm = 4;\nreturn [spacing, prefix, count, ratio, on, fixed];\n"
        );
        assert_eq!(manifest.description, "Put LEDs on a ring");
    }

    #[test]
    fn a_name_becomes_a_free_folder_id_and_two_scripts_run_one_after_the_other() {
        let root = crate::testing::scratch("saved-command-id");
        assert_eq!(command_id(&root, "  Align LEDs on a ring!  "), "align-leds-on-a-ring");
        assert_eq!(command_id(&root, "???"), "agent-command");
        let made = save_command(&root, "align", "Align", "", &["return 1;".to_owned(), "return 2;".to_owned()]).unwrap();
        assert_eq!(command_id(&root, "Align"), "align-2");
        let source = std::fs::read_to_string(made.dir.join("index.js")).unwrap();
        assert!(source.starts_with("const steps = [\nasync () => {\nreturn 1;\n},\nasync () => {\nreturn 2;\n},\n];"), "{source}");
        assert!(Manifest::parse(&std::fs::read_to_string(made.dir.join(FILE_NAME)).unwrap()).unwrap().params.is_empty());
        assert!(save_command(&root, "none", "None", "", &[]).is_err());
    }
}
