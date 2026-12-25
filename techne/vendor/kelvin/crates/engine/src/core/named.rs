use serde_json::Value;

use crate::kiid::Kiid;

use super::{ArgKind, Call, find_command, pcb_swap_nets};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Named {
    pub ids: Vec<Kiid>,
    pub renets_connected: bool,
}

impl Named {
    pub fn of(calls: &[Call]) -> Named {
        let renets_connected = calls.iter().any(|call| pcb_swap_nets::RENETS_CONNECTED.contains(&call.command.as_str()));
        Named { ids: call_ids(calls), renets_connected }
    }

    pub(super) fn join(&mut self, other: Named) {
        self.ids.extend(other.ids);
        self.renets_connected |= other.renets_connected;
    }
}

fn call_ids(calls: &[Call]) -> Vec<Kiid> {
    let mut ids = Vec::new();
    for call in calls {
        let Some(def) = find_command(&call.command) else { continue };
        for arg in def.args.iter().filter(|arg| matches!(arg.kind, ArgKind::Id | ArgKind::Ids)) {
            match call.args.get(arg.name) {
                Some(Value::String(text)) => ids.extend(Kiid::parse(text)),
                Some(Value::Array(list)) => ids.extend(list.iter().filter_map(Value::as_str).filter_map(Kiid::parse)),
                _ => {}
            }
        }
    }
    ids
}
