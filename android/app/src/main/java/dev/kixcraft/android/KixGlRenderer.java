package dev.kixcraft.android;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.opengl.GLES20;
import android.opengl.GLSurfaceView;
import android.opengl.GLUtils;

import java.io.IOException;
import java.io.InputStream;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.FloatBuffer;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;

import javax.microedition.khronos.egl.EGLConfig;
import javax.microedition.khronos.opengles.GL10;

final class KixGlRenderer implements GLSurfaceView.Renderer {
    private static final int CHUNK_SIZE = 16;
    private static final int CHUNK_RADIUS = 2;
    private static final int FLOATS_PER_VERTEX = 6;
    private static final int STRIDE_BYTES = FLOATS_PER_VERTEX * 4;
    private static final long WORLD_SEED = 0x4B49584352414654L;

    private static final String VERTEX_SHADER =
            "attribute vec3 aPosition;\n"
                    + "attribute vec2 aUv;\n"
                    + "attribute float aShade;\n"
                    + "uniform mat4 uMvp;\n"
                    + "varying vec2 vUv;\n"
                    + "varying float vShade;\n"
                    + "void main() {\n"
                    + "  gl_Position = uMvp * vec4(aPosition, 1.0);\n"
                    + "  vUv = aUv;\n"
                    + "  vShade = aShade;\n"
                    + "}\n";

    private static final String FRAGMENT_SHADER =
            "precision mediump float;\n"
                    + "uniform sampler2D uTexture;\n"
                    + "varying vec2 vUv;\n"
                    + "varying float vShade;\n"
                    + "void main() {\n"
                    + "  vec4 texel = texture2D(uTexture, vUv);\n"
                    + "  gl_FragColor = vec4(texel.rgb * vShade, texel.a);\n"
                    + "}\n";

    private final Context context;
    private final Map<Long, ChunkGpuMesh> gpuChunkMeshes = new HashMap<>();

    private int program;
    private int textureId;
    private int positionLocation;
    private int uvLocation;
    private int shadeLocation;
    private int mvpLocation;
    private int samplerLocation;
    private float[] projection = identity();
    private float yaw = 0.62f;
    private float pitch = 0.48f;
    private float cameraDistance = 128.0f;
    private float targetX = 8.0f;
    private float targetY = 38.0f;
    private float targetZ = 8.0f;
    private boolean worldReady;

    KixGlRenderer(Context context) {
        this.context = context.getApplicationContext();
    }

    void onDrag(float deltaX, float deltaY) {
        yaw += deltaX * 0.006f;
        pitch = clamp(pitch - deltaY * 0.005f, 0.08f, 1.28f);
    }

    void onZoom(float scaleFactor) {
        if (!Float.isNaN(scaleFactor)
                && !Float.isInfinite(scaleFactor)
                && scaleFactor > 0.0f) {
            cameraDistance = clamp(cameraDistance / scaleFactor, 38.0f, 240.0f);
        }
    }

    void resetCamera() {
        yaw = 0.62f;
        pitch = 0.48f;
        cameraDistance = 128.0f;
        targetX = 8.0f;
        targetY = 38.0f;
        targetZ = 8.0f;
    }

    void moveFocus(int deltaChunkX, int deltaChunkZ) {
        int[] positions = NativeWorld.nativeMoveCenter(deltaChunkX, deltaChunkZ);
        if (positions == null) {
            return;
        }
        targetX += deltaChunkX * CHUNK_SIZE;
        targetZ += deltaChunkZ * CHUNK_SIZE;
        refreshChunkMeshes(positions);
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
        mvpLocation = GLES20.glGetUniformLocation(program, "uMvp");
        samplerLocation = GLES20.glGetUniformLocation(program, "uTexture");

        textureId = loadAtlasTexture();
        gpuChunkMeshes.clear();

        if (!worldReady) {
            worldReady = NativeWorld.nativeCreateWorld(WORLD_SEED, CHUNK_RADIUS);
        }
        if (!worldReady) {
            throw new IllegalStateException("Rust world initialization failed");
        }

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
        projection = perspective((float) safeWidth / (float) safeHeight,
                (float) Math.toRadians(62.0), 0.1f, 420.0f);
    }

    @Override
    public void onDrawFrame(GL10 unused) {
        GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT | GLES20.GL_DEPTH_BUFFER_BIT);

        float horizontal = cameraDistance * (float) Math.cos(pitch);
        float eyeX = targetX + (float) Math.sin(yaw) * horizontal;
        float eyeY = targetY + cameraDistance * (float) Math.sin(pitch);
        float eyeZ = targetZ + (float) Math.cos(yaw) * horizontal;
        float[] view = lookAt(
                eyeX, eyeY, eyeZ,
                targetX, targetY, targetZ,
                0.0f, 1.0f, 0.0f);
        float[] mvp = multiply(projection, view);
        float[][] frustumPlanes = extractFrustum(mvp);

        GLES20.glUseProgram(program);
        GLES20.glUniformMatrix4fv(mvpLocation, 1, false, mvp, 0);
        GLES20.glActiveTexture(GLES20.GL_TEXTURE0);
        GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, textureId);
        GLES20.glUniform1i(samplerLocation, 0);

        for (ChunkGpuMesh chunk : gpuChunkMeshes.values()) {
            if (!chunkIntersectsFrustum(frustumPlanes, chunk)) {
                continue;
            }
            GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, chunk.vertexBuffer);
            GLES20.glEnableVertexAttribArray(positionLocation);
            GLES20.glEnableVertexAttribArray(uvLocation);
            GLES20.glEnableVertexAttribArray(shadeLocation);
            GLES20.glVertexAttribPointer(positionLocation, 3, GLES20.GL_FLOAT,
                    false, STRIDE_BYTES, 0);
            GLES20.glVertexAttribPointer(uvLocation, 2, GLES20.GL_FLOAT,
                    false, STRIDE_BYTES, 3 * 4);
            GLES20.glVertexAttribPointer(shadeLocation, 1, GLES20.GL_FLOAT,
                    false, STRIDE_BYTES, 5 * 4);
            GLES20.glDrawArrays(GLES20.GL_TRIANGLES, 0, chunk.vertexCount);
        }

        GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, 0);
    }

    private void refreshChunkMeshes(int[] positions) {
        if (positions.length % 2 != 0) {
            throw new IllegalStateException("Rust returned an invalid chunk coordinate array");
        }

        Set<Long> expected = new HashSet<>();
        for (int index = 0; index < positions.length; index += 2) {
            expected.add(chunkKey(positions[index], positions[index + 1]));
        }

        Set<Long> stale = new HashSet<>(gpuChunkMeshes.keySet());
        stale.removeAll(expected);
        for (Long key : stale) {
            ChunkGpuMesh old = gpuChunkMeshes.remove(key);
            int[] buffer = {old.vertexBuffer};
            GLES20.glDeleteBuffers(1, buffer, 0);
        }

        for (int index = 0; index < positions.length; index += 2) {
            int chunkX = positions[index];
            int chunkZ = positions[index + 1];
            long key = chunkKey(chunkX, chunkZ);
            if (gpuChunkMeshes.containsKey(key)) {
                continue;
            }

            float[] vertices = NativeWorld.nativeBuildChunkMesh(chunkX, chunkZ);
            if (vertices == null || vertices.length == 0) {
                continue;
            }
            if (vertices.length % FLOATS_PER_VERTEX != 0) {
                throw new IllegalStateException("Rust returned a malformed chunk mesh");
            }

            int[] buffer = new int[1];
            GLES20.glGenBuffers(1, buffer, 0);
            GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, buffer[0]);
            FloatBuffer vertexBuffer = ByteBuffer
                    .allocateDirect(vertices.length * 4)
                    .order(ByteOrder.nativeOrder())
                    .asFloatBuffer();
            vertexBuffer.put(vertices).position(0);
            GLES20.glBufferData(GLES20.GL_ARRAY_BUFFER, vertices.length * 4,
                    vertexBuffer, GLES20.GL_STATIC_DRAW);

            gpuChunkMeshes.put(key, new ChunkGpuMesh(
                    buffer[0], vertices.length / FLOATS_PER_VERTEX, chunkX, chunkZ));
        }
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
