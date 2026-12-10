//! Importing WordCraft/Word/Adobe-exported `.docx` and `.odt` as text.
//! A Word file is a zip; the body is XML. This reads the run text and turns
//! paragraphs into lines, keeping the writing without the styling.

/// Text from a `.docx` (word/document.xml).
pub fn docx(bytes: &[u8]) -> Result<String, String> {
    let entries = crate::board::zip::read(bytes)?;
    let xml = entries.iter().find(|(n, _)| n == "word/document.xml").map(|(_, d)| d.as_slice()).ok_or("o .docx não tem word/document.xml")?;
    Ok(xml_text(&String::from_utf8_lossy(xml)))
}

/// Text from an `.odt` (content.xml).
pub fn odt(bytes: &[u8]) -> Result<String, String> {
    let entries = crate::board::zip::read(bytes)?;
    let xml = entries.iter().find(|(n, _)| n == "content.xml").map(|(_, d)| d.as_slice()).ok_or("o .odt não tem content.xml")?;
    Ok(xml_text(&String::from_utf8_lossy(xml)))
}

fn xml_text(xml: &str) -> String {
    let mut out = String::new();
    let mut in_text = false;
    let mut chars = xml.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c == '<' {
            let rest = &xml[i..];
            if rest.starts_with("<w:t") || rest.starts_with("<text:span") || rest.starts_with("<text:p") {
                // the content begins after the tag's '>'
                let after = xml[i..].find('>').map(|n| i + n + 1).unwrap_or(i);
                in_text = !rest.starts_with("<text:span") || true;
                for _ in i..after { chars.next(); }
                continue;
            }
            if rest.starts_with("</w:p") || rest.starts_with("</text:p") || rest.starts_with("</text:h") {
                out.push('\n');
            }
            if rest.starts_with("<w:tab") || rest.starts_with("<text:tab") {
                out.push('\t');
            }
            if rest.starts_with("<w:br") || rest.starts_with("<text:line-break") {
                out.push('\n');
            }
            // skip the tag itself
            let after = xml[i..].find('>').map(|n| i + n + 1).unwrap_or(i);
            for _ in i..after { chars.next(); }
            in_text = false;
            continue;
        }
        if c == '>' { continue; }
        if in_text || !xml.contains("<w:t") {
            // For ODT text:p, all text is direct content; for DOCX keep runs.
            if in_text || xml.starts_with("<?xml") && xml.contains("<text:p") {
                out.push(c);
            }
        }
    }
    // If the run extraction missed because of namespaces/attributes, fall
    // back to all text between tags (still better than an empty note).
    if out.trim().is_empty() {
        let mut plain = String::new();
        let mut inside = false;
        for part in xml.split('<') {
            if let Some(end) = part.find('>') {
                let tag = &part[..end];
                let body = &part[end + 1..];
                if tag.starts_with("/w:p") || tag.starts_with("/text:p") || tag.starts_with("/text:h") { plain.push('\n'); }
                if tag.starts_with("w:t") || tag.starts_with("text:span") || tag.starts_with("text:p") { inside = true; }
                if inside && !body.is_empty() { plain.push_str(body); }
                if tag.starts_with("/w:t") || tag.starts_with("/text:span") || tag.starts_with("/text:p") { inside = false; }
            }
        }
        out = plain;
    }
    unescape(&out).lines().map(str::trim_end).collect::<Vec<_>>().join("\n").trim().to_string()
}

fn unescape(s: &str) -> String {
    s.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_um_docx_minimo() {
        let xml = br#"<?xml version="1.0"?><w:document><w:body><w:p><w:r><w:t>Primeiro</w:t></w:r></w:p><w:p><w:r><w:t>Segundo &amp; fim</w:t></w:r></w:p></w:body></w:document>"#;
        let entries = vec![("word/document.xml".to_string(), xml.as_slice(), true)];
        let bytes = crate::board::zip::write_with(&entries);
        let text = docx(&bytes).unwrap();
        assert!(text.contains("Primeiro"), "{text}");
        assert!(text.contains("Segundo & fim"), "{text}");
    }
}
