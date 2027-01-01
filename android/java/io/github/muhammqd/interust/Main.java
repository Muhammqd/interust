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
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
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
import java.io.File;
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
public class Main extends Activity implements Paper.Finger {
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
    private String js = "", pw = "";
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
        app = getApplicationContext();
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
        if (!secret()) unpack(old != null && !engine);
        JSONObject v = put(put(put(say("start"), "dir", getFilesDir().getPath()), "private", secret()), "dark", dark(getResources().getConfiguration()));
        put(put(v, "zone", TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 60000), "logos", new JSONArray(shelf.hosts()));
        put(v, "lang", java.util.Locale.getDefault().getLanguage());
        put(v, "still", still());
        put(v, "fresh", old == null); // else Android had only put it aside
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
        } else if (Intent.ACTION_SEND.equals(i.getAction()) && i.getCharSequenceExtra(Intent.EXTRA_TEXT) != null) {
            tell(put(say("shared"), "t", i.getCharSequenceExtra(Intent.EXTRA_TEXT).toString()));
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
        if (paper.getWidth() > 0) tell(put(put(put(say("size"), "w", paper.getWidth() / dp), "h", paper.getHeight() / dp), "kb", typing()));
    }

    /** Is the keyboard there? What it covers counts as a part of the edge that is not always there. */
    @SuppressWarnings("deprecation")
    private boolean typing() {
        android.view.WindowInsets i = root.getRootWindowInsets();
        return i != null && i.getSystemWindowInsetBottom() - i.getStableInsetBottom() > 100 * dp;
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
            rim(r.optJSONArray("rim"));
            place(r.optJSONObject("edit"));
            JSONArray acts = r.optJSONArray("acts");
            for (int i = 0; acts != null && i < acts.length(); i++) act(acts.optJSONObject(i));
            front = r.optLong("web");
            top = Math.round((float) r.optDouble("top", 0) * dp);
            low = Math.round((float) r.optDouble("low", 0) * dp);
            show(front, top, low);
            paper.moves(moves = r.optBoolean("frame"));
            if (moves && !gliding && !swaps) glide();
            paper.look();
        } finally {
            busy = false;
        }
    }

    private int above, below;

    /** The colours behind the clock and behind Android's own buttons. */
    private void rim(JSONArray c) {
        if (c == null) return;
        if (above != c.optInt(0)) getWindow().setStatusBarColor(above = c.optInt(0));
        if (below != c.optInt(1)) getWindow().setNavigationBarColor(below = c.optInt(1));
    }

    /** Something still moves. */
    private boolean moves;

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
        // A finger is never quite still: it rests as long as it stays near the place where it came down.
        if (kind.equals("down") || !r.optBoolean("hold")) later.removeCallbacks(rests);
        if (kind.equals("down") && r.optBoolean("hold")) later.postDelayed(rests, 430);
        carryOut(r);
        next();
        return r.optBoolean("take");
    }

    private long front;
    private int top, low;

    // ------------------------------------------------------------ with and without the graphics chip

    /**
     * A window that draws with the graphics chip takes about 80 MB on a large phone, whatever is in it: some buffers of
     * the size of the screen, and the driver. Websites need that, the home page and the lists do not. A window asks for
     * it when it is added, and only then; so it is taken away and added again, with a cover in front meanwhile.
     */
    private boolean chip, swaps;
    /** pages that wait for it */
    private final ArrayDeque<JSONObject> opens = new ArrayDeque<>();

    private static final int CHIP = WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED;

    private void swap(final boolean on) {
        if (swaps || on == chip) return;
        swaps = true;
        final Runnable go = new Runnable() {
            @Override
            public void run() {
                if (!swaps) return;
                later.removeCallbacks(this);
                rebuild(on);
            }
        };
        final byte[] last = paper.shown();
        cover = new View(this) {
            @Override
            protected void onDraw(android.graphics.Canvas c) {
                super.onDraw(c);
                // it looks like what is behind it: nobody has to see that the window goes
                int[] own = new int[2], there = new int[2];
                getLocationOnScreen(own);
                paper.getLocationOnScreen(there);
                c.save();
                c.translate(there[0] - own[0], there[1] - own[1]);
                paper.paint(c, last);
                c.restore();
                later.postDelayed(go, 34); // now it is on the screen
            }
        };
        cover.setBackgroundColor(ground);
        cover.setWillNotDraw(false);
        try {
            WindowManager.LayoutParams l = new WindowManager.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT, WindowManager.LayoutParams.TYPE_APPLICATION,
                    WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE | WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE | WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN, android.graphics.PixelFormat.TRANSLUCENT);
            getWindowManager().addView(cover, l);
        } catch (RuntimeException e) {
            cover = null; // it goes without
        }
        later.postDelayed(go, cover == null ? 0 : 300);
    }

    private View cover;
    private int ground;

    private void rebuild(boolean on) {
        swaps = false;
        View d = getWindow().getDecorView();
        if (!isFinishing() && !isDestroyed() && d.isAttachedToWindow() && (on || pages.isEmpty())) {
            chip = on;
            if (on) getWindow().addFlags(CHIP);
            else getWindow().clearFlags(CHIP);
            getWindow().setWindowAnimations(0); // nobody has to see it
            try {
                getWindowManager().removeViewImmediate(d);
                getWindowManager().addView(d, getWindow().getAttributes());
            } catch (RuntimeException e) {
                recreate(); // all is kept in the Rust part
                return;
            }
            paper.requestFocus();
        }
        while (!opens.isEmpty()) act(opens.poll());
        show(front, top, low);
        later.postDelayed(new Runnable() {
            @Override
            public void run() {
                if (moves && !gliding && !swaps) glide();
                fade(5);
            }
        }, 90);
    }

    /** The cover grows pale and goes. */
    private void fade(final int left) {
        final View c = cover;
        if (c == null || left == 0 || still()) {
            uncover();
            return;
        }
        try {
            WindowManager.LayoutParams l = (WindowManager.LayoutParams) c.getLayoutParams();
            l.alpha = left / 6f;
            getWindowManager().updateViewLayout(c, l);
        } catch (RuntimeException e) {
            uncover();
            return;
        }
        later.postDelayed(new Runnable() {
            @Override
            public void run() {
                if (cover == c) fade(left - 1);
            }
        }, 16);
    }

    /** Is the phone set to do without animations? */
    private boolean still() {
        return android.provider.Settings.Global.getFloat(getContentResolver(), android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1) == 0;
    }

    private void uncover() {
        if (cover == null) return;
        try {
            getWindowManager().removeViewImmediate(cover);
        } catch (RuntimeException e) {
            // it is gone
        }
        cover = null;
    }

    private void act(JSONObject a) {
        long id = a.optLong("id");
        String url = a.optString("url");
        WebView p = pages.get(id);
        switch (a.optString("a")) {
            case "open": {
                videos();
                if (!chip) {
                    View d = getWindow().peekDecorView();
                    if (d != null && d.isAttachedToWindow()) {
                        opens.add(a);
                        swap(true);
                        break;
                    }
                    chip = true; // the window is not there yet
                    getWindow().addFlags(CHIP);
                }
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
                forgetOpen(id);
                Bundle b = new Bundle();
                if (p != null && p.saveState(b) != null) asleep.put(id, b);
                drop(id);
                break;
            }
            case "close":
                forgetOpen(id);
                asleep.remove(id);
                shelf.drop(id);
                drop(id);
                break;
            case "snap": if (p != null && p.getVisibility() == View.VISIBLE) snap(id, p, a.optBoolean("plain")); break;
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
            case "wipe": wipe(a.optBoolean("say")); break;
            case "peek": peek(url); break;
            case "run":
                // a password goes only to the website that it belongs to
                if (p != null && p.getUrl() != null && (!a.has("at") || (p.getUrl() + "/").startsWith(a.optString("at") + "/"))) p.evaluateJavascript(a.optString("js"), null);
                break;
            case "news": new Renew(this, url, a.optLong("wait")).start(); break;
            case "check": check(a.optString("file"), a.optLong("size"), a.optString("sha")); break;
            case "install": install(a.optString("file"), a.optString("name"), url); break;
            case "updateclean": // (what older versions have downloaded themselves)
                new File(getCacheDir(), "update.apk").delete();
                new File(getCacheDir(), "update.apk.part").delete();
                break;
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
            case "default": usual(); break;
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
            case "idle": idle(a.optLong("n"), a.optLong("ms")); break;
            case "lean": lean(a.optBoolean("soft")); break;
            case "chip": {
                View d = getWindow().peekDecorView();
                if (d != null && d.isAttachedToWindow()) swap(true);
                break;
            }
            case "aside": aside(a.optLong("ms")); break;
            case "night": Night.plan(app, a.optLong("ms")); break;
            case "pickdir": ask(new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE), 6); break;
            case "inside": inside(a); break;
            case "exit": exit(a.optJSONArray("ids")); break;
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

    /**
     * What the page looks like now, small. The graphics chip copies it from the screen; to paint it anew would take so
     * long that one sees it. `plain`: nothing lies over it there.
     */
    private void snap(final long id, final WebView p, boolean plain) {
        int[] at = new int[2];
        p.getLocationInWindow(at);
        if (plain && chip && !swaps && p.getWidth() > 8 && p.getHeight() > 8 && getWindow().peekDecorView() != null) {
            try {
                final android.graphics.Bitmap b = android.graphics.Bitmap.createBitmap(p.getWidth() / 4, p.getHeight() / 4, android.graphics.Bitmap.Config.ARGB_8888);
                android.view.PixelCopy.request(getWindow(), new android.graphics.Rect(at[0], at[1], at[0] + p.getWidth(), at[1] + p.getHeight()), b, new android.view.PixelCopy.OnPixelCopyFinishedListener() {
                    @Override
                    public void onPixelCopyFinished(int how) {
                        if (how == android.view.PixelCopy.SUCCESS) shelf.snapped(id, b);
                        else if (pages.get(id) == p) shelf.snap(id, p);
                        paper.invalidate();
                    }
                }, later);
                return;
            } catch (RuntimeException | OutOfMemoryError e) {
                // then it is painted
            }
        }
        shelf.snap(id, p);
        paper.invalidate();
    }

    private void forgetOpen(long id) {
        for (java.util.Iterator<JSONObject> i = opens.iterator(); i.hasNext(); ) if (i.next().optLong("id") == id) i.remove();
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
    private void show(long id, int top, int low) {
        FrameLayout.LayoutParams l = (FrameLayout.LayoutParams) web.getLayoutParams();
        if (l.topMargin != top || l.bottomMargin != low) {
            l.topMargin = top;
            l.bottomMargin = low;
            web.setLayoutParams(l);
        }
        rate(id != 0);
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

    private boolean spare;

    /** Websites move at most 60 times a second, if the user wants to save the battery. */
    private void rate(boolean page) {
        float to = spare && page ? 60 : 0;
        WindowManager.LayoutParams l = getWindow().getAttributes();
        if (l.preferredRefreshRate == to) return;
        l.preferredRefreshRate = to;
        getWindow().setAttributes(l);
    }

    /** Counts down a quiet time; as long as something plays, nothing is quiet. */
    private void idle(final long n, final long ms) {
        later.postDelayed(new Runnable() {
            @Override
            public void run() {
                if (((android.media.AudioManager) getSystemService(Context.AUDIO_SERVICE)).isMusicActive()) later.postDelayed(this, ms);
                else tell(put(say("idle"), "n", n));
            }
        }, ms);
    }

    private static boolean asked4video;

    /** Before the first page: which videos would cost a lot of battery? */
    private void videos() {
        if (asked4video) return;
        asked4video = true;
        slowly(new Runnable() {
            @Override
            public void run() {
                tellLater(put(say("slow"), "l", new JSONArray(Video.slow())));
            }
        });
    }

    /** Pages behind another one have worked long enough, unless something plays. */
    private void aside(final long ms) {
        later.postDelayed(new Runnable() {
            @Override
            public void run() {
                if (((android.media.AudioManager) getSystemService(Context.AUDIO_SERVICE)).isMusicActive()) later.postDelayed(this, ms);
                else tell(say("aside"));
            }
        }, ms);
    }

    /** The clocks of all pages stand still: nobody sees Interust, nothing plays and nothing is loaded. */
    private static boolean halted;
    private final Runnable halt = new Runnable() {
        @Override
        public void run() {
            if (!stopped || halted || pages.isEmpty()) return;
            if (((android.media.AudioManager) getSystemService(Context.AUDIO_SERVICE)).isMusicActive() || !Fetch.ALL.isEmpty() || !taken.isEmpty()) {
                later.postDelayed(this, 60000);
                return;
            }
            halted = true;
            pages.values().iterator().next().pauseTimers(); // (it holds for all of them)
        }
    };

    private void goOn(WebView w) {
        if (!halted) return;
        halted = false;
        w.resumeTimers();
    }

    /** What can be given back without ending the program. */
    private void lean(final boolean soft) {
        later.postDelayed(new Runnable() {
            @Override
            public void run() {
                // (the pages are gone by now) the web engine hears it like a warning of Android
                getApplication().onTrimMemory(TRIM_MEMORY_RUNNING_CRITICAL);
                Runtime.getRuntime().gc();
                Core.purge();
                if (soft && chip && pages.isEmpty() && opens.isEmpty() && !stopped && film == null) {
                    swap(false);
                    // (Android gives the memory of the chip back some seconds after nobody uses it)
                    later.postDelayed(new Runnable() {
                        @Override
                        public void run() {
                            memory(pages.get(shown));
                        }
                    }, 12000);
                }
                later.postDelayed(new Runnable() {
                    @Override
                    public void run() {
                        memory(pages.get(shown));
                    }
                }, 700);
            }
        }, 300);
    }

    /** when the program was started */
    private static final long BORN = android.os.SystemClock.elapsedRealtime();

    /** Has a page started the web engine? Its memory comes back only when the program ends. */
    private static boolean engine;
    private boolean stopped, asks;

    private File bed() {
        return new File(getFilesDir(), "asleep");
    }

    /** Nobody sees it, nothing runs: it ends, and starts anew with all its tabs when it is opened again. */
    private void exit(JSONArray ids) {
        if (!engine || !stopped || asks || !pages.isEmpty() || !Fetch.ALL.isEmpty() || secret()) {
            lean(false);
            return;
        }
        bed().mkdirs();
        for (int i = 0; ids != null && i < ids.length(); i++) {
            // where one can go back to in this tab; in a new start they are counted from 1 on
            Bundle b = asleep.get(ids.optLong(i));
            if (b == null) continue;
            try (java.io.DataOutputStream o = new java.io.DataOutputStream(new java.io.BufferedOutputStream(new java.io.FileOutputStream(new File(bed(), String.valueOf(i + 1)))))) {
                for (String k : b.keySet()) {
                    byte[] v = b.getByteArray(k);
                    if (v == null) continue;
                    o.writeUTF(k);
                    o.writeInt(v.length);
                    o.write(v);
                }
            } catch (IOException | RuntimeException e) {
                // then that tab opens its last page only
            }
        }
        android.os.Process.killProcess(android.os.Process.myPid());
    }

    /** What `exit` has kept, if Interust goes on now. It is used once. */
    private void unpack(boolean on) {
        File[] l = bed().listFiles();
        if (l == null) return;
        for (File f : l) {
            if (on) {
                Bundle b = new Bundle();
                try (java.io.DataInputStream in = new java.io.DataInputStream(new java.io.BufferedInputStream(new java.io.FileInputStream(f)))) {
                    while (true) {
                        String k = in.readUTF();
                        byte[] v = new byte[Math.min(in.readInt(), 8 << 20)];
                        in.readFully(v);
                        b.putByteArray(k, v);
                    }
                } catch (java.io.EOFException e) {
                    // that was all
                    asleep.put(Long.parseLong(f.getName()), b);
                } catch (IOException | RuntimeException e) {
                    // then that tab opens its last page only
                }
            }
            f.delete();
        }
        bed().delete();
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
                put(put(v, "cpu", android.os.Process.getElapsedCpuTime() / 1000), "since", (android.os.SystemClock.elapsedRealtime() - BORN) / 1000);
                put(v, "stopped", stopped);
                String[][] of = {{"Web engine and data", "native-heap", "private-other"}, {"Drawing", "graphics"}, {"Programs", "code"}, {"Java", "java-heap", "stack"}, {"Shared with other apps", "system"}};
                JSONArray l = new JSONArray();
                for (String[] o : of) {
                    long kb = 0;
                    for (int i = 1; i < o.length; i++) {
                        String s = m.getMemoryStat("summary." + o[i]);
                        if (s != null && s.matches("[0-9]+")) kb += Long.parseLong(s);
                    }
                    l.put(new JSONArray().put(o[0]).put((kb + 512) / 1024));
                }
                put(v, "of", l);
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
        ground = s.optInt("bg");
        root.setBackgroundColor(ground);
        root.setSystemUiVisibility(bars());
        edit.setTextColor(s.optInt("text"));
        edit.setHintTextColor(s.optInt("muted"));
        edit.setHighlightColor(s.optInt("acc") & 0xffffff | 0x55000000);
        Fetch.limit = s.optLong("limit");
        spare = s.optBoolean("spare");
        js = s.optString("js");
        pw = s.optString("pw");
        off = new HashSet<>(strings(s.optJSONArray("off")));
        zoom = s.optInt("zoom", 100);
        Fetch.fast = s.optBoolean("parts", true);
        cookies = s.optInt("cookies", 1);
        safe = s.optBoolean("safe", true);
        boolean other = !early.equals(s.optString("early"));
        early = s.optString("early");
        for (WebView w : pages.values()) {
            w.getSettings().setTextZoom(zoom);
            guard(w);
            if (other) ((Page) w.getTag()).early(w);
        }
    }

    /** What websites may do: 0 all cookies, 1 only their own, 2 none; and does Google warn about dangerous ones? */
    private int cookies = 1;
    private boolean safe = true;
    /** runs in each page before anything of the page does */
    private String early = "";

    private void guard(WebView w) {
        // (not before there is a page: it would start the web engine)
        CookieManager.getInstance().setAcceptCookie(cookies < 2);
        CookieManager.getInstance().setAcceptThirdPartyCookies(w, cookies == 0);
        w.getSettings().setSafeBrowsingEnabled(safe);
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
            if (i == 1 || a.has("yes")) e.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
            l.addView(e, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
            boxes.add(e);
        }
        new AlertDialog.Builder(this).setTitle(a.optString("title")).setView(l).setNegativeButton("Cancel", null).setPositiveButton(a.optString("yes", "Save"), new DialogInterface.OnClickListener() {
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
                        paper.invalidate();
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

    /** Is the new version of Interust there as GitHub has made it? */
    private void check(final String file, final long size, final String sha) {
        new Thread() {
            @Override
            public void run() {
                boolean ok = false;
                try (InputStream in = file.startsWith("content:") ? getContentResolver().openInputStream(Uri.parse(file)) : new java.io.FileInputStream(file)) {
                    java.security.MessageDigest d = java.security.MessageDigest.getInstance("SHA-256");
                    byte[] b = new byte[65536];
                    long all = 0;
                    for (int n; (n = in.read(b)) > 0; all += n) d.update(b, 0, n);
                    StringBuilder h = new StringBuilder();
                    for (byte x : d.digest()) h.append(String.format("%02x", x));
                    ok = all > 0 && (size == 0 || size == all) && (sha.isEmpty() || sha.equalsIgnoreCase(h.toString()));
                } catch (IOException | java.security.GeneralSecurityException | RuntimeException e) {
                    // it is gone
                }
                news("checked", "ok", ok);
            }
        }.start();
    }

    /**
     * Opens the folder with a downloaded app, so that the user can tap it. Interust may not install it itself: Google
     * blocks browsers that ask for that right, unless they come from the Play Store.
     */
    private void install(String file, String name, String url) {
        if (!file.startsWith("content:")) {
            // (Android 8 and 9: other apps cannot see it there)
            if (url.isEmpty()) toast("It is in the folder of Interust: " + name);
            else elsewhere(url);
            return;
        }
        if (file.contains("/tree/")) {
            toast("Open your files app and tap \u201c" + name + "\u201d in the folder that you have chosen.");
            return;
        }
        Intent[] ways = {
            new Intent(android.app.DownloadManager.ACTION_VIEW_DOWNLOADS),
            new Intent("samsung.myfiles.intent.action.LAUNCH_MY_FILES").putExtra("samsung.myfiles.intent.extra.START_PATH", "/storage/emulated/0/Download"),
        };
        for (Intent i : ways) {
            try {
                startActivity(i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
                toast("Tap \u201c" + name + "\u201d to install it.");
                return;
            } catch (ActivityNotFoundException | SecurityException e) {
                // the next one
            }
        }
        toast("Open your files app, then Downloads, and tap \u201c" + name + "\u201d.");
    }

    /** For Android 8 and 9: the new version is downloaded by another browser. */
    private void elsewhere(String url) {
        PackageManager m = getPackageManager();
        Intent web = new Intent(Intent.ACTION_VIEW, Uri.parse("https://example.com/")).addCategory(Intent.CATEGORY_BROWSABLE);
        String[] known = {"com.android.chrome", "com.sec.android.app.sbrowser", "org.mozilla.firefox", "com.microsoft.emmx", "com.brave.browser", "com.opera.browser"};
        ResolveInfo best = null;
        int rank = 99;
        for (ResolveInfo i : m.queryIntentActivities(web, PackageManager.MATCH_ALL)) {
            String p = i.activityInfo.packageName;
            if (p.equals(getPackageName())) continue;
            int r = java.util.Arrays.asList(known).indexOf(p);
            if (r < 0) r = known.length;
            if (r < rank) {
                rank = r;
                best = i;
            }
        }
        try {
            if (best == null) throw new ActivityNotFoundException();
            String name = String.valueOf(best.loadLabel(m));
            startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)).addCategory(Intent.CATEGORY_BROWSABLE).setPackage(best.activityInfo.packageName).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            toast(name + " downloads the new version. Tap Open there when it is done.");
        } catch (RuntimeException e) {
            ((ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE)).setPrimaryClip(ClipData.newPlainText("", url));
            toast("The link is copied. Open it in another browser.");
        }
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

    /** Cookies and all that websites have stored. `say`: the pages wait for it. */
    private void wipe(boolean say) {
        final Runnable washed = !say ? null : new Runnable() {
            @Override
            public void run() {
                later.removeCallbacks(this);
                if (!isDestroyed()) tell(say("washed"));
            }
        };
        if (say) later.postDelayed(washed, 3000); // (should the answer never come)
        CookieManager.getInstance().removeAllCookies(!say ? null : new ValueCallback<Boolean>() {
            @Override
            public void onReceiveValue(Boolean any) {
                later.post(washed);
            }
        });
        CookieManager.getInstance().flush();
        WebStorage.getInstance().deleteAllData();
        WebView w = pages.isEmpty() ? new WebView(this) : pages.values().iterator().next();
        w.clearCache(true);
        if (pages.isEmpty()) w.destroy();
        large.clear();
    }

    /** Asks another app, if there is one. */
    // ------------------------------------------------------------ the default browser

    private static final String BROWSER = "android.app.role.BROWSER";
    private long asked;

    /** Is Interust the default browser? Since Android 10 that is a "role" (not known to the android.jar of old tools). */
    private boolean usually() {
        if (android.os.Build.VERSION.SDK_INT >= 29) {
            try {
                Object r = getSystemService("role");
                return (Boolean) r.getClass().getMethod("isRoleHeld", String.class).invoke(r, BROWSER);
            } catch (Exception e) {
                // then as before
            }
        }
        ResolveInfo i = opens();
        return i != null && i.activityInfo.packageName.equals(getPackageName());
    }

    /** What opens a link now. */
    private ResolveInfo opens() {
        return getPackageManager().resolveActivity(new Intent(Intent.ACTION_VIEW, Uri.parse("https://example.com/")).addCategory(Intent.CATEGORY_BROWSABLE), PackageManager.MATCH_DEFAULT_ONLY);
    }

    private void tellUsual() {
        if (secret()) return;
        try {
            boolean own = usually();
            ResolveInfo i = own ? null : opens();
            // ("android" is the list to choose from)
            boolean name = i != null && !i.activityInfo.packageName.equals("android") && !i.activityInfo.packageName.equals(getPackageName());
            tell(put(put(say("usual"), "own", own), "who", name ? String.valueOf(i.loadLabel(getPackageManager())) : ""));
        } catch (RuntimeException e) {
            // it stays unknown, and nobody is asked
        }
    }

    /** Android asks the user whether Interust may be the default browser. */
    private void usual() {
        if (android.os.Build.VERSION.SDK_INT >= 29 && !usually()) {
            try {
                Object r = getSystemService("role");
                if ((Boolean) r.getClass().getMethod("isRoleAvailable", String.class).invoke(r, BROWSER)) {
                    Intent i = (Intent) r.getClass().getMethod("createRequestRoleIntent", String.class).invoke(r, BROWSER);
                    asked = android.os.SystemClock.elapsedRealtime();
                    ask(i, 7);
                    return;
                }
            } catch (Exception e) {
                // the list of Android does it, too
            }
        }
        ask(new Intent("android.settings.MANAGE_DEFAULT_APPS_SETTINGS"), 0);
    }

    private void ask(Intent i, int what) {
        try {
            startActivityForResult(i, what);
            asks = what > 1;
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

    /** A link that the user has pasted: is there a file, and what is it called? */
    private void peek(final String url) {
        final String who = agent != null ? agent : WebSettings.getDefaultUserAgent(this);
        new Thread() {
            @Override
            public void run() {
                String disposition = null, type = "", at = url;
                long size = 0;
                boolean there = false;
                try {
                    java.net.HttpURLConnection c = Fetch.open(url, "", who, 0, Long.MAX_VALUE);
                    there = c.getResponseCode() == 200;
                    disposition = c.getHeaderField("Content-Disposition");
                    if (c.getContentType() != null) type = c.getContentType().split(";")[0].trim();
                    size = Math.max(0, c.getContentLengthLong());
                    at = c.getURL().toString();
                    c.disconnect();
                } catch (IOException | RuntimeException e) {
                    // there is nothing
                }
                final boolean page = there && type.equals("text/html") && disposition == null, file = there && !page;
                final String d = disposition, t = type, last = at;
                final long n = size;
                later.post(new Runnable() {
                    @Override
                    public void run() {
                        if (isDestroyed()) return;
                        // (its name is where it really lies, but only the first address stays good for long)
                        if (file) offer(url, d != null ? d : "inline; filename*=UTF-8''" + Uri.encode(URLUtil.guessFileName(last, null, t)), t, n, url);
                        else tell(put(put(say("nofile"), "url", url), "page", page));
                    }
                });
            }
        }.start();
    }

    private void fetch(JSONObject a) {
        if (android.os.Build.VERSION.SDK_INT >= 33 && checkSelfPermission("android.permission.POST_NOTIFICATIONS") != android.content.pm.PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[] {"android.permission.POST_NOTIFICATIONS"}, 2); // it goes on without, too
        }
        fetch(app, a);
        try {
            startService(new Intent(this, secret() ? Keep.Secret.class : Keep.class));
        } catch (RuntimeException e) {
            // then it goes on as long as Android lets it
        }
    }

    private static String agent;
    private static Context app;
    /** Says what the downloads say, whether there is a window or not. */
    private static final Fetch.Word SAY = new Fetch.Word() {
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
    };

    private static void fetch(Context c, JSONObject a) {
        String who = agent != null ? agent : WebSettings.getDefaultUserAgent(c);
        new Fetch(c, SAY, a.optLong("id"), a.optString("url"), a.optString("name"), a.optString("type"), a.optString("page"), a.optString("file"), a.optLong("from"), a.optLong("size"), who, a.optJSONArray("todo"), a.optString("dir")).start();
    }

    /** Lives longer than the window, so that no word of a download gets lost. */
    private static final Handler WORDS = new Handler(Looper.getMainLooper());
    static Main open;

    private static void hear(JSONObject v) {
        if (open != null) open.tell(v);
        else bare(raw(v)); // the window is closed, the Rust part still keeps the list
    }

    /** What can be done without a window. */
    private static void bare(JSONObject r) {
        JSONArray l = r.optJSONArray("acts");
        for (int i = 0; l != null && i < l.length(); i++) {
            JSONObject a = l.optJSONObject(i);
            switch (a.optString("a")) {
                case "fetch": fetch(app, a); break;
                case "hold": Fetch.hold(a.optLong("id")); break;
                case "trash": Fetch.cancel(app, a.optLong("id"), a.optString("file")); break;
                case "night": Night.plan(app, a.optLong("ms")); break;
                default: break;
            }
        }
    }

    /** The hours for "Download later" begin, or Android wants an end of it. */
    static void night(Context c, String what) {
        app = c;
        if (open != null) {
            open.tell(say(what));
            return;
        }
        raw(put(put(say("boot"), "dir", c.getFilesDir().getPath()), "zone", TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 60000));
        bare(raw(say(what)));
        if (Fetch.ALL.isEmpty()) return;
        try {
            c.startService(new Intent(c, Keep.class));
        } catch (RuntimeException e) {
            // from here Android does not always allow it
        }
    }

    // ------------------------------------------------------------ files that a page has made itself

    /** the ones that are being handed over: the word that belongs to each */
    private final Map<String, Fetch> taken = new HashMap<>();
    /** data: addresses can be very long; the Rust part gets a short one for them */
    private final Map<String, String> data = new HashMap<>();
    private int number;

    private void made(final long tab, final WebView w, String url, final String type, final long size) {
        final String page = w.getUrl() == null ? "" : w.getUrl();
        String at = url;
        long n = size;
        if (url.regionMatches(true, 0, "data:", 0, 5)) {
            data.clear();
            data.put(at = "data:#" + ++number, url);
            n = 0;
        }
        final String own = at;
        final long all = n;
        w.evaluateJavascript("(function(u){var b=window.__interustBlob&&window.__interustBlob(u);return b?{n:String(b.n),s:b.s}:null})(" + JSONObject.quote(url) + ")", new ValueCallback<String>() {
            @Override
            public void onReceiveValue(String s) {
                JSONObject b = null;
                try {
                    b = new JSONObject(String.valueOf(s));
                } catch (JSONException e) {
                    // it is not known there
                }
                String name = b == null ? "" : b.optString("n");
                String kind = type == null ? "" : type.split(";")[0].trim();
                if (name.isEmpty()) {
                    String end = android.webkit.MimeTypeMap.getSingleton().getExtensionFromMimeType(kind);
                    name = "download" + (end == null ? "" : "." + end);
                }
                JSONObject v = put(put(put(say("offer"), "url", own), "name", name), "type", kind);
                tell(put(put(put(v, "size", Math.max(0, b != null && b.optLong("s") > 0 ? b.optLong("s") : all)), "page", page), "tab", tab));
            }
        });
    }

    private void inside(JSONObject a) {
        String url = a.optString("url");
        WebView w = pages.get(a.optLong("tab"));
        Fetch f = new Fetch(app, SAY, a.optLong("id"), "", a.optString("name"), a.optString("type"), "", "", 0, a.optLong("size"), "", null, a.optString("dir"));
        String whole = data.remove(url);
        if (whole == null && (w == null || !url.startsWith("blob:"))) {
            f.fail("Open the page again, and download it there");
            return;
        }
        if (f.begin() != null) return;
        if (whole != null) {
            try {
                int i = whole.indexOf(',');
                byte[] b = whole.substring(0, i).toLowerCase(java.util.Locale.ROOT).endsWith(";base64") ? android.util.Base64.decode(Uri.decode(whole.substring(i + 1)), android.util.Base64.DEFAULT) : Uri.decode(whole.substring(i + 1)).getBytes(StandardCharsets.UTF_8);
                if (f.put(b)) f.end(b.length);
            } catch (RuntimeException e) {
                f.fail("This file is damaged");
            }
            return;
        }
        String word = Long.toHexString(new java.security.SecureRandom().nextLong());
        taken.put(word, f);
        w.evaluateJavascript(a.optString("js").replace("__SECRET__", word), null);
    }

    /** A piece of such a file. False: no more of it. */
    private boolean piece(String m) {
        int i = m.indexOf(':'), k = m.indexOf(':', i + 1);
        Fetch f = i < 0 ? null : taken.get(m.substring(0, i));
        if (f == null) return false;
        String what = m.substring(i + 1, k < 0 ? m.length() : k);
        boolean on = false;
        try {
            if (what.equals("part")) on = f.put(android.util.Base64.decode(m.substring(k + 1), android.util.Base64.DEFAULT));
            else if (what.equals("end")) f.end(Long.parseLong(m.substring(k + 1)));
            else f.fail("The page did not hand it over");
        } catch (RuntimeException e) {
            f.fail("The page did not hand it over");
        }
        if (!on) taken.remove(m.substring(0, i));
        return on;
    }

    private void openFile(String file, String type, String name) {
        String end = name.substring(name.lastIndexOf('.') + 1).toLowerCase(java.util.Locale.ROOT);
        if (end.equals("apk") || type.equals("application/vnd.android.package-archive")) {
            install(file, name, "");
            return;
        }
        if (!file.startsWith("content:")) {
            toast("It is in the folder of Interust: " + name);
            return;
        }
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
        goOn(w);
        w.setBackgroundColor(ground); // no white flash before the page is there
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
        engine = true;
        // a page that nobody sees is the first that Android may take away
        w.setRendererPriorityPolicy(WebView.RENDERER_PRIORITY_IMPORTANT, true);
        guard(w);
        Page page = new Page(id);
        page.early(w);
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
                boolean own = url.startsWith("blob:") || url.regionMatches(true, 0, "data:", 0, 5);
                if (own) {
                    made(id, w, url, type, size);
                    return;
                }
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

    /** A page that is written by another one counts on white paper. */
    private static WebView white(WebView w) {
        w.setBackgroundColor(android.graphics.Color.WHITE);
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
        private java.lang.reflect.InvocationHandler first;

        Page(long id) {
            this.id = id;
        }

        /** From the next page on this runs before all scripts of the page. */
        void early(WebView w) {
            Early.remove(first);
            first = early.isEmpty() ? null : Early.add(w, early);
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
            // (an old web engine: as early as it can be)
            if (first == null && !early.isEmpty() && h != null) w.evaluateJavascript(early, null);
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

        public void onPageCommitVisible(WebView w, String url) {
            white(w);
        }

        @Override
        public void onPageFinished(WebView w, String url) {
            if (pages.get(id) != w || hidden.containsKey(id)) return;
            white(w);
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
            ((WebView.WebViewTransport) to.obj).setWebView(white(make(n)));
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
            if ("interust:file".equals(what)) {
                r.confirm(word != null && piece(word) ? "" : "stop");
                return true;
            }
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
            if (!shelf.save(h, b)) return;
            tell(put(say("logo"), "host", h));
            paper.invalidate();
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
        asks = false;
        if (what == 3 && result == RESULT_OK && data != null && data.getData() != null) wall(data.getData());
        if (what == 6 && result == RESULT_OK && data != null && data.getData() != null) {
            Uri u = data.getData();
            try {
                getContentResolver().takePersistableUriPermission(u, Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
                tell(put(put(say("dir"), "uri", u.toString()), "name", DocumentsContract.getTreeDocumentId(u)));
            } catch (RuntimeException e) {
                toast("This folder cannot be used.");
            }
        }
        // Android does not ask any more after two times no. Then it answers at once, and the user finds nothing but the list
        if (what == 7 && result != RESULT_OK && android.os.SystemClock.elapsedRealtime() - asked < 600) ask(new Intent("android.settings.MANAGE_DEFAULT_APPS_SETTINGS"), 0);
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
    protected void onStart() {
        super.onStart();
        stopped = false;
        later.removeCallbacks(halt);
        if (!pages.isEmpty()) goOn(pages.values().iterator().next());
    }

    @Override
    protected void onStop() {
        super.onStop();
        stopped = true;
        later.removeCallbacks(halt);
        later.postDelayed(halt, 20000);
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
        tell(put(say("resume"), "still", still()));
        tellUsual();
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
        uncover();
        for (Fetch f : new ArrayList<>(taken.values())) f.fail("The page was closed");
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
