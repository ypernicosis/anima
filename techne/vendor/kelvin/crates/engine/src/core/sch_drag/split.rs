// Port of KiCad 10.0.8 eeschema/tools/sch_move_tool.cpp (preprocessBreakOrSliceSelection, and the BREAK and SLICE
// modes of doMoveSelection for one cursor motion by the whole offset).

use crate::kiid::Kiid;
use crate::sch::screen::SchItem;

use super::super::args::{ArgDef, ArgKind, Args};
use super::super::commands::CommandDef;
use super::super::commit::Commit;
use super::super::sch_edit::{self, Target};
use super::super::{CommandError, sch_create, sch_wire};
use super::{Drag, ENDPOINT, IS_NEW, Mode, Node, SELECTED, STARTPOINT, mid_point};

const ARGS: &[ArgDef] = &[
    ArgDef::new("ids", ArgKind::Ids, "The wires, buses, or graphic lines.").required(),
    ArgDef::new(
        "at",
        ArgKind::Point,
        "The point where a single line divides, in nanometres. Without it, or for several lines, each line divides at \
         its midpoint.",
    ),
    ArgDef::new("dx", ArgKind::Integer, "The offset of the new end to the right, in nanometres.").default("0"),
    ArgDef::new("dy", ArgKind::Integer, "The offset of the new end down, in nanometres.").default("0"),
];

pub(in crate::core) const WIRE_BREAK: CommandDef = CommandDef {
    name: "wire.break",
    effects: &[],
    title: "Break wire",
    description: "Divides lines into connected segments, as KiCad's break does: each line ends at the point and a new \
                  segment continues from it, then the corner moves by the offset, in nanometres, and both segments \
                  follow it in a straight line. Items at the corner move with it. Then the cleanup of a drag; a \
                  corner that does not move lets the segments merge again. The offset is a multiple of 100 nm.",
    args: ARGS,
    kicad_actions: &["eeschema.InteractiveEdit.breakWire"],
    run: wire_break,
};

pub(in crate::core) const WIRE_SLICE: CommandDef = CommandDef {
    name: "wire.slice",
    effects: &[],
    title: "Slice wire",
    description: "Divides lines into unconnected segments, as KiCad's slice does: each line ends at the point and a \
                  new segment continues from it, then the end of the first segment moves by the offset, in \
                  nanometres, and the new segment stays. Then the cleanup of a move; an end that does not move lets \
                  the segments merge again. The offset is a multiple of 100 nm.",
    args: ARGS,
    kicad_actions: &["eeschema.InteractiveEdit.slice"],
    run: wire_slice,
};

fn wire_break(commit: &mut Commit, args: &Args) -> Result<(), CommandError> {
    split(commit, args, Mode::Break)
}

fn wire_slice(commit: &mut Commit, args: &Args) -> Result<(), CommandError> {
    split(commit, args, Mode::Slice)
}

fn split(commit: &mut Commit, args: &Args, mode: Mode) -> Result<(), CommandError> {
    let (doc, targets) = sch_edit::selection(commit, args.ids("ids"))?;
    let at = args.opt_point("at").map(|point| sch_create::point_iu("at", point)).transpose()?;
    let delta = commit.design().offset(doc, args.int("dx"), args.int("dy"))?;
    let screen = commit.design().screen(doc);
    let mut lines = Vec::new();
    for target in targets {
        let id = match target {
            Target::Item(id) => id,
            Target::SheetPin { pin, .. } => pin,
        };
        let line = screen.items.iter().find_map(|item| match item {
            SchItem::Line(line) if line.uuid == id => Some(line.clone()),
            _ => None,
        });
        lines.push(line.ok_or_else(|| CommandError::Refused(format!("item {id} is not a wire, a bus, or a graphic line")))?);
    }
    let single = lines.len() == 1;
    let mut pairs: Vec<(Kiid, Kiid)> = Vec::new();
    for line in &lines {
        let point = match at {
            Some(point) if single => point,
            _ => mid_point(line),
        };
        let added = sch_wire::break_segment(commit, doc, line.uuid, point)?;
        pairs.push((line.uuid, added));
    }
    let mut selected = Vec::new();
    for &(line, added) in &pairs {
        selected.push(Target::Item(line));
        if mode == Mode::Break {
            selected.push(Target::Item(added));
        }
    }
    let mut drag = Drag::new(commit.design(), doc, &selected, mode);
    let node = |drag: &Drag, id: Kiid| Node::Item(drag.items.iter().position(|item| item.uuid() == id).expect("the line is on the screen"));
    for (line, added) in pairs {
        let line = node(&drag, line);
        drag.flags.insert(line, SELECTED | ENDPOINT);
        if mode == Mode::Break {
            let added = node(&drag, added);
            drag.flags.insert(added, SELECTED | STARTPOINT | IS_NEW);
        }
    }
    let result = drag.run(doc, delta);
    result.apply(commit, doc)
}
