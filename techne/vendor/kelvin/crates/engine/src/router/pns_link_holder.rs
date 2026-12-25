// Port of KiCad 10.0.8 pcbnew/router/pns_link_holder.h.

use super::pns_item::ItemId;

pub trait LinkHolder {
    fn links(&self) -> &Vec<ItemId>;

    fn links_mut(&mut self) -> &mut Vec<ItemId>;

    fn link(&mut self, link: ItemId) {
        if self.links().contains(&link) {
            return;
        }
        self.links_mut().push(link);
    }

    fn unlink(&mut self, link: ItemId) {
        if !self.links().contains(&link) {
            return;
        }
        self.links_mut().retain(|l| *l != link);
    }

    fn is_linked(&self) -> bool {
        !self.links().is_empty()
    }

    fn contains_link(&self, item: ItemId) -> bool {
        self.links().contains(&item)
    }

    fn get_link(&self, index: i32) -> ItemId {
        let index = if index < 0 { index + self.links().len() as i32 } else { index };
        self.links()[index as usize]
    }

    fn clear_links(&mut self) {
        self.links_mut().clear();
    }

    fn link_count(&self) -> i32 {
        self.links().len() as i32
    }
}
