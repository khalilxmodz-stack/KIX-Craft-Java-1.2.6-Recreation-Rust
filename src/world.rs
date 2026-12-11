//! Loaded chunk collection and world-coordinate block access.

use std::collections::BTreeMap;

use crate::block::BlockId;
use crate::chunk::Chunk;
use crate::coordinates::{BlockPos, ChunkPos};

/// A lightweight world containing only chunks that have been loaded or generated.
#[derive(Clone, Debug, Default)]
pub struct World {
    chunks: BTreeMap<ChunkPos, Chunk>,
}

impl World {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn loaded_chunk_count(&self) -> usize {
        self.chunks.len()
    }

    #[must_use]
    pub fn get_chunk(&self, position: ChunkPos) -> Option<&Chunk> {
        self.chunks.get(&position)
    }

    pub fn get_chunk_mut(&mut self, position: ChunkPos) -> Option<&mut Chunk> {
        self.chunks.get_mut(&position)
    }

    /// Inserts a chunk and returns the previous chunk at the same position, if any.
    pub fn insert_chunk(&mut self, chunk: Chunk) -> Option<Chunk> {
        self.chunks.insert(chunk.position(), chunk)
    }

    /// Creates an empty chunk only when one is not already loaded.
    pub fn ensure_chunk(&mut self, position: ChunkPos) -> &mut Chunk {
        self.chunks
            .entry(position)
            .or_insert_with(|| Chunk::new(position))
    }

    pub fn remove_chunk(&mut self, position: ChunkPos) -> Option<Chunk> {
        self.chunks.remove(&position)
    }

    /// Reads a block from a loaded chunk. Returns None outside the world height or if the
    /// required chunk is not loaded; it does not generate chunks implicitly.
    #[must_use]
    pub fn get_block(&self, position: BlockPos) -> Option<BlockId> {
        let local = position.local_pos()?;
        let chunk = self.chunks.get(&position.chunk_pos())?;
        Some(chunk.get_block(local))
    }

    /// Changes a block only when its chunk is already loaded.
    pub fn set_block(&mut self, position: BlockPos, block: BlockId) -> Option<BlockId> {
        let local = position.local_pos()?;
        let chunk = self.chunks.get_mut(&position.chunk_pos())?;
        let previous = chunk.get_block(local);
        chunk.set_block(local, block);
        Some(previous)
    }
}

#[cfg(test)]
mod tests {
    use super::World;
    use crate::block::BlockId;
    use crate::coordinates::{BlockPos, ChunkPos};

    #[test]
    fn world_reads_and_writes_across_negative_coordinates() {
        let mut world = World::new();
        world.ensure_chunk(ChunkPos::new(-1, 0));
        let position = BlockPos::new(-1, 64, 0);

        assert_eq!(
            world.set_block(position, BlockId::STONE),
            Some(BlockId::AIR)
        );
        assert_eq!(world.get_block(position), Some(BlockId::STONE));
    }

    #[test]
    fn unloaded_chunks_are_not_generated_by_reads_or_writes() {
        let mut world = World::new();
        let position = BlockPos::new(0, 64, 0);

        assert_eq!(world.get_block(position), None);
        assert_eq!(world.set_block(position, BlockId::STONE), None);
        assert_eq!(world.loaded_chunk_count(), 0);
    }

    #[test]
    fn world_rejects_out_of_height_positions() {
        let mut world = World::new();
        world.ensure_chunk(ChunkPos::new(0, 0));

        assert_eq!(world.get_block(BlockPos::new(0, 128, 0)), None);
    }
}
