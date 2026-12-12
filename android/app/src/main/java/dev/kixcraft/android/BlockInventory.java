package dev.kixcraft.android;

import android.app.Activity;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Color;
import android.graphics.PorterDuff;
import android.graphics.Typeface;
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
    private final FrameLayout inventoryPanel;
    private final TextView inventoryTitle;
    private int selectedHotbarSlot;

    BlockInventory(Activity activity, FrameLayout root, SelectionListener listener) {
        this.activity = activity;
        this.listener = listener;
        this.preferences = activity.getSharedPreferences("kix_craft_inventory", 0);
        this.atlas = loadAtlas();
        seedItems();
        loadSavedInventory();

        LinearLayout bottomBar = new LinearLayout(activity);
        bottomBar.setOrientation(LinearLayout.HORIZONTAL);
        bottomBar.setGravity(Gravity.CENTER);
        bottomBar.setPadding(dp(5), dp(5), dp(5), dp(5));
        bottomBar.setBackground(background(0xB9182735, 0x887F9BAF, dp(9)));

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
        inventoryButton.setBackground(background(0xDD176B8A, 0xFFE1F5FE, dp(7)));
        bottomBar.addView(inventoryButton, new LinearLayout.LayoutParams(dp(42), dp(40)));

        for (int i = 0; i < HOTBAR_COUNT; i++) {
            final int index = i;
            FrameLayout cell = createSlotCell(i, true);
            hotbarCells[i] = cell;
            LinearLayout.LayoutParams params =
                    new LinearLayout.LayoutParams(dp(40), dp(40));
            params.leftMargin = dp(2);
            bottomBar.addView(cell, params);
            cell.setOnClickListener(view -> selectSlot(index));
        }

        FrameLayout.LayoutParams bottomParams = new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL);
        bottomParams.setMargins(dp(8), dp(8), dp(8), dp(10));
        root.addView(bottomBar, bottomParams);

        inventoryPanel = new FrameLayout(activity);
        inventoryPanel.setPadding(dp(12), dp(10), dp(12), dp(10));
        inventoryPanel.setBackground(background(0xF0182735, 0xFF9AB8CB, dp(12)));
        inventoryPanel.setVisibility(View.GONE);

        LinearLayout panelContent = new LinearLayout(activity);
        panelContent.setOrientation(LinearLayout.VERTICAL);
        FrameLayout.LayoutParams contentParams = new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT);
        inventoryPanel.addView(panelContent, contentParams);

        LinearLayout header = new LinearLayout(activity);
        header.setOrientation(LinearLayout.HORIZONTAL);
        header.setGravity(Gravity.CENTER_VERTICAL);
        inventoryTitle = new TextView(activity);
        inventoryTitle.setText("INVENTORY");
        inventoryTitle.setTextColor(Color.WHITE);
        inventoryTitle.setTextSize(15.0f);
        inventoryTitle.setTypeface(Typeface.DEFAULT_BOLD);
        header.addView(inventoryTitle, new LinearLayout.LayoutParams(
                0, dp(36), 1.0f));

        Button close = new Button(activity);
        close.setText("X");
        close.setTextColor(Color.WHITE);
        close.setTextSize(12.0f);
        close.setAllCaps(false);
        close.setMinWidth(dp(42));
        close.setMinimumWidth(dp(42));
        close.setMinHeight(dp(34));
        close.setMinimumHeight(dp(34));
        close.setBackground(background(0xDD344B5C, 0xFF9AB8CB, dp(7)));
        close.setOnClickListener(view -> setOpen(false));
        header.addView(close, new LinearLayout.LayoutParams(dp(42), dp(34)));
        panelContent.addView(header);

        GridLayout grid = new GridLayout(activity);
        grid.setColumnCount(6);
        grid.setRowCount(6);
        grid.setUseDefaultMargins(false);
        grid.setAlignmentMode(GridLayout.ALIGN_BOUNDS);
        LinearLayout.LayoutParams gridParams = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, 0, 1.0f);
        gridParams.topMargin = dp(8);
        panelContent.addView(grid, gridParams);

        for (int i = 0; i < SLOT_COUNT; i++) {
            final int index = i;
            FrameLayout cell = createSlotCell(i, false);
            inventoryCells[i] = cell;
            GridLayout.LayoutParams params = new GridLayout.LayoutParams();
            params.width = dp(40);
            params.height = dp(40);
            params.setMargins(dp(2), dp(2), dp(2), dp(2));
            grid.addView(cell, params);
            cell.setOnClickListener(view -> clickInventorySlot(index));
        }

        FrameLayout.LayoutParams panelParams = new FrameLayout.LayoutParams(
                dp(300), dp(316), Gravity.CENTER);
        root.addView(inventoryPanel, panelParams);

        inventoryButton.setOnClickListener(view ->
                setOpen(inventoryPanel.getVisibility() != View.VISIBLE));
        refreshAll();
        notifySelection();
    }

    int selectedBlockId() {
        Item item = slots[selectedHotbarSlot];
        return item != null && item.count > 0 ? item.blockId : 0;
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

    private FrameLayout createSlotCell(int index, boolean hotbar) {
        FrameLayout cell = new FrameLayout(activity);
        cell.setBackground(slotBackground(hotbar && index == selectedHotbarSlot));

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
        inventoryPanel.setVisibility(open ? View.VISIBLE : View.GONE);
        inventoryTitle.setText(open ? "INVENTORY" : "");
    }

    private GradientDrawable slotBackground(boolean selected) {
        return background(
                selected ? 0xDD28485D : 0xBB182B3B,
                selected ? 0xFFFFD54F : 0xFF7894A8,
                dp(5));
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
