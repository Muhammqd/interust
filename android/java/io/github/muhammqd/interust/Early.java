package io.github.muhammqd.interust;

import android.webkit.WebView;

import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Method;

/**
 * Lets a script of ours run in every page, and in every page inside it, before the page's own scripts. Android has no
 * function for it; the web engine has one that is meant for Google's library androidx.webkit. That library speaks to
 * the engine in just this way, by these names, which the engine keeps for it. (The library itself would be larger than
 * all of Interust.)
 */
final class Early {
    private static final String THERE = "org.chromium.support_lib_boundary.";
    private static InvocationHandler engine;
    private static ClassLoader loader;
    private static boolean asked;

    /** What `remove` needs. Null: this phone's web engine is too old for it. */
    static InvocationHandler add(WebView w, String js) {
        try {
            if (!knows()) return null;
            InvocationHandler page = (InvocationHandler) call(engine, "WebViewProviderFactoryBoundaryInterface", "createWebView", new Class<?>[] {WebView.class}, w);
            return (InvocationHandler) call(page, "WebViewProviderBoundaryInterface", "addDocumentStartJavaScript", new Class<?>[] {String.class, String[].class}, js, new String[] {"*"});
        } catch (Throwable e) {
            return null;
        }
    }

    static void remove(InvocationHandler h) {
        try {
            if (h != null) call(h, "ScriptHandlerBoundaryInterface", "remove", new Class<?>[0]);
        } catch (Throwable e) {
            // then it goes with the page
        }
    }

    private static boolean knows() throws Throwable {
        if (asked) return engine != null;
        asked = true;
        if (android.os.Build.VERSION.SDK_INT >= 28) {
            loader = (ClassLoader) WebView.class.getMethod("getWebViewClassLoader").invoke(null);
        } else {
            Method m = WebView.class.getDeclaredMethod("getFactory");
            m.setAccessible(true);
            loader = m.invoke(null).getClass().getClassLoader();
        }
        InvocationHandler h = (InvocationHandler) Class.forName("org.chromium.support_lib_glue.SupportLibReflectionUtil", false, loader).getDeclaredMethod("createWebViewProviderFactory").invoke(null);
        for (String s : (String[]) call(h, "WebViewProviderFactoryBoundaryInterface", "getSupportedFeatures", new Class<?>[0])) {
            if (s.equals("DOCUMENT_START_SCRIPT:1")) engine = h;
        }
        return engine != null;
    }

    private static Object call(InvocationHandler h, String type, String name, Class<?>[] of, Object... with) throws Throwable {
        return h.invoke(null, Class.forName(THERE + type, false, loader).getMethod(name, of), with);
    }

    private Early() {}
}
