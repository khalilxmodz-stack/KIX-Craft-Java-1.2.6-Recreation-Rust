# Android target

The Android application shell is intentionally not included in milestone 0.1. The Rust core is
configured as both an rlib and a cdylib, and CI checks the library for ARMv7 and ARM64 Android
Rust targets.

The next Android milestone will add a NativeActivity entry point, Android NDK integration, an
OpenGL ES renderer, touch input, and APK packaging. The gameplay and world logic will stay in Rust.
