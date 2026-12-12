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

- [x] Octave Perlin terrain density using the Alpha 5×17×5 interpolation lattice.
- [x] Cache all 256 column heights per chunk and reuse that map during spawn search.
- [x] Simplex climate fields and Alpha 64×64 biome lookup quantization.
- [x] Surface replacement, sea-level water, cold-column snow and bedrock/filler layers.
- [x] Water-filled low terrain with sea level at Y=64.
- [x] Cave source scan over a 17×17 neighbourhood, with a dedicated Java Random per tunnel path.
- [ ] Verify cave path output and chunk seams against original generated seeds.
- [x] Ore-deposit attempt counts and height ranges aligned with the Alpha population table (Dirt 20, Gravel 10, Coal 20, Iron 20, Gold 2, Redstone 8, Diamond 1).
- [ ] Exact single-stream population RNG ordering, clay/dungeon generation, and cross-chunk feature placement.
- [x] Lake masks with boundary/liquid validation.
- [x] Eight dungeon attempts with chest/spawner random consumption.
- [x] Ten clay deposit attempts, limited to sand.
- [ ] Full later population stage: biome trees, flowers, mushrooms, reeds, springs, pumpkins and edge-crossing features.
- [ ] Reproduce the original 3D Perlin octave field and biome climate exactly.
- [ ] Match the original feature Random call sequence and cave branching exactly.
- [ ] Compare generated chunks against original Alpha seeds.

## Player and collision

- [x] Player dimensions and eye offset from Alpha reference.
- [x] Yaw-relative forward/strafe motion.
- [x] Gravity, support-block friction (including ice), acceleration, air/ground drag, jump and liquid detection.
- [x] Distinct water/lava drag and landing fall-damage threshold (`ceil(distance - 3)`).
- [x] Persist player Health in the legacy Player NBT compound.
- [x] Axis-separated collision against block-ID and metadata-selected AABB shapes.
- [x] 0.5-block step attempt.
- [x] Save/load player Pos, Motion, Rotation, FallDistance and OnGround.
- [x] Persist per-block metadata through legacy Level.Data nibble arrays.
- [ ] Tick-by-tick collision/physics comparisons against original client.
- [ ] Ladders, knockback, swimming controls, partial block hitboxes, health UI/death/respawn and entity collisions.

## Rendering and textures

- [x] JNI Rust world/chunk meshes for ARMv7 and ARM64.
- [x] Source-checked atlas cell mappings for the currently rendered block subset.
- [x] Water/lava texture assignments and non-occluding fluid materials.
- [x] Alpha-checked TNT, bookshelf, redstone-ore, spawner and base furnace texture assignments.
- [x] Write registered light-source levels to the legacy BlockLight array (propagation not included).
- [ ] Visual audit of every used cell in the redrawn atlas.
- [ ] Mappings/models for all legacy blocks, non-cube blocks and tile entities.
- [ ] Accurate fluid animation, light propagation/attenuation, full metadata-oriented faces and seam culling.

## Gameplay

- [ ] Block breaking/placing, drops and tools.
- [ ] Inventory and crafting.
- [ ] Mobs, entities, AI and combat.
- [ ] Time of day, weather, sound and full UI.

The project is not claimed to be an exact clone until terrain seeds, save files, player collision and game ticks have been differentially tested against the original Alpha 1.2.6 client.
