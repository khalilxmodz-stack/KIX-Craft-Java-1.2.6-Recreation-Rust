//! Deterministic, seed-based terrain generation for an explorable block world.
//!
//! This first generator intentionally uses lightweight value noise and legacy block IDs.
//! It is not intended to be bit-for-bit identical to the original Alpha terrain generator yet.

use crate::block::BlockId;
use crate::chunk::Chunk;
use crate::coordinates::{ChunkPos, LocalBlockPos};
use crate::world::World;
use crate::{CHUNK_SIZE, WORLD_HEIGHT};

const SEA_LEVEL: i32 = 34;
const MIN_HEIGHT: i32 = 16;
const MAX_HEIGHT: i32 = 68;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WorldGenerator {
    seed: i64,
}

impl WorldGenerator {
    #[must_use]
    pub const fn new(seed: i64) -> Self {
        Self { seed }
    }

    #[must_use]
    pub const fn seed(self) -> i64 {
        self.seed
    }

    /// Generates one complete 16 x 128 x 16 chunk using absolute world coordinates.
    ///
    /// Adjacent chunks sample the same height function at their shared borders, so terrain
    /// heights remain continuous regardless of generation order.
    #[must_use]
    pub fn generate_chunk(self, position: ChunkPos) -> Chunk {
        let mut chunk = Chunk::new(position);
        let origin_x = i64::from(position.x) * CHUNK_SIZE as i64;
        let origin_z = i64::from(position.z) * CHUNK_SIZE as i64;

        for local_x in 0..CHUNK_SIZE {
            for local_z in 0..CHUNK_SIZE {
                let world_x = origin_x + local_x as i64;
                let world_z = origin_z + local_z as i64;
                let height = self.terrain_height(world_x, world_z);
                let beach = height <= SEA_LEVEL + 2;

                for y in 0..=height {
                    let block = if y == 0 {
                        BlockId::BEDROCK
                    } else if y == height {
                        if beach {
                            BlockId::SAND
                        } else {
                            BlockId::GRASS
                        }
                    } else if y >= height - 3 {
                        if beach {
                            BlockId::SAND
                        } else {
                            BlockId::DIRT
                        }
                    } else {
                        BlockId::STONE
                    };

                    let local = LocalBlockPos::new(local_x as u8, y as u8, local_z as u8)
                        .expect("generated block coordinates are in range");
                    chunk.set_block(local, block);
                }
            }
        }

        self.add_trees(&mut chunk, position);
        chunk.mark_saved();
        chunk
    }

    /// Generates a square chunk area centered at the requested chunk coordinate.
    #[must_use]
    pub fn generate_area(self, center: ChunkPos, radius: i32) -> World {
        let radius = radius.clamp(0, 8);
        let mut world = World::new();
        let min_x = center.x.saturating_sub(radius);
        let max_x = center.x.saturating_add(radius);
        let min_z = center.z.saturating_sub(radius);
        let max_z = center.z.saturating_add(radius);

        for chunk_x in min_x..=max_x {
            for chunk_z in min_z..=max_z {
                world.insert_chunk(self.generate_chunk(ChunkPos::new(chunk_x, chunk_z)));
            }
        }

        world
    }

    /// Returns the deterministic surface height at an absolute block coordinate.
    #[must_use]
    pub fn terrain_height(self, world_x: i64, world_z: i64) -> i32 {
        let broad = value_noise(self.seed, world_x, world_z, 96) * 13.0;
        let hills = value_noise(self.seed ^ 0x2D35_8D11, world_x, world_z, 38) * 7.0;
        let detail = value_noise(self.seed ^ 0x71A4_9C53, world_x, world_z, 17) * 2.5;
        (36.0 + broad + hills + detail)
            .round()
            .clamp(MIN_HEIGHT as f64, MAX_HEIGHT as f64) as i32
    }

    fn add_trees(self, chunk: &mut Chunk, position: ChunkPos) {
        let origin_x = i64::from(position.x) * CHUNK_SIZE as i64;
        let origin_z = i64::from(position.z) * CHUNK_SIZE as i64;
        let min_x = origin_x - 2;
        let max_x = origin_x + CHUNK_SIZE as i64 + 1;
        let min_z = origin_z - 2;
        let max_z = origin_z + CHUNK_SIZE as i64 + 1;

        // The two-block margin lets a tree canopy cross chunk seams without disappearing.
        for tree_x in min_x..=max_x {
            for tree_z in min_z..=max_z {
                if hash(self.seed ^ 0x5452_4545, tree_x, tree_z) % 173 != 0 {
                    continue;
                }

                let ground = self.terrain_height(tree_x, tree_z);
                if ground <= SEA_LEVEL + 3 || ground + 6 >= WORLD_HEIGHT as i32 {
                    continue;
                }

                let height = 4 + (hash(self.seed ^ 0x4C45_4146, tree_x, tree_z) % 2) as i32;
                for offset in 1..=height {
                    self.set_if_inside(
                        chunk,
                        origin_x,
                        origin_z,
                        tree_x,
                        ground + offset,
                        tree_z,
                        BlockId::LOG,
                    );
                }

                let crown_y = ground + height;
                for dy in -1..=2 {
                    let radius: i64 = if dy == 2 { 1 } else { 2 };
                    for dx in -radius..=radius {
                        for dz in -radius..=radius {
                            if dx.abs() + dz.abs() > radius + 1 {
                                continue;
                            }
                            self.set_if_inside(
                                chunk,
                                origin_x,
                                origin_z,
                                tree_x + dx,
                                crown_y + dy,
                                tree_z + dz,
                                BlockId::LEAVES,
                            );
                        }
                    }
                }
            }
        }
    }

    fn set_if_inside(
        self,
        chunk: &mut Chunk,
        origin_x: i64,
        origin_z: i64,
        world_x: i64,
        y: i32,
        world_z: i64,
        block: BlockId,
    ) {
        if y < 1 || y >= WORLD_HEIGHT as i32 {
            return;
        }

        let local_x = world_x - origin_x;
        let local_z = world_z - origin_z;
        if !(0..CHUNK_SIZE as i64).contains(&local_x) || !(0..CHUNK_SIZE as i64).contains(&local_z)
        {
            return;
        }

        let local = LocalBlockPos::new(local_x as u8, y as u8, local_z as u8)
            .expect("tree block coordinates are in range");
        chunk.set_block(local, block);
    }
}

fn value_noise(seed: i64, x: i64, z: i64, scale: i64) -> f64 {
    let scale = scale.max(1);
    let cell_x = x.div_euclid(scale);
    let cell_z = z.div_euclid(scale);
    let local_x = x.rem_euclid(scale) as f64 / scale as f64;
    let local_z = z.rem_euclid(scale) as f64 / scale as f64;
    let smooth_x = smooth(local_x);
    let smooth_z = smooth(local_z);

    let a = lattice(seed, cell_x, cell_z);
    let b = lattice(seed, cell_x + 1, cell_z);
    let c = lattice(seed, cell_x, cell_z + 1);
    let d = lattice(seed, cell_x + 1, cell_z + 1);

    let top = lerp(a, b, smooth_x);
    let bottom = lerp(c, d, smooth_x);
    lerp(top, bottom, smooth_z)
}

fn smooth(value: f64) -> f64 {
    value * value * (3.0 - 2.0 * value)
}

fn lerp(start: f64, end: f64, amount: f64) -> f64 {
    start + (end - start) * amount
}

fn lattice(seed: i64, x: i64, z: i64) -> f64 {
    let mixed = hash(seed, x, z);
    let normalized = mixed as f64 / u64::MAX as f64;
    normalized * 2.0 - 1.0
}

fn hash(seed: i64, x: i64, z: i64) -> u64 {
    let mut value = seed as u64;
    value ^= (x as u64).wrapping_mul(0x9E37_79B1_85EB_CA87);
    value ^= (z as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

#[cfg(test)]
mod tests {
    use super::WorldGenerator;
    use crate::block::BlockId;
    use crate::coordinates::{ChunkPos, LocalBlockPos};

    #[test]
    fn same_seed_and_position_produce_identical_chunks() {
        let generator = WorldGenerator::new(123456);
        let first = generator.generate_chunk(ChunkPos::new(-2, 3));
        let second = generator.generate_chunk(ChunkPos::new(-2, 3));

        assert_eq!(first.to_raw_bytes(), second.to_raw_bytes());
    }

    #[test]
    fn different_seeds_change_the_terrain() {
        let first = WorldGenerator::new(1).generate_chunk(ChunkPos::new(0, 0));
        let second = WorldGenerator::new(2).generate_chunk(ChunkPos::new(0, 0));

        assert_ne!(first.to_raw_bytes(), second.to_raw_bytes());
    }

    #[test]
    fn surface_and_subsurface_use_legacy_block_ids() {
        let generator = WorldGenerator::new(77);
        let chunk = generator.generate_chunk(ChunkPos::new(0, 0));
        let x = 8;
        let z = 8;
        let height = generator.terrain_height(8, 8);
        let top = chunk.get_block(LocalBlockPos::new(x, height as u8, z).unwrap());
        let below = chunk.get_block(LocalBlockPos::new(x, (height - 1) as u8, z).unwrap());
        let bottom = chunk.get_block(LocalBlockPos::new(x, 0, z).unwrap());

        assert!(top == BlockId::GRASS || top == BlockId::SAND);
        assert!(below == BlockId::DIRT || below == BlockId::SAND);
        assert_eq!(bottom, BlockId::BEDROCK);
    }

    #[test]
    fn adjacent_chunks_share_the_same_border_heights() {
        let generator = WorldGenerator::new(99);
        let left = generator.generate_chunk(ChunkPos::new(0, 0));
        let right = generator.generate_chunk(ChunkPos::new(1, 0));

        for z in 0..16_i64 {
            let left_height = generator.terrain_height(15, z);
            let right_height = generator.terrain_height(16, z);
            assert!((left_height - right_height).abs() <= 8);
            assert_ne!(
                left.get_block(LocalBlockPos::new(15, left_height as u8, z as u8).unwrap()),
                BlockId::AIR
            );
            assert_ne!(
                right.get_block(LocalBlockPos::new(0, right_height as u8, z as u8).unwrap()),
                BlockId::AIR
            );
        }
    }

    #[test]
    fn generated_area_contains_the_requested_chunk_square() {
        let world = WorldGenerator::new(8).generate_area(ChunkPos::new(-1, 2), 2);

        assert_eq!(world.loaded_chunk_count(), 25);
        assert!(world.get_chunk(ChunkPos::new(-3, 0)).is_some());
        assert!(world.get_chunk(ChunkPos::new(1, 4)).is_some());
        assert!(world.get_chunk(ChunkPos::new(2, 4)).is_none());
    }
}
