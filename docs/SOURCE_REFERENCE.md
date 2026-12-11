# Source archive audit and usage policy

The supplied alpha-1.2.6-decomp-master.zip was inspected as a compatibility reference. Its own
README describes the archive as a decompilation produced with Vineflower, CFR, bytecode inspection,
and manual guesses. The archive contains 519 Java source files and 51 PNG files. It also contains
JCraft JOgg/JOrbis code; the archive README itself raises a licensing concern about those bundled
libraries. No license grant for the Minecraft decompilation or game artwork was included in the
archive.

## What was verified in the archive

- net/minecraft/client/Block.java declares a 256-entry block registry. The Rust BlockId type
  therefore preserves the full raw u8 range, including IDs that are not implemented yet.
- net/minecraft/client/ha.java allocates a 32,768-byte block array and accesses it with the
  legacy layout x * 2048 + z * 128 + y. This is equivalent to
  (x * 16 + z) * 128 + y, so the vertical coordinate is the fastest-changing component.
- net/minecraft/client/NBTTag.java dispatches NBT tag types 0 through 10. It uses Java
  DataInput/DataOutput string methods, so the independent Rust codec supports Java modified
  UTF-8 for NBT names and string payloads.
- The archive contains named gameplay classes such as Player, Inventory, RecipeRegistry,
  EntityRegistry, Block, and the individual mob classes. These names help identify compatibility
  areas for later implementation.

## What is intentionally not copied

The Java files and PNG assets from the archive are not copied into this public Rust repository.
The decompiled files are not mechanically translated line by line. Their observable behavior and
legacy data layouts may be used to guide an independent implementation and compatibility tests.
The original game assets must be supplied by the user from a legally obtained copy or replaced with
newly created, properly licensed assets. Third-party libraries must be checked against their own
upstream licenses before any reuse.

This is an engineering boundary, not a legal determination about the archive or the game. Keep
source attribution and license records for every third-party component added in future milestones.
