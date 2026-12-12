//! JNI bridge between Android OpenGL and the persistent Rust world.
//! Streaming preparations run on a background caller and publish only validated world snapshots.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jfloat, jfloatArray, jint, jintArray, jlong, JNI_FALSE, JNI_TRUE};
use jni::JNIEnv;

use crate::block::BlockId;
use crate::coordinates::{BlockPos, ChunkPos, LocalBlockPos};
use crate::lighting::{propagate_lighting, LightingMap};
use crate::mesh::{build_chunk_mesh_with_lighting, BlockFace, BlockTextureMap};
use crate::nbt::{Tag, TagType};
use crate::nibble::NibbleArray;
use crate::physics::{PlayerPhysics, PLAYER_EYE_HEIGHT};
use crate::storage::{LegacyWorldStore, StoredChunk, WorldMetadata, HEIGHT_MAP_LENGTH};
use crate::texture::{TextureAtlas, TextureCatalog};
use crate::world::World;
use crate::worldgen::WorldGenerator;
use crate::{CHUNK_SIZE, WORLD_HEIGHT};

struct WorldSession {
    store: LegacyWorldStore,
    metadata: WorldMetadata,
    generator: WorldGenerator,
    center: ChunkPos,
    radius: i32,
    world: World,
    lighting: LightingMap,
    /// Incremented whenever terrain changes; mesh workers reject stale light snapshots.
    world_revision: u64,
    lighting_revision: u64,
    player: PlayerPhysics,
    fluid_queue: BTreeSet<(i32, i32, i32)>,
    fluid_tick_counter: u8,
}

impl WorldSession {
    fn open(path: PathBuf, requested_seed: i64, radius: i32) -> Result<Self, String> {
        let store = LegacyWorldStore::new(path);
        let loaded_metadata = store.load_metadata().map_err(|error| error.to_string())?;
        let seed = loaded_metadata
            .as_ref()
            .map(|metadata| metadata.random_seed)
            .unwrap_or(requested_seed);
        let generator = WorldGenerator::new(seed);

        let metadata = if let Some(metadata) = loaded_metadata {
            metadata
        } else {
            let spawn = find_spawn(&generator);
            WorldMetadata::new(seed, spawn)
        };

        let player = metadata
            .player
            .as_ref()
            .and_then(parse_player)
            .unwrap_or_else(|| {
                PlayerPhysics::new(
                    f64::from(metadata.spawn.x) + 0.5,
                    f64::from(metadata.spawn.y),
                    f64::from(metadata.spawn.z) + 0.5,
                )
            });

        let center = player.chunk_position();
        let radius = radius.clamp(1, 4);
        let mut session = Self {
            store,
            metadata,
            generator,
            center,
            radius,
            world: World::new(),
            lighting: BTreeMap::new(),
            world_revision: 0,
            lighting_revision: 0,
            player,
            fluid_queue: BTreeSet::new(),
            fluid_tick_counter: 0,
        };
        session.load_area(center)?;
        seed_nearby_water(&mut session);
        let updated_player_tags = player_tags(&session.player, session.metadata.player.as_ref());
        session.metadata.player = Some(updated_player_tags);
        Ok(session)
    }

    fn load_area(&mut self, center: ChunkPos) -> Result<(), String> {
        let min_x = center.x.saturating_sub(self.radius);
        let max_x = center.x.saturating_add(self.radius);
        let min_z = center.z.saturating_sub(self.radius);
        let max_z = center.z.saturating_add(self.radius);

        // Load persisted chunks before population so new neighbouring features see the real
        // world state and cannot overwrite player-built blocks with freshly generated terrain.
        for x in min_x..=max_x {
            for z in min_z..=max_z {
                let position = ChunkPos::new(x, z);
                if self.world.get_chunk(position).is_some() {
                    continue;
                }
                if let Some(stored) = self.store.load_chunk(position).map_err(|e| e.to_string())? {
                    self.world.insert_chunk(stored.chunk);
                }
            }
        }

        let generated =
            self.generator
                .generate_area_with_existing(center, self.radius, &self.world);
        for x in min_x..=max_x {
            for z in min_z..=max_z {
                let position = ChunkPos::new(x, z);
                let chunk = generated
                    .get_chunk(position)
                    .cloned()
                    .ok_or_else(|| format!("generated area is missing chunk {position:?}"))?;
                self.world.insert_chunk(chunk);
            }
        }
        self.center = center;
        self.lighting = propagate_lighting(&self.world);
        self.lighting_revision = self.world_revision;
        Ok(())
    }

    fn save_chunk_with_lighting(
        &self,
        position: ChunkPos,
        lighting: &LightingMap,
    ) -> Result<(), String> {
        let Some(chunk) = self.world.get_chunk(position).cloned() else {
            return Ok(());
        };

        let mut stored = self
            .store
            .load_chunk(position)
            .map_err(|error| error.to_string())?
            .unwrap_or_else(|| StoredChunk::new(position));
        stored.chunk = chunk;
        update_chunk_metadata(&mut stored, self.metadata.time);
        if let Some(chunk_lighting) = lighting.get(&position) {
            stored.write_nibble_array("SkyLight", chunk_lighting.sky.clone());
            stored.write_nibble_array("BlockLight", chunk_lighting.block.clone());
        }
        self.store
            .save_chunk(&stored)
            .map_err(|error| error.to_string())
    }

    fn save_world(&mut self) -> Result<(), String> {
        self.lighting = propagate_lighting(&self.world);
        self.lighting_revision = self.world_revision;
        let positions: Vec<_> = self.world.chunk_positions().collect();
        for position in positions {
            self.save_chunk_with_lighting(position, &self.lighting)?;
        }

        let updated_player_tags = player_tags(&self.player, self.metadata.player.as_ref());
        self.metadata.player = Some(updated_player_tags);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
            .min(i64::MAX as u128) as i64;
        self.metadata.last_played = now;
        self.store
            .save_metadata(&self.metadata)
            .map_err(|error| error.to_string())
    }

    fn packed_positions(&self) -> Vec<i32> {
        let mut positions = Vec::with_capacity(self.world.loaded_chunk_count() * 2);
        for position in self.world.chunk_positions() {
            positions.push(position.x);
            positions.push(position.z);
        }
        positions
    }

    fn player_state(&self) -> [f32; 9] {
        [
            self.player.x as f32,
            self.player.y as f32,
            self.player.z as f32,
            self.player.yaw,
            self.player.pitch,
            if self.player.on_ground { 1.0 } else { 0.0 },
            self.player.velocity_x as f32,
            self.player.velocity_y as f32,
            self.player.velocity_z as f32,
        ]
    }
}

struct RenderAssets {
    _catalog: TextureCatalog,
    atlas: TextureAtlas,
    texture_map: BlockTextureMap,
}

static WORLD_SESSION: OnceLock<Mutex<Option<WorldSession>>> = OnceLock::new();
static RENDER_ASSETS: OnceLock<Result<RenderAssets, String>> = OnceLock::new();

fn world_session() -> &'static Mutex<Option<WorldSession>> {
    WORLD_SESSION.get_or_init(|| Mutex::new(None))
}

fn render_assets() -> Result<&'static RenderAssets, String> {
    match RENDER_ASSETS.get_or_init(|| {
        let catalog = TextureCatalog::load_embedded().map_err(|e| e.to_string())?;
        let atlas = TextureAtlas::embedded_blocks(&catalog).map_err(|e| e.to_string())?;
        let mut map = BlockTextureMap::new(0);

        // Tile numbers follow the Alpha block subclasses and the 16x16 atlas layout.
        map.set(BlockId::STONE, 1);
        map.set(BlockId::DIRT, 2);
        map.set(BlockId::BEDROCK, 17);
        map.set(BlockId::COBBLESTONE, 16);
        map.set(BlockId::PLANKS, 4);
        map.set(BlockId::SAND, 18);
        map.set(BlockId::GRAVEL, 19);
        map.set(BlockId::GOLD_ORE, 32);
        map.set(BlockId::IRON_ORE, 33);
        map.set(BlockId::COAL_ORE, 34);
        map.set(BlockId::LEAVES, 52);
        map.set(BlockId::SPONGE, 48);
        map.set(BlockId::GLASS, 49);
        map.set(BlockId::WOOL, 64);
        map.set(BlockId::MOB_SPAWNER, 65);
        map.set(BlockId::REDSTONE_ORE, 51);
        map.set(BlockId::GLOWING_REDSTONE_ORE, 51);
        map.set(BlockId::GOLD_BLOCK, 39);
        map.set(BlockId::IRON_BLOCK, 38);
        map.set(BlockId::BRICKS, 7);
        map.set(BlockId::BOOKSHELF, 35);
        map.set_face(BlockId::TNT, BlockFace::Top, 9);
        map.set_face(BlockId::TNT, BlockFace::Bottom, 10);
        for face in [
            BlockFace::East,
            BlockFace::West,
            BlockFace::South,
            BlockFace::North,
        ] {
            map.set_face(BlockId::TNT, face, 8);
        }
        map.set_face(BlockId::BOOKSHELF, BlockFace::Top, 4);
        map.set_face(BlockId::BOOKSHELF, BlockFace::Bottom, 4);
        for face in [
            BlockFace::East,
            BlockFace::West,
            BlockFace::South,
            BlockFace::North,
        ] {
            map.set_face(BlockId::BOOKSHELF, face, 35);
        }
        map.set(BlockId::MOSS_STONE, 36);
        map.set(BlockId::OBSIDIAN, 37);
        map.set(BlockId::DIAMOND_ORE, 50);
        map.set(BlockId::DIAMOND_BLOCK, 40);
        map.set(BlockId::FURNACE, 45);
        map.set(BlockId::LIT_FURNACE, 45);
        map.set(BlockId::CHEST, 26);
        map.set(BlockId::CRAFTING_TABLE, 59);
        map.set(BlockId::STONE_PRESSURE_PLATE, 1);
        map.set(BlockId::WOODEN_PRESSURE_PLATE, 4);
        map.set(BlockId::STONE_BUTTON, 1);
        map.set(BlockId::REDSTONE_TORCH_OFF, 115);
        map.set(BlockId::REDSTONE_TORCH_ON, 99);
        for block in [BlockId::FURNACE, BlockId::LIT_FURNACE] {
            map.set_face(block, BlockFace::Top, 1);
            map.set_face(block, BlockFace::Bottom, 1);
        }
        map.set(BlockId::ICE, 67);
        map.set(BlockId::SNOW_BLOCK, 66);
        map.set(BlockId::CLAY, 72);
        map.set(BlockId::JUKEBOX, 74);
        map.set(BlockId::PUMPKIN, 102);
        map.set(BlockId::JACK_O_LANTERN, 102);
        map.set(BlockId::NETHERRACK, 103);
        map.set(BlockId::SOUL_SAND, 104);
        map.set(BlockId::GLOWSTONE, 105);
        map.set(BlockId::SAPLING, 15);
        map.set(BlockId::DANDELION, 13);
        map.set(BlockId::ROSE, 12);
        map.set(BlockId::BROWN_MUSHROOM, 29);
        map.set(BlockId::RED_MUSHROOM, 28);
        map.set(BlockId::TORCH, 80);
        map.set(BlockId::FIRE, 31);
        map.set(BlockId::OAK_STAIRS, 4);
        map.set(BlockId::COBBLESTONE_STAIRS, 16);
        map.set(BlockId::SLAB, 6);
        map.set(BlockId::FARMLAND, 87);
        map.set(BlockId::CROPS, 88);
        map.set(BlockId::SUGARCANE, 73);
        map.set(BlockId::FENCE, 4);
        map.set(BlockId::LADDER, 83);
        map.set(BlockId::CACTUS, 70);
        map.set(BlockId::RAIL, 128);
        map.set(BlockId::WOODEN_DOOR, 97);
        map.set(BlockId::IRON_DOOR, 98);

        map.set_face(BlockId::GRASS, BlockFace::Top, 0);
        map.set_face(BlockId::GRASS, BlockFace::Bottom, 2);
        for face in [
            BlockFace::East,
            BlockFace::West,
            BlockFace::South,
            BlockFace::North,
        ] {
            map.set_face(BlockId::GRASS, face, 3);
        }

        map.set_face(BlockId::LOG, BlockFace::Top, 21);
        map.set_face(BlockId::LOG, BlockFace::Bottom, 21);
        for face in [
            BlockFace::East,
            BlockFace::West,
            BlockFace::South,
            BlockFace::North,
        ] {
            map.set_face(BlockId::LOG, face, 20);
        }

        for block in [BlockId::DOUBLE_SLAB] {
            map.set_face(block, BlockFace::Top, 6);
            map.set_face(block, BlockFace::Bottom, 6);
            for face in [
                BlockFace::East,
                BlockFace::West,
                BlockFace::South,
                BlockFace::North,
            ] {
                map.set_face(block, face, 5);
            }
        }

        for (block, top, side) in [
            (BlockId::WATER_FLOWING, 205, 206),
            (BlockId::WATER_STILL, 205, 206),
            (BlockId::LAVA_FLOWING, 237, 238),
            (BlockId::LAVA_STILL, 237, 238),
        ] {
            map.set_face(block, BlockFace::Top, top);
            map.set_face(block, BlockFace::Bottom, top);
            for face in [
                BlockFace::East,
                BlockFace::West,
                BlockFace::South,
                BlockFace::North,
            ] {
                map.set_face(block, face, side);
            }
            map.set_occludes(block, false);
        }
        map.set_occludes(BlockId::GLASS, false);
        map.set_occludes(BlockId::LEAVES, false);

        Ok(RenderAssets {
            _catalog: catalog,
            atlas,
            texture_map: map,
        })
    }) {
        Ok(assets) => Ok(assets),
        Err(error) => Err(error.clone()),
    }
}

/// Builds a new streaming window off the simulation/render locks.
/// Terrain generation, disk reads, lighting and stale-chunk saves all happen on the caller's
/// worker thread; the live session is locked only to take a snapshot and publish the result.
fn chunk_within_window(position: ChunkPos, center: ChunkPos, radius: i32) -> bool {
    let radius = radius.max(0);
    position.x >= center.x.saturating_sub(radius)
        && position.x <= center.x.saturating_add(radius)
        && position.z >= center.z.saturating_sub(radius)
        && position.z <= center.z.saturating_add(radius)
}

fn stream_world_to(center: ChunkPos) -> Result<(ChunkPos, Vec<i32>), String> {
    let center = ChunkPos::new(
        center.x.clamp(-100_000, 100_000),
        center.z.clamp(-100_000, 100_000),
    );

    let (
        store_root,
        generator,
        radius,
        base_center,
        base_revision,
        mut world_snapshot,
        old_lighting,
        world_time,
    ) = {
        let guard = world_session()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(session) = guard.as_ref() else {
            return Err("world is not initialized".to_owned());
        };
        if center == session.center {
            return Ok((session.center, session.packed_positions()));
        }
        (
            session.store.root().to_path_buf(),
            session.generator.clone(),
            session.radius,
            session.center,
            session.world_revision,
            session.world.clone(),
            session.lighting.clone(),
            session.metadata.time,
        )
    };

    let store = LegacyWorldStore::new(store_root);
    let min_x = center.x.saturating_sub(radius);
    let max_x = center.x.saturating_add(radius);
    let min_z = center.z.saturating_sub(radius);
    let max_z = center.z.saturating_add(radius);

    // Load persisted chunks outside the session lock before population. Existing player
    // edits remain authoritative and neighbouring Alpha features can still cross chunk edges.
    for x in min_x..=max_x {
        for z in min_z..=max_z {
            let position = ChunkPos::new(x, z);
            if world_snapshot.get_chunk(position).is_some() {
                continue;
            }
            if let Some(stored) = store
                .load_chunk(position)
                .map_err(|error| error.to_string())?
            {
                world_snapshot.insert_chunk(stored.chunk);
            }
        }
    }

    let generated = generator.generate_area_with_existing(center, radius, &world_snapshot);
    let new_lighting = propagate_lighting(&generated);

    let stale_chunks: Vec<_> = world_snapshot
        .chunk_positions()
        .filter(|position| {
            position.x < min_x || position.x > max_x || position.z < min_z || position.z > max_z
        })
        .filter_map(|position| {
            world_snapshot
                .get_chunk(position)
                .cloned()
                .map(|chunk| (position, chunk))
        })
        .collect();

    let packed_positions = {
        let mut guard = world_session()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(session) = guard.as_mut() else {
            return Err("world was closed while streaming".to_owned());
        };

        // If the player moved again or block edits happened while generation was running,
        // discard this stale preparation. The renderer will request the newest center.
        let player_chunk = session.player.chunk_position();
        let player_inside_new_window = chunk_within_window(player_chunk, center, radius);
        if session.center != base_center
            || session.world_revision != base_revision
            || !player_inside_new_window
        {
            return Ok((session.center, session.packed_positions()));
        }

        session.world = generated;
        session.lighting = new_lighting;
        session.center = center;
        session.world_revision = session.world_revision.wrapping_add(1);
        session.lighting_revision = session.world_revision;
        session.packed_positions()
    };

    // Save chunks that left the active window after publication, without blocking player ticks.
    for (position, chunk) in stale_chunks {
        let mut stored = store
            .load_chunk(position)
            .map_err(|error| error.to_string())?
            .unwrap_or_else(|| StoredChunk::new(position));
        stored.chunk = chunk;
        update_chunk_metadata(&mut stored, world_time);
        if let Some(light) = old_lighting.get(&position) {
            stored.write_nibble_array("SkyLight", light.sky.clone());
            stored.write_nibble_array("BlockLight", light.block.clone());
        }
        // Streaming has already been published. A disk write failure must not make the
        // renderer think the world swap failed; the next normal save retries persistence.
        let _ = store.save_chunk(&stored);
    }

    Ok((center, packed_positions))
}

fn find_spawn(generator: &WorldGenerator) -> BlockPos {
    let mut height_maps = BTreeMap::new();
    for radius in 0..=96_i32 {
        for x in -radius..=radius {
            for z in -radius..=radius {
                if radius > 0 && x.abs() != radius && z.abs() != radius {
                    continue;
                }
                let chunk_position = ChunkPos::new(x.div_euclid(16), z.div_euclid(16));
                let heights = height_maps
                    .entry(chunk_position)
                    .or_insert_with(|| generator.terrain_height_map(chunk_position));
                let local_x = x.rem_euclid(16) as usize;
                let local_z = z.rem_euclid(16) as usize;
                let height = heights[local_x * CHUNK_SIZE + local_z];
                if height > 66 && height < WORLD_HEIGHT as i32 - 3 {
                    return BlockPos::new(x, height + 1, z);
                }
            }
        }
    }
    BlockPos::new(0, 66, 0)
}

fn parse_player(tags: &BTreeMap<String, Tag>) -> Option<PlayerPhysics> {
    let pos = numeric_list(tags.get("Pos")?)?;
    if pos.len() != 3 {
        return None;
    }
    let mut player = PlayerPhysics::new(pos[0], pos[1] - PLAYER_EYE_HEIGHT, pos[2]);

    if let Some(motion) = tags.get("Motion").and_then(numeric_list) {
        if motion.len() == 3 {
            player.velocity_x = motion[0];
            player.velocity_y = motion[1];
            player.velocity_z = motion[2];
        }
    }
    if let Some(rotation) = tags.get("Rotation").and_then(numeric_list) {
        if rotation.len() == 2 {
            player.yaw = rotation[0] as f32;
            player.pitch = rotation[1] as f32;
        }
    }
    if let Some(Tag::Short(health)) = tags.get("Health") {
        player.health = f32::from(*health).clamp(0.0, 20.0);
    }
    if let Some(Tag::Byte(on_ground)) = tags.get("OnGround") {
        player.on_ground = *on_ground != 0;
    }
    if let Some(Tag::Float(fall_distance)) = tags.get("FallDistance") {
        player.fall_distance = *fall_distance;
    }
    Some(player)
}

fn numeric_list(tag: &Tag) -> Option<Vec<f64>> {
    let Tag::List { elements, .. } = tag else {
        return None;
    };
    elements
        .iter()
        .map(|element| match element {
            Tag::Double(value) => Some(*value),
            Tag::Float(value) => Some(f64::from(*value)),
            Tag::Int(value) => Some(f64::from(*value)),
            Tag::Short(value) => Some(f64::from(*value)),
            Tag::Long(value) => Some(*value as f64),
            _ => None,
        })
        .collect()
}

fn player_tags(
    player: &PlayerPhysics,
    previous: Option<&BTreeMap<String, Tag>>,
) -> BTreeMap<String, Tag> {
    let mut tags = previous.cloned().unwrap_or_default();
    tags.insert(
        "Pos".to_owned(),
        Tag::List {
            element_type: TagType::Double,
            elements: vec![
                Tag::Double(player.x),
                Tag::Double(player.y + PLAYER_EYE_HEIGHT),
                Tag::Double(player.z),
            ],
        },
    );
    tags.insert(
        "Motion".to_owned(),
        Tag::List {
            element_type: TagType::Double,
            elements: vec![
                Tag::Double(player.velocity_x),
                Tag::Double(player.velocity_y),
                Tag::Double(player.velocity_z),
            ],
        },
    );
    tags.insert(
        "Rotation".to_owned(),
        Tag::List {
            element_type: TagType::Float,
            elements: vec![Tag::Float(player.yaw), Tag::Float(player.pitch)],
        },
    );
    tags.insert("FallDistance".to_owned(), Tag::Float(player.fall_distance));
    tags.insert(
        "Health".to_owned(),
        Tag::Short(player.health.round().clamp(0.0, 20.0) as i16),
    );
    tags.insert("Fire".to_owned(), Tag::Short(0));
    tags.insert("Air".to_owned(), Tag::Short(300));
    tags.insert(
        "OnGround".to_owned(),
        Tag::Byte(if player.on_ground { 1 } else { 0 }),
    );
    tags
}

fn update_chunk_metadata(stored: &mut StoredChunk, world_time: i64) {
    let mut height_map = vec![0_u8; HEIGHT_MAP_LENGTH];
    let mut sky_light = NibbleArray::new_zeroed();
    let mut block_light = NibbleArray::new_zeroed();

    for x in 0..CHUNK_SIZE {
        for z in 0..CHUNK_SIZE {
            let mut sky_open = true;
            let mut column_height = 0_u8;
            for y in (0..WORLD_HEIGHT).rev() {
                let local = LocalBlockPos::new(x as u8, y as u8, z as u8)
                    .expect("chunk light coordinates are valid");
                let block = stored.chunk.get_block(local);
                block_light.set(local, block.light_emission());
                if column_height == 0 && block.blocks_sky_light() {
                    column_height = (y + 1).min(255) as u8;
                }
                let light = if sky_open { 15 } else { 0 };
                sky_light.set(local, light);
                if block.blocks_sky_light() {
                    sky_open = false;
                }
            }
            height_map[z * CHUNK_SIZE + x] = column_height;
        }
    }

    stored
        .level_data
        .insert("HeightMap".to_owned(), Tag::ByteArray(height_map));
    stored.write_nibble_array("SkyLight", sky_light);
    stored.write_nibble_array("BlockLight", block_light);
    stored
        .level_data
        .insert("TerrainPopulated".to_owned(), Tag::Byte(1));
    stored
        .level_data
        .insert("LastUpdate".to_owned(), Tag::Long(world_time));
    stored.chunk.mark_saved();
}

fn throw_java_error(env: &mut JNIEnv<'_>, message: &str) {
    let _ = env.throw_new("java/lang/IllegalStateException", message);
}

fn make_int_array(env: &mut JNIEnv<'_>, values: &[i32]) -> jintArray {
    let length = match i32::try_from(values.len()) {
        Ok(length) => length,
        Err(_) => {
            throw_java_error(env, "too many chunk positions");
            return std::ptr::null_mut();
        }
    };
    match env.new_int_array(length) {
        Ok(array) => {
            if let Err(error) = env.set_int_array_region(&array, 0, values) {
                throw_java_error(env, &error.to_string());
                return std::ptr::null_mut();
            }
            array.into_raw()
        }
        Err(error) => {
            throw_java_error(env, &error.to_string());
            std::ptr::null_mut()
        }
    }
}

fn make_float_array(env: &mut JNIEnv<'_>, values: &[f32]) -> jfloatArray {
    let length = match i32::try_from(values.len()) {
        Ok(length) => length,
        Err(_) => {
            throw_java_error(env, "player state array is too large");
            return std::ptr::null_mut();
        }
    };
    match env.new_float_array(length) {
        Ok(array) => {
            if let Err(error) = env.set_float_array_region(&array, 0, values) {
                throw_java_error(env, &error.to_string());
                return std::ptr::null_mut();
            }
            array.into_raw()
        }
        Err(error) => {
            throw_java_error(env, &error.to_string());
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_kixcraft_android_NativeWorld_nativeCreateWorld(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    path: JString<'_>,
    seed: jlong,
    radius: jint,
) -> jboolean {
    let path: String = match env.get_string(&path) {
        Ok(value) => value.into(),
        Err(error) => {
            throw_java_error(&mut env, &error.to_string());
            return JNI_FALSE;
        }
    };
    match WorldSession::open(PathBuf::from(path), seed, radius) {
        Ok(session) => {
            let mut guard = world_session()
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *guard = Some(session);
            JNI_TRUE
        }
        Err(error) => {
            throw_java_error(&mut env, &error);
            JNI_FALSE
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_kixcraft_android_NativeWorld_nativeGetChunkPositions(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jintArray {
    let positions = {
        let guard = world_session()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match guard.as_ref() {
            Some(session) => session.packed_positions(),
            None => {
                throw_java_error(&mut env, "world is not initialized");
                return std::ptr::null_mut();
            }
        }
    };
    make_int_array(&mut env, &positions)
}

#[no_mangle]
pub extern "system" fn Java_dev_kixcraft_android_NativeWorld_nativeStreamWorld(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    center_x: jint,
    center_z: jint,
) -> jintArray {
    match stream_world_to(ChunkPos::new(center_x, center_z)) {
        Ok((center, positions)) => {
            // Prefix the committed center so Java can distinguish a successful request
            // from one discarded because the player moved or edited terrain meanwhile.
            let mut result = Vec::with_capacity(positions.len() + 2);
            result.push(center.x);
            result.push(center.z);
            result.extend(positions);
            make_int_array(&mut env, &result)
        }
        Err(error) => {
            throw_java_error(&mut env, &error);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_kixcraft_android_NativeWorld_nativeBuildChunkMesh(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    chunk_x: jint,
    chunk_z: jint,
) -> jfloatArray {
    let assets = match render_assets() {
        Ok(assets) => assets,
        Err(error) => {
            throw_java_error(&mut env, &error);
            return std::ptr::null_mut();
        }
    };
    // Use the last coherent lighting snapshot so a local block edit can be meshed right
    // away. A separate background task updates propagated light and queues a second pass.
    let (chunk_snapshot, lighting_snapshot) = {
        let guard = world_session()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(session) = guard.as_ref() else {
            throw_java_error(&mut env, "world is not initialized");
            return std::ptr::null_mut();
        };
        let position = ChunkPos::new(chunk_x, chunk_z);
        let Some(chunk) = session.world.get_chunk(position) else {
            throw_java_error(&mut env, "requested chunk is not loaded");
            return std::ptr::null_mut();
        };
        (chunk.clone(), session.lighting.clone())
    };

    let position = ChunkPos::new(chunk_x, chunk_z);
    let packed = match build_chunk_mesh_with_lighting(
        position,
        &chunk_snapshot,
        &assets.atlas,
        &assets.texture_map,
        Some(&lighting_snapshot),
    ) {
        Ok(mesh) => {
            let mut vertices = mesh.to_interleaved_f32();
            for vertex in vertices.chunks_exact_mut(9) {
                vertex[0] += chunk_x as f32 * CHUNK_SIZE as f32;
                vertex[2] += chunk_z as f32 * CHUNK_SIZE as f32;
            }
            vertices
        }
        Err(error) => {
            throw_java_error(&mut env, &error.to_string());
            return std::ptr::null_mut();
        }
    };
    make_float_array(&mut env, &packed)
}

#[no_mangle]
pub extern "system" fn Java_dev_kixcraft_android_NativeWorld_nativeStepPlayer(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    forward: jfloat,
    strafe: jfloat,
    jump: jboolean,
    yaw: jfloat,
    pitch: jfloat,
) -> jfloatArray {
    let state = {
        let mut guard = world_session()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(session) = guard.as_mut() else {
            throw_java_error(&mut env, "world is not initialized");
            return std::ptr::null_mut();
        };
        session.player.tick(
            &session.world,
            forward,
            strafe,
            jump != JNI_FALSE,
            yaw,
            pitch,
        );
        session.metadata.time = session.metadata.time.saturating_add(1);
        let changed = simulate_water_tick(session);
        let dirty_chunks = changed_fluid_chunks(session, &changed);
        let mut packed = session.player_state().to_vec();
        packed.extend(dirty_chunks.into_iter().map(|value| value as f32));
        packed
    };
    make_float_array(&mut env, &state)
}

#[no_mangle]
pub extern "system" fn Java_dev_kixcraft_android_NativeWorld_nativeGetWorldTime(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jlong {
    let guard = world_session()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.as_ref().map_or(0, |session| session.metadata.time) as jlong
}

#[no_mangle]
pub extern "system" fn Java_dev_kixcraft_android_NativeWorld_nativeGetSheepGroundY(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    x: jfloat,
    z: jfloat,
    start_y: jfloat,
    grass_only: jboolean,
) -> jfloat {
    if !x.is_finite() || !z.is_finite() || !start_y.is_finite() {
        return -1.0;
    }

    let guard = world_session()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(session) = guard.as_ref() else {
        return -1.0;
    };

    let block_x = x.floor() as i32;
    let block_z = z.floor() as i32;
    let local_x = f64::from(x) - f64::from(block_x);
    let local_z = f64::from(z) - f64::from(block_z);
    let top_y = (start_y.floor() as i32).clamp(0, WORLD_HEIGHT as i32 - 1);
    let depth = if grass_only == JNI_TRUE { 36 } else { 10 };
    let bottom_y = top_y.saturating_sub(depth).max(0);

    for block_y in (bottom_y..=top_y).rev() {
        let position = BlockPos::new(block_x, block_y, block_z);
        let Some(block) = session.world.get_block(position) else {
            continue;
        };
        if grass_only == JNI_TRUE {
            if block != BlockId::GRASS {
                continue;
            }
        } else if block.is_air() || block.is_fluid() || !block.is_solid_for_player() {
            continue;
        }

        let metadata = session.world.get_metadata(position).unwrap_or(0);
        let mut surface: Option<f64> = None;
        for shape in block.collision_boxes(metadata) {
            if local_x >= shape.min[0]
                && local_x <= shape.max[0]
                && local_z >= shape.min[2]
                && local_z <= shape.max[2]
            {
                let candidate = f64::from(block_y) + shape.max[1];
                surface = Some(surface.map_or(candidate, |old| old.max(candidate)));
            }
        }
        let Some(surface) = surface else {
            continue;
        };

        if grass_only == JNI_TRUE {
            let above = BlockPos::new(block_x, block_y + 1, block_z);
            let above_head = BlockPos::new(block_x, block_y + 2, block_z);
            if session.world.get_block(above) != Some(BlockId::AIR)
                || session.world.get_block(above_head) != Some(BlockId::AIR)
            {
                continue;
            }
        }
        return surface as f32;
    }
    -1.0
}

#[no_mangle]
pub extern "system" fn Java_dev_kixcraft_android_NativeWorld_nativeGetPlayerState(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jfloatArray {
    let state = {
        let guard = world_session()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match guard.as_ref() {
            Some(session) => session.player_state(),
            None => {
                throw_java_error(&mut env, "world is not initialized");
                return std::ptr::null_mut();
            }
        }
    };
    make_float_array(&mut env, &state)
}

/// Alpha 1.2.6 water stores horizontal flow levels 0..7 and falling levels 8..15.
fn queue_fluid_neighbourhood(session: &mut WorldSession, position: BlockPos) {
    for dy in -1..=1 {
        for dx in -1..=1 {
            for dz in -1..=1 {
                let y = position.y + dy;
                if !(0..WORLD_HEIGHT as i32).contains(&y) {
                    continue;
                }
                session
                    .fluid_queue
                    .insert((position.x + dx, y, position.z + dz));
            }
        }
    }
}

fn seed_nearby_water(session: &mut WorldSession) {
    let center_x = session.player.x.floor() as i32;
    let center_z = session.player.z.floor() as i32;
    for x in (center_x - 8)..=(center_x + 8) {
        for z in (center_z - 8)..=(center_z + 8) {
            for y in 0..WORLD_HEIGHT as i32 {
                let position = BlockPos::new(x, y, z);
                if session
                    .world
                    .get_block(position)
                    .is_some_and(BlockId::is_water)
                {
                    queue_fluid_neighbourhood(session, position);
                }
            }
        }
    }
}

fn water_can_flow_into(block: BlockId) -> bool {
    block.is_air()
        || matches!(
            block.raw(),
            6 | 37..=40 | 50 | 51 | 55 | 59 | 63 | 65 | 68 | 69 | 75 | 76 | 77 | 78 | 83
        )
}

fn set_flowing_water(
    session: &mut WorldSession,
    position: BlockPos,
    metadata: u8,
    changed: &mut Vec<BlockPos>,
) -> bool {
    let Some(current) = session.world.get_block(position) else {
        return false;
    };
    if !water_can_flow_into(current) && !current.is_water() {
        return false;
    }
    let desired = if metadata >= 8 {
        metadata.min(15)
    } else {
        metadata.min(7)
    };
    let previous_metadata = session.world.get_metadata(position).unwrap_or(0);
    if current == BlockId::WATER_STILL && previous_metadata == 0 {
        return false;
    }
    if current == BlockId::WATER_FLOWING {
        let current_falling = previous_metadata >= 8;
        let desired_falling = desired >= 8;
        if current_falling && !desired_falling {
            return false;
        }
        if current_falling == desired_falling && (previous_metadata & 7) <= (desired & 7) {
            return false;
        }
    }
    let _ = session.world.set_block(position, BlockId::WATER_FLOWING);
    session.world.set_metadata(position, desired);
    if current != BlockId::WATER_FLOWING || previous_metadata != desired {
        changed.push(position);
        queue_fluid_neighbourhood(session, position);
        true
    } else {
        false
    }
}

fn flow_water_at(session: &mut WorldSession, position: BlockPos, changed: &mut Vec<BlockPos>) {
    let Some(block) = session.world.get_block(position) else {
        return;
    };
    let metadata = session.world.get_metadata(position).unwrap_or(0);
    if !block.is_water() {
        if !block.is_air() {
            return;
        }
        let neighbours = [
            BlockPos::new(position.x - 1, position.y, position.z),
            BlockPos::new(position.x + 1, position.y, position.z),
            BlockPos::new(position.x, position.y, position.z - 1),
            BlockPos::new(position.x, position.y, position.z + 1),
        ];
        let sources = neighbours
            .iter()
            .filter(|neighbour| {
                session.world.get_block(**neighbour) == Some(BlockId::WATER_STILL)
                    && session.world.get_metadata(**neighbour).unwrap_or(0) == 0
            })
            .count();
        let below = BlockPos::new(position.x, position.y - 1, position.z);
        let supported = session.world.get_block(below).is_some_and(|support| {
            support.is_solid_for_player()
                || (support == BlockId::WATER_STILL
                    && session.world.get_metadata(below).unwrap_or(0) == 0)
        });
        if sources >= 2 && supported {
            let _ = session.world.set_block(position, BlockId::WATER_STILL);
            session.world.set_metadata(position, 0);
            changed.push(position);
            queue_fluid_neighbourhood(session, position);
        }
        return;
    }

    let below = BlockPos::new(position.x, position.y - 1, position.z);
    let below_block = session.world.get_block(below);
    let can_fall = below.y >= 0 && below_block.is_some_and(water_can_flow_into);
    if can_fall {
        let falling_level = if metadata >= 8 {
            metadata
        } else {
            metadata + 8
        };
        let _ = set_flowing_water(session, below, falling_level, changed);
        return;
    }

    let mut best_horizontal: Option<u8> = None;
    for neighbour in [
        BlockPos::new(position.x - 1, position.y, position.z),
        BlockPos::new(position.x + 1, position.y, position.z),
        BlockPos::new(position.x, position.y, position.z - 1),
        BlockPos::new(position.x, position.y, position.z + 1),
    ] {
        if !session
            .world
            .get_block(neighbour)
            .is_some_and(BlockId::is_water)
        {
            continue;
        }
        let neighbour_level = session.world.get_metadata(neighbour).unwrap_or(0);
        let level = if neighbour_level >= 8 {
            0
        } else {
            neighbour_level & 7
        };
        best_horizontal = Some(best_horizontal.map_or(level, |best| best.min(level)));
    }
    let above = BlockPos::new(position.x, position.y + 1, position.z);
    let from_above = session
        .world
        .get_block(above)
        .filter(|above_block| above_block.is_water())
        .map(|_| {
            let above_metadata = session.world.get_metadata(above).unwrap_or(0);
            if above_metadata >= 8 {
                above_metadata
            } else {
                above_metadata + 8
            }
        });

    if let Some(falling) = from_above {
        if block != BlockId::WATER_FLOWING || metadata != falling {
            let _ = session.world.set_block(position, BlockId::WATER_FLOWING);
            session.world.set_metadata(position, falling);
            changed.push(position);
            queue_fluid_neighbourhood(session, position);
        }
    } else if block == BlockId::WATER_FLOWING {
        let Some(level) = best_horizontal else {
            let _ = session.world.set_block(position, BlockId::AIR);
            session.world.set_metadata(position, 0);
            changed.push(position);
            queue_fluid_neighbourhood(session, position);
            return;
        };
        let next_level = level.saturating_add(1);
        if next_level >= 8 {
            let _ = session.world.set_block(position, BlockId::AIR);
            session.world.set_metadata(position, 0);
            changed.push(position);
            queue_fluid_neighbourhood(session, position);
            return;
        }
        if metadata != next_level {
            session.world.set_metadata(position, next_level);
            changed.push(position);
        }
    }

    let current_level = if block == BlockId::WATER_STILL {
        0
    } else if let Some(falling) = from_above {
        if falling >= 8 {
            1
        } else {
            (falling & 7).saturating_add(1)
        }
    } else {
        best_horizontal.unwrap_or(metadata & 7).saturating_add(1)
    };
    if current_level >= 8 {
        return;
    }

    for neighbour in [
        BlockPos::new(position.x - 1, position.y, position.z),
        BlockPos::new(position.x + 1, position.y, position.z),
        BlockPos::new(position.x, position.y, position.z - 1),
        BlockPos::new(position.x, position.y, position.z + 1),
    ] {
        if let Some(neighbour_block) = session.world.get_block(neighbour) {
            if water_can_flow_into(neighbour_block) || neighbour_block.is_water() {
                let _ = set_flowing_water(session, neighbour, current_level, changed);
            }
        }
    }
}

fn simulate_water_tick(session: &mut WorldSession) -> Vec<BlockPos> {
    session.fluid_tick_counter = session.fluid_tick_counter.wrapping_add(1);
    if session.fluid_tick_counter % 4 != 0 || session.fluid_queue.is_empty() {
        return Vec::new();
    }

    const MAX_FLUID_UPDATES_PER_TICK: usize = 96;
    let batch: Vec<_> = session
        .fluid_queue
        .iter()
        .take(MAX_FLUID_UPDATES_PER_TICK)
        .copied()
        .collect();
    for (x, y, z) in &batch {
        session.fluid_queue.remove(&(*x, *y, *z));
    }

    let mut changed = Vec::new();
    for (x, y, z) in batch {
        flow_water_at(session, BlockPos::new(x, y, z), &mut changed);
    }
    changed.sort_by_key(|position| (position.x, position.y, position.z));
    changed.dedup();
    if !changed.is_empty() {
        session.world_revision = session.world_revision.wrapping_add(1);
    }
    changed
}

fn changed_fluid_chunks(session: &WorldSession, changed: &[BlockPos]) -> Vec<i32> {
    let mut positions = BTreeSet::new();
    for position in changed {
        let packed = dirty_mesh_chunk_coordinates(session, *position);
        for pair in packed.chunks_exact(2) {
            positions.insert((pair[0], pair[1]));
        }
    }
    let mut result = Vec::with_capacity(positions.len() * 2);
    for (x, z) in positions {
        result.push(x);
        result.push(z);
    }
    result
}

/// Finds the first non-air block on the player's five-block look ray and the
/// immediately preceding air cell used as a placement target.
fn targeted_block(session: &WorldSession) -> Option<(BlockPos, BlockPos)> {
    let [eye_x, eye_y, eye_z] = session.player.eye_position();
    let yaw = f64::from(session.player.yaw).to_radians();
    let pitch = f64::from(session.player.pitch).to_radians();
    let horizontal = pitch.cos();
    let direction = [-yaw.sin() * horizontal, pitch.sin(), yaw.cos() * horizontal];
    let mut previous_air = None;
    let mut last_voxel = None;

    for step in 1..=200 {
        let distance = f64::from(step) * 0.025;
        let point = [
            eye_x + direction[0] * distance,
            eye_y + direction[1] * distance,
            eye_z + direction[2] * distance,
        ];
        let voxel = BlockPos::new(
            point[0].floor() as i32,
            point[1].floor() as i32,
            point[2].floor() as i32,
        );

        if last_voxel != Some(voxel) {
            if session.world.get_block(voxel) == Some(BlockId::AIR) {
                previous_air = Some(voxel);
            }
            last_voxel = Some(voxel);
        }

        // Fences may extend 1/2 block above their owning cell. Check the current
        // voxel and the cell directly below the ray point against real metadata
        // collision boxes instead of treating every non-air block as a full cube.
        for candidate_y in [voxel.y, voxel.y.saturating_sub(1)] {
            let candidate = BlockPos::new(voxel.x, candidate_y, voxel.z);
            let Some(block) = session.world.get_block(candidate) else {
                continue;
            };
            if block.is_air() || block.is_fluid() {
                continue;
            }
            let metadata = session.world.get_metadata(candidate).unwrap_or(0);
            let mut shapes = block.collision_boxes(metadata);
            if shapes.is_empty() {
                shapes.push(crate::block::BlockAabb::FULL);
            }
            let local = [
                point[0] - f64::from(candidate.x),
                point[1] - f64::from(candidate.y),
                point[2] - f64::from(candidate.z),
            ];
            let intersects = shapes.iter().any(|shape| {
                (0..3).all(|axis| local[axis] >= shape.min[axis] && local[axis] <= shape.max[axis])
            });
            if intersects {
                return previous_air.map(|air| (candidate, air));
            }
        }
    }
    None
}

fn dirty_mesh_chunk_coordinates(session: &WorldSession, position: BlockPos) -> Vec<i32> {
    let Some(local) = position.local_pos() else {
        return Vec::new();
    };
    let center = position.chunk_pos();
    let mut xs = vec![center.x];
    let mut zs = vec![center.z];

    if local.x() == 0 {
        xs.push(center.x.saturating_sub(1));
    } else if local.x() == (CHUNK_SIZE - 1) as u8 {
        xs.push(center.x.saturating_add(1));
    }
    if local.z() == 0 {
        zs.push(center.z.saturating_sub(1));
    } else if local.z() == (CHUNK_SIZE - 1) as u8 {
        zs.push(center.z.saturating_add(1));
    }

    let mut packed = Vec::new();
    let mut candidates = BTreeSet::new();
    for x in xs {
        for z in &zs {
            candidates.insert(ChunkPos::new(x, *z));
        }
    }
    for candidate in candidates {
        if session.world.get_chunk(candidate).is_some() {
            packed.push(candidate.x);
            packed.push(candidate.z);
        }
    }
    packed
}

fn placement_intersects_player(session: &WorldSession, position: BlockPos) -> bool {
    let bounds = session.player.bounding_box();
    bounds[0] < f64::from(position.x + 1)
        && bounds[3] > f64::from(position.x)
        && bounds[1] < f64::from(position.y + 1)
        && bounds[4] > f64::from(position.y)
        && bounds[2] < f64::from(position.z + 1)
        && bounds[5] > f64::from(position.z)
}

#[no_mangle]
pub extern "system" fn Java_dev_kixcraft_android_NativeWorld_nativeBreakBlock(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jintArray {
    let dirty_chunks = {
        let mut guard = world_session()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(session) = guard.as_mut() else {
            return make_int_array(&mut env, &[]);
        };
        let Some((target, _)) = targeted_block(session) else {
            return make_int_array(&mut env, &[]);
        };
        if target.y <= 0 || session.world.get_block(target) == Some(BlockId::BEDROCK) {
            return make_int_array(&mut env, &[]);
        }
        if session.world.set_block(target, BlockId::AIR).is_none() {
            return make_int_array(&mut env, &[]);
        }
        session.world.set_metadata(target, 0);
        session.world_revision = session.world_revision.wrapping_add(1);
        queue_fluid_neighbourhood(session, target);
        dirty_mesh_chunk_coordinates(session, target)
    };
    make_int_array(&mut env, &dirty_chunks)
}

#[no_mangle]
pub extern "system" fn Java_dev_kixcraft_android_NativeWorld_nativePlaceBlock(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    block_id: jint,
) -> jintArray {
    let dirty_chunks = {
        let mut guard = world_session()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(session) = guard.as_mut() else {
            return make_int_array(&mut env, &[]);
        };
        let block = BlockId::new(block_id.clamp(0, u8::MAX as i32) as u8);
        let Some(assets) = render_assets().ok() else {
            return make_int_array(&mut env, &[]);
        };
        if block.is_air()
            || block.is_fluid()
            || !block.has_alpha_block_definition()
            || !block.is_solid_for_player()
            || !assets.texture_map.has_mapping(block)
        {
            return make_int_array(&mut env, &[]);
        }
        let Some((_, target)) = targeted_block(session) else {
            return make_int_array(&mut env, &[]);
        };
        if session.world.get_block(target) != Some(BlockId::AIR)
            || placement_intersects_player(session, target)
        {
            return make_int_array(&mut env, &[]);
        }
        if session.world.set_block(target, block).is_none() {
            return make_int_array(&mut env, &[]);
        }
        session.world.set_metadata(target, 0);
        session.world_revision = session.world_revision.wrapping_add(1);
        dirty_mesh_chunk_coordinates(session, target)
    };
    make_int_array(&mut env, &dirty_chunks)
}

#[no_mangle]
pub extern "system" fn Java_dev_kixcraft_android_NativeWorld_nativeRecalculateLighting(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jintArray {
    let (world_snapshot, snapshot_revision) = {
        let guard = world_session()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(session) = guard.as_ref() else {
            return make_int_array(&mut env, &[]);
        };
        if session.lighting_revision == session.world_revision {
            let mut positions = Vec::new();
            for position in session.world.chunk_positions() {
                positions.push(position.x);
                positions.push(position.z);
            }
            return make_int_array(&mut env, &positions);
        }
        (session.world.clone(), session.world_revision)
    };

    let computed = propagate_lighting(&world_snapshot);
    let mut guard = world_session()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(session) = guard.as_mut() else {
        return make_int_array(&mut env, &[]);
    };
    if session.world_revision != snapshot_revision {
        return make_int_array(&mut env, &[]);
    }
    session.lighting = computed;
    session.lighting_revision = snapshot_revision;
    let mut positions = Vec::new();
    for position in session.world.chunk_positions() {
        positions.push(position.x);
        positions.push(position.z);
    }
    make_int_array(&mut env, &positions)
}

#[no_mangle]
pub extern "system" fn Java_dev_kixcraft_android_NativeWorld_nativeGetDropCollisionTop(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    x: jfloat,
    y: jfloat,
    z: jfloat,
) -> jfloat {
    if !x.is_finite() || !y.is_finite() || !z.is_finite() {
        return -1.0;
    }
    let guard = world_session()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(session) = guard.as_ref() else {
        return -1.0;
    };

    let block_x = x.floor() as i32;
    let block_z = z.floor() as i32;
    let local_x = f64::from(x) - f64::from(block_x);
    let local_z = f64::from(z) - f64::from(block_z);
    let item_bottom = f64::from(y) - 0.125;
    let lowest_y = (item_bottom - 0.35).floor() as i32;
    let highest_y = (item_bottom + 0.01).floor() as i32;
    let mut best_surface: Option<f64> = None;

    for block_y in lowest_y..=highest_y {
        let position = BlockPos::new(block_x, block_y, block_z);
        let Some(block) = session.world.get_block(position) else {
            continue;
        };
        let metadata = session.world.get_metadata(position).unwrap_or(0);
        for shape in block.collision_boxes(metadata) {
            let overlaps_x = local_x + 0.125 > shape.min[0] && local_x - 0.125 < shape.max[0];
            let overlaps_z = local_z + 0.125 > shape.min[2] && local_z - 0.125 < shape.max[2];
            if !overlaps_x || !overlaps_z {
                continue;
            }
            let surface = f64::from(block_y) + shape.max[1];
            if item_bottom <= surface + 0.01 && item_bottom >= surface - 0.35 {
                best_surface = Some(best_surface.map_or(surface, |old| old.max(surface)));
            }
        }
    }
    best_surface.map_or(-1.0, |surface| surface as f32)
}

#[no_mangle]
pub extern "system" fn Java_dev_kixcraft_android_NativeWorld_nativeGetPlayerHealth(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jfloat {
    let guard = world_session()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.as_ref().map_or(0.0, |session| session.player.health)
}

#[no_mangle]
pub extern "system" fn Java_dev_kixcraft_android_NativeWorld_nativeGetTargetedBlockInfo(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jintArray {
    let values = {
        let guard = world_session()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(session) = guard.as_ref() else {
            return make_int_array(&mut env, &[]);
        };
        let Some((target, _)) = targeted_block(session) else {
            return make_int_array(&mut env, &[]);
        };
        let block = session.world.get_block(target).unwrap_or(BlockId::AIR);
        vec![i32::from(block.raw()), target.x, target.y, target.z]
    };
    make_int_array(&mut env, &values)
}

#[no_mangle]
pub extern "system" fn Java_dev_kixcraft_android_NativeWorld_nativeGetChestSlots(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    x: jint,
    y: jint,
    z: jint,
) -> jintArray {
    let mut values = vec![0_i32; 27 * 3];
    let guard = world_session()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(session) = guard.as_ref() else {
        return make_int_array(&mut env, &values);
    };
    let position = BlockPos::new(x, y, z);
    if session.world.get_block(position) != Some(BlockId::CHEST) {
        return make_int_array(&mut env, &values);
    }
    let chest_key = format!("{x}_{y}_{z}");
    if let Some(Tag::Compound(chests)) = session.metadata.extra.get("RMCChests") {
        if let Some(Tag::ByteArray(bytes)) = chests.get(&chest_key) {
            if bytes.len() == values.len() {
                for (index, value) in values.iter_mut().enumerate() {
                    *value = i32::from(bytes[index]);
                }
            }
        }
    }
    make_int_array(&mut env, &values)
}

#[no_mangle]
pub extern "system" fn Java_dev_kixcraft_android_NativeWorld_nativeSetChestSlot(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    x: jint,
    y: jint,
    z: jint,
    slot: jint,
    item_id: jint,
    count: jint,
    tile: jint,
) -> jboolean {
    if !(0..27).contains(&slot)
        || !(0..=255).contains(&item_id)
        || !(0..=64).contains(&count)
        || !(0..=255).contains(&tile)
    {
        return JNI_FALSE;
    }
    let mut guard = world_session()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(session) = guard.as_mut() else {
        return JNI_FALSE;
    };
    let position = BlockPos::new(x, y, z);
    if session.world.get_block(position) != Some(BlockId::CHEST) {
        return JNI_FALSE;
    }

    let chest_key = format!("{x}_{y}_{z}");
    let tag = session
        .metadata
        .extra
        .entry("RMCChests".to_owned())
        .or_insert_with(|| Tag::Compound(BTreeMap::new()));
    let Tag::Compound(chests) = tag else {
        throw_java_error(&mut env, "RMCChests world metadata is not a compound");
        return JNI_FALSE;
    };
    let bytes = chests
        .entry(chest_key)
        .or_insert_with(|| Tag::ByteArray(vec![0; 27 * 3]));
    let Tag::ByteArray(bytes) = bytes else {
        throw_java_error(&mut env, "Chest storage entry is not a byte array");
        return JNI_FALSE;
    };
    if bytes.len() != 27 * 3 {
        *bytes = vec![0; 27 * 3];
    }
    let offset = slot as usize * 3;
    bytes[offset] = item_id as u8;
    bytes[offset + 1] = count as u8;
    bytes[offset + 2] = tile as u8;

    match session.store.save_metadata(&session.metadata) {
        Ok(()) => JNI_TRUE,
        Err(error) => {
            throw_java_error(&mut env, &error.to_string());
            JNI_FALSE
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_kixcraft_android_NativeWorld_nativeSaveWorld(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jboolean {
    let mut guard = world_session()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(session) = guard.as_mut() else {
        return JNI_FALSE;
    };
    match session.save_world() {
        Ok(()) => JNI_TRUE,
        Err(error) => {
            throw_java_error(&mut env, &error);
            JNI_FALSE
        }
    }
}

#[cfg(test)]
mod player_tag_tests {
    use super::player_tags;
    use std::collections::BTreeSet;
    use crate::block::BlockId;
    use crate::coordinates::{ChunkPos, LocalBlockPos};
    use crate::nbt::Tag;
    use crate::physics::PlayerPhysics;
    use crate::storage::StoredChunk;
    use crate::worldgen::WorldGenerator;
    use std::collections::BTreeMap;

    #[test]
    fn stream_prefetch_window_keeps_the_player_inside_before_and_after_crossing() {
        use crate::coordinates::ChunkPos;

        let center = ChunkPos::new(12, -7);
        assert!(super::chunk_within_window(ChunkPos::new(13, -7), center, 1));
        assert!(super::chunk_within_window(ChunkPos::new(12, -8), center, 1));
        assert!(super::chunk_within_window(ChunkPos::new(13, -8), center, 1));
        assert!(!super::chunk_within_window(
            ChunkPos::new(14, -7),
            center,
            1
        ));
        assert!(!super::chunk_within_window(
            ChunkPos::new(12, -9),
            center,
            1
        ));
    }

    #[test]
    fn block_edit_marks_only_owning_and_shared_border_chunks_dirty() {
        use crate::chunk::Chunk;
        use crate::coordinates::{BlockPos, ChunkPos};
        use crate::lighting::LightingMap;
        use crate::storage::{LegacyWorldStore, WorldMetadata};
        use crate::world::World;
        use std::path::PathBuf;

        let positions = [
            ChunkPos::new(0, 0),
            ChunkPos::new(1, 0),
            ChunkPos::new(0, 1),
            ChunkPos::new(1, 1),
        ];
        let mut world = World::new();
        for position in positions {
            world.insert_chunk(Chunk::new(position));
        }
        let session = super::WorldSession {
            store: LegacyWorldStore::new(PathBuf::new()),
            metadata: WorldMetadata::new(1234, BlockPos::new(8, 64, 8)),
            generator: WorldGenerator::new(1234),
            center: ChunkPos::new(0, 0),
            radius: 1,
            world,
            lighting: LightingMap::new(),
            world_revision: 0,
            lighting_revision: 0,
            player: PlayerPhysics::new(8.5, 64.0, 8.5),
            fluid_queue: BTreeSet::new(),
            fluid_tick_counter: 0,
        };

        let dirty = super::dirty_mesh_chunk_coordinates(&session, BlockPos::new(15, 20, 4));
        assert_eq!(dirty, vec![0, 0, 1, 0]);

        let interior = super::dirty_mesh_chunk_coordinates(&session, BlockPos::new(8, 20, 8));
        assert_eq!(interior, vec![0, 0]);
    }

    #[test]
    fn texture_cells_match_alpha_block_face_definitions() {
        let assets = super::render_assets().expect("embedded render assets load");
        let map = &assets.texture_map;
        assert_eq!(
            map.tile_for(crate::block::BlockId::STONE, crate::mesh::BlockFace::Top),
            1
        );
        assert_eq!(
            map.tile_for(
                crate::block::BlockId::BOOKSHELF,
                crate::mesh::BlockFace::Top
            ),
            4
        );
        assert_eq!(
            map.tile_for(
                crate::block::BlockId::BOOKSHELF,
                crate::mesh::BlockFace::North
            ),
            35
        );
        assert_eq!(
            map.tile_for(crate::block::BlockId::TNT, crate::mesh::BlockFace::Top),
            9
        );
        assert_eq!(
            map.tile_for(crate::block::BlockId::TNT, crate::mesh::BlockFace::Bottom),
            10
        );
        assert_eq!(
            map.tile_for(crate::block::BlockId::TNT, crate::mesh::BlockFace::East),
            8
        );
        assert_eq!(
            map.tile_for(
                crate::block::BlockId::REDSTONE_ORE,
                crate::mesh::BlockFace::Top
            ),
            51
        );
        assert_eq!(
            map.tile_for(
                crate::block::BlockId::MOB_SPAWNER,
                crate::mesh::BlockFace::Top
            ),
            65
        );
        assert!(map.has_mapping(crate::block::BlockId::SLAB));
        assert_eq!(
            map.tile_for(crate::block::BlockId::SLAB, crate::mesh::BlockFace::Top),
            6
        );
        assert!(map.has_mapping(crate::block::BlockId::OAK_STAIRS));
        assert!(map.has_mapping(crate::block::BlockId::DANDELION));
    }

    #[test]
    fn saved_chunk_light_array_contains_alpha_emission_sources() {
        let mut stored = StoredChunk::new(ChunkPos::new(0, 0));
        let torch = LocalBlockPos::new(1, 20, 1).expect("valid torch coordinate");
        let glowstone = LocalBlockPos::new(2, 20, 1).expect("valid glowstone coordinate");
        stored.set_block(torch, BlockId::TORCH);
        stored.set_block(glowstone, BlockId::GLOWSTONE);
        super::update_chunk_metadata(&mut stored, 0);
        let saved = stored
            .read_nibble_array("BlockLight")
            .expect("light data is valid")
            .expect("BlockLight exists");
        assert_eq!(saved.get(torch), 14);
        assert_eq!(saved.get(glowstone), 15);
    }

    #[test]
    fn spawn_search_uses_the_cached_alpha_chunk_height_map() {
        let generator = WorldGenerator::new(314159);
        let spawn = super::find_spawn(&generator);
        assert_eq!(
            generator.terrain_height(i64::from(spawn.x), i64::from(spawn.z)) + 1,
            spawn.y
        );
        assert!(spawn.y > 66 && spawn.y < crate::WORLD_HEIGHT as i32 - 2);
    }

    #[test]
    fn updating_player_position_preserves_unimplemented_legacy_fields() {
        let mut previous = BTreeMap::new();
        previous.insert("Inventory".to_owned(), Tag::ByteArray(vec![1, 2, 3]));
        previous.insert("Health".to_owned(), Tag::Short(18));

        let mut player = PlayerPhysics::new(2.5, 70.0, -3.5);
        player.health = 18.0;
        let updated = player_tags(&player, Some(&previous));

        assert_eq!(updated.get("Inventory"), previous.get("Inventory"));
        assert_eq!(updated.get("Health"), Some(&Tag::Short(18)));
        assert!(updated.contains_key("Pos"));
        assert!(updated.contains_key("Motion"));
    }
}
