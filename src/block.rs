//! Legacy Alpha block identifiers (numeric IDs are part of the save format).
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
    pub const UNUSED_21: Self = Self(21);
    pub const UNUSED_22: Self = Self(22);
    pub const UNUSED_23: Self = Self(23);
    pub const UNUSED_24: Self = Self(24);
    pub const UNUSED_25: Self = Self(25);
    pub const UNUSED_26: Self = Self(26);
    pub const UNUSED_27: Self = Self(27);
    pub const UNUSED_28: Self = Self(28);
    pub const UNUSED_29: Self = Self(29);
    pub const UNUSED_30: Self = Self(30);
    pub const UNUSED_31: Self = Self(31);
    pub const UNUSED_32: Self = Self(32);
    pub const UNUSED_33: Self = Self(33);
    pub const UNUSED_34: Self = Self(34);
    pub const WOOL: Self = Self(35);
    pub const UNUSED_36: Self = Self(36);
    pub const DANDELION: Self = Self(37);
    pub const ROSE: Self = Self(38);
    pub const BROWN_MUSHROOM: Self = Self(39);
    pub const RED_MUSHROOM: Self = Self(40);
    pub const GOLD_BLOCK: Self = Self(41);
    pub const IRON_BLOCK: Self = Self(42);
    pub const DOUBLE_SLAB: Self = Self(43);
    pub const SLAB: Self = Self(44);
    pub const BRICKS: Self = Self(45);
    pub const TNT: Self = Self(46);
    pub const BOOKSHELF: Self = Self(47);
    pub const MOSS_STONE: Self = Self(48);
    pub const OBSIDIAN: Self = Self(49);
    pub const TORCH: Self = Self(50);
    pub const FIRE: Self = Self(51);
    pub const MOB_SPAWNER: Self = Self(52);
    pub const OAK_STAIRS: Self = Self(53);
    pub const CHEST: Self = Self(54);
    pub const REDSTONE_WIRE: Self = Self(55);
    pub const DIAMOND_ORE: Self = Self(56);
    pub const DIAMOND_BLOCK: Self = Self(57);
    pub const CRAFTING_TABLE: Self = Self(58);
    pub const CROPS: Self = Self(59);
    pub const FARMLAND: Self = Self(60);
    pub const FURNACE: Self = Self(61);
    pub const LIT_FURNACE: Self = Self(62);
    pub const SIGN_POST: Self = Self(63);
    pub const WOODEN_DOOR: Self = Self(64);
    pub const LADDER: Self = Self(65);
    pub const RAIL: Self = Self(66);
    pub const COBBLESTONE_STAIRS: Self = Self(67);
    pub const WALL_SIGN: Self = Self(68);
    pub const LEVER: Self = Self(69);
    pub const STONE_PRESSURE_PLATE: Self = Self(70);
    pub const IRON_DOOR: Self = Self(71);
    pub const WOODEN_PRESSURE_PLATE: Self = Self(72);
    pub const REDSTONE_ORE: Self = Self(73);
    pub const GLOWING_REDSTONE_ORE: Self = Self(74);
    pub const REDSTONE_TORCH_OFF: Self = Self(75);
    pub const REDSTONE_TORCH_ON: Self = Self(76);
    pub const STONE_BUTTON: Self = Self(77);
    pub const SNOW_LAYER: Self = Self(78);
    pub const ICE: Self = Self(79);
    pub const SNOW_BLOCK: Self = Self(80);
    pub const CACTUS: Self = Self(81);
    pub const CLAY: Self = Self(82);
    pub const SUGARCANE: Self = Self(83);
    pub const JUKEBOX: Self = Self(84);
    pub const FENCE: Self = Self(85);
    pub const PUMPKIN: Self = Self(86);
    pub const NETHERRACK: Self = Self(87);
    pub const SOUL_SAND: Self = Self(88);
    pub const GLOWSTONE: Self = Self(89);
    pub const PORTAL: Self = Self(90);
    pub const JACK_O_LANTERN: Self = Self(91);
    #[must_use]
    pub const fn new(raw_id: u8) -> Self {
        Self(raw_id)
    }
    #[must_use]
    pub const fn raw(self) -> u8 {
        self.0
    }
    #[must_use]
    pub const fn is_air(self) -> bool {
        self.0 == 0
    }
    #[must_use]
    pub const fn is_water(self) -> bool {
        self.0 == 8 || self.0 == 9
    }
    #[must_use]
    pub const fn is_lava(self) -> bool {
        self.0 == 10 || self.0 == 11
    }
    #[must_use]
    pub const fn is_fluid(self) -> bool {
        self.is_water() || self.is_lava()
    }

    /// Legacy block slipperiness (Block.bt in Alpha 1.2.6).
    #[must_use]
    pub const fn friction(self) -> f64 {
        match self.0 {
            79 => 0.98,
            _ => 0.6,
        }
    }

    /// Light emitted by the registered Alpha block, on the 0..=15 light scale.
    #[must_use]
    pub const fn light_emission(self) -> u8 {
        match self.0 {
            10 | 11 | 51 | 89 | 91 => 15,
            50 => 14,
            62 => 13,
            74 => 9,
            76 => 7,
            90 => 11,
            _ => 0,
        }
    }

    /// Whether this numeric ID has a block definition in the Alpha 1.2.6 registry.
    /// ID zero is air, not a registered Block instance.
    #[must_use]
    pub const fn has_alpha_block_definition(self) -> bool {
        matches!(self.0, 1..=20 | 35 | 37..=91)
    }
    #[must_use]
    pub const fn is_solid_for_player(self) -> bool {
        !matches!(
            self.0,
            0 | 6
                | 8
                | 9
                | 10
                | 11
                | 37
                | 38
                | 39
                | 40
                | 50
                | 51
                | 55
                | 59
                | 63
                | 64
                | 65
                | 68
                | 69
                | 71
                | 75
                | 76
                | 77
                | 78
                | 83
                | 90
        )
    }
    #[must_use]
    pub const fn blocks_sky_light(self) -> bool {
        !matches!(
            self.0,
            0 | 6
                | 8
                | 9
                | 10
                | 11
                | 18
                | 30
                | 31
                | 32
                | 37
                | 38
                | 39
                | 40
                | 50
                | 51
                | 55
                | 59
                | 63
                | 64
                | 65
                | 68
                | 69
                | 71
                | 75
                | 76
                | 77
                | 78
                | 83
                | 90
        )
    }
}
impl From<u8> for BlockId {
    fn from(v: u8) -> Self {
        Self::new(v)
    }
}
impl From<BlockId> for u8 {
    fn from(v: BlockId) -> Self {
        v.raw()
    }
}
#[cfg(test)]
mod tests {
    use super::BlockId;
    #[test]
    fn unknown_ids_are_preserved() {
        let b = BlockId::new(247);
        assert_eq!(b.raw(), 247);
        assert!(!b.is_air());
    }
    #[test]
    fn liquid_and_collision_categories_are_distinct() {
        assert!(BlockId::WATER_STILL.is_water());
        assert!(BlockId::LAVA_STILL.is_lava());
        assert!(!BlockId::WATER_STILL.is_solid_for_player());
        assert!(BlockId::GLASS.is_solid_for_player());
    }
    #[test]
    fn alpha_registry_keeps_post_beta_slots_unregistered() {
        for id in 21..=34 {
            assert!(!BlockId::new(id).has_alpha_block_definition());
        }
        assert!(!BlockId::new(36).has_alpha_block_definition());
        assert!(BlockId::WOOL.has_alpha_block_definition());
        assert!(BlockId::STONE.has_alpha_block_definition());
    }

    #[test]
    fn legacy_friction_and_emission_match_block_definitions() {
        assert_eq!(BlockId::ICE.friction(), 0.98);
        assert_eq!(BlockId::STONE.friction(), 0.6);
        assert_eq!(BlockId::TORCH.light_emission(), 14);
        assert_eq!(BlockId::LAVA_STILL.light_emission(), 15);
        assert_eq!(BlockId::LIT_FURNACE.light_emission(), 13);
        assert_eq!(BlockId::GLOWING_REDSTONE_ORE.light_emission(), 9);
        assert_eq!(BlockId::PORTAL.light_emission(), 11);
        assert_eq!(BlockId::JACK_O_LANTERN.light_emission(), 15);
    }

}
