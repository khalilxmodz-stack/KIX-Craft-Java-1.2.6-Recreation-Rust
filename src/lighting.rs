//! Alpha-style block and sky light propagation over loaded chunks.

use std::collections::{BTreeMap, VecDeque};

use crate::coordinates::{BlockPos, ChunkPos};
use crate::nibble::NibbleArray;
use crate::world::World;
use crate::{CHUNK_SIZE, WORLD_HEIGHT};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LightChannel {
    Sky,
    Block,
}

#[derive(Clone, Copy, Debug)]
struct LightNode {
    position: BlockPos,
    channel: LightChannel,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChunkLighting {
    pub sky: NibbleArray,
    pub block: NibbleArray,
}

impl Default for ChunkLighting {
    fn default() -> Self {
        Self {
            sky: NibbleArray::new_zeroed(),
            block: NibbleArray::new_zeroed(),
        }
    }
}

impl ChunkLighting {
    #[must_use]
    pub fn sky_at(&self, position: crate::coordinates::LocalBlockPos) -> u8 {
        self.sky.get(position)
    }

    #[must_use]
    pub fn block_at(&self, position: crate::coordinates::LocalBlockPos) -> u8 {
        self.block.get(position)
    }
}

pub type LightingMap = BTreeMap<ChunkPos, ChunkLighting>;

/// Computes direct skylight, block-light sources, and six-neighbour attenuation.
///
/// Only loaded chunks take part. Light therefore crosses every loaded chunk boundary but does
/// not implicitly generate missing chunks. Call again after block edits or chunk streaming.
#[must_use]
pub fn propagate_lighting(world: &World) -> LightingMap {
    let mut result = BTreeMap::new();
    for position in world.chunk_positions() {
        result.insert(position, ChunkLighting::default());
    }

    let mut queue = VecDeque::new();

    for chunk_position in world.chunk_positions() {
        let Some(chunk) = world.get_chunk(chunk_position) else {
            continue;
        };
        let Some(lighting) = result.get_mut(&chunk_position) else {
            continue;
        };

        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                let mut sky = 15_u8;
                for y in (0..WORLD_HEIGHT).rev() {
                    let local = crate::coordinates::LocalBlockPos::new(x as u8, y as u8, z as u8)
                        .expect("sky column coordinates are valid");
                    let block = chunk.get_block(local);
                    let opacity = block.light_opacity();
                    sky = if opacity >= sky { 0 } else { sky - opacity };
                    if sky > 0 {
                        lighting.sky.set(local, sky);
                        queue.push_back(LightNode {
                            position: BlockPos::new(
                                chunk_position.x.saturating_mul(16) + x as i32,
                                y as i32,
                                chunk_position.z.saturating_mul(16) + z as i32,
                            ),
                            channel: LightChannel::Sky,
                        });
                    }

                    let emission = block.light_emission();
                    if emission > 0 {
                        lighting.block.set(local, emission);
                        queue.push_back(LightNode {
                            position: BlockPos::new(
                                chunk_position.x.saturating_mul(16) + x as i32,
                                y as i32,
                                chunk_position.z.saturating_mul(16) + z as i32,
                            ),
                            channel: LightChannel::Block,
                        });
                    }
                }
            }
        }
    }

    while let Some(node) = queue.pop_front() {
        let Some(source_level) = read_light(&result, node.position, node.channel) else {
            continue;
        };
        if source_level <= 1 {
            continue;
        }

        for [dx, dy, dz] in [
            [1, 0, 0],
            [-1, 0, 0],
            [0, 1, 0],
            [0, -1, 0],
            [0, 0, 1],
            [0, 0, -1],
        ] {
            let neighbour = BlockPos::new(
                node.position.x.saturating_add(dx),
                node.position.y.saturating_add(dy),
                node.position.z.saturating_add(dz),
            );
            if !(0..WORLD_HEIGHT as i32).contains(&neighbour.y) {
                continue;
            }
            let Some(block) = world.get_block(neighbour) else {
                continue;
            };
            let attenuation = block.light_opacity().max(1);
            let next_level = source_level.saturating_sub(attenuation);
            if next_level == 0 {
                continue;
            }

            let chunk_position = neighbour.chunk_pos();
            let Some(local) = neighbour.local_pos() else {
                continue;
            };
            let Some(lighting) = result.get_mut(&chunk_position) else {
                continue;
            };
            let target = match node.channel {
                LightChannel::Sky => &mut lighting.sky,
                LightChannel::Block => &mut lighting.block,
            };
            if next_level > target.get(local) {
                target.set(local, next_level);
                queue.push_back(LightNode {
                    position: neighbour,
                    channel: node.channel,
                });
            }
        }
    }

    result
}

fn read_light(lighting: &LightingMap, position: BlockPos, channel: LightChannel) -> Option<u8> {
    let local = position.local_pos()?;
    let chunk = lighting.get(&position.chunk_pos())?;
    Some(match channel {
        LightChannel::Sky => chunk.sky.get(local),
        LightChannel::Block => chunk.block.get(local),
    })
}

#[cfg(test)]
mod tests {
    use super::propagate_lighting;
    use crate::block::BlockId;
    use crate::chunk::Chunk;
    use crate::coordinates::{BlockPos, ChunkPos, LocalBlockPos};
    use crate::world::World;

    #[test]
    fn block_light_propagates_across_a_loaded_chunk_boundary() {
        let mut world = World::new();
        world.insert_chunk(Chunk::new(ChunkPos::new(0, 0)));
        world.insert_chunk(Chunk::new(ChunkPos::new(1, 0)));
        world.set_block(BlockPos::new(15, 48, 8), BlockId::TORCH);

        let lights = propagate_lighting(&world);
        let neighbour = LocalBlockPos::new(0, 48, 8).unwrap();
        assert_eq!(lights[&ChunkPos::new(1, 0)].block.get(neighbour), 13);
    }

    #[test]
    fn opaque_blocks_stop_light_and_water_attenuates_it() {
        let mut world = World::new();
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        chunk.set_block(LocalBlockPos::new(8, 32, 8).unwrap(), BlockId::WATER_STILL);
        chunk.set_block(LocalBlockPos::new(8, 33, 8).unwrap(), BlockId::STONE);
        chunk.set_block(LocalBlockPos::new(7, 32, 8).unwrap(), BlockId::TORCH);
        world.insert_chunk(chunk);

        let lights = propagate_lighting(&world);
        let data = &lights[&ChunkPos::new(0, 0)];
        assert_eq!(data.sky.get(LocalBlockPos::new(8, 32, 8).unwrap()), 12);
        assert_eq!(data.block.get(LocalBlockPos::new(8, 32, 8).unwrap()), 11);
        assert_eq!(data.block.get(LocalBlockPos::new(8, 33, 8).unwrap()), 0);
    }

    #[test]
    fn unloaded_chunks_do_not_receive_or_create_light_data() {
        let mut world = World::new();
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        chunk.set_block(LocalBlockPos::new(15, 40, 8).unwrap(), BlockId::TORCH);
        world.insert_chunk(chunk);
        let lights = propagate_lighting(&world);

        assert_eq!(lights.len(), 1);
        assert!(!lights.contains_key(&ChunkPos::new(1, 0)));
    }
    #[test]
    fn water_reduces_direct_sky_light_by_three() {
        let mut world = World::new();
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        let water = LocalBlockPos::new(8, 100, 8).unwrap();
        chunk.set_block(water, BlockId::WATER_STILL);
        world.insert_chunk(chunk);

        let lights = propagate_lighting(&world);
        assert_eq!(lights[&ChunkPos::new(0, 0)].sky.get(water), 12);
    }
}
