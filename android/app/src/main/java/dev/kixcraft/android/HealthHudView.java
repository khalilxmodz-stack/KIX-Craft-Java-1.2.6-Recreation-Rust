package dev.kixcraft.android;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Rect;
import android.view.View;

import java.io.IOException;
import java.io.InputStream;

/** Pixel-accurate Alpha heart HUD using the original gui/icons.png sprites. */
final class HealthHudView extends View {
    private final Bitmap icons;
    private final Paint paint = new Paint();
    private final Rect source = new Rect();
    private final Rect destination = new Rect();
    private float health = 20.0f;

    HealthHudView(Context context) {
        super(context);
        paint.setFilterBitmap(false);
        paint.setAntiAlias(false);
        try (InputStream stream = context.getAssets().open("icons.png")) {
            BitmapFactory.Options options = new BitmapFactory.Options();
            options.inScaled = false;
            options.inPreferredConfig = Bitmap.Config.ARGB_8888;
            icons = BitmapFactory.decodeStream(stream, null, options);
            if (icons == null || icons.getWidth() != 256 || icons.getHeight() != 256) {
                throw new IllegalStateException("Alpha icons.png must be 256x256");
            }
        } catch (IOException exception) {
            throw new IllegalStateException("Could not load Alpha heart sprites", exception);
        }
        setLayerType(View.LAYER_TYPE_SOFTWARE, null);
        setContentDescription("Player health");
    }

    void setHealth(float value) {
        float next = Math.max(0.0f, Math.min(20.0f, value));
        if (Math.abs(next - health) > 0.01f) {
            health = next;
            invalidate();
        }
    }

    float getHealth() {
        return health;
    }

    @Override
    protected void onDraw(Canvas canvas) {
        super.onDraw(canvas);
        float density = getResources().getDisplayMetrics().density;
        int heartSize = Math.max(9, Math.round(9.0f * density));
        int gap = Math.max(1, Math.round(1.0f * density));
        int width = heartSize * 10 + gap * 9;
        int startX = Math.max(0, (getWidth() - width) / 2);
        int top = Math.max(0, (getHeight() - heartSize) / 2);
        int fullHearts = (int) Math.floor(health / 2.0f);
        boolean halfHeart = health - fullHearts * 2.0f >= 1.0f;

        for (int index = 0; index < 10; index++) {
            int x = startX + index * (heartSize + gap);
            drawSprite(canvas, 16, 0, x, top, heartSize);
            if (index < fullHearts) {
                drawSprite(canvas, 52, 0, x, top, heartSize);
            } else if (index == fullHearts && halfHeart) {
                drawSprite(canvas, 61, 0, x, top, heartSize);
            }
        }
    }

    private void drawSprite(Canvas canvas, int sourceX, int sourceY,
            int x, int y, int size) {
        source.set(sourceX, sourceY, sourceX + 9, sourceY + 9);
        destination.set(x, y, x + size, y + size);
        canvas.drawBitmap(icons, source, destination, paint);
    }
}
