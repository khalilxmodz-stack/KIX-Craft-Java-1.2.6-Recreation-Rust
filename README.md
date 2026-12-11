# KIX Craft — Minecraft Java Alpha v1.2.6 Recreation

An independent Rust project aiming to recreate the gameplay and legacy world compatibility of
**Minecraft Java Alpha v1.2.6**, with Android as the primary target.

> **Status:** Milestone 0.2 — core world data and raw NBT codec. This is not a playable game yet and
> does not produce an APK at this stage.

## Project goals

- Reimplement game behavior independently in Rust.
- Preserve legacy block IDs and world data layouts.
- Target Android ARMv7 (32-bit) and ARM64.
- Keep rendering lightweight and suitable for older phones.
- Build an automated compatibility test suite using worlds and assets the user is allowed to use.
- Keep the first milestones offline; no network feature is required for single-player.

## Current implementation

- BlockId: raw 8-bit block IDs, including unknown IDs that must be preserved.
- Chunk: 16 x 128 x 16 block data (32,768 bytes).
- Chunk storage order: (x * 16 + z) * 128 + y, matching the inspected legacy client layout.
- BlockPos and ChunkPos: correct floor-based chunk mapping for negative coordinates.
- World: loaded-chunk storage with explicit chunk creation; reads do not generate chunks silently.
- NBT reader and writer for legacy tag types 0 through 10.
- Java modified UTF-8 string encoding and decoding for NBT names and string payloads.
- Bounds checks for NBT nesting and collection lengths.
- Unit and integration tests for the above contracts.

## Build locally

Install a stable Rust toolchain, then run:

~~~sh
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
~~~

## Formatting rules

- **Rust:** use rustfmt with the repository's .rustfmt.toml. Run cargo fmt --all before commits.
- **C/C++ Android glue:** use clang-format with .clang-format if native C/C++ files are added later.
- clang-format does not format Rust source files, so it is not a replacement for rustfmt.
- .editorconfig defines four-space indentation and LF line endings for the project.

## Android support

CI checks that the Rust library compiles for armv7-linux-androideabi and aarch64-linux-android.
The Android NativeActivity shell, NDK packaging, input layer, renderer, and APK workflow are later
milestones. Passing these checks does not yet mean that an installable APK exists.

See the Android README and the development roadmap in docs.

## Reference archive and licensing boundary

The user-provided decompilation archive was inspected only as a compatibility reference. Its Java
source and PNG assets are not copied into this repository. The implementation is written separately;
see the source reference audit in docs for details.

This project does not include Mojang/Minecraft source code, game assets, or third-party audio
libraries from the reference archive. Any optional external assets or libraries must have a clear
reuse license before they are added.

## License

The original code written for this repository is licensed under MIT; see LICENSE. This license does
not apply to Minecraft, Mojang assets, or third-party materials.
