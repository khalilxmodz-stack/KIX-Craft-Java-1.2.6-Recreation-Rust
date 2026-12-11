//! Loaded chunk collection, world-coordinate access, and render visibility queries.

use std::collections::BTreeMap;

use crate::block::BlockId;
use crate::camera::{Aabb, Frustum};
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

    pub fn chunk_positions(&self) -> impl Iterator<Item = ChunkPos> + '_ {
        self.chunks.keys().copied()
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
    /// Reads the metadata nibble for a block from a loaded chunk.
    #[must_use]
    pub fn get_metadata(&self, position: BlockPos) -> Option<u8> {
        let local = position.local_pos()?;
        let chunk = self.chunks.get(&position.chunk_pos())?;
        Some(chunk.get_metadata(local))
    }

    /// Writes block metadata only when the owning chunk is already loaded.
    pub fn set_metadata(&mut self, position: BlockPos, value: u8) -> Option<u8> {
        let local = position.local_pos()?;
        let chunk = self.chunks.get_mut(&position.chunk_pos())?;
        let previous = chunk.get_metadata(local);
        chunk.set_metadata(local, value);
        Some(previous)
    }


    /// Changes a block only when its chunk is already loaded.
    pub fn set_block(&mut self, position: BlockPos, block: BlockId) -> Option<BlockId> {
        let local = position.local_pos()?;
        let chunk = self.chunks.get_mut(&position.chunk_pos())?;
        let previous = chunk.get_block(local);
        chunk.set_block(local, block);
        Some(previous)
    }

    /// Returns loaded chunks whose world-space bounds intersect a camera frustum.
    ///
    /// This only filters already-loaded chunks; it never creates or loads world data.
    pub fn visible_chunk_positions(&self, frustum: &Frustum) -> Vec<ChunkPos> {
        self.chunks
            .keys()
            .filter_map(|position| {
                frustum
                    .intersects_aabb(Aabb::for_chunk(*position))
                    .then_some(*position)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::World;
    use crate::block::BlockId;
    use crate::camera::{Camera, Vec3};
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

    #[test]
    fn visibility_query_returns_only_loaded_chunks_in_the_camera_frustum() {
        let mut world = World::new();
        world.ensure_chunk(ChunkPos::new(0, -2));
        world.ensure_chunk(ChunkPos::new(0, 1));
        world.ensure_chunk(ChunkPos::new(20, -2));

        let camera = Camera::new(
            Vec3::new(8.0, 64.0, 8.0),
            Vec3::new(8.0, 64.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            core::f32::consts::FRAC_PI_2,
            1.0,
            0.1,
            128.0,
        )
        .expect("valid camera");

        let visible = world.visible_chunk_positions(&camera.frustum());

        assert_eq!(visible, vec![ChunkPos::new(0, -2)]);
        assert_eq!(world.loaded_chunk_count(), 3);
    }
}
