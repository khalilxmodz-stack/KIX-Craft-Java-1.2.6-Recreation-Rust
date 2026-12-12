package dev.kixcraft.android;

/** JNI facade for legacy persistence, player simulation, and chunk meshing in Rust. */
final class NativeWorld {
    static {
        System.loadLibrary("kixcraft_core");
    }

    private NativeWorld() {
    }

    static native boolean nativeCreateWorld(String savePath, long seed, int chunkRadius);

    static native int[] nativeGetChunkPositions();

    /**
     * Builds and publishes a new chunk window on a background worker.
     * Result layout: committedCenterX, committedCenterZ, then packed chunkX/chunkZ pairs.
     */
    static native int[] nativeStreamWorld(int centerX, int centerZ);

    static native float[] nativeBuildChunkMesh(int chunkX, int chunkZ);

    /** State order: x, feetY, z, yaw, pitch, onGround, motionX, motionY, motionZ. */
    static native float[] nativeGetPlayerState();

    /** Advances one 20 Hz simulation tick and returns the updated player state. */
    static native float[] nativeStepPlayer(
            float forward, float strafe, boolean jump, float yaw, float pitch);

    /** Breaks the targeted block and returns packed (chunkX, chunkZ) pairs to remesh. */
    static native int[] nativeBreakBlock();

    /** Places a stone block and returns packed (chunkX, chunkZ) pairs to remesh. */
    static native int[] nativePlaceBlock();

    /** Flushes active chunks and the legacy level.dat metadata to disk. */
    static native boolean nativeSaveWorld();
}
