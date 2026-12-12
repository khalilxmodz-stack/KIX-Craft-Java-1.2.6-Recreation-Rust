//! CPU-side chunk mesh generation with hidden-face removal.
//!
//! Positions are chunk-local. Faces at chunk boundaries are retained; a world renderer can
//! rebuild those seams when the neighbouring chunk becomes available.

use std::collections::BTreeMap;
use std::fmt;

use crate::block::{BlockAabb, BlockId};
use crate::chunk::Chunk;
use crate::coordinates::{BlockPos, ChunkPos, LocalBlockPos};
use crate::lighting::LightingMap;
use crate::texture::{TextureAtlas, TextureError, TextureRegion};
use crate::{CHUNK_SIZE, WORLD_HEIGHT};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshVertex {
    pub position: [f32; 3],
    pub normal: [i8; 3],
    pub uv: [f32; 2],
    pub shade: u8,
    /// Per-block color multiplier used for Alpha biome-tinted foliage and grass.
    pub tint: [u8; 3],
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
    /// Each vertex is nine f32 values: position, UV, brightness, and RGB tint.
    #[must_use]
    pub fn to_interleaved_f32(&self) -> Vec<f32> {
        let mut output = Vec::with_capacity(self.vertices.len() * 9);
        for vertex in &self.vertices {
            output.extend_from_slice(&[
                vertex.position[0],
                vertex.position[1],
                vertex.position[2],
                vertex.uv[0],
                vertex.uv[1],
                f32::from(vertex.shade) / 255.0,
                f32::from(vertex.tint[0]) / 255.0,
                f32::from(vertex.tint[1]) / 255.0,
                f32::from(vertex.tint[2]) / 255.0,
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

    /// Resolves the texture orientation encoded by legacy block metadata.
    #[must_use]
    pub fn tile_for_metadata(&self, block: BlockId, face: BlockFace, metadata: u8) -> u32 {
        let legacy_side = match face {
            BlockFace::Bottom => 0,
            BlockFace::Top => 1,
            BlockFace::North => 2,
            BlockFace::South => 3,
            BlockFace::West => 4,
            BlockFace::East => 5,
        };

        if block == BlockId::LOG {
            let axis = metadata & 0x0C;
            let end_grain = match axis {
                0x04 => matches!(face, BlockFace::East | BlockFace::West),
                0x08 => matches!(face, BlockFace::North | BlockFace::South),
                _ => matches!(face, BlockFace::Top | BlockFace::Bottom),
            };
            return if end_grain { 21 } else { 20 };
        }

        if block == BlockId::CACTUS {
            return match legacy_side {
                1 => 69,
                0 => 71,
                _ => 70,
            };
        }

        if block == BlockId::FARMLAND {
            return if legacy_side == 1 {
                if metadata > 0 {
                    86
                } else {
                    87
                }
            } else {
                2
            };
        }

        if block == BlockId::CROPS {
            return 88 + u32::from(metadata.min(7));
        }

        if block == BlockId::JUKEBOX {
            return if legacy_side == 1 { 75 } else { 74 };
        }

        if block == BlockId::CRAFTING_TABLE {
            return match legacy_side {
                1 => 43,
                0 => 4,
                2 | 4 => 60,
                _ => 59,
            };
        }

        if block == BlockId::CHEST {
            return match legacy_side {
                0 | 1 => 25,
                3 => 27,
                _ => 26,
            };
        }

        if block == BlockId::PUMPKIN || block == BlockId::JACK_O_LANTERN {
            if legacy_side == 0 || legacy_side == 1 {
                return 102;
            }
            let front_side = match metadata & 3 {
                0 => 2,
                1 => 5,
                2 => 3,
                _ => 4,
            };
            if legacy_side == front_side {
                return if block == BlockId::JACK_O_LANTERN {
                    120
                } else {
                    119
                };
            }
            return 118;
        }

        if block == BlockId::FURNACE || block == BlockId::LIT_FURNACE {
            if legacy_side == 0 || legacy_side == 1 {
                return 1;
            }
            if legacy_side == metadata {
                return if block == BlockId::LIT_FURNACE {
                    61
                } else {
                    44
                };
            }
            return 45;
        }

        self.tile_for(block, face)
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
    lighting: Option<&LightingMap>,
) -> Result<ChunkMesh, MeshError> {
    let mut mesh = ChunkMesh {
        chunk_position: Some(chunk_position),
        vertices: Vec::with_capacity(16_384),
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

                let metadata = chunk.get_metadata(local);
                let world_position = BlockPos::new(
                    chunk_position.x * CHUNK_SIZE as i32 + x,
                    y,
                    chunk_position.z * CHUNK_SIZE as i32 + z,
                );

                if is_crossed_plant(block) {
                    let tile = texture_map.tile_for_metadata(block, BlockFace::Top, metadata);
                    let region = atlas.tile_uv(tile)?;
                    let light_level = sample_light(lighting, world_position);
                    append_crossed_plant(&mut mesh, x, y, z, region, light_level, [255, 255, 255]);
                    mesh.visible_faces += 4;
                    continue;
                }

                // Most terrain blocks are full cubes. Avoid allocating a Vec of collision
                // boxes for every stone/dirt/log block during chunk meshing.
                if block.is_fluid() || is_fast_full_cube(block) {
                    for face in BlockFace::ALL {
                        if is_face_visible(chunk, texture_map, x, y, z, block, face) {
                            let tile = texture_map.tile_for_metadata(block, face, metadata);
                            let region = atlas.tile_uv(tile)?;
                            let light_level =
                                sample_light(lighting, offset_block_position(world_position, face));
                            append_face(
                                &mut mesh,
                                x,
                                y,
                                z,
                                face,
                                region,
                                light_level,
                                block_tint(block, face),
                            );
                            mesh.visible_faces += 1;
                        }
                    }
                } else {
                    let boxes = render_boxes(block, metadata);
                    for shape in boxes {
                        for face in BlockFace::ALL {
                            let tile = texture_map.tile_for_metadata(block, face, metadata);
                            let region = atlas.tile_uv(tile)?;
                            let light_level =
                                sample_light(lighting, offset_block_position(world_position, face));
                            append_aabb_face(
                                &mut mesh,
                                x,
                                y,
                                z,
                                face,
                                shape,
                                region,
                                light_level,
                                block_tint(block, face),
                            );
                            mesh.visible_faces += 1;
                        }
                    }
                }
            }
        }
    }

    Ok(mesh)
}

fn offset_block_position(position: BlockPos, face: BlockFace) -> BlockPos {
    let [dx, dy, dz] = face.offset();
    BlockPos::new(position.x + dx, position.y + dy, position.z + dz)
}

fn sample_light(lighting: Option<&LightingMap>, position: BlockPos) -> u8 {
    let Some(lighting) = lighting else {
        return 15;
    };
    let Some(local) = position.local_pos() else {
        return 15;
    };
    lighting
        .get(&position.chunk_pos())
        .map(|chunk| chunk.sky_at(local).max(chunk.block_at(local)))
        // The adjacent chunk can be outside the loaded render window. Keep the exposed
        // boundary lit instead of making the outermost rendered walls pure black.
        .unwrap_or(15)
}

/// The original Alpha terrain atlas stores these two textures as grayscale masks;
/// Minecraft multiplies them by biome colors. Use a vivid temperate-green fallback tint.
fn block_tint(block: BlockId, face: BlockFace) -> [u8; 3] {
    if block == BlockId::GRASS && face == BlockFace::Top {
        [150, 225, 85]
    } else if block == BlockId::LEAVES {
        [135, 215, 105]
    } else {
        [255, 255, 255]
    }
}

fn is_fast_full_cube(block: BlockId) -> bool {
    block.is_solid_for_player()
        && !matches!(
            block,
            BlockId::TORCH
                | BlockId::REDSTONE_TORCH_OFF
                | BlockId::REDSTONE_TORCH_ON
                | BlockId::LADDER
                | BlockId::RAIL
                | BlockId::FENCE
                | BlockId::OAK_STAIRS
                | BlockId::COBBLESTONE_STAIRS
                | BlockId::SLAB
                | BlockId::FARMLAND
                | BlockId::STONE_PRESSURE_PLATE
                | BlockId::WOODEN_PRESSURE_PLATE
                | BlockId::WOODEN_DOOR
                | BlockId::IRON_DOOR
                | BlockId::SNOW_LAYER
                | BlockId::CACTUS
                | BlockId::SOUL_SAND
        )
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

    fn corners(self, min: [f32; 3], max: [f32; 3]) -> [[f32; 3]; 4] {
        let [x, y, z] = min;
        let [x1, y1, z1] = max;
        match self {
            Self::Top => [[x, y1, z], [x, y1, z1], [x1, y1, z1], [x1, y1, z]],
            Self::Bottom => [[x, y, z1], [x, y, z], [x1, y, z], [x1, y, z1]],
            Self::East => [[x1, y, z], [x1, y1, z], [x1, y1, z1], [x1, y, z1]],
            Self::West => [[x, y, z1], [x, y1, z1], [x, y1, z], [x, y, z]],
            Self::South => [[x1, y, z1], [x1, y1, z1], [x, y1, z1], [x, y, z1]],
            Self::North => [[x, y, z], [x, y1, z], [x1, y1, z], [x1, y, z]],
        }
    }

    fn texture_uv(self, region: TextureRegion) -> [[f32; 2]; 4] {
        let left_top = [region.u_min, region.v_min];
        let left_bottom = [region.u_min, region.v_max];
        let right_top = [region.u_max, region.v_min];
        let right_bottom = [region.u_max, region.v_max];
        match self {
            Self::Top => [left_top, left_bottom, right_bottom, right_top],
            Self::Bottom => [left_bottom, left_top, right_top, right_bottom],
            Self::East | Self::West => [left_bottom, left_top, right_top, right_bottom],
            Self::South => [right_bottom, right_top, left_top, left_bottom],
            Self::North => [left_bottom, left_top, right_top, right_bottom],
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

#[allow(clippy::too_many_arguments)]
fn append_face(
    mesh: &mut ChunkMesh,
    x: i32,
    y: i32,
    z: i32,
    face: BlockFace,
    region: TextureRegion,
    light_level: u8,
    tint: [u8; 3],
) {
    append_face_bounds(
        mesh,
        face,
        [x as f32, y as f32, z as f32],
        [x as f32 + 1.0, y as f32 + 1.0, z as f32 + 1.0],
        region,
        light_level,
        tint,
    );
}

#[allow(clippy::too_many_arguments)]
fn append_aabb_face(
    mesh: &mut ChunkMesh,
    x: i32,
    y: i32,
    z: i32,
    face: BlockFace,
    shape: BlockAabb,
    region: TextureRegion,
    light_level: u8,
    tint: [u8; 3],
) {
    let min = [
        x as f32 + shape.min[0] as f32,
        y as f32 + shape.min[1] as f32,
        z as f32 + shape.min[2] as f32,
    ];
    let max = [
        x as f32 + shape.max[0] as f32,
        y as f32 + shape.max[1] as f32,
        z as f32 + shape.max[2] as f32,
    ];
    append_face_bounds(mesh, face, min, max, region, light_level, tint);
}

fn append_face_bounds(
    mesh: &mut ChunkMesh,
    face: BlockFace,
    min: [f32; 3],
    max: [f32; 3],
    region: TextureRegion,
    light_level: u8,
    tint: [u8; 3],
) {
    let corners = face.corners(min, max);
    let uv = face.texture_uv(region);
    let shade = ((u16::from(face.shade()) * u16::from(light_level)) / 15) as u8;
    append_quad(mesh, corners, face.normal(), shade, tint, uv, false);
}

fn append_quad(
    mesh: &mut ChunkMesh,
    corners: [[f32; 3]; 4],
    normal: [i8; 3],
    shade: u8,
    tint: [u8; 3],
    uv: [[f32; 2]; 4],
    reverse: bool,
) {
    let order = if reverse {
        [0_usize, 3, 2, 2, 1, 0]
    } else {
        [0_usize, 1, 2, 2, 3, 0]
    };
    for corner_index in order {
        mesh.vertices.push(MeshVertex {
            position: corners[corner_index],
            normal,
            uv: uv[corner_index],
            shade,
            tint,
        });
    }
}

fn is_crossed_plant(block: BlockId) -> bool {
    matches!(
        block,
        BlockId::SAPLING
            | BlockId::DANDELION
            | BlockId::ROSE
            | BlockId::BROWN_MUSHROOM
            | BlockId::RED_MUSHROOM
            | BlockId::FIRE
            | BlockId::CROPS
            | BlockId::SUGARCANE
    )
}

fn render_boxes(block: BlockId, metadata: u8) -> Vec<BlockAabb> {
    match block {
        BlockId::TORCH | BlockId::REDSTONE_TORCH_OFF | BlockId::REDSTONE_TORCH_ON => {
            vec![BlockAabb::new(
                [7.0 / 16.0, 0.0, 7.0 / 16.0],
                [9.0 / 16.0, 11.0 / 16.0, 9.0 / 16.0],
            )]
        }
        BlockId::LADDER => {
            let thickness = 2.0 / 16.0;
            match metadata & 3 {
                2 => vec![BlockAabb::new([0.0, 0.0, 1.0 - thickness], [1.0, 1.0, 1.0])],
                3 => vec![BlockAabb::new([0.0, 0.0, 0.0], [1.0, 1.0, thickness])],
                4 => vec![BlockAabb::new([1.0 - thickness, 0.0, 0.0], [1.0, 1.0, 1.0])],
                _ => vec![BlockAabb::new([0.0, 0.0, 0.0], [thickness, 1.0, 1.0])],
            }
        }
        BlockId::RAIL => vec![BlockAabb::new([0.0, 0.0, 0.0], [1.0, 1.0 / 16.0, 1.0])],
        BlockId::FENCE => vec![
            BlockAabb::new(
                [6.0 / 16.0, 0.0, 6.0 / 16.0],
                [10.0 / 16.0, 1.5, 10.0 / 16.0],
            ),
            BlockAabb::new(
                [0.0, 6.0 / 16.0, 6.0 / 16.0],
                [1.0, 10.0 / 16.0, 10.0 / 16.0],
            ),
            BlockAabb::new(
                [0.0, 12.0 / 16.0, 6.0 / 16.0],
                [1.0, 14.0 / 16.0, 10.0 / 16.0],
            ),
        ],
        _ => block.collision_boxes(metadata),
    }
}

fn append_crossed_plant(
    mesh: &mut ChunkMesh,
    x: i32,
    y: i32,
    z: i32,
    region: TextureRegion,
    light_level: u8,
    tint: [u8; 3],
) {
    let x0 = x as f32 + 0.12;
    let x1 = x as f32 + 0.88;
    // Lift plant bases a tiny amount above the supporting block face. This avoids
    // coplanar depth overlap with the grass/dirt top while keeping the flower visually grounded.
    let y0 = y as f32 + 0.002;
    let y1 = y as f32 + 0.9;
    let z0 = z as f32 + 0.12;
    let z1 = z as f32 + 0.88;
    let planes = [
        [[x0, y0, z0], [x0, y1, z0], [x1, y1, z1], [x1, y0, z1]],
        [[x1, y0, z0], [x1, y1, z0], [x0, y1, z1], [x0, y0, z1]],
    ];
    let uv = [
        [region.u_min, region.v_max],
        [region.u_min, region.v_min],
        [region.u_max, region.v_min],
        [region.u_max, region.v_max],
    ];
    let shade = ((230_u16 * u16::from(light_level)) / 15) as u8;
    // The GLES renderer disables face culling, so each crossed plane is already
    // visible from both sides. Emitting a reversed duplicate causes overdraw and depth
    // conflicts through transparent flower pixels.
    for plane in planes {
        append_quad(mesh, plane, [0, 0, 0], shade, tint, uv, false);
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
    fn grayscale_grass_and_leaf_atlas_tiles_receive_green_biome_tint() {
        use super::block_tint;

        assert_eq!(block_tint(BlockId::GRASS, BlockFace::Top), [150, 225, 85]);
        assert_eq!(
            block_tint(BlockId::GRASS, BlockFace::North),
            [255, 255, 255]
        );
        assert_eq!(
            block_tint(BlockId::LEAVES, BlockFace::North),
            [135, 215, 105]
        );
        assert_eq!(block_tint(BlockId::STONE, BlockFace::Top), [255, 255, 255]);
    }

    #[test]
    fn vertical_faces_keep_the_atlas_top_row_at_the_block_top() {
        let region = crate::texture::TextureRegion {
            pixel_x: 0,
            pixel_y: 0,
            pixel_width: 16,
            pixel_height: 16,
            u_min: 0.1,
            v_min: 0.2,
            u_max: 0.9,
            v_max: 0.8,
        };
        for face in [
            super::BlockFace::East,
            super::BlockFace::West,
            super::BlockFace::South,
            super::BlockFace::North,
        ] {
            let uv = face.texture_uv(region);
            assert_eq!(uv[1][1], region.v_min, "top edge vertex 1 for {face:?}");
            assert_eq!(uv[2][1], region.v_min, "top edge vertex 2 for {face:?}");
            assert_eq!(uv[0][1], region.v_max, "bottom edge vertex 0 for {face:?}");
            assert_eq!(uv[3][1], region.v_max, "bottom edge vertex 3 for {face:?}");
        }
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
    fn opaque_block_faces_use_light_from_the_exposed_neighbour() {
        use super::build_chunk_mesh_with_lighting;
        use crate::lighting::propagate_lighting;
        use crate::world::World;

        let position = ChunkPos::new(0, 0);
        let mut chunk = Chunk::new(position);
        let stone_position = LocalBlockPos::new(4, 40, 4).expect("valid local coordinate");
        chunk.set_block(stone_position, BlockId::STONE);

        let mut world = World::new();
        world.insert_chunk(chunk);
        let lighting = propagate_lighting(&world);
        let textures = BlockTextureMap::new(0);
        let mesh = build_chunk_mesh_with_lighting(
            position,
            world.get_chunk(position).expect("chunk remains loaded"),
            &block_atlas(),
            &{
                let mut map = textures;
                map.set(BlockId::STONE, 1);
                map
            },
            Some(&lighting),
        )
        .expect("lit stone mesh builds");

        // Face order is Top, Bottom, East, West, South, North. The stone itself has
        // zero sky light, while the air cell immediately east of it has full daylight.
        assert_eq!(mesh.vertices[0].shade, 255);
        assert_eq!(mesh.vertices[12].shade, 204);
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
            [bottom_region.u_min, bottom_region.v_max]
        );
        assert_eq!(
            mesh.vertices[7].uv[1],
            bottom_region.v_min,
            "the underside's opposing edge must use the opposite atlas row"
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
    fn log_metadata_rotates_end_grain_to_the_matching_axis() {
        let textures = BlockTextureMap::new(0);
        assert_eq!(
            textures.tile_for_metadata(BlockId::LOG, BlockFace::Top, 0),
            21
        );
        assert_eq!(
            textures.tile_for_metadata(BlockId::LOG, BlockFace::East, 4),
            21
        );
        assert_eq!(
            textures.tile_for_metadata(BlockId::LOG, BlockFace::North, 4),
            20
        );
        assert_eq!(
            textures.tile_for_metadata(BlockId::LOG, BlockFace::South, 8),
            21
        );
        assert_eq!(
            textures.tile_for_metadata(BlockId::LOG, BlockFace::Top, 8),
            20
        );
    }

    #[test]
    fn alpha_special_blocks_resolve_their_real_face_textures() {
        let textures = BlockTextureMap::new(0);

        assert_eq!(
            textures.tile_for_metadata(BlockId::CACTUS, BlockFace::Top, 0),
            69
        );
        assert_eq!(
            textures.tile_for_metadata(BlockId::CACTUS, BlockFace::Bottom, 0),
            71
        );
        assert_eq!(
            textures.tile_for_metadata(BlockId::CACTUS, BlockFace::East, 0),
            70
        );

        assert_eq!(
            textures.tile_for_metadata(BlockId::FARMLAND, BlockFace::Top, 0),
            87
        );
        assert_eq!(
            textures.tile_for_metadata(BlockId::FARMLAND, BlockFace::Top, 7),
            86
        );
        assert_eq!(
            textures.tile_for_metadata(BlockId::FARMLAND, BlockFace::North, 0),
            2
        );

        assert_eq!(
            textures.tile_for_metadata(BlockId::JUKEBOX, BlockFace::Top, 0),
            75
        );
        assert_eq!(
            textures.tile_for_metadata(BlockId::JUKEBOX, BlockFace::North, 0),
            74
        );

        assert_eq!(
            textures.tile_for_metadata(BlockId::CROPS, BlockFace::Top, 0),
            88
        );
        assert_eq!(
            textures.tile_for_metadata(BlockId::CROPS, BlockFace::Top, 7),
            95
        );

        assert_eq!(
            textures.tile_for_metadata(BlockId::PUMPKIN, BlockFace::Top, 0),
            102
        );
        assert_eq!(
            textures.tile_for_metadata(BlockId::PUMPKIN, BlockFace::North, 0),
            119
        );
        assert_eq!(
            textures.tile_for_metadata(BlockId::PUMPKIN, BlockFace::East, 0),
            118
        );
        assert_eq!(
            textures.tile_for_metadata(BlockId::JACK_O_LANTERN, BlockFace::North, 0),
            120
        );

        assert_eq!(
            textures.tile_for_metadata(BlockId::FURNACE, BlockFace::North, 2),
            44
        );
        assert_eq!(
            textures.tile_for_metadata(BlockId::FURNACE, BlockFace::South, 2),
            45
        );
        assert_eq!(
            textures.tile_for_metadata(BlockId::LIT_FURNACE, BlockFace::North, 2),
            61
        );
        assert_eq!(
            textures.tile_for_metadata(BlockId::FURNACE, BlockFace::Top, 2),
            1
        );
    }

    #[test]
    fn crossed_plant_mesh_uses_two_visible_planes_without_duplicate_faces() {
        let atlas = block_atlas();
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        let mut textures = BlockTextureMap::new(0);
        textures.set(BlockId::DANDELION, 13);
        chunk.set_block(LocalBlockPos::new(2, 30, 3).unwrap(), BlockId::DANDELION);
        let mesh = build_chunk_mesh(ChunkPos::new(0, 0), &chunk, &atlas, &textures)
            .expect("plant model builds");
        assert_eq!(mesh.vertex_count(), 12);
        assert_eq!(mesh.visible_faces, 4);
        assert!(mesh
            .vertices
            .iter()
            .any(|vertex| (vertex.position[1] - 30.002).abs() < 1.0e-5));
        assert!(mesh
            .vertices
            .iter()
            .any(|vertex| (vertex.position[1] - 30.9).abs() < 1.0e-5));
    }

    #[test]
    fn partial_block_model_uses_fractional_geometry() {
        let atlas = block_atlas();
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        let mut textures = BlockTextureMap::new(0);
        textures.set(BlockId::SLAB, 6);
        chunk.set_block(LocalBlockPos::new(1, 20, 1).unwrap(), BlockId::SLAB);
        let mesh = build_chunk_mesh(ChunkPos::new(0, 0), &chunk, &atlas, &textures)
            .expect("slab model builds");
        assert!(mesh
            .vertices
            .iter()
            .all(|vertex| vertex.position[1] <= 20.5));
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

        assert_eq!(packed.len(), mesh.vertex_count() * 9);
        assert_eq!(packed.len(), 36 * 9);
        assert_eq!(packed[0], mesh.vertices[0].position[0]);
        assert_eq!(packed[3], mesh.vertices[0].uv[0]);
        assert_eq!(packed[5], 1.0);
        assert_eq!(&packed[6..9], &[1.0, 1.0, 1.0]);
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
