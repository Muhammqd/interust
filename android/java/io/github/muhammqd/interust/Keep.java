package io.github.muhammqd.interust;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;

/** While something downloads: says so at the top of the phone, and keeps Android from stopping it in the background. */
public class Keep extends Service {
    private final Handler later = new Handler(Looper.getMainLooper());

    private Notification note() {
        NotificationManager m = (NotificationManager) getSystemService(Context.NOTIFICATION_SERVICE);
        m.createNotificationChannel(new NotificationChannel("downloads", "Downloads", NotificationManager.IMPORTANCE_LOW));
        long got = 0, size = 0;
        int n = 0;
        boolean all = true;
        String name = "";
        for (Fetch f : Fetch.ALL.values()) {
            n++;
            name = f.name;
            got += f.got;
            size += f.size;
            all &= f.size > 0;
        }
        Intent back = new Intent(this, this instanceof Secret ? io.github.muhammqd.interust.Secret.class : Main.class);
        Notification.Builder b = new Notification.Builder(this, "downloads")
                .setSmallIcon(android.R.drawable.stat_sys_download)
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                // (what is loaded in incognito is nobody's business)
                .setContentTitle(this instanceof Secret ? "Downloading" : n == 1 ? name : n + " downloads")
                .setContentIntent(PendingIntent.getActivity(this, 0, back, PendingIntent.FLAG_IMMUTABLE));
        b.setProgress(1000, all && size > 0 ? (int) (got * 1000 / size) : 0, !all);
        return b.build();
    }

    @Override
    public int onStartCommand(Intent i, int flags, int id) {
        startForeground(1, note());
        runs = true;
        later.removeCallbacksAndMessages(null);
        tick();
        return START_NOT_STICKY;
    }

    /** it is in front with its notification */
    static volatile boolean runs;

    private void tick() {
        if (Fetch.ALL.isEmpty()) {
            stopForeground(true);
            stopSelf();
            return;
        }
        ((NotificationManager) getSystemService(Context.NOTIFICATION_SERVICE)).notify(1, note());
        later.postDelayed(new Runnable() {
            @Override
            public void run() {
                tick();
            }
        }, 1000);
    }

    @Override
    public void onDestroy() {
        runs = false;
        later.removeCallbacksAndMessages(null);
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent i) {
        return null;
    }

    /** The same for incognito, which is a program of its own. */
    public static final class Secret extends Keep {}
}
