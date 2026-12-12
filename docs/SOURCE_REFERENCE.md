# Source archive audit and usage policy

The supplied `alpha-1.2.6-decomp-master.zip` was inspected as a compatibility reference. Its own
README describes the archive as a decompilation produced with Vineflower, CFR, bytecode inspection,
and manual guesses. The archive contains 519 Java source files and 51 PNG files. It also contains
JCraft JOgg/JOrbis code; the archive README itself raises a licensing concern about those bundled
libraries. No license grant for the Minecraft decompilation or game artwork was included in the
archive.

## Verified world and chunk layout

- `net/minecraft/client/ha.java` allocates a 32,768-byte block array and accesses it with the
  legacy layout `x * 2048 + z * 128 + y`. This is equivalent to
  `(x * 16 + z) * 128 + y`.
- `net/minecraft/client/mu.java` stores a chunk as an individual file named
  `c.<x-base36>.<z-base36>.dat`. The two containing directories use the low six bits of the
  corresponding chunk coordinates, also encoded in base 36.
- `net/minecraft/client/ab.java` wraps named NBT streams in Java GZipInputStream/GZipOutputStream.
- `net/minecraft/client/mu.java` stores the chunk's `Level.Blocks`, `Data`, `SkyLight`,
  `BlockLight`, `HeightMap`, `TerrainPopulated`, `Entities`, and `TileEntities` fields.
- `net/minecraft/client/Session.java` reads and writes `level.dat` at the world-folder root. Its
  payload is a root compound containing the `Data` compound. The save flow uses `level.dat_new`
  and rotates the previous file to `level.dat_old`.
- The inspected implementation therefore does **not** use McRegion or Anvil region containers for
  this target. The Rust storage layer follows the per-chunk file layout instead.

## NBT implementation notes

- `net/minecraft/client/NBTTag.java` dispatches tag types 0 through 10 and uses Java
  DataInput/DataOutput string methods. The independent Rust codec supports Java modified UTF-8.
- Chunk and level NBT fields not yet interpreted by the Rust model are retained where possible,
  so future work can preserve data while adding typed behavior.


## Block registry, movement, and lighting observations

- `net/minecraft/client/Block.java` registers IDs 1–20, 35, and 37–91. The entries at IDs 21–34 and 36 are explicitly `null` in this Alpha build; names assigned to those slots by later Minecraft versions must not be treated as Alpha 1.2.6 blocks.
- The base block slipperiness field defaults to 0.6. `net/minecraft/client/ih.java` sets ice (ID 79) to 0.98. Ground movement uses `block.bt * 0.91` and scales acceleration by `0.16277136 / friction³`. Air acceleration is 0.02.
- `net/minecraft/client/Mob.java` applies horizontal/vertical drag of 0.8 in water and 0.5 in lava, with downward acceleration 0.02 in both. Land gravity is 0.08 followed by vertical drag 0.98. Landing damage is `ceil(fallDistance - 3)`.
- Block light emission is registered on a 0–15 scale: lava/fire/glowstone/jack-o-lantern 15, torch 14, lit furnace 13, glowing redstone ore 9, lit redstone torch 7, and portal 11. The Rust save path now records these source levels in `Level.BlockLight`; flood propagation/attenuation is not yet implemented.
- Texture indices checked against the Alpha block definitions include TNT (top 9, bottom 10, sides 8), bookshelf (top/bottom 4, sides 35), redstone ore 51, mob spawner 65, and furnace base faces. Orientation-dependent furnace faces still require block metadata in the mesher.

## Population feature counts

The Overworld populator in `net/minecraft/client/px.java` shows 20 dirt deposits (size 32), 10 gravel deposits (size 32), 20 coal veins (size 16), 20 iron veins (size 8, Y below 64), 2 gold veins (size 8, Y below 32), 8 redstone veins (size 7, Y below 16), and 1 diamond vein (size 7, Y below 16). The Rust attempt counts and vertical bounds now follow these values, but independent per-feature random streams and local-chunk clipping still differ from the original shared population RNG and world-coordinate feature placement. The populator also places dungeons and clay deposits, which remain unimplemented.


## Terrain, climate, cave and population observations

- `px.java` constructs the terrain noise fields in order 16, 16, 8, 4, 4, 10, 16 and 8 octaves; samples the 5×17×5 density grid; interpolates it to a chunk; then applies surface replacement.
- `z.java` and `nf.java` implement improved Perlin noise and octave accumulation. `aw.java` and `ng.java` implement 2D simplex noise. `po.java` seeds temperature, rainfall and detail fields with multipliers 9871, 39811 and 543321. `gg.java` classifies climate through a 64×64 lookup table.
- `dl.java` seeds cave source chunks from two odd multipliers derived from the world seed and scans a 17×17 neighbourhood. `lx.java` creates a local Random per tunnel path from the source feature stream's nextLong; child paths use their own nextLong-derived streams.
- `px.java` population order includes water lake, lava lake, eight dungeon attempts, ten clay attempts, then ore attempts: dirt 20×32, gravel 10×32, coal 20×16, iron 20×8 below Y=64, gold 2×8 below Y=32, redstone 8×7 below Y=16, and diamond 1×7 below Y=16.
- `bv.java`, `cp.java`, `hy.java`, and `df.java` implement lake masks and validation, dungeon rooms/chests/spawners, clay deposits and ore veins. Chest loot and spawner selection consume additional Random draws.
- `qa.java` and `fe.java` are the Oak and conifer-style tree generators. The complete biome-selected later population stage is still pending.
- `mb.java` defines the stair collision shape; `gv.java` rotates door collision by metadata; `gd.java` uses a full-block fence footprint with 1.5-block height.

The Rust implementation is independent of the decompiled source. The archive itself notes decompilation and guessed sections; compatibility still requires differential generated-seed tests and a round-trip with a user-owned Alpha world.


- The terrain-density biome cache reads local sample coordinates 1, 4, 7, 10 and 13 (the original step uses integer division `16 / 5 = 3` plus one). Biome climate entries are quantized into 64×64 cells and humidity is calculated from the quantized float values.
- Cave intervals include a one-block border, use exclusive maximum bounds, and stop tunnel carving when water IDs 8 or 9 are present in the scanned volume. Lava does not trigger that water guard.
- Perlin scalar sampling in `nf.java` uses Y=0, while the octave array helper has a distinct Y=10 overload; the Rust API exposes these as separate scalar and array paths.

## What is intentionally not copied

The Java files and PNG assets from the archive are not copied into this public Rust repository.
The decompiled files are not mechanically translated line by line. Observable behavior and legacy
data layouts guide an independent implementation and compatibility tests. Third-party libraries
must be checked against their own upstream licenses before reuse.

This is an engineering boundary, not a legal determination about the archive or the game. Keep
source attribution and license records for every third-party component added in future milestones.
