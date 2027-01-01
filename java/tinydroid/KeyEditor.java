package tinydroid;

import android.content.Context;
import android.content.res.ColorStateList;
import android.graphics.*;
import android.graphics.drawable.*;
import android.os.Handler;
import android.view.*;
import android.widget.*;
import java.util.*;

import static tinydroid.Sys.tr;

final class KeyEditor {
    private static KeyEditor now;
    private static View hud;
    private static WindowManager hudWm;

    static void toggle(String s) {
        if (now != null) now.done();
        else if (Pm.get().home()) Sys.host("toast 5000 " + tr("Open a game first, then press Ctrl+Shift+F9."));
        else if (Wm.get().focus == null) soon(100);
        else { hideHud(); now = new KeyEditor(); }
    }
    static void pressed(String k) { if (now != null) now.key(Integer.parseInt(k)); }
    static void soon(int times) { new Handler(Boot.looper).postDelayed(() -> { if (now != null) return; if (Wm.get().focus != null) toggle(""); else if (times > 1) soon(times - 1); }, 200); }
    static void hudSoon(int times) { new Handler(Boot.looper).postDelayed(() -> { if (now != null) return; if (Wm.get().focus != null) syncHud(); else if (times > 1) hudSoon(times - 1); }, 250); }

    static void hideHud() {
        if (hud != null && hudWm != null) { try { hudWm.removeView(hud); } catch (Exception ignored) { } }
        hud = null; hudWm = null;
    }
    static void syncHud() {
        hideHud();
        if (now != null || Pm.get().home() || Pm.get().app == null) return;
        Keymap m = new Keymap(Pm.get().app.packageName);
        if (!m.on || m.all.isEmpty() || m.alpha <= 0.01f) return;
        Context ctx = new ContextThemeWrapper(Boot.thread.getApplication(), android.R.style.Theme_DeviceDefault_Light);
        WindowManager wm = ctx.getSystemService(WindowManager.class);
        if (wm == null) return;
        View v = new View(ctx) {
            final Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
            final float d = ctx.getResources().getDisplayMetrics().density;
            @Override protected void onDraw(Canvas g) {
                int a = Math.round(Keymap.clamp(m.alpha, 0f, 1f) * 255f);
                if (a <= 0) return;
                int save = g.saveLayerAlpha(0, 0, getWidth(), getHeight(), a);
                for (Keymap.Entry e : m.all) drawControl(g, p, e, m.all, getWidth(), getHeight(), d, false, false, -1);
                g.restoreToCount(save);
            }
        };
        WindowManager.LayoutParams lp = new WindowManager.LayoutParams(-1, -1, WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
            WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN | WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS | WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE | WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE,
            PixelFormat.TRANSLUCENT);
        lp.setTitle("KeyHud");
        try { wm.addView(v, lp); hud = v; hudWm = wm; } catch (Exception ignored) { }
    }

    private static final int BG_BAR = 0xeb0d1424, BG_PILL = 0xff1b2a47, BG_ACCENT = 0xff2f9e44, BG_RED = 0xffe03131, BG_HANDLE = 0xff38bdf8, BG_SEL = 0xff1d4ed8, BG_CTRL = 0xcc182848;
    private static final int MODE_NONE = 0, MODE_MOVE = 1, MODE_RESIZE = 2, MODE_TIP = 3, MODE_PLACE_KEY = 4;
    private static final String[] STICK_DIRS = { "Up", "Left", "Down", "Right" };

    private final Context c = new ContextThemeWrapper(Boot.thread.getApplication(), android.R.style.Theme_DeviceDefault_Light);
    private final WindowManager w = c.getSystemService(WindowManager.class);
    private final Keymap map = new Keymap(Pm.get().app.packageName);
    private final FrameLayout all = new FrameLayout(c);
    private final LinearLayout bar = new LinearLayout(c), row1 = new LinearLayout(c), row2 = new LinearLayout(c);
    private final TextView hint = new TextView(c), alphaLabel = new TextView(c);
    private TextView rapidPill;
    private final Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
    private Keymap.Entry sel, ghost;
    private int selSub = -1, mode = MODE_NONE, pendingKey;
    private float x0, y0, x, y, origX, origY, origX2, origY2, origScale;
    private boolean moved, spawning;
    private String spawnKind;
    private int dp(float v) { return Math.round(v * c.getResources().getDisplayMetrics().density); }
    private float density() { return c.getResources().getDisplayMetrics().density; }

    private final View board = new View(c) {
        @Override public boolean onTouchEvent(MotionEvent e) {
            int a = e.getActionMasked();
            x = e.getX(); y = e.getY();
            if (a == MotionEvent.ACTION_DOWN) onDown(x, y);
            else if (a == MotionEvent.ACTION_MOVE) onMove(x, y);
            else if (a == MotionEvent.ACTION_UP || a == MotionEvent.ACTION_CANCEL) onUp(a == MotionEvent.ACTION_UP);
            invalidate();
            return true;
        }
        @Override protected void onDraw(Canvas g) {
            g.drawColor(0x55000000);
            int alpha = Math.max(96, Math.round(Keymap.clamp(map.alpha, 0f, 1f) * 255f));
            for (Keymap.Entry e : map.all) {
                boolean isSel = e == sel;
                int save = g.saveLayerAlpha(0, 0, getWidth(), getHeight(), isSel ? 255 : alpha);
                drawControl(g, p, e, map.all, getWidth(), getHeight(), density(), true, isSel, isSel ? selSub : -1);
                g.restoreToCount(save);
            }
            if (ghost != null) drawControl(g, p, ghost, map.all, getWidth(), getHeight(), density(), true, true, -1);
        }
    };

    private KeyEditor() {
        Sys.host("keys edit");
        Misc.Ime.away(true);
        all.addView(board, new FrameLayout.LayoutParams(-1, -1));

        GradientDrawable bg = new GradientDrawable();
        bg.setColor(BG_BAR); bg.setCornerRadius(dp(12)); bg.setStroke(dp(1), 0xff2c3d5e);
        bar.setOrientation(LinearLayout.VERTICAL); bar.setBackground(bg); bar.setElevation(dp(8));
        bar.setPadding(dp(8), dp(8), dp(8), dp(6)); bar.setClickable(true);

        row1.setOrientation(LinearLayout.HORIZONTAL); row1.setGravity(Gravity.CENTER_VERTICAL);
        row1.addView(spawnPill("+ Key", "tap"));
        row1.addView(spawnPill("+ WASD", "stick"));
        row1.addView(spawnPill("+ Swipe", "swipe"));
        row1.addView(actionPill("LMB", BG_PILL, () -> {
            if (sel != null) key(830);
            else {
                float ox = 0.5f + ((map.all.size() % 5) - 2) * 0.08f;
                float oy = 0.52f + ((map.all.size() / 5) % 3) * 0.09f;
                Keymap.Entry g = new Keymap.Entry("tap", new int[] { 830 }, ox, oy);
                commitEntry(g);
                updateHint("Key [LMB]: press keyboard or mouse button to change · Drag to move");
                board.invalidate();
            }
        }));
        rapidPill = (TextView) actionPill("Rapid", BG_PILL, () -> {
            if (sel != null && (sel.is("tap") || sel.is("rapid"))) {
                sel.toggleRapid();
                save();
                updateHint(null);
                board.invalidate();
            } else {
                float ox = 0.5f + ((map.all.size() % 5) - 2) * 0.08f;
                float oy = 0.52f + ((map.all.size() / 5) % 3) * 0.09f;
                Keymap.Entry g = new Keymap.Entry("rapid", new int[] { map.nextUnusedKey() }, ox, oy);
                commitEntry(g);
                updateHint("Rapid [" + Keymap.name(g.keys[0]) + "]: hold key to repeat-tap · Press key to change");
                board.invalidate();
            }
        });
        row1.addView(rapidPill);
        row1.addView(actionPill("↕", BG_PILL, () -> { FrameLayout.LayoutParams l = (FrameLayout.LayoutParams) bar.getLayoutParams(); l.gravity ^= Gravity.TOP ^ Gravity.BOTTOM; bar.setLayoutParams(l); }));
        row1.addView(actionPill(tr("Done"), BG_ACCENT, this::done));

        row2.setOrientation(LinearLayout.HORIZONTAL); row2.setGravity(Gravity.CENTER_VERTICAL);
        row2.setPadding(dp(4), dp(6), dp(4), dp(2));
        TextView opTitle = new TextView(c);
        opTitle.setText("Opacity"); opTitle.setTextSize(12); opTitle.setTextColor(0xffcbd5e1);
        opTitle.setPadding(0, 0, dp(8), 0);
        SeekBar seek = new SeekBar(c);
        seek.setMax(100);
        seek.setProgress(Math.round(Keymap.clamp(map.alpha, 0f, 1f) * 100f));
        seek.setProgressTintList(ColorStateList.valueOf(BG_HANDLE));
        seek.setThumbTintList(ColorStateList.valueOf(Color.WHITE));
        alphaLabel.setText(seek.getProgress() + "%"); alphaLabel.setTextSize(12); alphaLabel.setTextColor(Color.WHITE);
        alphaLabel.setMinWidth(dp(38)); alphaLabel.setGravity(Gravity.END);
        seek.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override public void onProgressChanged(SeekBar s, int pr, boolean user) {
                map.alpha = pr / 100f;
                alphaLabel.setText(pr + "%");
                if (user) save();
                board.invalidate();
            }
            @Override public void onStartTrackingTouch(SeekBar s) { }
            @Override public void onStopTrackingTouch(SeekBar s) { save(); }
        });
        row2.addView(opTitle, new LinearLayout.LayoutParams(-2, -2));
        row2.addView(seek, new LinearLayout.LayoutParams(0, -2, 1f));
        row2.addView(alphaLabel, new LinearLayout.LayoutParams(-2, -2));

        hint.setTextSize(11.5f); hint.setTextColor(0xff9fb4d8); hint.setPadding(dp(4), dp(2), dp(4), dp(2));
        bar.addView(row1, new LinearLayout.LayoutParams(-2, -2));
        bar.addView(row2, new LinearLayout.LayoutParams(-1, -2));
        bar.addView(hint, new LinearLayout.LayoutParams(-1, -2));

        FrameLayout.LayoutParams bl = new FrameLayout.LayoutParams(-2, -2, Gravity.TOP | Gravity.CENTER_HORIZONTAL);
        bl.topMargin = dp(18); bl.bottomMargin = dp(12);
        all.addView(bar, bl);
        updateHint(null);

        WindowManager.LayoutParams lp = new WindowManager.LayoutParams(-1, -1, WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
            WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN | WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS | WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE, PixelFormat.TRANSLUCENT);
        lp.setTitle("KeyEditor");
        w.addView(all, lp);
    }

    private View actionPill(String label, int color, Runnable r) {
        TextView t = makePill(label, color);
        t.setOnClickListener(v -> r.run());
        return t;
    }
    private View spawnPill(String label, String kind) {
        TextView t = makePill(label, BG_PILL);
        t.setOnTouchListener((v, e) -> {
            int[] loc = new int[2];
            board.getLocationOnScreen(loc);
            float bx = e.getRawX() - loc[0], by = e.getRawY() - loc[1];
            int a = e.getActionMasked();
            if (a == MotionEvent.ACTION_DOWN) {
                spawning = true; spawnKind = kind; x0 = bx; y0 = by;
                ghost = makeNew(kind, bx, by);
                board.invalidate();
                return true;
            }
            if (a == MotionEvent.ACTION_MOVE && spawning && ghost != null) {
                moveEntryTo(ghost, bx, by);
                board.invalidate();
                return true;
            }
            if ((a == MotionEvent.ACTION_UP || a == MotionEvent.ACTION_CANCEL) && spawning) {
                spawning = false;
                Keymap.Entry g = ghost; ghost = null;
                if (a == MotionEvent.ACTION_UP && g != null) {
                    int[] bl = new int[2]; bar.getLocationOnScreen(bl);
                    boolean onBar = e.getRawX() >= bl[0] && e.getRawX() <= bl[0] + bar.getWidth() && e.getRawY() >= bl[1] && e.getRawY() <= bl[1] + bar.getHeight();
                    boolean clickOnly = Math.hypot(bx - x0, by - y0) < dp(8);
                    if (onBar || clickOnly) {
                        float ox = 0.5f + ((map.all.size() % 5) - 2) * 0.08f;
                        float oy = 0.52f + ((map.all.size() / 5) % 3) * 0.09f;
                        moveEntryTo(g, ox * board.getWidth(), oy * board.getHeight());
                    }
                    commitEntry(g);
                    if ("tap".equals(kind) || "swipe".equals(kind)) {
                        updateHint("Key [" + Keymap.name(g.keys[0]) + "]: press key or mouse button (RMB/MMB/M4/M5) · Drag to move");
                    }
                }
                board.invalidate();
                return true;
            }
            return false;
        });
        return t;
    }
    private TextView makePill(String label, int color) {
        TextView t = new TextView(c);
        GradientDrawable d = new GradientDrawable(); d.setColor(color); d.setCornerRadius(dp(8));
        t.setBackground(d); t.setText(label); t.setTextSize(12); t.setTextColor(Color.WHITE);
        t.setTypeface(Typeface.create("sans-serif-medium", 0));
        t.setPadding(dp(9), dp(6), dp(9), dp(6));
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-2, -2);
        lp.setMargins(dp(3), 0, dp(3), 0);
        t.setLayoutParams(lp);
        return t;
    }

    private Keymap.Entry makeNew(String kind, float bx, float by) {
        float w = Math.max(1f, board.getWidth()), h = Math.max(1f, board.getHeight());
        float nx = Keymap.clamp(bx / w, 0.04f, 0.96f), ny = Keymap.clamp(by / h, 0.06f, 0.94f);
        if ("stick".equals(kind)) return new Keymap.Entry("stick", new int[] { KeyEvent.KEYCODE_W, KeyEvent.KEYCODE_A, KeyEvent.KEYCODE_S, KeyEvent.KEYCODE_D }, nx, ny, 0.15f);
        int k = map.nextUnusedKey();
        if ("swipe".equals(kind)) return new Keymap.Entry("swipe", new int[] { k }, nx, ny, Keymap.clamp(nx + 0.14f, 0.04f, 0.96f), ny);
        return new Keymap.Entry("tap", new int[] { k }, nx, ny);
    }
    private void moveEntryTo(Keymap.Entry e, float bx, float by) {
        float w = Math.max(1f, board.getWidth()), h = Math.max(1f, board.getHeight());
        float nx = Keymap.clamp(bx / w, 0.02f, 0.98f), ny = Keymap.clamp(by / h, 0.02f, 0.98f);
        if (e.is("swipe")) {
            float dx = e.at[2] - e.at[0], dy = e.at[3] - e.at[1];
            e.at[0] = nx; e.at[1] = ny;
            e.at[2] = Keymap.clamp(nx + dx, 0.02f, 0.98f);
            e.at[3] = Keymap.clamp(ny + dy, 0.02f, 0.98f);
        } else if (e.at.length >= 2) {
            e.at[0] = nx; e.at[1] = ny;
        }
    }
    private void commitEntry(Keymap.Entry n) {
        map.all.removeIf(e -> e.meets(n) != 0);
        map.all.add(n);
        sel = n; selSub = -1; mode = MODE_NONE;
        save();
        updateHint(null);
    }

    private void onDown(float px, float py) {
        x0 = px; y0 = py; moved = false;
        float w = Math.max(1f, board.getWidth()), h = Math.max(1f, board.getHeight()), d = density();
        if (mode == MODE_PLACE_KEY && pendingKey > 0) {
            ghost = new Keymap.Entry("tap", new int[] { pendingKey }, px / w, py / h);
            return;
        }
        // 1. Delete (x) button on any entry (top-most checked first)
        for (int i = map.all.size() - 1; i >= 0; i--) {
            Keymap.Entry e = map.all.get(i);
            PointF del = delCenter(e, w, h, d);
            if (Math.hypot(px - del.x, py - del.y) <= dp(14)) {
                map.all.remove(i);
                if (sel == e) { sel = null; selSub = -1; }
                mode = MODE_NONE;
                save(); updateHint(null);
                return;
            }
        }
        // 2. Resize handle on tap/swipe/stick
        for (int i = map.all.size() - 1; i >= 0; i--) {
            Keymap.Entry e = map.all.get(i);
            if (e.is("key")) continue;
            PointF rh = resizeCenter(e, w, h, d);
            if (Math.hypot(px - rh.x, py - rh.y) <= dp(16)) {
                sel = e; selSub = -1; mode = MODE_RESIZE;
                origScale = e.is("stick") ? e.at[2] : e.scale;
                updateHint(null);
                return;
            }
        }
        // 3. Swipe tip handle
        for (int i = map.all.size() - 1; i >= 0; i--) {
            Keymap.Entry e = map.all.get(i);
            if (!e.is("swipe")) continue;
            if (Math.hypot(px - e.at[2] * w, py - e.at[3] * h) <= dp(18)) {
                sel = e; selSub = -1; mode = MODE_TIP;
                updateHint(null);
                return;
            }
        }
        // 4. Control body (smallest hit wins if overlapping)
        Keymap.Entry hit = null; int hitSub = -1; float bestW = Float.MAX_VALUE;
        for (int i = map.all.size() - 1; i >= 0; i--) {
            Keymap.Entry e = map.all.get(i);
            RectF b = entryBox(e, map.all, w, h, d);
            if (e.is("stick")) {
                float cx = b.centerX(), cy = b.centerY(), r = b.width() / 2f;
                float subR = Math.max(15f * d, Math.min(22f * d, r * 0.36f));
                float[] dx = { 0, -r * 0.72f, 0, r * 0.72f }, dy = { -r * 0.72f, 0, r * 0.72f, 0 };
                for (int k = 0; k < 4; k++) {
                    if (Math.hypot(px - (cx + dx[k]), py - (cy + dy[k])) <= subR) {
                        hit = e; hitSub = k; bestW = 0; break;
                    }
                }
                if (hit == e) break;
            }
            if (b.contains(px, py) && b.width() < bestW) { hit = e; hitSub = -1; bestW = b.width(); }
        }
        if (hit != null) {
            sel = hit; selSub = hitSub;
            if (hit.is("key")) { mode = MODE_NONE; }
            else {
                mode = MODE_MOVE;
                origX = hit.at[0]; origY = hit.at[1];
                if (hit.is("swipe")) { origX2 = hit.at[2]; origY2 = hit.at[3]; }
            }
            updateHint(null);
            return;
        }
        sel = null; selSub = -1; mode = MODE_NONE;
        updateHint(null);
    }

    private void onMove(float px, float py) {
        float w = Math.max(1f, board.getWidth()), h = Math.max(1f, board.getHeight()), d = density();
        if (Math.hypot(px - x0, py - y0) > dp(6)) moved = true;
        if (mode == MODE_PLACE_KEY && pendingKey > 0) {
            boolean drag = Math.hypot(px - x0, py - y0) >= dp(14);
            ghost = drag
                ? new Keymap.Entry("swipe", new int[] { pendingKey }, x0 / w, y0 / h, px / w, py / h)
                : new Keymap.Entry("tap", new int[] { pendingKey }, x0 / w, y0 / h);
            return;
        }
        if (sel == null) return;
        if (mode == MODE_MOVE && moved) {
            float dx = (px - x0) / w, dy = (py - y0) / h;
            sel.at[0] = Keymap.clamp(origX + dx, 0.02f, 0.98f);
            sel.at[1] = Keymap.clamp(origY + dy, 0.02f, 0.98f);
            if (sel.is("swipe")) {
                sel.at[2] = Keymap.clamp(origX2 + dx, 0.02f, 0.98f);
                sel.at[3] = Keymap.clamp(origY2 + dy, 0.02f, 0.98f);
            }
        } else if (mode == MODE_RESIZE) {
            float cx = sel.at[0] * w, cy = sel.at[1] * h;
            float dist = (float) Math.hypot(px - cx, py - cy);
            if (sel.is("stick")) sel.at[2] = Keymap.clamp(dist / Math.min(w, h), Keymap.MIN_RADIUS, Keymap.MAX_RADIUS);
            else sel.scale = Keymap.clamp(dist / (22f * d), Keymap.MIN_SCALE, Keymap.MAX_SCALE);
        } else if (mode == MODE_TIP && sel.is("swipe")) {
            sel.at[2] = Keymap.clamp(px / w, 0.02f, 0.98f);
            sel.at[3] = Keymap.clamp(py / h, 0.02f, 0.98f);
        }
    }

    private void onUp(boolean commit) {
        if (mode == MODE_PLACE_KEY && ghost != null) {
            Keymap.Entry g = ghost; ghost = null; mode = MODE_NONE; pendingKey = 0;
            if (commit) commitEntry(g);
            return;
        }
        if (commit && (mode == MODE_MOVE && moved || mode == MODE_RESIZE || mode == MODE_TIP)) save();
        mode = MODE_NONE;
        updateHint(null);
    }

    private void key(int k) {
        if (k == KeyEvent.KEYCODE_BACK) {
            if (sel != null || mode != MODE_NONE) { sel = null; selSub = -1; mode = MODE_NONE; pendingKey = 0; ghost = null; updateHint(null); board.invalidate(); }
            else done();
            return;
        }
        if (k == KeyEvent.KEYCODE_HOME) return;
        if (sel != null) {
            if (sel.is("stick")) {
                int idx = selSub >= 0 ? selSub : 0;
                removeKeyConflict(k, sel);
                sel.keys[idx] = k;
                selSub = (idx + 1) % 4;
            } else if (sel.is("key")) {
                removeKeyConflict(k, sel);
                sel.keys[0] = k;
            } else {
                removeKeyConflict(k, sel);
                sel.keys[0] = k;
            }
            save(); updateHint(null); board.invalidate();
            return;
        }
        pendingKey = k; mode = MODE_PLACE_KEY;
        updateHint(Keymap.name(k) + ": click screen to place tap, or drag for swipe.");
        board.invalidate();
    }

    private void removeKeyConflict(int k, Keymap.Entry keep) {
        map.all.removeIf(e -> {
            if (e == keep) return false;
            for (int x : e.pressed()) if (x == k) return true;
            return false;
        });
    }

    private void updateHint(String custom) {
        if (rapidPill != null) {
            boolean on = sel != null && sel.is("rapid");
            ((GradientDrawable) rapidPill.getBackground()).setColor(on ? 0xffd97706 : BG_PILL);
        }
        if (custom != null) { hint.setText(custom); return; }
        if (sel != null) {
            if (sel.is("stick") && selSub >= 0) hint.setText("WASD [" + STICK_DIRS[selSub] + " = " + Keymap.name(sel.keys[selSub]) + "]: press a key to change · Drag to move/scale");
            else if (sel.is("rapid")) hint.setText("Rapid [" + sel.name() + "]: hold to repeat-tap · Click Rapid to turn off · × to delete");
            else hint.setText("Selected [" + sel.name() + "]: press a key to change · Click Rapid for repeat-tap · × to delete");
        } else {
            hint.setText("Click or drag +Key / +WASD / +Swipe · Press key or mouse button (or LMB/Rapid) · × to delete");
        }
    }

    private void save() { map.on = true; map.write(); }
    private void done() {
        now = null;
        w.removeView(all);
        Misc.Ime.away(false);
        Sys.host("keys");
        syncHud();
    }

    // ---- shared geometry & drawing (editor + passive HUD) ----
    private static RectF entryBox(Keymap.Entry e, List<Keymap.Entry> all, float w, float h, float d) {
        float baseR = 22f * d;
        if (e.is("key")) {
            int n = 0, rows = Math.max(1, (int) (h * 0.65f / (42f * d)));
            for (Keymap.Entry o : all) { if (o == e) break; if (o.is("key")) n++; }
            float l = 8f * d + n / rows * 124f * d, t = h * 0.3f + n % rows * 42f * d;
            return new RectF(l, t, l + 116f * d, t + 34f * d);
        }
        float r = e.is("stick") ? Math.max(baseR, e.at[2] * Math.min(w, h)) : baseR * e.scale;
        return new RectF(e.at[0] * w - r, e.at[1] * h - r, e.at[0] * w + r, e.at[1] * h + r);
    }
    private PointF delCenter(Keymap.Entry e, float w, float h, float d) {
        RectF b = entryBox(e, map.all, w, h, d);
        if (e.is("key")) return new PointF(b.right - 2f * d, b.top + 2f * d);
        float r = b.width() / 2f;
        return new PointF(b.centerX() + r * 0.72f, b.centerY() - r * 0.72f);
    }
    private PointF resizeCenter(Keymap.Entry e, float w, float h, float d) {
        RectF b = entryBox(e, map.all, w, h, d);
        float r = b.width() / 2f;
        return new PointF(b.centerX() + r * 0.72f, b.centerY() + r * 0.72f);
    }
    private static void drawControl(Canvas g, Paint p, Keymap.Entry e, List<Keymap.Entry> all, float w, float h, float d, boolean editing, boolean selected, int sub) {
        RectF b = entryBox(e, all, w, h, d);
        if (e.is("key") && !editing) return;
        float cx = b.centerX(), cy = b.centerY(), r = b.width() / 2f;
        int fill = selected ? BG_SEL : BG_CTRL;
        int stroke = selected ? BG_HANDLE : e.is("rapid") ? 0xfff59e0b : Color.WHITE;
        if (e.is("key")) {
            drawShape(g, p, fill, stroke, 2f * d, () -> g.drawRoundRect(b, 17f * d, 17f * d, p));
            drawWord(g, p, cx, cy, e.name(), b.width() - 22f * d, 14f * d);
            if (editing) drawDeleteBadge(g, p, b.right - 2f * d, b.top + 2f * d, d);
            return;
        }
        if (e.is("stick")) {
            drawShape(g, p, selected ? 0x551d4ed8 : 0x44182848, stroke, 2f * d, () -> g.drawCircle(cx, cy, r, p));
            float subR = Math.max(13f * d, Math.min(20f * d, r * 0.34f));
            float[] dx = { 0, -r * 0.72f, 0, r * 0.72f }, dy = { -r * 0.72f, 0, r * 0.72f, 0 };
            for (int i = 0; i < 4; i++) {
                boolean subSel = selected && sub == i;
                final float sx = cx + dx[i], sy = cy + dy[i];
                drawShape(g, p, subSel ? BG_HANDLE : fill, subSel ? Color.WHITE : stroke, 1.5f * d, () -> g.drawCircle(sx, sy, subR, p));
                drawWord(g, p, sx, sy, Keymap.name(e.keys[i]), subR * 1.5f, subR * 0.85f);
            }
            if (editing) {
                drawDeleteBadge(g, p, cx + r * 0.72f, cy - r * 0.72f, d);
                drawResizeBadge(g, p, cx + r * 0.72f, cy + r * 0.72f, d);
            }
            return;
        }
        if (e.is("swipe")) {
            float ex = e.at[2] * w, ey = e.at[3] * h, a = 12f * d, ang = (float) Math.atan2(ey - cy, ex - cx);
            p.setStyle(Paint.Style.STROKE); p.setStrokeWidth(3f * d); p.setStrokeCap(Paint.Cap.ROUND); p.setColor(stroke);
            g.drawLine(cx, cy, ex, ey, p);
            for (float s : new float[] { 2.6f, -2.6f }) g.drawLine(ex, ey, ex + a * (float) Math.cos(ang + s), ey + a * (float) Math.sin(ang + s), p);
            if (editing) drawShape(g, p, BG_HANDLE, Color.WHITE, 1.5f * d, () -> g.drawCircle(ex, ey, 7f * d, p));
        }
        drawShape(g, p, fill, stroke, 2f * d, () -> g.drawCircle(cx, cy, r, p));
        drawWord(g, p, cx, cy, Keymap.name(e.keys[0]), r * 1.5f, r * 0.72f);
        if (e.is("rapid")) {
            float br = 7.5f * d;
            float rx = cx - r * 0.72f, ry = cy - r * 0.72f;
            drawShape(g, p, 0xffd97706, Color.WHITE, 1.2f * d, () -> g.drawCircle(rx, ry, br, p));
            drawWord(g, p, rx, ry, "R", br * 1.4f, br * 1.2f);
        }
        if (editing) {
            drawDeleteBadge(g, p, cx + r * 0.72f, cy - r * 0.72f, d);
            drawResizeBadge(g, p, cx + r * 0.72f, cy + r * 0.72f, d);
        }
    }
    private static void drawDeleteBadge(Canvas g, Paint p, float x, float y, float d) {
        float br = 9.5f * d;
        drawShape(g, p, BG_RED, Color.WHITE, 1.5f * d, () -> g.drawCircle(x, y, br, p));
        float k = 3.8f * d;
        p.setStyle(Paint.Style.STROKE); p.setStrokeWidth(2f * d); p.setStrokeCap(Paint.Cap.ROUND); p.setColor(Color.WHITE);
        g.drawLine(x - k, y - k, x + k, y + k, p);
        g.drawLine(x + k, y - k, x - k, y + k, p);
    }
    private static void drawResizeBadge(Canvas g, Paint p, float x, float y, float d) {
        float br = 8.5f * d;
        drawShape(g, p, BG_HANDLE, Color.WHITE, 1.5f * d, () -> g.drawCircle(x, y, br, p));
        float k = 3.2f * d;
        p.setStyle(Paint.Style.STROKE); p.setStrokeWidth(1.6f * d); p.setStrokeCap(Paint.Cap.ROUND); p.setColor(0xff0d1424);
        g.drawLine(x - k, y - k, x + k, y + k, p);
        g.drawLine(x + k, y + k - 2.6f * d, x + k, y + k, p);
        g.drawLine(x + k - 2.6f * d, y + k, x + k, y + k, p);
    }
    private static void drawShape(Canvas g, Paint p, int fill, int stroke, float sw, Runnable r) {
        p.setStyle(Paint.Style.FILL); p.setColor(fill); r.run();
        p.setStyle(Paint.Style.STROKE); p.setStrokeWidth(sw); p.setColor(stroke); r.run();
    }
    private static void drawWord(Canvas g, Paint p, float x, float y, String s, float room, float size) {
        p.setStyle(Paint.Style.FILL); p.setColor(Color.WHITE); p.setTypeface(Typeface.create("sans-serif-medium", 0)); p.setTextAlign(Paint.Align.CENTER);
        p.setTextSize(s.length() == 1 && s.charAt(0) > 0x2000 ? size * 1.25f : size);
        float n = p.measureText(s);
        if (n > room && n > 0) p.setTextSize(p.getTextSize() * room / n);
        g.drawText(s, x, y - (p.ascent() + p.descent()) / 2f, p);
    }
}
