# Development roadmap

## Milestone 0.1 — Core data model

- [x] Rust library foundation.
- [x] Legacy chunk dimensions: 16 x 128 x 16.
- [x] Legacy block-array byte order.
- [x] Raw block-ID preservation.
- [x] Negative world-coordinate mapping.
- [x] Unit tests for the core data contracts.

## Milestone 0.2 — NBT and compression

- [x] NBT tag reader for tag IDs 0 through 10.
- [x] NBT tag writer for tag IDs 0 through 10.
- [x] Java modified UTF-8 for NBT names and strings.
- [x] Depth and collection-size checks.
- [x] GZip-compressed NBT streams.

## Milestone 0.3 — Alpha save format

- [x] Legacy individual chunk file paths and base-36 coordinate names.
- [x] Load/save chunk block arrays.
- [x] Preserve unknown chunk NBT fields during a load/save cycle.
- [x] level.dat Data compound load/save.
- [x] level.dat_old backup rotation.
- [x] Typed level metadata for seed, spawn, time, player data, and unknown tags.
- [x] Packed 4-bit arrays for Data, SkyLight, and BlockLight fields.
- [ ] Validate against a real user-owned Alpha 1.2.6 save folder.
- [ ] Add typed accessors for every player field and entity/tile-entity record.

**Format correction:** Alpha 1.2.6 in the supplied reference uses individual GZip-compressed NBT
chunk files. McRegion and Anvil region-file containers are not the target storage format.

## Milestone 0.4 — World simulation

- [ ] Calculate and update chunk height maps when blocks change.
- [ ] Implement light propagation and sky/block light recalculation.
- [ ] Deterministic seed and terrain-generation tests.
- [ ] World spawn and time simulation.
- [ ] Save/load regression tests using user-owned Alpha 1.2.6 worlds.

## Milestone 0.5 — Texture and CPU geometry foundation

- [x] Add all currently uploaded PNG assets to a single typed catalog.
- [x] Decode PNG files to RGBA8 with size validation.
- [x] Create a 16 x 16 pixel tile atlas for the 256 x 256 block texture.
- [x] Calculate atlas UV regions and reject invalid tile indices.
- [x] Build chunk-local cube geometry from block data.
- [x] Remove faces shared by adjacent non-air blocks.
- [ ] Verify legacy tile indices for every supported block ID.
- [x] Add texture mapping by block ID and each of the six faces.
- [x] Add transparent-material occlusion rules for water, lava, and glass.
- [ ] Add render shapes for non-cube blocks such as plants, torches, and fluids.

## Milestone 0.6 — Android rendering prototype

- [x] 3D vector and column-major matrix math for an OpenGL-compatible camera.
- [x] Perspective and view matrices with validated camera parameters.
- [x] Six-plane frustum extraction and AABB intersection.
- [x] World-level visibility query for loaded chunks.
- [ ] Android NativeActivity integration with Rust.
- [ ] OpenGL ES renderer and GPU resource lifecycle.
- [ ] Chunk mesh upload, draw calls, and frame loop.
- [ ] Touch controls and a simple in-game debug overlay.
- [ ] ARMv7 and ARM64 APK builds.

## Milestone 0.7 and later — Gameplay parity

- [ ] Block behavior and interactions.
- [ ] Inventory and crafting.
- [ ] Player movement, collision, and camera behavior.
- [ ] Legacy entity and mob behavior.
- [ ] Sound, UI, and compatibility regression suite.

The current repository state is still a core and rendering-foundation project. It is not yet a playable
game and does not yet produce an APK.
