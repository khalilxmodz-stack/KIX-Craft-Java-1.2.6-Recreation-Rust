package dev.kixcraft.android;

import android.app.Activity;
import android.graphics.Color;
import android.opengl.GLSurfaceView;
import android.os.Bundle;
import android.view.GestureDetector;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.ScaleGestureDetector;
import android.view.View;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.io.File;

public final class MainActivity extends Activity {
    private GLSurfaceView glSurfaceView;
    private KixGlRenderer renderer;
    private float previousTouchX;
    private float previousTouchY;
    private ScaleGestureDetector scaleGestureDetector;
    private GestureDetector gestureDetector;

    private boolean forwardHeld;
    private boolean backwardHeld;
    private boolean leftHeld;
    private boolean rightHeld;
    private boolean jumpHeld;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);

        getWindow().getDecorView().setSystemUiVisibility(
                View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                        | View.SYSTEM_UI_FLAG_FULLSCREEN
                        | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                        | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                        | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                        | View.SYSTEM_UI_FLAG_LAYOUT_STABLE);

        FrameLayout root = new FrameLayout(this);
        glSurfaceView = new GLSurfaceView(this);
        glSurfaceView.setEGLContextClientVersion(2);
        glSurfaceView.setPreserveEGLContextOnPause(true);
        String savePath = new File(getFilesDir(), "worlds/AlphaWorld").getAbsolutePath();
        renderer = new KixGlRenderer(this, savePath);
        glSurfaceView.setRenderer(renderer);
        glSurfaceView.setRenderMode(GLSurfaceView.RENDERMODE_CONTINUOUSLY);

        scaleGestureDetector = new ScaleGestureDetector(this,
                new ScaleGestureDetector.SimpleOnScaleGestureListener() {
                    @Override
                    public boolean onScale(ScaleGestureDetector detector) {
                        final float factor = detector.getScaleFactor();
                        glSurfaceView.queueEvent(() -> renderer.onZoom(factor));
                        return true;
                    }
                });
        gestureDetector = new GestureDetector(this,
                new GestureDetector.SimpleOnGestureListener() {
                    @Override
                    public boolean onDown(MotionEvent event) {
                        return true;
                    }

                    @Override
                    public boolean onDoubleTap(MotionEvent event) {
                        glSurfaceView.queueEvent(renderer::resetCamera);
                        return true;
                    }
                });
        glSurfaceView.setOnTouchListener(this::handleTouch);
        root.addView(glSurfaceView, new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT));

        TextView overlay = new TextView(this);
        overlay.setText("KIX CRAFT  |  RUST WORLD + LEGACY SAVE\nHold arrows: move  •  Jump: jump  •  Drag: look  •  Pinch: camera");
        overlay.setTextColor(Color.WHITE);
        overlay.setTextSize(12.0f);
        overlay.setPadding(14, 10, 14, 10);
        overlay.setBackgroundColor(0x990B1724);
        FrameLayout.LayoutParams overlayParams = new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.TOP | Gravity.START);
        overlayParams.setMargins(16, 16, 16, 16);
        root.addView(overlay, overlayParams);

        LinearLayout controls = new LinearLayout(this);
        controls.setGravity(Gravity.CENTER_VERTICAL);
        controls.addView(createMovementPad());
        controls.addView(createJumpButton());
        FrameLayout.LayoutParams controlsParams = new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM | Gravity.END);
        controlsParams.setMargins(12, 12, 14, 18);
        root.addView(controls, controlsParams);

        setContentView(root);
    }

    private LinearLayout createMovementPad() {
        LinearLayout pad = new LinearLayout(this);
        pad.setOrientation(LinearLayout.VERTICAL);
        pad.setGravity(Gravity.CENTER);
        pad.setBackgroundColor(0x660B1724);
        pad.setPadding(5, 5, 5, 5);

        LinearLayout middle = new LinearLayout(this);
        middle.setOrientation(LinearLayout.HORIZONTAL);
        middle.addView(createHoldButton("←", () -> leftHeld = true, () -> leftHeld = false));
        middle.addView(createHoldButton("→", () -> rightHeld = true, () -> rightHeld = false));

        pad.addView(createHoldButton("↑", () -> forwardHeld = true, () -> forwardHeld = false));
        pad.addView(middle);
        pad.addView(createHoldButton("↓", () -> backwardHeld = true, () -> backwardHeld = false));
        return pad;
    }

    private Button createJumpButton() {
        Button button = new Button(this);
        button.setText("JUMP");
        button.setAllCaps(false);
        button.setTextSize(14.0f);
        button.setMinWidth(70);
        button.setMinimumWidth(70);
        button.setMinHeight(54);
        button.setMinimumHeight(54);
        button.setOnTouchListener((view, event) -> {
            if (event.getActionMasked() == MotionEvent.ACTION_DOWN) {
                jumpHeld = true;
                publishMovement();
            } else if (event.getActionMasked() == MotionEvent.ACTION_UP
                    || event.getActionMasked() == MotionEvent.ACTION_CANCEL) {
                jumpHeld = false;
                publishMovement();
            }
            return true;
        });
        return button;
    }

    private Button createHoldButton(String label, Runnable onDown, Runnable onUp) {
        Button button = new Button(this);
        button.setText(label);
        button.setAllCaps(false);
        button.setTextSize(16.0f);
        button.setMinWidth(48);
        button.setMinimumWidth(48);
        button.setMinHeight(42);
        button.setMinimumHeight(42);
        button.setPadding(4, 0, 4, 0);
        button.setOnTouchListener((view, event) -> {
            if (event.getActionMasked() == MotionEvent.ACTION_DOWN) {
                onDown.run();
                publishMovement();
                return true;
            }
            if (event.getActionMasked() == MotionEvent.ACTION_UP
                    || event.getActionMasked() == MotionEvent.ACTION_CANCEL) {
                onUp.run();
                publishMovement();
                return true;
            }
            return true;
        });
        return button;
    }

    private void publishMovement() {
        float forward = (forwardHeld ? 1.0f : 0.0f) - (backwardHeld ? 1.0f : 0.0f);
        float strafe = (rightHeld ? 1.0f : 0.0f) - (leftHeld ? 1.0f : 0.0f);
        final boolean jump = jumpHeld;
        if (glSurfaceView != null && renderer != null) {
            glSurfaceView.queueEvent(() -> renderer.setMovementInput(forward, strafe, jump));
        }
    }

    private boolean handleTouch(View view, MotionEvent event) {
        scaleGestureDetector.onTouchEvent(event);
        gestureDetector.onTouchEvent(event);

        switch (event.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                previousTouchX = event.getX();
                previousTouchY = event.getY();
                return true;
            case MotionEvent.ACTION_POINTER_UP:
                int remainingIndex = event.getActionIndex() == 0 ? 1 : 0;
                previousTouchX = event.getX(remainingIndex);
                previousTouchY = event.getY(remainingIndex);
                return true;
            case MotionEvent.ACTION_MOVE:
                if (event.getPointerCount() == 1 && !scaleGestureDetector.isInProgress()) {
                    float x = event.getX();
                    float y = event.getY();
                    final float deltaX = x - previousTouchX;
                    final float deltaY = y - previousTouchY;
                    glSurfaceView.queueEvent(() -> renderer.onDrag(deltaX, deltaY));
                    previousTouchX = x;
                    previousTouchY = y;
                }
                return true;
            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_CANCEL:
                return true;
            default:
                return true;
        }
    }

    @Override
    protected void onPause() {
        if (glSurfaceView != null) {
            forwardHeld = false;
            backwardHeld = false;
            leftHeld = false;
            rightHeld = false;
            jumpHeld = false;
            publishMovement();
            NativeWorld.nativeSaveWorld();
            glSurfaceView.onPause();
        }
        super.onPause();
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (glSurfaceView != null) {
            glSurfaceView.onResume();
        }
    }
}
