//! Embedded PNG textures, RGBA decoding, and grid-based texture atlases.
//!
//! The atlas uses top-left image coordinates. UV values returned here use the same convention.
//! A backend that uploads top-to-bottom bitmap rows directly (as Android GLUtils does) must not
//! flip V. A backend that explicitly reverses the rows should flip V exactly once.

use std::collections::BTreeMap;
use std::fmt;
use std::io::Cursor;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum TextureCategory {
    Blocks,
    Particles,
    Gui,
    Items,
    Mobs,
    Environment,
    Font,
    Misc,
}

#[derive(Clone, Copy)]
pub struct EmbeddedTextureAsset {
    pub path: &'static str,
    pub category: TextureCategory,
    bytes: &'static [u8],
}

const EMBEDDED_ASSETS: &[EmbeddedTextureAsset] = &[
    EmbeddedTextureAsset {
        path: "texture/block/blocks.png",
        category: TextureCategory::Blocks,
        bytes: include_bytes!("../texture/block/blocks.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/block/particles.png",
        category: TextureCategory::Particles,
        bytes: include_bytes!("../texture/block/particles.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/environment/clouds.png",
        category: TextureCategory::Environment,
        bytes: include_bytes!("../texture/environment/clouds.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/environment/rain.png",
        category: TextureCategory::Environment,
        bytes: include_bytes!("../texture/environment/rain.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/environment/snow.png",
        category: TextureCategory::Environment,
        bytes: include_bytes!("../texture/environment/snow.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/font/default.png",
        category: TextureCategory::Font,
        bytes: include_bytes!("../texture/font/default.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/gui/background.png",
        category: TextureCategory::Gui,
        bytes: include_bytes!("../texture/gui/background.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/gui/container.png",
        category: TextureCategory::Gui,
        bytes: include_bytes!("../texture/gui/container.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/gui/crafting.png",
        category: TextureCategory::Gui,
        bytes: include_bytes!("../texture/gui/crafting.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/gui/furnace.png",
        category: TextureCategory::Gui,
        bytes: include_bytes!("../texture/gui/furnace.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/gui/gui.png",
        category: TextureCategory::Gui,
        bytes: include_bytes!("../texture/gui/gui.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/gui/inventory.png",
        category: TextureCategory::Gui,
        bytes: include_bytes!("../texture/gui/inventory.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/gui/items.png",
        category: TextureCategory::Items,
        bytes: include_bytes!("../texture/gui/items.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/gui/logo.png",
        category: TextureCategory::Gui,
        bytes: include_bytes!("../texture/gui/logo.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/gui/unknown_pack.png",
        category: TextureCategory::Gui,
        bytes: include_bytes!("../texture/gui/unknown_pack.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/mob/char.png",
        category: TextureCategory::Mobs,
        bytes: include_bytes!("../texture/mob/char.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/mob/chicken.png",
        category: TextureCategory::Mobs,
        bytes: include_bytes!("../texture/mob/chicken.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/mob/cow.png",
        category: TextureCategory::Mobs,
        bytes: include_bytes!("../texture/mob/cow.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/mob/creeper.png",
        category: TextureCategory::Mobs,
        bytes: include_bytes!("../texture/mob/creeper.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/mob/ghast.png",
        category: TextureCategory::Mobs,
        bytes: include_bytes!("../texture/mob/ghast.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/mob/ghast_fire.png",
        category: TextureCategory::Mobs,
        bytes: include_bytes!("../texture/mob/ghast_fire.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/mob/pig.png",
        category: TextureCategory::Mobs,
        bytes: include_bytes!("../texture/mob/pig.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/mob/pigman.png",
        category: TextureCategory::Mobs,
        bytes: include_bytes!("../texture/mob/pigman.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/mob/pigzombie.png",
        category: TextureCategory::Mobs,
        bytes: include_bytes!("../texture/mob/pigzombie.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/mob/saddle.png",
        category: TextureCategory::Mobs,
        bytes: include_bytes!("../texture/mob/saddle.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/mob/sheep.png",
        category: TextureCategory::Mobs,
        bytes: include_bytes!("../texture/mob/sheep.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/mob/sheep_fur.png",
        category: TextureCategory::Mobs,
        bytes: include_bytes!("../texture/mob/sheep_fur.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/mob/skeleton.png",
        category: TextureCategory::Mobs,
        bytes: include_bytes!("../texture/mob/skeleton.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/mob/slime.png",
        category: TextureCategory::Mobs,
        bytes: include_bytes!("../texture/mob/slime.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/mob/spider.png",
        category: TextureCategory::Mobs,
        bytes: include_bytes!("../texture/mob/spider.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/mob/spider_eyes.png",
        category: TextureCategory::Mobs,
        bytes: include_bytes!("../texture/mob/spider_eyes.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/mob/zombie.png",
        category: TextureCategory::Mobs,
        bytes: include_bytes!("../texture/mob/zombie.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/misc/dial.png",
        category: TextureCategory::Misc,
        bytes: include_bytes!("../texture/misc/dial.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/misc/foliagecolor.png",
        category: TextureCategory::Misc,
        bytes: include_bytes!("../texture/misc/foliagecolor.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/misc/grasscolor.png",
        category: TextureCategory::Misc,
        bytes: include_bytes!("../texture/misc/grasscolor.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/misc/pumpkinblur.png",
        category: TextureCategory::Misc,
        bytes: include_bytes!("../texture/misc/pumpkinblur.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/misc/shadow.png",
        category: TextureCategory::Misc,
        bytes: include_bytes!("../texture/misc/shadow.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/misc/vignette.png",
        category: TextureCategory::Misc,
        bytes: include_bytes!("../texture/misc/vignette.png"),
    },
    EmbeddedTextureAsset {
        path: "texture/misc/water.png",
        category: TextureCategory::Misc,
        bytes: include_bytes!("../texture/misc/water.png"),
    },
];

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DecodedTexture {
    width: u32,
    height: u32,
    rgba8: Vec<u8>,
}

impl DecodedTexture {
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    #[must_use]
    pub fn pixels(&self) -> &[u8] {
        &self.rgba8
    }

    #[must_use]
    pub fn into_pixels(self) -> Vec<u8> {
        self.rgba8
    }

    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }

        let index = ((y * self.width + x) * 4) as usize;
        Some([
            self.rgba8[index],
            self.rgba8[index + 1],
            self.rgba8[index + 2],
            self.rgba8[index + 3],
        ])
    }
}

#[derive(Clone, Debug, Default)]
pub struct TextureCatalog {
    textures: BTreeMap<&'static str, DecodedTexture>,
    categories: BTreeMap<&'static str, TextureCategory>,
}

impl TextureCatalog {
    /// Decodes every PNG included in the repository at compile time.
    pub fn load_embedded() -> Result<Self, TextureError> {
        let mut catalog = Self::default();

        for asset in EMBEDDED_ASSETS {
            let decoded = decode_png(asset.bytes)?;
            catalog.textures.insert(asset.path, decoded);
            catalog.categories.insert(asset.path, asset.category);
        }

        Ok(catalog)
    }

    #[must_use]
    pub fn get(&self, path: &str) -> Option<&DecodedTexture> {
        self.textures.get(path)
    }

    #[must_use]
    pub fn category(&self, path: &str) -> Option<TextureCategory> {
        self.categories.get(path).copied()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.textures.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.textures.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&'static str, &DecodedTexture)> {
        self.textures.iter().map(|(path, texture)| (*path, texture))
    }
}

/// Converts PNG data to tightly packed 8-bit RGBA pixels.
pub fn decode_png(bytes: &[u8]) -> Result<DecodedTexture, TextureError> {
    let cursor = Cursor::new(bytes);
    let mut decoder = png::Decoder::new(cursor);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);

    let mut reader = decoder
        .read_info()
        .map_err(|error| TextureError::Png(error.to_string()))?;

    let width = reader.info().width;
    let height = reader.info().height;
    validate_dimensions(width, height)?;

    let buffer_size = reader
        .output_buffer_size()
        .ok_or(TextureError::InvalidBufferSize)?;
    let mut source = vec![0; buffer_size];
    let info = reader
        .next_frame(&mut source)
        .map_err(|error| TextureError::Png(error.to_string()))?;
    let source = &source[..info.buffer_size()];

    let pixel_count = (width as usize)
        .checked_mul(height as usize)
        .ok_or(TextureError::ImageTooLarge)?;
    let mut rgba8 = Vec::with_capacity(
        pixel_count
            .checked_mul(4)
            .ok_or(TextureError::ImageTooLarge)?,
    );

    match info.color_type {
        png::ColorType::Rgba => rgba8.extend_from_slice(source),
        png::ColorType::Rgb => {
            for pixel in source.chunks_exact(3) {
                rgba8.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
            }
        }
        png::ColorType::Grayscale => {
            for gray in source {
                rgba8.extend_from_slice(&[*gray, *gray, *gray, 255]);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for pixel in source.chunks_exact(2) {
                rgba8.extend_from_slice(&[pixel[0], pixel[0], pixel[0], pixel[1]]);
            }
        }
        png::ColorType::Indexed => return Err(TextureError::PaletteNotExpanded),
    }

    if rgba8.len() != pixel_count * 4 {
        return Err(TextureError::InvalidBufferSize);
    }

    Ok(DecodedTexture {
        width,
        height,
        rgba8,
    })
}

fn validate_dimensions(width: u32, height: u32) -> Result<(), TextureError> {
    if width == 0 || height == 0 {
        return Err(TextureError::EmptyImage);
    }

    if width > 8192 || height > 8192 || u64::from(width) * u64::from(height) > 16_777_216 {
        return Err(TextureError::ImageTooLarge);
    }

    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextureRegion {
    pub pixel_x: u32,
    pub pixel_y: u32,
    pub pixel_width: u32,
    pub pixel_height: u32,
    pub u_min: f32,
    pub v_min: f32,
    pub u_max: f32,
    pub v_max: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextureAtlas {
    texture: DecodedTexture,
    tile_width: u32,
    tile_height: u32,
    columns: u32,
    rows: u32,
}

impl TextureAtlas {
    /// Creates an atlas from a decoded image and fixed-size cells.
    pub fn new(
        texture: DecodedTexture,
        tile_width: u32,
        tile_height: u32,
    ) -> Result<Self, TextureError> {
        if tile_width == 0 || tile_height == 0 {
            return Err(TextureError::InvalidTileSize);
        }

        if texture.width % tile_width != 0 || texture.height % tile_height != 0 {
            return Err(TextureError::AtlasDimensionsNotDivisible);
        }

        Ok(Self {
            columns: texture.width / tile_width,
            rows: texture.height / tile_height,
            texture,
            tile_width,
            tile_height,
        })
    }

    /// Creates the project's block atlas using the current 16 x 16 pixel tile grid.
    pub fn embedded_blocks(catalog: &TextureCatalog) -> Result<Self, TextureError> {
        let texture = catalog.get("texture/block/blocks.png").cloned().ok_or(
            TextureError::MissingEmbeddedAsset("texture/block/blocks.png"),
        )?;

        Self::new(texture, 16, 16)
    }

    #[must_use]
    pub const fn columns(&self) -> u32 {
        self.columns
    }

    #[must_use]
    pub const fn rows(&self) -> u32 {
        self.rows
    }

    #[must_use]
    pub const fn tile_count(&self) -> u32 {
        self.columns * self.rows
    }

    #[must_use]
    pub const fn texture(&self) -> &DecodedTexture {
        &self.texture
    }

    /// Returns a UV rectangle for one row-major tile index.
    pub fn tile_uv(&self, tile_index: u32) -> Result<TextureRegion, TextureError> {
        if tile_index >= self.tile_count() {
            return Err(TextureError::TileIndexOutOfRange {
                index: tile_index,
                count: self.tile_count(),
            });
        }

        let column = tile_index % self.columns;
        let row = tile_index / self.columns;
        let pixel_x = column * self.tile_width;
        let pixel_y = row * self.tile_height;

        Ok(TextureRegion {
            pixel_x,
            pixel_y,
            pixel_width: self.tile_width,
            pixel_height: self.tile_height,
            // Keep sampling half a texel inside the cell. With GL_NEAREST this
            // prevents exact edge coordinates from selecting a neighbouring block tile.
            u_min: (pixel_x as f32 + 0.5) / self.texture.width as f32,
            v_min: (pixel_y as f32 + 0.5) / self.texture.height as f32,
            u_max: (pixel_x as f32 + self.tile_width as f32 - 0.5) / self.texture.width as f32,
            v_max: (pixel_y as f32 + self.tile_height as f32 - 0.5) / self.texture.height as f32,
        })
    }
}

#[derive(Debug)]
pub enum TextureError {
    Png(String),
    EmptyImage,
    ImageTooLarge,
    InvalidBufferSize,
    PaletteNotExpanded,
    InvalidTileSize,
    AtlasDimensionsNotDivisible,
    TileIndexOutOfRange { index: u32, count: u32 },
    MissingEmbeddedAsset(&'static str),
}

impl fmt::Display for TextureError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Png(error) => write!(formatter, "PNG decoding failed: {error}"),
            Self::EmptyImage => write!(formatter, "PNG image has zero width or height"),
            Self::ImageTooLarge => write!(formatter, "PNG image exceeds the 16-megapixel limit"),
            Self::InvalidBufferSize => {
                write!(formatter, "PNG decoder returned an invalid pixel buffer")
            }
            Self::PaletteNotExpanded => write!(formatter, "PNG palette was not expanded to RGB"),
            Self::InvalidTileSize => {
                write!(formatter, "texture atlas tile dimensions must be non-zero")
            }
            Self::AtlasDimensionsNotDivisible => {
                write!(
                    formatter,
                    "texture dimensions must be divisible by tile dimensions"
                )
            }
            Self::TileIndexOutOfRange { index, count } => {
                write!(
                    formatter,
                    "texture tile index {index} is outside atlas size {count}"
                )
            }
            Self::MissingEmbeddedAsset(path) => {
                write!(formatter, "embedded texture asset is missing: {path}")
            }
        }
    }
}

impl std::error::Error for TextureError {}

#[cfg(test)]
mod tests {
    use super::{decode_png, TextureAtlas, TextureCatalog};

    #[test]
    fn all_uploaded_png_assets_decode_to_rgba() {
        let catalog = TextureCatalog::load_embedded().expect("all embedded PNGs must decode");

        assert_eq!(catalog.len(), 39);
        assert_eq!(
            catalog
                .get("texture/block/blocks.png")
                .map(|texture| (texture.width(), texture.height())),
            Some((256, 256))
        );
        assert_eq!(
            catalog
                .get("texture/mob/char.png")
                .map(|texture| (texture.width(), texture.height())),
            Some((64, 32))
        );

        for (_, texture) in catalog.iter() {
            assert_eq!(
                texture.pixels().len(),
                texture.width() as usize * texture.height() as usize * 4
            );
        }
    }

    #[test]
    fn block_atlas_exposes_256_sixteen_pixel_tiles() {
        let catalog = TextureCatalog::load_embedded().expect("textures load");
        let atlas = TextureAtlas::embedded_blocks(&catalog).expect("block atlas is valid");

        assert_eq!(atlas.columns(), 16);
        assert_eq!(atlas.rows(), 16);
        assert_eq!(atlas.tile_count(), 256);

        let first = atlas.tile_uv(0).expect("first atlas tile exists");
        assert_eq!(first.u_min, 0.5 / 256.0);
        assert_eq!(first.v_min, 0.5 / 256.0);

        let last = atlas.tile_uv(255).expect("last atlas tile exists");
        assert_eq!(last.pixel_x, 240);
        assert_eq!(last.pixel_y, 240);
        assert_eq!(last.u_max, 255.5 / 256.0);
        assert_eq!(last.v_max, 255.5 / 256.0);
    }

    #[test]
    fn decoder_rejects_invalid_png_data() {
        assert!(decode_png(b"not a png").is_err());
    }
}
