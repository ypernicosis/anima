// Port of KiCad 10.0.8 pcbnew/netlist_reader/legacy_netlist_reader.cpp.

use crate::sch::common::KiidPath;

use super::super::footprint::LibId;
use super::{Component, ComponentNet, Netlist, NetlistError};

fn words(line: &str) -> impl Iterator<Item = &str> {
    line.split([' ', '(', ')', '\t', '\n']).filter(|word| !word.is_empty())
}

fn str_purge(line: &str) -> &str {
    line.trim_matches([' ', '\t', '\n', '\r'])
}

fn truncated(text: &str, size: usize) -> String {
    let bytes = text.as_bytes();
    String::from_utf8_lossy(&bytes[..bytes.len().min(size - 1)]).into_owned()
}

pub fn load_netlist(text: &str) -> Result<Netlist, NetlistError> {
    let mut netlist = Netlist::default();
    let mut lines = text.split_inclusive('\n');
    let mut state = 0;
    let mut is_comment = false;
    let mut component: Option<usize> = None;
    while let Some(raw) = lines.next() {
        let mut line = str_purge(raw);
        if is_comment {
            match line.find('}') {
                Some(at) => line = &line[at..],
                None => continue,
            }
            is_comment = false;
        }
        if line.starts_with('{') {
            is_comment = true;
            if state == 0 && line.len() >= 20 && line[..20].eq_ignore_ascii_case("{ Allowed footprints") {
                load_footprint_filters(&mut lines, &mut netlist)?;
                continue;
            }
            match line.find('}') {
                Some(at) => line = &line[at..],
                None => continue,
            }
        }
        if line.starts_with('(') {
            state += 1;
        }
        if line.starts_with(')') {
            state -= 1;
        }
        if state == 2 {
            netlist.components.push(load_component(line)?);
            component = Some(netlist.components.len() - 1);
            continue;
        }
        if state >= 3 {
            let index = component.ok_or_else(|| NetlistError("Cannot parse pin name in symbol net section of netlist.".to_string()))?;
            load_net(line, &mut netlist.components[index])?;
            state -= 1;
        }
    }
    Ok(netlist)
}

fn load_component(text: &str) -> Result<Component, NetlistError> {
    let line = truncated(text, 1024);
    let mut words = words(&line);
    let error = |what: &str| NetlistError(format!("Cannot parse {what} in symbol section of netlist."));
    let path = KiidPath::parse(words.next().ok_or_else(|| error("time stamp"))?);
    let mut footprint_name = words.next().ok_or_else(|| error("footprint name"))?.to_string();
    if footprint_name == "$noname" {
        footprint_name.clear();
    }
    let reference = words.next().ok_or_else(|| error("reference designator"))?.to_string();
    let value = words.next().ok_or_else(|| error("value"))?.to_string();
    let name = match words.next() {
        Some(word) => {
            let after = word.find('=').map_or("", |at| &word[at + 1..]);
            after.rfind('}').map_or("", |at| &after[..at]).to_string()
        }
        None => String::new(),
    };
    let fpid = LibId { library: String::new(), item: footprint_name };
    let mut component = Component::new(fpid, reference, value, path, Vec::new());
    component.name = name;
    Ok(component)
}

fn load_net(text: &str, component: &mut Component) -> Result<(), NetlistError> {
    let line = truncated(text, 256);
    let mut words = words(&line);
    let error = |what: &str| NetlistError(format!("Cannot parse {what} in symbol net section of netlist."));
    let pin_name = words.next().ok_or_else(|| error("pin name"))?.to_string();
    let mut net_name = words.next().ok_or_else(|| error("net name"))?.to_string();
    if net_name.starts_with('?') {
        net_name.clear();
    }
    component.nets.push(ComponentNet { pin_name, net_name, pin_function: String::new(), pin_type: String::new() });
    Ok(())
}

fn load_footprint_filters<'a>(lines: &mut impl Iterator<Item = &'a str>, netlist: &mut Netlist) -> Result<(), NetlistError> {
    let starts = |line: &str, prefix: &str| line.len() >= prefix.len() && line.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes());
    let mut filters: Vec<String> = Vec::new();
    let mut component: Option<usize> = None;
    for line in lines {
        if starts(line, "$endlist") {
            if let Some(index) = component.take() {
                netlist.components[index].footprint_filters = std::mem::take(&mut filters);
            }
            filters.clear();
            continue;
        }
        if starts(line, "$end") {
            return Ok(());
        }
        if starts(line, "$component") {
            let reference = line.get(11..).unwrap_or_default().trim();
            component = Some(netlist.component_index_by_reference(reference).ok_or_else(|| {
                NetlistError(format!("Cannot find symbol {reference} in footprint filter section of netlist."))
            })?);
        } else {
            filters.push(line.get(1..).unwrap_or_default().trim().to_string());
        }
    }
    Ok(())
}
