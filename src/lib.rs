//! Core data structures and compatibility formats for the KIX Craft Alpha 1.2.6 recreation.
//!
//! The crate begins with legacy world storage. Rendering, world generation, entities, and Android
//! input will be added in later milestones.

#![forbid(unsafe_code)]

pub mod block;
pub mod chunk;
pub mod coordinates;
pub mod nbt;
pub mod storage;
pub mod world;

pub use block::BlockId;
pub use chunk::{Chunk, ChunkDataError, CHUNK_VOLUME};
pub use coordinates::{BlockPos, ChunkPos, LocalBlockPos};
pub use nbt::{NamedTag, NbtError, Tag, TagType};
pub use storage::{LegacyWorldStore, StorageError, StoredChunk};
pub use world::World;

/// Target game version used for compatibility work.
pub const GAME_VERSION: &str = "Minecraft Java Alpha v1.2.6";

/// Width and depth of a chunk, measured in blocks.
pub const CHUNK_SIZE: usize = 16;

/// Vertical world height used by the target version.
pub const WORLD_HEIGHT: usize = 128;
