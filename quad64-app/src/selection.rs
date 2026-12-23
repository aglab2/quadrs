use quad64_sm64::{ObjectRef, WarpRef};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemRef {
    Object(ObjectRef),
    Warp(WarpRef),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    items: Vec<ItemRef>,
}

impl Selection {
    pub fn items(&self) -> &[ItemRef] {
        &self.items
    }

    pub fn primary(&self) -> Option<ItemRef> {
        self.items.first().copied()
    }

    pub fn contains(&self, item: ItemRef) -> bool {
        self.items.contains(&item)
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn select(&mut self, item: ItemRef) {
        self.items = vec![item];
    }

    pub fn toggle(&mut self, item: ItemRef) {
        match self.items.iter().position(|i| *i == item) {
            Some(i) => {
                self.items.remove(i);
            }
            None => self.items.push(item),
        }
    }

    pub fn click(&mut self, item: ItemRef, extend: bool) {
        if extend {
            self.toggle(item);
        } else {
            self.select(item);
        }
    }

    pub fn objects(&self) -> impl Iterator<Item = ObjectRef> + '_ {
        self.items.iter().filter_map(|i| match i {
            ItemRef::Object(id) => Some(*id),
            ItemRef::Warp(_) => None,
        })
    }

    pub fn warps(&self) -> impl Iterator<Item = WarpRef> + '_ {
        self.items.iter().filter_map(|i| match i {
            ItemRef::Warp(id) => Some(*id),
            ItemRef::Object(_) => None,
        })
    }
}
