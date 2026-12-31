package io.github.muhammqd.interust;

import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.net.Uri;
import android.os.Build;
import android.os.Environment;
import android.os.ParcelFileDescriptor;
import android.provider.DocumentsContract;
import android.webkit.CookieManager;

import org.json.JSONArray;

import java.io.File;
import java.io.FileNotFoundException;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

/**
 * One download. What it does is said to `Main` word by word; the list of downloads is in the Rust part.
 *
 * It begins with one connection. If the file is large and the website can also send a part of it, up to three
 * helpers join in: each takes half of the largest piece that is still missing. If they are refused, all goes
 * on with the one connection.
 */
final class Fetch extends Thread {
    interface Word {
        void say(String what, long id, Object... more);
    }

    /** all that run now */
    static final Map<Long, Fetch> ALL = new ConcurrentHashMap<>();
    /** KB per second for all together, 0: as fast as it goes */
    static volatile long limit;
    /** large files in several parts at once */
    static volatile boolean fast = true;
    private static final int PARTS = 4;
    private static final String PART_OF = ".part";
    /** so much has to be missing for it, and so small may a part be */
    private static final long LARGE = 5000000, PART = 2000000;
    /** the end of a file whose size nobody knows */
    private static final long OPEN = Long.MAX_VALUE;
    private static final Uri DOWNLOADS = Uri.parse("content://media/external/downloads");
    private static final int TRIES = 6;

    final long id;
    final String name;
    volatile long got, size;
    private final Context context;
    private final Word word;
    private final String url, type, page, agent;
    /** the folder that the user has chosen; empty: Downloads */
    private final String dir;
    private volatile String file;
    private volatile boolean stop;
    /** given up: what is there goes, too */
    private volatile boolean discard;

    /** A piece that is missing: from `at` up to `end`, that one not included. */
    private static final class Gap {
        long at, end;
        /** somebody loads it */
        boolean busy;

        Gap(long at, long end) {
            this.at = at;
            this.end = end;
        }
    }

    /** All that is missing, in its order. Who reads or changes it, or `got`, or writes into the file, holds it. */
    private final List<Gap> gaps = new ArrayList<>();
    private int helpers;
    /** the website does not want to send several parts */
    private volatile boolean alone;
    /** where the file really is, and how one can tell it from another one */
    private volatile String where = "", mark = "";

    /** `todo`: the pieces that are missing, if it is not just all from `from` on. */
    Fetch(Context context, Word word, long id, String url, String name, String type, String page, String file, long from, long size, String agent, JSONArray todo, String dir) {
        this.context = context;
        this.word = word;
        this.id = id;
        this.url = url;
        this.name = name;
        this.type = type;
        this.page = page;
        this.file = file;
        this.got = from;
        this.size = size;
        this.agent = agent;
        this.dir = dir;
        long missing = 0, last = -1;
        for (int i = 0; todo != null && i < todo.length(); i++) {
            JSONArray g = todo.optJSONArray(i);
            long at = g == null ? -1 : g.optLong(0, -1), end = g == null ? -1 : g.optLong(1, -1);
            if (at <= last || end <= at || end > size) {
                missing = -1;
                break;
            }
            gaps.add(new Gap(at, end));
            missing += end - at;
            last = end;
        }
        if (gaps.isEmpty() || size - missing != from) {
            boolean odd = todo != null && todo.length() > 0; // then nobody knows what is in the file
            gaps.clear();
            gaps.add(new Gap(odd ? 0 : from, OPEN));
            if (odd) got = 0;
        }
        ALL.put(id, this);
    }

    /** Pause. What is there stays there. */
    static void hold(long id) {
        Fetch f = ALL.get(id);
        if (f != null) {
            f.stop = true;
            f.interrupt();
        }
    }

    /** Not wanted any more. */
    static void cancel(Context c, long id, String file) {
        Fetch f = ALL.get(id);
        if (f != null) {
            f.discard = true; // (it may have made a file that nobody else knows of yet)
            hold(id);
        }
        trash(c, file);
    }

    /** A thing that will not get better by trying again. */
    private static final class Over extends IOException {
        Over(String why) {
            super(why);
        }
    }

    @Override
    public void run() {
        String why = "";
        int left = TRIES;
        try {
            while (true) {
                long was = got;
                try {
                    if (once() && !discard) {
                        finish();
                        ALL.remove(id, this);
                        word.say("saved", id, "got", got, "size", got, "file", file, "todo", new JSONArray());
                        return;
                    }
                    break; // paused
                } catch (Over e) {
                    why = e.getMessage();
                    break;
                } catch (IOException | RuntimeException e) {
                    if (stop) break;
                    if (String.valueOf(e.getMessage()).contains("ENOSPC")) {
                        why = "The phone is full";
                        break;
                    }
                    why = "No connection";
                    if (got > was) left = TRIES; // it does get on
                    if (--left <= 0) break;
                    sleep(1500L * (TRIES - left));
                }
            }
        } catch (InterruptedException e) {
            // paused
        }
        boolean paused = stop, last = ALL.remove(id, this);
        stop = true; // for the helpers
        synchronized (gaps) { // nobody writes any more
            if (discard) {
                trash(context, file);
                return;
            }
            if (!paused) word.say("lost", id, "got", got, "size", size, "why", why, "file", file, "todo", todo());
            else if (last) word.say("got", id, "got", got, "size", size, "speed", 0, "file", file, "todo", todo());
        }
    }

    /** The pieces that are missing. Those that touch each other are one. */
    private List<Gap> missing() {
        List<Gap> l = new ArrayList<>();
        synchronized (gaps) {
            for (Gap g : gaps) {
                Gap was = l.isEmpty() ? null : l.get(l.size() - 1);
                if (was != null && was.end == g.at) was.end = g.end;
                else l.add(new Gap(g.at, g.end));
            }
        }
        return l;
    }

    /** The same for the Rust part, which keeps it; nothing, if it is just all from `got` on. */
    private JSONArray todo() {
        JSONArray l = new JSONArray();
        synchronized (gaps) {
            List<Gap> m = missing();
            if (m.size() == 1 && m.get(0).at == got) return l;
            for (Gap g : m) l.put(new JSONArray().put(g.at).put(g.end));
        }
        return l;
    }

    /** A piece to load: one that nobody has, or else half of the largest one. Null: there is nothing to do. */
    private Gap take() {
        synchronized (gaps) {
            Gap most = null;
            for (Gap g : gaps) {
                if (!g.busy) {
                    g.busy = true;
                    return g;
                }
                if (g.end != OPEN && (most == null || g.end - g.at > most.end - most.at)) most = g;
            }
            if (most == null || most.end - most.at < 2 * PART) return null;
            Gap g = new Gap(most.at + (most.end - most.at) / 2, most.end);
            g.busy = true;
            most.end = g.at;
            gaps.add(gaps.indexOf(most) + 1, g);
            return g;
        }
    }

    private void release(Gap g) {
        synchronized (gaps) {
            g.busy = false;
            gaps.notifyAll();
        }
    }

    /** Nothing that is there can be used. The piece that takes its place is for the caller. */
    private Gap restart() {
        synchronized (gaps) {
            gaps.clear(); // (a helper sees that its piece is gone)
            Gap g = new Gap(0, OPEN);
            g.busy = true;
            gaps.add(g);
            got = 0;
            return g;
        }
    }

    /** From where it is to the end. False: the user has stopped it. */
    private boolean once() throws IOException, InterruptedException {
        Gap g;
        synchronized (gaps) {
            g = gaps.isEmpty() || gaps.get(0).busy ? null : gaps.get(0);
            if (g != null) g.busy = true;
        }
        if (g != null) {
            try {
                HttpURLConnection c = open(url, page, agent, g.at, OPEN);
                try {
                    int code = c.getResponseCode();
                    if (code == 416 && g.at > 0 && size == g.at) return true;
                    if (got > 0 && (code == 200 || code == 416) && g.at > 0) {
                        // the server cannot go on in the middle, or has another file by now
                        g = restart();
                        if (code == 416) throw new IOException("again");
                    }
                    if (code != 200 && code != 206) throw code == 429 || code >= 500 ? new IOException("busy") : new Over("The website refused it (" + code + ")");
                    String kind = c.getContentType() == null ? "" : c.getContentType();
                    if (kind.startsWith("text/html") && !type.isEmpty() && !type.startsWith("text/html") && !name.matches("(?i).*\\.html?")) throw new Over("The website sent a page instead of the file");
                    if (code == 206) {
                        String r = c.getHeaderField("Content-Range");
                        if (r == null || !r.startsWith("bytes " + g.at + "-")) {
                            g = restart();
                            throw new IOException("another part");
                        }
                    }
                    long rest = c.getContentLengthLong(), all = rest < 0 ? 0 : g.at + rest;
                    if (got > 0 && size > 0 && all != size) {
                        g = restart(); // not the file it was
                        throw new IOException("changed");
                    }
                    where = c.getURL().toString();
                    mark = mark(c);
                    synchronized (gaps) {
                        size = all;
                        Gap last = gaps.get(gaps.size() - 1);
                        if (all > 0 && last.end == OPEN) last.end = all;
                        if (last.at >= last.end) gaps.remove(last); // all was there already
                    }
                    if (stop) return false;
                    try (ParcelFileDescriptor d = place(); FileOutputStream o = new FileOutputStream(d.getFileDescriptor()); InputStream in = c.getInputStream()) {
                        synchronized (gaps) {
                            told = System.nanoTime();
                            then = got;
                            if (gaps.size() == 1 && (g.end == OPEN || g.end == size)) o.getChannel().truncate(g.at);
                            o.getChannel().position(g.at);
                        }
                        word.say("got", id, "got", got, "size", size, "speed", 0, "file", file, "todo", todo());
                        help(code == 206 || "bytes".equalsIgnoreCase(c.getHeaderField("Accept-Ranges")));
                        read(in, o, g);
                    }
                } finally {
                    c.disconnect();
                }
            } finally {
                release(g);
            }
        }
        // its own piece is done; what is left?
        while (true) {
            synchronized (gaps) {
                if (stop) return false;
                if (gaps.isEmpty()) return true;
                g = take();
                if (g == null) {
                    gaps.wait(500); // the helpers have it
                    continue;
                }
            }
            try {
                piece(g);
            } catch (Over e) {
                throw new IOException("again"); // once more like the first time
            } finally {
                release(g);
            }
        }
    }

    private void help(boolean parts) {
        long l = limit;
        // (below a limit one connection is fast enough)
        if (!parts || !fast || alone || size <= 0 || size - got < LARGE || l > 0 && l < 4000) return;
        synchronized (gaps) {
            for (; helpers < PARTS - 1; helpers++) new Helper().start();
        }
    }

    private final class Helper extends Thread {
        @Override
        public void run() {
            try {
                for (Gap g; !stop && (g = take()) != null; ) {
                    try {
                        piece(g);
                    } finally {
                        release(g);
                    }
                }
            } catch (Over e) {
                alone = true;
            } catch (IOException | RuntimeException | InterruptedException e) {
                // the others take what it leaves
            } finally {
                synchronized (gaps) {
                    helpers--;
                    gaps.notifyAll();
                }
            }
        }
    }

    /** Which file it is, as far as the website says. */
    private static String mark(HttpURLConnection c) {
        String e = c.getHeaderField("ETag"), m = c.getHeaderField("Last-Modified");
        return e != null ? e : m != null ? m : "";
    }

    /** Loads one piece from the middle, over a connection of its own. */
    private void piece(Gap g) throws IOException, InterruptedException {
        long at, end;
        synchronized (gaps) {
            at = g.at;
            end = g.end;
        }
        HttpURLConnection c = open(where, page, agent, at, end);
        try {
            String r = c.getHeaderField("Content-Range");
            if (c.getResponseCode() != 206 || r == null || !r.startsWith("bytes " + at + "-") || !r.endsWith("/" + size) || !mark(c).equals(mark)) throw new Over("not in parts");
            if (stop) return;
            try (ParcelFileDescriptor d = descriptor(); FileOutputStream o = new FileOutputStream(d.getFileDescriptor()); InputStream in = c.getInputStream()) {
                o.getChannel().position(at);
                read(in, o, g);
            }
        } finally {
            c.disconnect();
        }
    }

    /** Takes in what comes, up to the end of this piece. That may come closer meanwhile, when a helper takes the rest. */
    private void read(InputStream in, FileOutputStream o, Gap g) throws IOException, InterruptedException {
        byte[] b = new byte[65536];
        for (boolean more = true; more; ) {
            int n = stop ? 0 : in.read(b, 0, Pace.part(b.length));
            synchronized (gaps) {
                // stopped: a new one may be at work on the same file already
                if (stop || !gaps.contains(g)) return;
                if (n < 0) {
                    // a connection that ends early is not the end of the file
                    if (g.end != OPEN) throw new IOException("cut off");
                    gaps.remove(g);
                    break;
                }
                n = (int) Math.min(n, g.end - g.at);
                o.write(b, 0, n);
                g.at += n;
                got += n;
                more = g.at < g.end;
                if (!more) gaps.remove(g);
            }
            tell();
            if (more) Pace.wait(n);
        }
        o.getFD().sync();
    }

    private long told, then;

    /** Twice a second it says how far it is. */
    private void tell() {
        synchronized (gaps) {
            long t = System.nanoTime();
            if (then > got) then = got;
            if (t - told < 500000000L || stop) return;
            word.say("got", id, "got", got, "size", size, "speed", (long) ((got - then) * 1e9 / (t - told)), "todo", todo());
            told = t;
            then = got;
        }
    }

    /** From this byte on; up to `end`, if that is known. */
    static HttpURLConnection open(String at, String page, String agent, long begin, long end) throws IOException {
        String from = page;
        for (int i = 0; i < 12; i++) {
            if (!at.startsWith("https://") && !at.startsWith("http://")) throw new Over("The website sent it to a strange address");
            URL u = new URL(at);
            HttpURLConnection c = (HttpURLConnection) u.openConnection();
            c.setConnectTimeout(20000);
            c.setReadTimeout(30000);
            c.setInstanceFollowRedirects(false);
            c.setRequestProperty("User-Agent", agent);
            c.setRequestProperty("Accept", "*/*");
            c.setRequestProperty("Accept-Encoding", "identity");
            // like a browser: a stranger only hears the website, not the page; and nobody hears it unprotected
            if (from.startsWith("http") && !(from.startsWith("https:") && at.startsWith("http:"))) {
                URL f = new URL(from);
                c.setRequestProperty("Referer", f.getHost().equals(u.getHost()) ? from.split("#")[0] : f.getProtocol() + "://" + f.getAuthority() + "/");
            }
            String cookies = CookieManager.getInstance().getCookie(at);
            if (cookies != null) c.setRequestProperty("Cookie", cookies);
            if (begin > 0) c.setRequestProperty("Range", "bytes=" + begin + "-" + (end == OPEN ? "" : end - 1));
            int code = c.getResponseCode();
            String to = c.getHeaderField("Location");
            if (code < 300 || code > 399 || to == null) return c;
            at = new URL(u, to).toString();
            c.disconnect();
        }
        throw new Over("The website sends it round in circles");
    }

    /** The file as it is there. */
    private ParcelFileDescriptor descriptor() throws FileNotFoundException {
        if (!file.startsWith("content:")) return ParcelFileDescriptor.open(new File(file), ParcelFileDescriptor.MODE_READ_WRITE);
        ParcelFileDescriptor d = context.getContentResolver().openFileDescriptor(Uri.parse(file), "rw");
        if (d == null) throw new FileNotFoundException();
        return d;
    }

    /** The file in the Downloads folder of the phone; a new one if it is gone. */
    private ParcelFileDescriptor place() throws IOException {
        ContentResolver r = context.getContentResolver();
        long need = 0; // so long it must be, or something is missing in it
        synchronized (gaps) {
            List<Gap> m = missing();
            Gap last = m.isEmpty() ? null : m.get(m.size() - 1);
            if (got > 0) need = last == null ? size : last.end == OPEN || last.end == size ? last.at : size;
            // (the helpers write behind it)
            if (helpers > 0) need = 0;
        }
        if (!file.isEmpty()) {
            try {
                ParcelFileDescriptor d = descriptor();
                if (d.getStatSize() >= need) return d;
                d.close();
            } catch (FileNotFoundException | RuntimeException e) {
                // deleted meanwhile
            }
            file = "";
        }
        if (got > 0) {
            restart().busy = false;
            throw new IOException("from the start");
        }
        if (!dir.isEmpty()) {
            Uri u, tree = Uri.parse(dir);
            try {
                // (while something is missing it is called so, and the phone does not make another end of it)
                u = DocumentsContract.createDocument(r, DocumentsContract.buildDocumentUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree)), "application/octet-stream", name + PART_OF);
            } catch (Exception e) {
                u = null;
            }
            ParcelFileDescriptor d = null;
            if (u != null) {
                file = u.toString();
                d = descriptor();
            }
            if (d == null) throw new Over("The chosen folder is gone");
            return d;
        }
        if (Build.VERSION.SDK_INT >= 29) {
            ContentValues v = new ContentValues();
            v.put("_display_name", name);
            // (with a kind that does not fit the name Android would change the name)
            if (!type.isEmpty() && name.indexOf('.') < 0) v.put("mime_type", type);
            v.put("relative_path", "Download");
            v.put("is_pending", 1);
            Uri u;
            try {
                u = r.insert(DOWNLOADS, v);
            } catch (RuntimeException e) {
                throw new Over("Android does not take a file of this name");
            }
            ParcelFileDescriptor d = u == null ? null : r.openFileDescriptor(u, "rw");
            if (d == null) throw new Over("There is no place for it on the phone");
            file = u.toString();
            return d;
        }
        File dir = context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS), f = new File(dir, name);
        for (int i = 1; f.exists(); i++) f = new File(dir, i + " " + name);
        file = f.getPath();
        return ParcelFileDescriptor.open(f, ParcelFileDescriptor.MODE_READ_WRITE | ParcelFileDescriptor.MODE_CREATE);
    }

    // ------------------------------------------------------------ files that a page hands over (nothing runs here then)

    private FileOutputStream out;
    private ParcelFileDescriptor held;

    /** Null: the file is there. Else: why not. */
    String begin() {
        try {
            held = place();
            out = new FileOutputStream(held.getFileDescriptor());
            word.say("got", id, "got", 0, "size", size, "speed", 0, "file", file, "todo", new JSONArray());
            return null;
        } catch (IOException | RuntimeException e) {
            return fail(e instanceof Over ? e.getMessage() : "It could not be saved");
        }
    }

    /** False: no more, please. */
    boolean put(byte[] b) {
        if (stop) {
            close();
            return false;
        }
        try {
            out.write(b);
            synchronized (gaps) {
                got += b.length;
                gaps.get(0).at = got;
            }
            tell();
            return true;
        } catch (IOException | RuntimeException e) {
            fail(String.valueOf(e.getMessage()).contains("ENOSPC") ? "The phone is full" : "It could not be saved");
            return false;
        }
    }

    void end(long all) {
        if (stop) {
            close();
            return;
        }
        if (got != all) {
            fail("A part of it is missing");
            return;
        }
        close();
        finish();
        word.say("saved", id, "got", got, "size", got, "file", file, "todo", new JSONArray());
    }

    String fail(String why) {
        boolean was = stop;
        stop = true;
        close();
        trash(context, file);
        if (!was) word.say("lost", id, "got", 0, "size", size, "why", why, "file", "", "todo", new JSONArray());
        return why;
    }

    private void close() {
        ALL.remove(id, this);
        try {
            if (out != null) out.close();
            if (held != null) held.close();
        } catch (IOException e) {
            // it is over in any case
        }
        if (discard) trash(context, file);
    }

    /** Now other apps may see it. */
    private void finish() {
        if (!file.startsWith("content:")) return;
        if (file.contains("/tree/")) {
            try {
                Uri u = DocumentsContract.renameDocument(context.getContentResolver(), Uri.parse(file), name);
                if (u != null) file = u.toString();
            } catch (Exception e) {
                // it keeps the other name
            }
            return;
        }
        ContentValues v = new ContentValues();
        v.put("is_pending", 0);
        try {
            context.getContentResolver().update(Uri.parse(file), v, null, null);
        } catch (RuntimeException e) {
            // it is there all the same
        }
    }

    static void trash(Context c, String file) {
        try {
            if (file.contains("/tree/")) DocumentsContract.deleteDocument(c.getContentResolver(), Uri.parse(file));
            else if (file.startsWith("content:")) c.getContentResolver().delete(Uri.parse(file), null, null);
            else if (!file.isEmpty()) new File(file).delete();
        } catch (Exception e) {
            // gone already
        }
    }

    /** Keeps all downloads together below the limit. */
    static final class Pace {
        private static double free;
        private static long last;

        /** Small bites when it has to be slow, or it would come in jerks. */
        static int part(int most) {
            long l = limit;
            return l <= 0 ? most : (int) Math.max(1024, Math.min(most, l * 1000 / 20));
        }

        static void wait(int n) throws InterruptedException {
            long l = limit;
            if (l <= 0) return;
            double rate = l * 1000.0, wait;
            synchronized (Pace.class) {
                long t = System.nanoTime();
                free = Math.min(rate / 10, free + (t - last) / 1e9 * rate) - n;
                last = t;
                wait = -free / rate;
            }
            if (wait > 0) sleep(Math.min(4000, (long) (wait * 1000)));
        }
    }
}
