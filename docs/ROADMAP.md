# Development roadmap

## Milestone 0.1 — Core data model

- [x] Rust library foundation.
- [x] Legacy chunk dimensions: 16 x 128 x 16.
- [x] Legacy block-array byte order.
- [x] Raw block-ID preservation.
- [x] Negative world-coordinate mapping.
- [x] Unit tests for the core data contracts.

## Milestone 0.2 — Legacy data formats

- [x] NBT tag reader for tag IDs 0 through 10.
- [x] NBT tag writer for tag IDs 0 through 10.
- [x] Java modified UTF-8 for NBT names and strings.
- [x] Depth and collection-size checks.
- [ ] GZip stream support for compressed world data.
- [ ] Region-file reader and writer, after confirming the exact target format.
- [ ] Legacy world/chunk NBT schema tests using user-owned sample worlds.

## Milestone 0.3 — World compatibility

- [ ] Chunk height map and lighting arrays.
- [ ] Deterministic seed and terrain-generation tests.
- [ ] Read/write round-trip tests against user-owned Alpha 1.2.6 worlds.

## Milestone 0.4 — Android rendering prototype

- [ ] Android NativeActivity integration with Rust.
- [ ] OpenGL ES renderer.
- [ ] Chunk mesh generation and frustum culling.
- [ ] Touch controls and a simple in-game debug overlay.
- [ ] ARMv7 and ARM64 APK builds.

## Milestone 0.5 and later — Gameplay parity

- [ ] Block behavior and interactions.
- [ ] Inventory and crafting.
- [ ] Player movement, collision, and camera behavior.
- [ ] Legacy entity and mob behavior.
- [ ] Sound, UI, world saving, and compatibility regression suite.

The current repository state is a data and format foundation only. It is not yet a playable game and
does not yet produce an APK.
