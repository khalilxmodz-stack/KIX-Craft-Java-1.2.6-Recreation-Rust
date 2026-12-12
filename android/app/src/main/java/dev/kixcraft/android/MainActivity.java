package dev.kixcraft.android;

import android.app.Activity;
import android.graphics.Color;
import android.graphics.drawable.GradientDrawable;
import android.opengl.GLSurfaceView;
import android.media.AudioManager;
import android.media.ToneGenerator;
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
import android.widget.Toast;
import android.widget.SeekBar;

import java.io.File;

public final class MainActivity extends Activity {
    private GLSurfaceView glSurfaceView;
    private KixGlRenderer renderer;
    private float previousTouchX;
    private float previousTouchY;
    private ScaleGestureDetector scaleGestureDetector;
    private GestureDetector gestureDetector;
    private TextView fpsView;
    private BlockInventory inventory;
    private HealthHudView healthHudView;
    private ToneGenerator uiTone;
    private int volumePercent = 70;
    private int renderDistanceRadius = 2;
    private float lookSensitivity = 1.0f;
    private int sensitivityPercent = 100;
    private boolean gameActive;
    private boolean settingsOpen;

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

        android.content.SharedPreferences options =
                getSharedPreferences("rmc_options", MODE_PRIVATE);
        volumePercent = options.getInt("volume", 70);
        renderDistanceRadius = options.getInt("render_distance", 2);
        lookSensitivity = options.getInt("look_sensitivity", 100) / 100.0f;
        sensitivityPercent = Math.round(lookSensitivity * 100.0f);
        uiTone = new ToneGenerator(AudioManager.STREAM_MUSIC, volumePercent);
        showMainMenu();
    }

    private void startGame() {
        settingsOpen = false;
        gameActive = true;
        FrameLayout root = new FrameLayout(this);
        glSurfaceView = new GLSurfaceView(this);
        glSurfaceView.setEGLContextClientVersion(2);
        glSurfaceView.setPreserveEGLContextOnPause(true);
        String savePath = new File(getFilesDir(), "worlds/AlphaWorld").getAbsolutePath();
        renderer = new KixGlRenderer(this, savePath, renderDistanceRadius, lookSensitivity);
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
        overlay.setText("RMC  |  ALPHA WORLD\nLeft: move  •  Right: jump / break / place  •  Drag: look  •  Pinch: zoom");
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

        healthHudView = new HealthHudView(this);
        FrameLayout.LayoutParams healthParams = new FrameLayout.LayoutParams(
                dp(190), dp(22), Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL);
        healthParams.setMargins(dp(4), dp(4), dp(4), dp(66));
        root.addView(healthHudView, healthParams);
        renderer.setHealthHudView(healthHudView);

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
        actions.addView(createActionButton("OPEN", this::openTargetedChest));
        actions.addView(createActionButton("BREAK",
                () -> glSurfaceView.queueEvent(() -> renderer.breakTargetedBlock())));
        actions.addView(createActionButton("PLACE", this::placeSelectedBlock));
        actions.addView(createActionButton("DROP", this::dropSelectedBlock));
        rightControls.addView(actions);

        inventory = new BlockInventory(this, root,
                (blockId, tile) -> glSurfaceView.queueEvent(
                        () -> renderer.setSelectedBlock(blockId, tile)));
        renderer.setItemPickupListener((entityId, blockId, tile) -> runOnUiThread(() -> {
            boolean accepted = inventory != null && inventory.addItem(blockId, tile, 1);
            glSurfaceView.queueEvent(() -> renderer.confirmDroppedItemPickup(entityId, accepted));
        }));

        FrameLayout.LayoutParams rightParams = new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM | Gravity.END);
        rightParams.setMargins(dp(12), dp(12), dp(16), dp(18));
        root.addView(rightControls, rightParams);

        setContentView(root);

    }

    private void showMainMenu() {
        settingsOpen = false;
        LinearLayout page = new LinearLayout(this);
        page.setOrientation(LinearLayout.VERTICAL);
        page.setGravity(Gravity.CENTER);
        page.setPadding(dp(28), dp(28), dp(28), dp(28));
        page.setBackgroundColor(0xFF172638);

        TextView title = new TextView(this);
        title.setText("RMC");
        title.setTextColor(Color.WHITE);
        title.setTextSize(52.0f);
        title.setGravity(Gravity.CENTER);
        title.setLetterSpacing(0.10f);
        page.addView(title, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, dp(82)));

        TextView subtitle = new TextView(this);
        subtitle.setText("ALPHA WORLD  •  JAVA 1.2.6");
        subtitle.setTextColor(0xFFB7D5E8);
        subtitle.setTextSize(14.0f);
        subtitle.setGravity(Gravity.CENTER);
        LinearLayout.LayoutParams subtitleParams = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, dp(42));
        subtitleParams.bottomMargin = dp(34);
        page.addView(subtitle, subtitleParams);

        page.addView(createMenuButton("SINGLEPLAYER  •  ENTER WORLD", () -> {
            playUiSound();
            startGame();
        }));
        page.addView(createMenuButton("SETTINGS", () -> {
            playUiSound();
            showSettings();
        }));
        page.addView(createMenuButton("QUIT", () -> {
            playUiSound();
            finish();
        }));
        setContentView(page);
    }

    private void showSettings() {
        settingsOpen = true;
        LinearLayout page = new LinearLayout(this);
        page.setOrientation(LinearLayout.VERTICAL);
        page.setGravity(Gravity.CENTER_HORIZONTAL);
        page.setPadding(dp(24), dp(18), dp(24), dp(18));
        page.setBackgroundColor(0xFF172638);

        TextView title = new TextView(this);
        title.setText("RMC SETTINGS");
        title.setTextColor(Color.WHITE);
        title.setTextSize(28.0f);
        title.setGravity(Gravity.CENTER);
        page.addView(title, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, dp(58)));

        TextView volumeLabel = createOptionLabel("Volume: " + volumePercent + "%");
        page.addView(volumeLabel);
        SeekBar volumeBar = new SeekBar(this);
        volumeBar.setMax(100);
        volumeBar.setProgress(volumePercent);
        page.addView(volumeBar, optionBarParams());
        volumeBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override public void onProgressChanged(SeekBar bar, int value, boolean fromUser) {
                volumePercent = value;
                volumeLabel.setText("Volume: " + value + "%");
                if (fromUser) playUiSound();
            }
            @Override public void onStartTrackingTouch(SeekBar bar) { }
            @Override public void onStopTrackingTouch(SeekBar bar) {
                refreshUiTone();
                saveOptions();
            }
        });

        TextView sensitivityLabel = createOptionLabel(
                "Look sensitivity: " + sensitivityPercent + "%");
        page.addView(sensitivityLabel);
        SeekBar sensitivityBar = new SeekBar(this);
        sensitivityBar.setMax(175);
        sensitivityBar.setProgress(Math.max(0, Math.min(175, sensitivityPercent - 25)));
        page.addView(sensitivityBar, optionBarParams());
        sensitivityBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override public void onProgressChanged(SeekBar bar, int value, boolean fromUser) {
                sensitivityPercent = value + 25;
                lookSensitivity = sensitivityPercent / 100.0f;
                sensitivityLabel.setText("Look sensitivity: " + sensitivityPercent + "%");
            }
            @Override public void onStartTrackingTouch(SeekBar bar) { }
            @Override public void onStopTrackingTouch(SeekBar bar) { saveOptions(); }
        });

        TextView distanceLabel = createOptionLabel(renderDistanceText(renderDistanceRadius));
        page.addView(distanceLabel);
        SeekBar distanceBar = new SeekBar(this);
        distanceBar.setMax(2);
        distanceBar.setProgress(renderDistanceRadius - 2);
        page.addView(distanceBar, optionBarParams());
        distanceBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override public void onProgressChanged(SeekBar bar, int value, boolean fromUser) {
                renderDistanceRadius = value + 2;
                distanceLabel.setText(renderDistanceText(renderDistanceRadius));
            }
            @Override public void onStartTrackingTouch(SeekBar bar) { }
            @Override public void onStopTrackingTouch(SeekBar bar) { saveOptions(); }
        });

        TextView hint = createOptionLabel(
                "Render distance changes apply when you enter the world.");
        hint.setTextSize(12.0f);
        hint.setTextColor(0xFF9CB7C9);
        page.addView(hint);

        Button back = createMenuButton("BACK", () -> {
            saveOptions();
            playUiSound();
            showMainMenu();
        });
        LinearLayout.LayoutParams backParams = new LinearLayout.LayoutParams(
                dp(260), dp(56));
        backParams.topMargin = dp(18);
        page.addView(back, backParams);
        setContentView(page);
    }

    private TextView createOptionLabel(String value) {
        TextView label = new TextView(this);
        label.setText(value);
        label.setTextColor(Color.WHITE);
        label.setTextSize(16.0f);
        label.setGravity(Gravity.CENTER_VERTICAL);
        label.setPadding(dp(4), dp(8), dp(4), dp(4));
        return label;
    }

    private LinearLayout.LayoutParams optionBarParams() {
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, dp(48));
        params.bottomMargin = dp(8);
        return params;
    }

    private String renderDistanceText(int radius) {
        int chunks = radius * 2 + 1;
        return "Render distance: " + chunks + " x " + chunks + " chunks";
    }

    private Button createMenuButton(String label, Runnable action) {
        Button button = new Button(this);
        button.setText(label);
        button.setAllCaps(false);
        button.setTextColor(Color.WHITE);
        button.setTextSize(15.0f);
        button.setBackground(roundedBackground(0xFF28617D, 0xFF91C5DD));
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(
                dp(280), dp(60));
        params.topMargin = dp(8);
        params.bottomMargin = dp(8);
        button.setOnClickListener(view -> action.run());
        button.setLayoutParams(params);
        return button;
    }

    private void saveOptions() {
        getSharedPreferences("rmc_options", MODE_PRIVATE).edit()
                .putInt("volume", volumePercent)
                .putInt("look_sensitivity", Math.round(lookSensitivity * 100.0f))
                .putInt("render_distance", renderDistanceRadius)
                .apply();
    }

    private void playUiSound() {
        if (uiTone != null && volumePercent > 0) {
            uiTone.startTone(ToneGenerator.TONE_PROP_BEEP, 55);
        }
    }

    private void refreshUiTone() {
        if (uiTone != null) {
            uiTone.release();
            uiTone = null;
        }
        if (volumePercent > 0) {
            uiTone = new ToneGenerator(AudioManager.STREAM_MUSIC, volumePercent);
        }
    }

    private void closeGameToMenu() {
        if (!gameActive) return;
        if (glSurfaceView != null) {
            joystickForward = 0.0f;
            joystickStrafe = 0.0f;
            jumpHeld = false;
            publishMovement();
            NativeWorld.nativeSaveWorld();
            glSurfaceView.onPause();
        }
        if (renderer != null) renderer.shutdown();
        glSurfaceView = null;
        renderer = null;
        fpsView = null;
        healthHudView = null;
        inventory = null;
        gameActive = false;
        saveOptions();
        showMainMenu();
    }

    @Override
    public void onBackPressed() {
        if (inventory != null && inventory.isChestOpen()) {
            inventory.closeChest();
        } else if (gameActive) {
            closeGameToMenu();
        } else if (settingsOpen) {
            showMainMenu();
        } else {
            super.onBackPressed();
        }
    }

    private void openTargetedChest() {
        if (glSurfaceView == null || inventory == null) {
            return;
        }
        glSurfaceView.queueEvent(() -> {
            int[] target = NativeWorld.nativeGetTargetedBlockInfo();
            runOnUiThread(() -> {
                if (target != null && target.length >= 4 && target[0] == 54) {
                    inventory.openChest(target[1], target[2], target[3]);
                } else {
                    Toast.makeText(this, "Look at a chest to open it", Toast.LENGTH_SHORT).show();
                }
            });
        });
    }

    private void placeSelectedBlock() {
        if (inventory == null || glSurfaceView == null || renderer == null) {
            return;
        }
        int blockId = inventory.selectedBlockId();
        if (blockId <= 0) {
            return;
        }
        glSurfaceView.queueEvent(() -> {
            boolean placed = renderer.placeTargetedBlock(blockId);
            if (placed) {
                runOnUiThread(() -> inventory.consumeSelected());
            }
        });
    }

    private void dropSelectedBlock() {
        if (inventory == null || glSurfaceView == null || renderer == null) {
            return;
        }
        int blockId = inventory.selectedBlockId();
        int textureTile = inventory.selectedTextureTile();
        if (blockId <= 0) {
            return;
        }
        glSurfaceView.queueEvent(() -> {
            if (renderer.dropBlockItem(blockId, textureTile)) {
                runOnUiThread(() -> inventory.consumeSelected());
            }
        });
    }

    private FrameLayout createMovementPad() {
        FrameLayout pad = new FrameLayout(this);
        GradientDrawable base = new GradientDrawable();
        base.setShape(GradientDrawable.OVAL);
        base.setColor(0x77304455);
        base.setStroke(dp(2), 0xAAE3F4FF);
        pad.setBackground(base);

        int size = dp(190);
        pad.setLayoutParams(new FrameLayout.LayoutParams(size, size));

        View knob = new View(this);
        GradientDrawable knobBackground = new GradientDrawable();
        knobBackground.setShape(GradientDrawable.OVAL);
        knobBackground.setColor(0xEE2E9BC4);
        knobBackground.setStroke(dp(2), 0xFFE4F8FF);
        knob.setBackground(knobBackground);
        FrameLayout.LayoutParams knobParams = new FrameLayout.LayoutParams(
                dp(72), dp(72), Gravity.CENTER);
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
        float radius = Math.max(dp(1), (Math.min(pad.getWidth(), pad.getHeight()) - dp(72)) * 0.5f);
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
        joystickStrafe = Math.max(-1.0f, Math.min(1.0f, -dx / radius));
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

    @Override
    protected void onDestroy() {
        if (renderer != null) {
            renderer.shutdown();
        }
        if (uiTone != null) {
            uiTone.release();
            uiTone = null;
        }
        super.onDestroy();
    }
}
