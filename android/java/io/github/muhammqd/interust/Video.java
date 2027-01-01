package io.github.muhammqd.interust;

import android.media.MediaCodecInfo;
import android.media.MediaCodecList;

import java.util.ArrayList;
import java.util.List;

/** Which kinds of video does this phone play with a part of its own, and which would the processor have to compute? */
final class Video {
    /** the name that websites use, and the one of Android */
    private static final String[][] KINDS = {{"av01", "video/av01"}, {"vp09", "video/x-vnd.on2.vp9"}};

    /** Those that cost a lot of battery. It takes a moment. */
    static List<String> slow() {
        List<String> l = new ArrayList<>();
        try {
            MediaCodecInfo[] all = new MediaCodecList(MediaCodecList.REGULAR_CODECS).getCodecInfos();
            // (a phone that says nothing about the kind that all can play is not believed)
            if (!plays(all, "video/avc")) return l;
            for (String[] k : KINDS) if (!plays(all, k[1])) l.add(k[0]);
        } catch (RuntimeException e) {
            // then all stays as the websites want it
        }
        return l;
    }

    private static boolean plays(MediaCodecInfo[] all, String kind) {
        for (MediaCodecInfo i : all) {
            if (i.isEncoder() || !own(i)) continue;
            for (String t : i.getSupportedTypes()) if (t.equalsIgnoreCase(kind)) return true;
        }
        return false;
    }

    /** Is it a part of the phone, and not a program? */
    private static boolean own(MediaCodecInfo i) {
        try { // (since Android 10; old tools do not know it)
            return (Boolean) MediaCodecInfo.class.getMethod("isHardwareAccelerated").invoke(i);
        } catch (ReflectiveOperationException e) {
            String n = i.getName().toLowerCase(java.util.Locale.ROOT);
            return !n.startsWith("omx.google.") && !n.startsWith("c2.android.");
        }
    }

    private Video() {}
}
