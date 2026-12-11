# KIX Craft — Minecraft Java Alpha v1.2.6 Recreation

An independent Rust project aiming to recreate the gameplay and legacy world compatibility of
**Minecraft Java Alpha v1.2.6**, with Android as the primary target.

> **Status:** Rust world/save foundation plus an installable Android OpenGL ES 2.0 rendering prototype.
> The Android app draws a small generated demo terrain; it is not yet a playable Minecraft recreation.

## Project goals

- Reimplement game behavior independently in Rust.
- Preserve legacy block IDs and world data layouts.
- Target Android ARMv7 (32-bit) and ARM64.
- Keep rendering lightweight and suitable for older phones.
- Build an automated compatibility test suite using worlds and assets the user is allowed to use.
- Keep the first milestones offline; no network feature is required for single-player.

## Current Rust core

- BlockId: raw 8-bit block IDs, including unknown IDs that must be preserved.
- Chunk: 16 x 128 x 16 block data (32,768 bytes).
- Chunk storage order: (x * 16 + z) * 128 + y.
- Negative world-coordinate mapping using floor division.
- NBT reader and writer for tag types 0 through 10, including Java modified UTF-8.
- GZip-compressed NBT read/write support.
- Legacy chunk file path generation using signed base-36 coordinates and 6-bit directory buckets.
- Chunk loading and saving while preserving NBT fields not yet interpreted by the engine.
- level.dat Data compound loading, saving, and level.dat_old backup rotation.
- Typed world metadata for seed, spawn, time, last-played, player compound, and unknown tags.
- Packed 4-bit chunk arrays for block metadata and light data, using the legacy low/high nibble order.
- Embedded PNG catalog for all 39 uploaded texture files, decoded to RGBA8 at runtime.
- 16 x 16 pixel block-atlas grid for the uploaded 256 x 256 blocks.png.
- CPU chunk mesher with hidden-face removal and per-face texture selection.
- Packed mesh vertex output for a GPU/JNI bridge: position, UV, and brightness (six f32 values).
- Camera matrices, six-plane frustum extraction, and loaded-chunk visibility filtering.

## Android OpenGL ES prototype

The Android app in `android/app` currently:

- Runs an Android Activity using a continuous `GLSurfaceView` frame loop.
- Creates an OpenGL ES 2.0 context.
- Decodes and uploads the 256 x 256 block atlas as a GPU texture.
- Generates a small 3 x 3 demonstration terrain and builds chunk meshes with hidden-side removal.
- Uploads each visible chunk mesh to its own GPU vertex buffer object (VBO).
- Draws the chunks with a perspective camera, depth testing, atlas UVs, and simple face shading.
- Supports touch-drag camera orbit and GL context recreation.

The demo currently uses provisional atlas tile indices 0 and 1. Exact Alpha block-ID texture mapping
is still pending verification.

## Build

Rust core:

~~~sh
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
~~~

Android debug APK (JDK 17, Android SDK platform 35, Gradle 8.9):

~~~sh
cd android
gradle --no-daemon :app:assembleDebug
~~~

GitHub Actions builds the debug APK and uploads it as the `kix-craft-android-debug` artifact.

## Formatting rules

- **Rust:** use rustfmt with the repository's .rustfmt.toml. Run cargo fmt --all before commits.
- **C/C++ Android glue:** use clang-format with .clang-format if native C/C++ files are added later.
- clang-format does not format Rust source files, so it is not a replacement for rustfmt.
- .editorconfig defines four-space indentation and LF line endings for the project.

## Texture assets and authorship

The project uses the `texture/` directory for artwork created for KIX Craft. The project author states
that all textures they provide are redrawn by them and that no ready-made images are used. This is
an author declaration, not an independent audit. Record future third-party contributions and their
licenses separately.

Texture files are not covered by the source-code license unless a separate asset license says so.

## Android support and remaining integration

The Rust CI checks `armv7-linux-androideabi` and `aarch64-linux-android`. The Android Java renderer
is architecture-independent and produces a debug APK. The current APK is a graphics proof-of-concept:
its demo chunks are generated in Java and it does not yet call the Rust world/save code via JNI.
The next integration task is to bridge Rust `World` and `ChunkMesh` into the Android renderer, replace
the demo terrain with real loaded/generated Alpha chunks, and verify tile indices. Lighting, non-cube
block shapes, player movement/collision, inventory, sounds, entities, and gameplay parity remain future work.

## Reference archive and compatibility boundary

The supplied Alpha 1.2.6 decompilation was inspected only as a compatibility reference. Its Java
source and image files are not copied into this repository. The Rust implementation is independent.

The inspected save implementation uses individual GZip-compressed NBT chunk files, not McRegion
or Anvil region containers. See `docs/SOURCE_REFERENCE.md` for the verified layout and references.

This repository does not include Mojang/Minecraft source code, game assets, or third-party audio
libraries from the reference archive. Any optional external dependency or asset must have a clear
reuse license before it is added.

## License

Original source code written for this repository is licensed under MIT; see LICENSE. This does not
automatically license user-created textures or third-party materials.
