package io.github.muhammqd.interust;

import android.app.ActivityManager;
import android.content.Context;
import android.os.Bundle;
import android.os.Process;
import android.view.WindowManager;
import android.webkit.WebView;

import java.io.File;

/**
 * Incognito. It is a program of its own (android:process in the manifest) with its own folder for cookies and all
 * that websites store. That folder is deleted when the last incognito tab closes, and before a new start.
 */
public final class Secret extends Main {
    private static final String NAME = "secret";
    private static boolean ready;

    @Override
    boolean secret() {
        return true;
    }

    @Override
    protected void onCreate(Bundle old) {
        if (!ready) {
            clean(this);
            try {
                // (since Android 9)
                WebView.class.getMethod("setDataDirectorySuffix", String.class).invoke(null, NAME);
            } catch (ReflectiveOperationException e) {
                super.onCreate(old);
                finish(); // without a folder of its own it would not be incognito
                return;
            }
            ready = true;
        }
        // no picture of it among the last used apps
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        super.onCreate(old);
    }

    @Override
    void end() {
        finishAndRemoveTask();
    }

    @Override
    protected void onDestroy() {
        super.onDestroy();
        if (!isFinishing() || !Fetch.ALL.isEmpty()) return;
        clean(this);
        Process.killProcess(Process.myPid()); // gives all its memory back
    }

    /** Nothing of the last time is left. */
    static void clean(Context c) {
        for (File dir : new File[] {c.getFilesDir().getParentFile(), c.getCacheDir()}) {
            File[] l = dir.listFiles();
            if (l != null) for (File f : l) if (f.getName().endsWith("_" + NAME)) delete(f);
        }
    }

    /** The normal program does it, too, in case Android has stopped incognito before it could. */
    static void cleanIfOver(Context c) {
        java.util.List<ActivityManager.RunningAppProcessInfo> l = ((ActivityManager) c.getSystemService(Context.ACTIVITY_SERVICE)).getRunningAppProcesses();
        if (l == null) return;
        for (ActivityManager.RunningAppProcessInfo p : l) {
            if (p.processName.endsWith(":" + NAME)) return;
        }
        clean(c);
    }

    private static void delete(File f) {
        File[] l = f.listFiles();
        if (l != null) for (File x : l) delete(x);
        f.delete();
    }
}
