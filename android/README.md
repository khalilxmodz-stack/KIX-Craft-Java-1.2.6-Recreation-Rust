# KIX Craft Android — Rust JNI world renderer

This module contains the Android OpenGL ES 2.0 renderer connected to the Rust world generator and
chunk mesher through JNI.

## Implemented features

- Android Activity with a continuous `GLSurfaceView` render loop.
- OpenGL ES 2.0 context, GLSL shaders, depth testing, and alpha blending.
- Load the 256 x 256 `blocks.png` atlas from APK assets and upload it as a GPU texture.
- Load `libkixcraft_core.so` through Java's `System.loadLibrary`.
- Create a deterministic Rust world centered on chunk (0, 0).
- Generate a 5 x 5 active square of 16 x 16 chunks in Rust.
- Obtain loaded chunk coordinate pairs from Rust through JNI.
- Request each packed chunk mesh from Rust and upload it to its own GPU VBO.
- Move the active world center one chunk at a time using the on-screen directional pad.
- Generate chunks entering the active square and remove stale chunks from Rust memory.
- Reuse VBOs for chunks that remain active and delete GPU buffers for chunks that leave.
- Chunk-level AABB frustum culling before draw calls.
- One-finger camera orbit, two-finger pinch zoom, and double-tap reset.
- Recreate shaders, texture objects, and VBOs when Android recreates the GL context.

## Controls

| Input | Action |
|---|---|
| One-finger drag | Orbit the camera |
| Two-finger pinch | Zoom in/out |
| Double tap | Reset camera |
| Direction pad arrows | Move exploration center by one chunk (16 blocks) |

## JNI interface

The Java wrapper is `NativeWorld.java`. Its native methods call the Rust functions exported by
`src/jni_bridge.rs`:

- Create a seeded world with a bounded chunk radius.
- Return the active chunk coordinate pairs.
- Move the world center and stream the new chunk square.
- Return a chunk's packed vertex array (x, y, z, u, v, brightness).

The Rust world keeps the currently active chunk square in memory. Java retains GPU buffers for chunks
that remain inside the square and deletes buffers for chunks that are no longer active.

## Build

Requirements: JDK 17, Android SDK platform 35, build-tools 35.0.0, NDK 27.2.12479018,
Rust stable, cargo-ndk, and Gradle 8.9.

Build the Rust shared libraries for both Android ABIs:

```sh
cargo install cargo-ndk --locked
cargo ndk -t armeabi-v7a -t arm64-v8a -o android/app/src/main/jniLibs build --release
```

Then build the debug APK:

```sh
cd android
gradle --no-daemon :app:assembleDebug
```

The APK output is:

```
app/build/outputs/apk/debug/app-debug.apk
```

GitHub Actions performs the Rust cross-build, packages both `armeabi-v7a` and `arm64-v8a`
libraries into the APK, and uploads `kix-craft-android-debug`.

## Current limitations

- The procedural generator is new project code and does not yet reproduce Alpha 1.2.6 terrain exactly.
- The app does not yet load or save the generated area through the legacy world storage layer.
- The first block-to-atlas tile mapping is provisional.
- The directional pad moves the exploration center; it is not player movement with collision.
- Neighbour-aware culling at chunk borders, lighting, water, caves, ores, and non-cube models remain future work.

This is an early Rust-backed world prototype, not yet a playable Minecraft Alpha implementation.
