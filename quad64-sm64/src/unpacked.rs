use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

const MAX_KEPT_BYTES: usize = 256 * 1024 * 1024;

struct Block {
    packed: Vec<u8>,
    data: Arc<Vec<u8>>,
}

#[derive(Default)]
struct Blocks {
    by_range: HashMap<(u32, u32), Block>,
    stored: HashMap<(u32, u32), Arc<Vec<u8>>>,
    bytes: usize,
}

impl Blocks {
    fn make_room(&mut self, bytes: usize) {
        if self.bytes + bytes > MAX_KEPT_BYTES {
            *self = Self::default();
        }
        self.bytes += bytes;
    }
}

/// Unpacked blocks of the ROM, shared by all copies of the banks. A block is only used while its packed bytes are
/// the same, so edits of the ROM need no other care.
#[derive(Clone, Default)]
pub(crate) struct UnpackedBlocks(Arc<Mutex<Blocks>>);

impl UnpackedBlocks {
    pub fn get(&self, range: (u32, u32), packed: &[u8]) -> Option<Arc<Vec<u8>>> {
        let blocks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let block = blocks.by_range.get(&range)?;
        (block.packed == packed).then(|| block.data.clone())
    }

    /// Data that is not packed. It is kept to be the same for all levels that load it.
    pub fn stored(&self, range: (u32, u32), data: &[u8]) -> Arc<Vec<u8>> {
        let mut blocks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = blocks.stored.get(&range)
            && known.as_slice() == data
        {
            return known.clone();
        }
        blocks.make_room(data.len());
        let data = Arc::new(data.to_vec());
        if let Some(old) = blocks.stored.insert(range, data.clone()) {
            blocks.bytes -= old.len();
        }
        data
    }

    pub fn keep(&self, range: (u32, u32), packed: &[u8], data: Arc<Vec<u8>>) {
        let mut blocks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        blocks.make_room(packed.len() + data.len());
        let packed = packed.to_vec();
        if let Some(old) = blocks.by_range.insert(range, Block { packed, data }) {
            blocks.bytes -= old.packed.len() + old.data.len();
        }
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
    fn changed_blocks_are_not_reused() {
        let blocks = UnpackedBlocks::default();
        let data = Arc::new(vec![1, 2, 3]);
        blocks.clone().keep((0, 2), &[7, 8], data.clone());
        assert_eq!(blocks.get((0, 2), &[7, 8]), Some(data));
        assert_eq!(blocks.get((0, 2), &[7, 9]), None);
        assert_eq!(blocks.get((0, 3), &[7, 8]), None);
        let stored = blocks.stored((4, 6), &[7, 8]);
        assert!(Arc::ptr_eq(&stored, &blocks.stored((4, 6), &[7, 8])));
        assert_eq!(*blocks.stored((4, 6), &[7, 9]), [7, 9]);
    }
}
