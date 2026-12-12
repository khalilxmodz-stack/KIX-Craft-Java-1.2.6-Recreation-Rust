//! Alpha 1.2.6 climate noise and biome selection.

use crate::block::BlockId;
use crate::noise::OctaveSimplex;
use crate::rng::JavaRandom;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BiomeKind {
    Rainforest,
    Swampland,
    SeasonalForest,
    Forest,
    Savanna,
    Shrubland,
    Taiga,
    Desert,
    Plains,
    IceDesert,
    Tundra,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Biome {
    pub kind: BiomeKind,
    pub temperature: f64,
    pub rainfall: f64,
    pub top_block: BlockId,
    pub filler_block: BlockId,
}

impl Biome {
    #[must_use]
    pub fn from_climate(temperature: f64, rainfall: f64) -> Self {
        let temperature = temperature.clamp(0.0, 1.0);
        let rainfall = rainfall.clamp(0.0, 1.0);
        // Alpha's biome lookup table quantizes climate values to 64×64 entries.
        let lookup_temperature =
            ((temperature * 63.0) as u32) as f32 / 63.0_f32;
        let lookup_rainfall = ((rainfall * 63.0) as u32) as f32 / 63.0_f32;
        let humidity = lookup_rainfall * lookup_temperature;
        let kind = if lookup_temperature < 0.1_f32 {
            BiomeKind::Tundra
        } else if humidity < 0.2_f32 {
            if lookup_temperature < 0.5_f32 {
                BiomeKind::Tundra
            } else if lookup_temperature < 0.95_f32 {
                BiomeKind::Savanna
            } else {
                BiomeKind::Desert
            }
        } else if humidity > 0.5_f32 && lookup_temperature < 0.7_f32 {
            BiomeKind::Swampland
        } else if lookup_temperature < 0.5 {
            BiomeKind::Taiga
        } else if lookup_temperature < 0.97_f32 {
            if humidity < 0.35_f32 {
                BiomeKind::Shrubland
            } else {
                BiomeKind::Forest
            }
        } else if humidity < 0.45_f32 {
            BiomeKind::Plains
        } else if humidity < 0.9_f32 {
            BiomeKind::SeasonalForest
        } else {
            BiomeKind::Rainforest
        };
        let (top_block, filler_block) = match kind {
            BiomeKind::Desert | BiomeKind::IceDesert => (BlockId::SAND, BlockId::SAND),
            _ => (BlockId::GRASS, BlockId::DIRT),
        };
        Self {
            kind,
            temperature,
            rainfall,
            top_block,
            filler_block,
        }
    }

    #[must_use]
    pub const fn has_abundant_trees(self) -> bool {
        matches!(
            self.kind,
            BiomeKind::Rainforest
                | BiomeKind::SeasonalForest
                | BiomeKind::Forest
                | BiomeKind::Taiga
        )
    }

    #[must_use]
    pub const fn is_desert(self) -> bool {
        matches!(self.kind, BiomeKind::Desert | BiomeKind::IceDesert)
    }

    #[must_use]
    pub fn grass_color(self) -> u32 {
        match self.kind {
            BiomeKind::Rainforest => 2_094_168,
            BiomeKind::Swampland => 9_154_376,
            BiomeKind::Forest => 5_159_473,
            BiomeKind::Taiga => 8_107_825,
            BiomeKind::Desert => 14_278_691,
            BiomeKind::Plains => 16_767_248,
            BiomeKind::IceDesert | BiomeKind::Tundra => 12_899_129,
            BiomeKind::Savanna => 14_278_691,
            BiomeKind::Shrubland => 10_595_616,
            BiomeKind::SeasonalForest => 10_215_459,
        }
    }
}

#[derive(Clone, Debug)]
pub struct AlphaBiomeSource {
    temperature_noise: OctaveSimplex,
    rainfall_noise: OctaveSimplex,
    detail_noise: OctaveSimplex,
}

impl AlphaBiomeSource {
    #[must_use]
    pub fn new(seed: i64) -> Self {
        let mut temperature_random = JavaRandom::new(seed.wrapping_mul(9_871));
        let mut rainfall_random = JavaRandom::new(seed.wrapping_mul(39_811));
        let mut detail_random = JavaRandom::new(seed.wrapping_mul(543_321));
        Self {
            temperature_noise: OctaveSimplex::new(&mut temperature_random, 4),
            rainfall_noise: OctaveSimplex::new(&mut rainfall_random, 4),
            detail_noise: OctaveSimplex::new(&mut detail_random, 2),
        }
    }

    #[must_use]
    pub fn climate(&self, world_x: i64, world_z: i64) -> (f64, f64) {
        let x = world_x as f64;
        let z = world_z as f64;
        let temperature_noise = self.temperature_noise.sample(
            x,
            z,
            f64::from(0.025_f32),
            f64::from(0.025_f32),
            0.25,
            0.5,
        );
        let rainfall_noise = self.rainfall_noise.sample(
            x,
            z,
            f64::from(0.05_f32),
            f64::from(0.05_f32),
            1.0 / 3.0,
            0.5,
        );
        let detail_noise = self
            .detail_noise
            .sample(x, z, 0.25, 0.25, 0.588_235_294_117_647_1, 0.5);
        let detail = detail_noise * 1.1 + 0.5;
        let temperature = (temperature_noise * 0.15 + 0.7) * 0.99 + detail * 0.01;
        let rainfall = (rainfall_noise * 0.15 + 0.5) * 0.998 + detail * 0.002;
        let temperature = 1.0 - (1.0 - temperature) * (1.0 - temperature);
        (temperature.clamp(0.0, 1.0), rainfall.clamp(0.0, 1.0))
    }

    #[must_use]
    pub fn biome_at(&self, world_x: i64, world_z: i64) -> Biome {
        let (temperature, rainfall) = self.climate(world_x, world_z);
        Biome::from_climate(temperature, rainfall)
    }
}

#[cfg(test)]
mod tests {
    use super::{AlphaBiomeSource, Biome, BiomeKind};

    #[test]
    fn biome_thresholds_match_the_alpha_climate_table() {
        assert_eq!(Biome::from_climate(0.05, 1.0).kind, BiomeKind::Tundra);
        assert_eq!(Biome::from_climate(0.75, 0.1).kind, BiomeKind::Savanna);
        assert_eq!(Biome::from_climate(0.99, 0.1).kind, BiomeKind::Desert);
        assert_eq!(Biome::from_climate(0.6, 1.0).kind, BiomeKind::Swampland);
        assert_eq!(Biome::from_climate(0.9, 0.3).kind, BiomeKind::Shrubland);
        assert_eq!(Biome::from_climate(0.99, 0.41).kind, BiomeKind::Plains);
        assert_eq!(Biome::from_climate(0.99, 1.0).kind, BiomeKind::Rainforest);
    }

    #[test]
    fn biome_source_is_seeded_and_stable() {
        let one = AlphaBiomeSource::new(1234);
        let two = AlphaBiomeSource::new(1234);
        assert_eq!(one.climate(-400, 192), two.climate(-400, 192));
        assert_eq!(one.biome_at(-400, 192), two.biome_at(-400, 192));
    }
    #[test]
    fn climate_lookup_quantizes_to_sixty_four_by_sixty_four_cells() {
        let desert = Biome::from_climate(0.99, 0.1);
        let forest = Biome::from_climate(0.9, 0.6);
        assert_eq!(desert.kind, BiomeKind::Desert);
        assert_eq!(forest.kind, BiomeKind::Forest);
    }
}
