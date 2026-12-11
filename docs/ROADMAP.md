# Development roadmap

## Legacy world storage

- [x] Alpha-style individual GZip/NBT chunk files and signed base-36 paths.
- [x] Read/write level.dat Data compound and rotate level.dat_old.
- [x] Load saved chunks when opening the Android world.
- [x] Generate missing chunks from the saved RandomSeed.
- [x] Save chunks when they leave the loaded 5 × 5 area.
- [x] Save current chunks and player state when the app pauses.
- [x] Preserve unimplemented chunk, level and Player NBT tags during updates.
- [ ] Validate round-trip with a real user-owned Alpha 1.2.6 world.

## World generation

- [x] Seed-based multi-scale terrain and bedrock/surface/filler layers.
- [x] Water-filled low terrain with sea level at Y=64.
- [x] First-pass caves.
- [x] Ore veins for gravel, dirt, coal, iron, gold, redstone and diamond, using Alpha-style attempt counts and height ranges.
- [x] Water lakes and rare lava pools.
- [ ] Reproduce the original 3D Perlin octave field and biome climate exactly.
- [ ] Match the original feature Random call sequence and cave branching exactly.
- [ ] Compare generated chunks against original Alpha seeds.

## Player and collision

- [x] Player dimensions and eye offset from Alpha reference.
- [x] Yaw-relative forward/strafe motion.
- [x] Gravity, acceleration, drag, jump and liquid detection.
- [x] Axis-separated collision against solid block bounds.
- [x] 0.5-block step attempt.
- [x] Save/load player Pos, Motion, Rotation, FallDistance and OnGround.
- [ ] Tick-by-tick collision/physics comparisons against original client.
- [ ] Ladders, knockback, fall damage, swimming details and entity collisions.

## Rendering and textures

- [x] JNI Rust world/chunk meshes for ARMv7 and ARM64.
- [x] Source-checked atlas cell mappings for the currently rendered block subset.
- [x] Water/lava texture assignments and non-occluding fluid materials.
- [ ] Visual audit of every used cell in the redrawn atlas.
- [ ] Mappings/models for all legacy blocks, non-cube blocks and tile entities.
- [ ] Accurate fluid animation, lighting propagation and seam culling.

## Gameplay

- [ ] Block breaking/placing, drops and tools.
- [ ] Inventory and crafting.
- [ ] Mobs, entities, AI and combat.
- [ ] Time of day, weather, sound and full UI.

The project is not claimed to be an exact clone until terrain seeds, save files, player collision and game ticks have been differentially tested against the original Alpha 1.2.6 client.
