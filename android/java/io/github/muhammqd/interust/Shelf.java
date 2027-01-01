package io.github.muhammqd.interust;

import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.Matrix;
import android.media.ExifInterface;
import android.view.View;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/** The pictures: how the tabs look, the logos of websites, the wallpaper. */
final class Shelf implements Paper.Pictures {
    private static final int TABS = 12, LOGOS = 400;
    private final File logos, wall;
    private final Map<String, Bitmap> kept = new HashMap<>();
    private final LinkedHashMap<String, Bitmap> tabs = new LinkedHashMap<>();
    private String wallName = "";

    Shelf(File dir) {
        logos = new File(dir, "logos");
        wall = new File(dir, "wall.jpg");
        logos.mkdirs();
    }

    @Override
    public Bitmap get(String name) {
        if (name.startsWith("tab:")) return tabs.get(name);
        if (name.startsWith("logo:")) {
            if (!kept.containsKey(name)) {
                if (kept.size() > 60) kept.clear();
                kept.put(name, seen(BitmapFactory.decodeFile(logo(name.substring(5)).getPath())));
            }
            return kept.get(name);
        }
        if (!wallName.equals(name)) {
            kept.put("wall", BitmapFactory.decodeFile(wall.getPath()));
            wallName = name;
        }
        return kept.get("wall");
    }

    /** Some logos are black on nothing, like the one of GitHub. On a dark ground they need something light behind them. */
    private static Bitmap seen(Bitmap b) {
        if (b == null) return null;
        int w = b.getWidth(), h = b.getHeight(), dark = 0, ink = 0, all = 0;
        for (int y = 0; y < h; y += Math.max(1, h / 24)) {
            for (int x = 0; x < w; x += Math.max(1, w / 24)) {
                int c = b.getPixel(x, y);
                all++;
                if (c >>> 24 < 128) continue;
                ink++;
                if (((c >> 16 & 255) * 3 + (c >> 8 & 255) * 6 + (c & 255)) / 10 < 80) dark++;
            }
        }
        if (ink == 0 || dark < ink * 0.85 || ink > all * 0.93) return b;
        int n = Math.max(w, h) * 4 / 3;
        Bitmap r = Bitmap.createBitmap(n, n, Bitmap.Config.ARGB_8888);
        Canvas c = new Canvas(r);
        c.drawColor(0xfff1f2f4);
        c.drawBitmap(b, (n - w) / 2f, (n - h) / 2f, null);
        return r;
    }

    private File logo(String host) {
        return new File(logos, host.replaceAll("[^\\p{L}\\p{N}.-]", "_") + ".png");
    }

    /** The websites whose logo is there. */
    List<String> hosts() {
        List<String> l = new ArrayList<>();
        File[] all = logos.listFiles();
        if (all == null) return l;
        for (File f : all) {
            String n = f.getName();
            if (all.length > LOGOS && f.lastModified() < System.currentTimeMillis() - 30L * 86400000L) f.delete();
            else if (n.endsWith(".png")) l.add(n.substring(0, n.length() - 4));
        }
        return l;
    }

    void keepOnly(List<String> hosts) {
        for (String h : hosts()) if (!hosts.contains(h)) logo(h).delete();
        kept.clear();
        wallName = "";
    }

    boolean has(String host) {
        return logo(host).exists();
    }

    boolean save(String host, Bitmap b) {
        if (host.isEmpty() || b == null) return false;
        int m = Math.max(b.getWidth(), b.getHeight());
        if (m > 192) b = Bitmap.createScaledBitmap(b, b.getWidth() * 192 / m, b.getHeight() * 192 / m, true);
        return write(b, logo(host), Bitmap.CompressFormat.PNG);
    }

    void forget(String host) {
        kept.remove("logo:" + host);
    }

    private static boolean write(Bitmap b, File to, Bitmap.CompressFormat how) {
        File tmp = new File(to.getPath() + ".new");
        try (FileOutputStream o = new FileOutputStream(tmp)) {
            b.compress(how, 90, o);
        } catch (IOException e) {
            tmp.delete();
            return false;
        }
        return tmp.renameTo(to);
    }

    /** What the page looks like now, small. */
    void snap(long id, View page) {
        if (page.getWidth() < 8 || page.getHeight() < 8) return;
        try {
            Bitmap b = Bitmap.createBitmap(page.getWidth() / 4, page.getHeight() / 4, Bitmap.Config.RGB_565);
            Canvas c = new Canvas(b);
            c.drawColor(0xffffffff);
            c.scale(.25f, .25f);
            c.translate(-page.getScrollX(), -page.getScrollY());
            page.draw(c);
            keep(id, b);
        } catch (RuntimeException | OutOfMemoryError e) {
            // then its card shows a letter
        }
    }

    /** The same, copied from the screen. */
    void snapped(long id, Bitmap b) {
        Bitmap small = b.copy(Bitmap.Config.RGB_565, false); // half the memory
        keep(id, small == null ? b : small);
    }

    private void keep(long id, Bitmap b) {
        tabs.remove("tab:" + id);
        tabs.put("tab:" + id, b);
        if (tabs.size() > TABS) tabs.remove(tabs.keySet().iterator().next());
    }

    void drop(long id) {
        tabs.remove("tab:" + id);
    }

    void less() {
        tabs.clear();
        kept.clear();
        wallName = "";
    }

    /** A picture of the user becomes the wallpaper, no larger than the screen needs. Takes a moment. */
    boolean paper(InputStream in, File cache, int most) {
        File raw = new File(cache, "wall.raw");
        try {
            try (FileOutputStream o = new FileOutputStream(raw)) {
                copy(in, o, 100 << 20);
            }
            BitmapFactory.Options q = new BitmapFactory.Options();
            q.inJustDecodeBounds = true;
            BitmapFactory.decodeFile(raw.getPath(), q);
            int m = Math.max(q.outWidth, q.outHeight);
            if (m <= 0) return false;
            q = new BitmapFactory.Options();
            q.inSampleSize = Math.max(1, Integer.highestOneBit(m / most));
            Bitmap b = BitmapFactory.decodeFile(raw.getPath(), q);
            if (b == null) return false;
            // cameras store pictures lying on their side, and say so
            int turn = 0;
            switch (new ExifInterface(raw.getPath()).getAttributeInt(ExifInterface.TAG_ORIENTATION, 1)) {
                case ExifInterface.ORIENTATION_ROTATE_90: turn = 90; break;
                case ExifInterface.ORIENTATION_ROTATE_180: turn = 180; break;
                case ExifInterface.ORIENTATION_ROTATE_270: turn = 270; break;
                default: break;
            }
            float s = Math.min(1, most / (float) Math.max(b.getWidth(), b.getHeight()));
            if (s < 1 || turn != 0) {
                Matrix x = new Matrix();
                x.postScale(s, s);
                x.postRotate(turn);
                b = Bitmap.createBitmap(b, 0, 0, b.getWidth(), b.getHeight(), x, true);
            }
            return write(b, wall, Bitmap.CompressFormat.JPEG);
        } catch (IOException | RuntimeException | OutOfMemoryError e) {
            return false;
        } finally {
            raw.delete();
        }
    }

    void noPaper() {
        wall.delete();
        kept.remove("wall");
    }

    // ------------------------------------------------------------ from the internet

    static void copy(InputStream in, java.io.OutputStream o, long most) throws IOException {
        byte[] b = new byte[16384];
        for (int n; (n = in.read(b)) > 0; ) {
            if ((most -= n) < 0) throw new IOException("too large");
            o.write(b, 0, n);
        }
    }

    /** The first bytes of an address, and in `at` where it led to; null: nothing there. */
    static byte[] get(String url, int most, String[] at) {
        HttpURLConnection c = null;
        try {
            for (int i = 0; i < 6; i++) {
                if (!url.startsWith("https://") && !url.startsWith("http://")) return null;
                c = (HttpURLConnection) new URL(url).openConnection();
                c.setConnectTimeout(8000);
                c.setReadTimeout(8000);
                c.setInstanceFollowRedirects(false);
                c.setRequestProperty("User-Agent", "Mozilla/5.0 (Linux; Android 10; K) Interust");
                int code = c.getResponseCode();
                String to = c.getHeaderField("Location");
                if (code < 300 || code > 399 || to == null) {
                    if (code != 200) return null;
                    at[0] = url;
                    ByteArrayOutputStream o = new ByteArrayOutputStream();
                    try (InputStream in = c.getInputStream()) {
                        byte[] b = new byte[16384];
                        for (int n; o.size() < most && (n = in.read(b)) > 0; ) o.write(b, 0, n);
                    }
                    return o.toByteArray();
                }
                url = new URL(new URL(url), to).toString();
                c.disconnect();
            }
        } catch (IOException | RuntimeException e) {
            return null;
        } finally {
            if (c != null) c.disconnect();
        }
        return null;
    }

    /** The first of these that is a picture of a good size, or the largest. */
    static Bitmap logoFrom(List<String> urls) {
        Bitmap best = null;
        for (String u : urls) {
            byte[] b = get(u, 400000, new String[1]);
            Bitmap m = b == null ? null : BitmapFactory.decodeByteArray(b, 0, b.length);
            if (m != null && (best == null || m.getWidth() > best.getWidth())) best = m;
            if (best != null && best.getWidth() >= 72) break;
        }
        return best;
    }
}
