// Port of KiCad 10.0.8 common/string_utils.cpp (ConvertToNewOverbarNotation).

pub fn convert_to_new_overbar_notation(old: &str) -> String {
    if old == "~" {
        return old.to_string();
    }
    let chars: Vec<char> = old.chars().collect();
    let mut out = String::with_capacity(old.len());
    let mut in_overbar = false;
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '~' {
            let lookahead = chars.get(i + 1).copied();
            if lookahead == Some('~') {
                if chars.get(i + 2) == Some(&'{') {
                    out.push_str("~~{}");
                    i += 1;
                    continue;
                }
                out.push('~');
                i += 2;
                continue;
            } else if lookahead == Some('{') {
                return old.to_string();
            } else {
                out.push_str(if in_overbar { "}" } else { "~{" });
                in_overbar = !in_overbar;
                i += 1;
                continue;
            }
        } else if (ch == ' ' || ch == '}' || ch == ')') && in_overbar {
            out.push('}');
            in_overbar = false;
        }
        out.push(ch);
        i += 1;
    }
    if in_overbar {
        out.push('}');
    }
    out
}
