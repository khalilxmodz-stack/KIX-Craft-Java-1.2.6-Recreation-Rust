//! Legacy chunk block storage.

use crate::block::BlockId;
use crate::coordinates::{ChunkPos, LocalBlockPos};
use crate::nibble::{NibbleArray, NibbleArrayError};
use crate::{CHUNK_SIZE, WORLD_HEIGHT};
use core::fmt;

/// Number of block entries in one legacy chunk.
pub const CHUNK_VOLUME: usize = CHUNK_SIZE * CHUNK_SIZE * WORLD_HEIGHT;

/// A validation error returned when loading raw chunk bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ChunkDataError {
    pub expected: usize,
    pub actual: usize,
}

impl fmt::Display for ChunkDataError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "invalid chunk data length: expected {} bytes, received {}",
            self.expected, self.actual
        )
    }
}

impl std::error::Error for ChunkDataError {}

/// One 16 x 128 x 16 block region.
///
/// The byte layout follows the target client's legacy chunk array: x is the outer axis,
/// z is the middle axis, and y is the fastest-changing axis. In other words:
/// index = (x * 16 + z) * 128 + y.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Chunk {
    position: ChunkPos,
    blocks: Vec<BlockId>,
    metadata: NibbleArray,
    dirty: bool,
}

impl Chunk {
    #[must_use]
    pub fn new(position: ChunkPos) -> Self {
        Self {
            position,
            blocks: vec![BlockId::AIR; CHUNK_VOLUME],
            metadata: NibbleArray::new_zeroed(),
            dirty: true,
        }
    }

    /// Builds a chunk from the legacy raw block array.
    pub fn from_raw(position: ChunkPos, raw_blocks: &[u8]) -> Result<Self, ChunkDataError> {
        if raw_blocks.len() != CHUNK_VOLUME {
            return Err(ChunkDataError {
                expected: CHUNK_VOLUME,
                actual: raw_blocks.len(),
            });
        }

        let blocks = raw_blocks.iter().copied().map(BlockId::from).collect();

        Ok(Self {
            position,
            blocks,
            metadata: NibbleArray::new_zeroed(),
            dirty: false,
        })
    }

    #[must_use]
    pub const fn position(&self) -> ChunkPos {
        self.position
    }

    #[must_use]
    pub fn get_block(&self, local: LocalBlockPos) -> BlockId {
        self.blocks[Self::index(local)]
    }
    /// Returns the four-bit block metadata value stored in Level.Data.
    #[must_use]
    pub fn get_metadata(&self, local: LocalBlockPos) -> u8 {
        self.metadata.get(local)
    }

    /// Writes block metadata without changing the block ID.
    pub fn set_metadata(&mut self, local: LocalBlockPos, value: u8) -> bool {
        let previous = self.metadata.set(local, value);
        if previous != (value & 0x0F) {
            self.dirty = true;
            true
        } else {
            false
        }
    }

    /// Loads the packed legacy Level.Data array.
    pub fn set_metadata_from_raw(&mut self, raw: &[u8]) -> Result<(), NibbleArrayError> {
        self.metadata = NibbleArray::from_raw(raw)?;
        Ok(())
    }

    /// Returns the packed legacy Level.Data array.
    #[must_use]
    pub fn metadata_bytes(&self) -> &[u8] {
        self.metadata.as_bytes()
    }


    /// Changes one block and returns true when the stored value changed.
    pub fn set_block(&mut self, local: LocalBlockPos, block: BlockId) -> bool {
        let index = Self::index(local);
        if self.blocks[index] == block {
            return false;
        }

        self.blocks[index] = block;
        self.dirty = true;
        true
    }

    /// Returns a copy of the raw legacy byte array in its original storage order.
    #[must_use]
    pub fn to_raw_bytes(&self) -> Vec<u8> {
        self.blocks.iter().copied().map(u8::from).collect()
    }

    #[must_use]
    pub const fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn mark_saved(&mut self) {
        self.dirty = false;
    }

    #[must_use]
    const fn index(local: LocalBlockPos) -> usize {
        (local.x() as usize * CHUNK_SIZE + local.z() as usize) * WORLD_HEIGHT + local.y() as usize
    }
}

#[cfg(test)]
mod tests {
    use super::{Chunk, CHUNK_VOLUME};
    use crate::block::BlockId;
    use crate::coordinates::{ChunkPos, LocalBlockPos};

    #[test]
    fn storage_uses_legacy_y_fastest_order() {
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        let position = LocalBlockPos::new(2, 7, 3).expect("valid local position");

        chunk.set_block(position, BlockId::STONE);

        let raw = chunk.to_raw_bytes();
        let expected_index = (2 * 16 + 3) * 128 + 7;
        assert_eq!(raw[expected_index], BlockId::STONE.raw());
        assert_eq!(raw.len(), CHUNK_VOLUME);
    }

    #[test]
    fn raw_data_round_trips_without_changing_unknown_ids() {
        let mut raw = vec![0; CHUNK_VOLUME];
        raw[17] = 251;
        let chunk = Chunk::from_raw(ChunkPos::new(-3, 4), &raw).expect("valid block array");

        assert_eq!(chunk.to_raw_bytes(), raw);
        assert_eq!(chunk.position(), ChunkPos::new(-3, 4));
        assert!(!chunk.is_dirty());
    }

    #[test]
    fn wrong_raw_length_is_rejected() {
        let error = Chunk::from_raw(ChunkPos::new(0, 0), &[0; 12]).unwrap_err();

        assert_eq!(error.expected, CHUNK_VOLUME);
        assert_eq!(error.actual, 12);
    }    #[test]
    fn block_metadata_round_trips_in_legacy_nibble_order() {
        let mut chunk = Chunk::new(ChunkPos::new(-1, 2));
        let lower = LocalBlockPos::new(4, 70, 9).unwrap();
        let upper = LocalBlockPos::new(4, 71, 9).unwrap();
        chunk.set_metadata(lower, 12);
        chunk.set_metadata(upper, 3);
        let raw = chunk.metadata_bytes().to_vec();
        let mut loaded = Chunk::from_raw(ChunkPos::new(-1, 2), &chunk.to_raw_bytes()).unwrap();
        loaded.set_metadata_from_raw(&raw).unwrap();
        assert_eq!(loaded.get_metadata(lower), 12);
        assert_eq!(loaded.get_metadata(upper), 3);
        assert_eq!(loaded.metadata_bytes(), raw);
    }


}
