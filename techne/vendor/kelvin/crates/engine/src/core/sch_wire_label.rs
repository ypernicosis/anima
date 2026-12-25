// Port of KiCad 10.0.8 eeschema/tools/sch_drawing_tools.cpp (findWire, findWireLabelDriverName).

use crate::core::ReadScope;
use serde_json::{Value, json};

use crate::sch::connectivity::design::Design as Resolver;
use crate::sch::connectivity::items::ItemType;
use crate::sch::items::LineLayer;
use crate::sch::label::LabelKind;
use crate::sch::screen::SchItem;

use super::args::{ArgDef, ArgKind, Args, schematic_document_arg};
use super::design::DocId;
use super::queries::QueryDef;
use super::sch_connection::recalculate;
use super::sch_create::point_iu;
use super::variants::instance_path;
use super::{CommandError, Engine};

pub(super) const WIRE_LABEL_NAME: QueryDef = QueryDef {
    name: "schematic.wire_label_name",
    effects: &[],
    scope: ReadScope::Schematic,
    title: "Name of the label that drives a wire",
    description: "Returns the net name that KiCad's label tool takes for a new net label or global label placed on a wire: \
                  the local name of the wire's connection when a label or a global label drives it, else an empty name. The \
                  wire is the first wire whose bounding box holds the point.",
    args: &[
        ArgDef::new("document", ArgKind::Text, "The schematic document, as summary names it; leave it out when the design has one."),
        ArgDef::new("at", ArgKind::Point, "The point in nanometres.").required(),
        ArgDef::new("sheet_path", ArgKind::Text, "The sheet path of the instance, such as /uuid/uuid; the first path that shows the sheet by default."),
    ],
    run: wire_label_name,
};

fn wire_label_name(engine: &Engine, args: &Args) -> Result<Value, CommandError> {
    let design = engine.design();
    let (doc, inferred) = schematic_document_arg(design, args)?;
    let DocId::Screen(screen_index) = doc else { unreachable!("screen_document returns a schematic screen") };
    let at = point_iu("at", args.point("at"))?;
    let path = instance_path(design, doc, args)?;
    let schematic = design.schematic();
    let sheet_index = schematic.hierarchy.iter().position(|entry| entry.path == path && entry.screen == screen_index).expect("instance_path names a path of the hierarchy");
    let resolver = Resolver::new(schematic, Vec::new(), design.text_vars.clone());
    let graph = recalculate(design, &resolver);
    let screen = &schematic.screens[screen_index].screen;
    let wire = screen.items.iter().enumerate().find_map(|(index, item)| {
        let SchItem::Line(line) = item else { return None };
        let id = graph.table.first[screen_index][index].filter(|_| line.layer == LineLayer::Wire)?;
        let half = graph.table.items[id].pen_width / 2;
        let inside = (line.start.x.min(line.end.x) - half..=line.start.x.max(line.end.x) + half).contains(&at.x)
            && (line.start.y.min(line.end.y) - half..=line.start.y.max(line.end.y) + half).contains(&at.y);
        inside.then_some(id)
    });
    let name = wire
        .and_then(|id| graph.connection(id, sheet_index))
        .map(|conn| graph.conns.get(conn))
        .filter(|conn| conn.driver.is_some_and(|driver| matches!(graph.table.items[driver].ty, ItemType::Label(LabelKind::Local | LabelKind::Global))))
        .map(|conn| conn.local_name.to_string())
        .unwrap_or_default();
    let mut value = json!({ "name": name });
    if let Some(name) = inferred {
        value["document"] = json!(name);
    }
    Ok(value)
}
