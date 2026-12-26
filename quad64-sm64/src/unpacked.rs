use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError, Weak};

const MAX_KEPT_BYTES: usize = 24 * 1024 * 1024;

struct Block {
    data: Arc<Vec<u8>>,
    last_use: u64,
}

#[derive(Default)]
struct Blocks {
    by_range: HashMap<(u32, u32), Block>,
    stored: HashMap<(u32, u32), Weak<Vec<u8>>>,
    bytes: usize,
    uses: u64,
}

impl Blocks {
    fn make_room(&mut self, bytes: usize) {
        while self.bytes + bytes > MAX_KEPT_BYTES {
            let oldest = self.by_range.iter().min_by_key(|(_, b)| b.last_use);
            let Some(range) = oldest.map(|(range, _)| *range) else {
                return;
            };
            self.remove(range);
        }
    }

    fn remove(&mut self, range: (u32, u32)) {
        if let Some(block) = self.by_range.remove(&range) {
            self.bytes -= block.data.len();
        }
    }

    fn next_use(&mut self) -> u64 {
        self.uses += 1;
        self.uses
    }
}

/// Unpacked blocks of one ROM, shared by all copies of the banks. Packed blocks are read-only, so they stay valid.
/// Whatever can be edited has to go through `stored`.
#[derive(Clone, Default)]
pub(crate) struct UnpackedBlocks(Arc<Mutex<Blocks>>);

impl UnpackedBlocks {
    pub fn get(&self, range: (u32, u32)) -> Option<Arc<Vec<u8>>> {
        let mut blocks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let last_use = blocks.next_use();
        let block = blocks.by_range.get_mut(&range)?;
        block.last_use = last_use;
        Some(block.data.clone())
    }

    /// Data that is not packed. It is the same for all levels that load it while one of them is in use.
    pub fn stored(&self, range: (u32, u32), data: &[u8]) -> Arc<Vec<u8>> {
        let mut blocks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = blocks.stored.get(&range).and_then(Weak::upgrade)
            && known.as_slice() == data
        {
            return known;
        }
        blocks.stored.retain(|_, known| known.strong_count() > 0);
        let data = Arc::new(data.to_vec());
        blocks.stored.insert(range, Arc::downgrade(&data));
        data
    }

    pub fn keep(&self, range: (u32, u32), data: Arc<Vec<u8>>) {
        let mut blocks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        blocks.remove(range);
        blocks.make_room(data.len());
        blocks.bytes += data.len();
        let last_use = blocks.next_use();
        blocks.by_range.insert(range, Block { data, last_use });
    }
}

impl fmt::Debug for UnpackedBlocks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("UnpackedBlocks")
    }
}

impl PartialEq for UnpackedBlocks {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for UnpackedBlocks {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_are_reused_and_changed_data_is_not() {
        let blocks = UnpackedBlocks::default();
        let data = Arc::new(vec![1, 2, 3]);
        blocks.clone().keep((0, 2), data.clone());
        assert_eq!(blocks.get((0, 2)), Some(data));
        assert_eq!(blocks.get((0, 3)), None);
        let stored = blocks.stored((4, 6), &[7, 8]);
        assert!(Arc::ptr_eq(&stored, &blocks.stored((4, 6), &[7, 8])));
        assert_eq!(*blocks.stored((4, 6), &[7, 9]), [7, 9]);
    }

    #[test]
    fn least_recently_used_blocks_make_room() {
        let blocks = UnpackedBlocks::default();
        let data = Arc::new(vec![0; MAX_KEPT_BYTES * 2 / 5]);
        for start in 0..2 {
            blocks.keep((start, 9), data.clone());
        }
        assert!(blocks.get((0, 9)).is_some());
        blocks.keep((2, 9), data.clone());
        let is_kept = [0, 1, 2].map(|start| blocks.get((start, 9)).is_some());
        assert_eq!(is_kept, [true, false, true]);
    }
}
