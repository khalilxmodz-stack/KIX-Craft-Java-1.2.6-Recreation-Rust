//! World, chunk, and local block coordinates.

use crate::{CHUNK_SIZE, WORLD_HEIGHT};

/// An integer position in the world.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl BlockPos {
    #[must_use]
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    /// Finds the containing chunk, using floor division for negative coordinates.
    #[must_use]
    pub fn chunk_pos(self) -> ChunkPos {
        let size = CHUNK_SIZE as i32;
        ChunkPos::new(self.x.div_euclid(size), self.z.div_euclid(size))
    }

    /// Converts this world position to a valid local position inside its chunk.
    #[must_use]
    pub fn local_pos(self) -> Option<LocalBlockPos> {
        if !(0..WORLD_HEIGHT as i32).contains(&self.y) {
            return None;
        }

        let size = CHUNK_SIZE as i32;
        LocalBlockPos::new(
            self.x.rem_euclid(size) as u8,
            self.y as u8,
            self.z.rem_euclid(size) as u8,
        )
    }
}

/// Coordinates of a chunk in the infinite horizontal chunk grid.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ChunkPos {
    pub x: i32,
    pub z: i32,
}

impl ChunkPos {
    #[must_use]
    pub const fn new(x: i32, z: i32) -> Self {
        Self { x, z }
    }
}

/// A position inside one chunk.
///
/// Values can only be constructed through LocalBlockPos::new, which validates the bounds.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct LocalBlockPos {
    x: u8,
    y: u8,
    z: u8,
}

impl LocalBlockPos {
    #[must_use]
    pub const fn new(x: u8, y: u8, z: u8) -> Option<Self> {
        if x < CHUNK_SIZE as u8 && y < WORLD_HEIGHT as u8 && z < CHUNK_SIZE as u8 {
            Some(Self { x, y, z })
        } else {
            None
        }
    }

    #[must_use]
    pub const fn x(self) -> u8 {
        self.x
    }

    #[must_use]
    pub const fn y(self) -> u8 {
        self.y
    }

    #[must_use]
    pub const fn z(self) -> u8 {
        self.z
    }
}

#[cfg(test)]
mod tests {
    use super::{BlockPos, ChunkPos, LocalBlockPos};

    #[test]
    fn negative_world_coordinates_use_floor_chunk_mapping() {
        let position = BlockPos::new(-1, 64, -17);

        assert_eq!(position.chunk_pos(), ChunkPos::new(-1, -2));
        assert_eq!(position.local_pos(), LocalBlockPos::new(15, 64, 15));
    }

    #[test]
    fn vertical_bounds_are_checked() {
        assert_eq!(BlockPos::new(0, -1, 0).local_pos(), None);
        assert_eq!(BlockPos::new(0, 128, 0).local_pos(), None);
        assert!(BlockPos::new(0, 127, 0).local_pos().is_some());
    }
}
