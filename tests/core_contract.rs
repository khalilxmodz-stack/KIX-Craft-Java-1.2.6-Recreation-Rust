use kixcraft_core::{BlockId, BlockPos, Chunk, ChunkPos, LocalBlockPos, World, CHUNK_VOLUME};

#[test]
fn new_chunk_is_air_filled_and_has_the_legacy_volume() {
    let chunk = Chunk::new(ChunkPos::new(0, 0));

    assert_eq!(chunk.to_raw_bytes().len(), CHUNK_VOLUME);
    assert!(chunk
        .to_raw_bytes()
        .iter()
        .all(|block_id| *block_id == BlockId::AIR.raw()));
}

#[test]
fn chunk_block_changes_are_visible_through_world_coordinates() {
    let mut world = World::new();
    let chunk_position = ChunkPos::new(1, -1);
    let block_position = BlockPos::new(16, 10, -1);
    let local_position = LocalBlockPos::new(0, 10, 15).expect("valid local position");

    let mut chunk = Chunk::new(chunk_position);
    chunk.set_block(local_position, BlockId::COBBLESTONE);
    world.insert_chunk(chunk);

    assert_eq!(world.get_block(block_position), Some(BlockId::COBBLESTONE));
}
