//! Thin wrapper over WebView2's browser-extension API. All calls are asynchronous and
//! must be made on the UI thread; `done` runs on that thread too.

#[cfg(windows)]
mod imp {
    use std::path::Path;

    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2BrowserExtension, ICoreWebView2Profile7, ICoreWebView2_13,
    };
    use webview2_com::{
        take_pwstr, BrowserExtensionEnableCompletedHandler, BrowserExtensionRemoveCompletedHandler,
        ProfileAddBrowserExtensionCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler,
    };
    use windows::core::{Interface, HSTRING, PWSTR};
    use windows::Win32::Foundation::BOOL;
    use wry::{WebView, WebViewExtWindows};

    type Done = Box<dyn FnOnce(Result<(), String>)>;

    fn profile(wv: &WebView) -> windows::core::Result<ICoreWebView2Profile7> {
        unsafe { wv.controller().CoreWebView2()?.cast::<ICoreWebView2_13>()?.Profile()?.cast() }
    }

    fn text(e: windows::core::Error) -> String {
        format!("{e}")
    }

    pub fn add(wv: &WebView, dir: &Path, done: impl FnOnce(Result<(), String>) + 'static) {
        // Shared so that `done` still runs if the call fails before the handler does.
        let done = std::rc::Rc::new(std::cell::Cell::new(Some(Box::new(done) as Done)));
        let d = done.clone();
        let r = profile(wv).and_then(|p| unsafe {
            let h = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |res, _| {
                if let Some(f) = d.take() {
                    f(res.map_err(text));
                }
                Ok(())
            }));
            p.AddBrowserExtension(&HSTRING::from(dir.as_os_str()), &h)
        });
        if let (Err(e), Some(f)) = (r, done.take()) {
            f(Err(text(e)));
        }
    }

    fn id_of(x: &ICoreWebView2BrowserExtension) -> String {
        let mut p = PWSTR::null();
        match unsafe { x.Id(&mut p) } {
            Ok(()) => take_pwstr(p),
            Err(_) => String::new(),
        }
    }

    fn each(wv: &WebView, done: impl FnOnce(Vec<ICoreWebView2BrowserExtension>) + 'static) {
        let Ok(p) = profile(wv) else { return };
        let h = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |_, list| {
            let mut out = Vec::new();
            if let Some(list) = list {
                let mut n = 0u32;
                unsafe {
                    list.Count(&mut n)?;
                    for i in 0..n {
                        out.push(list.GetValueAtIndex(i)?);
                    }
                }
            }
            done(out);
            Ok(())
        }));
        let _ = unsafe { p.GetBrowserExtensions(&h) };
    }

    /// (id, enabled) for every extension in the profile.
    pub fn list(wv: &WebView, done: impl FnOnce(Vec<(String, bool)>) + 'static) {
        each(wv, move |all| {
            done(all
                .iter()
                .map(|x| {
                    let mut on = BOOL::default();
                    let _ = unsafe { x.IsEnabled(&mut on) };
                    (id_of(x), on.as_bool())
                })
                .collect())
        });
    }

    /// `done(false)`: the profile does not know this extension.
    pub fn set_enabled(wv: &WebView, id: String, on: bool, done: impl FnOnce(bool) + 'static) {
        each(wv, move |all| match all.iter().find(|x| id_of(x) == id) {
            Some(x) => {
                let h = BrowserExtensionEnableCompletedHandler::create(Box::new(move |_| {
                    done(true);
                    Ok(())
                }));
                let _ = unsafe { x.Enable(on, &h) };
            }
            None => done(false),
        });
    }

    pub fn remove(wv: &WebView, id: String, done: impl FnOnce() + 'static) {
        each(wv, move |all| match all.iter().find(|x| id_of(x) == id) {
            Some(x) => {
                let h = BrowserExtensionRemoveCompletedHandler::create(Box::new(move |_| {
                    done();
                    Ok(())
                }));
                let _ = unsafe { x.Remove(&h) };
            }
            None => done(),
        });
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::Path;
    use wry::WebView;

    pub fn add(_: &WebView, _: &Path, done: impl FnOnce(Result<(), String>) + 'static) {
        done(Err("Chrome extensions need Windows (WebView2).".into()));
    }
    pub fn list(_: &WebView, done: impl FnOnce(Vec<(String, bool)>) + 'static) {
        done(Vec::new());
    }
    pub fn set_enabled(_: &WebView, _: String, _: bool, done: impl FnOnce(bool) + 'static) {
        done(true);
    }
    pub fn remove(_: &WebView, _: String, done: impl FnOnce() + 'static) {
        done();
    }
}

pub use imp::*;
