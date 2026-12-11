# KIX Craft Android renderer

This module contains the Android OpenGL ES 2.0 graphics prototype.

## Implemented features

- Android Activity with a continuous `GLSurfaceView` render loop.
- OpenGL ES 2.0 context and GLSL vertex/fragment shaders.
- Decode `blocks.png` from APK assets and upload it as a GPU texture.
- Deterministic generated island terrain over a 3 x 3 grid of 16 x 16 chunks.
- CPU mesh generation with hidden terrain-side removal at neighbouring columns.
- One GPU VBO per demo chunk.
- Perspective camera, depth testing, atlas UVs, face brightness, and alpha blending.
- Camera orbit with one-finger drag.
- Pinch-to-zoom with two fingers.
- Double-tap camera reset.
- Chunk AABB frustum culling to skip draw calls for chunks outside the current view.
- GL shader, texture, and VBO recreation when Android recreates the GL context.

## Controls

| Touch gesture | Result |
|---|---|
| One-finger drag | Orbit camera around island |
| Two-finger pinch | Zoom in/out |
| Double tap | Restore default camera |

## Build

Requirements: JDK 17, Android SDK platform 35, build-tools 35.0.0, and Gradle 8.9.

From this directory:

```sh
gradle --no-daemon :app:assembleDebug
```

APK output:

```
app/build/outputs/apk/debug/app-debug.apk
```

GitHub Actions creates the same debug APK and uploads it as `kix-craft-android-debug`.

## Not yet connected to Rust

The current terrain is generated in Java and does not yet call the Rust `World` or `ChunkMesh`
API through JNI. The atlas uses provisional demo tile indices 0 and 1. Before the renderer can show
real Alpha worlds, the next integration work is to:

1. Add a JNI bridge for loading/saving worlds and obtaining packed Rust chunk meshes.
2. Verify the correct atlas tile for each supported block ID and each face.
3. Upload Rust-generated chunk meshes and rebuild VBOs after block changes.
4. Use the existing Rust camera/frustum model as the shared reference for renderer visibility.
5. Add dynamic resource release, mesh batching, lighting, and real chunk streaming.

This Android app is a working rendering demo, not a playable Minecraft Alpha implementation.
