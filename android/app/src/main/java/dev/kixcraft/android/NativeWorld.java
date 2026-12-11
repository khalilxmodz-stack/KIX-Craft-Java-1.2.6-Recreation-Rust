package dev.kixcraft.android;

/** Small JNI facade for the Rust world generator and chunk mesher. */
final class NativeWorld {
    static {
        System.loadLibrary("kixcraft_core");
    }

    private NativeWorld() {
    }

    static native boolean nativeCreateWorld(long seed, int chunkRadius);

    /** Returns pairs of chunk X/Z coordinates for every chunk currently kept in memory. */
    static native int[] nativeGetChunkPositions();

    /** Moves the streaming center and returns the new set of loaded chunk coordinates. */
    static native int[] nativeMoveCenter(int deltaChunkX, int deltaChunkZ);

    /** Returns interleaved x,y,z,u,v,brightness values using absolute world positions. */
    static native float[] nativeBuildChunkMesh(int chunkX, int chunkZ);
}
