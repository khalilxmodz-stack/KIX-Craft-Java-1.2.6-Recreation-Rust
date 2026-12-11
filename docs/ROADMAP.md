# Development roadmap

## Milestone 0.1 — Core data model

- [x] Rust library foundation.
- [x] Legacy chunk dimensions: 16 x 128 x 16.
- [x] Legacy block-array byte order.
- [x] Raw block-ID preservation.
- [x] Negative world-coordinate mapping.
- [x] Unit tests for the core data contracts.
- [ ] NBT reader and writer.
- [ ] Region-file reader and writer, after confirming the exact target format.

## Milestone 0.2 — World compatibility

- [ ] Chunk height map and lighting arrays.
- [ ] Legacy world/chunk NBT schema.
- [ ] Region-file compatibility tests using user-owned test worlds.
- [ ] Deterministic seed and terrain-generation tests.

## Milestone 0.3 — Android rendering prototype

- [ ] Android NativeActivity integration with Rust.
- [ ] OpenGL ES renderer.
- [ ] Chunk mesh generation and frustum culling.
- [ ] Touch controls and a simple in-game debug overlay.
- [ ] ARMv7 and ARM64 APK builds.

## Milestone 0.4 and later — Gameplay parity

- [ ] Block behavior and interactions.
- [ ] Inventory and crafting.
- [ ] Player movement, collision, and camera behavior.
- [ ] Legacy entity and mob behavior.
- [ ] Sound, UI, world saving, and compatibility regression suite.

The current repository state is the core data foundation only. It is not yet a playable game and does
not yet produce an APK.
