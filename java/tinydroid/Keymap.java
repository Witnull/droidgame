package tinydroid;

import android.view.*;
import java.io.*;
import java.util.*;

import static tinydroid.Sys.tr;

final class Keymap {
    private static final File DIR = new File("/data/system/keys");
    private static final List<String> DOES = Arrays.asList("tap", "rapid", "swipe", "stick", "key");
    private static final int[] KEYS = { 1, 1, 1, 4, 2 }, PLACES = { 2, 2, 4, 3, 0 };
    static final float DEFAULT_ALPHA = 0.3f, MIN_SCALE = 0.5f, MAX_SCALE = 2.5f, MIN_RADIUS = 0.06f, MAX_RADIUS = 0.38f;
    private static final int[] FALLBACK_KEYS = {
        KeyEvent.KEYCODE_SPACE, KeyEvent.KEYCODE_J, KeyEvent.KEYCODE_K, KeyEvent.KEYCODE_L,
        KeyEvent.KEYCODE_U, KeyEvent.KEYCODE_I, KeyEvent.KEYCODE_O, KeyEvent.KEYCODE_E,
        KeyEvent.KEYCODE_Q, KeyEvent.KEYCODE_R, KeyEvent.KEYCODE_F, KeyEvent.KEYCODE_G,
        KeyEvent.KEYCODE_1, KeyEvent.KEYCODE_2, KeyEvent.KEYCODE_3, KeyEvent.KEYCODE_4,
        KeyEvent.KEYCODE_5, KeyEvent.KEYCODE_6, KeyEvent.KEYCODE_Z, KeyEvent.KEYCODE_X,
        KeyEvent.KEYCODE_C, KeyEvent.KEYCODE_V
    };

    static final class Entry {
        String does; final int[] keys; final float[] at; float scale = 1f;
        Entry(String does, int[] keys, float... at) {
            this.does = does; this.keys = keys; this.at = at;
            for (int i = 0; i < at.length; i++) at[i] = Math.max(0, Math.min(1, at[i]));
        }
        Entry scaled(float s) { this.scale = clamp(s, MIN_SCALE, MAX_SCALE); return this; }
        void toggleRapid() { if (is("tap")) does = "rapid"; else if (is("rapid")) does = "tap"; }
        static Entry of(String l) {
            String[] w = l.trim().split("\\s+");
            int d = DOES.indexOf(w[0]);
            if (d < 0 || w.length < 1 + KEYS[d] + PLACES[d]) return null;
            int[] k = new int[KEYS[d]]; float[] p = new float[PLACES[d]];
            float sc = 1f;
            try {
                for (int i = 0; i < k.length; i++) { k[i] = Integer.parseInt(w[1 + i]); if (k[i] < 1 || k[i] > 999 || k[i] == 820) return null; }
                for (int i = 0; i < p.length; i++) { p[i] = Float.parseFloat(w[1 + k.length + i]); if (!(p[i] >= 0 && p[i] <= 1)) return null; }
                int extra = 1 + k.length + p.length;
                if ((w[0].equals("tap") || w[0].equals("rapid") || w[0].equals("swipe")) && w.length > extra) {
                    float s = Float.parseFloat(w[extra]);
                    if (s >= MIN_SCALE && s <= MAX_SCALE) sc = s;
                }
            } catch (NumberFormatException e) { return null; }
            if (w[0].equals("key") && (pad(k[1]) || mouse(k[1]))) return null;
            Entry e = new Entry(w[0], k, p).scaled(sc);
            for (int x : e.pressed()) if (x == KeyEvent.KEYCODE_HOME || x == KeyEvent.KEYCODE_BACK) return null;
            return e;
        }
        boolean is(String what) { return does.equals(what); }
        int[] pressed() { return is("key") ? new int[] { keys[0] } : keys; }
        int meets(Entry e) { for (int k : pressed()) for (int o : e.pressed()) if (k == o) return k; return 0; }
        String name() { StringBuilder b = new StringBuilder(); for (int k : keys) b.append(b.length() == 0 ? "" : is("key") ? " → " : " ").append(Keymap.name(k)); return b.toString(); }
        @Override public String toString() {
            StringBuilder b = new StringBuilder(does);
            for (int k : keys) b.append(' ').append(k);
            for (float p : at) b.append(String.format(Locale.ROOT, " %.4f", p));
            if ((is("tap") || is("rapid") || is("swipe")) && Math.abs(scale - 1f) > 0.005f) b.append(String.format(Locale.ROOT, " %.2f", scale));
            return b.toString();
        }
    }

    static float clamp(float v, float lo, float hi) { return Math.max(lo, Math.min(hi, v)); }

    final String pkg;
    boolean on = true;
    float alpha = DEFAULT_ALPHA;
    final ArrayList<Entry> all = new ArrayList<>();
    Keymap(String pkg) {
        this.pkg = pkg;
        File f = new File(DIR, pkg);
        if (f.exists()) try {
            for (String l : Apps.read(f).split("\n")) {
                String t = l.trim();
                if (t.equals("off")) { on = false; continue; }
                if (t.startsWith("alpha ")) {
                    try { float a = Float.parseFloat(t.substring(6).trim()); if (a >= 0f && a <= 1f) alpha = a; } catch (NumberFormatException ignored) { }
                    continue;
                }
                Entry e = Entry.of(t);
                if (e != null) all.add(e);
            }
        } catch (IOException e) { }
    }
    int nextUnusedKey() {
        outer: for (int k : FALLBACK_KEYS) {
            for (Entry e : all) for (int used : e.pressed()) if (used == k) continue outer;
            return k;
        }
        return KeyEvent.KEYCODE_SPACE;
    }
    void write() {
        if (all.isEmpty()) { new File(DIR, pkg).delete(); return; }
        StringBuilder b = new StringBuilder();
        if (!on) b.append("off\n");
        b.append(String.format(Locale.ROOT, "alpha %.2f\n", clamp(alpha, 0f, 1f)));
        for (Entry e : all) b.append(e).append('\n');
        Apps.write(new File(DIR, pkg), b.toString().getBytes());
    }
    static void delete(String pkg) { new File(DIR, pkg).delete(); }
    static List<String> apps() { ArrayList<String> r = new ArrayList<>(); String[] l = DIR.list(); if (l != null) for (String s : l) if (!s.endsWith("~")) r.add(s); return r; }

    static boolean pad(int k) { return k >= 800 && k < 820; }
    static boolean mouse(int k) { return k >= 830 && k < 835; }
    private static final String[] PAD = { "A○", "B○", "X○", "Y○", "L1", "R1", "L2", "R2", "Select", "Start", "L3", "R3", "D↑", "D↓", "D←", "D→", "L↑", "L↓", "L←", "L→" };
    private static final String[] MOUSE = { "LMB", "RMB", "MMB", "M4", "M5" };
    static String name(int k) {
        if (pad(k)) return PAD[k - 800];
        if (mouse(k)) return MOUSE[k - 830];
        switch (k) {
            case KeyEvent.KEYCODE_DPAD_UP: return "↑"; case KeyEvent.KEYCODE_DPAD_DOWN: return "↓"; case KeyEvent.KEYCODE_DPAD_LEFT: return "←"; case KeyEvent.KEYCODE_DPAD_RIGHT: return "→";
            case KeyEvent.KEYCODE_SPACE: return tr("Space"); case KeyEvent.KEYCODE_DEL: return "Backspace"; case KeyEvent.KEYCODE_FORWARD_DEL: return "Delete";
            case KeyEvent.KEYCODE_MOVE_HOME: return "Home"; case KeyEvent.KEYCODE_MOVE_END: return "End";
        }
        char c = KeyCharacterMap.load(KeyCharacterMap.VIRTUAL_KEYBOARD).getDisplayLabel(k);
        if (c > ' ') return String.valueOf(c);
        String s = KeyEvent.keyCodeToString(k).replace("KEYCODE_", "").replace('_', ' ');
        return s.charAt(0) + s.substring(1).toLowerCase(Locale.ROOT);
    }
}
