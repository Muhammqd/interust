package io.github.muhammqd.interust;

import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageInstaller;
import android.content.pm.PackageManager;
import android.content.pm.Signature;
import android.os.Build;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.Arrays;
import java.util.HashSet;

/** A new version of Interust: looks whether there is one, loads it, checks it and gives it to Android, which asks the user. */
final class Renew extends Thread {
    /** what addresses have to begin with; only the tests change it */
    static String only = "https://";

    private final Main main;
    private final String url, sha;
    private final long size, wait;

    /** Is there a new one? */
    Renew(Main main, String url, long wait) {
        this(main, url, null, 0, wait);
    }

    /** Loads this one. */
    Renew(Main main, String url, String sha, long size) {
        this(main, url, sha, size, 0);
    }

    private Renew(Main main, String url, String sha, long size, long wait) {
        this.main = main;
        this.url = url;
        this.sha = sha;
        this.size = size;
        this.wait = wait;
    }

    @Override
    public void run() {
        try {
            if (sha == null) {
                sleep(wait);
                main.news("json", "t", look());
                return;
            }
        } catch (IOException | InterruptedException | RuntimeException e) {
            main.news("none", "", "");
            return;
        }
        try {
            File f = file(main);
            if (!sha.equals(sum(f))) load(f);
            check(f);
            give(f);
        } catch (Bad e) {
            main.news("failed", "why", e.getMessage());
        } catch (IOException e) {
            main.news("failed", "why", "The connection was lost");
        } catch (RuntimeException e) {
            main.news("failed", "why", "Android did not take the update");
        }
    }

    static File file(Context c) {
        return new File(c.getCacheDir(), "update.apk");
    }

    private static final class Bad extends IOException {
        Bad(String why) {
            super(why);
        }
    }

    private HttpURLConnection open() throws IOException {
        if (!url.startsWith(only)) throw new IOException("address");
        HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
        c.setConnectTimeout(20000);
        c.setReadTimeout(30000);
        c.setUseCaches(false);
        c.setRequestProperty("User-Agent", "Interust");
        if (c.getResponseCode() != 200 || !c.getURL().toString().startsWith(only)) {
            c.disconnect();
            throw new IOException("answer");
        }
        return c;
    }

    private String look() throws IOException {
        HttpURLConnection c = open();
        try (InputStream in = c.getInputStream()) {
            ByteArrayOutputStream o = new ByteArrayOutputStream();
            Shelf.copy(in, o, 100000);
            return new String(o.toByteArray(), StandardCharsets.UTF_8);
        } finally {
            c.disconnect();
        }
    }

    private void load(File f) throws IOException {
        File part = new File(f.getPath() + ".part");
        HttpURLConnection c = open();
        try (InputStream in = c.getInputStream(); FileOutputStream o = new FileOutputStream(part)) {
            byte[] b = new byte[65536];
            long got = 0, told = 0;
            for (int n; (n = in.read(b)) >= 0; ) {
                got += n;
                if (got > size) throw new Bad("The update is not complete yet. Try again in a few minutes");
                o.write(b, 0, n);
                long p = got * 100 / size;
                if (p >= told + 3 || p == 100 && told < 100) {
                    told = p;
                    main.news("got", "p", p);
                }
            }
            o.getFD().sync();
        } finally {
            c.disconnect();
        }
        if (!sha.equals(sum(part))) {
            part.delete();
            throw new Bad("The update is not complete yet. Try again in a few minutes");
        }
        if (!part.renameTo(f)) throw new Bad("The update could not be saved");
    }

    private static String sum(File f) throws IOException {
        if (!f.isFile()) return "";
        try (InputStream in = new FileInputStream(f)) {
            MessageDigest d = MessageDigest.getInstance("SHA-256");
            byte[] b = new byte[65536];
            for (int n; (n = in.read(b)) >= 0; ) d.update(b, 0, n);
            StringBuilder s = new StringBuilder();
            for (byte x : d.digest()) s.append(String.format("%02x", x));
            return s.toString();
        } catch (NoSuchAlgorithmException e) {
            throw new IOException(e);
        }
    }

    /**
     * Android itself only takes an update for Interust that has the same signature. But an app of another name would
     * simply be a new app for it, so this looks first whether it is Interust at all.
     */
    @SuppressWarnings("deprecation")
    private void check(File f) throws IOException {
        PackageManager m = main.getPackageManager();
        PackageInfo is = m.getPackageArchiveInfo(f.getPath(), PackageManager.GET_SIGNATURES), own;
        try {
            own = m.getPackageInfo(main.getPackageName(), PackageManager.GET_SIGNATURES);
        } catch (PackageManager.NameNotFoundException e) {
            throw new IOException(e);
        }
        if (is == null || !main.getPackageName().equals(is.packageName) || is.versionCode <= own.versionCode || !same(is.signatures, own.signatures)) {
            f.delete();
            throw new Bad("This update is not from the maker of Interust, so it was not used");
        }
    }

    private static boolean same(Signature[] a, Signature[] b) {
        return a != null && b != null && a.length > 0 && new HashSet<>(Arrays.asList(a)).equals(new HashSet<>(Arrays.asList(b)));
    }

    private void give(File f) throws IOException {
        PackageInstaller p = main.getPackageManager().getPackageInstaller();
        // what was begun earlier and never ended
        for (PackageInstaller.SessionInfo s : p.getMySessions()) {
            try {
                p.abandonSession(s.getSessionId());
            } catch (RuntimeException e) {
                // it is over already
            }
        }
        PackageInstaller.SessionParams w = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
        w.setAppPackageName(main.getPackageName());
        w.setSize(f.length());
        int id = p.createSession(w);
        try (PackageInstaller.Session s = p.openSession(id)) {
            try (InputStream in = new FileInputStream(f); OutputStream o = s.openWrite("interust", 0, f.length())) {
                byte[] b = new byte[65536];
                for (int n; (n = in.read(b)) >= 0; ) o.write(b, 0, n);
                s.fsync(o);
            }
            // Android writes its answer into this; it goes to nobody but us (since Android 12 that has to be allowed)
            int may = Build.VERSION.SDK_INT >= 31 ? 0x02000000 : 0;
            s.commit(PendingIntent.getBroadcast(main, id, new Intent(main, Answer.class), PendingIntent.FLAG_UPDATE_CURRENT | may).getIntentSender());
        }
    }

    /** What Android says to the update. Not exported: no other app can call it. */
    public static final class Answer extends BroadcastReceiver {
        @Override
        @SuppressWarnings("deprecation")
        public void onReceive(Context c, Intent i) {
            Main m = Main.open;
            if (m == null) return;
            switch (i.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
                case PackageInstaller.STATUS_PENDING_USER_ACTION: {
                    Intent ask = i.getParcelableExtra(Intent.EXTRA_INTENT);
                    if (ask == null) break;
                    m.news("asks", "", "");
                    m.startActivity(ask);
                    break;
                }
                case PackageInstaller.STATUS_SUCCESS: break;
                case PackageInstaller.STATUS_FAILURE_ABORTED: m.news("no", "", ""); break;
                case PackageInstaller.STATUS_FAILURE_BLOCKED: m.news("failed", "why", "Your phone does not allow this update"); break;
                case PackageInstaller.STATUS_FAILURE_STORAGE: m.news("failed", "why", "There is not enough space for the update"); break;
                default: m.news("failed", "why", "Android did not take the update"); break;
            }
        }
    }
}
