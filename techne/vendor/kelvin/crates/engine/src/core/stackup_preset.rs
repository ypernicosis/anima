use serde_json::{json, Value};

use crate::fab::stackup::{Preset, IDS};

use super::args::{ArgDef, ArgKind, Args};
use super::commands::CommandDef;
use super::commit::Commit;
use super::setup::{FINISH, STACKUP};
use super::CommandError;

pub(super) const APPLY: CommandDef = CommandDef {
    name: "board_stackup.apply_preset",
    effects: &[],
    title: "Apply a board house stackup",
    description: "Sets the board's physical stackup to a published stackup of a board house, in one undo step: the \
                  copper layer count, copper thicknesses, dielectric materials, thicknesses and Dk, the solder mask \
                  where the house publishes it, and the finish where the house offers only one. The board thickness \
                  becomes their sum. A copper layer that still holds board items is not removed.",
    args: &[
        ArgDef::new("preset", ArgKind::Text, "The stackup.").values(&IDS).required(),
        ArgDef::new("impedance_controlled", ArgKind::Bool, "Impedance controlled: loss tangent and epsilon R join the constraints. Unchanged when not given."),
    ],
    kicad_actions: &[],
    run: apply,
};

fn apply(commit: &mut Commit, args: &Args) -> Result<(), CommandError> {
    let id = args.text("preset");
    let preset = Preset::find(id).ok_or_else(|| CommandError::argument("preset", format!("no stackup preset is named {id:?}")))?;
    if commit.design().board.is_none() {
        return Err(CommandError::Refused("the project has no board".to_string()));
    }
    let mut stackup = preset.stackup_arguments();
    if let Some(controlled) = args.opt_bool("impedance_controlled") {
        stackup["impedance_controlled"] = Value::Bool(controlled);
    }
    (STACKUP.run)(commit, &Args::parse(STACKUP.args, &stackup)?)?;
    if let Some(finish) = preset.finish {
        (FINISH.run)(commit, &Args::parse(FINISH.args, &json!({ "finish": finish }))?)?;
    }
    commit.output(json!({
        "preset": preset.id,
        "name": preset.name,
        "copper_layers": preset.copper.len(),
        "board_thickness": preset.thickness(),
        "source": preset.source,
    }));
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::pcb::board_stackup::board_stackup;

    use super::super::pcb_tests::{board, call};
    use super::super::DocId;

    #[test]
    fn a_preset_sets_layers_materials_and_thickness_in_one_undo_step() {
        let mut engine = board("preset", "");
        let before = engine.design().render(DocId::Board);
        engine.apply_batch(&[call("board_stackup.apply_preset", json!({ "preset": "oshpark-4" }))]).unwrap();
        let pcb = engine.design().pcb();
        let stackup = board_stackup(pcb);
        assert_eq!((pcb.copper_layer_count, pcb.design.board_thickness, stackup.finish_type.as_str()), (4, 1_542_200, "ENIG"));
        let dielectrics: Vec<_> = stackup.items.iter().filter(|item| item.type_name == "prepreg" || item.type_name == "core").map(|item| (item.type_name.as_str(), item.sublayers[0].thickness, item.sublayers[0].epsilon_r)).collect();
        assert_eq!(dielectrics, [("prepreg", 199_900, 3.61), ("core", 990_600, 3.61), ("prepreg", 199_900, 3.61)]);
        engine.undo().unwrap();
        assert_eq!(engine.design().render(DocId::Board), before);
    }
}
