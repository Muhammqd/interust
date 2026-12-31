package io.github.muhammqd.interust;

import android.app.job.JobInfo;
import android.app.job.JobParameters;
import android.app.job.JobScheduler;
import android.app.job.JobService;
import android.content.ComponentName;
import android.content.Context;
import android.os.Handler;
import android.os.Looper;

/** "Download later": Android starts this in the hours that the user has chosen, also when no window is open. */
public final class Night extends JobService {
    private static final int ID = 7;
    private final Handler later = new Handler(Looper.getMainLooper());

    /** In so many milliseconds. A later call takes the place of an earlier one. */
    static void plan(Context c, long ms) {
        try {
            JobInfo.Builder b = new JobInfo.Builder(ID, new ComponentName(c, Night.class)).setMinimumLatency(Math.max(1000, ms));
            ((JobScheduler) c.getSystemService(Context.JOB_SCHEDULER_SERVICE)).schedule(b.build());
        } catch (RuntimeException e) {
            // then they start when Interust is open
        }
    }

    @Override
    public boolean onStartJob(final JobParameters p) {
        Main.night(getApplicationContext(), "night");
        if (Fetch.ALL.isEmpty()) return false;
        later.postDelayed(new Runnable() {
            @Override
            public void run() {
                if (Fetch.ALL.isEmpty()) jobFinished(p, false);
                else later.postDelayed(this, 2000);
            }
        }, 2000);
        return true;
    }

    /** Android wants us to rest. As long as the downloads have a notification of their own they may go on. */
    @Override
    public boolean onStopJob(JobParameters p) {
        later.removeCallbacksAndMessages(null);
        if (!Keep.runs) Main.night(getApplicationContext(), "nightstop");
        return false;
    }
}
