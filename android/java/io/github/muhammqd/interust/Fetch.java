package io.github.muhammqd.interust;

import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.net.Uri;
import android.os.Build;
import android.os.Environment;
import android.os.ParcelFileDescriptor;
import android.webkit.CookieManager;

import java.io.File;
import java.io.FileNotFoundException;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

/** One download. What it does is said to `Main` word by word; the list of downloads is in the Rust part. */
final class Fetch extends Thread {
    interface Word {
        void say(String what, long id, Object... more);
    }

    /** all that run now */
    static final Map<Long, Fetch> ALL = new ConcurrentHashMap<>();
    /** KB per second for all together, 0: as fast as it goes */
    static volatile long limit;
    private static final Uri DOWNLOADS = Uri.parse("content://media/external/downloads");
    private static final int TRIES = 6;

    final long id;
    final String name;
    volatile long got, size;
    private final Context context;
    private final Word word;
    private final String url, type, page, agent;
    private String file;
    private volatile boolean stop;
    /** given up: what is there goes, too */
    private volatile boolean discard;

    Fetch(Context context, Word word, long id, String url, String name, String type, String page, String file, long from, long size, String agent) {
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
                        word.say("saved", id, "got", got, "size", got, "file", file);
                        return;
                    }
                    break; // paused
                } catch (Over e) {
                    why = e.getMessage();
                    break;
                } catch (IOException | RuntimeException e) {
                    if (stop) break;
                    why = "No connection";
                    if (got > was) left = TRIES; // it does get on
                    if (--left <= 0) break;
                    sleep(1500L * (TRIES - left));
                }
            }
        } catch (InterruptedException e) {
            // paused
        }
        boolean last = ALL.remove(id, this);
        if (discard) {
            trash(context, file);
            return;
        }
        if (!stop) word.say("lost", id, "got", got, "size", size, "why", why, "file", file);
        else if (last) word.say("got", id, "got", got, "size", size, "speed", 0, "file", file);
    }

    /** From where it is to the end. False: the user has stopped it. */
    private boolean once() throws IOException, InterruptedException {
        HttpURLConnection c = open();
        try {
            int code = c.getResponseCode();
            if (code == 416 && got > 0 && size == got) return true;
            if (got > 0 && (code == 200 || code == 416)) {
                // the server cannot go on in the middle, or has another file by now
                got = 0;
                if (code == 416) throw new IOException("again");
            }
            if (code != 200 && code != 206) throw code == 429 || code >= 500 ? new IOException("busy") : new Over("The website refused it (" + code + ")");
            String kind = c.getContentType() == null ? "" : c.getContentType();
            if (kind.startsWith("text/html") && !type.isEmpty() && !type.startsWith("text/html") && !name.matches("(?i).*\\.html?")) throw new Over("The website sent a page instead of the file");
            if (code == 206) {
                String r = c.getHeaderField("Content-Range");
                if (r == null || !r.startsWith("bytes " + got + "-")) {
                    got = 0;
                    throw new IOException("another part");
                }
            }
            long rest = c.getContentLengthLong(), all = rest < 0 ? 0 : got + rest;
            if (got > 0 && size > 0 && all != size) {
                got = 0; // not the file it was
                throw new IOException("changed");
            }
            size = all;
            if (stop) return false;
            try (ParcelFileDescriptor d = place(); FileOutputStream o = new FileOutputStream(d.getFileDescriptor()); InputStream in = c.getInputStream()) {
                o.getChannel().truncate(got);
                o.getChannel().position(got);
                word.say("got", id, "got", got, "size", size, "speed", 0, "file", file);
                byte[] b = new byte[65536];
                long told = System.nanoTime(), then = got;
                for (int n; !stop && (n = in.read(b, 0, Pace.part(b.length))) >= 0; ) {
                    if (stop) break; // a new one may be at work on the same file already
                    o.write(b, 0, n);
                    got += n;
                    long t = System.nanoTime();
                    if (t - told > 500000000L) {
                        word.say("got", id, "got", got, "size", size, "speed", (long) ((got - then) * 1e9 / (t - told)));
                        told = t;
                        then = got;
                    }
                    Pace.wait(n);
                }
                o.getFD().sync();
            }
            if (stop) return false;
            // a connection that ends early is not the end of the file
            if (size > 0 && got < size) throw new IOException("cut off");
            return true;
        } finally {
            c.disconnect();
        }
    }

    private HttpURLConnection open() throws IOException {
        String at = url, from = page;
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
            if (got > 0) c.setRequestProperty("Range", "bytes=" + got + "-");
            int code = c.getResponseCode();
            String to = c.getHeaderField("Location");
            if (code < 300 || code > 399 || to == null) return c;
            at = new URL(u, to).toString();
            c.disconnect();
        }
        throw new Over("The website sends it round in circles");
    }

    /** The file in the Downloads folder of the phone; a new one if it is gone. */
    private ParcelFileDescriptor place() throws IOException {
        ContentResolver r = context.getContentResolver();
        if (!file.isEmpty()) {
            try {
                if (!file.startsWith("content:")) return ParcelFileDescriptor.open(new File(file), ParcelFileDescriptor.MODE_READ_WRITE | ParcelFileDescriptor.MODE_CREATE);
                ParcelFileDescriptor d = r.openFileDescriptor(Uri.parse(file), "rw");
                if (d != null && d.getStatSize() >= got) return d;
            } catch (FileNotFoundException | RuntimeException e) {
                // deleted meanwhile
            }
            file = "";
            if (got > 0) {
                got = 0;
                throw new IOException("from the start");
            }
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

    /** Now other apps may see it. */
    private void finish() {
        if (!file.startsWith("content:")) return;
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
            if (file.startsWith("content:")) c.getContentResolver().delete(Uri.parse(file), null, null);
            else if (!file.isEmpty()) new File(file).delete();
        } catch (RuntimeException e) {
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
