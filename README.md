# KIX Craft — Minecraft Java Alpha v1.2.6 Recreation

An independent Rust project aiming to recreate gameplay and legacy world compatibility for
**Minecraft Java Alpha v1.2.6**, with Android as the primary target.

> **Current status:** Rust world/save foundation plus an Android OpenGL ES 2.0 rendering demo.
> The Android application currently renders a generated rocky island made from a 3 x 3 chunk grid.
> It is a graphics prototype, not yet a playable Alpha 1.2.6 recreation.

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

## Android renderer — version 0.2.0

The app lives in `android/app` and uses Android Java plus OpenGL ES 2.0.

### Rendering

- Loads the project's `blocks.png` atlas from APK assets and uploads it as a GPU texture.
- Builds a small deterministic rocky-island demo over a 3 x 3 grid of 16 x 16 chunks.
- Builds chunk-local CPU meshes and removes hidden side faces between neighbouring terrain columns.
- Uploads each chunk mesh to its own GPU vertex buffer object (VBO).
- Draws the island using a perspective camera, depth testing, texture atlas UVs, and simple face brightness.
- Uses a clip-space frustum test to skip chunk draw calls when a chunk's world-space bounds are outside the camera view.
- Enables alpha blending for atlas pixels with transparency.
- Recreates shaders, texture objects, and VBOs when the GL surface/context is recreated.

### Controls

| Input | Action |
|---|---|
| Drag with one finger | Orbit the camera around the island |
| Pinch with two fingers | Zoom in and out |
| Double tap | Reset camera angle and zoom |

The renderer is deliberately kept on OpenGL ES 2.0 for broad device support. The demo currently uses
provisional atlas cells 0 and 1, not a verified block-ID-to-texture table.

## Build

### Rust core

~~~sh
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
~~~

### Android debug APK

Requirements: JDK 17, Android SDK platform 35, build-tools 35.0.0, and Gradle 8.9.

~~~sh
cd android
gradle --no-daemon :app:assembleDebug
~~~

Output:

`android/app/build/outputs/apk/debug/app-debug.apk`

GitHub Actions builds the APK and uploads the `kix-craft-android-debug` artifact.

## Current limitations and next steps

- The island terrain is generated in the Java renderer; it is not yet loaded from the Rust `World` or a real Alpha save.
- JNI integration between Android and the Rust `World`/`ChunkMesh` APIs is still pending.
- The current atlas tile indices are provisional; every legacy block ID and face still needs a verified mapping.
- GPU culling currently skips whole chunk bounds, not individual blocks or mesh sections.
- Dynamic mesh rebuilds, GPU buffer deletion for replaced chunks, and batched draw calls are not implemented yet.
- Real Alpha world generation, height maps, lighting, plants/torches/fluids, player movement/collision, inventory, entities, sound, and gameplay parity remain future work.
- The APK is a rendering prototype and should not be described as a completed game.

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
