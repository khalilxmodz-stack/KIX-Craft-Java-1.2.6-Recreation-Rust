package dev.kixcraft.android;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.opengl.GLES20;
import android.opengl.GLSurfaceView;
import android.opengl.GLUtils;
import android.widget.TextView;

import java.io.IOException;
import java.io.InputStream;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.FloatBuffer;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ConcurrentLinkedQueue;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

import javax.microedition.khronos.egl.EGLConfig;
import javax.microedition.khronos.opengles.GL10;

final class KixGlRenderer implements GLSurfaceView.Renderer {
    private static final int CHUNK_SIZE = 16;
    private static final int CHUNK_RADIUS = 2;
    private static final int FLOATS_PER_VERTEX = 9;
    private static final int STRIDE_BYTES = FLOATS_PER_VERTEX * 4;
    private static final float FOG_START = 22.0f;
    private static final float FOG_END = 46.0f;
    private static final long DAY_LENGTH_TICKS = 24_000L;
    private static final long WORLD_SEED = 0x4B49584352414654L;

    private static final String VERTEX_SHADER =
            "attribute vec3 aPosition;\n"
                    + "attribute vec2 aUv;\n"
                    + "attribute float aShade;\n"
                    + "attribute vec3 aTint;\n"
                    + "uniform mat4 uMvp;\n"
                    + "uniform vec3 uCameraPosition;\n"
                    + "varying vec2 vUv;\n"
                    + "varying float vShade;\n"
                    + "varying vec3 vTint;\n"
                    + "varying float vFogDistance;\n"
                    + "void main() {\n"
                    + "  gl_Position = uMvp * vec4(aPosition, 1.0);\n"
                    + "  vUv = aUv;\n"
                    + "  vShade = aShade;\n"
                    + "  vTint = aTint;\n"
                    + "  vFogDistance = length(aPosition - uCameraPosition);\n"
                    + "}\n";

    private static final String FRAGMENT_SHADER =
            "precision mediump float;\n"
                    + "uniform sampler2D uTexture;\n"
                    + "uniform vec3 uFogColor;\n"
                    + "uniform float uFogStart;\n"
                    + "uniform float uFogEnd;\n"
                    + "uniform float uWorldBrightness;\n"
                    + "varying vec2 vUv;\n"
                    + "varying float vShade;\n"
                    + "varying vec3 vTint;\n"
                    + "varying float vFogDistance;\n"
                    + "void main() {\n"
                    + "  vec4 texel = texture2D(uTexture, vUv);\n"
                    + "  if (texel.a < 0.05) discard;\n"
                    + "  vec3 surfaceColor = texel.rgb * vShade * vTint * uWorldBrightness;\n"
                    + "  float fogAmount = clamp((vFogDistance - uFogStart) / (uFogEnd - uFogStart), 0.0, 1.0);\n"
                    + "  vec3 finalColor = mix(surfaceColor, uFogColor, fogAmount);\n"
                    + "  gl_FragColor = vec4(finalColor, texel.a);\n"
                    + "}\n";

    private final Context context;
    private final String savePath;
    private final Map<Long, ChunkGpuMesh> gpuChunkMeshes = new HashMap<>();
    private final Map<Long, Integer> chunkRevisions = new HashMap<>();
    private final Map<Long, Integer> committedChunkRevisions = new HashMap<>();
    private final ArrayDeque<Long> pendingChunkMeshes = new ArrayDeque<>();
    private final Set<Long> pendingChunkKeys = new HashSet<>();
    private final Set<Long> activeChunkKeys = new HashSet<>();
    private final ExecutorService meshExecutor = Executors.newSingleThreadExecutor(task -> {
        Thread thread = new Thread(task, "KixCraft-MeshBuilder");
        thread.setPriority(Thread.NORM_PRIORITY - 1);
        return thread;
    });
    private final ExecutorService urgentMeshExecutor = Executors.newSingleThreadExecutor(task -> {
        Thread thread = new Thread(task, "KixCraft-UrgentMesh");
        thread.setPriority(Thread.NORM_PRIORITY);
        return thread;
    });
    private final ExecutorService lightingExecutor = Executors.newSingleThreadExecutor(task -> {
        Thread thread = new Thread(task, "KixCraft-LightingRefresh");
        thread.setPriority(Thread.MIN_PRIORITY);
        return thread;
    });
    private final Set<Long> urgentMeshBuildKeys = ConcurrentHashMap.newKeySet();
    private final ConcurrentLinkedQueue<MeshBuildResult> completedUrgentMeshes =
            new ConcurrentLinkedQueue<>();
    private volatile int[] completedLightingRefresh;
    private volatile RuntimeException lightingRefreshFailure;
    private volatile boolean lightingRefreshInFlight;
    private boolean lightingRefreshPending;
    private final ExecutorService streamExecutor = Executors.newSingleThreadExecutor(task -> {
        Thread thread = new Thread(task, "KixCraft-WorldStreamer");
        thread.setPriority(Thread.MIN_PRIORITY);
        return thread;
    });
    private volatile MeshBuildResult completedMesh;
    private volatile StreamBuildResult completedWorldStream;
    private boolean streamInFlight;
    private long nextStreamRetryNanos;
    private boolean meshBuildInFlight;
    private int meshGeneration;
    private volatile TextView fpsView;
    private long fpsWindowStartNanos;
    private int fpsFrameCount;

    private volatile float moveForward;
    private volatile float moveStrafe;
    private volatile boolean jumpHeld;
    private float[] playerState = new float[9];
    private long lastTickNanos;
    private double tickAccumulator;
    private int currentChunkX = Integer.MIN_VALUE;
    private int currentChunkZ = Integer.MIN_VALUE;

    private int program;
    private int textureId;
    private int skinTextureId;
    private int playerModelBuffer;
    private int heldBlockBuffer;
    private int playerItemBuffer;
    private int droppedItemBuffer;
    private int sheepModelBuffer;
    private int sheepFurBuffer;
    private int sheepTextureId;
    private int sheepFurTextureId;
    private FloatBuffer chunkUploadBuffer;
    private int chunkUploadCapacity;
    private FloatBuffer dynamicUploadBuffer;
    private int dynamicUploadCapacity;
    private int droppedItemVertexCount;
    private int playerModelVertexCount;
    private int heldBlockVertexCount;
    private int playerItemVertexCount;
    private int selectedBlockId = 1;
    private int selectedBlockTile = 1;
    private int positionLocation;
    private int uvLocation;
    private int shadeLocation;
    private int tintLocation;
    private int mvpLocation;
    private int samplerLocation;
    private int fogColorLocation;
    private int cameraPositionLocation;
    private int fogStartLocation;
    private int fogEndLocation;
    private int worldBrightnessLocation;
    private final ArrayList<DroppedBlockItem> droppedItems = new ArrayList<>();
    private final ArrayList<SheepEntity> sheepEntities = new ArrayList<>();
    private long worldTimeTicks;
    private int sheepSpawnCooldownTicks;
    private int sheepAiTick;
    private int sheepRandomState = 0x51EE1234;
    private float heldSwayPhase;
    private float worldBrightness = 1.0f;
    private float fogRed = 0.50f;
    private float fogGreen = 0.70f;
    private float fogBlue = 0.91f;
    private volatile ItemPickupListener itemPickupListener;
    private long nextDroppedItemId = 1L;
    private float[] projection = identity();
    private float[] viewModelProjection = identity();
    private float walkPhase;
    private float walkSwing;
    private float walkBlend;
    private float walkBob;
    private float yaw;
    private float pitch;
    private float cameraDistance = 0.18f;
    private float fieldOfView = 70.0f;
    private boolean worldReady;

    KixGlRenderer(Context context, String savePath) {
        this.context = context.getApplicationContext();
        this.savePath = savePath;
    }

    void setFpsView(TextView view) {
        fpsView = view;
    }

    interface ItemPickupListener {
        void onPickup(long entityId, int blockId, int textureTile);
    }

    private static final class SheepEntity {
        float x;
        float y;
        float z;
        float yaw;
        float walkPhase;
        float walkBlend;
        int wanderTicks;
        int ageTicks;

        SheepEntity(float x, float y, float z, float yaw) {
            this.x = x;
            this.y = y;
            this.z = z;
            this.yaw = yaw;
        }
    }

    private static final class DroppedBlockItem {
        final long id;
        final int blockId;
        final int textureTile;
        float x;
        float y;
        float z;
        float velocityX;
        float velocityY;
        float velocityZ;
        float rotation;
        int age;
        int pickupDelay = 40;
        boolean onGround;
        boolean pickupPending;

        DroppedBlockItem(long id, int blockId, int textureTile,
                float x, float y, float z,
                float velocityX, float velocityY, float velocityZ) {
            this.id = id;
            this.blockId = blockId;
            this.textureTile = textureTile;
            this.x = x;
            this.y = y;
            this.z = z;
            this.velocityX = velocityX;
            this.velocityY = velocityY;
            this.velocityZ = velocityZ;
        }
    }

    void setItemPickupListener(ItemPickupListener listener) {
        itemPickupListener = listener;
    }

    void confirmDroppedItemPickup(long entityId, boolean accepted) {
        for (int index = droppedItems.size() - 1; index >= 0; index--) {
            DroppedBlockItem item = droppedItems.get(index);
            if (item.id != entityId) {
                continue;
            }
            if (accepted) {
                droppedItems.remove(index);
            } else {
                item.pickupPending = false;
            }
            return;
        }
    }

    boolean dropBlockItem(int blockId, int textureTile) {
        if (blockId <= 0 || blockId > 255 || droppedItems.size() >= 64) {
            return false;
        }
        float yawRadians = (float) Math.toRadians(yaw);
        float pitchRadians = (float) Math.toRadians(pitch);
        float horizontal = (float) Math.cos(pitchRadians);
        float directionX = -(float) Math.sin(yawRadians) * horizontal;
        float directionY = (float) Math.sin(pitchRadians);
        float directionZ = (float) Math.cos(yawRadians) * horizontal;
        float speed = 0.30f;
        droppedItems.add(new DroppedBlockItem(
                nextDroppedItemId++, blockId, textureTile,
                playerState[0] + directionX * 0.28f,
                playerState[1] + 1.12f,
                playerState[2] + directionZ * 0.28f,
                directionX * speed,
                directionY * speed + 0.10f,
                directionZ * speed));
        return true;
    }

    void shutdown() {
        meshExecutor.shutdownNow();
        urgentMeshExecutor.shutdownNow();
        lightingExecutor.shutdownNow();
        streamExecutor.shutdownNow();
    }

    boolean breakTargetedBlock() {
        return markChunkMeshesDirty(NativeWorld.nativeBreakBlock());
    }

    boolean placeTargetedBlock(int blockId) {
        return markChunkMeshesDirty(NativeWorld.nativePlaceBlock(blockId));
    }

    void setSelectedBlock(int blockId, int textureTile) {
        selectedBlockId = Math.max(0, Math.min(255, blockId));
        selectedBlockTile = Math.max(0, Math.min(255, textureTile));
        if (heldBlockBuffer != 0) {
            float[] vertices = buildClipBlock(selectedBlockTile);
            heldBlockVertexCount = vertices.length / FLOATS_PER_VERTEX;
            uploadVertices(heldBlockBuffer, vertices, GLES20.GL_STATIC_DRAW);
        }
    }

    private boolean markChunkMeshesDirty(int[] positions) {
        if (positions == null || positions.length == 0 || positions.length % 2 != 0) {
            return false;
        }
        boolean changed = false;
        for (int index = 0; index < positions.length; index += 2) {
            long key = chunkKey(positions[index], positions[index + 1]);
            if (!activeChunkKeys.contains(key)) {
                continue;
            }
            int revision = chunkRevisions.getOrDefault(key, 0) + 1;
            chunkRevisions.put(key, revision);
            scheduleUrgentChunkMesh(key);
            changed = true;
        }
        if (changed) {
            requestLightingRefresh();
        }
        return changed;
    }

    private void scheduleUrgentChunkMesh(long key) {
        if (!activeChunkKeys.contains(key) || !urgentMeshBuildKeys.add(key)) {
            return;
        }
        int generation = meshGeneration;
        int revision = chunkRevisions.getOrDefault(key, 0);
        int chunkX = (int) (key >> 32);
        int chunkZ = (int) key;
        urgentMeshExecutor.execute(() -> {
            float[] vertices = null;
            RuntimeException failure = null;
            try {
                vertices = NativeWorld.nativeBuildChunkMesh(chunkX, chunkZ);
            } catch (RuntimeException exception) {
                failure = exception;
            } finally {
                urgentMeshBuildKeys.remove(key);
            }
            completedUrgentMeshes.add(
                    new MeshBuildResult(key, generation, revision, vertices, failure));
        });
    }

    private void requestLightingRefresh() {
        if (lightingRefreshInFlight) {
            lightingRefreshPending = true;
            return;
        }
        lightingRefreshInFlight = true;
        lightingExecutor.execute(() -> {
            try {
                completedLightingRefresh = NativeWorld.nativeRecalculateLighting();
                lightingRefreshFailure = null;
            } catch (RuntimeException exception) {
                lightingRefreshFailure = exception;
                completedLightingRefresh = new int[0];
            }
        });
    }

    private void processCompletedLightingRefresh() {
        int[] positions = completedLightingRefresh;
        if (positions == null) {
            return;
        }
        completedLightingRefresh = null;
        lightingRefreshInFlight = false;
        RuntimeException failure = lightingRefreshFailure;
        lightingRefreshFailure = null;
        if (failure != null) {
            android.util.Log.e("KIX-Craft", "Background lighting refresh failed", failure);
        } else if (positions.length % 2 == 0) {
            for (int index = 0; index < positions.length; index += 2) {
                long key = chunkKey(positions[index], positions[index + 1]);
                if (!activeChunkKeys.contains(key)) {
                    continue;
                }
                chunkRevisions.put(key, chunkRevisions.getOrDefault(key, 0) + 1);
                queueChunkMesh(key);
            }
        }
        if (lightingRefreshPending) {
            lightingRefreshPending = false;
            requestLightingRefresh();
        }
    }

    private void updateDayNight() {
        float phase = (worldTimeTicks % DAY_LENGTH_TICKS) / (float) DAY_LENGTH_TICKS;
        float sunCurve = (float) Math.cos((phase - 0.25f) * (float) (Math.PI * 2.0));
        float daylight = clamp((sunCurve + 0.12f) / 1.12f, 0.0f, 1.0f);
        worldBrightness = 0.20f + 0.80f * daylight;

        float skyMix = 0.12f + 0.88f * daylight;
        fogRed = 0.012f + (0.50f - 0.012f) * skyMix;
        fogGreen = 0.018f + (0.70f - 0.018f) * skyMix;
        fogBlue = 0.055f + (0.91f - 0.055f) * skyMix;
        GLES20.glClearColor(fogRed, fogGreen, fogBlue, 1.0f);
    }

    private int nextSheepRandom() {
        sheepRandomState = sheepRandomState * 1_664_525 + 1_013_904_223;
        return sheepRandomState;
    }

    private void trySpawnSheep() {
        if (sheepEntities.size() >= 5) {
            return;
        }
        int random = nextSheepRandom();
        float angle = ((random >>> 1) & 0x7FFFFFFF) / 2147483647.0f
                * (float) (Math.PI * 2.0);
        float distance = 8.0f + ((nextSheepRandom() >>> 1) % 16);
        float x = playerState[0] + (float) Math.cos(angle) * distance;
        float z = playerState[2] + (float) Math.sin(angle) * distance;
        float groundY = NativeWorld.nativeGetSheepGroundY(
                x, z, playerState[1] + 12.0f, true);
        if (groundY < 0.0f) {
            return;
        }
        for (SheepEntity other : sheepEntities) {
            float dx = x - other.x;
            float dz = z - other.z;
            if (dx * dx + dz * dz < 36.0f) {
                return;
            }
        }
        sheepEntities.add(new SheepEntity(x, groundY, z, angle * (180.0f / (float) Math.PI)));
    }

    private void updateSheep() {
        sheepAiTick++;
        if (++sheepSpawnCooldownTicks >= 80) {
            sheepSpawnCooldownTicks = 0;
            trySpawnSheep();
        }

        for (int index = sheepEntities.size() - 1; index >= 0; index--) {
            SheepEntity sheep = sheepEntities.get(index);
            sheep.ageTicks++;
            float playerDx = sheep.x - playerState[0];
            float playerDz = sheep.z - playerState[2];
            if (playerDx * playerDx + playerDz * playerDz > 2_500.0f) {
                sheepEntities.remove(index);
                continue;
            }

            if (sheep.wanderTicks <= 0) {
                sheep.yaw = ((nextSheepRandom() >>> 1) % 6283) * 0.1f;
                sheep.wanderTicks = 24 + ((nextSheepRandom() >>> 1) % 80);
            }
            sheep.wanderTicks--;

            if (sheepAiTick % 5 == 0) {
                float heading = (float) Math.toRadians(sheep.yaw);
                float speed = 0.022f;
                float nextX = sheep.x - (float) Math.sin(heading) * speed;
                float nextZ = sheep.z + (float) Math.cos(heading) * speed;
                float groundY = NativeWorld.nativeGetSheepGroundY(
                        nextX, nextZ, sheep.y + 2.0f, false);
                if (groundY >= 0.0f && Math.abs(groundY - sheep.y) <= 0.55f) {
                    sheep.x = nextX;
                    sheep.z = nextZ;
                    sheep.y = groundY;
                    sheep.walkBlend += (1.0f - sheep.walkBlend) * 0.45f;
                    sheep.walkPhase += 0.48f;
                } else {
                    sheep.wanderTicks = 0;
                    sheep.walkBlend *= 0.45f;
                }
            }
        }
    }

    private float[][] sheepBodyUvs() {
        return new float[][] {
                pixelRect(32, 8, 8, 8, 64, 32),
                pixelRect(40, 8, 8, 8, 64, 32),
                pixelRect(48, 8, 8, 8, 64, 32),
                pixelRect(56, 8, 8, 8, 64, 32),
                pixelRect(40, 0, 8, 8, 64, 32),
                pixelRect(48, 0, 8, 8, 64, 32)
        };
    }

    private float[][] sheepHeadUvs() {
        return new float[][] {
                pixelRect(8, 0, 8, 8, 64, 32),
                pixelRect(0, 0, 8, 8, 64, 32),
                pixelRect(16, 0, 8, 8, 64, 32),
                pixelRect(8, 0, 8, 8, 64, 32),
                pixelRect(8, 8, 8, 8, 64, 32),
                pixelRect(16, 8, 8, 8, 64, 32)
        };
    }

    private float[][] sheepLegUvs() {
        return new float[][] {
                pixelRect(0, 16, 4, 6, 64, 32),
                pixelRect(4, 16, 4, 6, 64, 32),
                pixelRect(8, 16, 4, 6, 64, 32),
                pixelRect(12, 16, 4, 6, 64, 32),
                pixelRect(0, 22, 4, 4, 64, 32),
                pixelRect(4, 22, 4, 4, 64, 32)
        };
    }

    private float[][] sheepFurBodyUvs() {
        return new float[][] {
                pixelRect(32, 8, 8, 8, 64, 32),
                pixelRect(40, 8, 8, 8, 64, 32),
                pixelRect(48, 8, 8, 8, 64, 32),
                pixelRect(56, 8, 8, 8, 64, 32),
                pixelRect(40, 0, 8, 8, 64, 32),
                pixelRect(48, 0, 8, 8, 64, 32)
        };
    }

    private float[][] sheepFurHeadUvs() {
        return new float[][] {
                pixelRect(8, 0, 8, 8, 64, 32),
                pixelRect(0, 0, 8, 8, 64, 32),
                pixelRect(16, 0, 8, 8, 64, 32),
                pixelRect(8, 0, 8, 8, 64, 32),
                pixelRect(8, 8, 8, 8, 64, 32),
                pixelRect(16, 8, 8, 8, 64, 32)
        };
    }

    private void appendSheepBody(FloatBuilder builder, SheepEntity sheep, boolean furLayer) {
        float yawRadians = (float) Math.toRadians(sheep.yaw);
        if (furLayer) {
            appendBox(builder, sheep.x, sheep.y, sheep.z, yawRadians,
                    -0.37f, 0.33f, -0.29f, 0.37f, 0.98f, 0.55f,
                    sheepFurBodyUvs());
            appendBox(builder, sheep.x, sheep.y, sheep.z, yawRadians,
                    -0.22f, 0.72f, -0.70f, 0.22f, 1.18f, -0.16f,
                    sheepFurHeadUvs());
            return;
        }

        appendBox(builder, sheep.x, sheep.y, sheep.z, yawRadians,
                -0.34f, 0.36f, -0.26f, 0.34f, 0.95f, 0.52f,
                sheepBodyUvs());
        appendBox(builder, sheep.x, sheep.y, sheep.z, yawRadians,
                -0.20f, 0.74f, -0.67f, 0.20f, 1.15f, -0.18f,
                sheepHeadUvs());

        float gait = (float) Math.sin(sheep.walkPhase) * 0.25f * sheep.walkBlend;
        float[][] legUvs = sheepLegUvs();
        appendRotatedBox(builder, sheep.x, sheep.y, sheep.z, yawRadians,
                -0.29f, 0.04f, -0.23f, -0.13f, 0.45f, -0.07f,
                -0.21f, 0.43f, -0.15f, gait, legUvs);
        appendRotatedBox(builder, sheep.x, sheep.y, sheep.z, yawRadians,
                0.13f, 0.04f, -0.23f, 0.29f, 0.45f, -0.07f,
                0.21f, 0.43f, -0.15f, -gait, legUvs);
        appendRotatedBox(builder, sheep.x, sheep.y, sheep.z, yawRadians,
                -0.29f, 0.04f, 0.30f, -0.13f, 0.45f, 0.46f,
                -0.21f, 0.43f, 0.38f, -gait, legUvs);
        appendRotatedBox(builder, sheep.x, sheep.y, sheep.z, yawRadians,
                0.13f, 0.04f, 0.30f, 0.29f, 0.45f, 0.46f,
                0.21f, 0.43f, 0.38f, gait, legUvs);
    }

    private void renderSheep(float[] mvp, float cameraX, float cameraY, float cameraZ) {
        if (sheepEntities.isEmpty()) {
            return;
        }
        FloatBuilder body = new FloatBuilder();
        FloatBuilder fur = new FloatBuilder();
        float maxDistanceSquared = FOG_END * FOG_END;
        int visibleSheep = 0;
        for (SheepEntity sheep : sheepEntities) {
            float dx = sheep.x - cameraX;
            float dy = sheep.y + 0.7f - cameraY;
            float dz = sheep.z - cameraZ;
            if (dx * dx + dy * dy + dz * dz > maxDistanceSquared) {
                continue;
            }
            visibleSheep++;
            appendSheepBody(body, sheep, false);
            appendSheepBody(fur, sheep, true);
        }
        if (visibleSheep == 0) {
            return;
        }
        float[] bodyVertices = body.toArray();
        uploadVertices(sheepModelBuffer, bodyVertices, GLES20.GL_DYNAMIC_DRAW);
        drawBuffer(sheepModelBuffer, bodyVertices.length / FLOATS_PER_VERTEX,
                sheepTextureId, mvp, cameraX, cameraY, cameraZ, FOG_START, FOG_END);
        float[] furVertices = fur.toArray();
        uploadVertices(sheepFurBuffer, furVertices, GLES20.GL_DYNAMIC_DRAW);
        drawBuffer(sheepFurBuffer, furVertices.length / FLOATS_PER_VERTEX,
                sheepFurTextureId, mvp, cameraX, cameraY, cameraZ, FOG_START, FOG_END);
    }

    private void updateDroppedItems() {
        for (int index = droppedItems.size() - 1; index >= 0; index--) {
            DroppedBlockItem item = droppedItems.get(index);
            if (item.pickupPending) {
                continue;
            }
            item.age++;
            if (item.pickupDelay > 0) {
                item.pickupDelay--;
            }
            item.velocityY -= 0.04f;
            item.x += item.velocityX;
            item.y += item.velocityY;
            item.z += item.velocityZ;

            float support = NativeWorld.nativeGetDropCollisionTop(item.x, item.y, item.z);
            item.onGround = support >= 0.0f && item.y - 0.125f <= support + 0.002f;
            if (item.onGround) {
                item.y = support + 0.126f;
                if (item.velocityY < -0.025f) {
                    item.velocityY = -item.velocityY * 0.45f;
                } else {
                    item.velocityY = 0.0f;
                }
            }
            float horizontalDrag = item.onGround ? 0.588f : 0.98f;
            item.velocityX *= horizontalDrag;
            item.velocityZ *= horizontalDrag;
            item.velocityY *= 0.98f;
            item.rotation += 0.10f;

            if (item.age >= 6000 || item.y < -16.0f) {
                droppedItems.remove(index);
                continue;
            }
            if (item.pickupDelay == 0) {
                float dx = item.x - playerState[0];
                float dy = item.y - (playerState[1] + 0.85f);
                float dz = item.z - playerState[2];
                if (dx * dx + dy * dy + dz * dz <= 2.25f) {
                    ItemPickupListener listener = itemPickupListener;
                    if (listener != null) {
                        item.pickupPending = true;
                        listener.onPickup(item.id, item.blockId, item.textureTile);
                    }
                }
            }
        }
    }

    private void renderDroppedItems(
            float[] mvp, float cameraX, float cameraY, float cameraZ) {
        if (droppedItems.isEmpty()) {
            droppedItemVertexCount = 0;
            return;
        }
        FloatBuilder builder = new FloatBuilder();
        for (DroppedBlockItem item : droppedItems) {
            float bob = (float) Math.sin(item.age * 0.10f) * 0.035f;
            float half = 0.125f;
            appendBox(builder, item.x, item.y + bob, item.z, item.rotation,
                    -half, -half, -half, half, half, half,
                    blockFaceUvs(item.blockId, item.textureTile));
        }
        float[] vertices = builder.toArray();
        droppedItemVertexCount = vertices.length / FLOATS_PER_VERTEX;
        uploadVertices(droppedItemBuffer, vertices, GLES20.GL_DYNAMIC_DRAW);
        drawBuffer(droppedItemBuffer, droppedItemVertexCount, textureId,
                mvp, cameraX, cameraY, cameraZ, FOG_START, FOG_END);
    }

    private void queueChunkMesh(long key) {
        if (!activeChunkKeys.contains(key)) {
            return;
        }
        boolean missingMesh = !gpuChunkMeshes.containsKey(key);
        int revision = chunkRevisions.getOrDefault(key, 0);
        int committedRevision = committedChunkRevisions.getOrDefault(key, -1);
        boolean dirtyMesh = revision > committedRevision;
        if ((missingMesh || dirtyMesh) && pendingChunkKeys.add(key)) {
            pendingChunkMeshes.addLast(key);
        }
    }

    void onDrag(float deltaX, float deltaY) {
        yaw = normalizeYaw(yaw + deltaX * 0.24f);
        pitch = clamp(pitch - deltaY * 0.20f, -85.0f, 85.0f);
    }

    void onZoom(float scaleFactor) {
        if (!Float.isNaN(scaleFactor)
                && !Float.isInfinite(scaleFactor)
                && scaleFactor > 0.0f) {
            cameraDistance = clamp(cameraDistance / scaleFactor, 0.12f, 6.0f);
        }
    }

    void resetCamera() {
        yaw = 0.0f;
        pitch = 0.0f;
        cameraDistance = 0.18f;
    }

    void setMovementInput(float forward, float strafe, boolean jump) {
        moveForward = clamp(forward, -1.0f, 1.0f);
        moveStrafe = clamp(strafe, -1.0f, 1.0f);
        jumpHeld = jump;
    }

    private static float normalizeYaw(float value) {
        float result = value % 360.0f;
        if (result >= 180.0f) result -= 360.0f;
        if (result < -180.0f) result += 360.0f;
        return result;
    }

    private void updatePlayerState(float[] state) {
        if (state == null || state.length < 9) {
            throw new IllegalStateException("Rust returned an invalid player state");
        }
        playerState = state;
        yaw = state[3];
        pitch = state[4];
    }

    @Override
    public void onSurfaceCreated(GL10 unused, EGLConfig config) {
        GLES20.glClearColor(0.50f, 0.70f, 0.91f, 1.0f);
        GLES20.glEnable(GLES20.GL_DEPTH_TEST);
        GLES20.glDepthFunc(GLES20.GL_LEQUAL);
        GLES20.glDisable(GLES20.GL_CULL_FACE);
        GLES20.glEnable(GLES20.GL_BLEND);
        GLES20.glBlendFunc(GLES20.GL_SRC_ALPHA, GLES20.GL_ONE_MINUS_SRC_ALPHA);

        program = createProgram(VERTEX_SHADER, FRAGMENT_SHADER);
        positionLocation = GLES20.glGetAttribLocation(program, "aPosition");
        uvLocation = GLES20.glGetAttribLocation(program, "aUv");
        shadeLocation = GLES20.glGetAttribLocation(program, "aShade");
        tintLocation = GLES20.glGetAttribLocation(program, "aTint");
        mvpLocation = GLES20.glGetUniformLocation(program, "uMvp");
        samplerLocation = GLES20.glGetUniformLocation(program, "uTexture");
        fogColorLocation = GLES20.glGetUniformLocation(program, "uFogColor");
        cameraPositionLocation = GLES20.glGetUniformLocation(program, "uCameraPosition");
        fogStartLocation = GLES20.glGetUniformLocation(program, "uFogStart");
        fogEndLocation = GLES20.glGetUniformLocation(program, "uFogEnd");
        worldBrightnessLocation = GLES20.glGetUniformLocation(program, "uWorldBrightness");

        textureId = loadAtlasTexture();
        skinTextureId = loadTextureAsset("char.png", 64, 32);
        sheepTextureId = loadTextureAsset("sheep.png", 64, 32);
        sheepFurTextureId = loadTextureAsset("sheep_fur.png", 64, 32);
        playerModelBuffer = createArrayBuffer();
        heldBlockBuffer = createArrayBuffer();
        playerItemBuffer = createArrayBuffer();
        droppedItemBuffer = createArrayBuffer();
        sheepModelBuffer = createArrayBuffer();
        sheepFurBuffer = createArrayBuffer();
        float[] blockVertices = buildClipBlock(selectedBlockTile);
        heldBlockVertexCount = blockVertices.length / FLOATS_PER_VERTEX;
        uploadVertices(heldBlockBuffer, blockVertices, GLES20.GL_STATIC_DRAW);
        gpuChunkMeshes.clear();
        pendingChunkMeshes.clear();
        pendingChunkKeys.clear();
        activeChunkKeys.clear();
        chunkRevisions.clear();
        meshGeneration++;
        completedMesh = null;

        if (!worldReady) {
            worldReady = NativeWorld.nativeCreateWorld(savePath, WORLD_SEED, CHUNK_RADIUS);
        }
        if (!worldReady) {
            throw new IllegalStateException("Rust world initialization failed");
        }

        updatePlayerState(NativeWorld.nativeGetPlayerState());
        worldTimeTicks = Math.floorMod(NativeWorld.nativeGetWorldTime(), DAY_LENGTH_TICKS);
        currentChunkX = (int) Math.floor(playerState[0] / CHUNK_SIZE);
        currentChunkZ = (int) Math.floor(playerState[2] / CHUNK_SIZE);
        int[] positions = NativeWorld.nativeGetChunkPositions();
        if (positions == null) {
            throw new IllegalStateException("Rust did not return generated chunks");
        }
        refreshChunkMeshes(positions);
    }

    @Override
    public void onSurfaceChanged(GL10 unused, int width, int height) {
        int safeWidth = Math.max(width, 1);
        int safeHeight = Math.max(height, 1);
        GLES20.glViewport(0, 0, safeWidth, safeHeight);
        float aspect = (float) safeWidth / (float) safeHeight;
        projection = perspective(aspect,
                (float) Math.toRadians(fieldOfView), 0.05f, 64.0f);
        viewModelProjection = perspective(aspect,
                (float) Math.toRadians(68.0f), 0.05f, 8.0f);
    }

    @Override
    public void onDrawFrame(GL10 unused) {
        long now = System.nanoTime();
        updateFps(now);
        if (lastTickNanos == 0L) {
            lastTickNanos = now;
        }
        double elapsed = Math.min((now - lastTickNanos) / 1_000_000_000.0, 0.20);
        lastTickNanos = now;
        tickAccumulator += elapsed;
        while (tickAccumulator >= 0.05) {
            updatePlayerState(NativeWorld.nativeStepPlayer(
                    moveForward, moveStrafe, jumpHeld, yaw, pitch));
            updateDroppedItems();
            worldTimeTicks = (worldTimeTicks + 1L) % DAY_LENGTH_TICKS;
            updateSheep();
            tickAccumulator -= 0.05;
        }
        updateWalkAnimation((float) elapsed);
        updateDayNight();

        processCompletedWorldStream();
        processCompletedLightingRefresh();
        requestWorldStreamBeforeLeavingLoadedWindow();

        GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT | GLES20.GL_DEPTH_BUFFER_BIT);
        uploadCompletedUrgentMeshes();
        uploadCompletedChunkMesh();
        scheduleNextChunkMesh();

        float yawRadians = (float) Math.toRadians(yaw);
        float pitchRadians = (float) Math.toRadians(pitch);
        float horizontalLook = (float) Math.cos(pitchRadians);
        float lookX = -(float) Math.sin(yawRadians) * horizontalLook;
        float lookY = (float) Math.sin(pitchRadians);
        float lookZ = (float) Math.cos(yawRadians) * horizontalLook;
        float eyeX = playerState[0];
        float eyeY = playerState[1] + 1.62f;
        float eyeZ = playerState[2];
        float cameraX = eyeX - lookX * cameraDistance;
        float cameraY = eyeY - lookY * cameraDistance;
        float cameraZ = eyeZ - lookZ * cameraDistance;
        float[] view = lookAt(
                cameraX, cameraY, cameraZ,
                eyeX + lookX, eyeY + lookY, eyeZ + lookZ,
                0.0f, 1.0f, 0.0f);
        float[] mvp = multiply(projection, view);
        float[][] frustumPlanes = extractFrustum(mvp);

        GLES20.glUseProgram(program);
        GLES20.glUniformMatrix4fv(mvpLocation, 1, false, mvp, 0);
        GLES20.glActiveTexture(GLES20.GL_TEXTURE0);
        GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, textureId);
        GLES20.glUniform1i(samplerLocation, 0);
        GLES20.glUniform3f(fogColorLocation, fogRed, fogGreen, fogBlue);
        GLES20.glUniform3f(cameraPositionLocation, cameraX, cameraY, cameraZ);
        GLES20.glUniform1f(fogStartLocation, FOG_START);
        GLES20.glUniform1f(fogEndLocation, FOG_END);
        GLES20.glUniform1f(worldBrightnessLocation, worldBrightness);

        for (ChunkGpuMesh chunk : gpuChunkMeshes.values()) {
            if (!chunkIntersectsFrustum(frustumPlanes, chunk)) {
                continue;
            }
            GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, chunk.vertexBuffer);
            GLES20.glEnableVertexAttribArray(positionLocation);
            GLES20.glEnableVertexAttribArray(uvLocation);
            GLES20.glEnableVertexAttribArray(shadeLocation);
            GLES20.glEnableVertexAttribArray(tintLocation);
            GLES20.glVertexAttribPointer(positionLocation, 3, GLES20.GL_FLOAT,
                    false, STRIDE_BYTES, 0);
            GLES20.glVertexAttribPointer(uvLocation, 2, GLES20.GL_FLOAT,
                    false, STRIDE_BYTES, 3 * 4);
            GLES20.glVertexAttribPointer(shadeLocation, 1, GLES20.GL_FLOAT,
                    false, STRIDE_BYTES, 5 * 4);
            GLES20.glVertexAttribPointer(tintLocation, 3, GLES20.GL_FLOAT,
                    false, STRIDE_BYTES, 6 * 4);
            GLES20.glDrawArrays(GLES20.GL_TRIANGLES, 0, chunk.vertexCount);
        }

        GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, 0);
        renderDroppedItems(mvp, cameraX, cameraY, cameraZ);
        renderSheep(mvp, cameraX, cameraY, cameraZ);

        if (cameraDistance > 0.9f) {
            renderThirdPersonPlayer(mvp, cameraX, cameraY, cameraZ);
        } else {
            renderFirstPersonHand();
        }
    }

    private void updateWalkAnimation(float elapsed) {
        float velocityX = playerState[6];
        float velocityZ = playerState[8];
        float horizontalSpeed = (float) Math.sqrt(
                velocityX * velocityX + velocityZ * velocityZ);
        boolean grounded = playerState[5] > 0.5f;
        float targetBlend = grounded && horizontalSpeed > 0.018f
                ? clamp(horizontalSpeed / 0.105f, 0.0f, 1.0f) : 0.0f;
        walkBlend += (targetBlend - walkBlend) * clamp(elapsed * 12.0f, 0.0f, 1.0f);
        if (walkBlend < 0.001f) {
            walkBlend = 0.0f;
        }
        if (walkBlend > 0.0f) {
            walkPhase += elapsed * (7.5f + horizontalSpeed * 16.0f);
        }
        walkSwing = (float) Math.sin(walkPhase) * walkBlend;
        walkBob = (float) Math.abs(Math.cos(walkPhase * 2.0f)) * 0.018f * walkBlend;
        heldSwayPhase += elapsed * (walkBlend > 0.02f ? 1.35f : 0.48f);
    }

    private void requestWorldStreamBeforeLeavingLoadedWindow() {
        if (streamInFlight || System.nanoTime() < nextStreamRetryNanos
                || currentChunkX == Integer.MIN_VALUE || currentChunkZ == Integer.MIN_VALUE) {
            return;
        }

        int blockX = (int) Math.floor(playerState[0]);
        int blockZ = (int) Math.floor(playerState[2]);
        int playerChunkX = Math.floorDiv(blockX, CHUNK_SIZE);
        int playerChunkZ = Math.floorDiv(blockZ, CHUNK_SIZE);
        int localX = Math.floorMod(blockX, CHUNK_SIZE);
        int localZ = Math.floorMod(blockZ, CHUNK_SIZE);

        int targetCenterX = currentChunkX;
        int targetCenterZ = currentChunkZ;

        // Shift the five-by-five window on the first outer chunk, not near its far edge.
        // This gives newly generated chunks a whole chunk of lead time.
        if (playerChunkX >= currentChunkX + 1 && localX >= 8) {
            targetCenterX = currentChunkX + 1;
        } else if (playerChunkX <= currentChunkX - 1 && localX <= 8) {
            targetCenterX = currentChunkX - 1;
        } else if (playerChunkX > currentChunkX + CHUNK_RADIUS) {
            targetCenterX = playerChunkX;
        } else if (playerChunkX < currentChunkX - CHUNK_RADIUS) {
            targetCenterX = playerChunkX;
        }

        if (playerChunkZ >= currentChunkZ + 1 && localZ >= 8) {
            targetCenterZ = currentChunkZ + 1;
        } else if (playerChunkZ <= currentChunkZ - 1 && localZ <= 8) {
            targetCenterZ = currentChunkZ - 1;
        } else if (playerChunkZ > currentChunkZ + CHUNK_RADIUS) {
            targetCenterZ = playerChunkZ;
        } else if (playerChunkZ < currentChunkZ - CHUNK_RADIUS) {
            targetCenterZ = playerChunkZ;
        }

        if (targetCenterX == currentChunkX && targetCenterZ == currentChunkZ) {
            return;
        }

        streamInFlight = true;
        final int requestX = targetCenterX;
        final int requestZ = targetCenterZ;
        streamExecutor.execute(() -> {
            try {
                android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_BACKGROUND);
                int[] positions = NativeWorld.nativeStreamWorld(requestX, requestZ);
                completedWorldStream = new StreamBuildResult(positions, null);
            } catch (RuntimeException exception) {
                completedWorldStream = new StreamBuildResult(null, exception);
            }
        });
    }

    private void processCompletedWorldStream() {
        StreamBuildResult result = completedWorldStream;
        if (result == null) {
            return;
        }
        completedWorldStream = null;
        streamInFlight = false;

        if (result.failure != null) {
            android.util.Log.e("KIX-Craft", "Background world streaming failed", result.failure);
            nextStreamRetryNanos = System.nanoTime() + 1_000_000_000L;
            return;
        }
        int[] packed = result.positions;
        if (packed == null || packed.length < 2 || (packed.length - 2) % 2 != 0) {
            android.util.Log.e("KIX-Craft", "Rust returned an invalid streamed chunk list");
            nextStreamRetryNanos = System.nanoTime() + 1_000_000_000L;
            return;
        }

        int committedCenterX = packed[0];
        int committedCenterZ = packed[1];
        if (committedCenterX == currentChunkX && committedCenterZ == currentChunkZ) {
            // The Rust worker discarded a stale preparation because the player or world
            // changed while it was generating. The next frame can request the latest window.
            return;
        }

        currentChunkX = committedCenterX;
        currentChunkZ = committedCenterZ;
        int[] positions = new int[packed.length - 2];
        System.arraycopy(packed, 2, positions, 0, positions.length);
        refreshChunkMeshes(positions);
        markLoadedChunkMeshesDirty();
    }

    private void markLoadedChunkMeshesDirty() {
        // New chunks change skylight around the window border. Rebuild old visible meshes in
        // the background while keeping their previous GPU buffers on screen until replacements
        // are ready. The loops prioritize chunks nearest the new center.
        for (int radius = 0; radius <= CHUNK_RADIUS; radius++) {
            for (int dx = -radius; dx <= radius; dx++) {
                for (int dz = -radius; dz <= radius; dz++) {
                    if (Math.max(Math.abs(dx), Math.abs(dz)) != radius) {
                        continue;
                    }
                    long key = chunkKey(currentChunkX + dx, currentChunkZ + dz);
                    if (activeChunkKeys.contains(key)) {
                        chunkRevisions.put(key, chunkRevisions.getOrDefault(key, 0) + 1);
                        queueChunkMesh(key);
                    }
                }
            }
        }
    }

    private int createArrayBuffer() {
        int[] buffers = new int[1];
        GLES20.glGenBuffers(1, buffers, 0);
        return buffers[0];
    }

    private FloatBuffer obtainDynamicUploadBuffer(int floatCount) {
        if (dynamicUploadBuffer == null || dynamicUploadCapacity < floatCount) {
            dynamicUploadCapacity = Math.max(
                    floatCount, Math.max(8_192, dynamicUploadCapacity * 2));
            dynamicUploadBuffer = ByteBuffer.allocateDirect(dynamicUploadCapacity * 4)
                    .order(ByteOrder.nativeOrder())
                    .asFloatBuffer();
        }
        dynamicUploadBuffer.clear();
        return dynamicUploadBuffer;
    }

    private void uploadVertices(int buffer, float[] vertices, int usage) {
        GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, buffer);
        FloatBuffer data = obtainDynamicUploadBuffer(vertices.length);
        data.put(vertices).flip();
        GLES20.glBufferData(GLES20.GL_ARRAY_BUFFER, vertices.length * 4, data, usage);
        GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, 0);
    }

    private void drawBuffer(
            int buffer, int vertexCount, int texture, float[] matrix,
            float cameraX, float cameraY, float cameraZ, float fogStart, float fogEnd) {
        if (buffer == 0 || vertexCount <= 0) {
            return;
        }
        GLES20.glUseProgram(program);
        GLES20.glUniformMatrix4fv(mvpLocation, 1, false, matrix, 0);
        GLES20.glUniform3f(cameraPositionLocation, cameraX, cameraY, cameraZ);
        GLES20.glUniform1f(fogStartLocation, fogStart);
        GLES20.glUniform1f(fogEndLocation, fogEnd);
        GLES20.glUniform1f(worldBrightnessLocation, worldBrightness);
        GLES20.glActiveTexture(GLES20.GL_TEXTURE0);
        GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, texture);
        GLES20.glUniform1i(samplerLocation, 0);

        GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, buffer);
        GLES20.glEnableVertexAttribArray(positionLocation);
        GLES20.glEnableVertexAttribArray(uvLocation);
        GLES20.glEnableVertexAttribArray(shadeLocation);
        GLES20.glEnableVertexAttribArray(tintLocation);
        GLES20.glVertexAttribPointer(positionLocation, 3, GLES20.GL_FLOAT,
                false, STRIDE_BYTES, 0);
        GLES20.glVertexAttribPointer(uvLocation, 2, GLES20.GL_FLOAT,
                false, STRIDE_BYTES, 3 * 4);
        GLES20.glVertexAttribPointer(shadeLocation, 1, GLES20.GL_FLOAT,
                false, STRIDE_BYTES, 5 * 4);
        GLES20.glVertexAttribPointer(tintLocation, 3, GLES20.GL_FLOAT,
                false, STRIDE_BYTES, 6 * 4);
        GLES20.glDrawArrays(GLES20.GL_TRIANGLES, 0, vertexCount);
        GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, 0);
    }

    private void renderFirstPersonHand() {
        // Keep the held block visible without drawing the first-person arm.
        // Its motion is deliberately slow and subtle, following the player's movement.
        GLES20.glClear(GLES20.GL_DEPTH_BUFFER_BIT);
        GLES20.glEnable(GLES20.GL_DEPTH_TEST);
        if (selectedBlockId > 0) {
            float sway = (float) Math.sin(heldSwayPhase);
            float bob = (float) Math.sin(heldSwayPhase * 2.0f) * 0.006f
                    + walkBob * 0.10f;
            float[] blockVertices = animateHeldModel(
                    buildClipBlock(selectedBlockTile), sway, bob);
            heldBlockVertexCount = blockVertices.length / FLOATS_PER_VERTEX;
            uploadVertices(heldBlockBuffer, blockVertices, GLES20.GL_DYNAMIC_DRAW);
            drawBuffer(heldBlockBuffer, heldBlockVertexCount, textureId,
                    viewModelProjection, 0.0f, 0.0f, 0.0f, 1000.0f, 1001.0f);
        }
    }

    private void renderThirdPersonPlayer(
            float[] mvp, float cameraX, float cameraY, float cameraZ) {
        float[] modelVertices = buildPlayerModelVertices();
        playerModelVertexCount = modelVertices.length / FLOATS_PER_VERTEX;
        uploadVertices(playerModelBuffer, modelVertices, GLES20.GL_DYNAMIC_DRAW);
        drawBuffer(playerModelBuffer, playerModelVertexCount, skinTextureId,
                mvp, cameraX, cameraY, cameraZ, FOG_START, FOG_END);

        if (selectedBlockId > 0) {
            float[] itemVertices = buildPlayerHeldBlockVertices();
            playerItemVertexCount = itemVertices.length / FLOATS_PER_VERTEX;
            uploadVertices(playerItemBuffer, itemVertices, GLES20.GL_DYNAMIC_DRAW);
            drawBuffer(playerItemBuffer, playerItemVertexCount, textureId,
                    mvp, cameraX, cameraY, cameraZ, FOG_START, FOG_END);
        }
    }

    private float[] buildClipArm() {
        FloatBuilder builder = new FloatBuilder();
        float[][] uv = {
                pixelRect(44, 20, 4, 12, 64, 32),
                pixelRect(52, 20, 4, 12, 64, 32),
                pixelRect(40, 20, 4, 12, 64, 32),
                pixelRect(48, 20, 4, 12, 64, 32),
                pixelRect(44, 16, 4, 4, 64, 32),
                pixelRect(48, 16, 4, 4, 64, 32)
        };
        // Camera-space cuboid: a real perspective view model rather than a flat HUD quad.
        appendBox(builder, 0.0f, 0.0f, 0.0f, 0.0f,
                0.34f, -0.70f, -1.26f,
                0.64f, -0.05f, -0.92f, uv);
        return builder.toArray();
    }

    private float[] buildClipBlock(int tile) {
        FloatBuilder builder = new FloatBuilder();
        float[][] uv = blockFaceUvs(selectedBlockId, tile);
        // Full six-sided cube held slightly in front of the forearm.
        appendBox(builder, 0.0f, 0.0f, 0.0f, 0.0f,
                0.23f, -0.42f, -1.00f,
                0.53f, -0.12f, -0.70f, uv);
        return tintHeldBlock(builder.toArray());
    }

    private float[][] blockFaceUvs(int blockId, int fallbackTile) {
        int front = fallbackTile;
        int back = fallbackTile;
        int left = fallbackTile;
        int right = fallbackTile;
        int top = fallbackTile;
        int bottom = fallbackTile;
        switch (blockId) {
            case 2: // Grass block
                front = back = left = right = 3;
                top = 0;
                bottom = 2;
                break;
            case 17: // Oak log
                front = back = left = right = 20;
                top = bottom = 21;
                break;
            case 46: // TNT
                front = back = left = right = 8;
                top = 9;
                bottom = 10;
                break;
            case 47: // Bookshelf
                front = back = left = right = 35;
                top = bottom = 4;
                break;
            case 61:
            case 62: // Furnace
                front = back = left = right = 45;
                top = bottom = 1;
                break;
            case 43: // Double slab
                front = back = left = right = 5;
                top = bottom = 6;
                break;
            default:
                break;
        }
        return new float[][] {
                blockTileRect(front), blockTileRect(back),
                blockTileRect(left), blockTileRect(right),
                blockTileRect(top), blockTileRect(bottom)
        };
    }

    private float[] animateHeldModel(float[] source, float swing, float bob) {
        float[] result = source.clone();
        float pivotX = 0.43f;
        float pivotY = -0.08f;
        float pivotZ = -0.98f;
        float angle = 0.08f + swing * 0.12f;
        float cosX = (float) Math.cos(angle);
        float sinX = (float) Math.sin(angle);
        float roll = -0.025f - swing * 0.035f;
        float cosZ = (float) Math.cos(roll);
        float sinZ = (float) Math.sin(roll);
        for (int vertex = 0; vertex < result.length / FLOATS_PER_VERTEX; vertex++) {
            int offset = vertex * FLOATS_PER_VERTEX;
            float x = result[offset] - pivotX;
            float y = result[offset + 1] - pivotY;
            float z = result[offset + 2] - pivotZ;
            float rotatedY = y * cosX - z * sinX;
            float rotatedZ = y * sinX + z * cosX;
            float rotatedX = x * cosZ - rotatedY * sinZ;
            float finalY = x * sinZ + rotatedY * cosZ;
            result[offset] = pivotX + rotatedX;
            result[offset + 1] = pivotY + finalY + bob;
            result[offset + 2] = pivotZ + rotatedZ;
        }
        return result;
    }

    private float[] buildPlayerModelVertices() {
        FloatBuilder builder = new FloatBuilder();
        float px = playerState[0];
        float py = playerState[1];
        float pz = playerState[2];
        float yawRadians = (float) Math.toRadians(playerState[3]);

        float[][] head = {
                pixelRect(8, 8, 8, 8, 64, 32),
                pixelRect(24, 8, 8, 8, 64, 32),
                pixelRect(0, 8, 8, 8, 64, 32),
                pixelRect(16, 8, 8, 8, 64, 32),
                pixelRect(8, 0, 8, 8, 64, 32),
                pixelRect(16, 0, 8, 8, 64, 32)
        };
        float[][] body = {
                pixelRect(20, 20, 8, 12, 64, 32),
                pixelRect(32, 20, 8, 12, 64, 32),
                pixelRect(16, 20, 4, 12, 64, 32),
                pixelRect(28, 20, 4, 12, 64, 32),
                pixelRect(20, 16, 8, 4, 64, 32),
                pixelRect(28, 16, 8, 4, 64, 32)
        };
        float[][] arm = {
                pixelRect(44, 20, 4, 12, 64, 32),
                pixelRect(52, 20, 4, 12, 64, 32),
                pixelRect(40, 20, 4, 12, 64, 32),
                pixelRect(48, 20, 4, 12, 64, 32),
                pixelRect(44, 16, 4, 4, 64, 32),
                pixelRect(48, 16, 4, 4, 64, 32)
        };
        float[][] leg = {
                pixelRect(4, 20, 4, 12, 64, 32),
                pixelRect(12, 20, 4, 12, 64, 32),
                pixelRect(0, 20, 4, 12, 64, 32),
                pixelRect(8, 20, 4, 12, 64, 32),
                pixelRect(4, 16, 4, 4, 64, 32),
                pixelRect(8, 16, 4, 4, 64, 32)
        };

        appendBox(builder, px, py, pz, yawRadians,
                -0.25f, 1.38f, -0.25f, 0.25f, 1.88f, 0.25f, head);
        appendBox(builder, px, py, pz, yawRadians,
                -0.25f, 0.66f, -0.125f, 0.25f, 1.41f, 0.125f, body);
        float gait = walkSwing * 0.62f;
        appendRotatedBox(builder, px, py, pz, yawRadians,
                -0.50f, 0.66f, -0.125f, -0.25f, 1.41f, 0.125f,
                -0.375f, 1.35f, 0.0f, -gait, arm);
        appendRotatedBox(builder, px, py, pz, yawRadians,
                0.25f, 0.66f, -0.125f, 0.50f, 1.41f, 0.125f,
                0.375f, 1.35f, 0.0f, gait, arm);
        appendRotatedBox(builder, px, py, pz, yawRadians,
                -0.25f, 0.0f, -0.125f, 0.0f, 0.75f, 0.125f,
                -0.125f, 0.75f, 0.0f, gait, leg);
        appendRotatedBox(builder, px, py, pz, yawRadians,
                0.0f, 0.0f, -0.125f, 0.25f, 0.75f, 0.125f,
                0.125f, 0.75f, 0.0f, -gait, leg);
        return builder.toArray();
    }

    private float[] buildPlayerHeldBlockVertices() {
        FloatBuilder builder = new FloatBuilder();
        float px = playerState[0];
        float py = playerState[1];
        float pz = playerState[2];
        float yawRadians = (float) Math.toRadians(playerState[3]);
        float[][] uv = blockFaceUvs(selectedBlockId, selectedBlockTile);
        float armSwing = walkSwing * 0.62f;
        appendRotatedBox(builder, px, py, pz, yawRadians,
                0.38f, 0.83f, 0.12f, 0.64f, 1.09f, 0.38f,
                0.375f, 1.35f, 0.0f, armSwing, uv);
        return tintHeldBlock(builder.toArray());
    }

    private float[] tintHeldBlock(float[] vertices) {
        for (int vertex = 0; vertex < vertices.length / FLOATS_PER_VERTEX; vertex++) {
            int face = vertex / 6;
            float red = 1.0f;
            float green = 1.0f;
            float blue = 1.0f;
            if (selectedBlockId == 18) {
                red = 135.0f / 255.0f;
                green = 215.0f / 255.0f;
                blue = 105.0f / 255.0f;
            } else if (selectedBlockId == 2 && face == 4) {
                red = 150.0f / 255.0f;
                green = 225.0f / 255.0f;
                blue = 85.0f / 255.0f;
            }
            int offset = vertex * FLOATS_PER_VERTEX + 6;
            vertices[offset] = red;
            vertices[offset + 1] = green;
            vertices[offset + 2] = blue;
        }
        return vertices;
    }

    private void appendBox(
            FloatBuilder builder,
            float originX, float originY, float originZ, float yawRadians,
            float minX, float minY, float minZ,
            float maxX, float maxY, float maxZ,
            float[][] uvRects) {
        appendRotatedBox(builder, originX, originY, originZ, yawRadians,
                minX, minY, minZ, maxX, maxY, maxZ,
                0.0f, 0.0f, 0.0f, 0.0f, uvRects);
    }

    private void appendRotatedBox(
            FloatBuilder builder,
            float originX, float originY, float originZ, float yawRadians,
            float minX, float minY, float minZ,
            float maxX, float maxY, float maxZ,
            float pivotX, float pivotY, float pivotZ, float rotationX,
            float[][] uvRects) {
        float[][][] faces = {
                {{minX, minY, maxZ}, {maxX, minY, maxZ},
                        {maxX, maxY, maxZ}, {minX, maxY, maxZ}},
                {{maxX, minY, minZ}, {minX, minY, minZ},
                        {minX, maxY, minZ}, {maxX, maxY, minZ}},
                {{minX, minY, minZ}, {minX, minY, maxZ},
                        {minX, maxY, maxZ}, {minX, maxY, minZ}},
                {{maxX, minY, maxZ}, {maxX, minY, minZ},
                        {maxX, maxY, minZ}, {maxX, maxY, maxZ}},
                {{minX, maxY, maxZ}, {maxX, maxY, maxZ},
                        {maxX, maxY, minZ}, {minX, maxY, minZ}},
                {{minX, minY, minZ}, {maxX, minY, minZ},
                        {maxX, minY, maxZ}, {minX, minY, maxZ}}
        };
        float[] faceShades = {0.90f, 0.65f, 0.78f, 0.82f, 1.0f, 0.55f};
        float cosX = (float) Math.cos(rotationX);
        float sinX = (float) Math.sin(rotationX);
        float cosYaw = (float) Math.cos(yawRadians);
        float sinYaw = (float) Math.sin(yawRadians);
        int[] order = {0, 1, 2, 0, 2, 3};
        for (int face = 0; face < faces.length; face++) {
            float[] uv = uvRects[face];
            float[][] faceUv = {
                    {uv[0], uv[3]},
                    {uv[2], uv[3]},
                    {uv[2], uv[1]},
                    {uv[0], uv[1]}
            };
            for (int index : order) {
                float x = faces[face][index][0];
                float y = faces[face][index][1];
                float z = faces[face][index][2];
                float relativeY = y - pivotY;
                float relativeZ = z - pivotZ;
                float rotatedY = pivotY + relativeY * cosX - relativeZ * sinX;
                float rotatedZ = pivotZ + relativeY * sinX + relativeZ * cosX;
                float worldX = originX + x * cosYaw - rotatedZ * sinYaw;
                float worldZ = originZ + x * sinYaw + rotatedZ * cosYaw;
                builder.add(worldX, originY + rotatedY, worldZ,
                        faceUv[index][0], faceUv[index][1],
                        faceShades[face], 1.0f, 1.0f, 1.0f);
            }
        }
    }

    private static float[] pixelRect(
            int x, int y, int width, int height, int textureWidth, int textureHeight) {
        return new float[] {
                x / (float) textureWidth,
                y / (float) textureHeight,
                (x + width) / (float) textureWidth,
                (y + height) / (float) textureHeight
        };
    }

    private static float[] blockTileRect(int tile) {
        int x = (tile & 15) * 16;
        int y = (tile >>> 4) * 16;
        return new float[] {
                (x + 0.5f) / 256.0f,
                (y + 0.5f) / 256.0f,
                (x + 15.5f) / 256.0f,
                (y + 15.5f) / 256.0f
        };
    }

    private int loadTextureAsset(String name, int expectedWidth, int expectedHeight) {
        Bitmap bitmap = null;
        try (InputStream stream = context.getAssets().open(name)) {
            BitmapFactory.Options options = new BitmapFactory.Options();
            options.inScaled = false;
            options.inPreferredConfig = Bitmap.Config.ARGB_8888;
            bitmap = BitmapFactory.decodeStream(stream, null, options);
            if (bitmap == null || bitmap.getWidth() != expectedWidth
                    || bitmap.getHeight() != expectedHeight) {
                throw new IllegalStateException(name + " has an unexpected texture size");
            }
            int[] texture = new int[1];
            GLES20.glGenTextures(1, texture, 0);
            GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, texture[0]);
            GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D,
                    GLES20.GL_TEXTURE_MIN_FILTER, GLES20.GL_NEAREST);
            GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D,
                    GLES20.GL_TEXTURE_MAG_FILTER, GLES20.GL_NEAREST);
            GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D,
                    GLES20.GL_TEXTURE_WRAP_S, GLES20.GL_CLAMP_TO_EDGE);
            GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D,
                    GLES20.GL_TEXTURE_WRAP_T, GLES20.GL_CLAMP_TO_EDGE);
            GLUtils.texImage2D(GLES20.GL_TEXTURE_2D, 0, bitmap, 0);
            GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, 0);
            return texture[0];
        } catch (IOException exception) {
            throw new IllegalStateException("Could not load " + name, exception);
        } finally {
            if (bitmap != null) {
                bitmap.recycle();
            }
        }
    }

    private static final class FloatBuilder {
        private float[] values = new float[2048];
        private int size;

        void add(
                float x, float y, float z, float u, float v,
                float shade, float red, float green, float blue) {
            if (size + 9 > values.length) {
                float[] grown = new float[values.length * 2];
                System.arraycopy(values, 0, grown, 0, size);
                values = grown;
            }
            values[size++] = x;
            values[size++] = y;
            values[size++] = z;
            values[size++] = u;
            values[size++] = v;
            values[size++] = shade;
            values[size++] = red;
            values[size++] = green;
            values[size++] = blue;
        }

        float[] toArray() {
            float[] result = new float[size];
            System.arraycopy(values, 0, result, 0, size);
            return result;
        }
    }

    private void updateFps(long nowNanos) {
        if (fpsWindowStartNanos == 0L) fpsWindowStartNanos = nowNanos;
        fpsFrameCount++;
        long elapsed = nowNanos - fpsWindowStartNanos;
        if (elapsed >= 500_000_000L) {
            int fps = Math.round(fpsFrameCount * 1_000_000_000.0f / elapsed);
            TextView target = fpsView;
            if (target != null) target.post(() -> target.setText("FPS: " + fps));
            fpsFrameCount = 0;
            fpsWindowStartNanos = nowNanos;
        }
    }

    private void refreshChunkMeshes(int[] positions) {
        if (positions.length % 2 != 0) {
            throw new IllegalStateException("Rust returned an invalid chunk coordinate array");
        }

        Set<Long> previousActiveChunks = new HashSet<>(activeChunkKeys);
        activeChunkKeys.clear();
        for (int index = 0; index < positions.length; index += 2) {
            activeChunkKeys.add(chunkKey(positions[index], positions[index + 1]));
        }
        if (!previousActiveChunks.equals(activeChunkKeys)) {
            // Ignore an in-flight result captured for chunks that have just streamed out.
            meshGeneration++;
        }

        Set<Long> stale = new HashSet<>(gpuChunkMeshes.keySet());
        stale.removeAll(activeChunkKeys);
        for (Long key : stale) {
            ChunkGpuMesh old = gpuChunkMeshes.remove(key);
            int[] buffer = {old.vertexBuffer};
            GLES20.glDeleteBuffers(1, buffer, 0);
            chunkRevisions.remove(key);
            committedChunkRevisions.remove(key);
        }

        // Upload the player's current chunk first, then work outwards so the nearby
        // ground appears before distant terrain while the rest of the world streams in.
        for (int radius = 0; radius <= CHUNK_RADIUS; radius++) {
            for (int dx = -radius; dx <= radius; dx++) {
                for (int dz = -radius; dz <= radius; dz++) {
                    if (Math.max(Math.abs(dx), Math.abs(dz)) != radius) {
                        continue;
                    }
                    long key = chunkKey(currentChunkX + dx, currentChunkZ + dz);
                    if (activeChunkKeys.contains(key)
                            && (!gpuChunkMeshes.containsKey(key)
                                    || chunkRevisions.getOrDefault(key, 0)
                                            > committedChunkRevisions.getOrDefault(key, -1))) {
                        queueChunkMesh(key);
                    }
                }
            }
        }
        GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, 0);
    }

    private void scheduleNextChunkMesh() {
        if (meshBuildInFlight) {
            return;
        }

        while (!pendingChunkMeshes.isEmpty()) {
            Long nextKey = takeNearestPendingChunkMesh();
            if (nextKey == null) {
                return;
            }
            long key = nextKey;
            boolean dirtyMesh = chunkRevisions.getOrDefault(key, 0)
                    > committedChunkRevisions.getOrDefault(key, -1);
            if (!activeChunkKeys.contains(key)
                    || urgentMeshBuildKeys.contains(key)
                    || (gpuChunkMeshes.containsKey(key) && !dirtyMesh)) {
                continue;
            }

            int chunkX = (int) (key >> 32);
            int chunkZ = (int) key;
            int generation = meshGeneration;
            int revision = chunkRevisions.getOrDefault(key, 0);
            meshBuildInFlight = true;

            meshExecutor.execute(() -> {
                float[] vertices = null;
                RuntimeException failure = null;
                try {
                    vertices = NativeWorld.nativeBuildChunkMesh(chunkX, chunkZ);
                } catch (RuntimeException exception) {
                    failure = exception;
                }
                completedMesh = new MeshBuildResult(key, generation, revision, vertices, failure);
            });
            return;
        }
    }

    private Long takeNearestPendingChunkMesh() {
        int playerChunkX = Math.floorDiv((int) Math.floor(playerState[0]), CHUNK_SIZE);
        int playerChunkZ = Math.floorDiv((int) Math.floor(playerState[2]), CHUNK_SIZE);
        float yawRadians = (float) Math.toRadians(yaw);
        float forwardX = -(float) Math.sin(yawRadians);
        float forwardZ = (float) Math.cos(yawRadians);
        Long bestKey = null;
        float bestScore = Float.MAX_VALUE;

        for (Long candidate : pendingChunkMeshes) {
            int chunkX = (int) (candidate >> 32);
            int chunkZ = (int) (long) candidate;
            float dx = (chunkX - playerChunkX) * CHUNK_SIZE + 8.0f;
            float dz = (chunkZ - playerChunkZ) * CHUNK_SIZE + 8.0f;
            float distanceSquared = dx * dx + dz * dz;
            float forwardDistance = dx * forwardX + dz * forwardZ;
            float score = distanceSquared - Math.max(0.0f, forwardDistance) * 20.0f;
            if (score < bestScore) {
                bestScore = score;
                bestKey = candidate;
            }
        }
        if (bestKey != null) {
            pendingChunkMeshes.remove(bestKey);
            pendingChunkKeys.remove(bestKey);
        }
        return bestKey;
    }

    private void uploadCompletedUrgentMeshes() {
        for (int uploaded = 0; uploaded < 4; uploaded++) {
            MeshBuildResult result = completedUrgentMeshes.poll();
            if (result == null) {
                return;
            }
            uploadChunkMeshResult(result, true);
        }
    }

    private void uploadCompletedChunkMesh() {
        MeshBuildResult result = completedMesh;
        if (result == null) {
            return;
        }
        completedMesh = null;
        meshBuildInFlight = false;
        uploadChunkMeshResult(result, false);
    }

    private FloatBuffer obtainChunkUploadBuffer(int floatCount) {
        if (chunkUploadBuffer == null || chunkUploadCapacity < floatCount) {
            chunkUploadCapacity = Math.max(floatCount, Math.max(16_384, chunkUploadCapacity * 2));
            chunkUploadBuffer = ByteBuffer.allocateDirect(chunkUploadCapacity * 4)
                    .order(ByteOrder.nativeOrder())
                    .asFloatBuffer();
        }
        chunkUploadBuffer.clear();
        return chunkUploadBuffer;
    }

    private void uploadChunkMeshResult(MeshBuildResult result, boolean urgent) {
        if (result.generation != meshGeneration || !activeChunkKeys.contains(result.key)) {
            return;
        }
        if (result.revision != chunkRevisions.getOrDefault(result.key, 0)) {
            if (urgent) {
                scheduleUrgentChunkMesh(result.key);
            } else if (!urgentMeshBuildKeys.contains(result.key)) {
                queueChunkMesh(result.key);
            }
            return;
        }
        if (result.failure != null) {
            android.util.Log.e("KIX-Craft", "Chunk mesh build failed", result.failure);
            return;
        }

        float[] vertices = result.vertices;
        if (vertices == null) {
            return;
        }
        if (vertices.length == 0) {
            ChunkGpuMesh previous = gpuChunkMeshes.remove(result.key);
            if (previous != null) {
                int[] oldBuffer = {previous.vertexBuffer};
                GLES20.glDeleteBuffers(1, oldBuffer, 0);
            }
            committedChunkRevisions.put(result.key, result.revision);
            GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, 0);
            return;
        }
        if (vertices.length % FLOATS_PER_VERTEX != 0) {
            android.util.Log.e("KIX-Craft", "Rust returned a malformed chunk mesh");
            return;
        }

        int chunkX = (int) (result.key >> 32);
        int chunkZ = (int) result.key;
        int[] buffer = new int[1];
        GLES20.glGenBuffers(1, buffer, 0);
        GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, buffer[0]);
        FloatBuffer vertexBuffer = obtainChunkUploadBuffer(vertices.length);
        vertexBuffer.put(vertices).flip();
        GLES20.glBufferData(GLES20.GL_ARRAY_BUFFER, vertices.length * 4,
                vertexBuffer, GLES20.GL_STATIC_DRAW);

        ChunkGpuMesh previous = gpuChunkMeshes.put(result.key, new ChunkGpuMesh(
                buffer[0], vertices.length / FLOATS_PER_VERTEX, chunkX, chunkZ));
        if (previous != null) {
            int[] oldBuffer = {previous.vertexBuffer};
            GLES20.glDeleteBuffers(1, oldBuffer, 0);
        }
        committedChunkRevisions.put(result.key, result.revision);
        GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, 0);
    }

    private static long chunkKey(int x, int z) {
        return ((long) x << 32) ^ (z & 0xffffffffL);
    }

    private int loadAtlasTexture() {
        Bitmap bitmap = null;
        try (InputStream stream = context.getAssets().open("blocks.png")) {
            BitmapFactory.Options options = new BitmapFactory.Options();
            options.inScaled = false;
            options.inPreferredConfig = Bitmap.Config.ARGB_8888;
            bitmap = BitmapFactory.decodeStream(stream, null, options);
            if (bitmap == null || bitmap.getWidth() != 256 || bitmap.getHeight() != 256) {
                throw new IllegalStateException("blocks.png must be a 256x256 PNG");
            }

            int[] texture = new int[1];
            GLES20.glGenTextures(1, texture, 0);
            GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, texture[0]);
            GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D,
                    GLES20.GL_TEXTURE_MIN_FILTER, GLES20.GL_NEAREST);
            GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D,
                    GLES20.GL_TEXTURE_MAG_FILTER, GLES20.GL_NEAREST);
            GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D,
                    GLES20.GL_TEXTURE_WRAP_S, GLES20.GL_CLAMP_TO_EDGE);
            GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D,
                    GLES20.GL_TEXTURE_WRAP_T, GLES20.GL_CLAMP_TO_EDGE);
            GLUtils.texImage2D(GLES20.GL_TEXTURE_2D, 0, bitmap, 0);
            GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, 0);
            return texture[0];
        } catch (IOException exception) {
            throw new IllegalStateException("Could not read texture atlas", exception);
        } finally {
            if (bitmap != null) {
                bitmap.recycle();
            }
        }
    }

    private static float[][] extractFrustum(float[] matrix) {
        float[][] rows = new float[][] {
                {matrix[0], matrix[4], matrix[8], matrix[12]},
                {matrix[1], matrix[5], matrix[9], matrix[13]},
                {matrix[2], matrix[6], matrix[10], matrix[14]},
                {matrix[3], matrix[7], matrix[11], matrix[15]}
        };
        float[][] planes = new float[6][4];
        int[][] combinations = {
                {3, 0, 1}, {3, 0, -1},
                {3, 1, 1}, {3, 1, -1},
                {3, 2, 1}, {3, 2, -1}
        };

        for (int plane = 0; plane < combinations.length; plane++) {
            int[] combination = combinations[plane];
            float lengthSquared = 0.0f;
            for (int component = 0; component < 4; component++) {
                float value = rows[combination[0]][component]
                        + combination[2] * rows[combination[1]][component];
                planes[plane][component] = value;
                if (component < 3) {
                    lengthSquared += value * value;
                }
            }

            float length = (float) Math.sqrt(lengthSquared);
            if (length > 0.000001f) {
                for (int component = 0; component < 4; component++) {
                    planes[plane][component] /= length;
                }
            }
        }
        return planes;
    }

    private static boolean chunkIntersectsFrustum(float[][] planes, ChunkGpuMesh chunk) {
        float minX = chunk.chunkX * CHUNK_SIZE;
        float minY = 0.0f;
        float minZ = chunk.chunkZ * CHUNK_SIZE;
        float maxX = minX + CHUNK_SIZE;
        float maxY = 128.0f;
        float maxZ = minZ + CHUNK_SIZE;

        for (float[] plane : planes) {
            float positiveX = plane[0] >= 0.0f ? maxX : minX;
            float positiveY = plane[1] >= 0.0f ? maxY : minY;
            float positiveZ = plane[2] >= 0.0f ? maxZ : minZ;
            float distance = plane[0] * positiveX
                    + plane[1] * positiveY
                    + plane[2] * positiveZ
                    + plane[3];
            if (distance < 0.0f) {
                return false;
            }
        }
        return true;
    }

    private static int createProgram(String vertexSource, String fragmentSource) {
        int vertex = compileShader(GLES20.GL_VERTEX_SHADER, vertexSource);
        int fragment = compileShader(GLES20.GL_FRAGMENT_SHADER, fragmentSource);
        int linkedProgram = GLES20.glCreateProgram();
        GLES20.glAttachShader(linkedProgram, vertex);
        GLES20.glAttachShader(linkedProgram, fragment);
        GLES20.glLinkProgram(linkedProgram);
        int[] status = new int[1];
        GLES20.glGetProgramiv(linkedProgram, GLES20.GL_LINK_STATUS, status, 0);
        GLES20.glDeleteShader(vertex);
        GLES20.glDeleteShader(fragment);
        if (status[0] == 0) {
            String log = GLES20.glGetProgramInfoLog(linkedProgram);
            GLES20.glDeleteProgram(linkedProgram);
            throw new IllegalStateException("OpenGL program link failed: " + log);
        }
        return linkedProgram;
    }

    private static int compileShader(int type, String source) {
        int shader = GLES20.glCreateShader(type);
        GLES20.glShaderSource(shader, source);
        GLES20.glCompileShader(shader);
        int[] status = new int[1];
        GLES20.glGetShaderiv(shader, GLES20.GL_COMPILE_STATUS, status, 0);
        if (status[0] == 0) {
            String log = GLES20.glGetShaderInfoLog(shader);
            GLES20.glDeleteShader(shader);
            throw new IllegalStateException("OpenGL shader compile failed: " + log);
        }
        return shader;
    }

    private static float[] perspective(float aspect, float fov, float near, float far) {
        float focal = 1.0f / (float) Math.tan(fov * 0.5f);
        float range = near - far;
        return new float[] {
                focal / aspect, 0, 0, 0,
                0, focal, 0, 0,
                0, 0, (far + near) / range, -1,
                0, 0, (2 * far * near) / range, 0
        };
    }

    private static float[] lookAt(
            float eyeX, float eyeY, float eyeZ,
            float centerX, float centerY, float centerZ,
            float upX, float upY, float upZ) {
        float[] forward = normalize(centerX - eyeX, centerY - eyeY, centerZ - eyeZ);
        float[] side = normalize(
                forward[1] * upZ - forward[2] * upY,
                forward[2] * upX - forward[0] * upZ,
                forward[0] * upY - forward[1] * upX);
        float[] up = {
                side[1] * forward[2] - side[2] * forward[1],
                side[2] * forward[0] - side[0] * forward[2],
                side[0] * forward[1] - side[1] * forward[0]
        };

        return new float[] {
                side[0], up[0], -forward[0], 0,
                side[1], up[1], -forward[1], 0,
                side[2], up[2], -forward[2], 0,
                -(side[0] * eyeX + side[1] * eyeY + side[2] * eyeZ),
                -(up[0] * eyeX + up[1] * eyeY + up[2] * eyeZ),
                forward[0] * eyeX + forward[1] * eyeY + forward[2] * eyeZ,
                1
        };
    }

    private static float[] normalize(float x, float y, float z) {
        float length = (float) Math.sqrt(x * x + y * y + z * z);
        if (length < 0.000001f) {
            return new float[] {0, 0, -1};
        }
        return new float[] {x / length, y / length, z / length};
    }

    private static float[] multiply(float[] left, float[] right) {
        float[] result = new float[16];
        for (int column = 0; column < 4; column++) {
            for (int row = 0; row < 4; row++) {
                float value = 0;
                for (int index = 0; index < 4; index++) {
                    value += left[index * 4 + row] * right[column * 4 + index];
                }
                result[column * 4 + row] = value;
            }
        }
        return result;
    }

    private static float clamp(float value, float min, float max) {
        return Math.max(min, Math.min(max, value));
    }

    private static float[] identity() {
        return new float[] {
                1, 0, 0, 0,
                0, 1, 0, 0,
                0, 0, 1, 0,
                0, 0, 0, 1
        };
    }

    private static final class StreamBuildResult {
        final int[] positions;
        final RuntimeException failure;

        StreamBuildResult(int[] positions, RuntimeException failure) {
            this.positions = positions;
            this.failure = failure;
        }
    }

    private static final class MeshBuildResult {
        final long key;
        final int generation;
        final int revision;
        final float[] vertices;
        final RuntimeException failure;

        MeshBuildResult(
                long key, int generation, int revision, float[] vertices, RuntimeException failure) {
            this.key = key;
            this.generation = generation;
            this.revision = revision;
            this.vertices = vertices;
            this.failure = failure;
        }
    }

    private static final class ChunkGpuMesh {
        final int vertexBuffer;
        final int vertexCount;
        final int chunkX;
        final int chunkZ;

        ChunkGpuMesh(int vertexBuffer, int vertexCount, int chunkX, int chunkZ) {
            this.vertexBuffer = vertexBuffer;
            this.vertexCount = vertexCount;
            this.chunkX = chunkX;
            this.chunkZ = chunkZ;
        }
    }
}
