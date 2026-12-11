//! Deterministic, seed-based terrain generation for an explorable block world.
//!
//! This first generator intentionally uses lightweight value noise and legacy block IDs.
//! It is not intended to be bit-for-bit identical to the original Alpha terrain generator yet.

use crate::block::BlockId;
use crate::chunk::Chunk;
use crate::coordinates::{ChunkPos, LocalBlockPos};
use crate::world::World;
use crate::{CHUNK_SIZE, WORLD_HEIGHT};

const SEA_LEVEL: i32 = 64;
const MIN_HEIGHT: i32 = 20;
const MAX_HEIGHT: i32 = 94;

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
                let bedrock_depth = 1 + (hash(self.seed ^ 0xBED2_0C6, world_x, world_z) % 5) as i32;

                for y in 0..=height {
                    let block = if y < bedrock_depth {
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
                if height < SEA_LEVEL {
                    for y in height + 1..=SEA_LEVEL {
                        let local = LocalBlockPos::new(local_x as u8, y as u8, local_z as u8)
                            .expect("generated water coordinate");
                        chunk.set_block(local, BlockId::WATER_STILL);
                    }
                }
            }
        }

        self.carve_caves(&mut chunk, position);
        self.generate_ores(&mut chunk, position);
        self.generate_lakes(&mut chunk, position);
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
        let broad = value_noise(self.seed, world_x, world_z, 180) * 15.0;
        let hills = value_noise(self.seed ^ 0x2D35_8D11, world_x, world_z, 64) * 10.0;
        let detail = value_noise(self.seed ^ 0x71A4_9C53, world_x, world_z, 20) * 3.5;
        (64.0 + broad + hills + detail)
            .round()
            .clamp(MIN_HEIGHT as f64, MAX_HEIGHT as f64) as i32
    }

    fn chunk_feature_seed(self, position: ChunkPos, salt: i64) -> i64 {
        let mut random = JavaRandom::new(self.seed);
        let odd_x = random.next_long() / 2 * 2 + 1;
        let odd_z = random.next_long() / 2 * 2 + 1;
        (i64::from(position.x)
            .wrapping_mul(odd_x)
            .wrapping_add(i64::from(position.z).wrapping_mul(odd_z))
            ^ self.seed)
            ^ salt
    }

    fn carve_caves(self, chunk: &mut Chunk, position: ChunkPos) {
        let mut random = JavaRandom::new(self.chunk_feature_seed(position, 0x4341_5645));
        let first_bound = random.next_int(40) + 1;
        let second_bound = random.next_int(first_bound) + 1;
        let mut attempts = random.next_int(second_bound);
        if random.next_int(15) != 0 {
            attempts = 0;
        }
        for _ in 0..attempts {
            let mut x = random.next_int(16) as f64;
            let mut y = (random.next_int(112) + 8) as f64;
            let mut z = random.next_int(16) as f64;
            let mut yaw = random.next_float() as f64 * core::f64::consts::TAU;
            let mut pitch = (random.next_float() as f64 - 0.5) * 0.15;
            let length = 24 + random.next_int(48) as i32;
            let width = random.next_float() as f64 * 1.5 + 1.0;

            for step in 0..length {
                let progress = step as f64 / length as f64;
                let radius = 1.3 + progress.sin() * width;
                x += yaw.cos() * pitch.cos() * 0.8;
                y += pitch.sin() * 0.8;
                z += yaw.sin() * pitch.cos() * 0.8;
                yaw += (random.next_float() as f64 - 0.5) * 0.12;
                pitch =
                    (pitch * 0.7 + (random.next_float() as f64 - 0.5) * 0.04).clamp(-0.35, 0.35);

                for bx in (x - radius).floor() as i32..=(x + radius).ceil() as i32 {
                    for bz in (z - radius).floor() as i32..=(z + radius).ceil() as i32 {
                        for by in
                            (y - radius * 0.65).floor() as i32..=(y + radius * 0.65).ceil() as i32
                        {
                            if !(1..WORLD_HEIGHT as i32 - 1).contains(&by) {
                                continue;
                            }
                            let dx = (bx as f64 + 0.5 - x) / radius;
                            let dy = (by as f64 + 0.5 - y) / (radius * 0.65);
                            let dz = (bz as f64 + 0.5 - z) / radius;
                            if dx * dx + dy * dy + dz * dz > 1.0 {
                                continue;
                            }
                            let Some(local) = LocalBlockPos::new(bx as u8, by as u8, bz as u8)
                            else {
                                continue;
                            };
                            let old = chunk.get_block(local);
                            if old == BlockId::STONE
                                || old == BlockId::DIRT
                                || old == BlockId::GRASS
                            {
                                chunk.set_block(
                                    local,
                                    if by < 10 {
                                        BlockId::LAVA_STILL
                                    } else {
                                        BlockId::AIR
                                    },
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    fn generate_ores(self, chunk: &mut Chunk, position: ChunkPos) {
        let ores = [
            (BlockId::GRAVEL, 20_u32, 32_u32, 128_u32, 0x4752_4156_i64),
            (BlockId::DIRT, 10, 32, 128, 0x4449_5254),
            (BlockId::COAL_ORE, 20, 16, 128, 0x434F_414C),
            (BlockId::IRON_ORE, 20, 8, 64, 0x4952_4F4E),
            (BlockId::GOLD_ORE, 2, 8, 32, 0x474F_4C44),
            (BlockId::REDSTONE_ORE, 8, 7, 16, 0x5245_4453),
            (BlockId::DIAMOND_ORE, 1, 7, 16, 0x4449_414D),
        ];
        for (ore, count, size, max_y, salt) in ores {
            let mut random = JavaRandom::new(self.chunk_feature_seed(position, salt));
            for _ in 0..count {
                let x = random.next_int(16) as f64;
                let y = random.next_int(max_y) as f64;
                let z = random.next_int(16) as f64;
                let angle = random.next_float() as f64 * core::f64::consts::PI;
                let length = size as f64;
                let x0 = x + 8.0 + angle.sin() * length / 8.0;
                let x1 = x + 8.0 - angle.sin() * length / 8.0;
                let z0 = z + 8.0 + angle.cos() * length / 8.0;
                let z1 = z + 8.0 - angle.cos() * length / 8.0;
                let y0 = y + random.next_int(3) as f64 + 2.0;
                let y1 = y + random.next_int(3) as f64 + 2.0;

                for step in 0..=size {
                    let t = step as f64 / size.max(1) as f64;
                    let cx = x0 + (x1 - x0) * t;
                    let cy = y0 + (y1 - y0) * t;
                    let cz = z0 + (z1 - z0) * t;
                    let radius = ((t * core::f64::consts::PI).sin() + 1.0)
                        * (random.next_double() * size as f64 / 16.0)
                        + 1.0;

                    for bx in (cx - radius / 2.0).floor() as i32..=(cx + radius / 2.0).ceil() as i32
                    {
                        for by in
                            (cy - radius / 2.0).floor() as i32..=(cy + radius / 2.0).ceil() as i32
                        {
                            for bz in (cz - radius / 2.0).floor() as i32
                                ..=(cz + radius / 2.0).ceil() as i32
                            {
                                if !(0..16).contains(&bx)
                                    || !(0..WORLD_HEIGHT as i32).contains(&by)
                                    || !(0..16).contains(&bz)
                                {
                                    continue;
                                }
                                let dx = (bx as f64 + 0.5 - cx) / (radius / 2.0);
                                let dy = (by as f64 + 0.5 - cy) / (radius / 2.0);
                                let dz = (bz as f64 + 0.5 - cz) / (radius / 2.0);
                                if dx * dx + dy * dy + dz * dz >= 1.0 {
                                    continue;
                                }
                                let local = LocalBlockPos::new(bx as u8, by as u8, bz as u8)
                                    .expect("ore block coordinates are inside the chunk");
                                if chunk.get_block(local) == BlockId::STONE {
                                    chunk.set_block(local, ore);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn generate_lakes(self, chunk: &mut Chunk, position: ChunkPos) {
        let mut water = JavaRandom::new(self.chunk_feature_seed(position, 0x4C41_4B45));
        if water.next_int(4) == 0 {
            let x = water.next_int(16) as i32 + 8;
            let z = water.next_int(16) as i32 + 8;
            let y = (water.next_int(128) as i32).clamp(8, SEA_LEVEL);
            self.carve_lake(chunk, x, y, z, BlockId::WATER_STILL, &mut water);
        }

        let mut lava = JavaRandom::new(self.chunk_feature_seed(position, 0x4C41_5641));
        if lava.next_int(8) == 0 {
            let x = lava.next_int(16) as i32 + 8;
            let z = lava.next_int(16) as i32 + 8;
            let lava_height_bound = lava.next_int(120) + 8;
            let y = lava.next_int(lava_height_bound) as i32;
            if y < SEA_LEVEL || lava.next_int(10) == 0 {
                self.carve_lake(chunk, x, y.clamp(6, 112), z, BlockId::LAVA_STILL, &mut lava);
            }
        }
    }

    fn carve_lake(
        self,
        chunk: &mut Chunk,
        cx: i32,
        cy: i32,
        cz: i32,
        fluid: BlockId,
        random: &mut JavaRandom,
    ) {
        let mut shape = [false; 16 * 16 * 8];
        let blobs = random.next_int(4) + 4;
        for _ in 0..blobs {
            let sx = random.next_double() * 6.0 + 3.0;
            let sy = random.next_double() * 4.0 + 2.0;
            let sz = random.next_double() * 6.0 + 3.0;
            let bx = random.next_double() * (16.0 - sx - 2.0) + 1.0 + sx / 2.0;
            let by = random.next_double() * (8.0 - sy - 4.0) + 2.0 + sy / 2.0;
            let bz = random.next_double() * (16.0 - sz - 2.0) + 1.0 + sz / 2.0;
            for x in 1..15 {
                for z in 1..15 {
                    for y in 1..7 {
                        let dx = (x as f64 - bx) / (sx / 2.0);
                        let dy = (y as f64 - by) / (sy / 2.0);
                        let dz = (z as f64 - bz) / (sz / 2.0);
                        if dx * dx + dy * dy + dz * dz < 1.0 {
                            shape[(x * 16 + z) * 8 + y] = true;
                        }
                    }
                }
            }
        }

        for x in 1..15 {
            for z in 1..15 {
                for y in 0..8 {
                    if !shape[(x * 16 + z) * 8 + y] {
                        continue;
                    }
                    let bx = cx - 8 + x as i32;
                    let by = cy - 4 + y as i32;
                    let bz = cz - 8 + z as i32;
                    if !(0..16).contains(&bx)
                        || !(1..WORLD_HEIGHT as i32).contains(&by)
                        || !(0..16).contains(&bz)
                    {
                        continue;
                    }
                    let local = LocalBlockPos::new(bx as u8, by as u8, bz as u8)
                        .expect("lake coordinates are inside the chunk");
                    let old = chunk.get_block(local);
                    if old == BlockId::STONE
                        || old == BlockId::DIRT
                        || old == BlockId::GRAVEL
                        || old.is_water()
                    {
                        chunk.set_block(local, if y < 4 { fluid } else { BlockId::AIR });
                    }
                }
            }
        }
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
                    Self::set_if_inside(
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
                            Self::set_if_inside(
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

struct JavaRandom {
    seed: u64,
}

impl JavaRandom {
    fn new(seed: i64) -> Self {
        Self {
            seed: (seed as u64 ^ 0x5DEECE66D) & ((1_u64 << 48) - 1),
        }
    }
    fn next_bits(&mut self, bits: u32) -> u32 {
        self.seed = self.seed.wrapping_mul(0x5DEECE66D).wrapping_add(0xB) & ((1_u64 << 48) - 1);
        (self.seed >> (48 - bits)) as u32
    }
    fn next_int(&mut self, bound: u32) -> u32 {
        assert!(bound > 0 && bound <= i32::MAX as u32);
        if bound.is_power_of_two() {
            return ((u64::from(bound) * u64::from(self.next_bits(31))) >> 31) as u32;
        }
        loop {
            let bits = self.next_bits(31) as i32;
            let value = bits % bound as i32;
            if bits - value + (bound as i32 - 1) >= 0 {
                return value as u32;
            }
        }
    }
    fn next_long(&mut self) -> i64 {
        let high = self.next_bits(32) as i32 as i64;
        let low = self.next_bits(32) as i32 as i64;
        (high << 32).wrapping_add(low)
    }
    fn next_float(&mut self) -> f32 {
        self.next_bits(24) as f32 / (1_u32 << 24) as f32
    }
    fn next_double(&mut self) -> f64 {
        let high = u64::from(self.next_bits(26));
        let low = u64::from(self.next_bits(27));
        ((high << 27) + low) as f64 / (1_u64 << 53) as f64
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
    fn java_random_seed_zero_matches_known_java_sequence() {
        let mut random = super::JavaRandom::new(0);
        assert_eq!(random.next_int(100), 60);
        assert!((random.next_float() - 0.831441).abs() < 0.00001);
        assert!((random.next_double() - 0.24053641567148587).abs() < 1.0e-12);
    }

    #[test]
    fn low_terrain_columns_are_filled_to_sea_level() {
        let generator = WorldGenerator::new(123);
        let mut candidate = None;

        'chunks: for chunk_x in -16..=16 {
            for chunk_z in -16..=16 {
                let position = ChunkPos::new(chunk_x, chunk_z);
                for local_x in 0..16_i64 {
                    for local_z in 0..16_i64 {
                        let world_x = i64::from(chunk_x) * 16 + local_x;
                        let world_z = i64::from(chunk_z) * 16 + local_z;
                        if generator.terrain_height(world_x, world_z) < 64 {
                            candidate = Some((position, local_x as u8, local_z as u8));
                            break 'chunks;
                        }
                    }
                }
            }
        }

        let (position, local_x, local_z) = candidate.expect("noise contains lowland columns");
        let chunk = generator.generate_chunk(position);
        assert!(
            chunk
                .get_block(LocalBlockPos::new(local_x, 64, local_z).unwrap())
                .is_water()
        );
    }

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
