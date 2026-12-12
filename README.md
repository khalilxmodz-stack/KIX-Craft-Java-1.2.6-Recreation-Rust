# KIX Craft — Minecraft Java Alpha v1.2.6 Recreation

An independent Rust implementation targeting Minecraft Java Alpha v1.2.6, with Android as the primary target.

> Current state: Android renders Rust-generated chunks through JNI, loads and saves a legacy-format world, and runs a first-pass player controller with block collision. This is an actively developed recreation, not yet a complete or tick-for-tick equivalent Alpha client.

## Legacy world persistence

- Chunks use Alpha-style individual GZip-compressed NBT files with base-36 coordinate paths, not McRegion or Anvil.
- Existing chunks are loaded from the app-private world folder; missing chunks are generated from the world's saved seed.
- Chunks leaving the active streaming area are saved before removal.
- Pausing the Android app saves active chunks and writes level.dat with level.dat_old rotation.
- The Player compound stores Pos, Motion, Rotation, FallDistance, Fire, Air and OnGround.
- When updating player data, unimplemented Player NBT fields are preserved rather than replaced.
- Chunk NBT fields not yet interpreted by the engine are retained on load/save.

The default Android save location is getFilesDir()/worlds/AlphaWorld. The format is compatible in layout, but a real user-owned Alpha 1.2.6 world round-trip is still required before claiming full save compatibility.

## World generation

The Rust generator now contains an independent port of the main Alpha terrain and climate pipeline:
- Original terrain noise construction order: octave Perlin fields of 16, 16, 8, 4, 4, 10, 16 and 8 octaves.
- A 5×17×5 density lattice interpolated into the 16×128×16 chunk volume. Spawn search caches each chunk's complete 16×16 height map rather than rebuilding the density field for every candidate column.
- 2D simplex climate fields for temperature, rainfall and detail, seeded with the original multipliers (9871, 39811 and 543321), then quantized through the 64×64 Alpha biome lookup.
- Alpha surface replacement, sea level at Y=64, water below sea level, cold-column snow layer and bedrock.
- Java 48-bit Random streams; cave source chunks are sampled across a 17×17 neighbourhood and every tunnel path starts its own Random from the source feature stream's nextLong.
- Population order for water/lava lakes, eight dungeon attempts, ten clay attempts and the dirt/gravel/coal/iron/gold/redstone/diamond deposits with the reference attempt counts and vertical ranges. Dungeon chest loot and spawner selection also consume their Random draws.
- Replaced the earlier per-column hash tree scatter with Alpha's population-chunk tree-density calculation, biome-dependent tree counts, and the shared JavaRandom stream. Ordinary oak trees and large trees now generate trunks, branches and leaf clusters using private feature Random streams.
- Added the ordered later population passes for dandelions, roses, mushrooms, reeds, pumpkins, ten cactus-feature calls in deserts, and water/lava springs.
- Added Alpha's final temperature/altitude snow-cover pass after all population springs; its support check excludes ice as in the original client.
- Population runs over a shared, one-chunk padded world region. Lake, dungeon, clay, ore, ordinary-tree, large-tree, flower, reed, pumpkin, snow and spring writes resolve in world coordinates and can update neighbouring chunks.
- Streaming generation overlays already loaded or saved chunks before populating newly generated neighbours. Existing player-built blocks remain authoritative while new edge features can update loaded chunks.
- Large-tree branch logs store the legacy axis metadata; the mesh resolver uses that metadata to orient log end-grain textures.

Exact parity is not claimed yet. Several specialized feature rules and differential comparisons against original Alpha 1.2.6 output for known seeds remain outstanding.

## Metadata, block shapes and lighting

- Chunk `Level.Data` nibbles are loaded, retained and written back through the legacy GZip/NBT chunk store.
- Collision selects local AABB shapes using block ID and four-bit metadata for slabs, stairs, farmland, pressure plates, snow layers, cactus, fences, soul sand and orientation-dependent doors.
- Sky light and emitted block light are propagated through six neighbours with per-block opacity attenuation, including loaded chunk boundaries. The renderer now consumes the cached per-block light values when building chunk meshes.
- Breaking or placing a block immediately recomputes lighting for the loaded area; saved `SkyLight` and `BlockLight` arrays are refreshed again when the world is saved or streamed.

Remaining work includes incremental (rather than full-area) relighting, a source-verified render shape for every special block and tile entity, and light data for unloaded chunks.

## Player and collision

The Android controls now drive Rust player simulation at a fixed 20 Hz tick:
- Hold the directional pad to walk relative to view yaw.
- Hold Jump to jump.
- Drag the world view to look around; pinch to adjust camera distance.
- The player body is 0.6 × 1.8 blocks, with eye offset 1.62.
- Gravity, jump impulse, air/ground drag and fluid movement are implemented. Ground acceleration now uses the support block's Alpha slipperiness (`0.6` normally, `0.98` for ice), with the legacy `0.16277136 / friction³` acceleration factor.
- Collision resolution clips motion against solid block AABBs on Y, X, then Z; a 0.5-block step attempt is included. Water drag is `0.8`, lava drag is `0.5`, and both apply the legacy `0.02` downward acceleration.
- Landing calculates first-pass fall damage as `ceil(fallDistance - 3)` and subtracts it from player health. Position, velocity, rotation, fall distance, health and grounded state are saved in the legacy Player compound.

Touch gameplay includes a larger directional pad, jump, camera drag/pinch zoom, double-tap camera reset, and multi-touch-safe held movement controls. Dedicated BREAK and PLACE controls raycast up to five blocks; the selection ray checks block collision AABBs and metadata, BREAK removes the targeted non-bedrock block, and PLACE currently inserts stone into the adjacent air cell. Both actions rebuild chunk meshes and recalculate loaded-area lighting. A live FPS counter is shown in the Android HUD.

Remaining player work includes water/lava swimming and buoyancy, ladder climbing, knockback, entity interactions/collision, health HUD/death/respawn, selectable hotbar items, and full tick-by-tick comparison against the original client.

## Texture atlas

The block atlas is a 256 × 256 PNG split into 16 × 16 pixel cells. The renderer currently maps supported blocks using texture indices checked against the Alpha 1.2.6 block definitions: common terrain blocks, ores, logs/leaves, selected building blocks, snow/ice, water and lava.

This mapping is not yet exhaustive. The renderer now draws crossed double-sided plant quads, fractional AABB models for slabs, stairs, doors, ladders, rails, fences, cactus, pressure plates, snow layers and torches, and rotates log end-grain textures using legacy axis metadata. Source-verified corrections include TNT top/bottom/side cells (9/10/8), bookshelf top/bottom/sides (4/4/35), redstone ore (51), mob spawner (65), and furnace base faces. Furnace front orientation, exact fence connections, door hinge/open geometry, signs, chests, and several metadata-dependent faces remain pending. The atlas still needs a per-cell visual audit.

## Android renderer

- Rust world and player state are accessed through JNI.
- OpenGL ES 2.0 renderer uploads the block atlas and each active chunk mesh to GPU VBOs.
- The active area is a 5 × 5 chunk square around the player.
- Chunks are loaded/generated and saved while streaming.
- Renderer uses frustum AABB checks, alpha blending and a perspective follow camera.
- Touch controls include a larger directional pad, press-state feedback, jump, camera drag/zoom, BREAK and PLACE actions.
- A live FPS counter is displayed in the top-right HUD.
- Both ARMv7 (armeabi-v7a) and ARM64 (arm64-v8a) libraries are packaged.

## Build

Rust checks:
~~~sh
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
~~~

Android native libraries:
~~~sh
cargo install cargo-ndk --locked
cargo ndk -t armeabi-v7a -t arm64-v8a -o android/app/src/main/jniLibs build --release
~~~

APK:
~~~sh
cd android
gradle --no-daemon :app:assembleDebug
~~~

GitHub Actions cross-compiles the Rust library, builds the Android debug APK and uploads kix-craft-android-debug.

## Known gaps

- Exact world parity has not yet been proven by differential tests against the original Alpha 1.2.6 client. Known original seeds and chunk/block dumps are still needed to verify terrain, biome boundaries, feature RNG draw counts and cross-chunk structures.
- The final biome snow-cover pass and several specialized/rare population rules still need source-level verification.
- Block rendering coverage is incomplete. Several special blocks still use fallback geometry or textures; fence connections, door hinge/open-state geometry, signs, chests and some metadata-dependent faces need more exact models.
- Animated fluids, particles, block breaking progress, item drops and sound are not implemented.
- Player environment work remains: water/lava swimming and buoyancy, ladders, knockback, entity interactions/collision, health HUD/death/respawn and selectable hotbar items.
- Survival systems such as inventory, crafting, mobs, menus and sound remain incomplete.

The current generator is deterministic for a given seed, but deterministic output alone is not evidence of exact Alpha seed parity. Compare generated chunks, saved worlds, collision and game ticks against the reference client before claiming a 1:1 recreation.
