//! JNI entry points used by the Android renderer.
//!
//! Android requests a small square of generated chunks, then asks for packed meshes only for
//! chunks that it does not already hold on the GPU. Moving the world center streams chunks in
//! and out of the bounded in-memory area.

use std::sync::{Mutex, OnceLock};

use jni::objects::JClass;
use jni::sys::{jboolean, jfloatArray, jint, jintArray, jlong, JNI_FALSE, JNI_TRUE};
use jni::JNIEnv;

use crate::block::BlockId;
use crate::coordinates::ChunkPos;
use crate::mesh::{build_chunk_mesh, BlockFace, BlockTextureMap};
use crate::texture::{TextureAtlas, TextureCatalog};
use crate::world::World;
use crate::worldgen::WorldGenerator;
use crate::CHUNK_SIZE;

struct WorldSession {
    generator: WorldGenerator,
    center: ChunkPos,
    radius: i32,
    world: World,
}

impl WorldSession {
    fn new(seed: i64, radius: i32) -> Self {
        let generator = WorldGenerator::new(seed);
        let center = ChunkPos::new(0, 0);
        let radius = radius.clamp(1, 4);
        let world = generator.generate_area(center, radius);
        Self {
            generator,
            center,
            radius,
            world,
        }
    }

    fn move_center(&mut self, delta_x: i32, delta_z: i32) {
        self.center.x = self
            .center
            .x
            .saturating_add(delta_x)
            .clamp(-100_000, 100_000);
        self.center.z = self
            .center
            .z
            .saturating_add(delta_z)
            .clamp(-100_000, 100_000);

        let min_x = self.center.x - self.radius;
        let max_x = self.center.x + self.radius;
        let min_z = self.center.z - self.radius;
        let max_z = self.center.z + self.radius;

        let stale: Vec<_> = self
            .world
            .chunk_positions()
            .filter(|position| {
                position.x < min_x || position.x > max_x || position.z < min_z || position.z > max_z
            })
            .collect();
        for position in stale {
            self.world.remove_chunk(position);
        }

        for chunk_x in min_x..=max_x {
            for chunk_z in min_z..=max_z {
                let position = ChunkPos::new(chunk_x, chunk_z);
                if self.world.get_chunk(position).is_none() {
                    self.world
                        .insert_chunk(self.generator.generate_chunk(position));
                }
            }
        }
    }

    fn packed_positions(&self) -> Vec<i32> {
        let mut positions = Vec::with_capacity(self.world.loaded_chunk_count() * 2);
        for position in self.world.chunk_positions() {
            positions.push(position.x);
            positions.push(position.z);
        }
        positions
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
        let catalog = TextureCatalog::load_embedded().map_err(|error| error.to_string())?;
        let atlas = TextureAtlas::embedded_blocks(&catalog).map_err(|error| error.to_string())?;
        let mut texture_map = BlockTextureMap::new(1);

        // The supplied atlas has been redrawn. These first terrain indices are provisional
        // until every legacy block face has been checked against the Alpha atlas layout.
        texture_map.set(BlockId::STONE, 1);
        texture_map.set(BlockId::DIRT, 2);
        texture_map.set(BlockId::SAND, 18);
        texture_map.set(BlockId::BEDROCK, 17);
        texture_map.set(BlockId::COBBLESTONE, 16);
        texture_map.set(BlockId::LOG, 20);
        texture_map.set(BlockId::LEAVES, 52);
        texture_map.set_face(BlockId::GRASS, BlockFace::Top, 0);
        texture_map.set_face(BlockId::GRASS, BlockFace::Bottom, 2);
        for face in [
            BlockFace::East,
            BlockFace::West,
            BlockFace::South,
            BlockFace::North,
        ] {
            texture_map.set_face(BlockId::GRASS, face, 3);
        }

        Ok(RenderAssets {
            _catalog: catalog,
            atlas,
            texture_map,
        })
    }) {
        Ok(assets) => Ok(assets),
        Err(error) => Err(error.clone()),
    }
}

fn throw_java_error(env: &mut JNIEnv<'_>, message: &str) {
    let _ = env.throw_new("java/lang/IllegalStateException", message);
}

fn make_int_array(env: &mut JNIEnv<'_>, values: &[i32]) -> jintArray {
    let length = match i32::try_from(values.len()) {
        Ok(length) => length,
        Err(_) => {
            throw_java_error(env, "world returned too many chunk coordinates");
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

#[no_mangle]
pub extern "system" fn Java_dev_kixcraft_android_NativeWorld_nativeCreateWorld(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    seed: jlong,
    radius: jint,
) -> jboolean {
    let session = WorldSession::new(seed, radius);
    let mut guard = world_session()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *guard = Some(session);
    JNI_TRUE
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
                throw_java_error(&mut env, "world has not been initialized");
                return std::ptr::null_mut();
            }
        }
    };
    make_int_array(&mut env, &positions)
}

#[no_mangle]
pub extern "system" fn Java_dev_kixcraft_android_NativeWorld_nativeMoveCenter(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    delta_x: jint,
    delta_z: jint,
) -> jintArray {
    let positions = {
        let mut guard = world_session()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match guard.as_mut() {
            Some(session) => {
                session.move_center(delta_x, delta_z);
                session.packed_positions()
            }
            None => {
                throw_java_error(&mut env, "world has not been initialized");
                return std::ptr::null_mut();
            }
        }
    };
    make_int_array(&mut env, &positions)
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

    let packed = {
        let guard = world_session()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(session) = guard.as_ref() else {
            throw_java_error(&mut env, "world has not been initialized");
            return std::ptr::null_mut();
        };
        let position = ChunkPos::new(chunk_x, chunk_z);
        let Some(chunk) = session.world.get_chunk(position) else {
            throw_java_error(&mut env, "requested chunk is not loaded");
            return std::ptr::null_mut();
        };

        match build_chunk_mesh(position, chunk, &assets.atlas, &assets.texture_map) {
            Ok(mesh) => {
                let mut vertices = mesh.to_interleaved_f32();
                let offset_x = chunk_x as f32 * CHUNK_SIZE as f32;
                let offset_z = chunk_z as f32 * CHUNK_SIZE as f32;
                for vertex in vertices.chunks_exact_mut(6) {
                    vertex[0] += offset_x;
                    vertex[2] += offset_z;
                    // Rust atlas UVs use top-left image coordinates. OpenGL uses bottom-left.
                    vertex[4] = 1.0 - vertex[4];
                }
                vertices
            }
            Err(error) => {
                throw_java_error(&mut env, &error.to_string());
                return std::ptr::null_mut();
            }
        }
    };

    let length = match i32::try_from(packed.len()) {
        Ok(length) => length,
        Err(_) => {
            throw_java_error(&mut env, "chunk mesh is too large for a Java float array");
            return std::ptr::null_mut();
        }
    };

    match env.new_float_array(length) {
        Ok(array) => {
            if let Err(error) = env.set_float_array_region(&array, 0, &packed) {
                throw_java_error(&mut env, &error.to_string());
                return std::ptr::null_mut();
            }
            array.into_raw()
        }
        Err(error) => {
            throw_java_error(&mut env, &error.to_string());
            std::ptr::null_mut()
        }
    }
}
