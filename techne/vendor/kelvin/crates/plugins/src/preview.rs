use serde::{Deserialize, Serialize};

use crate::error::Failure;
use crate::run::Outcome;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    Add,
    Halo,
    Blocked,
    Outline,
    Cut,
    Tab,
    Drill,
    Mark,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Shape {
    Circle {
        at: [i64; 2],
        radius: i64,
        tone: Tone,
        #[serde(default)]
        fill: bool,
    },
    Path {
        points: Vec<[i64; 2]>,
        tone: Tone,
        #[serde(default)]
        closed: bool,
        #[serde(default)]
        fill: bool,
        #[serde(default)]
        width: i64,
    },
    Label {
        at: [i64; 2],
        text: String,
        tone: Tone,
    },
}

impl Shape {
    pub fn points(&self) -> Box<dyn Iterator<Item = [i64; 2]> + '_> {
        match self {
            Shape::Circle { at: [x, y], radius, .. } => Box::new([[x - radius, y - radius], [x + radius, y + radius]].into_iter()),
            Shape::Path { points, .. } => Box::new(points.iter().copied()),
            Shape::Label { at, .. } => Box::new(std::iter::once(*at)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warn,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Problem {
    pub level: Severity,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<[i64; 2]>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preview {
    #[serde(default)]
    pub shapes: Vec<Shape>,
    #[serde(default)]
    pub facts: Vec<String>,
    #[serde(default)]
    pub problems: Vec<Problem>,
}

impl Preview {
    pub fn bounds(&self) -> Option<[i64; 4]> {
        self.shapes.iter().flat_map(Shape::points).fold(None, |bounds, [x, y]| {
            let [left, top, right, bottom] = bounds.unwrap_or([x, y, x, y]);
            Some([left.min(x), top.min(y), right.max(x), bottom.max(y)])
        })
    }
}

pub fn of(id: &str, ran: &Outcome) -> Result<Preview, Failure> {
    let value = ran.result.clone()?.ok_or_else(|| Failure::new("bad preview", id, "the preview script returned nothing", "the preview script must return {shapes, facts, problems}"))?;
    serde_json::from_value(value).map_err(|error| Failure::new("bad preview", id, error.to_string(), "return {shapes, facts, problems}"))
}
