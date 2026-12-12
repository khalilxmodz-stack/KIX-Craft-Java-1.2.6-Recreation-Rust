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

    static native float[] nativeBuildChunkMesh(int chunkX, int chunkZ);

    /** State order: x, feetY, z, yaw, pitch, onGround, motionX, motionY, motionZ. */
    static native float[] nativeGetPlayerState();

    /** Advances one 20 Hz simulation tick and returns the updated player state. */
    static native float[] nativeStepPlayer(
            float forward, float strafe, boolean jump, float yaw, float pitch);

    /** Breaks the block currently targeted by the player's view ray. */
    static native boolean nativeBreakBlock();

    /** Places a stone block in the adjacent air cell targeted by the player's view ray. */
    static native boolean nativePlaceBlock();

    /** Flushes active chunks and the legacy level.dat metadata to disk. */
    static native boolean nativeSaveWorld();
}
