use std::collections::HashMap;
use std::sync::Arc;

use rayon::prelude::*;

use crate::kiid::Kiid;
use crate::pcb::board::Board;
use crate::pcb::drc::geometry::Courtyard;
use crate::pcb::footprint::Footprint;
use crate::pcb::shared::Shared;

pub struct CourtyardFacts {
    max_error: i32,
    held: Vec<(Shared<Footprint>, Arc<Courtyard>)>,
    pub rebuilt: usize,
}

impl CourtyardFacts {
    pub fn build(board: &Board, max_error: i32) -> CourtyardFacts {
        let held: Vec<_> = board.footprints.par_iter().map(|footprint| (footprint.clone(), Arc::new(Courtyard::build(footprint, max_error)))).collect();
        CourtyardFacts { max_error, rebuilt: held.len(), held }
    }

    pub fn patched(&self, board: &Board, max_error: i32) -> CourtyardFacts {
        if max_error != self.max_error {
            return CourtyardFacts::build(board, max_error);
        }
        let by_uuid: HashMap<Kiid, usize> = if self.same_order(board) { HashMap::new() } else { self.held.iter().enumerate().rev().map(|(at, (footprint, _))| (footprint.uuid, at)).collect() };
        let aligned = by_uuid.is_empty();
        let held: Vec<(Shared<Footprint>, Option<Arc<Courtyard>>)> = board
            .footprints
            .par_iter()
            .enumerate()
            .map(|(at, footprint)| {
                let was = if aligned { self.held.get(at) } else { by_uuid.get(&footprint.uuid).map(|&was| &self.held[was]) };
                let kept = was.filter(|(held, _)| Shared::ptr_eq(held, footprint)).map(|(_, courtyard)| courtyard.clone());
                (footprint.clone(), kept)
            })
            .collect();
        let rebuilt = held.iter().filter(|(_, kept)| kept.is_none()).count();
        let held = held.into_par_iter().map(|(footprint, kept)| match kept {
            Some(courtyard) => (footprint, courtyard),
            None => {
                let courtyard = Arc::new(Courtyard::build(&footprint, max_error));
                (footprint, courtyard)
            }
        });
        CourtyardFacts { max_error, rebuilt, held: held.collect() }
    }

    fn same_order(&self, board: &Board) -> bool {
        self.held.len() == board.footprints.len() && self.held.iter().zip(&board.footprints).all(|((held, _), footprint)| held.uuid == footprint.uuid)
    }

    pub fn courtyards(&self) -> impl ExactSizeIterator<Item = &Arc<Courtyard>> {
        self.held.iter().map(|(_, courtyard)| courtyard)
    }

    pub fn max_error(&self) -> i32 {
        self.max_error
    }
}

impl std::fmt::Debug for CourtyardFacts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CourtyardFacts").field("entries", &self.held.len()).finish()
    }
}
