package dev.kixcraft.android;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Rect;
import android.graphics.RectF;
import android.view.View;

import java.io.IOException;
import java.io.InputStream;

/** A compact front-facing Alpha player preview painted from the classic 64x32 skin. */
final class PlayerPreviewView extends View {
    private final Bitmap skin;
    private final Paint paint = new Paint();
    private final Rect source = new Rect();
    private final RectF destination = new RectF();

    PlayerPreviewView(Context context) {
        super(context);
        paint.setFilterBitmap(false);
        paint.setAntiAlias(false);
        try (InputStream stream = context.getAssets().open("char.png")) {
            BitmapFactory.Options options = new BitmapFactory.Options();
            options.inScaled = false;
            options.inPreferredConfig = Bitmap.Config.ARGB_8888;
            skin = BitmapFactory.decodeStream(stream, null, options);
            if (skin == null || skin.getWidth() != 64 || skin.getHeight() != 32) {
                throw new IllegalStateException("Classic player skin must be 64x32");
            }
        } catch (IOException exception) {
            throw new IllegalStateException("Could not load player preview skin", exception);
        }
        setLayerType(View.LAYER_TYPE_SOFTWARE, null);
        setContentDescription("Player character preview");
    }

    @Override
    protected void onDraw(Canvas canvas) {
        super.onDraw(canvas);
        float scale = Math.min(getWidth() / 64.0f, getHeight() / 76.0f);
        float left = (getWidth() - 64.0f * scale) * 0.5f;
        float top = (getHeight() - 76.0f * scale) * 0.5f;
        float pixel = scale;

        // Simple shaded side faces make the skin read as a small blocky 3D avatar.
        paint.setColor(0xFFB4B4B4);
        canvas.drawRect(left + 17 * pixel, top + 3 * pixel,
                left + 43 * pixel, top + 27 * pixel, paint);
        canvas.drawRect(left + 18 * pixel, top + 27 * pixel,
                left + 46 * pixel, top + 65 * pixel, paint);
        paint.setColor(0xFFFFFFFF);

        // Head front and narrow side strips.
        drawSkin(canvas, 8, 8, 8, 8,
                left + 20 * pixel, top + 2 * pixel, 24 * pixel, 24 * pixel);
        drawSkin(canvas, 0, 8, 8, 8,
                left + 16 * pixel, top + 2 * pixel, 4 * pixel, 24 * pixel);
        drawSkin(canvas, 16, 8, 8, 8,
                left + 44 * pixel, top + 2 * pixel, 4 * pixel, 24 * pixel);

        // Torso.
        drawSkin(canvas, 20, 20, 8, 12,
                left + 20 * pixel, top + 28 * pixel, 24 * pixel, 36 * pixel);

        // Arms.
        drawSkin(canvas, 44, 20, 4, 12,
                left + 8 * pixel, top + 28 * pixel, 12 * pixel, 36 * pixel);
        drawSkin(canvas, 44, 20, 4, 12,
                left + 44 * pixel, top + 28 * pixel, 12 * pixel, 36 * pixel);

        // Legs.
        drawSkin(canvas, 4, 20, 4, 12,
                left + 20 * pixel, top + 64 * pixel, 12 * pixel, 12 * pixel);
        drawSkin(canvas, 4, 20, 4, 12,
                left + 32 * pixel, top + 64 * pixel, 12 * pixel, 12 * pixel);
    }

    private void drawSkin(Canvas canvas, int sourceX, int sourceY,
            int sourceWidth, int sourceHeight, float x, float y,
            float width, float height) {
        source.set(sourceX, sourceY, sourceX + sourceWidth, sourceY + sourceHeight);
        destination.set(x, y, x + width, y + height);
        canvas.drawBitmap(skin, source, destination, paint);
    }
}
