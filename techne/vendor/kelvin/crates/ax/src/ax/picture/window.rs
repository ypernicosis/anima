use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Target {
    Window,
}

#[derive(Debug, Serialize)]
pub struct Framed {
    pub view: View,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sheet: Option<String>,
    pub box_mm: [f64; 4],
    pub marks: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub outside: Vec<String>,
    #[serde(skip)]
    pub index: Option<usize>,
    #[serde(skip)]
    pub frame: Box2I,
    #[serde(skip)]
    pub drawn: Vec<MarkDraw>,
}

impl Framed {
    fn new(view: View, index: Option<usize>, sheet: Option<String>, frame: Box2I, per_mm: f64, drawn: Vec<MarkDraw>) -> Framed {
        let outside = drawn.iter().filter(|mark| !mark_inside(mark, &frame)).map(|mark| mark.label.clone()).collect();
        Framed { view, sheet, box_mm: box_mm(frame, per_mm), marks: drawn.len(), outside, index, frame, drawn }
    }
}

pub(super) fn mark_inside(mark: &MarkDraw, frame: &Box2I) -> bool {
    match &mark.kind {
        MarkKind::At(at) => frame.contains(*at),
        MarkKind::Line(a, b) => frame.intersects_segment(*a, *b),
        MarkKind::Box(area) => frame.intersects(area),
    }
}

pub(super) fn violation_mark(spot: Option<&Violation>) -> Option<MarkDraw> {
    spot.map(|violation| MarkDraw { kind: MarkKind::At(violation.at), label: violation.n.to_string(), color: 0 })
}

impl BoardDraw {
    pub(super) fn framed(self) -> Framed {
        Framed::new(View::Board, None, None, self.frame, 1e6, self.marks)
    }
}

pub(super) fn framed_sheet(engine: &Engine, views: &mut Views, args: &RenderArgs, spot: Option<&Violation>, marks: Vec<MarkDraw>) -> Result<Framed, AxError> {
    let SheetFrame { index, frame, .. } = sheet_frame(engine, views, args, spot, &marks)?;
    let schematic = engine.design().schematic.as_ref().expect("sheet_frame checked the schematic");
    Ok(Framed::new(View::Schematic, Some(index), Some(schematic.hierarchy[index].page_number.clone()), frame, SCH_IU_PER_MM, marks))
}

impl RenderArgs {
    pub(super) fn window_asks(&self) -> Result<(), AxError> {
        let makes_a_picture = [
            ("size", self.size.is_some()),
            ("save", self.save.is_some()),
            ("overwrite", self.overwrite),
            ("show", self.show.is_some()),
            ("save_size", self.save_size.is_some()),
            ("annotate", !self.annotate.is_empty()),
            ("layers", !self.layers.is_empty()),
            ("side", self.side.is_some()),
            ("of", self.of.is_some()),
            ("look", self.look.is_some()),
            ("changes", self.changes),
            ("finding", self.finding.is_some()),
        ];
        if let Some((field, _)) = makes_a_picture.into_iter().find(|(_, given)| *given) {
            return Err(AxError::argument(field, format!("{field} belongs to a picture, and to: window draws none"), "leave it out; to: window takes view, focus, sheet, box, violation and marks"));
        }
        if !matches!(self.view, None | Some(View::Board | View::Schematic)) {
            return Err(AxError::argument("view", "the window shows the board or a schematic sheet", "pass view: board or schematic, or leave it out"));
        }
        Ok(())
    }
}

pub(super) fn not_attached() -> AxError {
    AxError::argument("to", "to: window shows in the window of the Kelvin app, and this session is not attached to it", "leave to out for a picture, or run kelvin mcp --attach to join the open app")
}
