//! Core data structures and compatibility formats for the KIX Craft Alpha 1.2.6 recreation.
//!
//! The crate begins with legacy world storage. Rendering, world generation, entities, and Android
//! input will be added in later milestones.

#![forbid(unsafe_code)]

pub mod block;
pub mod chunk;
pub mod coordinates;
pub mod mesh;
pub mod nbt;
pub mod nibble;
pub mod storage;
pub mod texture;
pub mod world;

pub use block::BlockId;
pub use chunk::{Chunk, ChunkDataError, CHUNK_VOLUME};
pub use coordinates::{BlockPos, ChunkPos, LocalBlockPos};
pub use mesh::{build_chunk_mesh, BlockFace, BlockTextureMap, ChunkMesh, MeshError, MeshVertex};
pub use nbt::{NamedTag, NbtError, Tag, TagType};
pub use nibble::{NibbleArray, NibbleArrayError, NIBBLE_ARRAY_LENGTH, NIBBLE_COUNT};
pub use storage::{LegacyWorldStore, StorageError, StoredChunk, WorldMetadata};
pub use texture::{DecodedTexture, TextureAtlas, TextureCatalog, TextureError, TextureRegion};
pub use world::World;

/// Target game version used for compatibility work.
pub const GAME_VERSION: &str = "Minecraft Java Alpha v1.2.6";

/// Width and depth of a chunk, measured in blocks.
pub const CHUNK_SIZE: usize = 16;

/// Vertical world height used by the target version.
pub const WORLD_HEIGHT: usize = 128;
