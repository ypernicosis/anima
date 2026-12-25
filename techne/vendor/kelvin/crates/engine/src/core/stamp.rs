use std::sync::Arc;

use super::Engine;

#[derive(Clone, Debug)]
pub struct Stamp {
    engine: Arc<()>,
    pub(super) revision: u64,
}

impl PartialEq for Stamp {
    fn eq(&self, other: &Stamp) -> bool {
        Arc::ptr_eq(&self.engine, &other.engine) && self.revision == other.revision
    }
}

impl Eq for Stamp {}

impl Engine {
    pub fn stamp(&self) -> Stamp {
        Stamp { engine: self.identity.clone(), revision: self.revision() }
    }
}
