// Port of KiCad 10.0.8 common/io/cadstar/cadstar_archive_parser.cpp (text fields).

use super::archive_parser::*;

const TXT_TOKENS: [(TextFieldName, &str); 20] = [
    (TextFieldName::DesignTitle, "DESIGN TITLE"),
    (TextFieldName::ShortJobname, "SHORT_JOBNAME"),
    (TextFieldName::LongJobname, "LONG_JOBNAME"),
    (TextFieldName::NumOfSheets, "NUM_OF_SHEETS"),
    (TextFieldName::SheetNumber, "SHEET_NUMBER"),
    (TextFieldName::SheetName, "SHEET_NAME"),
    (TextFieldName::VariantName, "VARIANT_NAME"),
    (TextFieldName::VariantDescription, "VARIANT_DESCRIPTION"),
    (TextFieldName::RegUser, "REG_USER"),
    (TextFieldName::CompanyName, "COMPANY_NAME"),
    (TextFieldName::CurrentUser, "CURRENT_USER"),
    (TextFieldName::Date, "DATE"),
    (TextFieldName::Time, "TIME"),
    (TextFieldName::MachineName, "MACHINE_NAME"),
    (TextFieldName::FromFile, "FROM_FILE"),
    (TextFieldName::Distance, "DISTANCE"),
    (TextFieldName::UnitsShort, "UNITS SHORT"),
    (TextFieldName::UnitsAbbrev, "UNITS ABBREV"),
    (TextFieldName::UnitsFull, "UNITS FULL"),
    (TextFieldName::Hyperlink, "HYPERLINK"),
];

fn sub_string(chars: &[char], from: usize, to: isize) -> String {
    if to < 0 || from >= chars.len() {
        return String::new();
    }
    let to = (to as usize).min(chars.len() - 1);
    if from > to {
        return String::new();
    }
    chars[from..=to].iter().collect()
}

fn find(chars: &[char], pattern: &str) -> Option<usize> {
    let pattern: Vec<char> = pattern.chars().collect();
    chars.windows(pattern.len()).position(|w| w == pattern.as_slice())
}

pub fn parse_text_fields(text: &str, ctx: &mut ParserContext) -> String {
    let mut remaining: Vec<char> = text.chars().collect();
    let mut result = String::new();
    while !remaining.is_empty() {
        let Some(startpos) = find(&remaining, "<@") else {
            result.extend(remaining.iter());
            break;
        };
        if startpos > 0 {
            result.push_str(&sub_string(&remaining, 0, startpos as isize - 1));
        }
        if startpos + 2 >= remaining.len() {
            break;
        }
        remaining = remaining[startpos + 2..].to_vec();
        let rest: String = remaining.iter().collect();
        let Some(found) = TXT_TOKENS.iter().find(|(_, token)| rest.starts_with(token)).map(|(f, _)| *f) else {
            result.push_str("<@");
            continue;
        };
        let Some(endpos) = find(&remaining, "@>") else {
            result.push_str("<@");
            result.push_str(&rest);
            break;
        };
        let value_start = TXT_TOKENS.iter().find(|(f, _)| *f == found).expect("token").1.chars().count();
        let mut field_value = sub_string(&remaining, value_start, endpos as isize - 1);
        let mut address = String::new();
        if matches!(found, TextFieldName::FromFile | TextFieldName::Hyperlink) {
            let value_chars: Vec<char> = field_value.chars().collect();
            let split_pos = value_chars.iter().skip(1).position(|c| *c == '"').map(|p| p + 1);
            let split = split_pos.map_or(isize::MAX, |p| p as isize);
            address = sub_string(&value_chars, 1, split - 1);
            if found == TextFieldName::Hyperlink {
                let from = split_pos.map_or(usize::MAX, |p| value_start + p + 1);
                field_value = sub_string(&remaining, from, remaining.len() as isize - 3);
                remaining.clear();
            } else {
                field_value = match split_pos {
                    Some(p) => value_chars[(p + 1).min(value_chars.len())..].iter().collect(),
                    None => String::new(),
                };
            }
        }
        use TextFieldName::*;
        match found {
            DesignTitle | ShortJobname | LongJobname | VariantName | VariantDescription | RegUser | CompanyName | CurrentUser | Date
            | Time | MachineName | NumOfSheets | SheetNumber | SheetName => {
                if !matches!(found, NumOfSheets | SheetNumber | SheetName) {
                    if ctx.text_field_to_values_map.contains_key(&found) {
                        ctx.inconsistent_text_fields.insert(found);
                    } else {
                        ctx.text_field_to_values_map.insert(found, field_value.clone());
                    }
                }
                result.push_str("${");
                result.push_str(cadstar_to_kicad_field(found).expect("field"));
                result.push('}');
            }
            Distance | UnitsShort | UnitsAbbrev | UnitsFull => result.push_str(&field_value),
            FromFile => {
                let (name, ext) = file_name_and_ext(&address);
                let base = format!("FROM_FILE_{name}_{ext}");
                let mut field_name = base.clone();
                let mut version = 1;
                while ctx.filenames_to_text_map.get(&field_name).is_some_and(|v| *v != field_value) {
                    field_name = format!("{base}_{version}");
                    version += 1;
                }
                ctx.filenames_to_text_map.insert(field_name.clone(), field_value.clone());
                result.push_str("${");
                result.push_str(&field_name);
                result.push('}');
            }
            Hyperlink => {
                ctx.text_to_hyperlinks_map.insert(field_value.clone(), address.clone());
                result.push_str(&parse_text_fields(&field_value, ctx));
            }
        }
        if endpos + 2 >= remaining.len() {
            break;
        }
        remaining = remaining[endpos + 2..].to_vec();
    }
    result
}

fn file_name_and_ext(path: &str) -> (String, String) {
    let file = path.rsplit(['\\', '/']).next().unwrap_or("");
    match file.rfind('.') {
        Some(0) | None => (file.to_string(), String::new()),
        Some(dot) => (file[..dot].to_string(), file[dot + 1..].to_string()),
    }
}
