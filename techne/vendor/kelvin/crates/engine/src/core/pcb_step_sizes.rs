// Port of KiCad 10.0.8 pcbnew/tools/board_editor_control.cpp (BOARD_EDITOR_CONTROL::TrackWidthInc, TrackWidthDec, ViaSizeInc and
// ViaSizeDec: the branch that runs while no tool is active and only tracks, arcs and vias are selected).

use serde_json::json;

use crate::kiid::Kiid;
use crate::pcb::layer::F_CU;
use crate::pcb::net_settings::NetSettings;
use crate::pcb::track::BoardTrack;
use crate::pcb::units::mm_to_iu;

use super::args::{ArgDef, ArgKind, Args};
use super::commands::{CommandDef, set_item_property};
use super::commit::Commit;
use super::CommandError;

pub(super) const STEP_SIZES: CommandDef = CommandDef {
    name: "board.step_sizes",
    effects: &[],
    title: "Step track widths and via sizes",
    description: "Moves the selected tracks, arcs or vias to the next larger or smaller entry of the track width list or the via \
                  size list of the project, as KiCad's Increase and Decrease Track Width and Via Size do while no tool is \
                  active. Entry 0 of a list is the default net class. A track takes the first entry larger (smaller) than its \
                  width, searching up (down) the list; a track that is past the end of the list stays. The selection holds \
                  tracks, arcs and vias only; items of the other kind are not touched.",
    args: &[
        ArgDef::new("selection", ArgKind::Ids, "The tracks, arcs and vias to step.").required(),
        ArgDef::new("what", ArgKind::Text, "The size to step.").values(&["track_width", "via_size"]).required(),
        ArgDef::new("direction", ArgKind::Text, "Up takes the next larger entry, down the next smaller.").values(&["up", "down"]).required(),
    ],
    kicad_actions: &[
        "pcbnew.EditorControl.trackWidthInc",
        "pcbnew.EditorControl.trackWidthDec",
        "pcbnew.EditorControl.viaSizeInc",
        "pcbnew.EditorControl.viaSizeDec",
    ],
    run: step_sizes,
};

fn step_sizes(commit: &mut Commit, args: &Args) -> Result<(), CommandError> {
    let board = commit.design().pcb();
    let ids = args.ids("selection");
    let found: Vec<&BoardTrack> = ids.iter().filter_map(|id| board.tracks.iter().find(|track| track.uuid() == *id)).collect();
    if found.len() != ids.len() {
        return Err(CommandError::Refused("Only tracks, arcs and vias are stepped.".to_string()));
    }
    let up = args.text("direction") == "up";
    let tracks = args.text("what") == "track_width";
    let project = commit.project().map(|project| &project.file);
    let lists = project.map(|file| file.board_design_settings()).unwrap_or_default();
    let settings = NetSettings::load(project, &board.legacy);
    let default = settings.net_class_by_name("Default");
    let mut entries: Vec<(i32, i32)> = Vec::new();
    if tracks {
        for (index, width) in lists.track_widths.iter().enumerate() {
            let candidate = match (index, default) {
                (0, Some(class)) => class.track_width.get(),
                _ => mm_to_iu(*width),
            };
            entries.push((candidate, 0));
        }
    } else {
        for (index, dimension) in lists.via_dimensions.iter().enumerate() {
            entries.push(match (index, default) {
                (0, Some(class)) => (class.via_diameter.get(), class.via_drill.get()),
                _ => (mm_to_iu(dimension.diameter), mm_to_iu(dimension.drill)),
            });
        }
    }
    let mut work: Vec<(Kiid, (i32, i32))> = Vec::new();
    for item in found {
        let (id, size) = match item {
            BoardTrack::Track(track) if tracks => (track.uuid, track.width),
            BoardTrack::Via(via) if !tracks => (via.uuid, via.padstack.copper_layer(F_CU).shape.size.x),
            _ => continue,
        };
        let better = |entry: &&(i32, i32)| if up { entry.0 > size } else { entry.0 < size };
        let chosen = if up { entries.iter().find(better) } else { entries.iter().rev().find(better) };
        if let Some(&entry) = chosen {
            work.push((id, entry));
        }
    }
    for (id, (size, drill)) in work {
        if tracks {
            set_item_property(commit, id, None, "Width", &json!(size))?;
        } else {
            set_item_property(commit, id, None, "Diameter", &json!(size))?;
            set_item_property(commit, id, None, "Hole", &json!(drill))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::pcb::layer::F_CU;
    use crate::pcb::track::BoardTrack;

    use super::super::pcb_tests::{board_with_project, call};
    use super::super::Engine;

    const TRACKS: &str = "(segment (start 0 0) (end 5 0) (width 0.25) (layer \"F.Cu\") (net 0) (uuid \"dddddddd-0000-4000-8000-000000000301\")) \
                          (segment (start 0 2) (end 5 2) (width 0.4) (layer \"F.Cu\") (net 0) (uuid \"dddddddd-0000-4000-8000-000000000302\")) \
                          (via (at 8 8) (size 0.8) (drill 0.4) (layers \"F.Cu\" \"B.Cu\") (net 0) (uuid \"dddddddd-0000-4000-8000-000000000303\"))";

    fn sizes(engine: &Engine) -> (Vec<i32>, i32) {
        let pcb = engine.design().pcb();
        let widths = pcb.tracks.iter().filter_map(|track| match track {
            BoardTrack::Track(track) => Some(track.width),
            BoardTrack::Via(_) => None,
        });
        let via = pcb.tracks.iter().find_map(|track| match track {
            BoardTrack::Via(via) => Some(via.padstack.copper_layer(F_CU).shape.size.x),
            BoardTrack::Track(_) => None,
        });
        (widths.collect(), via.unwrap())
    }

    fn step(engine: &mut Engine, what: &str, direction: &str) -> Result<(), String> {
        let ids: Vec<String> = engine.design().pcb().tracks.iter().map(|track| track.uuid().to_string()).collect();
        engine.apply_batch(&[call("board.step_sizes", json!({ "selection": ids, "what": what, "direction": direction }))]).map(|_| ()).map_err(|failure| failure.error.to_string())
    }

    #[test]
    fn the_selected_tracks_and_vias_step_through_the_size_lists_in_one_undo_step() {
        let mut engine = board_with_project("step-sizes", TRACKS);
        engine
            .apply_batch(&[call("predefined_sizes.set", json!({ "track_widths": [300_000, 500_000], "via_dimensions": [{ "diameter": 1_000_000, "drill": 500_000 }] }))])
            .unwrap();
        let before = sizes(&engine);
        assert_eq!(before, (vec![250_000, 400_000], 800_000));
        step(&mut engine, "track_width", "up").unwrap();
        assert_eq!(sizes(&engine).0, vec![300_000, 500_000], "each track takes the first larger entry");
        step(&mut engine, "track_width", "up").unwrap();
        assert_eq!(sizes(&engine).0, vec![500_000, 500_000], "a track at the end of the list stays");
        step(&mut engine, "track_width", "down").unwrap();
        assert_eq!(sizes(&engine).0, vec![300_000, 300_000]);
        step(&mut engine, "via_size", "up").unwrap();
        assert_eq!(sizes(&engine).1, 1_000_000);
        step(&mut engine, "via_size", "down").unwrap();
        assert_eq!(sizes(&engine).1, 600_000, "entry 0 is the default net class");
        engine.undo().unwrap();
        assert_eq!(sizes(&engine).1, 1_000_000, "one undo step for each press");
        let refused = step(&mut engine, "track_width", "up");
        assert!(refused.is_ok());
        let none: Value = json!({ "selection": ["dddddddd-0000-4000-8000-0000000003ff"], "what": "track_width", "direction": "up" });
        assert!(engine.apply_batch(&[call("board.step_sizes", none)]).is_err(), "an item that is not a track is refused");
    }
}

