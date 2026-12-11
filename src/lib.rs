//! Core data structures and compatibility formats for the KIX Craft Alpha 1.2.6 recreation.
//!
//! The crate includes legacy storage, deterministic terrain generation, CPU chunk meshing,
//! camera visibility mathematics, and JNI entry points for Android.

#![deny(unsafe_code)]

pub mod biome;
pub mod block;
pub mod camera;
pub mod chunk;
pub mod coordinates;
// JNI symbols require exported names; this module contains no unsafe blocks.
#[allow(unsafe_code)]
pub mod jni_bridge;
pub mod lighting;
pub mod mesh;
pub mod nbt;
pub mod nibble;
pub mod noise;
pub mod physics;
pub mod rng;
pub mod storage;
pub mod texture;
pub mod trig;
pub mod world;
pub mod worldgen;

pub use biome::{AlphaBiomeSource, Biome, BiomeKind};
pub use block::{BlockAabb, BlockId};
pub use camera::{Aabb, Camera, CameraError, Frustum, Mat4, Vec3};
pub use chunk::{Chunk, ChunkDataError, CHUNK_VOLUME};
pub use coordinates::{BlockPos, ChunkPos, LocalBlockPos};
pub use lighting::{propagate_lighting, ChunkLighting, LightingMap};
pub use mesh::{build_chunk_mesh, BlockFace, BlockTextureMap, ChunkMesh, MeshError, MeshVertex};
pub use nbt::{NamedTag, NbtError, Tag, TagType};
pub use nibble::{NibbleArray, NibbleArrayError, NIBBLE_ARRAY_LENGTH, NIBBLE_COUNT};
pub use noise::{OctavePerlin, OctaveSimplex, PerlinNoise, SimplexNoise};
pub use physics::{PlayerPhysics, PlayerStep, PLAYER_EYE_HEIGHT, PLAYER_HEIGHT, PLAYER_WIDTH};
pub use rng::JavaRandom;
pub use storage::{LegacyWorldStore, StorageError, StoredChunk, WorldMetadata};
pub use texture::{DecodedTexture, TextureAtlas, TextureCatalog, TextureError, TextureRegion};
pub use world::World;
pub use worldgen::WorldGenerator;

/// Target game version used for compatibility work and legacy save tests.
/// The legacy game version used for format and simulation compatibility checks.
pub const GAME_VERSION: &str = "Minecraft Java Alpha v1.2.6";

/// Width and depth of a chunk, measured in blocks.
pub const CHUNK_SIZE: usize = 16;

/// Vertical world height used by the target version.
pub const WORLD_HEIGHT: usize = 128;
