# KIX Craft — Minecraft Java Alpha v1.2.6 Recreation

An independent Rust project aiming to recreate gameplay and legacy world compatibility for
**Minecraft Java Alpha v1.2.6**, with Android as the primary target.

> **Current status:** Rust-generated terrain and real Rust chunk meshes are now displayed by the
> Android OpenGL ES 2.0 renderer through JNI. The app can stream a bounded area around the exploration
> center. This is an early world prototype, not yet a playable Alpha 1.2.6 recreation.

## Project goals

- Reimplement game behavior independently in Rust.
- Preserve legacy block IDs, chunk layout, NBT metadata, and Alpha save compatibility.
- Target Android ARMv7 (32-bit) and ARM64.
- Keep rendering lightweight for older phones.
- Keep the initial single-player experience offline.

## Rust core

- Raw 8-bit block IDs, including preservation of unknown IDs.
- Legacy 16 x 128 x 16 chunk storage and its original byte order.
- Negative world-coordinate mapping using floor division.
- NBT reader/writer for tag IDs 0 through 10 and Java modified UTF-8.
- GZip-compressed NBT read/write.
- Legacy individual chunk paths with signed base-36 coordinates.
- Chunk load/save while preserving NBT fields not yet interpreted.
- level.dat Data load/save and level.dat_old backup rotation.
- Typed world metadata for seed, spawn, time, player compound, and unknown fields.
- Packed 4-bit metadata, SkyLight, and BlockLight arrays.
- Embedded catalog for 39 uploaded PNG assets, decoded to RGBA8.
- 16 x 16 pixel atlas grid for the 256 x 256 block texture.
- CPU chunk mesher with shared-face removal, per-face texture selection, and material occlusion flags.
- Mesh packing for renderer transfer: six f32 values per vertex (position, UV, brightness).
- 3D camera/view/projection math, frustum extraction, AABB intersection, and loaded-world chunk filtering.
- Deterministic, seed-based terrain generation using multi-scale value noise.
- Generated bedrock, stone, dirt, grass, sand beaches, and simple trees.
- Bounded world area generation and chunk enumeration for Android streaming.
- JNI entry points for world creation, chunk listing, center movement, and packed chunk-mesh export.

## Android renderer — version 0.3.0

The app lives in `android/app` and uses Android Java plus OpenGL ES 2.0.

### Rust world and JNI

- Android loads `libkixcraft_core.so` at startup.
- Native Rust code creates the initial 5 x 5 area (25 chunks) around the world center.
- Java requests chunk coordinate pairs from Rust and obtains each chunk's packed mesh through JNI.
- Rust mesh positions are converted to absolute world coordinates before transfer.
- Android uploads each Rust-generated chunk mesh into a GPU vertex buffer object (VBO).
- Moving the exploration center asks Rust to generate new chunks and discard chunks outside the active radius.
- Android reuses VBOs for chunks that remain loaded and deletes buffers for chunks that leave the active area.
- Both `armeabi-v7a` (32-bit) and `arm64-v8a` native libraries are packaged into the APK.

### Rendering and controls

- Loads `blocks.png` from APK assets and uploads it as a GPU texture.
- Draws the Rust-generated terrain with a perspective camera, depth testing, atlas UVs, and face brightness.
- Uses chunk AABB frustum tests to skip draw calls outside the current view.
- Supports one-finger camera orbit, two-finger zoom, and double-tap camera reset.
- An on-screen directional pad moves the world center one chunk (16 blocks) per press and streams the new area.
- Recreates GL resources when Android recreates the GL context.

The first generator uses deterministic noise, not the original Alpha 1.2.6 world-generation algorithm.
The currently mapped atlas indices are provisional; they need to be checked against the project's
redrawn atlas. The world is held in memory and is not yet connected to the legacy save/load UI.

## World-generation details

The first Rust generator samples absolute world coordinates so neighbouring chunks get continuous
surface heights regardless of generation order. It combines broad, medium, and small value-noise
layers, clamps the terrain height, builds legacy block layers, and places deterministic simple trees.

This is a foundation for exploration and streaming. It is not claimed to reproduce Alpha terrain
biomes, caves, ores, water levels, structures, or exact random-number sequences.

## Build

### Rust core checks

~~~sh
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
~~~

### Android Rust libraries

Requirements: JDK 17, Android SDK, Android NDK 27.2.12479018, Rust stable, and cargo-ndk.

~~~sh
cargo install cargo-ndk --locked
cargo ndk -t armeabi-v7a -t arm64-v8a -o android/app/src/main/jniLibs build --release
~~~

Set `ANDROID_NDK_HOME` to your installed NDK directory before running cargo-ndk.

### Android debug APK

Requirements: Android SDK platform 35, build-tools 35.0.0, and Gradle 8.9.

~~~sh
cd android
gradle --no-daemon :app:assembleDebug
~~~

Output:

`android/app/build/outputs/apk/debug/app-debug.apk`

GitHub Actions builds the two Rust Android shared libraries, packages them into the APK, and uploads
the `kix-craft-android-debug` artifact.

## Current limitations and next steps

- The generator is an independent procedural prototype; exact Alpha terrain generation and biome parity remain pending.
- The in-memory JNI world is not yet connected to the legacy Alpha chunk and level.dat save/load path.
- The directional pad moves the exploration center; there is no player entity, movement physics, or collision yet.
- Atlas mappings for block IDs are provisional and need verification for every supported block face.
- Chunk-edge faces are still retained by the current CPU mesher; neighbour-aware seam removal is pending.
- GPU frustum culling operates on whole chunk bounds, not individual blocks or mesh sections.
- Water/lava surfaces, lighting propagation, caves, ores, plants, inventory, entities, sound, and gameplay parity remain future work.
- The APK is an early world prototype, not a completed or Alpha-compatible game.

## Texture assets and authorship

The project author states that the uploaded textures under `texture/` are redrawn by them and do not
use ready-made images. This is an author declaration, not an independent audit. Future third-party
assets must be recorded separately with their respective licenses. Texture files are not automatically
covered by the source-code license.

## Compatibility reference

The supplied Alpha 1.2.6 decompilation was used only as a compatibility reference. Its Java source and
image files are not copied into this repository. The inspected save implementation uses individual
GZip-compressed NBT chunk files, not McRegion or Anvil region containers. See
`docs/SOURCE_REFERENCE.md`.

## License

Original source code written for this repository is licensed under MIT; see `LICENSE`. This does not
automatically license user-created textures or third-party materials.
