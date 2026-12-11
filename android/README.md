# KIX Craft Android — Rust world, legacy saves and player

The Android application renders Rust-generated chunks through JNI and stores its default world in the private application directory.

## Controls

- Hold the D-pad to walk relative to view yaw.
- Hold Jump to jump.
- Drag the world view to rotate the camera.
- Pinch to adjust follow-camera distance.
- Double tap to reset camera orientation.

## Legacy save integration

The app opens getFilesDir()/worlds/AlphaWorld. Rust loads level.dat and per-chunk GZip/NBT files, uses the saved seed, and generates missing chunks. When chunks leave the 5 × 5 active area they are saved before removal. On pause the app saves active chunks and metadata.

Player position, eye-offset NBT Pos, Motion, Rotation, FallDistance, Fire, Air and OnGround are stored. Other existing Player tags are retained when those fields are updated. Existing unimplemented chunk and level tags are preserved by the storage layer.

## Simulation

Player simulation advances at 20 Hz in Rust. It includes yaw-relative input, gravity, acceleration, jump, drag, liquid detection and axis-separated collision against solid blocks. The current collision/physics implementation is a first pass; ladders, knockback, fall damage, entity collisions and original-client tick comparisons remain pending.

## Rendering and textures

The renderer uses OpenGL ES 2.0, JNI chunk-mesh transfer, one VBO per active chunk, a 5 × 5 streaming area and chunk-frustum culling. Supported terrain/ore/log/building/liquid blocks are mapped using source-checked Alpha atlas cell indices. The redrawn atlas requires a visual audit and the full block registry is not yet covered.

## Build

Requirements: JDK 17, Android SDK platform 35, build-tools 35.0.0, NDK 27.2.12479018, Rust stable, cargo-ndk and Gradle 8.9.

~~~sh
cargo install cargo-ndk --locked
cargo ndk -t armeabi-v7a -t arm64-v8a -o android/app/src/main/jniLibs build --release
cd android
gradle --no-daemon :app:assembleDebug
~~~

GitHub Actions performs the Rust cross-build and APK packaging for both ARM ABIs.
