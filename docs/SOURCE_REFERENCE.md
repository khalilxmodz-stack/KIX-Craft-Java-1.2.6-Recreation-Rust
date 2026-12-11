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

## What is intentionally not copied

The Java files and PNG assets from the archive are not copied into this public Rust repository.
The decompiled files are not mechanically translated line by line. Observable behavior and legacy
data layouts guide an independent implementation and compatibility tests. Third-party libraries
must be checked against their own upstream licenses before reuse.

This is an engineering boundary, not a legal determination about the archive or the game. Keep
source attribution and license records for every third-party component added in future milestones.
