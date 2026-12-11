//! CPU-side chunk mesh generation with hidden-face removal.
//!
//! Positions are chunk-local. Faces at chunk boundaries are retained; a world renderer can
//! rebuild those seams when the neighbouring chunk becomes available.

use std::collections::BTreeMap;
use std::fmt;

use crate::block::BlockId;
use crate::chunk::Chunk;
use crate::coordinates::{ChunkPos, LocalBlockPos};
use crate::texture::{TextureAtlas, TextureError, TextureRegion};
use crate::{CHUNK_SIZE, WORLD_HEIGHT};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshVertex {
    pub position: [i32; 3],
    pub normal: [i8; 3],
    pub uv: [f32; 2],
    pub shade: u8,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChunkMesh {
    pub chunk_position: Option<ChunkPos>,
    pub vertices: Vec<MeshVertex>,
    pub visible_faces: usize,
}

impl ChunkMesh {
    #[must_use]
    pub fn vertex_count(&self) -> usize {
        self.vertices.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.vertices.is_empty()
    }
}

#[derive(Clone, Debug)]
pub struct BlockTextureMap {
    tiles: BTreeMap<u8, u32>,
    fallback_tile: u32,
}

impl BlockTextureMap {
    #[must_use]
    pub fn new(fallback_tile: u32) -> Self {
        Self {
            tiles: BTreeMap::new(),
            fallback_tile,
        }
    }

    pub fn set(&mut self, block: BlockId, tile_index: u32) {
        self.tiles.insert(block.raw(), tile_index);
    }

    #[must_use]
    pub fn tile_for(&self, block: BlockId) -> u32 {
        self.tiles
            .get(&block.raw())
            .copied()
            .unwrap_or(self.fallback_tile)
    }
}

#[derive(Debug)]
pub enum MeshError {
    InvalidTextureTile(TextureError),
    InvalidLocalCoordinate,
}

impl fmt::Display for MeshError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidTextureTile(error) => {
                write!(formatter, "mesh texture mapping error: {error}")
            }
            Self::InvalidLocalCoordinate => write!(
                formatter,
                "chunk mesh generated an invalid local coordinate"
            ),
        }
    }
}

impl std::error::Error for MeshError {}

impl From<TextureError> for MeshError {
    fn from(error: TextureError) -> Self {
        Self::InvalidTextureTile(error)
    }
}

/// Builds the visible faces of a chunk, omitting faces shared with another solid block.
pub fn build_chunk_mesh(
    chunk_position: ChunkPos,
    chunk: &Chunk,
    atlas: &TextureAtlas,
    texture_map: &BlockTextureMap,
) -> Result<ChunkMesh, MeshError> {
    let mut mesh = ChunkMesh {
        chunk_position: Some(chunk_position),
        vertices: Vec::new(),
        visible_faces: 0,
    };

    for x in 0..CHUNK_SIZE as i32 {
        for z in 0..CHUNK_SIZE as i32 {
            for y in 0..WORLD_HEIGHT as i32 {
                let local = LocalBlockPos::new(x as u8, y as u8, z as u8)
                    .ok_or(MeshError::InvalidLocalCoordinate)?;
                let block = chunk.get_block(local);

                if block.is_air() {
                    continue;
                }

                let region = atlas.tile_uv(texture_map.tile_for(block))?;
                for face in Face::ALL {
                    if is_face_visible(chunk, x, y, z, face) {
                        append_face(&mut mesh, x, y, z, face, region);
                        mesh.visible_faces += 1;
                    }
                }
            }
        }
    }

    Ok(mesh)
}

#[derive(Clone, Copy)]
enum Face {
    Top,
    Bottom,
    East,
    West,
    South,
    North,
}

impl Face {
    const ALL: [Self; 6] = [
        Self::Top,
        Self::Bottom,
        Self::East,
        Self::West,
        Self::South,
        Self::North,
    ];

    const fn offset(self) -> [i32; 3] {
        match self {
            Self::Top => [0, 1, 0],
            Self::Bottom => [0, -1, 0],
            Self::East => [1, 0, 0],
            Self::West => [-1, 0, 0],
            Self::South => [0, 0, 1],
            Self::North => [0, 0, -1],
        }
    }

    const fn normal(self) -> [i8; 3] {
        match self {
            Self::Top => [0, 1, 0],
            Self::Bottom => [0, -1, 0],
            Self::East => [1, 0, 0],
            Self::West => [-1, 0, 0],
            Self::South => [0, 0, 1],
            Self::North => [0, 0, -1],
        }
    }

    const fn shade(self) -> u8 {
        match self {
            Self::Top => 255,
            Self::Bottom => 128,
            Self::East | Self::West => 204,
            Self::South | Self::North => 230,
        }
    }

    fn corners(self, x: i32, y: i32, z: i32) -> [[i32; 3]; 4] {
        let x1 = x + 1;
        let y1 = y + 1;
        let z1 = z + 1;

        match self {
            Self::Top => [[x, y1, z], [x, y1, z1], [x1, y1, z1], [x1, y1, z]],
            Self::Bottom => [[x, y, z1], [x, y, z], [x1, y, z], [x1, y, z1]],
            Self::East => [[x1, y, z], [x1, y1, z], [x1, y1, z1], [x1, y, z1]],
            Self::West => [[x, y, z1], [x, y1, z1], [x, y1, z], [x, y, z]],
            Self::South => [[x1, y, z1], [x1, y1, z1], [x, y1, z1], [x, y, z1]],
            Self::North => [[x, y, z], [x, y1, z], [x1, y1, z], [x1, y, z]],
        }
    }
}

fn is_face_visible(chunk: &Chunk, x: i32, y: i32, z: i32, face: Face) -> bool {
    let [dx, dy, dz] = face.offset();
    let nx = x + dx;
    let ny = y + dy;
    let nz = z + dz;

    if !(0..CHUNK_SIZE as i32).contains(&nx)
        || !(0..WORLD_HEIGHT as i32).contains(&ny)
        || !(0..CHUNK_SIZE as i32).contains(&nz)
    {
        return true;
    }

    let Some(neighbour) = LocalBlockPos::new(nx as u8, ny as u8, nz as u8) else {
        return true;
    };

    chunk.get_block(neighbour).is_air()
}

fn append_face(mesh: &mut ChunkMesh, x: i32, y: i32, z: i32, face: Face, region: TextureRegion) {
    let corners = face.corners(x, y, z);
    let uv = [
        [region.u_min, region.v_min],
        [region.u_min, region.v_max],
        [region.u_max, region.v_max],
        [region.u_max, region.v_min],
    ];
    let order = [0_usize, 1, 2, 2, 3, 0];

    for corner_index in order {
        mesh.vertices.push(MeshVertex {
            position: corners[corner_index],
            normal: face.normal(),
            uv: uv[corner_index],
            shade: face.shade(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{build_chunk_mesh, BlockTextureMap};
    use crate::block::BlockId;
    use crate::chunk::Chunk;
    use crate::coordinates::{ChunkPos, LocalBlockPos};
    use crate::texture::{TextureAtlas, TextureCatalog};

    fn block_atlas() -> TextureAtlas {
        let catalog = TextureCatalog::load_embedded().expect("textures load");
        TextureAtlas::embedded_blocks(&catalog).expect("block atlas loads")
    }

    #[test]
    fn one_block_emits_six_faces_and_36_vertices() {
        let atlas = block_atlas();
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        let mut texture_map = BlockTextureMap::new(0);
        texture_map.set(BlockId::STONE, 1);
        chunk.set_block(
            LocalBlockPos::new(4, 20, 7).expect("valid local coordinate"),
            BlockId::STONE,
        );

        let mesh = build_chunk_mesh(ChunkPos::new(0, 0), &chunk, &atlas, &texture_map)
            .expect("single block mesh builds");

        assert_eq!(mesh.visible_faces, 6);
        assert_eq!(mesh.vertex_count(), 36);
    }

    #[test]
    fn two_adjacent_solid_blocks_hide_the_shared_face() {
        let atlas = block_atlas();
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        let textures = BlockTextureMap::new(0);

        chunk.set_block(
            LocalBlockPos::new(4, 20, 7).expect("valid local coordinate"),
            BlockId::STONE,
        );
        chunk.set_block(
            LocalBlockPos::new(5, 20, 7).expect("valid local coordinate"),
            BlockId::STONE,
        );

        let mesh = build_chunk_mesh(ChunkPos::new(0, 0), &chunk, &atlas, &textures)
            .expect("adjacent block mesh builds");

        assert_eq!(mesh.visible_faces, 10);
        assert_eq!(mesh.vertex_count(), 60);
    }

    #[test]
    fn empty_chunk_has_no_vertices() {
        let atlas = block_atlas();
        let chunk = Chunk::new(ChunkPos::new(2, -1));
        let mesh = build_chunk_mesh(
            ChunkPos::new(2, -1),
            &chunk,
            &atlas,
            &BlockTextureMap::new(0),
        )
        .expect("empty chunk mesh builds");

        assert!(mesh.is_empty());
        assert_eq!(mesh.visible_faces, 0);
    }
}
