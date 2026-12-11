//! Save-game storage for the Alpha 1.2.6 legacy world layout.
//!
//! This version stores each chunk as an individual GZip-compressed NBT file. It does not use
//! McRegion or Anvil region containers.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;

use crate::block::BlockId;
use crate::chunk::{Chunk, ChunkDataError};
use crate::coordinates::{BlockPos, ChunkPos, LocalBlockPos};
use crate::nbt::{NamedTag, NbtError, Tag, TagType};
pub use crate::nibble::NIBBLE_ARRAY_LENGTH;
use crate::nibble::{NibbleArray, NibbleArrayError};

/// Number of height-map entries in one chunk.
pub const HEIGHT_MAP_LENGTH: usize = 16 * 16;

/// A loaded chunk together with its original NBT data.
///
/// Unknown NBT fields are retained so that a load/save cycle does not discard legacy metadata
/// that this implementation has not learned to interpret yet.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredChunk {
    pub chunk: Chunk,
    pub level_data: BTreeMap<String, Tag>,
}

impl StoredChunk {
    /// Creates a new chunk with the legacy fields expected by the old chunk loader.
    #[must_use]
    pub fn new(position: ChunkPos) -> Self {
        let mut level_data = BTreeMap::new();
        level_data.insert("xPos".to_owned(), Tag::Int(position.x));
        level_data.insert("zPos".to_owned(), Tag::Int(position.z));
        level_data.insert("LastUpdate".to_owned(), Tag::Long(0));
        level_data.insert(
            "Data".to_owned(),
            Tag::ByteArray(vec![0; NIBBLE_ARRAY_LENGTH]),
        );
        level_data.insert(
            "SkyLight".to_owned(),
            Tag::ByteArray(vec![0; NIBBLE_ARRAY_LENGTH]),
        );
        level_data.insert(
            "BlockLight".to_owned(),
            Tag::ByteArray(vec![0; NIBBLE_ARRAY_LENGTH]),
        );
        level_data.insert(
            "HeightMap".to_owned(),
            Tag::ByteArray(vec![0; HEIGHT_MAP_LENGTH]),
        );
        level_data.insert("TerrainPopulated".to_owned(), Tag::Byte(0));
        level_data.insert(
            "Entities".to_owned(),
            Tag::List {
                element_type: TagType::Byte,
                elements: Vec::new(),
            },
        );
        level_data.insert(
            "TileEntities".to_owned(),
            Tag::List {
                element_type: TagType::Byte,
                elements: Vec::new(),
            },
        );

        Self {
            chunk: Chunk::new(position),
            level_data,
        }
    }

    #[must_use]
    pub const fn position(&self) -> ChunkPos {
        self.chunk.position()
    }

    /// Sets one block in the chunk without discarding any retained NBT metadata.
    pub fn set_block(&mut self, local: LocalBlockPos, block: BlockId) -> bool {
        self.chunk.set_block(local, block)
    }

    /// Reads one packed four-bit field such as Data, SkyLight, or BlockLight.
    pub fn read_nibble_array(&self, field: &str) -> Result<Option<NibbleArray>, StorageError> {
        match self.level_data.get(field) {
            None => Ok(None),
            Some(Tag::ByteArray(bytes)) => Ok(Some(NibbleArray::from_raw(bytes)?)),
            Some(_) => Err(StorageError::InvalidTag(
                "chunk nibble field must be a byte array",
            )),
        }
    }

    /// Replaces one packed four-bit field while keeping the rest of the chunk NBT intact.
    pub fn write_nibble_array(&mut self, field: impl Into<String>, array: NibbleArray) {
        self.level_data
            .insert(field.into(), Tag::ByteArray(array.into_bytes()));
    }
}

/// Typed fields from the legacy level.dat Data compound.
///
/// Extra tags and the optional Player compound are retained when metadata is loaded and saved.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldMetadata {
    pub random_seed: i64,
    pub spawn: BlockPos,
    pub time: i64,
    pub size_on_disk: i64,
    pub last_played: i64,
    pub player: Option<BTreeMap<String, Tag>>,
    pub extra: BTreeMap<String, Tag>,
}

impl WorldMetadata {
    #[must_use]
    pub fn new(random_seed: i64, spawn: BlockPos) -> Self {
        Self {
            random_seed,
            spawn,
            time: 0,
            size_on_disk: 0,
            last_played: 0,
            player: None,
            extra: BTreeMap::new(),
        }
    }

    fn from_data_tags(mut data: BTreeMap<String, Tag>) -> Result<Self, StorageError> {
        let random_seed = take_i64_field(&mut data, "RandomSeed")?;
        let spawn = BlockPos::new(
            take_i32_field(&mut data, "SpawnX")?,
            take_i32_field(&mut data, "SpawnY")?,
            take_i32_field(&mut data, "SpawnZ")?,
        );
        let time = take_i64_field(&mut data, "Time")?;
        let size_on_disk = take_i64_field(&mut data, "SizeOnDisk")?;
        let last_played = take_i64_field(&mut data, "LastPlayed")?;

        let player = match data.remove("Player") {
            Some(Tag::Compound(player)) => Some(player),
            Some(_) => {
                return Err(StorageError::InvalidTag(
                    "level.dat Player must be a compound",
                ))
            }
            None => None,
        };

        Ok(Self {
            random_seed,
            spawn,
            time,
            size_on_disk,
            last_played,
            player,
            extra: data,
        })
    }

    fn to_data_tags(&self) -> BTreeMap<String, Tag> {
        let mut data = self.extra.clone();
        data.insert("RandomSeed".to_owned(), Tag::Long(self.random_seed));
        data.insert("SpawnX".to_owned(), Tag::Int(self.spawn.x));
        data.insert("SpawnY".to_owned(), Tag::Int(self.spawn.y));
        data.insert("SpawnZ".to_owned(), Tag::Int(self.spawn.z));
        data.insert("Time".to_owned(), Tag::Long(self.time));
        data.insert("SizeOnDisk".to_owned(), Tag::Long(self.size_on_disk));
        data.insert("LastPlayed".to_owned(), Tag::Long(self.last_played));

        if let Some(player) = &self.player {
            data.insert("Player".to_owned(), Tag::Compound(player.clone()));
        }

        data
    }
}

/// Access to the on-disk save folder of an Alpha 1.2.6 world.
#[derive(Clone, Debug)]
pub struct LegacyWorldStore {
    root: PathBuf,
}

impl LegacyWorldStore {
    /// Opens a world folder. The folder is created when the first file is saved.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Returns the legacy path for one chunk.
    ///
    /// The two directory names are the low six bits of each chunk coordinate in base 36.
    /// The filename retains the full signed coordinates: c.<x-base36>.<z-base36>.dat.
    #[must_use]
    pub fn chunk_file_path(&self, position: ChunkPos) -> PathBuf {
        let x_directory = to_base36((position.x & 0x3f) as u32);
        let z_directory = to_base36((position.z & 0x3f) as u32);
        let file_name = format!(
            "c.{}.{}.dat",
            to_base36_signed(position.x),
            to_base36_signed(position.z)
        );

        self.root
            .join(x_directory)
            .join(z_directory)
            .join(file_name)
    }

    /// Loads a chunk if its individual compressed NBT file exists.
    pub fn load_chunk(&self, position: ChunkPos) -> Result<Option<StoredChunk>, StorageError> {
        let path = self.chunk_file_path(position);
        if !path.is_file() {
            return Ok(None);
        }

        let root = read_gzip_named_tag(File::open(path)?)?;
        let root_data = match root.payload {
            Tag::Compound(entries) => entries,
            _ => return Err(StorageError::InvalidTag("root NBT tag must be a compound")),
        };

        let level_data = match root_data.get("Level") {
            Some(Tag::Compound(entries)) => entries.clone(),
            Some(_) => return Err(StorageError::InvalidTag("Level must be a compound")),
            None => return Err(StorageError::MissingLevelTag),
        };

        let blocks = match level_data.get("Blocks") {
            Some(Tag::ByteArray(bytes)) => bytes,
            Some(_) => {
                return Err(StorageError::InvalidTag(
                    "Level.Blocks must be a byte array",
                ))
            }
            None => return Err(StorageError::MissingBlocksTag),
        };

        let mut chunk = Chunk::from_raw(position, blocks)?;
        match level_data.get("Data") {
            Some(Tag::ByteArray(metadata)) => chunk.set_metadata_from_raw(metadata)?,
            Some(_) => {
                return Err(StorageError::InvalidTag(
                    "Level.Data must be a byte array",
                ))
            }
            None => {}
        }

        // The old loader treats the path as authoritative and repairs mismatched xPos/zPos.
        let mut level_data = level_data;
        level_data.insert("xPos".to_owned(), Tag::Int(position.x));
        level_data.insert("zPos".to_owned(), Tag::Int(position.z));

        Ok(Some(StoredChunk { chunk, level_data }))
    }

    /// Writes a chunk using GZip-compressed NBT and a temporary file replacement.
    pub fn save_chunk(&self, stored: &StoredChunk) -> Result<(), StorageError> {
        let position = stored.position();
        let mut level_data = stored.level_data.clone();

        level_data.insert("xPos".to_owned(), Tag::Int(position.x));
        level_data.insert("zPos".to_owned(), Tag::Int(position.z));
        level_data.insert(
            "Blocks".to_owned(),
            Tag::ByteArray(stored.chunk.to_raw_bytes()),
        );
        level_data.insert(
            "Data".to_owned(),
            Tag::ByteArray(stored.chunk.metadata_bytes().to_vec()),
        );

        let root = NamedTag {
            name: String::new(),
            payload: Tag::Compound(BTreeMap::from([(
                "Level".to_owned(),
                Tag::Compound(level_data),
            )])),
        };

        write_gzip_tag_atomically(&self.chunk_file_path(position), &root)
    }

    /// Loads the contents of level.dat's Data compound.
    pub fn load_level_data(&self) -> Result<Option<BTreeMap<String, Tag>>, StorageError> {
        let path = self.root.join("level.dat");
        if !path.is_file() {
            return Ok(None);
        }

        let root = read_gzip_named_tag(File::open(path)?)?;
        let root_data = match root.payload {
            Tag::Compound(entries) => entries,
            _ => {
                return Err(StorageError::InvalidTag(
                    "level.dat root must be a compound",
                ))
            }
        };

        match root_data.get("Data") {
            Some(Tag::Compound(entries)) => Ok(Some(entries.clone())),
            Some(_) => Err(StorageError::InvalidTag(
                "level.dat Data must be a compound",
            )),
            None => Err(StorageError::MissingLevelData),
        }
    }

    /// Loads typed world settings and spawn information from level.dat.
    pub fn load_metadata(&self) -> Result<Option<WorldMetadata>, StorageError> {
        self.load_level_data()?
            .map(WorldMetadata::from_data_tags)
            .transpose()
    }

    /// Saves typed world settings while preserving unknown metadata tags.
    pub fn save_metadata(&self, metadata: &WorldMetadata) -> Result<(), StorageError> {
        self.save_level_data(metadata.to_data_tags())
    }

    /// Saves the Data compound with the legacy level.dat_new / level.dat_old rotation.
    pub fn save_level_data(&self, data: BTreeMap<String, Tag>) -> Result<(), StorageError> {
        fs::create_dir_all(&self.root)?;

        let root = NamedTag {
            name: String::new(),
            payload: Tag::Compound(BTreeMap::from([("Data".to_owned(), Tag::Compound(data))])),
        };

        let current_path = self.root.join("level.dat");
        let new_path = self.root.join("level.dat_new");
        let old_path = self.root.join("level.dat_old");

        write_gzip_tag_atomically(&new_path, &root)?;

        if old_path.exists() {
            fs::remove_file(&old_path)?;
        }

        let had_current = current_path.exists();
        if had_current {
            fs::rename(&current_path, &old_path)?;
        }

        if let Err(error) = fs::rename(&new_path, &current_path) {
            if had_current {
                let _ = fs::rename(&old_path, &current_path);
            }
            return Err(StorageError::Io(error));
        }

        Ok(())
    }
}

/// Errors that may occur while reading or writing a legacy world.
#[derive(Debug)]
pub enum StorageError {
    Io(io::Error),
    Nbt(NbtError),
    ChunkData(ChunkDataError),
    NibbleArray(NibbleArrayError),
    InvalidTag(&'static str),
    MissingLevelTag,
    MissingBlocksTag,
    MissingLevelData,
}

impl fmt::Display for StorageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "world storage I/O error: {error}"),
            Self::Nbt(error) => write!(formatter, "world NBT error: {error}"),
            Self::ChunkData(error) => write!(formatter, "chunk block data error: {error}"),
            Self::NibbleArray(error) => write!(formatter, "chunk nibble data error: {error}"),
            Self::InvalidTag(message) => write!(formatter, "invalid world NBT: {message}"),
            Self::MissingLevelTag => write!(formatter, "chunk NBT is missing its Level compound"),
            Self::MissingBlocksTag => write!(formatter, "chunk NBT is missing Level.Blocks"),
            Self::MissingLevelData => write!(formatter, "level.dat is missing its Data compound"),
        }
    }
}

impl Error for StorageError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Nbt(error) => Some(error),
            Self::ChunkData(error) => Some(error),
            Self::NibbleArray(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for StorageError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<NbtError> for StorageError {
    fn from(error: NbtError) -> Self {
        Self::Nbt(error)
    }
}

impl From<ChunkDataError> for StorageError {
    fn from(error: ChunkDataError) -> Self {
        Self::ChunkData(error)
    }
}

impl From<NibbleArrayError> for StorageError {
    fn from(error: NibbleArrayError) -> Self {
        Self::NibbleArray(error)
    }
}

fn read_gzip_named_tag<R: Read>(reader: R) -> Result<NamedTag, StorageError> {
    let mut decoder = GzDecoder::new(reader);
    let root = NamedTag::read_from(&mut decoder)?;

    // Drain the stream so the GZip trailer and checksum are validated as well.
    io::copy(&mut decoder, &mut io::sink())?;
    Ok(root)
}

fn write_gzip_tag_atomically(path: &Path, root: &NamedTag) -> Result<(), StorageError> {
    let parent = path.parent().ok_or(StorageError::InvalidTag(
        "save path has no parent directory",
    ))?;
    fs::create_dir_all(parent)?;

    let mut temporary_path = path.to_path_buf();
    let temporary_name = match path.file_name() {
        Some(name) => format!("{}.tmp", name.to_string_lossy()),
        None => return Err(StorageError::InvalidTag("save path has no filename")),
    };
    temporary_path.set_file_name(temporary_name);

    let compressed = encode_gzip_named_tag(root)?;
    let mut file = File::create(&temporary_path)?;
    file.write_all(&compressed)?;
    file.sync_all()?;
    drop(file);

    if let Err(error) = fs::rename(&temporary_path, path) {
        let _ = fs::remove_file(&temporary_path);
        return Err(StorageError::Io(error));
    }

    Ok(())
}

fn encode_gzip_named_tag(root: &NamedTag) -> Result<Vec<u8>, StorageError> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    root.write_to(&mut encoder)?;
    Ok(encoder.finish()?)
}

fn to_base36(value: u32) -> String {
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";

    if value == 0 {
        return "0".to_owned();
    }

    let mut remaining = value;
    let mut output = Vec::new();

    while remaining > 0 {
        output.push(DIGITS[(remaining % 36) as usize]);
        remaining /= 36;
    }

    output.reverse();
    String::from_utf8(output).expect("base36 digits are valid UTF-8")
}

fn to_base36_signed(value: i32) -> String {
    if value < 0 {
        format!("-{}", to_base36((-(i64::from(value))) as u32))
    } else {
        to_base36(value as u32)
    }
}

fn take_i64_field(
    data: &mut BTreeMap<String, Tag>,
    field: &'static str,
) -> Result<i64, StorageError> {
    match data.remove(field) {
        None => Ok(0),
        Some(Tag::Long(value)) => Ok(value),
        Some(_) => Err(StorageError::InvalidTag(
            "level.dat long metadata field has the wrong NBT type",
        )),
    }
}

fn take_i32_field(
    data: &mut BTreeMap<String, Tag>,
    field: &'static str,
) -> Result<i32, StorageError> {
    match data.remove(field) {
        None => Ok(0),
        Some(Tag::Int(value)) => Ok(value),
        Some(_) => Err(StorageError::InvalidTag(
            "level.dat integer metadata field has the wrong NBT type",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        LegacyWorldStore, StoredChunk, WorldMetadata, HEIGHT_MAP_LENGTH, NIBBLE_ARRAY_LENGTH,
    };
    use crate::block::BlockId;
    use crate::coordinates::{BlockPos, ChunkPos, LocalBlockPos};
    use crate::nbt::Tag;
    use crate::nibble::NibbleArray;
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

    fn temporary_world_path(label: &str) -> PathBuf {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("kixcraft-{label}-{}-{id}", std::process::id()))
    }

    #[test]
    fn chunk_path_matches_legacy_base36_layout() {
        let root = PathBuf::from("test-world");
        let store = LegacyWorldStore::new(&root);
        let path = store.chunk_file_path(ChunkPos::new(-1, -64));

        assert_eq!(path, root.join("1r").join("0").join("c.-1.-1s.dat"));
    }

    #[test]
    fn chunk_save_and_load_round_trip_blocks_and_unknown_nbt() {
        let root = temporary_world_path("chunk-round-trip");
        let store = LegacyWorldStore::new(&root);
        let position = ChunkPos::new(-2, 7);
        let mut stored = StoredChunk::new(position);
        let local = LocalBlockPos::new(4, 70, 9).expect("valid block position");
        stored.set_block(local, BlockId::STONE);
        stored.chunk.set_metadata(local, 11);
        stored.level_data.insert(
            "AuthorNote".to_owned(),
            Tag::String("created by KIX".to_owned()),
        );

        store.save_chunk(&stored).expect("chunk save succeeds");

        let path = store.chunk_file_path(position);
        let bytes = fs::read(path).expect("chunk file exists");
        assert_eq!(&bytes[..2], &[0x1f, 0x8b]);

        let loaded = store
            .load_chunk(position)
            .expect("chunk load succeeds")
            .expect("saved chunk exists");

        assert_eq!(loaded.chunk.to_raw_bytes(), stored.chunk.to_raw_bytes());
        assert_eq!(loaded.chunk.get_metadata(local), 11);
        assert_eq!(
            loaded.level_data.get("AuthorNote"),
            Some(&Tag::String("created by KIX".to_owned()))
        );
        assert_eq!(loaded.level_data.get("xPos"), Some(&Tag::Int(position.x)));
        fs::remove_dir_all(root).expect("temporary world removed");
    }

    #[test]
    fn new_chunk_has_legacy_metadata_array_sizes() {
        let stored = StoredChunk::new(ChunkPos::new(0, 0));

        assert_eq!(
            stored.level_data.get("Data"),
            Some(&Tag::ByteArray(vec![0; NIBBLE_ARRAY_LENGTH]))
        );
        assert_eq!(
            stored.level_data.get("SkyLight"),
            Some(&Tag::ByteArray(vec![0; NIBBLE_ARRAY_LENGTH]))
        );
        assert_eq!(
            stored.level_data.get("BlockLight"),
            Some(&Tag::ByteArray(vec![0; NIBBLE_ARRAY_LENGTH]))
        );
        assert_eq!(
            stored.level_data.get("HeightMap"),
            Some(&Tag::ByteArray(vec![0; HEIGHT_MAP_LENGTH]))
        );
    }

    #[test]
    fn level_data_save_load_and_backup_rotation_work() {
        let root = temporary_world_path("level-data");
        let store = LegacyWorldStore::new(&root);
        let mut first = BTreeMap::new();
        first.insert("RandomSeed".to_owned(), Tag::Long(111));
        first.insert("Time".to_owned(), Tag::Long(20));

        store
            .save_level_data(first)
            .expect("initial level.dat save succeeds");

        let mut second = BTreeMap::new();
        second.insert("RandomSeed".to_owned(), Tag::Long(222));
        second.insert("Time".to_owned(), Tag::Long(40));
        store
            .save_level_data(second)
            .expect("updated level.dat save succeeds");

        let loaded = store
            .load_level_data()
            .expect("level.dat load succeeds")
            .expect("level.dat exists");

        assert_eq!(loaded.get("RandomSeed"), Some(&Tag::Long(222)));
        assert_eq!(loaded.get("Time"), Some(&Tag::Long(40)));
        assert!(root.join("level.dat_old").is_file());

        fs::remove_dir_all(root).expect("temporary world removed");
    }

    #[test]
    fn chunk_nibble_arrays_round_trip_through_nbt_fields() {
        let mut stored = StoredChunk::new(ChunkPos::new(2, 3));
        let first = LocalBlockPos::new(0, 0, 0).expect("valid local position");
        let second = LocalBlockPos::new(0, 1, 0).expect("valid local position");
        let mut data = NibbleArray::new_zeroed();

        data.set(first, 10);
        data.set(second, 3);
        stored.write_nibble_array("Data", data);

        let loaded = stored
            .read_nibble_array("Data")
            .expect("nibble field is valid")
            .expect("Data field exists");

        assert_eq!(loaded.get(first), 10);
        assert_eq!(loaded.get(second), 3);
        assert_eq!(loaded.as_bytes()[0], 0x3A);
    }

    #[test]
    fn typed_world_metadata_keeps_player_and_unknown_fields() {
        let root = temporary_world_path("typed-metadata");
        let store = LegacyWorldStore::new(&root);
        let mut metadata = WorldMetadata::new(123456, BlockPos::new(12, 64, -9));
        metadata.time = 987;
        metadata.size_on_disk = 65536;
        metadata.last_played = 1700000000;
        metadata.extra.insert("GameType".to_owned(), Tag::Int(0));

        let mut player = BTreeMap::new();
        player.insert("Dimension".to_owned(), Tag::Int(0));
        metadata.player = Some(player);

        store
            .save_metadata(&metadata)
            .expect("metadata save succeeds");

        let loaded = store
            .load_metadata()
            .expect("metadata load succeeds")
            .expect("metadata exists");

        assert_eq!(loaded, metadata);
        fs::remove_dir_all(root).expect("temporary world removed");
    }

    #[test]
    fn missing_chunk_is_not_created_by_reading() {
        let root = temporary_world_path("missing-chunk");
        let store = LegacyWorldStore::new(&root);

        assert!(store
            .load_chunk(ChunkPos::new(0, 0))
            .expect("missing chunk is not an error")
            .is_none());
        assert!(!root.exists());
    }
}
