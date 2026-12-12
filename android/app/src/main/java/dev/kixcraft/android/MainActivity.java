package dev.kixcraft.android;

import android.app.Activity;
import android.graphics.Color;
import android.graphics.drawable.GradientDrawable;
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
    private TextView fpsView;

    private float joystickForward;
    private float joystickStrafe;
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
        overlay.setText("KIX CRAFT  |  ALPHA WORLD\nLeft: move  •  Right: jump / break / place  •  Drag: look  •  Pinch: zoom");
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

        fpsView = new TextView(this);
        fpsView.setText("FPS: --");
        fpsView.setTextColor(Color.WHITE);
        fpsView.setTextSize(13.0f);
        fpsView.setPadding(12, 8, 12, 8);
        fpsView.setBackgroundColor(0x990B1724);
        FrameLayout.LayoutParams fpsParams = new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.TOP | Gravity.END);
        fpsParams.setMargins(12, 16, 16, 12);
        root.addView(fpsView, fpsParams);
        renderer.setFpsView(fpsView);

        TextView crosshair = new TextView(this);
        crosshair.setText("+");
        crosshair.setTextColor(0xDDFFFFFF);
        crosshair.setTextSize(23.0f);
        crosshair.setShadowLayer(2.0f, 1.0f, 1.0f, Color.BLACK);
        FrameLayout.LayoutParams crosshairParams = new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.CENTER);
        root.addView(crosshair, crosshairParams);

        FrameLayout.LayoutParams movementParams = new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM | Gravity.START);
        movementParams.setMargins(dp(16), dp(12), dp(12), dp(18));
        root.addView(createMovementPad(), movementParams);

        LinearLayout rightControls = new LinearLayout(this);
        rightControls.setGravity(Gravity.CENTER_VERTICAL);
        rightControls.addView(createJumpButton());
        LinearLayout actions = new LinearLayout(this);
        actions.setOrientation(LinearLayout.VERTICAL);
        actions.setGravity(Gravity.CENTER);
        actions.addView(createActionButton("BREAK",
                () -> glSurfaceView.queueEvent(() -> renderer.breakTargetedBlock())));
        actions.addView(createActionButton("PLACE",
                () -> glSurfaceView.queueEvent(() -> renderer.placeTargetedBlock())));
        rightControls.addView(actions);

        FrameLayout.LayoutParams rightParams = new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM | Gravity.END);
        rightParams.setMargins(dp(12), dp(12), dp(16), dp(18));
        root.addView(rightControls, rightParams);

        setContentView(root);
    }

    private FrameLayout createMovementPad() {
        FrameLayout pad = new FrameLayout(this);
        GradientDrawable base = new GradientDrawable();
        base.setShape(GradientDrawable.OVAL);
        base.setColor(0x77304455);
        base.setStroke(dp(2), 0xAAE3F4FF);
        pad.setBackground(base);

        int size = dp(154);
        pad.setLayoutParams(new FrameLayout.LayoutParams(size, size));

        View knob = new View(this);
        GradientDrawable knobBackground = new GradientDrawable();
        knobBackground.setShape(GradientDrawable.OVAL);
        knobBackground.setColor(0xEE2E9BC4);
        knobBackground.setStroke(dp(2), 0xFFE4F8FF);
        knob.setBackground(knobBackground);
        FrameLayout.LayoutParams knobParams = new FrameLayout.LayoutParams(
                dp(58), dp(58), Gravity.CENTER);
        pad.addView(knob, knobParams);

        final int[] activePointerId = {-1};
        pad.setOnTouchListener((view, event) -> {
            int action = event.getActionMasked();
            int actionIndex = event.getActionIndex();

            if (action == MotionEvent.ACTION_DOWN) {
                activePointerId[0] = event.getPointerId(0);
                updateJoystick(pad, knob, event, 0);
            } else if (action == MotionEvent.ACTION_MOVE && activePointerId[0] != -1) {
                int pointerIndex = event.findPointerIndex(activePointerId[0]);
                if (pointerIndex >= 0) {
                    updateJoystick(pad, knob, event, pointerIndex);
                }
            } else if (action == MotionEvent.ACTION_POINTER_UP
                    && event.getPointerId(actionIndex) == activePointerId[0]) {
                resetJoystick(knob);
                activePointerId[0] = -1;
            } else if (action == MotionEvent.ACTION_UP
                    || action == MotionEvent.ACTION_CANCEL) {
                resetJoystick(knob);
                activePointerId[0] = -1;
            }
            return true;
        });
        return pad;
    }

    private void updateJoystick(
            FrameLayout pad, View knob, MotionEvent event, int pointerIndex) {
        float centerX = pad.getWidth() * 0.5f;
        float centerY = pad.getHeight() * 0.5f;
        float radius = Math.max(dp(1), (Math.min(pad.getWidth(), pad.getHeight()) - dp(58)) * 0.5f);
        float dx = event.getX(pointerIndex) - centerX;
        float dy = event.getY(pointerIndex) - centerY;
        float length = (float) Math.sqrt(dx * dx + dy * dy);
        if (length > radius) {
            float scale = radius / length;
            dx *= scale;
            dy *= scale;
        }

        knob.setTranslationX(dx);
        knob.setTranslationY(dy);
        joystickStrafe = Math.max(-1.0f, Math.min(1.0f, dx / radius));
        joystickForward = Math.max(-1.0f, Math.min(1.0f, -dy / radius));
        publishMovement();
    }

    private void resetJoystick(View knob) {
        knob.setTranslationX(0.0f);
        knob.setTranslationY(0.0f);
        joystickForward = 0.0f;
        joystickStrafe = 0.0f;
        publishMovement();
    }

    private Button createJumpButton() {
        Button button = new Button(this);
        button.setText("JUMP");
        button.setAllCaps(false);
        button.setTextSize(14.0f);
        button.setMinWidth(dp(88));
        button.setMinimumWidth(dp(88));
        button.setMinHeight(dp(64));
        button.setMinimumHeight(dp(64));
        button.setTextColor(Color.WHITE);
        button.setBackground(roundedBackground(0xDD176B8A, 0xCCBDEBFA));
        button.setPadding(dp(10), dp(6), dp(10), dp(6));
        final int[] activePointerId = {-1};
        button.setOnTouchListener((view, event) -> {
            int action = event.getActionMasked();
            int actionIndex = event.getActionIndex();
            if (action == MotionEvent.ACTION_DOWN) {
                activePointerId[0] = event.getPointerId(0);
                jumpHeld = true;
                publishMovement();
            } else if (action == MotionEvent.ACTION_POINTER_DOWN
                    && activePointerId[0] == -1) {
                activePointerId[0] = event.getPointerId(actionIndex);
                jumpHeld = true;
                publishMovement();
            } else if (action == MotionEvent.ACTION_POINTER_UP
                    && event.getPointerId(actionIndex) == activePointerId[0]) {
                int replacement = actionIndex == 0 ? 1 : 0;
                if (replacement < event.getPointerCount()) {
                    activePointerId[0] = event.getPointerId(replacement);
                } else {
                    activePointerId[0] = -1;
                    jumpHeld = false;
                }
                publishMovement();
            } else if (action == MotionEvent.ACTION_UP
                    || action == MotionEvent.ACTION_CANCEL) {
                activePointerId[0] = -1;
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
        button.setTextSize(19.0f);
        button.setMinWidth(dp(64));
        button.setMinimumWidth(dp(64));
        button.setMinHeight(dp(54));
        button.setMinimumHeight(dp(54));
        button.setTextColor(Color.WHITE);
        button.setBackground(roundedBackground(0xCC263C4D, 0x99C5D5E0));
        button.setPadding(dp(5), 0, dp(5), 0);
        final int[] activePointerId = {-1};
        button.setOnTouchListener((view, event) -> {
            int action = event.getActionMasked();
            int actionIndex = event.getActionIndex();
            if (action == MotionEvent.ACTION_DOWN) {
                activePointerId[0] = event.getPointerId(0);
                view.setAlpha(0.68f);
                view.setScaleX(0.96f);
                view.setScaleY(0.96f);
                onDown.run();
                publishMovement();
            } else if (action == MotionEvent.ACTION_POINTER_DOWN
                    && activePointerId[0] == -1) {
                activePointerId[0] = event.getPointerId(actionIndex);
                view.setAlpha(0.68f);
                view.setScaleX(0.96f);
                view.setScaleY(0.96f);
                onDown.run();
                publishMovement();
            } else if (action == MotionEvent.ACTION_POINTER_UP
                    && event.getPointerId(actionIndex) == activePointerId[0]) {
                int replacement = actionIndex == 0 ? 1 : 0;
                if (replacement < event.getPointerCount()) {
                    activePointerId[0] = event.getPointerId(replacement);
                } else {
                    activePointerId[0] = -1;
                    view.setAlpha(1.0f);
                    view.setScaleX(1.0f);
                    view.setScaleY(1.0f);
                    onUp.run();
                }
                publishMovement();
            } else if (action == MotionEvent.ACTION_UP
                    || action == MotionEvent.ACTION_CANCEL) {
                activePointerId[0] = -1;
                view.setAlpha(1.0f);
                view.setScaleX(1.0f);
                view.setScaleY(1.0f);
                onUp.run();
                publishMovement();
            }
            return true;
        });
        return button;
    }

    private Button createActionButton(String label, Runnable action) {
        Button button = new Button(this);
        button.setText(label);
        button.setAllCaps(false);
        button.setTextSize(12.0f);
        button.setMinWidth(dp(78));
        button.setMinimumWidth(dp(78));
        button.setMinHeight(dp(54));
        button.setMinimumHeight(dp(54));
        button.setTextColor(Color.WHITE);
        button.setBackground(roundedBackground(0xCC344B5C, 0x99C5D5E0));
        button.setPadding(dp(8), dp(4), dp(8), dp(4));
        button.setOnClickListener(view -> {
            view.setAlpha(0.78f);
            view.postDelayed(() -> view.setAlpha(1.0f), 100);
            action.run();
        });
        return button;
    }

    private int dp(float value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }

    private GradientDrawable roundedBackground(int fillColor, int strokeColor) {
        GradientDrawable drawable = new GradientDrawable();
        drawable.setColor(fillColor);
        drawable.setCornerRadius(dp(12));
        drawable.setStroke(dp(1), strokeColor);
        return drawable;
    }

    private void publishMovement() {
        final float forward = joystickForward;
        final float strafe = joystickStrafe;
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
            joystickForward = 0.0f;
            joystickStrafe = 0.0f;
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
