package io.github.muhammqd.interust;

import android.app.Activity;
import android.app.ActivityManager;
import android.app.AlertDialog;
import android.app.KeyguardManager;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.DialogInterface;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.net.Uri;
import android.net.http.SslError;
import android.os.Bundle;
import android.os.Debug;
import android.os.Handler;
import android.os.Looper;
import android.os.Message;
import android.os.PersistableBundle;
import android.provider.DocumentsContract;
import android.text.Editable;
import android.text.InputType;
import android.text.TextWatcher;
import android.util.TypedValue;
import android.view.Choreographer;
import android.view.Gravity;
import android.view.HapticFeedbackConstants;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.webkit.CookieManager;
import android.webkit.DownloadListener;
import android.webkit.GeolocationPermissions;
import android.webkit.JsPromptResult;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.SslErrorHandler;
import android.webkit.URLUtil;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebStorage;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;
import android.widget.Toast;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.URISyntaxException;
import java.nio.charset.StandardCharsets;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TimeZone;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * The window: websites at the bottom, Paper with all that Interust paints above them, and the box to type in.
 * It decides nothing. What happens goes to the Rust part, and what that answers is done here.
 */
public class Main extends Activity implements Paper.Finger, Fetch.Word {
    private final Handler later = new Handler(Looper.getMainLooper());
    private final Map<Long, WebView> pages = new HashMap<>();
    /** where the pages of sleeping tabs were */
    private final Map<Long, Bundle> asleep = new HashMap<>();
    /** windows that pages opened and of which nobody knows yet where they lead; the link that was tapped for it */
    private final Map<Long, String> hidden = new HashMap<>();
    private final ExecutorService aside = Executors.newSingleThreadExecutor();
    private final Runnable rests = new Runnable() {
        @Override
        public void run() {
            tell(say("hold"));
        }
    };
    private Shelf shelf;
    private String js = "", pw = "", agent;
    /** the file that passwords came from */
    private Uri doc;
    /** a password that lies in the clipboard */
    private String copied;
    private volatile Set<String> off = new HashSet<>();
    private int zoom = 100;
    private boolean light;
    private final ArrayDeque<JSONObject> waiting = new ArrayDeque<>();
    private float dp;
    private FrameLayout root, web;
    private Paper paper;
    private EditText edit;
    /** an answer is being carried out; what happens meanwhile waits */
    private boolean busy;
    /** the text is changed by us and not by the user */
    private boolean quiet;
    private boolean gliding;
    private long shown;
    private View film;
    private WebChromeClient.CustomViewCallback filmOver;
    private ValueCallback<Uri[]> wantsFiles;

    @Override
    protected void onCreate(Bundle old) {
        super.onCreate(null);
        open = this;
        if (!secret()) Secret.cleanIfOver(this);
        shelf = new Shelf(getFilesDir());
        dp = getResources().getDisplayMetrics().density;
        root = new FrameLayout(this);
        web = new FrameLayout(this);
        paper = new Paper(this, dp, this, shelf);
        edit = box();
        root.addView(web, fill());
        root.addView(paper, fill());
        root.addView(edit, fill());
        setContentView(root);
        paper.addOnLayoutChangeListener(new View.OnLayoutChangeListener() {
            @Override
            public void onLayoutChange(View v, int l, int t, int r, int b, int ol, int ot, int or, int ob) {
                if (r - l == or - ol && b - t == ob - ot) return;
                // not in the middle of arranging the window
                later.post(new Runnable() {
                    @Override
                    public void run() {
                        size();
                    }
                });
            }
        });
        JSONObject v = put(put(put(say("start"), "dir", getFilesDir().getPath()), "private", secret()), "dark", dark(getResources().getConfiguration()));
        put(put(v, "zone", TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 60000), "logos", new JSONArray(shelf.hosts()));
        put(v, "lang", java.util.Locale.getDefault().getLanguage());
        try {
            put(v, "version", getPackageManager().getPackageInfo(getPackageName(), 0).versionName);
        } catch (android.content.pm.PackageManager.NameNotFoundException e) {
            // it is this app
        }
        tell(v);
        // (Android gives the old wish again when the app is opened from the list of the last used ones)
        if (old == null && (getIntent().getFlags() & Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) == 0) wish(getIntent());
    }

    /** Incognito? */
    boolean secret() {
        return false;
    }

    /** The last incognito tab is closed. */
    void end() {}

    private static boolean dark(Configuration c) {
        return (c.uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
    }

    @Override
    public void onConfigurationChanged(Configuration c) {
        super.onConfigurationChanged(c);
        tell(put(say("dark"), "on", dark(c)));
    }

    /** What another app wants from the browser. */
    private void wish(Intent i) {
        if (i == null) return;
        String u = i.getStringExtra("url");
        if (secret()) {
            // (only Interust itself can start it)
            if (u != null && !u.isEmpty()) tell(put(say("visit"), "url", u));
        } else if (Intent.ACTION_VIEW.equals(i.getAction()) && i.getDataString() != null) {
            tell(put(put(say("visit"), "url", i.getDataString()), "app", true));
        } else if (Intent.ACTION_WEB_SEARCH.equals(i.getAction()) && i.getStringExtra("query") != null) {
            tell(put(say("search"), "t", i.getStringExtra("query")));
        }
    }

    @Override
    protected void onNewIntent(Intent i) {
        super.onNewIntent(i);
        String u = i.getStringExtra("url");
        if (secret() && u != null && u.isEmpty()) tell(say("newtab"));
        else wish(i);
    }

    private void size() {
        if (paper.getWidth() > 0) tell(put(put(say("size"), "w", paper.getWidth() / dp), "h", paper.getHeight() / dp));
    }

    private static FrameLayout.LayoutParams fill() {
        return new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT);
    }

    /** The box to type in. */
    private EditText box() {
        final EditText e = new EditText(this);
        e.setVisibility(View.GONE);
        e.setSaveEnabled(false);
        e.setBackground(null);
        e.setSingleLine(true);
        e.setGravity(Gravity.CENTER_VERTICAL | Gravity.START);
        e.setPadding(Math.round(16 * dp), 0, Math.round(12 * dp), 0);
        e.setTextSize(TypedValue.COMPLEX_UNIT_DIP, 16);
        e.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        e.setImeOptions(EditorInfo.IME_ACTION_GO | EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_FLAG_NO_FULLSCREEN);
        e.addTextChangedListener(new TextWatcher() {
            @Override
            public void beforeTextChanged(CharSequence s, int a, int b, int c) {}

            @Override
            public void onTextChanged(CharSequence s, int a, int b, int c) {}

            @Override
            public void afterTextChanged(Editable s) {
                if (!quiet) tell(put(say("typed"), "t", s.toString()));
            }
        });
        e.setOnEditorActionListener(new TextView.OnEditorActionListener() {
            @Override
            public boolean onEditorAction(TextView v, int action, KeyEvent k) {
                // a real keyboard says it twice: pressed and let go
                if (k == null || k.getAction() == KeyEvent.ACTION_DOWN) tell(put(say("go"), "t", v.getText().toString()));
                return true;
            }
        });
        return e;
    }

    // ------------------------------------------------------------ to the Rust part and back

    private static JSONObject say(String what) {
        return put(new JSONObject(), "c", what);
    }

    private static JSONObject put(JSONObject o, String k, Object v) {
        try {
            return o.put(k, v);
        } catch (JSONException e) {
            return o; // only for numbers that are none
        }
    }

    private static JSONObject raw(JSONObject v) {
        try {
            return new JSONObject(new String(Core.event(v.toString().getBytes(StandardCharsets.UTF_8)), StandardCharsets.UTF_8));
        } catch (JSONException e) {
            return new JSONObject();
        }
    }

    /** Something happened. */
    private void tell(JSONObject v) {
        waiting.add(v);
        if (!busy) next();
    }

    private void next() {
        while (!waiting.isEmpty()) carryOut(raw(waiting.poll()));
    }

    private void carryOut(JSONObject r) {
        busy = true;
        try {
            if (!r.has("web")) return; // it failed; all stays as it is
            if (r.has("set")) settings(r.optJSONObject("set"));
            place(r.optJSONObject("edit"));
            JSONArray acts = r.optJSONArray("acts");
            for (int i = 0; acts != null && i < acts.length(); i++) act(acts.optJSONObject(i));
            show(r.optLong("web"), Math.round((float) r.optDouble("top", 0) * dp));
            if (r.optBoolean("frame") && !gliding) glide();
            paper.invalidate();
        } finally {
            busy = false;
        }
    }

    /** One more step of a list that rolls by itself. */
    private void glide() {
        gliding = true;
        Choreographer.getInstance().postFrameCallback(new Choreographer.FrameCallback() {
            @Override
            public void doFrame(long nanos) {
                gliding = false;
                tell(put(say("frame"), "t", nanos / 1e6));
            }
        });
    }

    @Override
    public boolean touch(String kind, float x, float y, long time) {
        JSONObject r = raw(put(put(put(put(say("touch"), "k", kind), "x", x), "y", y), "t", time));
        later.removeCallbacks(rests);
        if (r.optBoolean("hold")) later.postDelayed(rests, 430);
        else if (kind.equals("move") && r.optBoolean("take")) later.postDelayed(rests, 430); // (it knows whether the finger still rests)
        carryOut(r);
        next();
        return r.optBoolean("take");
    }

    private void act(JSONObject a) {
        long id = a.optLong("id");
        String url = a.optString("url");
        WebView p = pages.get(id);
        switch (a.optString("a")) {
            case "open": {
                if (p == null) p = make(id);
                desktop(p, a.optBoolean("desktop"));
                Bundle was = asleep.remove(id);
                if (was == null || p.restoreState(was) == null) p.loadUrl(url);
                break;
            }
            case "load": if (p != null) p.loadUrl(url); break;
            case "back": if (p != null) p.goBack(); break;
            case "fwd": if (p != null) p.goForward(); break;
            case "reload": if (p != null) p.reload(); break;
            case "stop": if (p != null) p.stopLoading(); break;
            case "sleep": {
                Bundle b = new Bundle();
                if (p != null && p.saveState(b) != null) asleep.put(id, b);
                drop(id);
                break;
            }
            case "close":
                asleep.remove(id);
                shelf.drop(id);
                drop(id);
                break;
            case "snap": if (p != null && p.getVisibility() == View.VISIBLE) shelf.snap(id, p); break;
            case "find":
                if (p == null) break;
                if (a.optString("t").isEmpty()) p.clearMatches();
                else p.findAllAsync(a.optString("t"));
                break;
            case "findnext": if (p != null) p.findNext(a.optBoolean("on")); break;
            case "desktop":
                if (p == null) break;
                desktop(p, a.optBoolean("on"));
                p.reload();
                break;
            case "later": {
                final JSONObject v = put(say("later"), "n", a.optLong("n"));
                later.postDelayed(new Runnable() {
                    @Override
                    public void run() {
                        tell(v);
                    }
                }, a.optLong("ms"));
                break;
            }
            case "buzz": paper.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS); break;
            case "nokeys": keyboard().hideSoftInputFromWindow(edit.getWindowToken(), 0); break;
            case "private": startActivity(new Intent(this, Secret.class).putExtra("url", url)); break;
            case "end": end(); break;
            case "form": form(a); break;
            case "logo": logo(a.optString("host"), url); break;
            case "icon": icon(a.optString("host"), strings(a.optJSONArray("urls"))); break;
            case "logos": shelf.keepOnly(strings(a.optJSONArray("keep"))); break;
            case "wipe": wipe(); break;
            case "run":
                // a password goes only to the website that it belongs to
                if (p != null && p.getUrl() != null && (!a.has("at") || (p.getUrl() + "/").startsWith(a.optString("at") + "/"))) p.evaluateJavascript(a.optString("js"), null);
                break;
            case "news": new Renew(this, url, a.optLong("wait")).start(); break;
            case "update": new Renew(this, url, a.optString("sha"), a.optLong("size")).start(); break;
            case "updateclean": Renew.file(this).delete(); break;
            case "tongue": tongue(a); break;
            case "owner": owner(); break;
            case "guard":
                if (a.optBoolean("on")) getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
                else if (!secret()) getWindow().clearFlags(WindowManager.LayoutParams.FLAG_SECURE);
                break;
            case "copykey": copyKey(a.optString("t")); break;
            case "pickkeys": ask(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*"), 5); break;
            case "trashdoc": trashDoc(); break;
            case "forgetdoc": break; // (the file itself is still named for "Delete the file")
            case "nowall": shelf.noPaper(); break;
            case "pickwall": ask(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("image/*"), 3); break;
            case "default": ask(new Intent("android.settings.MANAGE_DEFAULT_APPS_SETTINGS"), 0); break;
            case "offer": offer(url, null, null, 0, a.optString("page")); break;
            case "fetch": fetch(a); break;
            case "hold": Fetch.hold(id); break;
            case "trash": Fetch.cancel(getApplicationContext(), id, a.optString("file")); break;
            case "openfile": openFile(a.optString("file"), a.optString("type"), a.optString("name")); break;
            case "type": {
                edit.selectAll();
                edit.requestFocus();
                edit.post(new Runnable() {
                    @Override
                    public void run() {
                        if (edit.getVisibility() == View.VISIBLE) keyboard().showSoftInput(edit, 0);
                    }
                });
                break;
            }
            case "mem": memory(pages.get(id)); break;
            case "copy":
                ((ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE)).setPrimaryClip(ClipData.newPlainText("", url));
                break;
            case "share": {
                Intent i = new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, url);
                startActivity(Intent.createChooser(i, null));
                break;
            }
            case "outside": outside(url); break;
            case "leave": moveTaskToBack(true); break;
            default: break;
        }
    }

    private void write(String t) {
        quiet = true;
        edit.setText(t);
        quiet = false;
    }

    private InputMethodManager keyboard() {
        return (InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);
    }

    /** The box to type in is there, or it is not (null). */
    private void place(JSONObject e) {
        if (e == null) {
            if (edit.getVisibility() == View.GONE) return;
            keyboard().hideSoftInputFromWindow(edit.getWindowToken(), 0);
            paper.requestFocus();
            edit.setVisibility(View.GONE);
            write("");
            return;
        }
        JSONArray r = e.optJSONArray("r");
        if (!edit.getText().toString().equals(e.optString("text"))) {
            write(e.optString("text"));
            edit.setSelection(edit.getText().length());
        }
        edit.setHint(e.optString("hint"));
        FrameLayout.LayoutParams l = new FrameLayout.LayoutParams(px(r, 2), px(r, 3));
        l.leftMargin = px(r, 0);
        l.topMargin = px(r, 1);
        l.gravity = Gravity.TOP | Gravity.LEFT;
        FrameLayout.LayoutParams was = (FrameLayout.LayoutParams) edit.getLayoutParams();
        if (was.width != l.width || was.height != l.height || was.leftMargin != l.leftMargin || was.topMargin != l.topMargin) edit.setLayoutParams(l);
        edit.setVisibility(View.VISIBLE);
    }

    private int px(JSONArray r, int i) {
        return (int) Math.round(r.optDouble(i, 0) * dp);
    }

    /** The page of this tab is in front, or none (0). */
    private void show(long id, int top) {
        FrameLayout.LayoutParams l = (FrameLayout.LayoutParams) web.getLayoutParams();
        if (l.topMargin != top) {
            l.topMargin = top;
            web.setLayoutParams(l);
        }
        for (Map.Entry<Long, WebView> e : pages.entrySet()) {
            boolean on = e.getKey() == id;
            WebView p = e.getValue();
            if (on == (p.getVisibility() == View.VISIBLE)) continue;
            p.setVisibility(on ? View.VISIBLE : View.INVISIBLE);
            if (on) p.onResume();
            else p.onPause();
        }
        if (shown != id) {
            shown = id;
            if (id != 0 && pages.containsKey(id)) pages.get(id).requestFocus();
        }
    }

    private void memory(WebView p) {
        final int stopped = p == null ? 0 : ((Page) p.getTag()).stopped.get();
        final ActivityManager.MemoryInfo phone = new ActivityManager.MemoryInfo();
        ((ActivityManager) getSystemService(Context.ACTIVITY_SERVICE)).getMemoryInfo(phone);
        new Thread() { // counting takes a moment
            @Override
            public void run() {
                Debug.MemoryInfo m = new Debug.MemoryInfo();
                Debug.getMemoryInfo(m);
                final JSONObject v = put(put(say("mem"), "own", m.getTotalPss() / 1024), "free", phone.availMem >> 20);
                put(v, "stopped", stopped);
                later.post(new Runnable() {
                    @Override
                    public void run() {
                        tell(v);
                    }
                });
            }
        }.start();
    }

    /** Opens an address that is none of a website in the app that is meant for it. The user has said yes. */
    private void outside(String url) {
        String fallback = null;
        try {
            Intent i;
            if (url.regionMatches(true, 0, "intent:", 0, 7)) {
                i = Intent.parseUri(url, Intent.URI_INTENT_SCHEME);
                fallback = i.getStringExtra("browser_fallback_url");
            } else {
                i = new Intent(Intent.ACTION_VIEW, Uri.parse(url));
            }
            String scheme = i.getScheme() == null ? "" : i.getScheme().toLowerCase(java.util.Locale.ROOT);
            // nothing of this phone's files, and only what an app offers to websites
            if (scheme.equals("file") || scheme.equals("content") || scheme.equals("javascript") || scheme.equals("data")) return;
            i.addCategory(Intent.CATEGORY_BROWSABLE);
            i.setComponent(null);
            i.setSelector(null);
            i.setClipData(null);
            i.setFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            startActivity(i);
        } catch (URISyntaxException | ActivityNotFoundException | SecurityException e) {
            if (fallback != null && (fallback.startsWith("https://") || fallback.startsWith("http://"))) tell(put(say("go"), "t", fallback));
            else toast("There is no app for this on your phone.");
        }
    }

    // ------------------------------------------------------------ settings, forms, pictures

    private static List<String> strings(JSONArray a) {
        List<String> l = new ArrayList<>();
        for (int i = 0; a != null && i < a.length(); i++) l.add(a.optString(i));
        return l;
    }

    /** Dark signs at the top and bottom of the phone on light ground, and the other way round. */
    private int bars() {
        return light ? 0x2000 | 0x10 : 0; // SYSTEM_UI_FLAG_LIGHT_STATUS_BAR, .._NAVIGATION_BAR
    }

    private void settings(JSONObject s) {
        light = s.optBoolean("light");
        setTheme(light ? R.style.Light : R.style.Window); // websites ask for it
        root.setBackgroundColor(s.optInt("bg"));
        getWindow().setStatusBarColor(s.optInt("panel"));
        getWindow().setNavigationBarColor(s.optInt("bg"));
        root.setSystemUiVisibility(bars());
        edit.setTextColor(s.optInt("text"));
        edit.setHintTextColor(s.optInt("muted"));
        edit.setHighlightColor(s.optInt("acc") & 0xffffff | 0x55000000);
        Fetch.limit = s.optLong("limit");
        js = s.optString("js");
        pw = s.optString("pw");
        off = new HashSet<>(strings(s.optJSONArray("off")));
        zoom = s.optInt("zoom", 100);
        for (WebView w : pages.values()) w.getSettings().setTextZoom(zoom);
    }

    /** Says to websites that this is a computer, or not. */
    private void desktop(WebView w, boolean on) {
        String a = agent;
        if (on) {
            Matcher m = Pattern.compile("Chrome/[0-9.]+").matcher(agent);
            a = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) " + (m.find() ? m.group() : "Chrome/130.0.0.0") + " Safari/537.36";
        }
        if (!a.equals(w.getSettings().getUserAgentString())) w.getSettings().setUserAgentString(a);
    }

    private void form(final JSONObject a) {
        LinearLayout l = new LinearLayout(this);
        l.setOrientation(LinearLayout.VERTICAL);
        l.setPadding(Math.round(20 * dp), Math.round(8 * dp), Math.round(20 * dp), 0);
        final List<EditText> boxes = new ArrayList<>();
        JSONArray f = a.optJSONArray("l");
        for (int i = 0; f != null && i < f.length(); i++) {
            EditText e = new EditText(this);
            e.setSingleLine(true);
            e.setHint(f.optJSONArray(i).optString(0));
            e.setText(f.optJSONArray(i).optString(1));
            if (i == 1) e.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
            l.addView(e, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
            boxes.add(e);
        }
        new AlertDialog.Builder(this).setTitle(a.optString("title")).setView(l).setNegativeButton("Cancel", null).setPositiveButton("Save", new DialogInterface.OnClickListener() {
            @Override
            public void onClick(DialogInterface d, int n) {
                JSONArray v = new JSONArray();
                for (EditText e : boxes) v.put(e.getText().toString());
                tell(put(put(say("form"), "id", a.optString("id")), "v", v));
            }
        }).show();
    }

    private static String host(String url) {
        String h = Uri.parse(url).getHost();
        if (h == null) return "";
        h = h.toLowerCase(java.util.Locale.ROOT);
        return h.startsWith("www.") ? h.substring(4) : h;
    }

    private final Set<String> large = new HashSet<>();

    /** Something that takes a moment, away from the screen. */
    private void slowly(Runnable r) {
        if (!aside.isShutdown()) aside.execute(r);
    }

    private void tellLater(final JSONObject v) {
        later.post(new Runnable() {
            @Override
            public void run() {
                if (!isDestroyed()) tell(v);
            }
        });
    }

    /** Looks at the first page of a website for its logo. */
    private void logo(final String host, final String url) {
        slowly(new Runnable() {
            @Override
            public void run() {
                String[] at = {url};
                byte[] b = Shelf.get(url, 400000, at);
                tellLater(put(put(put(say("html"), "host", host), "url", at[0]), "html", b == null ? "" : new String(b, StandardCharsets.UTF_8)));
            }
        });
    }

    private void icon(final String host, final List<String> urls) {
        slowly(new Runnable() {
            @Override
            public void run() {
                if (!shelf.save(host, Shelf.logoFrom(urls))) return;
                later.post(new Runnable() {
                    @Override
                    public void run() {
                        shelf.forget(host);
                        if (!isDestroyed()) tell(put(say("logo"), "host", host));
                    }
                });
            }
        });
    }

    private void wall(final Uri u) {
        final int most = Math.max(getResources().getDisplayMetrics().widthPixels, getResources().getDisplayMetrics().heightPixels);
        slowly(new Runnable() {
            @Override
            public void run() {
                boolean ok = false;
                try (InputStream in = getContentResolver().openInputStream(u)) {
                    ok = in != null && shelf.paper(in, getCacheDir(), most);
                } catch (IOException | RuntimeException e) {
                    // said below
                }
                tellLater(ok ? say("wall") : put(say("say"), "t", "This picture cannot be used"));
            }
        });
    }

    /** About a new version of Interust, from any thread. */
    void news(String what, String k, Object v) {
        JSONObject o = put(say("news"), "k", what);
        tellLater(k.isEmpty() ? o : put(o, k, v));
    }

    /** Texts for Microsoft Translator, with the user's own key. */
    private void tongue(final JSONObject a) {
        new Thread() {
            @Override
            public void run() {
                int code = 0;
                String text = "";
                try {
                    if (!a.optString("url").startsWith(Renew.only)) return;
                    java.net.HttpURLConnection c = (java.net.HttpURLConnection) new java.net.URL(a.optString("url")).openConnection();
                    c.setConnectTimeout(20000);
                    c.setReadTimeout(20000);
                    c.setInstanceFollowRedirects(false); // the key goes nowhere else
                    c.setRequestMethod("POST");
                    c.setDoOutput(true);
                    c.setRequestProperty("Content-Type", "application/json; charset=UTF-8");
                    c.setRequestProperty("Ocp-Apim-Subscription-Key", a.optString("key"));
                    if (!a.optString("region").isEmpty()) c.setRequestProperty("Ocp-Apim-Subscription-Region", a.optString("region"));
                    byte[] b = a.optString("body").getBytes(StandardCharsets.UTF_8);
                    c.setFixedLengthStreamingMode(b.length);
                    try (java.io.OutputStream o = c.getOutputStream()) {
                        o.write(b);
                    }
                    code = c.getResponseCode();
                    if (code == 200) {
                        try (InputStream in = c.getInputStream()) {
                            java.io.ByteArrayOutputStream o = new java.io.ByteArrayOutputStream();
                            Shelf.copy(in, o, 4 << 20);
                            text = new String(o.toByteArray(), StandardCharsets.UTF_8);
                        }
                    }
                    c.disconnect();
                } catch (IOException | RuntimeException e) {
                    code = 0;
                }
                tellLater(put(put(put(say("trans"), "n", a.optLong("n")), "code", code), "body", text));
            }
        }.start();
    }

    // ------------------------------------------------------------ passwords

    /** Fingerprint, face or PIN: whatever the phone is locked with. */
    @SuppressWarnings("deprecation")
    private void owner() {
        KeyguardManager k = (KeyguardManager) getSystemService(Context.KEYGUARD_SERVICE);
        Intent i = k.isDeviceSecure() ? k.createConfirmDeviceCredentialIntent("Interust", "To see a saved password") : null;
        if (i == null) tell(put(put(say("owner"), "ok", false), "none", true));
        else ask(i, 4);
    }

    private void copyKey(String t) {
        ClipData c = ClipData.newPlainText("", t);
        PersistableBundle b = new PersistableBundle();
        b.putBoolean("android.content.extra.IS_SENSITIVE", true); // then the phone does not show it while copying
        c.getDescription().setExtras(b);
        ((ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE)).setPrimaryClip(c);
        copied = t;
        due = false;
        later.removeCallbacks(minute);
        later.postDelayed(minute, 60000);
    }

    private boolean due;
    private final Runnable minute = new Runnable() {
        @Override
        public void run() {
            due = true;
            uncopy();
        }
    };

    /** Takes the password out of the clipboard, if it is still there. Android lets us look only while we are in front. */
    private void uncopy() {
        if (!due || copied == null || !hasWindowFocus()) return;
        ClipboardManager m = (ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE);
        ClipData c = m.getPrimaryClip();
        if (c != null && c.getItemCount() > 0 && copied.contentEquals(String.valueOf(c.getItemAt(0).getText()))) m.setPrimaryClip(ClipData.newPlainText("", ""));
        copied = null;
    }

    @Override
    public void onWindowFocusChanged(boolean on) {
        super.onWindowFocusChanged(on);
        if (on) uncopy();
    }

    /** A file with passwords, chosen by the user. */
    private void keys(Uri u) {
        byte[] raw = new byte[0];
        try (InputStream in = getContentResolver().openInputStream(u)) {
            java.io.ByteArrayOutputStream o = new java.io.ByteArrayOutputStream();
            if (in != null) Shelf.copy(in, o, 20 << 20);
            raw = o.toByteArray();
        } catch (IOException | RuntimeException e) {
            // empty: said by the Rust part
        }
        doc = u;
        byte[] r = Core.hand(raw);
        java.util.Arrays.fill(raw, (byte) 0);
        try {
            carryOut(new JSONObject(new String(r, StandardCharsets.UTF_8)));
        } catch (JSONException e) {
            return;
        }
        next();
    }

    private void trashDoc() {
        boolean ok = false;
        try {
            ok = doc != null && DocumentsContract.deleteDocument(getContentResolver(), doc);
        } catch (Exception e) {
            // the app it comes from does not let us
        }
        doc = null;
        toast(ok ? "The file is deleted." : "Please delete it in the app for your files.");
    }

    private void wipe() {
        CookieManager.getInstance().removeAllCookies(null);
        CookieManager.getInstance().flush();
        WebStorage.getInstance().deleteAllData();
        WebView w = pages.isEmpty() ? new WebView(this) : pages.values().iterator().next();
        w.clearCache(true);
        if (pages.isEmpty()) w.destroy();
        large.clear();
    }

    /** Asks another app, if there is one. */
    private void ask(Intent i, int what) {
        try {
            startActivityForResult(i, what);
        } catch (ActivityNotFoundException e) {
            toast("There is no app for this on your phone.");
        }
    }

    // ------------------------------------------------------------ downloads

    private void offer(String url, String disposition, String type, long size, String page) {
        if (!url.startsWith("https://") && !url.startsWith("http://")) {
            toast("This kind of file cannot be saved yet.");
            return;
        }
        String name = URLUtil.guessFileName(url, disposition, type);
        // names that are not English come this way
        Matcher m = Pattern.compile("filename\\*\\s*=\\s*UTF-8'[^']*'([^;]+)", Pattern.CASE_INSENSITIVE).matcher(disposition == null ? "" : disposition);
        if (m.find()) name = Uri.decode(m.group(1).trim());
        JSONObject v = put(put(put(say("offer"), "url", url), "name", name), "type", type == null ? "" : type);
        tell(put(put(v, "size", Math.max(0, size)), "page", page));
    }

    private void fetch(JSONObject a) {
        if (android.os.Build.VERSION.SDK_INT >= 33 && checkSelfPermission("android.permission.POST_NOTIFICATIONS") != android.content.pm.PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[] {"android.permission.POST_NOTIFICATIONS"}, 2); // it goes on without, too
        }
        String who = agent != null ? agent : WebSettings.getDefaultUserAgent(this);
        new Fetch(getApplicationContext(), this, a.optLong("id"), a.optString("url"), a.optString("name"), a.optString("type"), a.optString("page"), a.optString("file"), a.optLong("from"), a.optLong("size"), who).start();
        try {
            startService(new Intent(this, secret() ? Keep.Secret.class : Keep.class));
        } catch (RuntimeException e) {
            // then it goes on as long as Android lets it
        }
    }

    /** What a download says, from its own thread. */
    @Override
    public void say(String what, long id, Object... more) {
        final JSONObject v = about(what, id);
        for (int i = 0; i + 1 < more.length; i += 2) put(v, (String) more[i], more[i + 1]);
        WORDS.post(new Runnable() {
            @Override
            public void run() {
                hear(v);
            }
        });
    }

    /** Lives longer than the window, so that no word of a download gets lost. */
    private static final Handler WORDS = new Handler(Looper.getMainLooper());
    static Main open;

    private static void hear(JSONObject v) {
        if (open != null) open.tell(v);
        else raw(v); // the window is closed, the Rust part still keeps the list
    }

    private void openFile(String file, String type, String name) {
        if (!file.startsWith("content:")) {
            toast("It is in the folder of Interust: " + name);
            return;
        }
        String end = name.substring(name.lastIndexOf('.') + 1).toLowerCase(java.util.Locale.ROOT);
        String kind = android.webkit.MimeTypeMap.getSingleton().getMimeTypeFromExtension(end);
        if (kind == null) kind = type.isEmpty() ? "*/*" : type;
        ask(new Intent(Intent.ACTION_VIEW).setDataAndType(Uri.parse(file), kind).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION), 0);
    }

    private void toast(String s) {
        Toast.makeText(this, s, Toast.LENGTH_LONG).show();
    }

    // ------------------------------------------------------------ websites

    private WebView make(final long id) {
        final WebView w = new WebView(this);
        WebSettings s = w.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setUseWideViewPort(true);
        s.setLoadWithOverviewMode(true);
        s.setBuiltInZoomControls(true);
        s.setDisplayZoomControls(false);
        s.setSupportMultipleWindows(true);
        s.setAllowFileAccess(false);
        s.setAllowContentAccess(false);
        s.setGeolocationEnabled(false);
        s.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        s.setTextZoom(zoom);
        if (agent == null) agent = s.getUserAgentString();
        Page page = new Page(id);
        w.setTag(page);
        w.setWebViewClient(page);
        w.setFindListener(new WebView.FindListener() {
            @Override
            public void onFindResultReceived(int i, int n, boolean done) {
                if (done && pages.get(id) == w) tell(put(put(say("found"), "i", n == 0 ? 0 : i + 1), "n", n));
            }
        });
        w.setWebChromeClient(new Around(id));
        w.setDownloadListener(new DownloadListener() {
            @Override
            public void onDownloadStart(String url, String agent, String disposition, String type, long size) {
                if (hidden.containsKey(id)) tell(about("close", id)); // the window was only for the file
                offer(url, disposition, type, size, w.getUrl() == null ? url : w.getUrl());
            }
        });
        w.setOnLongClickListener(new View.OnLongClickListener() {
            @Override
            public boolean onLongClick(View v) {
                final int t = w.getHitTestResult().getType();
                final String picture = t == WebView.HitTestResult.SRC_IMAGE_ANCHOR_TYPE || t == WebView.HitTestResult.IMAGE_TYPE ? w.getHitTestResult().getExtra() : "";
                if (t == WebView.HitTestResult.IMAGE_TYPE) {
                    tell(put(put(say("link"), "url", ""), "img", picture));
                    return true;
                }
                if (t != WebView.HitTestResult.SRC_ANCHOR_TYPE && t != WebView.HitTestResult.SRC_IMAGE_ANCHOR_TYPE) return false;
                w.requestFocusNodeHref(new Handler(Looper.getMainLooper()) {
                    @Override
                    public void handleMessage(Message m) {
                        String u = m.getData().getString("url");
                        if (u != null) tell(put(put(say("link"), "url", u), "img", picture));
                    }
                }.obtainMessage());
                return true;
            }
        });
        w.setVisibility(View.INVISIBLE);
        web.addView(w, fill());
        pages.put(id, w);
        return w;
    }

    private void drop(long id) {
        hidden.remove(id);
        final WebView w = pages.remove(id);
        if (w == null) return;
        if (film != null) unfilm();
        web.removeView(w);
        // it may be the one that is just calling us
        later.post(new Runnable() {
            @Override
            public void run() {
                w.destroy();
            }
        });
    }

    /** The link that was tapped, if it was one of text. */
    private static String link(WebView w) {
        WebView.HitTestResult r = w.getHitTestResult();
        return r.getType() == WebView.HitTestResult.SRC_ANCHOR_TYPE && r.getExtra() != null ? r.getExtra() : "";
    }

    private static JSONObject about(String what, long id) {
        return put(say(what), "id", id);
    }

    private final class Page extends WebViewClient {
        private final long id;
        /** where it is; the threads that load read it */
        private volatile String at = "";
        final AtomicInteger stopped = new AtomicInteger();

        Page(long id) {
            this.id = id;
        }

        @Override
        public WebResourceResponse shouldInterceptRequest(WebView w, WebResourceRequest r) {
            String url = r.getUrl().toString();
            if (r.isForMainFrame()) {
                at = url;
                stopped.set(0);
                return null;
            }
            if (!Core.stops(url.getBytes(StandardCharsets.UTF_8), at.getBytes(StandardCharsets.UTF_8))) return null;
            stopped.incrementAndGet();
            return new WebResourceResponse("text/plain", "utf-8", new ByteArrayInputStream(new byte[0]));
        }

        /** Of a window that a page opened it is clear now where it leads. False: it was an ad and is gone. */
        private boolean leads(String url) {
            String link = hidden.get(id);
            if (link == null || !(url.startsWith("https://") || url.startsWith("http://"))) return true;
            hidden.remove(id);
            tell(put(put(about("leads", id), "url", url), "link", link));
            return pages.containsKey(id);
        }

        private void run(WebView w) {
            String h = w.getUrl() == null ? null : Uri.parse(w.getUrl()).getHost();
            if (!js.isEmpty() && h != null && !off.contains(h.toLowerCase(java.util.Locale.ROOT))) w.evaluateJavascript(js, null);
            if (!pw.isEmpty() && h != null) w.evaluateJavascript(pw, null);
        }

        private void address(WebView w, String url) {
            if (pages.get(id) != w) return; // closed meanwhile
            tell(put(put(put(about("url", id), "url", url), "back", w.canGoBack()), "fwd", w.canGoForward()));
        }

        // (no @Override on what is newer than the oldest Android this is checked with)
        public boolean shouldOverrideUrlLoading(WebView w, WebResourceRequest r) {
            String scheme = r.getUrl().getScheme();
            if (scheme == null || scheme.equalsIgnoreCase("http") || scheme.equalsIgnoreCase("https") || scheme.equalsIgnoreCase("about") || scheme.equalsIgnoreCase("blob")) {
                if (!r.isForMainFrame() || !scheme.toLowerCase(java.util.Locale.ROOT).startsWith("http")) return false;
                String url = r.getUrl().toString();
                if (hidden.containsKey(id)) return !leads(url);
                if (pages.get(id) != w || busy) return false;
                JSONObject a = raw(put(put(about("nav", id), "url", url), "link", r.hasGesture() ? link(w) : ""));
                carryOut(a);
                next();
                return a.optBoolean("stop");
            }
            if (r.isForMainFrame() && r.hasGesture() && id == shown) tell(put(say("outside"), "url", r.getUrl().toString()));
            return true;
        }

        @Override
        public void onPageStarted(WebView w, String url, Bitmap icon) {
            if (!leads(url)) return;
            address(w, url);
            run(w);
        }

        @Override
        public void doUpdateVisitedHistory(WebView w, String url, boolean again) {
            if (hidden.containsKey(id)) return;
            address(w, url);
            run(w);
        }

        @Override
        public void onPageFinished(WebView w, String url) {
            if (pages.get(id) != w || hidden.containsKey(id)) return;
            run(w);
            address(w, w.getUrl() == null ? url : w.getUrl());
            if (w.getTitle() != null) tell(put(about("title", id), "t", w.getTitle()));
            tell(about("done", id));
        }

        @Override
        public void onReceivedSslError(WebView w, SslErrorHandler h, SslError e) {
            h.cancel();
            if (id == shown) toast("This website cannot prove who it is, so it was not opened.");
        }

        public boolean onRenderProcessGone(WebView w, RenderProcessGoneDetail d) {
            if (pages.get(id) == w) {
                drop(id);
                tell(about("gone", id));
            }
            return true;
        }
    }

    private final class Around extends WebChromeClient {
        private final long id;

        Around(long id) {
            this.id = id;
        }

        @Override
        public void onProgressChanged(WebView w, int p) {
            if (pages.get(id) == w) tell(put(about("load", id), "p", p));
        }

        @Override
        public void onReceivedTitle(WebView w, String t) {
            if (pages.get(id) == w && t != null) tell(put(about("title", id), "t", t));
        }

        @Override
        public boolean onCreateWindow(WebView w, boolean dialog, boolean tapped, Message to) {
            // a window nobody asked for is an ad
            if (!tapped || pages.get(id) != w || busy) return false;
            JSONObject r = raw(put(about("popup", id), "link", link(w)));
            if (!r.has("id")) return false;
            final long n = r.optLong("id");
            hidden.put(n, "");
            if (w.getHitTestResult().getType() == WebView.HitTestResult.SRC_IMAGE_ANCHOR_TYPE) {
                w.requestFocusNodeHref(new Handler(Looper.getMainLooper()) {
                    @Override
                    public void handleMessage(Message m) {
                        String u = m.getData().getString("url");
                        if (u != null && hidden.containsKey(n)) hidden.put(n, u);
                    }
                }.obtainMessage());
            }
            ((WebView.WebViewTransport) to.obj).setWebView(make(n));
            to.sendToTarget();
            later.postDelayed(new Runnable() {
                @Override
                public void run() {
                    // it stays empty; then the page writes into it itself
                    if (hidden.remove(n) != null) tell(about("leads", n));
                }
            }, 2500);
            carryOut(r);
            next();
            return true;
        }

        /** The parts of page.js about passwords and translating speak this way; it is no question to the user. */
        @Override
        public boolean onJsPrompt(WebView w, String from, String what, String word, JsPromptResult r) {
            boolean tr = "interust:tr".equals(what);
            if (!tr && !"interust:pw".equals(what)) return false;
            r.confirm("");
            if (pages.get(id) == w && !hidden.containsKey(id) && word != null && word.length() < (tr ? 60000 : 8000) && w.getUrl() != null) {
                tell(put(put(put(about(tr ? "tr" : "pw", id), "url", w.getUrl()), "from", from), "m", word));
            }
            return true;
        }

        @Override
        public void onReceivedIcon(WebView w, Bitmap b) {
            String h = secret() || pages.get(id) != w || hidden.containsKey(id) || w.getUrl() == null ? "" : host(w.getUrl());
            if (h.isEmpty() || b == null || b.getWidth() < 24 || shelf.has(h)) return;
            if (shelf.save(h, b)) tell(put(say("logo"), "host", h));
        }

        @Override
        public void onReceivedTouchIconUrl(WebView w, String url, boolean ready) {
            // a larger one, and only the first time
            String h = secret() || pages.get(id) != w || hidden.containsKey(id) || w.getUrl() == null ? "" : host(w.getUrl());
            if (h.isEmpty() || !large.add(h)) return;
            List<String> l = new ArrayList<>();
            l.add(url);
            icon(h, l);
        }

        @Override
        public void onCloseWindow(WebView w) {
            if (pages.get(id) == w) tell(about("close", id));
        }

        @Override
        public void onShowCustomView(View v, CustomViewCallback over) {
            if (film != null || id != shown) {
                over.onCustomViewHidden();
                return;
            }
            film = v;
            filmOver = over;
            v.setBackgroundColor(0xff000000);
            root.addView(v, fill());
            getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            root.setSystemUiVisibility(bars() | View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY);
            setRequestedOrientation(ActivityInfo.SCREEN_ORIENTATION_SENSOR);
        }

        @Override
        public void onHideCustomView() {
            unfilm();
        }

        @Override
        public boolean onShowFileChooser(WebView w, ValueCallback<Uri[]> to, FileChooserParams p) {
            if (wantsFiles != null) wantsFiles.onReceiveValue(null);
            wantsFiles = to;
            try {
                startActivityForResult(p.createIntent(), 1);
            } catch (ActivityNotFoundException e) {
                wantsFiles = null;
                to.onReceiveValue(null);
            }
            return true;
        }

        @Override
        public void onGeolocationPermissionsShowPrompt(String from, GeolocationPermissions.Callback c) {
            c.invoke(from, false, false);
        }
    }

    /** The full-screen video is over. */
    private void unfilm() {
        if (film == null) return;
        root.removeView(film);
        film = null;
        getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        root.setSystemUiVisibility(bars());
        setRequestedOrientation(ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED);
        WebChromeClient.CustomViewCallback c = filmOver;
        filmOver = null;
        c.onCustomViewHidden();
    }

    // ------------------------------------------------------------ from Android

    @Override
    protected void onActivityResult(int what, int result, Intent data) {
        if (what == 3 && result == RESULT_OK && data != null && data.getData() != null) wall(data.getData());
        if (what == 4) tell(put(say("owner"), "ok", result == RESULT_OK));
        if (what == 5 && result == RESULT_OK && data != null && data.getData() != null) keys(data.getData());
        if (what != 1 || wantsFiles == null) return;
        wantsFiles.onReceiveValue(WebChromeClient.FileChooserParams.parseResult(result, data));
        wantsFiles = null;
    }

    @Override
    public void onBackPressed() {
        if (film != null) unfilm();
        else tell(say("back"));
    }

    @Override
    protected void onPause() {
        tell(say("pause"));
        if (!pages.isEmpty()) CookieManager.getInstance().flush();
        if (pages.containsKey(shown)) pages.get(shown).onPause();
        super.onPause();
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (pages.containsKey(shown)) pages.get(shown).onResume();
        tell(say("resume"));
    }

    @Override
    public void onTrimMemory(int level) {
        super.onTrimMemory(level);
        if (level >= TRIM_MEMORY_BACKGROUND || level == TRIM_MEMORY_RUNNING_LOW || level == TRIM_MEMORY_RUNNING_CRITICAL) {
            tell(say("trim"));
            shelf.less();
        }
    }

    @Override
    protected void onDestroy() {
        for (WebView w : pages.values()) {
            web.removeView(w);
            w.destroy();
        }
        pages.clear();
        later.removeCallbacksAndMessages(null);
        aside.shutdown();
        if (open == this) open = null;
        super.onDestroy();
    }
}
