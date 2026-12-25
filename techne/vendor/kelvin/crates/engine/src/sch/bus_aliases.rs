// Port of KiCad 10.0.8 eeschema/schematic.cpp (AddBusAlias, loadBusAliasesFromProject, updateProjectBusAliases)
// and eeschema/connection_graph.cpp (the bus alias cache of buildItemSubGraphs).

use std::collections::{BTreeMap, HashMap};

use super::items::BusAlias;

pub fn add_bus_alias(aliases: &mut Vec<BusAlias>, alias: BusAlias) {
    if !aliases.contains(&alias) {
        aliases.push(alias);
    }
}

pub fn load_bus_aliases_from_project(project: &BTreeMap<String, Vec<String>>) -> Vec<BusAlias> {
    project.iter().map(|(name, members)| BusAlias { name: name.clone(), members: members.clone() }).collect()
}

pub fn schematic_bus_aliases(project: &BTreeMap<String, Vec<String>>, loaded: Vec<BusAlias>) -> Vec<BusAlias> {
    let mut aliases = load_bus_aliases_from_project(project);
    for alias in loaded {
        add_bus_alias(&mut aliases, alias);
    }
    aliases
}

pub fn project_bus_aliases(aliases: &[BusAlias]) -> BTreeMap<String, Vec<String>> {
    let mut project = BTreeMap::new();
    for alias in aliases {
        project.entry(alias.name.clone()).or_insert_with(|| alias.members.clone());
    }
    project
}

pub fn bus_alias_cache(aliases: &[BusAlias]) -> HashMap<String, Vec<String>> {
    aliases.iter().map(|alias| (alias.name.clone(), alias.members.clone())).collect()
}
