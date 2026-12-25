// Port of KiCad 10.0.8 common/io/eagle/eagle_parser.h (XPATH): the position in the document that a parser error names.

struct Triplet {
    element: &'static str,
    attribute: &'static str,
    value: String,
}

#[derive(Default)]
pub struct Xpath {
    path: Vec<Triplet>,
}

impl Xpath {
    pub fn push(&mut self, element: &'static str, attribute: &'static str) {
        self.path.push(Triplet { element, attribute, value: String::new() });
    }

    pub fn pop(&mut self) {
        self.path.pop();
    }

    pub fn value(&mut self, value: &str) {
        if let Some(last) = self.path.last_mut() {
            last.value = value.to_string();
        }
    }

    pub fn contents(&self) -> String {
        let segment = |t: &Triplet| {
            if t.attribute.is_empty() || t.value.is_empty() {
                t.element.to_string()
            } else {
                format!("{}[{}={}]", t.element, t.attribute, t.value)
            }
        };
        self.path.iter().map(segment).collect::<Vec<_>>().join(".")
    }
}
