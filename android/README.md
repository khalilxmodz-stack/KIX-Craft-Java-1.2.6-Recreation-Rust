# KIX Craft Android renderer prototype

This directory contains the first installable Android graphics prototype.

## What it does

- Starts an Android Activity backed by a continuous `GLSurfaceView` frame loop.
- Requests an OpenGL ES 2.0 context, which is broadly supported by older Android devices.
- Loads the project's `blocks.png` atlas from APK assets and uploads it to an OpenGL texture.
- Builds a small deterministic 3 x 3 chunk terrain on the CPU, removes hidden side faces, and keeps
  each chunk in its own GPU vertex buffer object (VBO).
- Draws the chunk buffers with a perspective camera, depth testing, nearest-neighbour texture
  sampling, and face brightness.
- Allows one-finger drag to orbit the camera.
- Recreates the GL objects when Android creates a new GL surface/context.

The atlas is currently sampled with provisional demo tile indices 0 and 1. Exact block-ID-to-atlas
mapping still needs to be verified against the target Alpha 1.2.6 texture layout.

## Build

From this directory, with JDK 17, Android SDK platform 35, and Gradle 8.9 installed:

```sh
gradle --no-daemon :app:assembleDebug
```

The debug APK is written to:

```
app/build/outputs/apk/debug/app-debug.apk
```

The GitHub Actions workflow builds and uploads this APK as the
`kix-craft-android-debug` artifact.

## Current boundary

This is a rendering and Android lifecycle prototype. The 3 x 3 chunks are generated demo terrain;
the app does not yet load an Alpha save folder or call the Rust `World` / `ChunkMesh` API through JNI.
The Rust core now exposes a packed six-float-per-vertex mesh representation that is suitable for
a future JNI bridge. Player movement, collision, interaction, real world generation, mobs, and
save-game loading are not implemented in this app yet.
