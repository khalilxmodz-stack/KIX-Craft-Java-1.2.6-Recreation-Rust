//! CPU-side chunk mesh generation with hidden-face removal.
//!
//! Positions are chunk-local. Faces at chunk boundaries are retained; a world renderer can
//! rebuild those seams when the neighbouring chunk becomes available.

use std::collections::BTreeMap;
use std::fmt;

use crate::block::BlockId;
use crate::chunk::Chunk;
use crate::coordinates::{ChunkPos, LocalBlockPos};
use crate::lighting::ChunkLighting;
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

    /// Packs positions, UVs, and precomputed face brightness for a renderer vertex buffer.
    ///
    /// Each vertex is six f32 values: x, y, z, u, v, brightness.
    #[must_use]
    pub fn to_interleaved_f32(&self) -> Vec<f32> {
        let mut output = Vec::with_capacity(self.vertices.len() * 6);
        for vertex in &self.vertices {
            output.extend_from_slice(&[
                vertex.position[0] as f32,
                vertex.position[1] as f32,
                vertex.position[2] as f32,
                vertex.uv[0],
                vertex.uv[1],
                f32::from(vertex.shade) / 255.0,
            ]);
        }
        output
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum BlockFace {
    Top,
    Bottom,
    East,
    West,
    South,
    North,
}

impl BlockFace {
    const ALL: [Self; 6] = [
        Self::Top,
        Self::Bottom,
        Self::East,
        Self::West,
        Self::South,
        Self::North,
    ];

    const fn index(self) -> usize {
        match self {
            Self::Top => 0,
            Self::Bottom => 1,
            Self::East => 2,
            Self::West => 3,
            Self::South => 4,
            Self::North => 5,
        }
    }
}

#[derive(Clone, Debug)]
pub struct BlockTextureMap {
    tiles: BTreeMap<u8, [u32; 6]>,
    occludes: BTreeMap<u8, bool>,
    fallback_tile: u32,
}

impl BlockTextureMap {
    #[must_use]
    pub fn new(fallback_tile: u32) -> Self {
        let mut occludes = BTreeMap::new();
        for block in [
            BlockId::WATER_FLOWING,
            BlockId::WATER_STILL,
            BlockId::LAVA_FLOWING,
            BlockId::LAVA_STILL,
            BlockId::GLASS,
        ] {
            occludes.insert(block.raw(), false);
        }

        Self {
            tiles: BTreeMap::new(),
            occludes,
            fallback_tile,
        }
    }

    /// Assigns one tile to every face of a block.
    pub fn set(&mut self, block: BlockId, tile_index: u32) {
        self.tiles.insert(block.raw(), [tile_index; 6]);
    }

    /// Assigns a texture tile to one face (useful for grass, logs, and similar blocks).
    pub fn set_face(&mut self, block: BlockId, face: BlockFace, tile_index: u32) {
        let tiles = self
            .tiles
            .entry(block.raw())
            .or_insert([self.fallback_tile; 6]);
        tiles[face.index()] = tile_index;
    }

    #[must_use]
    pub fn has_mapping(&self, block: BlockId) -> bool {
        self.tiles.contains_key(&block.raw())
    }

    /// Controls whether neighbouring blocks may hide this block's face.
    pub fn set_occludes(&mut self, block: BlockId, occludes: bool) {
        self.occludes.insert(block.raw(), occludes);
    }

    #[must_use]
    pub fn tile_for(&self, block: BlockId, face: BlockFace) -> u32 {
        self.tiles
            .get(&block.raw())
            .map(|tiles| tiles[face.index()])
            .unwrap_or(self.fallback_tile)
    }

    #[must_use]
    pub fn occludes_faces(&self, block: BlockId) -> bool {
        self.occludes.get(&block.raw()).copied().unwrap_or(true)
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
    build_chunk_mesh_with_lighting(chunk_position, chunk, atlas, texture_map, None)
}

/// Builds a chunk mesh using the current propagated Alpha light values.
pub fn build_chunk_mesh_with_lighting(
    chunk_position: ChunkPos,
    chunk: &Chunk,
    atlas: &TextureAtlas,
    texture_map: &BlockTextureMap,
    lighting: Option<&ChunkLighting>,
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

                if block.is_air() || !texture_map.has_mapping(block) {
                    continue;
                }

                let light_level = lighting
                    .map(|light| light.sky_at(local).max(light.block_at(local)))
                    .unwrap_or(15);
                for face in BlockFace::ALL {
                    if is_face_visible(chunk, texture_map, x, y, z, block, face) {
                        let region = atlas.tile_uv(texture_map.tile_for(block, face))?;
                        append_face(&mut mesh, x, y, z, face, region, light_level);
                        mesh.visible_faces += 1;
                    }
                }
            }
        }
    }

    Ok(mesh)
}

impl BlockFace {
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

fn is_face_visible(
    chunk: &Chunk,
    texture_map: &BlockTextureMap,
    x: i32,
    y: i32,
    z: i32,
    block: BlockId,
    face: BlockFace,
) -> bool {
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

    let neighbour_block = chunk.get_block(neighbour);
    neighbour_block.is_air()
        || (neighbour_block != block && !texture_map.occludes_faces(neighbour_block))
}

fn append_face(
    mesh: &mut ChunkMesh,
    x: i32,
    y: i32,
    z: i32,
    face: BlockFace,
    region: TextureRegion,
    light_level: u8,
) {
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
            shade: ((u16::from(face.shade()) * u16::from(light_level)) / 15) as u8,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{build_chunk_mesh, BlockFace, BlockTextureMap};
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
        let mut textures = BlockTextureMap::new(0);
        textures.set(BlockId::STONE, 1);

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
    fn block_faces_can_use_different_atlas_tiles() {
        let atlas = block_atlas();
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        let mut textures = BlockTextureMap::new(0);
        let stone = BlockId::STONE;

        textures.set(stone, 0);
        textures.set_face(stone, BlockFace::Top, 5);
        textures.set_face(stone, BlockFace::Bottom, 6);
        chunk.set_block(
            LocalBlockPos::new(3, 12, 4).expect("valid local coordinate"),
            stone,
        );

        let mesh = build_chunk_mesh(ChunkPos::new(0, 0), &chunk, &atlas, &textures)
            .expect("mesh with per-face texture mapping builds");

        let top_region = atlas.tile_uv(5).expect("top tile exists");
        let bottom_region = atlas.tile_uv(6).expect("bottom tile exists");
        assert_eq!(mesh.vertices[0].uv, [top_region.u_min, top_region.v_min]);
        assert_eq!(
            mesh.vertices[6].uv,
            [bottom_region.u_min, bottom_region.v_min]
        );
    }

    #[test]
    fn non_occluding_neighbour_keeps_the_shared_surface_visible() {
        let atlas = block_atlas();
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        let mut textures = BlockTextureMap::new(0);
        textures.set(BlockId::WATER_STILL, 205);
        textures.set(BlockId::STONE, 1);
        let water = BlockId::WATER_STILL;

        chunk.set_block(
            LocalBlockPos::new(4, 20, 7).expect("valid local coordinate"),
            water,
        );
        chunk.set_block(
            LocalBlockPos::new(5, 20, 7).expect("valid local coordinate"),
            BlockId::STONE,
        );
        let mesh = build_chunk_mesh(ChunkPos::new(0, 0), &chunk, &atlas, &textures)
            .expect("mixed transparent mesh builds");

        assert_eq!(mesh.visible_faces, 11);
        assert_eq!(mesh.vertex_count(), 66);
    }

    #[test]
    fn mesh_vertex_data_packs_to_the_renderer_float_layout() {
        let atlas = block_atlas();
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        let mut textures = BlockTextureMap::new(0);
        textures.set(BlockId::STONE, 5);
        chunk.set_block(
            LocalBlockPos::new(3, 12, 4).expect("valid local coordinate"),
            BlockId::STONE,
        );

        let mesh =
            build_chunk_mesh(ChunkPos::new(0, 0), &chunk, &atlas, &textures).expect("mesh builds");
        let packed = mesh.to_interleaved_f32();

        assert_eq!(packed.len(), mesh.vertex_count() * 6);
        assert_eq!(packed.len(), 36 * 6);
        assert_eq!(packed[0], mesh.vertices[0].position[0] as f32);
        assert_eq!(packed[3], mesh.vertices[0].uv[0]);
        assert_eq!(packed[5], 1.0);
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
