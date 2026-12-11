# KIX Craft — Minecraft Java Alpha v1.2.6 Recreation

An independent Rust project aiming to recreate the gameplay and legacy world compatibility of
**Minecraft Java Alpha v1.2.6**, with Android as the primary target.

> **Status:** Milestone 0.6 foundation — legacy world storage, embedded textures, CPU chunk meshing,
> camera matrices, and chunk-frustum culling. The project is not yet a playable game and does not produce an APK.

## Project goals

- Reimplement game behavior independently in Rust.
- Preserve legacy block IDs and world data layouts.
- Target Android ARMv7 (32-bit) and ARM64.
- Keep rendering lightweight and suitable for older phones.
- Build an automated compatibility test suite using worlds and assets the user is allowed to use.
- Keep the first milestones offline; no network feature is required for single-player.

## Current implementation

- BlockId: raw 8-bit block IDs, including unknown IDs that must be preserved.
- Chunk: 16 x 128 x 16 block data (32,768 bytes).
- Chunk storage order: (x * 16 + z) * 128 + y.
- Negative world-coordinate mapping using floor division.
- NBT reader and writer for tag types 0 through 10, including Java modified UTF-8.
- GZip-compressed NBT read/write support.
- Legacy chunk file path generation using signed base-36 coordinates and 6-bit directory buckets.
- Chunk loading and saving while preserving NBT fields not yet interpreted by the engine.
- level.dat Data compound loading, saving, and level.dat_old backup rotation.
- Typed world metadata for seed, spawn, time, last-played, player compound, and unknown tags.
- Packed 4-bit chunk arrays for block metadata and light data, using the legacy low/high nibble order.
- Embedded PNG catalog for all 39 uploaded texture files, decoded to RGBA8 at runtime.
- 16 x 16 pixel block-atlas grid for the uploaded 256 x 256 blocks.png.
- Row-major atlas UV lookup and checked tile indices.
- CPU chunk mesher that omits internal faces between adjacent solid blocks and retains chunk-edge faces.
- Per-face texture tile selection (top, bottom, east, west, north, south).
- Material occlusion controls, with transparent defaults for water, lava, and glass.
- 3D camera vectors, OpenGL-compatible column-major matrices, perspective projection, and view transforms.
- Six-plane frustum extraction and AABB-based visibility filtering for loaded chunks.
- CI checks and tests for host, Android ARMv7, and Android ARM64 Rust compilation.

## Build locally

Install a stable Rust toolchain, then run:

~~~sh
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
~~~

## Formatting rules

- **Rust:** use rustfmt with the repository's .rustfmt.toml. Run cargo fmt --all before commits.
- **C/C++ Android glue:** use clang-format with .clang-format if native C/C++ files are added later.
- clang-format does not format Rust source files, so it is not a replacement for rustfmt.
- .editorconfig defines four-space indentation and LF line endings for the project.

## Texture assets and authorship

The project uses the `texture/` directory for artwork created for KIX Craft:

- `texture/block/` — block faces and block atlases.
- `texture/mob/` — creature and mob textures.
- `texture/gui/` — menus, buttons, inventory, and HUD.
- `texture/item/` — item and tool icons.
- `texture/environment/` — sky, clouds, water, and environmental effects.
- `texture/particle/` — particles and small effects.
- `texture/font/` — bitmap font sheets and glyphs.
- `texture/misc/` — other game artwork.

**Asset provenance statement:** The project author states that all textures they provide in this directory
are redrawn by them and that no ready-made images are used. Keep this statement with the assets;
record any future third-party contribution and its license separately. The statement is based on
the author's declaration and is not an independent audit of each image.

Texture files are not covered by the source-code license unless a separate asset license says so.

## Android support

CI checks that the Rust library compiles for armv7-linux-androideabi and aarch64-linux-android.
The camera and frustum code is graphics-API independent and is ready for use by a renderer, but
there is no OpenGL ES backend or NativeActivity glue yet. The current mesher still emits CPU-side
geometry only. Block IDs are not yet automatically mapped to all exact cells in blocks.png;
the BlockTextureMap API allows each block and face to be mapped as those legacy tile indices are
verified. Non-cube block models, texture upload, GPU buffers, touch input, and APK packaging remain
later milestones. Passing Android target checks does not yet mean that an installable APK exists.

See the Android README and the development roadmap in docs.

## Reference archive and compatibility boundary

The supplied Alpha 1.2.6 decompilation was inspected only as a compatibility reference. Its Java
source and image files are not copied into this repository. The Rust implementation is independent.

The inspected save implementation uses individual GZip-compressed NBT chunk files, not McRegion
or Anvil region containers. See `docs/SOURCE_REFERENCE.md` for the verified layout and references.

This repository does not include Mojang/Minecraft source code, game assets, or third-party audio
libraries from the reference archive. Any optional external dependency or asset must have a clear
reuse license before it is added.

## License

Original source code written for this repository is licensed under MIT; see LICENSE. This does not
automatically license user-created textures or third-party materials.
