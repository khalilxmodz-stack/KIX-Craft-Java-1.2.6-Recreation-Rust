package dev.kixcraft.android;

import android.app.Activity;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Color;
import android.graphics.PorterDuff;
import android.graphics.Typeface;
import android.graphics.drawable.BitmapDrawable;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.view.Gravity;
import android.view.View;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.GridLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;
import android.content.SharedPreferences;

import java.io.IOException;
import java.io.InputStream;
import java.util.HashMap;
import java.util.Map;

/** Small creative-style 36-slot inventory with a textured nine-slot hotbar. */
final class BlockInventory {
    interface SelectionListener {
        void onSelectionChanged(int blockId, int textureTile);
    }

    private static final int SLOT_COUNT = 36;
    private static final int HOTBAR_COUNT = 9;

    private static final class Item {
        final int blockId;
        final int tile;
        final String name;
        int count;

        Item(int blockId, int tile, String name, int count) {
            this.blockId = blockId;
            this.tile = tile;
            this.name = name;
            this.count = count;
        }
    }

    private final Activity activity;
    private final SelectionListener listener;
    private final Item[] slots = new Item[SLOT_COUNT];
    private final FrameLayout[] hotbarCells = new FrameLayout[HOTBAR_COUNT];
    private final FrameLayout[] inventoryCells = new FrameLayout[SLOT_COUNT];
    private final Map<Integer, Bitmap> iconCache = new HashMap<>();
    private final SharedPreferences preferences;
    private final Bitmap atlas;
    private final Bitmap hotbarStrip;
    private final Bitmap selectedSlotOverlay;
    private final Bitmap inventoryBackground;
    private final FrameLayout inventoryPanel;
    private final FrameLayout chestPanel;
    private final FrameLayout[] chestCells = new FrameLayout[27];
    private final Item[] chestSlots = new Item[27];
    private float panelScale = 1.0f;
    private int chestX;
    private int chestY;
    private int chestZ;
    private boolean chestOpen;
    private int selectedHotbarSlot;

    BlockInventory(Activity activity, FrameLayout root, SelectionListener listener) {
        this.activity = activity;
        this.listener = listener;
        this.preferences = activity.getSharedPreferences("kix_craft_inventory", 0);
        this.atlas = loadAtlas();
        Bitmap guiAtlas = loadGuiBitmap("gui.png");
        this.hotbarStrip = Bitmap.createBitmap(guiAtlas, 0, 0, 182, 22);
        this.selectedSlotOverlay = Bitmap.createBitmap(guiAtlas, 0, 32, 24, 24);
        guiAtlas.recycle();
        Bitmap inventoryAtlas = loadGuiBitmap("inventory.png");
        this.inventoryBackground = Bitmap.createBitmap(inventoryAtlas, 0, 0, 176, 166);
        inventoryAtlas.recycle();
        seedItems();
        loadSavedInventory();

        LinearLayout bottomBar = new LinearLayout(activity);
        bottomBar.setOrientation(LinearLayout.HORIZONTAL);
        bottomBar.setGravity(Gravity.CENTER);
        bottomBar.setPadding(dp(3), dp(2), dp(3), dp(2));

        Button inventoryButton = new Button(activity);
        inventoryButton.setText("INV");
        inventoryButton.setAllCaps(false);
        inventoryButton.setTextSize(11.0f);
        inventoryButton.setTextColor(Color.WHITE);
        inventoryButton.setMinWidth(dp(42));
        inventoryButton.setMinimumWidth(dp(42));
        inventoryButton.setMinHeight(dp(40));
        inventoryButton.setMinimumHeight(dp(40));
        inventoryButton.setPadding(dp(2), 0, dp(2), 0);
        inventoryButton.setBackground(background(0xDD3B3328, 0xFFE2D6BB, dp(2)));
        bottomBar.addView(inventoryButton, new LinearLayout.LayoutParams(dp(42), dp(40)));

        android.util.DisplayMetrics metrics = activity.getResources().getDisplayMetrics();
        float hotbarScale = Math.min(metrics.density * 2.0f,
                Math.max(1.0f, (metrics.widthPixels - dp(64)) / 182.0f));
        int hotbarWidth = Math.round(182.0f * hotbarScale);
        int hotbarHeight = Math.round(22.0f * hotbarScale);
        FrameLayout hotbarFrame = new FrameLayout(activity);
        LinearLayout.LayoutParams hotbarParams =
                new LinearLayout.LayoutParams(hotbarWidth, hotbarHeight);
        hotbarParams.leftMargin = dp(4);
        bottomBar.addView(hotbarFrame, hotbarParams);

        ImageView hotbarImage = new ImageView(activity);
        hotbarImage.setImageBitmap(hotbarStrip);
        hotbarImage.setScaleType(ImageView.ScaleType.FIT_XY);
        hotbarFrame.addView(hotbarImage, new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT));

        LinearLayout hotbarSlots = new LinearLayout(activity);
        hotbarSlots.setOrientation(LinearLayout.HORIZONTAL);
        hotbarSlots.setPadding(Math.max(1, hotbarWidth / 182), 0,
                Math.max(1, hotbarWidth / 182), 0);
        hotbarFrame.addView(hotbarSlots, new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT));
        for (int i = 0; i < HOTBAR_COUNT; i++) {
            final int index = i;
            FrameLayout cell = createSlotCell(i, true);
            hotbarCells[i] = cell;
            LinearLayout.LayoutParams params =
                    new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.MATCH_PARENT, 1.0f);
            hotbarSlots.addView(cell, params);
            cell.setOnClickListener(view -> selectSlot(index));
        }

        FrameLayout.LayoutParams bottomParams = new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL);
        bottomParams.setMargins(dp(8), dp(8), dp(8), dp(10));
        root.addView(bottomBar, bottomParams);

        android.util.DisplayMetrics panelMetrics = activity.getResources().getDisplayMetrics();
        panelScale = Math.min(panelMetrics.widthPixels * 0.84f / 176.0f,
                panelMetrics.heightPixels * 0.84f / 166.0f);
        panelScale = Math.max(1.0f, panelScale);
        int panelWidth = Math.round(176.0f * panelScale);
        int panelHeight = Math.round(166.0f * panelScale);
        int slotSize = Math.round(18.0f * panelScale);

        inventoryPanel = new FrameLayout(activity);
        inventoryPanel.setVisibility(View.GONE);
        inventoryPanel.setElevation(dp(8));
        ImageView inventoryImage = new ImageView(activity);
        inventoryImage.setImageBitmap(inventoryBackground);
        inventoryImage.setScaleType(ImageView.ScaleType.FIT_XY);
        inventoryPanel.addView(inventoryImage, new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT));

        Button close = new Button(activity);
        close.setText("×");
        close.setTextColor(0xFF222222);
        close.setTextSize(14.0f);
        close.setAllCaps(false);
        close.setMinWidth(0);
        close.setMinimumWidth(0);
        close.setMinHeight(0);
        close.setMinimumHeight(0);
        close.setPadding(0, 0, 0, 0);
        close.setBackground(background(0xAAEEEEEE, 0xFF555555, dp(2)));
        FrameLayout.LayoutParams closeParams = new FrameLayout.LayoutParams(
                Math.round(18.0f * panelScale), Math.round(18.0f * panelScale),
                Gravity.TOP | Gravity.RIGHT);
        closeParams.setMargins(0, Math.round(4.0f * panelScale),
                Math.round(4.0f * panelScale), 0);
        inventoryPanel.addView(close, closeParams);
        close.setOnClickListener(view -> setOpen(false));

        PlayerPreviewView playerPreview = new PlayerPreviewView(activity);
        FrameLayout.LayoutParams playerPreviewParams = new FrameLayout.LayoutParams(
                Math.round(68.0f * panelScale), Math.round(68.0f * panelScale),
                Gravity.TOP | Gravity.LEFT);
        playerPreviewParams.leftMargin = Math.round(8.0f * panelScale);
        playerPreviewParams.topMargin = Math.round(8.0f * panelScale);
        inventoryPanel.addView(playerPreview, playerPreviewParams);

        // Alpha inventory: 27 storage slots above the nine-slot hotbar.
        for (int displayIndex = 0; displayIndex < SLOT_COUNT; displayIndex++) {
            int slotIndex = displayIndex < 27 ? displayIndex + HOTBAR_COUNT
                    : displayIndex - 27;
            int column = displayIndex % HOTBAR_COUNT;
            int row = displayIndex < 27 ? displayIndex / HOTBAR_COUNT : 3;
            int yPixels = displayIndex < 27 ? 83 + row * 18 : 141;
            FrameLayout cell = createSlotCell(slotIndex, false);
            inventoryCells[slotIndex] = cell;
            FrameLayout.LayoutParams cellParams = new FrameLayout.LayoutParams(slotSize, slotSize,
                    Gravity.TOP | Gravity.LEFT);
            cellParams.leftMargin = Math.round((7.0f + column * 18.0f) * panelScale);
            cellParams.topMargin = Math.round(yPixels * panelScale);
            inventoryPanel.addView(cell, cellParams);
            final int index = slotIndex;
            cell.setOnClickListener(view -> clickInventorySlot(index));
        }

        FrameLayout.LayoutParams panelParams = new FrameLayout.LayoutParams(
                panelWidth, panelHeight, Gravity.CENTER);
        root.addView(inventoryPanel, panelParams);

        chestPanel = new FrameLayout(activity);
        chestPanel.setVisibility(View.GONE);
        chestPanel.setElevation(dp(10));
        chestPanel.setBackground(background(0xFF3B3328, 0xFFE2D6BB, dp(2)));
        int chestHeight = Math.round(84.0f * panelScale);
        TextView chestTitle = new TextView(activity);
        chestTitle.setText("CHEST");
        chestTitle.setTextColor(0xFFF3E8D2);
        chestTitle.setTextSize(12.0f);
        chestTitle.setTypeface(Typeface.DEFAULT_BOLD);
        chestTitle.setGravity(Gravity.CENTER);
        FrameLayout.LayoutParams chestTitleParams = new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT, Math.round(20.0f * panelScale),
                Gravity.TOP);
        chestPanel.addView(chestTitle, chestTitleParams);

        Button chestClose = new Button(activity);
        chestClose.setText("×");
        chestClose.setTextColor(0xFF222222);
        chestClose.setTextSize(13.0f);
        chestClose.setAllCaps(false);
        chestClose.setMinWidth(0);
        chestClose.setMinimumWidth(0);
        chestClose.setMinHeight(0);
        chestClose.setMinimumHeight(0);
        chestClose.setPadding(0, 0, 0, 0);
        chestClose.setBackground(background(0xAAEEEEEE, 0xFF555555, dp(2)));
        FrameLayout.LayoutParams chestCloseParams = new FrameLayout.LayoutParams(
                Math.round(18.0f * panelScale), Math.round(18.0f * panelScale),
                Gravity.TOP | Gravity.RIGHT);
        chestCloseParams.setMargins(0, Math.round(1.0f * panelScale),
                Math.round(2.0f * panelScale), 0);
        chestPanel.addView(chestClose, chestCloseParams);
        chestClose.setOnClickListener(view -> closeChest());

        for (int index = 0; index < chestSlots.length; index++) {
            int column = index % 9;
            int row = index / 9;
            FrameLayout cell = createSlotCell(-1, false);
            chestCells[index] = cell;
            FrameLayout.LayoutParams cellParams = new FrameLayout.LayoutParams(
                    slotSize, slotSize, Gravity.TOP | Gravity.LEFT);
            cellParams.leftMargin = Math.round((7.0f + column * 18.0f) * panelScale);
            cellParams.topMargin = Math.round((21.0f + row * 18.0f) * panelScale);
            chestPanel.addView(cell, cellParams);
            final int slot = index;
            cell.setOnClickListener(view -> swapChestSlot(slot));
        }
        root.addView(chestPanel, new FrameLayout.LayoutParams(
                panelWidth, chestHeight, Gravity.CENTER));

        inventoryButton.setOnClickListener(view -> {
            if (!chestOpen) {
                setOpen(inventoryPanel.getVisibility() != View.VISIBLE);
            }
        });
        refreshAll();
        notifySelection();
    }

    void openChest(int x, int y, int z) {
        int[] saved = NativeWorld.nativeGetChestSlots(x, y, z);
        chestX = x;
        chestY = y;
        chestZ = z;
        for (int index = 0; index < chestSlots.length; index++) {
            int offset = index * 3;
            int blockId = saved != null && saved.length >= 81 ? saved[offset] : 0;
            int count = saved != null && saved.length >= 81 ? saved[offset + 1] : 0;
            int tile = saved != null && saved.length >= 81 ? saved[offset + 2] : 0;
            chestSlots[index] = blockId > 0 && count > 0
                    ? createItem(blockId, tile, count) : null;
        }
        chestOpen = true;
        inventoryPanel.setVisibility(View.GONE);
        chestPanel.setVisibility(View.VISIBLE);
        refreshChest();
    }

    boolean isChestOpen() {
        return chestOpen;
    }

    void closeChest() {
        chestOpen = false;
        chestPanel.setVisibility(View.GONE);
    }

    private Item createItem(int blockId, int tile, int count) {
        for (Item candidate : slots) {
            if (candidate != null && candidate.blockId == blockId) {
                return new Item(candidate.blockId, tile, candidate.name, count);
            }
        }
        return new Item(blockId, tile, "Block " + blockId, count);
    }

    private void swapChestSlot(int index) {
        if (!chestOpen || index < 0 || index >= chestSlots.length) {
            return;
        }
        Item swap = slots[selectedHotbarSlot];
        slots[selectedHotbarSlot] = chestSlots[index];
        chestSlots[index] = swap;
        persistInventory();
        refreshAll();
        refreshChest();
        saveChestSlot(index);
        notifySelection();
    }

    private void saveChestSlot(int index) {
        Item item = chestSlots[index];
        boolean saved = NativeWorld.nativeSetChestSlot(
                chestX, chestY, chestZ, index,
                item == null ? 0 : item.blockId,
                item == null ? 0 : item.count,
                item == null ? 0 : item.tile);
        if (!saved) {
            android.util.Log.e("RMC", "Could not save chest slot " + index);
        }
    }

    private void refreshChest() {
        for (int index = 0; index < chestCells.length; index++) {
            updateCell(chestCells[index], chestSlots[index], false);
        }
    }

    int selectedBlockId() {
        Item item = slots[selectedHotbarSlot];
        return item != null && item.count > 0 ? item.blockId : 0;
    }

    int selectedTextureTile() {
        Item item = slots[selectedHotbarSlot];
        return item != null && item.count > 0 ? item.tile : 0;
    }

    boolean addItem(int blockId, int tile, int amount) {
        if (amount <= 0 || blockId <= 0) {
            return false;
        }
        Item template = null;
        for (Item item : slots) {
            if (item != null && item.blockId == blockId && item.tile == tile) {
                template = item;
                break;
            }
        }
        String itemName = template == null ? "Block " + blockId : template.name;
        int remaining = amount;
        for (int i = 0; i < slots.length && remaining > 0; i++) {
            Item item = slots[i];
            if (item == null || item.blockId != blockId || item.tile != tile || item.count >= 64) {
                continue;
            }
            int moved = Math.min(remaining, 64 - item.count);
            item.count += moved;
            remaining -= moved;
        }
        for (int i = 0; i < slots.length && remaining > 0; i++) {
            if (slots[i] != null) {
                continue;
            }
            int moved = Math.min(remaining, 64);
            slots[i] = new Item(blockId, tile, itemName, moved);
            remaining -= moved;
        }
        if (remaining == amount) {
            return false;
        }
        persistInventory();
        refreshAll();
        notifySelection();
        return true;
    }

    void consumeSelected() {
        Item item = slots[selectedHotbarSlot];
        if (item == null || item.count <= 0) {
            return;
        }
        item.count--;
        if (item.count == 0) {
            slots[selectedHotbarSlot] = null;
            selectFirstAvailableHotbarSlot();
        }
        persistInventory();
        refreshAll();
        notifySelection();
    }

    private void seedItems() {
        Item[] defaults = {
                new Item(1, 1, "Stone", 64),
                new Item(2, 3, "Grass", 64),
                new Item(3, 2, "Dirt", 64),
                new Item(4, 16, "Cobblestone", 64),
                new Item(5, 4, "Planks", 64),
                new Item(12, 18, "Sand", 64),
                new Item(17, 20, "Oak Log", 64),
                new Item(18, 52, "Leaves", 64),
                new Item(45, 7, "Bricks", 64),
                new Item(13, 19, "Gravel", 64),
                new Item(14, 32, "Gold Ore", 64),
                new Item(15, 33, "Iron Ore", 64),
                new Item(16, 34, "Coal Ore", 64),
                new Item(20, 49, "Glass", 64),
                new Item(35, 64, "Wool", 64),
                new Item(48, 36, "Moss Stone", 64),
                new Item(49, 37, "Obsidian", 64),
                new Item(56, 50, "Diamond Ore", 64),
                new Item(57, 40, "Diamond Block", 64),
                new Item(41, 39, "Gold Block", 64),
                new Item(42, 38, "Iron Block", 64),
                new Item(61, 45, "Furnace", 64),
                new Item(54, 26, "Chest", 64),
                new Item(58, 59, "Crafting Table", 64),
                new Item(79, 67, "Ice", 64),
                new Item(80, 66, "Snow", 64),
                new Item(82, 72, "Clay", 64),
                new Item(86, 102, "Pumpkin", 64),
                new Item(87, 103, "Netherrack", 64),
                new Item(88, 104, "Soul Sand", 64),
                new Item(89, 105, "Glowstone", 64),
                new Item(81, 70, "Cactus", 64),
                new Item(84, 74, "Jukebox", 64),
                new Item(19, 48, "Sponge", 64),
                new Item(7, 17, "Bedrock", 64),
                new Item(47, 35, "Bookshelf", 64)
        };
        System.arraycopy(defaults, 0, slots, 0, Math.min(defaults.length, slots.length));
    }

    private Bitmap loadAtlas() {
        try (InputStream stream = activity.getAssets().open("blocks.png")) {
            BitmapFactory.Options options = new BitmapFactory.Options();
            options.inScaled = false;
            options.inPreferredConfig = Bitmap.Config.ARGB_8888;
            Bitmap bitmap = BitmapFactory.decodeStream(stream, null, options);
            if (bitmap == null || bitmap.getWidth() != 256 || bitmap.getHeight() != 256) {
                throw new IllegalStateException("Invalid block texture atlas");
            }
            return bitmap;
        } catch (IOException exception) {
            throw new IllegalStateException("Could not load inventory block icons", exception);
        }
    }

    private Bitmap loadGuiBitmap(String name) {
        try (InputStream stream = activity.getAssets().open(name)) {
            BitmapFactory.Options options = new BitmapFactory.Options();
            options.inScaled = false;
            options.inPreferredConfig = Bitmap.Config.ARGB_8888;
            Bitmap bitmap = BitmapFactory.decodeStream(stream, null, options);
            if (bitmap == null || bitmap.getWidth() != 256 || bitmap.getHeight() != 256) {
                throw new IllegalStateException(name + " must be a 256x256 PNG");
            }
            return bitmap;
        } catch (IOException exception) {
            throw new IllegalStateException("Could not load " + name, exception);
        }
    }

    private FrameLayout createSlotCell(int index, boolean hotbar) {
        FrameLayout cell = new FrameLayout(activity);
        cell.setBackground(hotbar && index == selectedHotbarSlot
                ? slotBackground(true) : slotBackground(false));

        ImageView icon = new ImageView(activity);
        icon.setScaleType(ImageView.ScaleType.FIT_CENTER);
        FrameLayout.LayoutParams iconParams = new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT);
        iconParams.setMargins(dp(4), dp(3), dp(4), dp(3));
        cell.addView(icon, iconParams);
        cell.setTag(new View[]{icon, createCountView(cell)});
        return cell;
    }

    private TextView createCountView(FrameLayout cell) {
        TextView count = new TextView(activity);
        count.setTextColor(Color.WHITE);
        count.setTextSize(9.0f);
        count.setTypeface(Typeface.DEFAULT_BOLD);
        count.setGravity(Gravity.END | Gravity.BOTTOM);
        count.setShadowLayer(2.0f, 1.0f, 1.0f, Color.BLACK);
        FrameLayout.LayoutParams params = new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT);
        params.setMargins(dp(3), dp(1), dp(3), dp(1));
        cell.addView(count, params);
        return count;
    }

    private void selectSlot(int index) {
        if (index < 0 || index >= HOTBAR_COUNT || slots[index] == null) {
            return;
        }
        selectedHotbarSlot = index;
        persistInventory();
        refreshAll();
        notifySelection();
    }

    private void clickInventorySlot(int index) {
        if (index < HOTBAR_COUNT) {
            selectSlot(index);
        } else {
            Item swap = slots[selectedHotbarSlot];
            slots[selectedHotbarSlot] = slots[index];
            slots[index] = swap;
            persistInventory();
            refreshAll();
            notifySelection();
        }
        setOpen(false);
    }

    private void loadSavedInventory() {
        Item[] templates = slots.clone();
        for (int i = 0; i < SLOT_COUNT; i++) {
            int defaultId = templates[i] == null ? -1 : templates[i].blockId;
            int defaultCount = templates[i] == null ? 0 : templates[i].count;
            int blockId = preferences.getInt("slot_" + i + "_id", defaultId);
            int count = preferences.getInt("slot_" + i + "_count", defaultCount);
            if (blockId < 0 || count <= 0) {
                slots[i] = null;
                continue;
            }
            Item template = null;
            for (Item candidate : templates) {
                if (candidate != null && candidate.blockId == blockId) {
                    template = candidate;
                    break;
                }
            }
            slots[i] = template == null
                    ? null : new Item(template.blockId, template.tile, template.name, count);
        }
        selectedHotbarSlot = Math.max(0,
                Math.min(HOTBAR_COUNT - 1, preferences.getInt("selected_hotbar", 0)));
        if (slots[selectedHotbarSlot] == null) {
            selectFirstAvailableHotbarSlot();
        }
    }

    private void persistInventory() {
        SharedPreferences.Editor editor = preferences.edit();
        editor.putInt("selected_hotbar", selectedHotbarSlot);
        for (int i = 0; i < SLOT_COUNT; i++) {
            Item item = slots[i];
            editor.putInt("slot_" + i + "_id", item == null ? -1 : item.blockId);
            editor.putInt("slot_" + i + "_count", item == null ? 0 : item.count);
        }
        editor.apply();
    }

    private void selectFirstAvailableHotbarSlot() {
        for (int i = 0; i < HOTBAR_COUNT; i++) {
            if (slots[i] != null && slots[i].count > 0) {
                selectedHotbarSlot = i;
                return;
            }
        }
    }

    private void notifySelection() {
        Item item = slots[selectedHotbarSlot];
        if (listener != null) {
            listener.onSelectionChanged(
                    item == null || item.count <= 0 ? 0 : item.blockId,
                    item == null || item.count <= 0 ? 0 : item.tile);
        }
    }

    private void refreshAll() {
        for (int i = 0; i < HOTBAR_COUNT; i++) {
            updateCell(hotbarCells[i], slots[i], i == selectedHotbarSlot);
        }
        for (int i = HOTBAR_COUNT; i < SLOT_COUNT; i++) {
            updateCell(inventoryCells[i], slots[i], false);
        }
        for (int i = 0; i < HOTBAR_COUNT; i++) {
            updateCell(inventoryCells[i], slots[i], i == selectedHotbarSlot);
        }
    }

    private void updateCell(FrameLayout cell, Item item, boolean selected) {
        if (cell == null) {
            return;
        }
        cell.setBackground(slotBackground(selected));
        Object tag = cell.getTag();
        if (!(tag instanceof View[])) {
            return;
        }
        View[] views = (View[]) tag;
        ImageView icon = (ImageView) views[0];
        TextView count = (TextView) views[1];
        if (item == null || item.count <= 0) {
            icon.setImageDrawable(null);
            count.setText("");
            cell.setContentDescription("Empty slot");
        } else {
            icon.setImageBitmap(iconForTile(item.tile));
            if (item.blockId == 18) {
                icon.setColorFilter(0xFF87D769, PorterDuff.Mode.MULTIPLY);
            } else {
                icon.clearColorFilter();
            }
            count.setText(item.count > 1 ? Integer.toString(item.count) : "");
            cell.setContentDescription(item.name + " x" + item.count);
        }
    }

    private Bitmap iconForTile(int tile) {
        Bitmap cached = iconCache.get(tile);
        if (cached != null) {
            return cached;
        }
        int x = (tile & 15) * 16;
        int y = (tile >>> 4) * 16;
        Bitmap icon = Bitmap.createBitmap(atlas, x, y, 16, 16);
        iconCache.put(tile, icon);
        return icon;
    }

    private void setOpen(boolean open) {
        if (chestOpen && open) {
            return;
        }
        inventoryPanel.setVisibility(open ? View.VISIBLE : View.GONE);
    }

    private Drawable slotBackground(boolean selected) {
        if (selected) {
            BitmapDrawable drawable = new BitmapDrawable(
                    activity.getResources(), selectedSlotOverlay);
            drawable.setFilterBitmap(false);
            return drawable;
        }
        GradientDrawable drawable = new GradientDrawable();
        drawable.setColor(0x08000000);
        drawable.setCornerRadius(0.0f);
        return drawable;
    }

    private GradientDrawable background(int fill, int stroke, int radius) {
        GradientDrawable drawable = new GradientDrawable();
        drawable.setColor(fill);
        drawable.setCornerRadius(radius);
        drawable.setStroke(dp(1.5f), stroke);
        return drawable;
    }

    private int dp(float value) {
        return Math.round(value * activity.getResources().getDisplayMetrics().density);
    }
}
