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

    /** Recalculates lighting and returns all loaded chunk coordinates for refresh. */
    static native int[] nativeRecalculateLighting();

    /** Returns the support surface under a dropped block item, or -1 when absent. */
    static native float nativeGetDropCollisionTop(float x, float y, float z);

    /** State order: x, feetY, z, yaw, pitch, onGround, motionX, motionY, motionZ. */
    /** Alpha world time in 20 Hz ticks, persisted in level.dat. */
    static native long nativeGetWorldTime();

    /** Finds a safe terrain surface for sheep spawning or wandering. */
    static native float nativeGetSheepGroundY(
            float x, float z, float startY, boolean grassOnly);

    static native float[] nativeGetPlayerState();

    /** Advances one 20 Hz simulation tick and returns the updated player state. */
    static native float[] nativeStepPlayer(
            float forward, float strafe, boolean jump, float yaw, float pitch);

    /** Breaks the targeted block and returns packed (chunkX, chunkZ) pairs to remesh. */
    static native int[] nativeBreakBlock();

    /** Places the selected Alpha block ID and returns chunk coordinates to remesh. */
    static native int[] nativePlaceBlock(int blockId);

    /** Flushes active chunks and the legacy level.dat metadata to disk. */
    static native boolean nativeSaveWorld();
}
