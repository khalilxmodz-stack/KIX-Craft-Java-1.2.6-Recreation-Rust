# RMC — Minecraft Java Alpha v1.2.6 Recreation

RMC is an independent Rust-based recreation project targeting **Minecraft Java Alpha v1.2.6**, with Android as the primary platform. The Android client renders and plays in a Rust-generated world through JNI and OpenGL ES 2.0.

> **Project status:** A playable technical foundation is in place: seeded terrain and feature generation, legacy-style world storage, chunk streaming, player movement and collision, block interaction, lighting, textured rendering, and a creative-style inventory. This is still an active recreation project—not a complete or proven tick-for-tick equivalent of the original Alpha 1.2.6 client.

## Current features

- Rust world engine connected to Android through JNI.
- OpenGL ES 2.0 terrain renderer with chunk meshes uploaded to GPU vertex buffers.
- Seed-based terrain, climate/biome selection, caves, ores, lakes, dungeons, trees and other population features.
- Alpha-style GZip-compressed NBT world/chunk storage.
- Player movement, jumping, collision, camera controls, block breaking and block placement.
- Block and sky-light propagation with per-block attenuation.
- Textured block atlas, selected non-cubic block models, player skin/model and first-person held-block rendering (without a visible first-person arm).
- RMC title screen with world entry and persistent settings for UI volume, look sensitivity and render distance.
- First-pass Alpha-inspired passive and hostile mob models/animations using the original 64×32 mob textures.
- 36-slot creative-style inventory, nine-slot hotbar, selectable block placement and local inventory persistence.
- ARMv7 and ARM64 Android native library targets.

## World generation

The Rust generator contains an independent port of major parts of the Alpha terrain and climate pipeline:

- Original terrain-noise construction order using octave Perlin fields of 16, 16, 8, 4, 4, 10, 16 and 8 octaves.
- A 5×17×5 density lattice interpolated into each 16×128×16 chunk.
- 2D simplex climate fields for temperature, rainfall and detail, using the original seed multipliers (9871, 39811 and 543321), followed by the 64×64 Alpha biome lookup.
- Alpha-style surface replacement, sea level at Y=64, water below sea level, bedrock and cold-column snow.
- Java-compatible 48-bit random streams for terrain features and population.
- Cave source chunks sampled across a 17×17 neighbourhood so tunnels can cross chunk boundaries.
- Population passes for water/lava lakes, dungeons, clay, ores, trees, flowers, mushrooms, reeds, pumpkins, cactus, springs and snow cover.
- Biome-dependent tree density, ordinary oak trees and large-tree trunks, branches and leaf clusters.
- A shared one-chunk padded population region so features can write into neighbouring chunks.
- Existing loaded/saved chunks are overlaid before new neighbouring chunks are populated, preserving player edits while allowing cross-boundary features.
- Large-tree branch logs retain legacy axis metadata for texture orientation.

Spawn search reuses a complete 16×16 chunk height map instead of rebuilding the density field for every candidate column.

**World-generation parity is not yet proven.** Deterministic output for a seed does not prove that the output matches the original game. Known-seed chunk/block comparisons against an original Alpha 1.2.6 reference client are still required, including biome boundaries, feature ordering, random-number consumption and structures crossing chunk borders.

## World storage and persistence

- Chunks are stored as individual Alpha-style GZip-compressed NBT files with base-36 coordinate paths; the engine does not use McRegion or Anvil region files.
- Existing chunks are loaded from the app-private world directory. Missing chunks are generated from the saved world seed.
- Chunks leaving the active streaming area are saved before being removed from memory.
- Pausing the Android app saves active chunks and updates `level.dat`, including `level.dat_old` backup rotation.
- Player position, motion, rotation, fall distance, health and grounded state are written to the legacy Player compound.
- Unknown Player and chunk NBT fields are retained when supported data is updated, rather than being discarded.

Default Android world location:

```
getFilesDir()/worlds/AlphaWorld
```

The storage layout is designed for Alpha-style compatibility, but a round-trip test with real user-owned Alpha 1.2.6 worlds is still needed before claiming full save compatibility. The current Android inventory is persisted separately in app `SharedPreferences`; it is **not yet stored in the world's Player NBT Inventory list**.

## Blocks, metadata, collision and lighting

- Legacy numeric block IDs are represented in Rust, including preservation of unknown raw IDs in chunk data.
- Four-bit block metadata is loaded, retained and saved through the legacy chunk format.
- Collision uses local AABB shapes selected by block ID and metadata for supported slabs, stairs, farmland, pressure plates, snow layers, cactus, fences, soul sand and orientation-dependent doors.
- Player collision resolves movement against block shapes on the Y, X and Z axes, with a 0.5-block step attempt.
- Sky light and emitted block light propagate through six neighbours with per-block opacity attenuation.
- Lighting crosses boundaries between loaded chunks, and the renderer uses cached per-block light values when building chunk meshes.
- Breaking and placing blocks trigger mesh updates and loaded-area lighting recalculation.

Remaining block-engine work includes incremental rather than full-area relighting, complete source-verified shapes for every special block/tile entity, and handling light data across unloaded chunks.

## Player and gameplay

The Android client drives Rust player simulation at a fixed **20 ticks per second**.

Implemented controls and behaviour:

- Hold the directional pad to move relative to camera yaw.
- Hold Jump to jump.
- Drag the world view to rotate the camera; pinch to change camera distance.
- Double-tap to reset camera orientation.
- Player dimensions are 0.6×1.8 blocks, with a 1.62-block eye offset.
- Gravity, jumping, ground/air drag, water/lava detection and first-pass fluid movement.
- A queued water simulation updates on world ticks, prioritizes downward flow, spreads horizontally using legacy fluid metadata levels, and refreshes affected chunk meshes. It is an initial flowing-water implementation; full Alpha liquid parity and fluid physics are not yet proven.
- A first-pass ten-heart HUD reads the original `texture/gui/icons.png` sprites; current player health is displayed on the 0–20 scale.
- Ground acceleration uses the support block's slipperiness (0.6 normally, 0.98 on ice) and the Alpha-style acceleration factor.
- BREAK and PLACE controls raycast up to five blocks. The target ray checks supported collision AABBs and metadata.
- BREAK removes the targeted non-bedrock block.
- PLACE uses the selected hotbar block and only consumes one item after a successful placement.
- A live FPS counter is displayed in the Android HUD.

The renderer supports a third-person player model using the included `char.png` skin, plus a first-person held-block display when the camera is close. The first-person arm is intentionally hidden.

The current movement/physics implementation is still a first pass. Water/lava swimming and buoyancy, ladder climbing, knockback, entity collisions/interactions, death/respawn behaviour and tick-by-tick comparisons against the original client remain to be implemented or verified.

## Inventory and hotbar

The Android interface currently provides:

- A **36-slot** inventory grid arranged as six columns by six rows.
- A **nine-slot** hotbar displayed at the bottom of the screen.
- Textured item icons extracted from the block atlas.
- Stack counts and a visible selected-slot highlight.
- Selection of hotbar slots and swapping items between the main inventory and the selected hotbar slot.
- A creative-style starter set of block stacks.
- A front-facing player preview drawn from the classic `char.png` skin inside the inventory panel.
- Placement of the currently selected block; the stack count decreases only when placement succeeds.
- Local persistence of player inventory slot contents, stack counts and the selected hotbar slot using Android `SharedPreferences`.
- A **27-slot chest** interface. The **OPEN** action reads the targeted chest, and clicking a chest slot swaps it with the selected hotbar slot.
- Chest contents are stored under the custom `RMCChests` compound in the world's `level.dat` metadata, keyed by chest block coordinates; updates are saved immediately.

This is an initial creative-style block inventory, not the complete original Alpha inventory/survival system. Player inventory is still stored separately from the world's Player NBT Inventory list, and chest contents use RMC's custom world metadata rather than an original Alpha chest tile-entity NBT implementation. Item drops, collecting items from the world, death drops, crafting recipes and survival inventory rules are not implemented yet.

## Textures and block rendering

- The block atlas is a 256×256 PNG divided into 16×16-pixel cells.
- Supported terrain, ore, log/leaf, building and selected liquid/block textures are mapped using checked Alpha atlas indices.
- Different faces can use different texture cells for blocks such as grass, logs, TNT, bookshelves and furnaces.
- The mesh builder supports exposed-face culling, per-vertex light, crossed double-sided plant quads and fractional geometry for selected slabs, stairs, doors, ladders, rails, fences, cactus, pressure plates, snow layers and torches.
- Log end-grain orientation uses legacy axis metadata.
- The Android client also loads the classic `char.png` player skin and renders the player/held item.
- The Android client stages the original Alpha `texture/environment/clouds.png` and `texture/gui/icons.png` resources into assets; the renderer displays a slowly drifting cloud layer and the HUD uses the icon atlas for health hearts.

Rendering coverage is incomplete. Furnace front orientation, exact fence connections, door hinge/open-state geometry, signs, chests, some metadata-dependent faces and several tile entities need further source-level verification. The atlas still needs a complete per-cell visual audit. Animated fluids, particles, block-breaking progress and sound are not implemented.

## Android renderer and performance architecture

- Rust owns world data, generation, player physics, collision, lighting, storage and CPU chunk meshing.
- Android Java code provides the UI, touch input and OpenGL ES 2.0 renderer.
- JNI transfers player/world state and chunk mesh data between Android and Rust.
- The renderer uploads active chunk meshes to GPU VBOs and uses chunk-frustum culling.
- The active streaming area is user-selectable: 5×5, 7×7 or 9×9 chunks around the player.
- Chunk mesh generation runs on a worker so CPU mesh building does not need to hold up the OpenGL frame loop or fixed-rate player tick.
- The Android build packages both ARMv7 (`armeabi-v7a`) and ARM64 (`arm64-v8a`) native libraries.

## Build

### Requirements

- Rust stable toolchain
- Android SDK and NDK
- JDK 17
- Gradle 8.9
- `cargo-ndk`

### Rust checks

```sh
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

### Build Android native libraries

```sh
cargo install cargo-ndk --locked
cargo ndk -t armeabi-v7a -t arm64-v8a -o android/app/src/main/jniLibs build --release
```

### Build the debug APK

```sh
cd android
gradle --no-daemon :app:assembleDebug
```

GitHub Actions runs Rust formatting, tests, Clippy and Android target checks, then builds the Android debug APK and uploads the `rmc-android-debug` artifact.

## RMC menu and settings

RMC opens to a title menu instead of entering the world immediately.

- **Singleplayer / Enter World** opens the existing saved world at `worlds/AlphaWorld`.
- **Settings** provides a UI volume slider, look sensitivity and render distance.
- Options are stored in Android `SharedPreferences` under `rmc_options`.
- Render distance maps to a 5×5, 7×7 or 9×9 chunk streaming window. The renderer scales fog and its far plane with the selected radius; the new value takes effect on the next world entry.
- The volume slider currently controls menu/interface confirmation tones. Full world, mob and music audio has not been implemented yet.
- Back from gameplay saves the world and returns to the title menu.

## Alpha mob foundation

The Android renderer now contains first-pass Alpha-inspired models and lightweight client-side behaviour for:

- Passive overworld mobs: **Sheep, Pig, Cow and Chicken**.
- Hostile overworld mobs: **Creeper, Zombie, Skeleton, Spider and Slime**.
- Original Alpha mob textures are loaded individually from `texture/mob/*.png` (64×32 each), preserving the native pixel-art colors and UV layout. Models use cuboid geometry, per-face texture regions, and separate limb/leg gait animation.
- Passive mobs wander and move away from a nearby player. Hostile mobs activate and pursue the player at night in this early simulation.
- Ghast and PigZombie texture/model slots are reserved in the atlas for a future Nether dimension; they are not naturally spawned because the current world has no Nether dimension.

**Entity parity is not complete.** These are client-side prototypes: entity state is not saved to world NBT, and complete Alpha pathfinding, block/entity collision, combat, health/damage, skeleton arrows, creeper explosions, slime splitting, breeding, drops, sounds, fire/weather effects and natural-spawn rules are not implemented or validated against the original client. The current AI is intentionally a lightweight foundation, not a claim of complete original mob behaviour.

## Known gaps and next milestones

- **Reference parity:** differential comparison with original Alpha 1.2.6 seeds, chunk data, feature RNG draw counts, biome boundaries and tick behaviour.
- **Inventory integration:** move inventory state from app preferences into the world's legacy Player NBT data and support correct save/load per world.
- **Items and survival:** full world-integrated Player NBT inventory, block drops, item entities, pickup, stack merging, death drops, damage sources, death and respawn.
- **Crafting:** crafting grid, recipes, crafting table interactions and item transformation rules.
- **Entities:** save/load mob state in world NBT, then complete Alpha collision, pathfinding, combat, damage, drops, breeding and source-verified spawn rules.
- **Player environment:** complete water/lava swimming and buoyancy, ladders, knockback and environmental interactions.
- **Block fidelity:** complete block registry coverage, metadata-aware rendering, exact special-block shapes, signs, chests and tile entities.
- **Lighting and rendering:** incremental lighting updates, unloaded-chunk light handling, animated fluids, particles and breaking progress.
- **Audio and interface:** world/music/mob sounds, volume routing, more menu/world slots and remaining in-game HUD elements.

## Compatibility statement

RMC is an independent implementation targeting Minecraft Java Alpha v1.2.6. It is not an official Mojang/Microsoft product and does not currently claim complete 1:1 compatibility.

The project should only claim exact parity after reproducible comparisons against the original client for world generation, saved-world round trips, block metadata/rendering, collision and game-tick behaviour.

## Recent gameplay updates

The Android client now includes a small dropped-block item entity loop:
- Blocks can be thrown forward from the selected hotbar slot and appear as spinning, textured 3D cubes.
- Dropped items use gravity, a short bounce, drag and a 40-tick pickup delay, then merge into an existing stack or an empty inventory slot.
- Block edits schedule an urgent chunk mesh rebuild using the last coherent light snapshot; propagated lighting is refreshed separately on a worker.
- The render-distance window can be selected in settings (5×5, 7×7 or 9×9 chunks), with fog scaled to the selected range.
- Side-face atlas UVs are oriented per face, with a regression test for upright vertical textures.

These are new gameplay foundations and still require in-device playtesting against Alpha 1.2.6 for visual and tick-level parity.

## Recent Android rendering and gameplay updates

- First-person view now displays the selected 3D block without a visible arm; the block has a slow, subtle sway while moving.
- The active world window defaults to 5×5 chunks and can be increased in RMC settings, with fog and far clip scaled to the selected radius.
- Chunk streaming begins one outer chunk earlier and mesh generation prioritizes nearby chunks in the player's viewing direction to reduce visible pop-in.
- Chunk and dynamic-model uploads reuse direct buffers to reduce repeated native-memory allocation.
- A persisted 24,000-tick day/night cycle changes sky/fog colour and world brightness from dawn through night.
- Alpha-style mob textures are loaded from the original separate 64×32 PNG files. Sheep body/head proportions and the four-leg gait have been rebuilt around Alpha-style cuboids and UV mapping.

See **Alpha mob foundation** below for the current entity coverage and limitations.
