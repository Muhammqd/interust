package io.github.muhammqd.interust;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;

/**
 * Looks whether there is a new version of Interust. It only looks: the new version is downloaded like any other file
 * (Fetch) and installed by the user. An app from outside the Play Store that can install apps is blocked by Google.
 */
final class Renew extends Thread {
    /** what addresses have to begin with; only the tests change it */
    static String only = "https://";

    private final Main main;
    private final String url;
    private final long wait;

    Renew(Main main, String url, long wait) {
        this.main = main;
        this.url = url;
        this.wait = wait;
    }

    @Override
    public void run() {
        try {
            sleep(wait);
            main.news("json", "t", look());
        } catch (IOException | InterruptedException | RuntimeException e) {
            main.news("none", "", "");
        }
    }

    private String look() throws IOException {
        if (!url.startsWith(only)) throw new IOException("address");
        HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
        c.setConnectTimeout(20000);
        c.setReadTimeout(30000);
        c.setUseCaches(false);
        c.setRequestProperty("User-Agent", "Interust");
        try {
            if (c.getResponseCode() != 200 || !c.getURL().toString().startsWith(only)) throw new IOException("answer");
            try (InputStream in = c.getInputStream()) {
                ByteArrayOutputStream o = new ByteArrayOutputStream();
                Shelf.copy(in, o, 100000);
                return new String(o.toByteArray(), StandardCharsets.UTF_8);
            }
        } finally {
            c.disconnect();
        }
    }
}
