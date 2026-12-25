// Port of KiCad 10.0.8 pcbnew/python/plugins/FootprintWizardBase.py and the classes FootprintWizardParameter and
// FootprintWizardPlugin of pcbnew/python/scripting (pcbnew.py of the install): the parameters of a wizard, their
// checks and the messages of a build.

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Num {
    Int(i64),
    Float(f64),
}

impl Num {
    pub fn value(self) -> f64 {
        match self {
            Num::Int(value) => value as f64,
            Num::Float(value) => value,
        }
    }

    fn text(self) -> String {
        match self {
            Num::Int(value) => value.to_string(),
            Num::Float(value) => python_float(value),
        }
    }
}

pub(super) fn python_float(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 1e16 { format!("{value:.1}") } else { format!("{value}") }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Units {
    Mm,
    Mils,
    Float,
    Integer,
    Bool,
    Radians,
    Degrees,
    Percent,
    Text,
    Choice(&'static [&'static str]),
}

impl Units {
    pub fn text(self) -> String {
        match self {
            Units::Mm => "mm".into(),
            Units::Mils => "mils".into(),
            Units::Float => "float".into(),
            Units::Integer => "integer".into(),
            Units::Bool => "bool".into(),
            Units::Radians => "radians".into(),
            Units::Degrees => "degrees".into(),
            Units::Percent => "%".into(),
            Units::Text => "string".into(),
            Units::Choice(choices) => choices.join(","),
        }
    }

    fn is_numeric(self) -> bool {
        matches!(self, Units::Mm | Units::Mils | Units::Float | Units::Integer | Units::Degrees | Units::Radians | Units::Percent)
    }
}

const TRUE_TEXTS: [&str; 7] = ["true", "t", "y", "yes", "on", "1", "1"];
const FALSE_TEXTS: [&str; 7] = ["false", "f", "n", "no", "off", "0", ""];

fn is_true(text: &str) -> bool {
    TRUE_TEXTS.contains(&text.to_lowercase().as_str())
}

#[derive(Debug, Clone)]
pub struct Param {
    pub page: &'static str,
    pub name: &'static str,
    pub units: Units,
    pub raw: String,
    pub default: String,
    pub hint: &'static str,
    pub designator: &'static str,
    pub multiple: i64,
    pub min: Option<Num>,
    pub max: Option<Num>,
    pub errors: Vec<String>,
}

impl Param {
    pub fn new(page: &'static str, name: &'static str, units: Units, default: &str) -> Param {
        let mut param = Param {
            page,
            name,
            units,
            raw: String::new(),
            default: String::new(),
            hint: "",
            designator: " ",
            multiple: 1,
            min: None,
            max: None,
            errors: Vec::new(),
        };
        param.set_value(default);
        param.default = param.raw.clone();
        param
    }

    pub fn designator(mut self, designator: &'static str) -> Param {
        self.designator = designator;
        self
    }

    pub fn hint(mut self, hint: &'static str) -> Param {
        self.hint = hint;
        self
    }

    pub fn multiple(mut self, multiple: i64) -> Param {
        self.multiple = multiple;
        self
    }

    pub fn min(mut self, min: Num) -> Param {
        self.min = Some(min);
        self
    }

    pub fn max(mut self, max: Num) -> Param {
        self.max = Some(max);
        self
    }

    pub fn set_value(&mut self, new_value: &str) {
        if new_value.trim().is_empty() && !matches!(self.units, Units::Text | Units::Bool) {
            return;
        }
        let mut new_value = new_value.to_string();
        match self.units {
            Units::Bool => new_value = if is_true(&new_value) { "1" } else { "0" }.to_string(),
            units if units.is_numeric() => new_value = new_value.replace(',', "."),
            Units::Choice(choices) => {
                if !choices.contains(&new_value.as_str()) {
                    new_value = choices[0].to_string();
                }
            }
            _ => {}
        }
        self.raw = new_value;
    }

    pub fn default_value(&mut self) {
        self.raw = self.default.clone();
    }

    fn add_error(&mut self, error: &str, info: Option<&str>) {
        if self.errors.iter().any(|existing| existing == error) {
            return;
        }
        self.errors.push(match info {
            Some(info) => format!("{error} ({info})"),
            None => error.to_string(),
        });
    }

    pub(super) fn check(&mut self, min: Option<Num>, max: Option<Num>, multiple: Option<i64>, info: Option<&str>) {
        let min = min.or(self.min);
        let max = max.or(self.max);
        let multiple = multiple.unwrap_or(self.multiple);
        if self.units.is_numeric() {
            match self.raw.trim().parse::<f64>() {
                Ok(number) => {
                    if let Some(min) = min
                        && number < min.value()
                    {
                        self.add_error(&format!("value '{}' is below minimum ({})", self.raw, min.text()), info);
                    }
                    if let Some(max) = max
                        && number > max.value()
                    {
                        self.add_error(&format!("value '{}' is above maximum ({})", self.raw, max.text()), info);
                    }
                }
                Err(_) => self.add_error(&format!("value '{}' is not of type '{}'", self.raw, self.units.text()), info),
            }
        }
        if self.units == Units::Integer {
            match self.raw.trim().parse::<i64>() {
                Ok(number) => {
                    if multiple > 1 && number.rem_euclid(multiple) > 0 {
                        self.add_error(&format!("value '{}' is not a multiple of {multiple}", self.raw), info);
                    }
                }
                Err(_) => self.add_error(&format!("value '{}' is not an integer", self.raw), info),
            }
        }
        if self.units == Units::Bool && !TRUE_TEXTS.iter().chain(FALSE_TEXTS.iter()).any(|text| *text == self.raw.to_lowercase()) {
            self.add_error(&format!("value '{}' is not a boolean value", self.raw), info);
        }
    }

    pub fn number(&self) -> f64 {
        match self.units {
            Units::Integer => self.raw.trim().parse::<i64>().map_or(0.0, |value| value as f64),
            Units::Mm => (self.raw.replace(',', ".").trim().parse::<f64>().unwrap_or(0.0) * 1e6).trunc(),
            Units::Mils => (self.raw.replace(',', ".").trim().parse::<f64>().unwrap_or(0.0) * crate::pcb::units::IU_PER_MILS).trunc(),
            units if units.is_numeric() => self.raw.replace(',', ".").trim().parse::<f64>().unwrap_or(0.0),
            _ => 0.0,
        }
    }

    pub fn truth(&self) -> bool {
        is_true(&self.raw)
    }

    pub fn display(&self) -> String {
        match self.units {
            Units::Mm | Units::Mils | Units::Percent | Units::Radians | Units::Degrees => format!("{}: {}{}", self.name, self.raw, self.units.text()),
            Units::Bool => format!("{}: {}", self.name, if self.truth() { "True" } else { "False" }),
            Units::Text => format!("{}: '{}'", self.name, self.raw),
            _ => format!("{}: {}", self.name, self.raw),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Params {
    pub list: Vec<Param>,
}

impl Params {
    pub fn add(&mut self, param: Param) {
        if self.get(param.page, param.name).is_none() {
            self.list.push(param);
        }
    }

    pub fn get(&self, page: &str, name: &str) -> Option<&Param> {
        self.list.iter().find(|param| param.page == page && param.name == name)
    }

    fn param(&self, page: &str, name: &str) -> &Param {
        self.get(page, name).unwrap_or_else(|| panic!("a wizard names only its own parameters: {page}/{name}"))
    }

    pub fn num(&self, page: &str, name: &str) -> f64 {
        self.param(page, name).number()
    }

    pub fn truth(&self, page: &str, name: &str) -> bool {
        self.param(page, name).truth()
    }

    pub fn text(&self, page: &str, name: &str) -> &str {
        &self.param(page, name).raw
    }

    pub fn check_param(&mut self, page: &str, name: &str, min: Option<Num>, max: Option<Num>, multiple: Option<i64>, info: Option<&str>) {
        let param = self.list.iter_mut().find(|param| param.page == page && param.name == name).unwrap_or_else(|| panic!("a wizard checks only its own parameters: {page}/{name}"));
        param.check(min, max, multiple, info);
    }

    pub fn any_errors(&self) -> bool {
        self.list.iter().any(|param| !param.errors.is_empty())
    }

    pub fn pages(&self) -> Vec<&'static str> {
        let mut pages: Vec<&'static str> = Vec::new();
        for param in &self.list {
            if !pages.contains(&param.page) {
                pages.push(param.page);
            }
        }
        pages
    }

    pub fn on_page(&self, page: &str) -> impl Iterator<Item = &Param> {
        self.list.iter().filter(move |param| param.page == page)
    }

    pub fn reset(&mut self) {
        for param in &mut self.list {
            param.default_value();
        }
    }
}
