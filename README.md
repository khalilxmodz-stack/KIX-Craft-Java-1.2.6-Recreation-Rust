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

The Rust generator currently has:
- Seeded multi-scale value-noise terrain with a 128-block vertical limit.
- Sea level at Y=64, water-filled low terrain, and variable bedrock depth.
- First-pass tunnel caves.
- Deposit attempt counts and vertical ranges aligned to the Alpha population table: dirt 20×32, gravel 10×32, coal 20×16, iron 20×8 below Y=64, gold 2×8 below Y=32, redstone 8×7 below Y=16, and diamond 1×7 below Y=16. The current feature RNG streams and cross-chunk placement are still not bit-for-bit Alpha.
- Water lakes and rare lava pools.
- Simple deterministic trees.

A 48-bit Java-compatible random-number generator is included for feature decisions. The terrain field is still an independent value-noise implementation, not the original Alpha 3D Perlin/biome pipeline. Cave paths, feature RNG call ordering, climate, and structures are not yet bit-for-bit identical to the original game.

## Player and collision

The Android controls now drive Rust player simulation at a fixed 20 Hz tick:
- Hold the directional pad to walk relative to view yaw.
- Hold Jump to jump.
- Drag the world view to look around; pinch to adjust camera distance.
- The player body is 0.6 × 1.8 blocks, with eye offset 1.62.
- Gravity, jump impulse, air/ground drag and fluid movement are implemented. Ground acceleration now uses the support block's Alpha slipperiness (`0.6` normally, `0.98` for ice), with the legacy `0.16277136 / friction³` acceleration factor.
- Collision resolution clips motion against solid block AABBs on Y, X, then Z; a 0.5-block step attempt is included. Water drag is `0.8`, lava drag is `0.5`, and both apply the legacy `0.02` downward acceleration.
- Landing calculates first-pass fall damage as `ceil(fallDistance - 3)` and subtracts it from player health. Position, velocity, rotation, fall distance, health and grounded state are saved in the legacy Player compound.

Remaining player work includes water-swim controls, ladders, knockback, partial block hitboxes, entity collision, health HUD/death/respawn, block breaking/placing, and full tick-by-tick comparison against the original client.

## Texture atlas

The block atlas is a 256 × 256 PNG split into 16 × 16 pixel cells. The renderer currently maps supported blocks using texture indices checked against the Alpha 1.2.6 block definitions: common terrain blocks, ores, logs/leaves, selected building blocks, snow/ice, water and lava.

This mapping is not yet exhaustive. Dedicated shapes and correct face mapping for plants, rails, doors, stairs, signs, pistons and tile entities are pending. Source-verified corrections now include TNT top/bottom/side cells (9/10/8), bookshelf top/bottom/sides (4/4/35), redstone ore (51), mob spawner (65), and furnace base faces. Single slabs are intentionally not rendered as full cubes. The redrawn atlas still needs a per-cell visual audit; furnace front orientation and several metadata-dependent faces remain pending.

## Android renderer

- Rust world and player state are accessed through JNI.
- OpenGL ES 2.0 renderer uploads the block atlas and each active chunk mesh to GPU VBOs.
- The active area is a 5 × 5 chunk square around the player.
- Chunks are loaded/generated and saved while streaming.
- Renderer uses frustum AABB checks, alpha blending and a perspective follow camera.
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

- Exact Alpha noise/biome generation and original feature RNG call sequence.
- Block-light source levels are now written to the legacy `BlockLight` nibble array for lava, torch, fire, lit furnace, glowing redstone ore, redstone torch, glowstone, portal and jack-o-lantern. Spatial light propagation and attenuation are still missing.
- Full block registry rendering, non-cube models, animated fluids and particles.
- Player environment details: water/lava immersion behaviour, ladder climbing, fall damage, item/entity interactions.
- Complete survival rules, inventory/crafting, mobs, UI and sound.
- Differential verification against user-owned Alpha 1.2.6 world folders and original-client recordings.

Exact parity is not claimed until generated seeds, stored worlds, collision and game ticks have been compared against the reference client.
