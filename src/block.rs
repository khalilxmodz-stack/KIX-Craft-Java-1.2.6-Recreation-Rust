//! Stable numeric block identifiers used by the legacy world format.

/// A raw legacy block identifier.
///
/// Unknown values are preserved instead of being rejected. This is important when reading worlds
/// that contain block IDs not yet implemented by this project.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
#[repr(transparent)]
pub struct BlockId(u8);

impl BlockId {
    pub const AIR: Self = Self(0);
    pub const STONE: Self = Self(1);
    pub const GRASS: Self = Self(2);
    pub const DIRT: Self = Self(3);
    pub const COBBLESTONE: Self = Self(4);
    pub const PLANKS: Self = Self(5);
    pub const SAPLING: Self = Self(6);
    pub const BEDROCK: Self = Self(7);
    pub const WATER_FLOWING: Self = Self(8);
    pub const WATER_STILL: Self = Self(9);
    pub const LAVA_FLOWING: Self = Self(10);
    pub const LAVA_STILL: Self = Self(11);
    pub const SAND: Self = Self(12);
    pub const GRAVEL: Self = Self(13);
    pub const GOLD_ORE: Self = Self(14);
    pub const IRON_ORE: Self = Self(15);
    pub const COAL_ORE: Self = Self(16);
    pub const LOG: Self = Self(17);
    pub const LEAVES: Self = Self(18);
    pub const SPONGE: Self = Self(19);
    pub const GLASS: Self = Self(20);

    /// Creates a block identifier without discarding unknown legacy values.
    #[must_use]
    pub const fn new(raw_id: u8) -> Self {
        Self(raw_id)
    }

    /// Returns the numeric value stored in the old block array.
    #[must_use]
    pub const fn raw(self) -> u8 {
        self.0
    }

    /// Returns true when this identifier represents air.
    #[must_use]
    pub const fn is_air(self) -> bool {
        self.0 == Self::AIR.0
    }
}

impl From<u8> for BlockId {
    fn from(value: u8) -> Self {
        Self::new(value)
    }
}

impl From<BlockId> for u8 {
    fn from(value: BlockId) -> Self {
        value.raw()
    }
}

#[cfg(test)]
mod tests {
    use super::BlockId;

    #[test]
    fn unknown_ids_are_preserved() {
        let block = BlockId::new(247);

        assert_eq!(block.raw(), 247);
        assert!(!block.is_air());
    }

    #[test]
    fn air_is_zero() {
        assert!(BlockId::AIR.is_air());
        assert_eq!(BlockId::AIR.raw(), 0);
    }
}
