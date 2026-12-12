//! Seeded Alpha 1.2.6 terrain, surface, cave and early population generation.
//!
//! The terrain density field follows the original 5×17×5 interpolation lattice. Feature RNG
//! is kept as one JavaRandom stream per population chunk. Cave sources are evaluated from the
//! surrounding 17×17 source-chunk area so tunnels do not stop at chunk borders.

use std::sync::Arc;

use crate::biome::{AlphaBiomeSource, BiomeKind};
use crate::block::BlockId;
use crate::chunk::Chunk;
use crate::coordinates::{BlockPos, ChunkPos, LocalBlockPos};
use crate::noise::OctavePerlin;
use crate::rng::JavaRandom;
use crate::world::World;
use crate::{CHUNK_SIZE, WORLD_HEIGHT};

const SEA_LEVEL: i32 = 64;
const DENSITY_XZ: usize = 5;
const DENSITY_Y: usize = 17;

#[derive(Clone, Debug)]
struct AlphaTerrainNoise {
    min_limit: OctavePerlin,
    max_limit: OctavePerlin,
    main: OctavePerlin,
    surface_a: OctavePerlin,
    surface_b: OctavePerlin,
    depth: OctavePerlin,
    scale: OctavePerlin,
    tree: OctavePerlin,
}

impl AlphaTerrainNoise {
    fn new(seed: i64) -> Self {
        let mut random = JavaRandom::new(seed);
        Self {
            min_limit: OctavePerlin::new(&mut random, 16),
            max_limit: OctavePerlin::new(&mut random, 16),
            main: OctavePerlin::new(&mut random, 8),
            surface_a: OctavePerlin::new(&mut random, 4),
            surface_b: OctavePerlin::new(&mut random, 4),
            depth: OctavePerlin::new(&mut random, 10),
            scale: OctavePerlin::new(&mut random, 16),
            tree: OctavePerlin::new(&mut random, 8),
        }
    }
}

/// Alpha-compatible world generator. Noise generators are initialized once and reused.
#[derive(Clone, Debug)]
pub struct WorldGenerator {
    seed: i64,
    noise: Arc<AlphaTerrainNoise>,
    biomes: Arc<AlphaBiomeSource>,
}

impl WorldGenerator {
    #[must_use]
    pub fn new(seed: i64) -> Self {
        Self {
            seed,
            noise: Arc::new(AlphaTerrainNoise::new(seed)),
            biomes: Arc::new(AlphaBiomeSource::new(seed)),
        }
    }

    #[must_use]
    pub const fn seed(&self) -> i64 {
        self.seed
    }

    /// Generates one 16×128×16 chunk. Caves are carved from neighbouring source chunks.
    #[must_use]
    pub fn generate_chunk(&self, position: ChunkPos) -> Chunk {
        self.generate_area(position, 0)
            .remove_chunk(position)
            .expect("generated area contains its center chunk")
    }

    /// Generates a square area and gives population features a one-chunk staging border.
    ///
    /// Alpha features are generated from a population chunk but may write into a neighbouring
    /// chunk. All terrain, surface and cave data in the staging border is prepared first; then
    /// each population origin uses its own JavaRandom stream while writing into the shared area.
    #[must_use]
    pub fn generate_area(&self, center: ChunkPos, radius: i32) -> World {
        self.generate_area_with_existing(center, radius, &World::new())
    }

    /// Generates an area using existing loaded chunks as authoritative terrain.
    ///
    /// Existing chunks are overlaid before new population features run. This preserves player
    /// edits and lets newly generated neighbouring chunks place edge features into already
    /// loaded chunks instead of treating those chunks as pristine terrain.
    #[must_use]
    pub fn generate_area_with_existing(
        &self,
        center: ChunkPos,
        radius: i32,
        existing: &World,
    ) -> World {
        let radius = radius.clamp(0, 8);
        let context_radius = radius + 1;
        let min_context_x = center.x.saturating_sub(context_radius);
        let max_context_x = center.x.saturating_add(context_radius);
        let min_context_z = center.z.saturating_sub(context_radius);
        let max_context_z = center.z.saturating_add(context_radius);
        let mut world = World::new();

        for chunk_x in min_context_x..=max_context_x {
            for chunk_z in min_context_z..=max_context_z {
                let position = ChunkPos::new(chunk_x, chunk_z);
                let density = self.density_grid(position);
                let mut chunk = self.create_density_terrain(position, &density);
                self.replace_surface(position, &mut chunk);
                self.carve_caves(position, &mut chunk);
                world.insert_chunk(chunk);
            }
        }

        let existing_positions: Vec<_> = existing
            .chunk_positions()
            .filter(|position| {
                (min_context_x..=max_context_x).contains(&position.x)
                    && (min_context_z..=max_context_z).contains(&position.z)
            })
            .collect();
        for position in &existing_positions {
            if let Some(chunk) = existing.get_chunk(*position) {
                world.insert_chunk(chunk.clone());
            }
        }

        for chunk_x in min_context_x..=max_context_x {
            for chunk_z in min_context_z..=max_context_z {
                let position = ChunkPos::new(chunk_x, chunk_z);
                if !existing_positions.contains(&position) {
                    self.populate_legacy_features(position, &mut world);
                }
            }
        }

        let outside: Vec<_> = world
            .chunk_positions()
            .filter(|position| {
                position.x < center.x.saturating_sub(radius)
                    || position.x > center.x.saturating_add(radius)
                    || position.z < center.z.saturating_sub(radius)
                    || position.z > center.z.saturating_add(radius)
            })
            .collect();
        for position in outside {
            world.remove_chunk(position);
        }
        for position in world.chunk_positions().collect::<Vec<_>>() {
            if let Some(chunk) = world.get_chunk_mut(position) {
                chunk.mark_saved();
            }
        }
        world
    }

    /// Computes all 256 terrain surface heights for one chunk from a single density grid.
    #[must_use]
    pub fn terrain_height_map(&self, position: ChunkPos) -> [i32; 256] {
        let density = self.density_grid(position);
        let mut heights = [0_i32; 256];

        for local_x in 0..CHUNK_SIZE {
            for local_z in 0..CHUNK_SIZE {
                let (cell_x, frac_x) = (local_x / 4, (local_x % 4) as f64 / 4.0);
                let (cell_z, frac_z) = (local_z / 4, (local_z % 4) as f64 / 4.0);
                let mut height = 0;
                for y in (0..WORLD_HEIGHT).rev() {
                    let (cell_y, frac_y) = (y / 8, (y % 8) as f64 / 8.0);
                    if interpolate_density(&density, cell_x, cell_y, cell_z, frac_x, frac_y, frac_z)
                        > 0.0
                    {
                        height = y as i32;
                        break;
                    }
                }
                heights[local_x * CHUNK_SIZE + local_z] = height;
            }
        }
        heights
    }

    /// Finds terrain height at an absolute block coordinate using its chunk height map.
    #[must_use]
    pub fn terrain_height(&self, world_x: i64, world_z: i64) -> i32 {
        let position = ChunkPos::new(
            world_x.div_euclid(CHUNK_SIZE as i64) as i32,
            world_z.div_euclid(CHUNK_SIZE as i64) as i32,
        );
        let local_x = world_x.rem_euclid(CHUNK_SIZE as i64) as usize;
        let local_z = world_z.rem_euclid(CHUNK_SIZE as i64) as usize;
        self.terrain_height_map(position)[local_x * CHUNK_SIZE + local_z]
    }

    fn density_grid(&self, position: ChunkPos) -> Vec<f64> {
        let mut density = vec![0.0; DENSITY_XZ * DENSITY_Y * DENSITY_XZ];
        let origin_grid_x = i64::from(position.x) * 4;
        let origin_grid_z = i64::from(position.z) * 4;

        let mut column = 0;
        for grid_x in 0..DENSITY_XZ {
            for grid_z in 0..DENSITY_XZ {
                let gx = origin_grid_x + grid_x as i64;
                let gz = origin_grid_z + grid_z as i64;
                let climate_x = i64::from(position.x) * CHUNK_SIZE as i64 + (grid_x * 3 + 1) as i64;
                let climate_z = i64::from(position.z) * CHUNK_SIZE as i64 + (grid_z * 3 + 1) as i64;
                let (temperature, rainfall) = self.biomes.climate(climate_x, climate_z);
                let humidity = temperature * rainfall;
                let biome_weight = 1.0 - (1.0 - humidity).powi(4);

                let mut depth =
                    (self
                        .noise
                        .depth
                        .sample(gx as f64 * 1.121, 10.0, gz as f64 * 1.121)
                        + 256.0)
                        / 512.0;
                depth *= biome_weight;
                if depth > 1.0 {
                    depth = 1.0;
                }

                let mut scale = self
                    .noise
                    .scale
                    .sample(gx as f64 * 200.0, 10.0, gz as f64 * 200.0)
                    / 8000.0;
                if scale < 0.0 {
                    scale = -scale * 0.3;
                }
                scale = scale * 3.0 - 2.0;
                if scale < 0.0 {
                    scale /= 2.0;
                    if scale < -1.0 {
                        scale = -1.0;
                    }
                    scale /= 1.4;
                    scale /= 2.0;
                    depth = 0.0;
                } else {
                    if scale > 1.0 {
                        scale = 1.0;
                    }
                    scale /= 8.0;
                }
                if depth < 0.0 {
                    depth = 0.0;
                }
                depth += 0.5;
                scale *= DENSITY_Y as f64 / 16.0;
                let center = DENSITY_Y as f64 / 2.0 + scale * 4.0;

                for grid_y in 0..DENSITY_Y {
                    let gy = grid_y as f64;
                    let vertical = (gy - center) * 12.0 / depth;
                    let vertical = if vertical < 0.0 {
                        vertical * 4.0
                    } else {
                        vertical
                    };
                    let x = gx as f64;
                    let z = gz as f64;
                    let y = gy;
                    let low = self
                        .noise
                        .min_limit
                        .sample(x * 684.412, y * 684.412, z * 684.412)
                        / 512.0;
                    let high = self
                        .noise
                        .max_limit
                        .sample(x * 684.412, y * 684.412, z * 684.412)
                        / 512.0;
                    let selector = (self.noise.main.sample(
                        x * (684.412 / 80.0),
                        y * (684.412 / 160.0),
                        z * (684.412 / 80.0),
                    ) / 10.0
                        + 1.0)
                        / 2.0;
                    let mut value = if selector < 0.0 {
                        low
                    } else if selector > 1.0 {
                        high
                    } else {
                        low + (high - low) * selector
                    };
                    value -= vertical;
                    if grid_y > DENSITY_Y - 4 {
                        let fade = (grid_y - (DENSITY_Y - 4)) as f64 / 3.0;
                        value = value * (1.0 - fade) + -10.0 * fade;
                    }
                    density[column + grid_y] = value;
                }
                column += DENSITY_Y;
            }
        }
        density
    }

    fn create_density_terrain(&self, position: ChunkPos, density: &[f64]) -> Chunk {
        let mut chunk = Chunk::new(position);
        let origin_x = i64::from(position.x) * CHUNK_SIZE as i64;
        let origin_z = i64::from(position.z) * CHUNK_SIZE as i64;
        let mut cold_columns = [false; 256];
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                cold_columns[x * CHUNK_SIZE + z] = self
                    .biomes
                    .climate(origin_x + x as i64, origin_z + z as i64)
                    .0
                    < 0.5;
            }
        }

        for cell_x in 0..4 {
            for cell_z in 0..4 {
                for cell_y in 0..16 {
                    let low = [
                        density_at(density, cell_x, cell_y, cell_z),
                        density_at(density, cell_x, cell_y, cell_z + 1),
                        density_at(density, cell_x + 1, cell_y, cell_z),
                        density_at(density, cell_x + 1, cell_y, cell_z + 1),
                    ];
                    let high = [
                        density_at(density, cell_x, cell_y + 1, cell_z),
                        density_at(density, cell_x, cell_y + 1, cell_z + 1),
                        density_at(density, cell_x + 1, cell_y + 1, cell_z),
                        density_at(density, cell_x + 1, cell_y + 1, cell_z + 1),
                    ];
                    for sub_y in 0..8 {
                        let fy = sub_y as f64 / 8.0;
                        let corners = [
                            lerp(low[0], high[0], fy),
                            lerp(low[1], high[1], fy),
                            lerp(low[2], high[2], fy),
                            lerp(low[3], high[3], fy),
                        ];
                        let y = cell_y * 8 + sub_y;
                        for sub_x in 0..4 {
                            let fx = sub_x as f64 / 4.0;
                            let local_x = cell_x * 4 + sub_x;
                            let start = lerp(corners[0], corners[2], fx);
                            let end = lerp(corners[1], corners[3], fx);
                            for sub_z in 0..4 {
                                let fz = sub_z as f64 / 4.0;
                                let local_z = cell_z * 4 + sub_z;
                                let value = lerp(start, end, fz);
                                let block = if value > 0.0 {
                                    BlockId::STONE
                                } else if y < SEA_LEVEL as usize {
                                    if y == SEA_LEVEL as usize - 1
                                        && cold_columns[local_x * CHUNK_SIZE + local_z]
                                    {
                                        BlockId::SNOW_LAYER
                                    } else {
                                        BlockId::WATER_STILL
                                    }
                                } else {
                                    BlockId::AIR
                                };
                                let local =
                                    LocalBlockPos::new(local_x as u8, y as u8, local_z as u8)
                                        .expect("density interpolation remains inside the chunk");
                                chunk.set_block(local, block);
                            }
                        }
                    }
                }
            }
        }
        chunk
    }

    fn replace_surface(&self, position: ChunkPos, chunk: &mut Chunk) {
        let origin_x = i64::from(position.x) * 16;
        let origin_z = i64::from(position.z) * 16;
        let mut random = JavaRandom::new(
            i64::from(position.x)
                .wrapping_mul(341_873_128_712)
                .wrapping_add(i64::from(position.z).wrapping_mul(132_897_987_541)),
        );
        let mut noise_a = [0.0; 256];
        let mut noise_b = [0.0; 256];
        let mut noise_c = [0.0; 256];

        for x in 0..16 {
            for z in 0..16 {
                let wx = origin_x + x as i64;
                let wz = origin_z + z as i64;
                let index = x * 16 + z;
                noise_a[index] = self.noise.surface_a.sample(
                    (origin_x + z as i64) as f64 * 0.03125,
                    (origin_z + x as i64) as f64 * 0.03125,
                    0.0,
                );
                noise_b[index] =
                    self.noise
                        .surface_a
                        .sample(wz as f64 * 0.03125, 109.0134, wx as f64 * 0.03125);
                noise_c[index] = self.noise.surface_b.sample(
                    (origin_x + z as i64) as f64 * 0.0625,
                    (origin_z + x as i64) as f64 * 0.0625,
                    0.0,
                );
            }
        }

        for x in 0..16 {
            for z in 0..16 {
                let index = x * 16 + z;
                let biome = self
                    .biomes
                    .biome_at(origin_x + x as i64, origin_z + z as i64);
                let sandy_surface = noise_a[index] + random.next_double() * 0.2 > 0.0;
                let gravel_surface = noise_b[index] + random.next_double() * 0.2 > 3.0;
                let thickness = (noise_c[index] / 3.0 + 3.0 + random.next_double() * 0.25) as i32;
                let mut remaining = -1;
                let mut top = biome.top_block;
                let mut filler = biome.filler_block;
                for y in (0..128).rev() {
                    let local = LocalBlockPos::new(x as u8, y as u8, z as u8)
                        .expect("surface column coordinates are valid");
                    if y <= random.next_int(5) as i32 {
                        chunk.set_block(local, BlockId::BEDROCK);
                        continue;
                    }
                    let block = chunk.get_block(local);
                    if block.is_air() {
                        remaining = -1;
                        continue;
                    }
                    if block != BlockId::STONE {
                        continue;
                    }
                    if remaining == -1 {
                        if thickness <= 0 {
                            top = BlockId::AIR;
                            filler = BlockId::STONE;
                        } else if (SEA_LEVEL - 4..=SEA_LEVEL + 1).contains(&y) {
                            top = biome.top_block;
                            filler = biome.filler_block;
                            if gravel_surface {
                                top = BlockId::AIR;
                                filler = BlockId::GRAVEL;
                            }
                            if sandy_surface {
                                top = BlockId::SAND;
                                filler = BlockId::SAND;
                            }
                        }
                        if y < SEA_LEVEL && top.is_air() {
                            top = BlockId::SAND;
                        }
                        remaining = thickness;
                        chunk.set_block(local, if y >= SEA_LEVEL - 1 { top } else { filler });
                    } else if remaining > 0 {
                        remaining -= 1;
                        chunk.set_block(local, filler);
                    }
                }
            }
        }
    }

    fn carve_caves(&self, target: ChunkPos, chunk: &mut Chunk) {
        let mut seed_random = JavaRandom::new(self.seed);
        let odd_x = seed_random.next_long() / 2 * 2 + 1;
        let odd_z = seed_random.next_long() / 2 * 2 + 1;

        for source_x in target.x.saturating_sub(8)..=target.x.saturating_add(8) {
            for source_z in target.z.saturating_sub(8)..=target.z.saturating_add(8) {
                let cave_seed = i64::from(source_x)
                    .wrapping_mul(odd_x)
                    .wrapping_add(i64::from(source_z).wrapping_mul(odd_z))
                    ^ self.seed;
                let mut feature_random = JavaRandom::new(cave_seed);

                let first = feature_random.next_int(40) + 1;
                let second = feature_random.next_int(first) + 1;
                let mut cave_count = feature_random.next_int(second);
                if feature_random.next_int(15) != 0 {
                    cave_count = 0;
                }

                for _ in 0..cave_count {
                    let x =
                        f64::from(source_x.saturating_mul(16) + feature_random.next_int(16) as i32);
                    let y_bound = feature_random.next_int(120) + 8;
                    let y = f64::from(feature_random.next_int(y_bound) as i32);
                    let z =
                        f64::from(source_z.saturating_mul(16) + feature_random.next_int(16) as i32);

                    let branch_count = if feature_random.next_int(4) == 0 {
                        self.carve_tunnel(chunk, target, &mut feature_random, x, y, z);
                        1 + feature_random.next_int(4)
                    } else {
                        1
                    };

                    for _ in 0..branch_count {
                        let yaw = f64::from(feature_random.next_float()) * core::f64::consts::TAU;
                        let pitch = (f64::from(feature_random.next_float()) - 0.5) * 2.0 / 8.0;
                        let width = f64::from(feature_random.next_float()) * 2.0
                            + f64::from(feature_random.next_float());
                        self.carve_tunnel_path(
                            chunk,
                            target,
                            &mut feature_random,
                            x,
                            y,
                            z,
                            width,
                            yaw,
                            pitch,
                            -1,
                            -1,
                            1.0,
                        );
                    }
                }
            }
        }
    }

    fn carve_tunnel(
        &self,
        chunk: &mut Chunk,
        target: ChunkPos,
        feature_random: &mut JavaRandom,
        x: f64,
        y: f64,
        z: f64,
    ) {
        let width = 1.0 + f64::from(feature_random.next_float()) * 6.0;
        self.carve_tunnel_path(
            chunk,
            target,
            feature_random,
            x,
            y,
            z,
            width,
            0.0,
            0.0,
            -1,
            -1,
            0.5,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn carve_tunnel_path(
        &self,
        chunk: &mut Chunk,
        target: ChunkPos,
        feature_random: &mut JavaRandom,
        mut x: f64,
        mut y: f64,
        mut z: f64,
        width: f64,
        mut yaw: f64,
        mut pitch: f64,
        start_step: i32,
        end_step: i32,
        vertical_scale: f64,
    ) {
        // Alpha gives each tunnel path its own java.util.Random seeded from the
        // source chunk's feature stream. Forked paths consume new nextLong values.
        let mut random = JavaRandom::new(feature_random.next_long());
        let target_center_x = f64::from(target.x.saturating_mul(16).saturating_add(8));
        let target_center_z = f64::from(target.z.saturating_mul(16).saturating_add(8));
        let mut direction_drift = 0.0_f64;
        let mut yaw_drift = 0.0_f64;
        let mut step = start_step;
        let mut total_steps = end_step;
        let mut recursive = 0;

        if total_steps <= 0 {
            let base = 8 * 16 - 16;
            total_steps = base - random.next_int((base / 4) as u32) as i32;
        }
        if step == -1 {
            step = total_steps / 2;
            recursive = 1;
        }
        let split_at = random.next_int((total_steps / 2) as u32) as i32 + total_steps / 4;
        let wide = random.next_int(6) == 0;

        while step < total_steps {
            let radius = 1.5
                + f64::from(crate::trig::sin(
                    step as f32 * core::f32::consts::PI / total_steps as f32,
                )) * width;
            let radius_y = radius * vertical_scale;
            let yaw_angle = yaw as f32;
            let pitch_angle = pitch as f32;
            let pitch_cos = f64::from(crate::trig::cos(pitch_angle));
            x += f64::from(crate::trig::cos(yaw_angle)) * pitch_cos;
            y += f64::from(crate::trig::sin(pitch_angle));
            z += f64::from(crate::trig::sin(yaw_angle)) * pitch_cos;

            pitch *= if wide { 0.92 } else { 0.7 };
            pitch += yaw_drift * 0.1;
            yaw += direction_drift * 0.1;
            direction_drift *= 0.9;
            yaw_drift *= 0.75;
            direction_drift += (f64::from(random.next_float()) - f64::from(random.next_float()))
                * f64::from(random.next_float())
                * 2.0;
            yaw_drift += (f64::from(random.next_float()) - f64::from(random.next_float()))
                * f64::from(random.next_float())
                * 4.0;

            if recursive == 0 && step == split_at && width > 1.0 {
                let first_width = f64::from(random.next_float()) * 0.5 + 0.5;
                let second_width = f64::from(random.next_float()) * 0.5 + 0.5;
                self.carve_tunnel_path(
                    chunk,
                    target,
                    feature_random,
                    x,
                    y,
                    z,
                    first_width,
                    yaw - core::f64::consts::FRAC_PI_2,
                    pitch / 3.0,
                    step,
                    total_steps,
                    1.0,
                );
                self.carve_tunnel_path(
                    chunk,
                    target,
                    feature_random,
                    x,
                    y,
                    z,
                    second_width,
                    yaw + core::f64::consts::FRAC_PI_2,
                    pitch / 3.0,
                    step,
                    total_steps,
                    1.0,
                );
                return;
            }

            if recursive != 0 || random.next_int(4) != 0 {
                let dx = x - target_center_x;
                let dz = z - target_center_z;
                let remaining = (total_steps - step) as f64;
                let max_distance = width + 2.0 + 16.0;
                if dx * dx + dz * dz - remaining * remaining > max_distance * max_distance {
                    return;
                }
                if (x < target_center_x - 16.0 - radius * 2.0
                    || z < target_center_z - 16.0 - radius * 2.0
                    || x > target_center_x + 16.0 + radius * 2.0
                    || z > target_center_z + 16.0 + radius * 2.0)
                    && ((x - target_center_x).abs() > remaining + 16.0
                        || (z - target_center_z).abs() > remaining + 16.0)
                {
                    return;
                }

                let min_x = (x - radius).floor() as i32 - 1;
                let max_x = (x + radius).floor() as i32 + 1;
                let min_y = ((y - radius_y).floor() as i32 - 1).max(1);
                let max_y = ((y + radius_y).floor() as i32 + 1).min(120);
                let min_z = (z - radius).floor() as i32 - 1;
                let max_z = (z + radius).floor() as i32 + 1;

                if self.cave_box_intersects_target(target, min_x, max_x - 1, min_z, max_z - 1) {
                    let mut has_water = false;
                    'liquid: for bx in min_x..max_x {
                        for bz in min_z..max_z {
                            if !target_contains(target, bx, bz) {
                                continue;
                            }
                            for by in (min_y - 1..=max_y + 1).rev() {
                                if block_at(chunk, target, bx, by, bz).is_water() {
                                    has_water = true;
                                    break 'liquid;
                                }
                            }
                        }
                    }

                    if !has_water {
                        for bx in min_x..max_x {
                            let nx = (f64::from(bx) + 0.5 - x) / radius;
                            for bz in min_z..max_z {
                                if !target_contains(target, bx, bz) {
                                    continue;
                                }
                                let nz = (f64::from(bz) + 0.5 - z) / radius;
                                for by in (min_y..max_y).rev() {
                                    let ny = (f64::from(by) + 0.5 - y) / radius_y;
                                    if ny <= -0.7 || nx * nx + ny * ny + nz * nz >= 1.0 {
                                        continue;
                                    }
                                    let Some(local) = world_to_local(target, bx, by, bz) else {
                                        continue;
                                    };
                                    let old = chunk.get_block(local);
                                    if old == BlockId::STONE
                                        || old == BlockId::DIRT
                                        || old == BlockId::GRASS
                                    {
                                        if by < 10 {
                                            chunk.set_block(local, BlockId::LAVA_FLOWING);
                                        } else {
                                            chunk.set_block(local, BlockId::AIR);
                                            if old == BlockId::GRASS && local.y() > 0 {
                                                let below = LocalBlockPos::new(
                                                    local.x(),
                                                    local.y() - 1,
                                                    local.z(),
                                                )
                                                .expect("cave lower neighbor is valid");
                                                if chunk.get_block(below) == BlockId::DIRT {
                                                    chunk.set_block(below, BlockId::GRASS);
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            step += 1;
        }
    }

    fn cave_box_intersects_target(
        &self,
        target: ChunkPos,
        min_x: i32,
        max_x: i32,
        min_z: i32,
        max_z: i32,
    ) -> bool {
        let origin_x = target.x.saturating_mul(16);
        let origin_z = target.z.saturating_mul(16);
        max_x >= origin_x && min_x < origin_x + 16 && max_z >= origin_z && min_z < origin_z + 16
    }

    fn populate_legacy_features(&self, position: ChunkPos, world: &mut World) {
        let mut seeder = JavaRandom::new(self.seed);
        let odd_x = seeder.next_long() / 2 * 2 + 1;
        let odd_z = seeder.next_long() / 2 * 2 + 1;
        let mut random = JavaRandom::new(
            i64::from(position.x)
                .wrapping_mul(odd_x)
                .wrapping_add(i64::from(position.z).wrapping_mul(odd_z))
                ^ self.seed,
        );
        let origin_x = position.x.saturating_mul(16);
        let origin_z = position.z.saturating_mul(16);

        if random.next_int(4) == 0 {
            let x = origin_x + random.next_int(16) as i32 + 8;
            let mut y = random.next_int(128) as i32;
            let z = origin_z + random.next_int(16) as i32 + 8;
            while y > 0 && block_at_world(world, x - 8, y, z - 8).is_air() {
                y -= 1;
            }
            y -= 4;
            carve_lake(world, position, &mut random, x, y, z, BlockId::WATER_STILL);
        }
        if random.next_int(8) == 0 {
            let x = origin_x + random.next_int(16) as i32 + 8;
            let bound = random.next_int(120) + 8;
            let mut y = random.next_int(bound) as i32;
            let z = origin_z + random.next_int(16) as i32 + 8;
            if y < SEA_LEVEL || random.next_int(10) == 0 {
                while y > 0 && block_at_world(world, x - 8, y, z - 8).is_air() {
                    y -= 1;
                }
                y -= 4;
                carve_lake(world, position, &mut random, x, y, z, BlockId::LAVA_STILL);
            }
        }

        for _ in 0..8 {
            let x = origin_x + random.next_int(16) as i32;
            let y = random.next_int(128) as i32;
            let z = origin_z + random.next_int(16) as i32;
            carve_dungeon(world, position, &mut random, x, y, z);
        }
        for _ in 0..10 {
            let x = origin_x + random.next_int(16) as i32;
            let y = random.next_int(128) as i32;
            let z = origin_z + random.next_int(16) as i32;
            carve_clay(world, position, &mut random, x, y, z, 32);
        }

        for (block, count, size, max_y) in [
            (BlockId::DIRT, 20, 32, 128),
            (BlockId::GRAVEL, 10, 32, 128),
            (BlockId::COAL_ORE, 20, 16, 128),
            (BlockId::IRON_ORE, 20, 8, 64),
            (BlockId::GOLD_ORE, 2, 8, 32),
            (BlockId::REDSTONE_ORE, 8, 7, 16),
            (BlockId::DIAMOND_ORE, 1, 7, 16),
        ] {
            for _ in 0..count {
                let x = origin_x + random.next_int(16) as i32;
                let y = random.next_int(max_y) as i32;
                let z = origin_z + random.next_int(16) as i32;
                carve_ore_vein(world, position, &mut random, x, y, z, block, size);
            }
        }

        // Alpha's tree count is sampled once at the population-chunk origin; it is
        // not a per-column hash. Keep every draw on this chunk's shared JavaRandom.
        let biome = self
            .biomes
            .biome_at(i64::from(origin_x) + 16, i64::from(origin_z) + 16)
            .kind;
        let tree_signal = self
            .noise
            .tree
            .sample_2d(f64::from(origin_x) * 0.5, f64::from(origin_z) * 0.5);
        let base_count = ((tree_signal / 8.0 + random.next_double() * 4.0 + 4.0) / 3.0) as i32;
        let mut tree_count = if random.next_int(10) == 0 { 1 } else { 0 };
        match biome {
            BiomeKind::Rainforest | BiomeKind::Forest | BiomeKind::Taiga => {
                tree_count += base_count + 5;
            }
            BiomeKind::SeasonalForest => tree_count += base_count + 2,
            BiomeKind::Desert | BiomeKind::Tundra | BiomeKind::Plains => tree_count -= 20,
            _ => {}
        }

        let mut use_big_tree = random.next_int(10) == 0;
        if biome == BiomeKind::Rainforest && random.next_int(3) == 0 {
            use_big_tree = true;
        }

        for _ in 0..tree_count.max(0) {
            let x = origin_x + random.next_int(16) as i32 + 8;
            let z = origin_z + random.next_int(16) as i32 + 8;
            let y = surface_air_height(world, x, z);
            if use_big_tree {
                grow_alpha_big_tree(world, &mut random, x, y, z);
            } else {
                grow_alpha_oak_tree(world, position, &mut random, x, y, z);
            }
        }

        // The original client attempts two dandelion features before the optional
        // rose/mushroom passes. These use the same 64-attempt flower feature.
        for _ in 0..2 {
            let x = origin_x + random.next_int(16) as i32 + 8;
            let y = random.next_int(128) as i32;
            let z = origin_z + random.next_int(16) as i32 + 8;
            scatter_alpha_flower(world, position, &mut random, x, y, z, BlockId::DANDELION);
        }
        if random.next_int(2) == 0 {
            let x = origin_x + random.next_int(16) as i32 + 8;
            let y = random.next_int(128) as i32;
            let z = origin_z + random.next_int(16) as i32 + 8;
            scatter_alpha_flower(world, position, &mut random, x, y, z, BlockId::ROSE);
        }
        if random.next_int(4) == 0 {
            let x = origin_x + random.next_int(16) as i32 + 8;
            let y = random.next_int(128) as i32;
            let z = origin_z + random.next_int(16) as i32 + 8;
            scatter_alpha_flower(
                world,
                position,
                &mut random,
                x,
                y,
                z,
                BlockId::BROWN_MUSHROOM,
            );
        }
        if random.next_int(8) == 0 {
            let x = origin_x + random.next_int(16) as i32 + 8;
            let y = random.next_int(128) as i32;
            let z = origin_z + random.next_int(16) as i32 + 8;
            scatter_alpha_flower(world, position, &mut random, x, y, z, BlockId::RED_MUSHROOM);
        }

        // Reeds, pumpkin and biome snow follow the Alpha population order. Their
        // writes use the shared world so neighbouring chunks receive edge features.
        for _ in 0..10 {
            let x = origin_x + random.next_int(16) as i32 + 8;
            let y = random.next_int(128) as i32;
            let z = origin_z + random.next_int(16) as i32 + 8;
            scatter_alpha_reeds(world, position, &mut random, x, y, z);
        }
        if random.next_int(32) == 0 {
            let x = origin_x + random.next_int(16) as i32 + 8;
            let y = random.next_int(128) as i32;
            let z = origin_z + random.next_int(16) as i32 + 8;
            scatter_alpha_pumpkin(world, position, &mut random, x, y, z);
        }
        if biome == BiomeKind::Desert {
            // px.java performs ten cactus-feature attempts here, not snow placement.
            for _ in 0..10 {
                let x = origin_x + random.next_int(16) as i32 + 8;
                let y = random.next_int(128) as i32;
                let z = origin_z + random.next_int(16) as i32 + 8;
                scatter_alpha_cactus(world, &mut random, x, y, z);
            }
        }

        for _ in 0..50 {
            let x = origin_x + random.next_int(16) as i32 + 8;
            let water_bound = random.next_int(120) + 8;
            let y = random.next_int(water_bound) as i32;
            let z = origin_z + random.next_int(16) as i32 + 8;
            place_alpha_spring(world, position, x, y, z, BlockId::WATER_FLOWING);
        }
        for _ in 0..20 {
            let x = origin_x + random.next_int(16) as i32 + 8;
            let lava_inner_bound = random.next_int(112) + 8;
            let lava_outer_bound = random.next_int(lava_inner_bound) + 8;
            let y = random.next_int(lava_outer_bound) as i32;
            let z = origin_z + random.next_int(16) as i32 + 8;
            place_alpha_spring(world, position, x, y, z, BlockId::LAVA_FLOWING);
        }

        // px.java's final snow-cover pass runs after all lake, tree and spring features.
        apply_alpha_snow_cover(world, &self.biomes, origin_x + 8, origin_z + 8);
    }
}

fn surface_air_height(world: &World, x: i32, z: i32) -> i32 {
    (1..WORLD_HEIGHT as i32)
        .rev()
        .find(|&y| {
            let block = block_at_world(world, x, y, z);
            !block.is_air() && !block.is_fluid()
        })
        .map_or(0, |y| y + 1)
}

/// Source-port of the ordinary Alpha tree feature. The height draw happens
/// before all validation, exactly as in the original feature's generate method.
fn grow_alpha_oak_tree(
    world: &mut World,
    _position: ChunkPos,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    let height = random.next_int(3) as i32 + 4;
    if y < 1 || y + height + 1 > WORLD_HEIGHT as i32 {
        return false;
    }

    for layer_y in y..=y + 1 + height {
        let radius = if layer_y == y {
            0
        } else if layer_y >= y + 1 + height - 2 {
            2
        } else {
            1
        };
        for check_x in x - radius..=x + radius {
            for check_z in z - radius..=z + radius {
                let block = block_at_world(world, check_x, layer_y, check_z);
                if !block.is_air() && block != BlockId::LEAVES {
                    return false;
                }
            }
        }
    }

    let soil = block_at_world(world, x, y - 1, z);
    if soil != BlockId::GRASS && soil != BlockId::DIRT {
        return false;
    }
    if y >= WORLD_HEIGHT as i32 - height - 1 {
        return false;
    }
    set_global_world(world, x, y - 1, z, BlockId::DIRT);

    for leaf_y in y - 3 + height..=y + height {
        let offset = leaf_y - (y + height);
        let radius = 1 - offset / 2;
        for leaf_x in x - radius..=x + radius {
            for leaf_z in z - radius..=z + radius {
                let is_corner = (leaf_x - x).abs() == radius && (leaf_z - z).abs() == radius;
                if is_corner && (random.next_int(2) == 0 || offset == 0) {
                    continue;
                }
                let existing = block_at_world(world, leaf_x, leaf_y, leaf_z);
                if existing.is_air()
                    || existing == BlockId::LEAVES
                    || !existing.is_solid_for_player()
                {
                    set_global_world(world, leaf_x, leaf_y, leaf_z, BlockId::LEAVES);
                }
            }
        }
    }

    for log_y in y..y + height {
        let existing = block_at_world(world, x, log_y, z);
        if existing.is_air() || existing == BlockId::LEAVES {
            set_global_world(world, x, log_y, z, BlockId::LOG);
        }
    }
    true
}

/// Generates an Alpha-style large tree using the private JavaRandom stream
/// created from the population stream's nextLong draw.
#[allow(clippy::approx_constant)]
fn grow_alpha_big_tree(
    world: &mut World,
    population_random: &mut JavaRandom,
    base_x: i32,
    base_y: i32,
    base_z: i32,
) -> bool {
    let mut random = JavaRandom::new(population_random.next_long());
    let mut height_limit = random.next_int(12) as i32 + 5;
    let leaf_distance_limit = 4;
    let height_attenuation = 0.618_f64;
    let branch_slope = 0.381_f64;
    let scale_width = 1.0_f64;
    let leaf_density = 1.0_f64;

    if !matches!(
        block_at_world(world, base_x, base_y - 1, base_z),
        BlockId::GRASS | BlockId::DIRT
    ) {
        return false;
    }

    let clearance = check_big_tree_line(
        world,
        [base_x, base_y, base_z],
        [base_x, base_y + height_limit - 1, base_z],
    );
    if clearance != -1 {
        if clearance < 6 {
            return false;
        }
        height_limit = clearance;
    }

    let mut tree_height = (f64::from(height_limit) * height_attenuation) as i32;
    if tree_height >= height_limit {
        tree_height = height_limit - 1;
    }

    let mut max_leaf_nodes =
        (1.382_f64 + (leaf_density * f64::from(height_limit) / 13.0).powi(2)) as usize;
    max_leaf_nodes = max_leaf_nodes.max(1);

    let mut leaf_nodes: Vec<[i32; 4]> = Vec::with_capacity(max_leaf_nodes * height_limit as usize);
    let first_leaf_y = base_y + height_limit - leaf_distance_limit;
    let trunk_top_y = base_y + tree_height;
    let mut layer_y = first_leaf_y;

    leaf_nodes.push([base_x, first_leaf_y, base_z, trunk_top_y]);
    layer_y -= 1;
    let mut layer_index = layer_y - base_y;

    while layer_index >= 0 {
        let layer_size = if f64::from(layer_index) < f64::from(height_limit) * 0.3 {
            -1.618_f32
        } else {
            let half = height_limit as f32 / 2.0;
            let relative = half - layer_index as f32;
            let radius = if relative == 0.0 {
                half
            } else if relative.abs() >= half {
                0.0
            } else {
                (half * half - relative * relative).sqrt()
            };
            radius * 0.5
        };

        if layer_size < 0.0 {
            layer_y -= 1;
            layer_index -= 1;
            continue;
        }

        for _ in 0..max_leaf_nodes {
            let radial_distance =
                scale_width * f64::from(layer_size) * (f64::from(random.next_float()) + 0.328);
            let angle = f64::from(random.next_float()) * 2.0 * 3.14159;
            let leaf_x = (radial_distance * angle.sin() + f64::from(base_x) + 0.5) as i32;
            let leaf_z = (radial_distance * angle.cos() + f64::from(base_z) + 0.5) as i32;
            let leaf_node = [leaf_x, layer_y, leaf_z];
            let leaf_top = [leaf_x, layer_y + leaf_distance_limit, leaf_z];

            if check_big_tree_line(world, leaf_node, leaf_top) != -1 {
                continue;
            }

            let horizontal_distance = (f64::from((base_x - leaf_x).abs()).powi(2)
                + f64::from((base_z - leaf_z).abs()).powi(2))
            .sqrt();
            let branch_drop = horizontal_distance * branch_slope;
            let branch_y = if f64::from(layer_y) - branch_drop > f64::from(trunk_top_y) {
                trunk_top_y
            } else {
                (f64::from(layer_y) - branch_drop) as i32
            };
            let branch_start = [base_x, branch_y, base_z];
            if check_big_tree_line(world, branch_start, leaf_node) == -1 {
                leaf_nodes.push([leaf_x, layer_y, leaf_z, branch_y]);
            }
        }

        layer_y -= 1;
        layer_index -= 1;
    }

    // Leaf clusters are laid down before logs, matching the legacy generator.
    for node in &leaf_nodes {
        let [leaf_x, start_y, leaf_z, _branch_y] = *node;
        for offset_y in 0..leaf_distance_limit {
            let radius = if offset_y == 0 || offset_y == leaf_distance_limit - 1 {
                2.0_f64
            } else {
                3.0_f64
            };
            let extent = (radius + 0.618) as i32;
            for dx in -extent..=extent {
                for dz in -extent..=extent {
                    let distance = ((f64::from(dx.abs()) + 0.5).powi(2)
                        + (f64::from(dz.abs()) + 0.5).powi(2))
                    .sqrt();
                    if distance > radius {
                        continue;
                    }
                    let x = leaf_x + dx;
                    let y = start_y + offset_y;
                    let z = leaf_z + dz;
                    let existing = block_at_world(world, x, y, z);
                    if existing.is_air() || existing == BlockId::LEAVES {
                        set_global_world(world, x, y, z, BlockId::LEAVES);
                    }
                }
            }
        }
    }

    place_big_tree_line(
        world,
        [base_x, base_y, base_z],
        [base_x, trunk_top_y, base_z],
    );

    for node in &leaf_nodes {
        let [leaf_x, leaf_y, leaf_z, branch_y] = *node;
        if f64::from(leaf_y - base_y) >= f64::from(height_limit) * 0.2 {
            place_big_tree_line(world, [base_x, branch_y, base_z], [leaf_x, leaf_y, leaf_z]);
        }
    }
    true
}

/// Returns -1 when the line is clear; otherwise the distance to its first obstruction.
fn check_big_tree_line(world: &World, from: [i32; 3], to: [i32; 3]) -> i32 {
    let delta = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let mut major_axis = 0;
    for axis in 1..3 {
        if delta[axis].abs() > delta[major_axis].abs() {
            major_axis = axis;
        }
    }
    if delta[major_axis] == 0 {
        return -1;
    }

    let other_axes = match major_axis {
        0 => [2, 1],
        1 => [0, 2],
        _ => [0, 1],
    };
    let step = delta[major_axis].signum();
    let ratio_a = f64::from(delta[other_axes[0]]) / f64::from(delta[major_axis]);
    let ratio_b = f64::from(delta[other_axes[1]]) / f64::from(delta[major_axis]);
    let end = delta[major_axis] + step;
    let mut offset = 0;

    while offset != end {
        let mut point = [0; 3];
        point[major_axis] = from[major_axis] + offset;
        point[other_axes[0]] =
            (f64::from(from[other_axes[0]]) + f64::from(offset) * ratio_a) as i32;
        point[other_axes[1]] =
            (f64::from(from[other_axes[1]]) + f64::from(offset) * ratio_b) as i32;
        let block = block_at_world(world, point[0], point[1], point[2]);
        if !block.is_air() && block != BlockId::LEAVES {
            break;
        }
        offset += step;
    }
    if offset == end {
        -1
    } else {
        offset.abs()
    }
}

/// Places a log line including both endpoints, using the large-tree generator's
/// dominant-axis interpolation and half-block rounding.
fn place_big_tree_line(world: &mut World, from: [i32; 3], to: [i32; 3]) {
    let delta = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let mut major_axis = 0;
    for axis in 1..3 {
        if delta[axis].abs() > delta[major_axis].abs() {
            major_axis = axis;
        }
    }
    if delta[major_axis] == 0 {
        return;
    }

    let other_axes = match major_axis {
        0 => [2, 1],
        1 => [0, 2],
        _ => [0, 1],
    };
    let step = delta[major_axis].signum();
    let ratio_a = f64::from(delta[other_axes[0]]) / f64::from(delta[major_axis]);
    let ratio_b = f64::from(delta[other_axes[1]]) / f64::from(delta[major_axis]);
    let end = delta[major_axis] + step;
    let mut offset = 0;

    while offset != end {
        let mut point = [0; 3];
        point[major_axis] = (f64::from(from[major_axis] + offset) + 0.5).floor() as i32;
        point[other_axes[0]] =
            (f64::from(from[other_axes[0]]) + f64::from(offset) * ratio_a + 0.5).floor() as i32;
        point[other_axes[1]] =
            (f64::from(from[other_axes[1]]) + f64::from(offset) * ratio_b + 0.5).floor() as i32;
        let axis_metadata = match major_axis {
            0 => 4,
            2 => 8,
            _ => 0,
        };
        set_global_world_with_metadata(
            world,
            point[0],
            point[1],
            point[2],
            BlockId::LOG,
            axis_metadata,
        );
        offset += step;
    }
}

fn scatter_alpha_flower(
    world: &mut World,
    _position: ChunkPos,
    random: &mut JavaRandom,
    center_x: i32,
    center_y: i32,
    center_z: i32,
    plant: BlockId,
) {
    for _ in 0..64 {
        let x = center_x + random.next_int(8) as i32 - random.next_int(8) as i32;
        let y = center_y + random.next_int(4) as i32 - random.next_int(4) as i32;
        let z = center_z + random.next_int(8) as i32 - random.next_int(8) as i32;
        if block_at_world(world, x, y, z).is_air()
            && matches!(
                block_at_world(world, x, y - 1, z),
                BlockId::GRASS | BlockId::DIRT
            )
        {
            set_global_world(world, x, y, z, plant);
        }
    }
}

fn scatter_alpha_reeds(
    world: &mut World,
    _position: ChunkPos,
    random: &mut JavaRandom,
    center_x: i32,
    center_y: i32,
    center_z: i32,
) {
    for _ in 0..20 {
        let x = center_x + random.next_int(4) as i32 - random.next_int(4) as i32;
        let z = center_z + random.next_int(4) as i32 - random.next_int(4) as i32;
        if !block_at_world(world, x, center_y, z).is_air()
            || ![
                block_at_world(world, x - 1, center_y - 1, z),
                block_at_world(world, x + 1, center_y - 1, z),
                block_at_world(world, x, center_y - 1, z - 1),
                block_at_world(world, x, center_y - 1, z + 1),
            ]
            .iter()
            .any(|block| *block == BlockId::WATER_FLOWING || *block == BlockId::WATER_STILL)
        {
            continue;
        }
        let height_bound = random.next_int(3) + 1;
        let height = 2 + random.next_int(height_bound) as i32;
        for offset in 0..height {
            let target_y = center_y + offset;
            if block_at_world(world, x, target_y, z).is_air()
                && matches!(
                    block_at_world(world, x, target_y - 1, z),
                    BlockId::GRASS | BlockId::DIRT | BlockId::SAND | BlockId::SUGARCANE
                )
            {
                set_global_world(world, x, target_y, z, BlockId::SUGARCANE);
            }
        }
    }
}

fn scatter_alpha_pumpkin(
    world: &mut World,
    _position: ChunkPos,
    random: &mut JavaRandom,
    center_x: i32,
    center_y: i32,
    center_z: i32,
) {
    for _ in 0..64 {
        let x = center_x + random.next_int(8) as i32 - random.next_int(8) as i32;
        let y = center_y + random.next_int(4) as i32 - random.next_int(4) as i32;
        let z = center_z + random.next_int(8) as i32 - random.next_int(8) as i32;
        if block_at_world(world, x, y, z).is_air()
            && block_at_world(world, x, y - 1, z) == BlockId::GRASS
        {
            let target = BlockPos::new(x, y, z);
            world.set_block(target, BlockId::PUMPKIN);
            world.set_metadata(target, random.next_int(4) as u8);
        }
    }
}

fn can_place_alpha_cactus(world: &World, x: i32, y: i32, z: i32) -> bool {
    let current = block_at_world(world, x, y, z);
    if !current.is_air() && !current.is_fluid() {
        return false;
    }

    for (neighbor_x, neighbor_z) in [
        (x - 1, z),
        (x + 1, z),
        (x, z - 1),
        (x, z + 1),
    ] {
        if block_at_world(world, neighbor_x, y, neighbor_z).is_solid_for_player() {
            return false;
        }
    }

    matches!(
        block_at_world(world, x, y - 1, z),
        BlockId::CACTUS | BlockId::SAND
    )
}

fn scatter_alpha_cactus(
    world: &mut World,
    random: &mut JavaRandom,
    center_x: i32,
    center_y: i32,
    center_z: i32,
) {
    // dn.java's feature makes ten random attempts; px.java invokes that feature
    // ten times for each desert population chunk.
    for _ in 0..10 {
        let x = center_x + random.next_int(8) as i32 - random.next_int(8) as i32;
        let y = center_y + random.next_int(4) as i32 - random.next_int(4) as i32;
        let z = center_z + random.next_int(8) as i32 - random.next_int(8) as i32;

        if !block_at_world(world, x, y, z).is_air() {
            continue;
        }

        let height_bound = random.next_int(3) + 1;
        let height = 1 + random.next_int(height_bound) as i32;
        for offset in 0..height {
            let target_y = y + offset;
            if can_place_alpha_cactus(world, x, target_y, z) {
                set_global_world(world, x, target_y, z, BlockId::CACTUS);
            }
        }
    }
}

/// Matches Session.e(x,z): the top non-air block with a solid or fluid material,
/// returned as the first empty Y coordinate above it.
fn alpha_height_value(world: &World, x: i32, z: i32) -> i32 {
    (0..WORLD_HEIGHT as i32)
        .rev()
        .find(|&y| {
            let block = block_at_world(world, x, y, z);
            !block.is_air() && (block.is_solid_for_player() || block.is_fluid())
        })
        .map_or(-1, |y| y + 1)
}

fn try_place_alpha_snow(world: &mut World, x: i32, z: i32, temperature: f64) -> bool {
    let height = alpha_height_value(world, x, z);
    if height <= 0 || height >= WORLD_HEIGHT as i32 {
        return false;
    }

    let adjusted_temperature = temperature - f64::from(height - 64) / 64.0 * 0.3;
    if adjusted_temperature >= 0.5
        || !block_at_world(world, x, height, z).is_air()
    {
        return false;
    }

    let support = block_at_world(world, x, height - 1, z);
    // hb.r is the ice material. Alpha deliberately excludes it from snow support.
    if support.is_air()
        || support.is_fluid()
        || support == BlockId::ICE
        || !(support.blocks_sky_light() || support == BlockId::LEAVES)
    {
        return false;
    }

    set_global_world(world, x, height, z, BlockId::SNOW_LAYER);
    true
}

fn apply_alpha_snow_cover(
    world: &mut World,
    biomes: &AlphaBiomeSource,
    origin_x: i32,
    origin_z: i32,
) {
    for x in origin_x..origin_x + 16 {
        for z in origin_z..origin_z + 16 {
            let temperature = biomes.climate(i64::from(x), i64::from(z)).0;
            try_place_alpha_snow(world, x, z, temperature);
        }
    }
}

fn place_alpha_spring(
    world: &mut World,
    _position: ChunkPos,
    x: i32,
    y: i32,
    z: i32,
    fluid: BlockId,
) {
    if !(1..WORLD_HEIGHT as i32 - 1).contains(&y)
        || block_at_world(world, x, y + 1, z) != BlockId::STONE
        || block_at_world(world, x, y - 1, z) != BlockId::STONE
    {
        return;
    }
    let center = block_at_world(world, x, y, z);
    if center != BlockId::AIR && center != BlockId::STONE {
        return;
    }
    let sides = [
        block_at_world(world, x - 1, y, z),
        block_at_world(world, x + 1, y, z),
        block_at_world(world, x, y, z - 1),
        block_at_world(world, x, y, z + 1),
    ];
    let stone_count = sides
        .iter()
        .filter(|block| **block == BlockId::STONE)
        .count();
    let air_count = sides.iter().filter(|block| **block == BlockId::AIR).count();
    if stone_count == 3 && air_count == 1 {
        set_global_world(world, x, y, z, fluid);
    }
}

fn density_index(x: usize, y: usize, z: usize) -> usize {
    (x * DENSITY_XZ + z) * DENSITY_Y + y
}

fn density_at(density: &[f64], x: usize, y: usize, z: usize) -> f64 {
    density[density_index(x, y, z)]
}

fn interpolate_density(
    density: &[f64],
    x: usize,
    y: usize,
    z: usize,
    fx: f64,
    fy: f64,
    fz: f64,
) -> f64 {
    let a = lerp(
        density_at(density, x, y, z),
        density_at(density, x, y, z + 1),
        fz,
    );
    let b = lerp(
        density_at(density, x + 1, y, z),
        density_at(density, x + 1, y, z + 1),
        fz,
    );
    let c = lerp(
        density_at(density, x, y + 1, z),
        density_at(density, x, y + 1, z + 1),
        fz,
    );
    let d = lerp(
        density_at(density, x + 1, y + 1, z),
        density_at(density, x + 1, y + 1, z + 1),
        fz,
    );
    let low = lerp(a, b, fx);
    let high = lerp(c, d, fx);
    lerp(low, high, fy)
}

fn lerp(start: f64, end: f64, amount: f64) -> f64 {
    start + (end - start) * amount
}

#[allow(clippy::too_many_arguments)]
fn carve_lake(
    world: &mut World,
    _position: ChunkPos,
    random: &mut JavaRandom,
    center_x: i32,
    center_y: i32,
    center_z: i32,
    fluid: BlockId,
) -> bool {
    let origin_x = center_x - 8;
    let origin_y = center_y - 4;
    let origin_z = center_z - 8;
    let mut shape = [false; 16 * 16 * 8];
    let blobs = random.next_int(4) + 4;

    for _ in 0..blobs {
        let size_x = random.next_double() * 6.0 + 3.0;
        let size_y = random.next_double() * 4.0 + 2.0;
        let size_z = random.next_double() * 6.0 + 3.0;
        let blob_x = random.next_double() * (16.0 - size_x - 2.0) + 1.0 + size_x / 2.0;
        let blob_y = random.next_double() * (8.0 - size_y - 4.0) + 2.0 + size_y / 2.0;
        let blob_z = random.next_double() * (16.0 - size_z - 2.0) + 1.0 + size_z / 2.0;

        for x in 1..15 {
            for z in 1..15 {
                for y in 1..7 {
                    let dx = (x as f64 - blob_x) / (size_x / 2.0);
                    let dy = (y as f64 - blob_y) / (size_y / 2.0);
                    let dz = (z as f64 - blob_z) / (size_z / 2.0);
                    if dx * dx + dy * dy + dz * dz < 1.0 {
                        shape[(x * 16 + z) * 8 + y] = true;
                    }
                }
            }
        }
    }

    for x in 0..16 {
        for z in 0..16 {
            for y in 0..8 {
                let index = (x * 16 + z) * 8 + y;
                let inside = shape[index];
                let boundary = !inside
                    && ((x < 15 && shape[((x + 1) * 16 + z) * 8 + y])
                        || (x > 0 && shape[((x - 1) * 16 + z) * 8 + y])
                        || (z < 15 && shape[(x * 16 + z + 1) * 8 + y])
                        || (z > 0 && shape[(x * 16 + z - 1) * 8 + y])
                        || (y < 7 && shape[(x * 16 + z) * 8 + y + 1])
                        || (y > 0 && shape[(x * 16 + z) * 8 + y - 1]));
                if !boundary {
                    continue;
                }
                let existing = block_at_world(
                    world,
                    origin_x + x as i32,
                    origin_y + y as i32,
                    origin_z + z as i32,
                );
                if y >= 4 && existing.is_fluid() {
                    return false;
                }
                if y < 4 && !existing.is_solid_for_player() && existing != fluid {
                    return false;
                }
            }
        }
    }

    for x in 0..16 {
        for z in 0..16 {
            for y in 0..8 {
                if !shape[(x * 16 + z) * 8 + y] {
                    continue;
                }
                let world_x = origin_x + x as i32;
                let world_y = origin_y + y as i32;
                let world_z = origin_z + z as i32;
                if !(1..WORLD_HEIGHT as i32).contains(&world_y) {
                    continue;
                }
                set_global_world(
                    world,
                    world_x,
                    world_y,
                    world_z,
                    if y < 4 { fluid } else { BlockId::AIR },
                );
            }
        }
    }

    if fluid.is_water() {
        for x in 0..16 {
            for z in 0..16 {
                for y in 4..8 {
                    if !shape[(x * 16 + z) * 8 + y] {
                        continue;
                    }
                    let world_x = origin_x + x as i32;
                    let world_y = origin_y + y as i32;
                    let world_z = origin_z + z as i32;
                    if block_at_world(world, world_x, world_y - 1, world_z) != BlockId::DIRT {
                        continue;
                    }
                    let sky_visible = ((world_y + 1)..WORLD_HEIGHT as i32).all(|above_y| {
                        block_at_world(world, world_x, above_y, world_z).light_opacity() == 0
                    });
                    if sky_visible {
                        set_global_world(world, world_x, world_y - 1, world_z, BlockId::GRASS);
                    }
                }
            }
        }
    }
    true
}

fn consume_dungeon_loot(random: &mut JavaRandom) {
    for _ in 0..8 {
        let item_kind = random.next_int(11);
        let present = match item_kind {
            0 | 2 | 6 => true,
            1 | 3 | 4 | 5 => {
                let _stack_size = random.next_int(4) + 1;
                true
            }
            7 => random.next_int(100) == 0,
            8 => {
                if random.next_int(2) == 0 {
                    let _stack_size = random.next_int(4) + 1;
                    true
                } else {
                    false
                }
            }
            9 if random.next_int(10) == 0 => {
                let _record = random.next_int(2);
                true
            }
            9 => false,
            _ => false,
        };
        if present {
            let _slot = random.next_int(27);
        }
    }
}

fn carve_dungeon(
    world: &mut World,
    _position: ChunkPos,
    random: &mut JavaRandom,
    center_x: i32,
    center_y: i32,
    center_z: i32,
) -> bool {
    let height = 3;
    let radius_x = random.next_int(2) as i32 + 2;
    let radius_z = random.next_int(2) as i32 + 2;
    if center_y < 1 || center_y + height + 1 >= 128 {
        return false;
    }
    let min_x = center_x - radius_x - 1;
    let max_x = center_x + radius_x + 1;
    let min_z = center_z - radius_z - 1;
    let max_z = center_z + radius_z + 1;
    let mut openings = 0;
    for x in min_x..=max_x {
        for y in center_y - 1..=center_y + height + 1 {
            for z in min_z..=max_z {
                let boundary = x == min_x || x == max_x || z == min_z || z == max_z;
                let block = block_at_world(world, x, y, z);
                if y == center_y - 1 && !block.is_solid_for_player() {
                    return false;
                }
                if y == center_y + height + 1 && !block.is_solid_for_player() {
                    return false;
                }
                if boundary && y == center_y {
                    let above = block_at_world(world, x, y + 1, z);
                    if block.is_air() && above.is_air() {
                        openings += 1;
                    }
                }
            }
        }
    }
    if !(1..=5).contains(&openings) {
        return false;
    }

    for x in min_x..=max_x {
        for y in (center_y - 1..=center_y + height + 1).rev() {
            for z in min_z..=max_z {
                let boundary = x == min_x
                    || x == max_x
                    || z == min_z
                    || z == max_z
                    || y == center_y - 1
                    || y == center_y + height + 1;
                if boundary {
                    if y >= 0 && !block_at_world(world, x, y - 1, z).is_solid_for_player() {
                        set_global_world(world, x, y, z, BlockId::AIR);
                        continue;
                    }
                    if !block_at_world(world, x, y, z).is_solid_for_player() {
                        continue;
                    }
                    if y == center_y - 1 && random.next_int(4) != 0 {
                        set_global_world(world, x, y, z, BlockId::MOSS_STONE);
                    } else {
                        set_global_world(world, x, y, z, BlockId::COBBLESTONE);
                    }
                } else {
                    set_global_world(world, x, y, z, BlockId::AIR);
                }
            }
        }
    }

    for _ in 0..2 {
        for _ in 0..3 {
            let x = center_x + random.next_int((radius_x * 2 + 1) as u32) as i32 - radius_x;
            let z = center_z + random.next_int((radius_z * 2 + 1) as u32) as i32 - radius_z;
            if block_at_world(world, x, center_y, z).is_air() {
                let adjacent = [
                    block_at_world(world, x - 1, center_y, z),
                    block_at_world(world, x + 1, center_y, z),
                    block_at_world(world, x, center_y, z - 1),
                    block_at_world(world, x, center_y, z + 1),
                ]
                .iter()
                .filter(|block| block.is_solid_for_player())
                .count();
                if adjacent == 1 {
                    set_global_world(world, x, center_y, z, BlockId::CHEST);
                    consume_dungeon_loot(random);
                    break;
                }
            }
        }
    }
    let _spawner_mob = random.next_int(4);
    set_global_world(world, center_x, center_y, center_z, BlockId::MOB_SPAWNER);
    true
}

fn carve_clay(
    world: &mut World,
    _position: ChunkPos,
    random: &mut JavaRandom,
    center_x: i32,
    center_y: i32,
    center_z: i32,
    size: i32,
) {
    if block_at_world(world, center_x, center_y, center_z) != BlockId::SAND {
        return;
    }
    let angle = random.next_float() * core::f32::consts::PI;
    let sin = f64::from(crate::trig::sin(angle));
    let cos = f64::from(crate::trig::cos(angle));
    let x0 = f64::from(center_x + 8) + sin * f64::from(size) / 8.0;
    let x1 = f64::from(center_x + 8) - sin * f64::from(size) / 8.0;
    let z0 = f64::from(center_z + 8) + cos * f64::from(size) / 8.0;
    let z1 = f64::from(center_z + 8) - cos * f64::from(size) / 8.0;
    let y0 = f64::from(center_y + random.next_int(3) as i32 + 2);
    let y1 = f64::from(center_y + random.next_int(3) as i32 + 2);
    for step in 0..=size {
        let t = f64::from(step) / f64::from(size);
        let cx = x0 + (x1 - x0) * t;
        let cy = y0 + (y1 - y0) * t;
        let cz = z0 + (z1 - z0) * t;
        let sine = f64::from(crate::trig::sin(
            step as f32 * core::f32::consts::PI / size as f32,
        ));
        let width = (sine + 1.0) * (random.next_double() * f64::from(size) / 16.0) + 1.0;
        let half = width / 2.0;
        for x in (cx - half) as i32..=(cx + half) as i32 {
            for y in (cy - half) as i32..=(cy + half) as i32 {
                for z in (cz - half) as i32..=(cz + half) as i32 {
                    let dx = (f64::from(x) + 0.5 - cx) / half;
                    let dy = (f64::from(y) + 0.5 - cy) / half;
                    let dz = (f64::from(z) + 0.5 - cz) / half;
                    if dx * dx + dy * dy + dz * dz < 1.0
                        && block_at_world(world, x, y, z) == BlockId::SAND
                    {
                        set_global_world(world, x, y, z, BlockId::CLAY);
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn carve_ore_vein(
    world: &mut World,
    _position: ChunkPos,
    random: &mut JavaRandom,
    start_x: i32,
    start_y: i32,
    start_z: i32,
    ore: BlockId,
    size: u32,
) {
    let angle = random.next_float() * core::f32::consts::PI;
    let sin = f64::from(crate::trig::sin(angle));
    let cos = f64::from(crate::trig::cos(angle));
    let length = f64::from(size);
    let x0 = f64::from(start_x + 8) + sin * length / 8.0;
    let x1 = f64::from(start_x + 8) - sin * length / 8.0;
    let z0 = f64::from(start_z + 8) + cos * length / 8.0;
    let z1 = f64::from(start_z + 8) - cos * length / 8.0;
    let y0 = f64::from(start_y + random.next_int(3) as i32 + 2);
    let y1 = f64::from(start_y + random.next_int(3) as i32 + 2);
    for step in 0..=size {
        let t = f64::from(step) / f64::from(size);
        let cx = x0 + (x1 - x0) * t;
        let cy = y0 + (y1 - y0) * t;
        let cz = z0 + (z1 - z0) * t;
        let radius_random = random.next_double() * length / 16.0;
        let sine = f64::from(crate::trig::sin(
            step as f32 * core::f32::consts::PI / size as f32,
        ));
        let radius = (sine + 1.0) * radius_random + 1.0;
        let half = radius / 2.0;
        for x in (cx - half) as i32..=(cx + half) as i32 {
            for y in (cy - half) as i32..=(cy + half) as i32 {
                for z in (cz - half) as i32..=(cz + half) as i32 {
                    let dx = (f64::from(x) + 0.5 - cx) / half;
                    let dy = (f64::from(y) + 0.5 - cy) / half;
                    let dz = (f64::from(z) + 0.5 - cz) / half;
                    if dx * dx + dy * dy + dz * dz < 1.0
                        && block_at_world(world, x, y, z) == BlockId::STONE
                    {
                        set_global_world(world, x, y, z, ore);
                    }
                }
            }
        }
    }
}

fn block_at(chunk: &Chunk, position: ChunkPos, x: i32, y: i32, z: i32) -> BlockId {
    let Some(local) = world_to_local(position, x, y, z) else {
        return BlockId::AIR;
    };
    chunk.get_block(local)
}

fn target_contains(position: ChunkPos, x: i32, z: i32) -> bool {
    x.div_euclid(16) == position.x && z.div_euclid(16) == position.z
}

fn world_to_local(position: ChunkPos, x: i32, y: i32, z: i32) -> Option<LocalBlockPos> {
    if !(0..128).contains(&y) || !target_contains(position, x, z) {
        return None;
    }
    LocalBlockPos::new(x.rem_euclid(16) as u8, y as u8, z.rem_euclid(16) as u8)
}

fn block_at_world(world: &World, x: i32, y: i32, z: i32) -> BlockId {
    world
        .get_block(BlockPos::new(x, y, z))
        .unwrap_or(BlockId::AIR)
}

fn set_global_world(world: &mut World, x: i32, y: i32, z: i32, block: BlockId) {
    set_global_world_with_metadata(world, x, y, z, block, 0);
}

fn set_global_world_with_metadata(
    world: &mut World,
    x: i32,
    y: i32,
    z: i32,
    block: BlockId,
    metadata: u8,
) {
    let position = BlockPos::new(x, y, z);
    world.set_block(position, block);
    world.set_metadata(position, metadata);
}

#[cfg(test)]
mod tests {
    use super::WorldGenerator;
    use crate::block::BlockId;
    use crate::chunk::Chunk;
    use crate::coordinates::{BlockPos, ChunkPos, LocalBlockPos};
    use crate::world::World;

    #[test]
    fn alpha_oak_feature_places_a_trunk_and_canopy_on_grass() {
        let position = ChunkPos::new(0, 0);
        let mut chunk = Chunk::new(position);
        for x in 4..=12 {
            for z in 4..=12 {
                chunk.set_block(
                    LocalBlockPos::new(x, 63, z).expect("valid soil"),
                    BlockId::GRASS,
                );
            }
        }
        let mut world = World::new();
        world.insert_chunk(chunk);
        let mut random = crate::rng::JavaRandom::new(42);
        assert!(super::grow_alpha_oak_tree(
            &mut world,
            position,
            &mut random,
            8,
            64,
            8,
        ));
        let grown = world.get_chunk(position).expect("oak chunk still loaded");
        assert_eq!(
            grown.get_block(LocalBlockPos::new(8, 64, 8).unwrap()),
            BlockId::LOG
        );
        assert!((0..16).any(|x| (0..16).any(|z| {
            grown.get_block(LocalBlockPos::new(x, 68, z).unwrap()) == BlockId::LEAVES
        })));
    }

    #[test]
    fn alpha_big_tree_builds_a_trunk_and_leaf_nodes() {
        let mut world = World::new();
        let position = ChunkPos::new(0, 0);
        let mut chunk = Chunk::new(position);
        for x in 0..16 {
            for z in 0..16 {
                chunk.set_block(
                    LocalBlockPos::new(x, 63, z).expect("valid soil coordinate"),
                    BlockId::GRASS,
                );
            }
        }
        world.insert_chunk(chunk);
        let mut population_random = crate::rng::JavaRandom::new(42);
        assert!(super::grow_alpha_big_tree(
            &mut world,
            &mut population_random,
            8,
            64,
            8,
        ));
        assert_eq!(world.get_block(BlockPos::new(8, 64, 8)), Some(BlockId::LOG));
        let grown = world
            .get_chunk(position)
            .expect("big-tree chunk still loaded");
        assert!(
            grown
                .to_raw_bytes()
                .into_iter()
                .any(|block| block == BlockId::LEAVES.raw()),
            "large tree should place leaf blocks"
        );
    }

    #[test]
    fn generation_overlay_preserves_existing_player_blocks() {
        let mut existing = World::new();
        let position = ChunkPos::new(0, 0);
        let marker = BlockPos::new(3, 70, 5);
        existing.ensure_chunk(position);
        existing.set_block(marker, BlockId::DIAMOND_BLOCK);

        let generated =
            WorldGenerator::new(777).generate_area_with_existing(position, 0, &existing);
        assert_eq!(
            generated.get_block(marker),
            Some(BlockId::DIAMOND_BLOCK),
            "existing world data must override newly sampled terrain"
        );
    }

    #[test]
    fn large_tree_branch_logs_store_their_axis_metadata() {
        let mut world = World::new();
        world.insert_chunk(Chunk::new(ChunkPos::new(0, 0)));
        super::place_big_tree_line(&mut world, [3, 70, 4], [8, 70, 4]);
        assert_eq!(world.get_block(BlockPos::new(5, 70, 4)), Some(BlockId::LOG));
        assert_eq!(world.get_metadata(BlockPos::new(5, 70, 4)), Some(4));
    }

    #[test]
    fn population_feature_writes_cross_chunk_boundaries() {
        let mut world = crate::world::World::new();
        let left = ChunkPos::new(0, 0);
        let right = ChunkPos::new(1, 0);
        world.insert_chunk(Chunk::new(left));
        world.insert_chunk(Chunk::new(right));

        super::set_global_world(&mut world, 16, 40, 7, BlockId::LOG);
        assert_eq!(
            world.get_block(BlockPos::new(16, 40, 7)),
            Some(BlockId::LOG)
        );
    }

    #[test]
    fn generated_area_prepares_neighbouring_population_chunks() {
        let generator = WorldGenerator::new(20261212);
        let center = ChunkPos::new(0, 0);
        let area = generator.generate_area(center, 1);
        assert_eq!(area.loaded_chunk_count(), 9);
        for position in [
            ChunkPos::new(-1, -1),
            ChunkPos::new(-1, 0),
            ChunkPos::new(0, 1),
            ChunkPos::new(1, 1),
        ] {
            assert!(area.get_chunk(position).is_some());
        }
    }

    #[test]
    fn desert_cactus_requires_sand_and_clear_horizontal_sides() {
        let mut world = World::new();
        let chunk_position = ChunkPos::new(0, 0);
        world.insert_chunk(Chunk::new(chunk_position));
        world.set_block(BlockPos::new(8, 60, 8), BlockId::SAND);

        assert!(super::can_place_alpha_cactus(&world, 8, 61, 8));
        world.set_block(BlockPos::new(9, 61, 8), BlockId::STONE);
        assert!(!super::can_place_alpha_cactus(&world, 8, 61, 8));
        world.set_block(BlockPos::new(9, 61, 8), BlockId::AIR);
        world.set_block(BlockPos::new(8, 60, 8), BlockId::DIRT);
        assert!(!super::can_place_alpha_cactus(&world, 8, 61, 8));
    }

    #[test]
    fn alpha_snow_cover_uses_temperature_altitude_and_excludes_ice() {
        let mut world = World::new();
        let chunk_position = ChunkPos::new(0, 0);
        world.insert_chunk(Chunk::new(chunk_position));
        world.set_block(BlockPos::new(4, 63, 4), BlockId::GRASS);

        assert!(super::try_place_alpha_snow(&mut world, 4, 4, 0.2));
        assert_eq!(
            world.get_block(BlockPos::new(4, 64, 4)),
            Some(BlockId::SNOW_LAYER)
        );

        world.set_block(BlockPos::new(5, 63, 5), BlockId::GRASS);
        assert!(!super::try_place_alpha_snow(&mut world, 5, 5, 0.8));
        assert_eq!(
            world.get_block(BlockPos::new(5, 64, 5)),
            Some(BlockId::AIR)
        );

        world.set_block(BlockPos::new(6, 63, 6), BlockId::ICE);
        assert!(!super::try_place_alpha_snow(&mut world, 6, 6, 0.1));
    }

    #[test]
    fn alpha_density_is_deterministic_for_a_fixed_seed() {
        let one = WorldGenerator::new(123456).generate_chunk(ChunkPos::new(-2, 3));
        let two = WorldGenerator::new(123456).generate_chunk(ChunkPos::new(-2, 3));
        assert_eq!(one.to_raw_bytes(), two.to_raw_bytes());
    }

    #[test]
    fn different_seeds_change_the_density_field() {
        let one = WorldGenerator::new(1).generate_chunk(ChunkPos::new(0, 0));
        let two = WorldGenerator::new(2).generate_chunk(ChunkPos::new(0, 0));
        assert_ne!(one.to_raw_bytes(), two.to_raw_bytes());
    }

    #[test]
    fn generated_chunk_has_bedrock_and_a_registered_surface() {
        let generator = WorldGenerator::new(77);
        let chunk = generator.generate_chunk(ChunkPos::new(0, 0));
        for x in 0..16 {
            for z in 0..16 {
                let bedrock = chunk.get_block(LocalBlockPos::new(x, 0, z).unwrap());
                assert_eq!(bedrock, BlockId::BEDROCK);
                let top = (1..128)
                    .rev()
                    .find(|&y| {
                        let block = chunk.get_block(LocalBlockPos::new(x, y, z).unwrap());
                        !block.is_air() && !block.is_fluid()
                    })
                    .unwrap();
                let top_block = chunk.get_block(LocalBlockPos::new(x, top, z).unwrap());
                assert!(top_block.has_alpha_block_definition());
            }
        }
    }

    #[test]
    fn chunk_height_map_matches_absolute_terrain_height_queries() {
        let generator = WorldGenerator::new(314159);
        let position = ChunkPos::new(-3, 5);
        let heights = generator.terrain_height_map(position);
        for (x, z) in [(0_usize, 0_usize), (7, 12), (15, 15), (4, 9)] {
            let world_x = i64::from(position.x) * 16 + x as i64;
            let world_z = i64::from(position.z) * 16 + z as i64;
            assert_eq!(
                heights[x * 16 + z],
                generator.terrain_height(world_x, world_z)
            );
        }
    }

    #[test]
    fn generated_column_height_is_within_world_limits() {
        let generator = WorldGenerator::new(99);
        for (x, z) in [(0, 0), (-1, 8), (120, -90)] {
            let height = generator.terrain_height(x, z);
            assert!((1..128).contains(&height));
        }
    }

    #[test]
    fn clay_deposits_only_replace_sand_blocks() {
        let position = ChunkPos::new(0, 0);
        let mut chunk = Chunk::new(position);
        for x in 0..16 {
            for z in 0..16 {
                for y in 60..=80 {
                    chunk.set_block(LocalBlockPos::new(x, y, z).unwrap(), BlockId::SAND);
                }
            }
        }
        let protected = LocalBlockPos::new(8, 66, 8).unwrap();
        chunk.set_block(protected, BlockId::STONE);
        let mut world = crate::world::World::new();
        world.insert_chunk(chunk);
        let mut random = crate::rng::JavaRandom::new(9876);
        super::carve_clay(&mut world, position, &mut random, 0, 64, 0, 32);
        let chunk = world
            .get_chunk(position)
            .expect("clay chunk remains loaded");
        assert_eq!(chunk.get_block(protected), BlockId::STONE);
        let clay_count = chunk
            .to_raw_bytes()
            .into_iter()
            .filter(|block| *block == BlockId::CLAY.raw())
            .count();
        assert!(clay_count > 0, "clay population should replace some sand");
    }

    #[test]
    fn cave_source_streams_replay_deterministically_for_a_target_chunk() {
        let generator = WorldGenerator::new(1);
        let one = generator.generate_chunk(ChunkPos::new(0, 0));
        let two = generator.generate_chunk(ChunkPos::new(0, 0));
        assert_eq!(one.to_raw_bytes(), two.to_raw_bytes());
    }

    #[test]
    fn generated_area_contains_the_requested_chunk_square() {
        let world = WorldGenerator::new(8).generate_area(ChunkPos::new(-1, 2), 2);
        assert_eq!(world.loaded_chunk_count(), 25);
        assert!(world.get_chunk(ChunkPos::new(-3, 0)).is_some());
        assert!(world.get_chunk(ChunkPos::new(1, 4)).is_some());
    }
}
