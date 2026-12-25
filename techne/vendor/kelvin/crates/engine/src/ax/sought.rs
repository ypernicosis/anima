use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use crate::core::{BoardItems, board_item_map};
use crate::kiid::Kiid;
use crate::pcb::board::Board;
use crate::pcb::expr::item::{ItemId, each_item};

pub struct Sought {
    board: Arc<Board>,
    map: OnceLock<Arc<BoardItems>>,
    primed: Mutex<HashMap<Kiid, Vec<ItemId>>>,
}

impl Sought {
    pub fn new(board: Arc<Board>) -> Sought {
        Sought { board, map: OnceLock::new(), primed: Mutex::new(HashMap::new()) }
    }

    pub fn with_map(board: Arc<Board>, items: Arc<BoardItems>) -> Sought {
        let sought = Sought::new(board);
        let _ = sought.map.set(items);
        sought
    }

    pub fn prime(&self, wanted: &[Kiid]) {
        if wanted.is_empty() || self.map.get().is_some() {
            return;
        }
        let mut found: HashMap<Kiid, Vec<ItemId>> = wanted.iter().map(|&uuid| (uuid, Vec::new())).collect();
        each_item(&self.board, &mut |item| {
            if let Some(items) = found.get_mut(&item.uuid(&self.board)) {
                items.push(item);
            }
        });
        self.primed.lock().unwrap_or_else(PoisonError::into_inner).extend(found);
    }

    pub fn net_of(&self, uuid: &Kiid, board: &Board) -> Option<i32> {
        self.sharing_or_first(uuid).1?.net(board)
    }

    pub fn sharing_or_first(&self, uuid: &Kiid) -> (Vec<ItemId>, Option<ItemId>) {
        if let Some(map) = self.map.get() {
            return (map.sharing(uuid).to_vec(), map.get(uuid).copied());
        }
        let primed = self.primed.lock().unwrap_or_else(PoisonError::into_inner).get(uuid).cloned();
        match primed {
            Some(matches) => {
                let first = matches.first().copied();
                if matches.len() > 1 { (matches, first) } else { (Vec::new(), first) }
            }
            None => {
                let map = self.map.get_or_init(|| Arc::new(board_item_map(&self.board)));
                (map.sharing(uuid).to_vec(), map.get(uuid).copied())
            }
        }
    }
}
