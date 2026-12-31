//! WebView2 features that wry does not expose: the native right-click menu, download
//! progress/pause/cancel, and muting. Everything runs on the UI thread.
//!
//! A menu is JSON: `[["Label", {command}], "-", ["Submenu", [ ...items ]]]`. A chosen command is
//! handed to the callback as text and handled like any toolbar command.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

/// What a download looks like right now.
#[derive(Debug, Clone, Default)]
pub struct DlInfo {
    pub id: u64,
    pub url: String,
    pub path: String,
    pub got: i64,
    /// 0 when the server does not say
    pub total: i64,
    /// downloading, paused, waiting (tries again by itself), done, failed or canceled
    pub state: &'static str,
    pub can_resume: bool,
    pub incog: bool,
    /// from the download helper, not WebView2
    pub engine: bool,
    pub note: String,
    /// its address no longer works
    pub new_link: bool,
}

/// A download that the helper may take over from WebView2.
#[derive(Debug, Clone, Default)]
pub struct Offer {
    pub op: u64,
    pub url: String,
    pub path: String,
    pub total: i64,
    pub mime: String,
    pub page: String,
    pub agent: String,
    pub cookies: Vec<crate::dlhelper::Cookie>,
}

/// What was right-clicked in a page.
#[derive(Default)]
pub struct Target {
    pub page: String,
    pub link: String,
    pub selection: String,
    pub image: String,
    pub editable: bool,
}

/// A free file name in the chosen folder: `a.pdf`, then `a (1).pdf`, ... None if the folder is
/// gone (e.g. an unplugged USB drive), so the download falls back to the Downloads folder.
/// Can the DevTools protocol be used? (Not where there is no WebView2.)
pub const CAN_LINE: bool = cfg!(windows);

pub fn free_place(dir: &Path, name: &str) -> Option<PathBuf> {
    target_path(dir, name)
}
fn target_path(dir: &Path, name: &str) -> Option<PathBuf> {
    if name.is_empty() || !dir.is_dir() {
        return None;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    };
    (0..1000)
        .map(|n| if n == 0 { name.to_string() } else { format!("{stem} ({n}){ext}") })
        .find(|f| !dir.join(f).exists() && !dir.join(format!("{f}.crdownload")).exists())
        .map(|f| dir.join(f))
}

fn short(s: &str, n: usize) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > n {
        format!("{}\u{2026}", one.chars().take(n).collect::<String>().trim_end())
    } else {
        one
    }
}

/// Our items for a page's right-click menu; WebView2's own items follow them.
pub fn page_items(t: &Target, incognito: bool) -> Vec<Value> {
    let web = |u: &str| u.starts_with("http://") || u.starts_with("https://");
    let mut v = Vec::new();
    if web(&t.link) {
        v.push(json!(["Open link in new tab", {"c": "open_tab", "url": t.link, "incog": incognito}]));
        if !incognito {
            v.push(json!(["Open link in incognito tab", {"c": "open_tab", "url": t.link, "incog": true}]));
            v.push(json!(["Bookmark link", {"c": "bookmark_url", "url": t.link}]));
        }
        v.push(json!("-"));
    }
    if web(&t.image) {
        v.push(json!(["Open image in new tab", {"c": "open_tab", "url": t.image, "incog": incognito}]));
        v.push(json!(["Search image with Google Lens", {"c": "lens", "url": t.image, "incog": incognito}]));
        v.push(json!("-"));
    }
    let sel: String = t.selection.trim().chars().take(1500).collect();
    if !sel.is_empty() {
        v.push(json!([format!("Search for \"{}\"", short(&sel, 28)), {"c": "search_text", "q": sel, "incog": incognito}]));
        v.push(json!(["Translate selection", {"c": "translate_text", "q": sel, "incog": incognito}]));
        v.push(json!("-"));
    }
    if v.is_empty() && !t.editable && web(&t.page) {
        v.push(json!(["Bookmark this page", {"c": "bookmark_url", "url": t.page}]));
        v.push(json!(["Add to home page", {"c": "home_add"}]));
        v.push(json!(["Translate this page", {"c": "translate"}]));
        if !incognito {
            v.push(json!(["Open in incognito tab", {"c": "open_tab", "url": t.page, "incog": true}]));
            v.push(json!("-"));
            v.push(json!(["Download links on this page\u{2026}", {"c": "grab", "what": "links"}]));
            v.push(json!(["Download pictures on this page\u{2026}", {"c": "grab", "what": "images"}]));
        }
        v.push(json!("-"));
    }
    v
}

/// A cookie that lives only as long as the engine, kept in memory while the engine rests.
#[derive(Clone)]
pub struct Kept {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    pub secure: bool,
    pub http_only: bool,
    pub site: i32,
}

#[cfg(windows)]
mod imp {
    use std::cell::{Cell, RefCell};
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use serde_json::Value;
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::{
        take_pwstr, BytesReceivedChangedEventHandler, ContainsFullScreenElementChangedEventHandler, ContextMenuRequestedEventHandler,
        CustomItemSelectedEventHandler, DownloadStartingEventHandler, GetCookiesCompletedHandler, NewWindowRequestedEventHandler, ProcessFailedEventHandler, SourceChangedEventHandler,
        StateChangedEventHandler, WebMessageReceivedEventHandler, WindowCloseRequestedEventHandler,
    };
    use windows::core::{Interface, Result, HSTRING, PWSTR};
    use windows::Win32::Foundation::BOOL;
    use windows::Win32::System::Com::IStream;
    use windows::Win32::System::WinRT::EventRegistrationToken;
    use wry::{WebView, WebViewExtWindows};

    use super::{page_items, target_path, DlInfo, Kept, Offer, Target};
    use crate::dlwatch::{follow, report};
    pub use crate::dlwatch::{control, give_up, offered};
    use crate::dlhelper::Cookie;
    use crate::sorting::Dirs;

    type Pick = Rc<dyn Fn(String)>;

    fn text(f: impl FnOnce(*mut PWSTR) -> Result<()>) -> String {
        let mut p = PWSTR::null();
        match f(&mut p) {
            Ok(()) if !p.is_null() => take_pwstr(p),
            _ => String::new(),
        }
    }
    fn flag(f: impl FnOnce(*mut BOOL) -> Result<()>) -> bool {
        let mut b = BOOL::default();
        f(&mut b).is_ok() && b.as_bool()
    }

    // ---- the page itself: messages, address, full screen

    /// Messages from the page with its address. In place of wry's ipc handler, which ends the whole
    /// program when the address is one that its parser does not take (blob:, file:, over 64 KB).
    pub fn on_message(wv: &WebView, f: impl Fn(&str, &str) + 'static) {
        let h = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            if let Some(a) = args {
                let mut p = PWSTR::null();
                // an error: not a text
                if unsafe { a.TryGetWebMessageAsString(&mut p) }.is_ok() && !p.is_null() {
                    f(&text(|p| unsafe { a.Source(p) }), &take_pwstr(p));
                }
            }
            Ok(())
        }));
        let _ = unsafe { wv.controller().CoreWebView2().and_then(|c| c.add_WebMessageReceived(&h, &mut EventRegistrationToken::default())) };
    }

    /// The address of the page that is really shown. (One that a page is only on its way to must
    /// not be shown as its own: the server may never answer.)
    pub fn on_source(wv: &WebView, f: impl Fn(String) + 'static) {
        let h = SourceChangedEventHandler::create(Box::new(move |core, _| {
            if let Some(c) = core {
                f(text(|p| unsafe { c.Source(p) }));
            }
            Ok(())
        }));
        let _ = unsafe { wv.controller().CoreWebView2().and_then(|c| c.add_SourceChanged(&h, &mut EventRegistrationToken::default())) };
    }

    // ---- windows that a page asks for

    /// A page asked for a new window and waits. A tab can take the place of that window (`join`): then the two
    /// pages know each other, as in any browser. Signing in with Google or Apple needs that: their window hands
    /// the result to the page that opened it. Dropped without a tab, no window opens.
    pub struct Ask {
        args: ICoreWebView2NewWindowRequestedEventArgs,
        hold: ICoreWebView2Deferral,
        from: ICoreWebView2,
    }
    thread_local! {
        static ASKS: RefCell<Vec<(u64, Ask)>> = const { RefCell::new(Vec::new()) };
        static ASKED: Cell<u64> = const { Cell::new(0) };
    }

    impl Ask {
        /// The new page must be made in the same environment as the one that asks.
        pub fn environment(&self) -> Option<ICoreWebView2Environment> {
            unsafe { self.from.cast::<ICoreWebView2_2>().and_then(|c| c.Environment()).ok() }
        }
        /// Did the page ask for a window of a certain size? No plain link does that.
        pub fn sized(&self) -> bool {
            unsafe { self.args.WindowFeatures() }.is_ok_and(|w| flag(|b| unsafe { w.HasSize(b) }))
        }
        /// `wv`, which has not been anywhere yet, becomes the window. The engine opens the address in it.
        pub fn join(&self, wv: &WebView) -> bool {
            unsafe { wv.controller().CoreWebView2().and_then(|c| self.args.SetNewWindow(&c)) }.is_ok()
        }
    }
    impl Drop for Ask {
        fn drop(&mut self) {
            unsafe {
                let _ = self.args.SetHandled(true);
                let _ = self.hold.Complete();
            }
        }
    }

    /// `f` hears of every window that the page asks for: its address, and the number for `ask` (0: there is
    /// none). `no`: this one will not open in any case, and the page need not wait.
    pub fn on_new_window(wv: &WebView, no: impl Fn(&str) -> bool + 'static, f: impl Fn(String, u64) + 'static) {
        let h = NewWindowRequestedEventHandler::create(Box::new(move |core, args| {
            let Some(args) = args else { return Ok(()) };
            // whatever goes wrong here: never a window of the engine's own
            unsafe { args.SetHandled(true)? };
            let url = text(|p| unsafe { args.Uri(p) });
            let mut n = 0;
            if let (false, Some(from)) = (no(&url), core) {
                if let Ok(hold) = unsafe { args.GetDeferral() } {
                    n = ASKED.get() + 1;
                    ASKED.set(n);
                    ASKS.with(|a| a.borrow_mut().push((n, Ask { args, hold, from })));
                }
            }
            f(url, n);
            Ok(())
        }));
        let _ = unsafe { wv.controller().CoreWebView2().and_then(|c| c.add_NewWindowRequested(&h, &mut EventRegistrationToken::default())) };
    }
    /// What waits under this number.
    pub fn ask(n: u64) -> Option<Ask> {
        ASKS.with(|a| {
            let mut a = a.borrow_mut();
            let i = a.iter().position(|x| x.0 == n)?;
            Some(a.swap_remove(i).1)
        })
    }

    /// The page called `window.close()`, and the engine finds that it may.
    pub fn on_close(wv: &WebView, f: impl Fn() + 'static) {
        let h = WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
            f();
            Ok(())
        }));
        let _ = unsafe { wv.controller().CoreWebView2().and_then(|c| c.add_WindowCloseRequested(&h, &mut EventRegistrationToken::default())) };
    }

    pub fn on_fullscreen(wv: &WebView, f: impl Fn(bool) + 'static) {
        let h = ContainsFullScreenElementChangedEventHandler::create(Box::new(move |core, _| {
            if let Some(c) = core {
                f(flag(|b| unsafe { c.ContainsFullScreenElement(b) }));
            }
            Ok(())
        }));
        let _ = unsafe {
            wv.controller().CoreWebView2().and_then(|c| c.add_ContainsFullScreenElementChanged(&h, &mut EventRegistrationToken::default()))
        };
    }

    /// A process of the engine ended by itself: which one and why, for the log.
    pub fn on_failed(wv: &WebView, f: impl Fn(String) + 'static) {
        let h = ProcessFailedEventHandler::create(Box::new(move |_, args| {
            if let Some(a) = args {
                let (mut kind, mut why, mut code) = (COREWEBVIEW2_PROCESS_FAILED_KIND::default(), COREWEBVIEW2_PROCESS_FAILED_REASON::default(), 0i32);
                let mut what = String::new();
                unsafe {
                    let _ = a.ProcessFailedKind(&mut kind);
                    if let Ok(b) = a.cast::<ICoreWebView2ProcessFailedEventArgs2>() {
                        let _ = b.Reason(&mut why);
                        let _ = b.ExitCode(&mut code);
                        what = text(|p| b.ProcessDescription(p));
                    }
                }
                let name = match kind {
                    COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED => "graphics process",
                    COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => "web engine",
                    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => "page process",
                    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE => "page process, no answer",
                    _ => "other process",
                };
                f(format!("{name} {what} kind {} reason {} code {code:#x}", kind.0, why.0));
            }
            Ok(())
        }));
        let _ = unsafe { wv.controller().CoreWebView2().and_then(|c| c.add_ProcessFailed(&h, &mut EventRegistrationToken::default())) };
    }

    /// Back, forward and reload by the engine itself: a page can replace `history.back`.
    pub fn go(wv: &WebView, to: &str) {
        let _ = unsafe {
            wv.controller().CoreWebView2().and_then(|c| match to {
                "back" => c.GoBack(),
                "forward" => c.GoForward(),
                _ => c.Reload(),
            })
        };
    }

    pub fn can_back(wv: &WebView) -> bool {
        flag(|b| unsafe { wv.controller().CoreWebView2().and_then(|c| c.CanGoBack(b)) })
    }
    pub fn title(wv: &WebView) -> String {
        text(|p| unsafe { wv.controller().CoreWebView2().and_then(|c| c.DocumentTitle(p)) })
    }

    // ---- right-click menu

    fn build(env: &ICoreWebView2Environment9, items: &[Value], to: &ICoreWebView2ContextMenuItemCollection, pick: &Pick) -> Result<()> {
        for (i, it) in items.iter().enumerate() {
            let label = it[0].as_str().unwrap_or("").replace('&', "&&");
            let kind = if it.is_string() {
                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR
            } else if it[1].is_array() {
                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU
            } else {
                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND
            };
            unsafe {
                let m = env.CreateContextMenuItem(&HSTRING::from(label), None::<&IStream>, kind)?;
                if let Some(sub) = it[1].as_array() {
                    build(env, sub, &m.Children()?, pick)?;
                } else if !it.is_string() {
                    let (pick, cmd) = (pick.clone(), it[1].to_string());
                    m.add_CustomItemSelected(
                        &CustomItemSelectedEventHandler::create(Box::new(move |_, _| {
                            pick(cmd.clone());
                            Ok(())
                        })),
                        &mut EventRegistrationToken::default(),
                    )?;
                }
                to.InsertValueAtIndex(i as u32, &m)?;
            }
        }
        Ok(())
    }

    fn on_menu(
        wv: &WebView,
        f: impl Fn(&ICoreWebView2Environment9, &ICoreWebView2ContextMenuRequestedEventArgs) -> Result<()> + 'static,
    ) -> Result<()> {
        unsafe {
            let core = wv.controller().CoreWebView2()?;
            let env: ICoreWebView2Environment9 = core.cast::<ICoreWebView2_2>()?.Environment()?.cast()?;
            core.cast::<ICoreWebView2_11>()?.add_ContextMenuRequested(
                &ContextMenuRequestedEventHandler::create(Box::new(move |_, args| match args {
                    Some(a) => f(&env, &a),
                    None => Ok(()),
                })),
                &mut EventRegistrationToken::default(),
            )
        }
    }

    pub fn page_menu(wv: &WebView, incognito: bool, pick: impl Fn(String) + 'static) {
        let pick: Pick = Rc::new(pick);
        let _ = on_menu(wv, move |env, args| unsafe {
            let (t, list) = (args.ContextMenuTarget()?, args.MenuItems()?);
            let mut kind = COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND::default();
            t.Kind(&mut kind)?;
            let target = Target {
                page: text(|p| t.PageUri(p)),
                link: if flag(|b| t.HasLinkUri(b)) { text(|p| t.LinkUri(p)) } else { String::new() },
                selection: if flag(|b| t.HasSelection(b)) { text(|p| t.SelectionText(p)) } else { String::new() },
                image: if kind == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_IMAGE { text(|p| t.SourceUri(p)) } else { String::new() },
                editable: flag(|b| t.IsEditable(b)),
            };
            // ours says "new tab" and works the same
            let mut n = 0;
            list.Count(&mut n)?;
            for i in (0..n).rev() {
                let item = list.GetValueAtIndex(i)?;
                if text(|p| item.Name(p)) == "openLinkInNewWindow" {
                    list.RemoveValueAtIndex(i)?;
                }
            }
            build(env, &page_items(&target, incognito), &list, &pick)
        });
    }

    pub fn set_muted(wv: &WebView, on: bool) {
        let _ = unsafe { wv.controller().CoreWebView2().and_then(|c| c.cast::<ICoreWebView2_8>()).and_then(|c| c.SetIsMuted(on)) };
    }

    /// Low while nobody looks at the page: the engine drops caches and memory it can do without.
    /// Scripts, sound and downloads go on.
    pub fn set_low(wv: &WebView, on: bool) {
        let level = if on { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
        let _ = unsafe { wv.controller().CoreWebView2().and_then(|c| c.cast::<ICoreWebView2_19>()).and_then(|c| c.SetMemoryUsageTargetLevel(level)) };
    }

    /// Ends the page now; the view itself is dropped soon after.
    pub fn close(wv: &WebView) {
        let _ = unsafe { wv.controller().Close() };
    }

    // ---- downloads

    thread_local! {
        static DIRS: RefCell<Dirs> = RefCell::default();
        /// Smallest file offered to the helper; 0 = none.
        static FAST_MIN: Cell<i64> = const { Cell::new(0) };
        static NEXT: Cell<u64> = const { Cell::new(1) };
    }

    pub fn set_download_dirs(dirs: Dirs) {
        DIRS.with(|d| *d.borrow_mut() = dirs);
    }
    /// The normal Downloads folder.
    pub fn default_dir(wv: &WebView) -> PathBuf {
        let p = text(|p| unsafe {
            wv.controller().CoreWebView2()?.cast::<ICoreWebView2_13>()?.Profile()?.DefaultDownloadFolderPath(p)
        });
        if !p.is_empty() {
            return p.into();
        }
        PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("Downloads")
    }
    pub fn new_id() -> u64 {
        NEXT.with(|n| n.replace(n.get() + 1))
    }

    pub fn set_fast_min(bytes: i64) {
        FAST_MIN.with(|m| m.set(bytes));
    }
    /// Numbers for new downloads start here (after those kept from the last run).
    pub fn first_id(id: u64) {
        NEXT.with(|n| n.set(id.max(1)));
    }

    fn agent_of(core: &ICoreWebView2) -> String {
        match unsafe { core.Settings().and_then(|s| s.cast::<ICoreWebView2Settings2>()) } {
            Ok(s) => text(|p| unsafe { s.UserAgent(p) }),
            Err(_) => String::new(),
        }
    }

    /// The browser's cookies for `url`, sign-ins included. `done` always runs.
    fn cookies_of(core: &ICoreWebView2, url: &str, done: impl FnOnce(Vec<Cookie>) + 'static) {
        let done = Rc::new(Cell::new(Some(done)));
        let d = done.clone();
        let h = GetCookiesCompletedHandler::create(Box::new(move |_, list| {
            let mut out = Vec::new();
            let mut n = 0;
            if let Some(l) = list {
                unsafe {
                    let _ = l.Count(&mut n);
                    for c in (0..n).filter_map(|i| l.GetValueAtIndex(i).ok()) {
                        let mut e = 0f64;
                        let _ = c.Expires(&mut e);
                        out.push(Cookie {
                            name: text(|p| c.Name(p)),
                            value: text(|p| c.Value(p)),
                            domain: text(|p| c.Domain(p)),
                            path: text(|p| c.Path(p)),
                            secure: flag(|b| c.IsSecure(b)),
                            expires: (!flag(|b| c.IsSession(b))).then_some(e),
                        });
                    }
                }
            }
            if let Some(f) = d.take() {
                f(out);
            }
            Ok(())
        }));
        let r = unsafe {
            core.cast::<ICoreWebView2_2>()
                .and_then(|c| c.CookieManager())
                .and_then(|m| m.GetCookies(&HSTRING::from(url), &h))
        };
        if let (Err(_), Some(f)) = (r, done.take()) {
            f(Vec::new());
        }
    }

    /// The cookies that end with the engine (most are kept on the disk by itself), of all websites.
    pub fn session_cookies(wv: &WebView, done: impl FnOnce(Vec<Kept>) + 'static) {
        let done = Cell::new(Some(done));
        let h = GetCookiesCompletedHandler::create(Box::new(move |_, list| {
            let mut out = Vec::new();
            if let Some(l) = list {
                let mut n = 0;
                unsafe {
                    let _ = l.Count(&mut n);
                    for c in (0..n).filter_map(|i| l.GetValueAtIndex(i).ok()).filter(|c| flag(|b| c.IsSession(b))) {
                        let mut site = COREWEBVIEW2_COOKIE_SAME_SITE_KIND_LAX;
                        let _ = c.SameSite(&mut site);
                        out.push(Kept { name: text(|p| c.Name(p)), value: text(|p| c.Value(p)), domain: text(|p| c.Domain(p)), path: text(|p| c.Path(p)), secure: flag(|b| c.IsSecure(b)), http_only: flag(|b| c.IsHttpOnly(b)), site: site.0 });
                    }
                }
            }
            if let Some(f) = done.take() {
                f(out);
            }
            Ok(())
        }));
        let _ = unsafe {
            wv.controller().CoreWebView2().and_then(|c| c.cast::<ICoreWebView2_2>()).and_then(|c| c.CookieManager()).and_then(|m| m.GetCookies(&HSTRING::new(), &h))
        };
    }

    /// Gives them to an engine that has just begun, before its first website.
    pub fn give_cookies(wv: &WebView, all: &[Kept]) {
        let Ok(m) = (unsafe { wv.controller().CoreWebView2().and_then(|c| c.cast::<ICoreWebView2_2>()).and_then(|c| c.CookieManager()) }) else { return };
        for k in all {
            let _: Result<()> = (|| unsafe {
                let c = m.CreateCookie(&HSTRING::from(&k.name), &HSTRING::from(&k.value), &HSTRING::from(&k.domain), &HSTRING::from(&k.path))?;
                c.SetIsSecure(k.secure)?;
                c.SetIsHttpOnly(k.http_only)?;
                c.SetSameSite(COREWEBVIEW2_COOKIE_SAME_SITE_KIND(k.site))?;
                m.AddOrUpdateCookie(&c)
            })();
        }
    }

    /// Cookies and user agent for going on with a download.
    pub fn identity(wv: &WebView, url: &str, done: impl FnOnce(Vec<Cookie>, String) + 'static) {
        match unsafe { wv.controller().CoreWebView2() } {
            Ok(core) => {
                let agent = agent_of(&core);
                cookies_of(&core, url, move |c| done(c, agent));
            }
            Err(_) => done(Vec::new(), String::new()),
        }
    }

    // ---- the DevTools protocol, for one page

    #[derive(Clone)]
    pub struct Line(ICoreWebView2);
    pub fn line(wv: &WebView) -> Option<Line> {
        unsafe { wv.controller().CoreWebView2() }.ok().map(Line)
    }
    impl Line {
        /// `done` gets the answer, or None when it did not work. It does not run if the page is closed before.
        pub fn call(&self, method: &str, with: &str, done: impl FnOnce(Option<&str>) + 'static) {
            let done = Rc::new(Cell::new(Some(done)));
            let d = done.clone();
            let h = webview2_com::CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |r, s| {
                if let Some(f) = d.take() {
                    f(r.is_ok().then_some(s.as_str()));
                }
                Ok(())
            }));
            if unsafe { self.0.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(with), &h) }.is_err() {
                if let Some(f) = done.take() {
                    f(None);
                }
            }
        }
        /// (`f` gets the page anew each time: if it kept it, neither would ever be freed)
        pub fn on(&self, event: &str, f: impl Fn(&Line, &str) + 'static) {
            let h = webview2_com::DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |page, args| {
                if let (Some(p), Some(a)) = (page, args) {
                    f(&Line(p), &text(|p| unsafe { a.ParameterObjectAsJson(p) }));
                }
                Ok(())
            }));
            let _ = unsafe { self.0.GetDevToolsProtocolEventReceiver(&HSTRING::from(event)).and_then(|r| r.add_DevToolsProtocolEventReceived(&h, &mut EventRegistrationToken::default())) };
        }
        pub fn go(&self, url: &str) {
            let _ = unsafe { self.0.Navigate(&HSTRING::from(url)) };
        }
        pub fn source(&self) -> String {
            text(|p| unsafe { self.0.Source(p) })
        }
        pub fn agent(&self) -> String {
            agent_of(&self.0)
        }
        pub fn cookies(&self, url: &str, done: impl FnOnce(Vec<Cookie>) + 'static) {
            cookies_of(&self.0, url, done);
        }
        fn downloads(&self) -> PathBuf {
            let p = text(|p| unsafe { self.0.cast::<ICoreWebView2_13>()?.Profile()?.DefaultDownloadFolderPath(p) });
            if p.is_empty() { PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("Downloads") } else { p.into() }
        }
    }
    /// Where a new file is to be.
    pub fn place_for(line: &Line, name: &str, mime: &str) -> Option<PathBuf> {
        let normal = line.downloads();
        let dir = DIRS.with(|d| d.borrow().folder(name, mime, &normal));
        target_path(&dir, name).or_else(|| target_path(&normal, name))
    }

    pub fn watch_downloads(
        wv: &WebView,
        incog: bool,
        tell: impl Fn(DlInfo) + 'static,
        offer: impl Fn(Offer) + 'static,
    ) {
        let tell: Rc<dyn Fn(DlInfo)> = Rc::new(tell);
        let offer = Rc::new(offer);
        let start = DownloadStartingEventHandler::create(Box::new(move |core, args| {
            let Some(args) = args else { return Ok(()) };
            let id = new_id();
            unsafe {
                let op = args.DownloadOperation()?;
                args.SetHandled(true)?; // no WebView2 pop-up, the browser shows its own bar
                let suggested = PathBuf::from(text(|p| args.ResultFilePath(p)));
                if let (Some(name), Some(normal)) = (suggested.file_name(), suggested.parent()) {
                    let name = name.to_string_lossy();
                    let dir = DIRS.with(|d| d.borrow().folder(&name, &text(|p| op.MimeType(p)), normal));
                    if dir != normal {
                        if let Some(p) = target_path(&dir, &name) {
                            args.SetResultFilePath(&HSTRING::from(p.as_os_str()))?;
                        }
                    }
                }
                follow(id, &op, &PathBuf::from(text(|p| args.ResultFilePath(p))), incog, tell.clone());
                let last = Cell::new(Instant::now());
                op.add_BytesReceivedChanged(
                    &BytesReceivedChangedEventHandler::create(Box::new(move |_, _| {
                        if last.get().elapsed() > Duration::from_millis(250) {
                            last.set(Instant::now());
                            report(id);
                        }
                        Ok(())
                    })),
                    &mut EventRegistrationToken::default(),
                )?;
                op.add_StateChanged(
                    &StateChangedEventHandler::create(Box::new(move |_, _| {
                        report(id);
                        Ok(())
                    })),
                    &mut EventRegistrationToken::default(),
                )?;
            }
            report(id);
            // Big files with a plain address go to the helper. WebView2 goes on until it has proved
            // that it can fetch the file, so nothing is lost when it cannot.
            let min = FAST_MIN.with(Cell::get);
            let (mut total, mut mime, mut url) = (0i64, String::new(), String::new());
            if let Ok(op) = unsafe { args.DownloadOperation() } {
                let _ = unsafe { op.TotalBytesToReceive(&mut total) };
                mime = text(|p| unsafe { op.MimeType(p) });
                url = text(|p| unsafe { op.Uri(p) });
            }
            let web = url.starts_with("https://") || url.starts_with("http://");
            if let (Some(core), true) = (core, web && !incog && min > 0 && total >= min) {
                let mut o = Offer {
                    op: id,
                    path: text(|p| unsafe { args.ResultFilePath(p) }),
                    total,
                    mime,
                    page: text(|p| unsafe { core.Source(p) }),
                    agent: agent_of(&core),
                    url: url.clone(),
                    cookies: Vec::new(),
                };
                let offer = offer.clone();
                cookies_of(&core, &url, move |c| {
                    o.cookies = c;
                    offer(o);
                });
            }
            Ok(())
        }));
        let _ = unsafe {
            wv.controller()
                .CoreWebView2()
                .and_then(|c| c.cast::<ICoreWebView2_4>())
                .and_then(|c| c.add_DownloadStarting(&start, &mut EventRegistrationToken::default()))
        };
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{DlInfo, Kept, Offer};
    use crate::dlhelper::Cookie;
    use crate::sorting::Dirs;
    use serde_json::Value;
    use std::sync::{Arc, Mutex};
    use wry::WebView;
    pub fn on_message(_: &WebView, _: impl Fn(&str, &str) + 'static) {}
    pub fn on_source(_: &WebView, _: impl Fn(String) + 'static) {}
    pub struct Ask;
    impl Ask {
        pub fn sized(&self) -> bool {
            false
        }
        pub fn join(&self, _: &WebView) -> bool {
            false
        }
    }
    pub fn on_new_window(_: &WebView, _: impl Fn(&str) -> bool + 'static, _: impl Fn(String, u64) + 'static) {}
    pub fn ask(_: u64) -> Option<Ask> {
        None
    }
    pub fn on_close(_: &WebView, _: impl Fn() + 'static) {}
    pub fn on_fullscreen(_: &WebView, _: impl Fn(bool) + 'static) {}
    pub fn go(_: &WebView, _: &str) {}
    pub fn can_back(_: &WebView) -> bool {
        false
    }
    pub fn title(_: &WebView) -> String {
        String::new()
    }
    pub fn on_failed(_: &WebView, _: impl Fn(String) + 'static) {}
    pub fn page_menu(_: &WebView, _: bool, _: impl Fn(String) + 'static) {}
    pub fn set_muted(_: &WebView, _: bool) {}
    pub fn set_low(_: &WebView, _: bool) {}
    pub fn close(_: &WebView) {}
    pub fn session_cookies(_: &WebView, done: impl FnOnce(Vec<Kept>) + 'static) {
        done(Vec::new());
    }
    pub fn give_cookies(_: &WebView, _: &[Kept]) {}
    pub fn watch_downloads(_: &WebView, _: bool, _: impl Fn(DlInfo) + 'static, _: impl Fn(Offer) + 'static) {}
    pub fn set_fast_min(_: i64) {}
    #[derive(Clone)]
    pub struct Line;
    pub fn line(_: &WebView) -> Option<Line> {
        None
    }
    impl Line {
        pub fn call(&self, _: &str, _: &str, _: impl FnOnce(Option<&str>) + 'static) {}
        pub fn on(&self, _: &str, _: impl Fn(&Line, &str) + 'static) {}
        pub fn go(&self, _: &str) {}
        pub fn source(&self) -> String {
            String::new()
        }
        pub fn agent(&self) -> String {
            String::new()
        }
        pub fn cookies(&self, _: &str, _: impl FnOnce(Vec<super::Cookie>) + 'static) {}
    }
    pub fn place_for(_: &Line, _: &str, _: &str) -> Option<std::path::PathBuf> {
        None
    }
    pub fn first_id(_: u64) {}
    pub fn give_up(_: u64, _: &str) -> bool {
        false
    }
    pub fn offered(_: u64, _: bool) {}
    pub fn identity(_: &WebView, _: &str, done: impl FnOnce(Vec<Cookie>, String) + 'static) {
        done(Vec::new(), String::new());
    }
    pub fn control(_: u64, _: &str) {}
    pub fn set_download_dirs(_: Dirs) {}
    pub fn default_dir(_: &WebView) -> std::path::PathBuf {
        std::path::PathBuf::new()
    }
    pub fn new_id() -> u64 {
        0
    }
}

pub use imp::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_free_names() {
        let d = std::env::temp_dir().join(format!("rb-dl-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = |n: &str| target_path(&d, n).map(|p| p.file_name().unwrap().to_string_lossy().to_string());
        assert_eq!(f("وانە.pdf").unwrap(), "وانە.pdf");
        std::fs::write(d.join("a.pdf"), "").unwrap();
        std::fs::write(d.join("a (1).pdf.crdownload"), "").unwrap();
        std::fs::write(d.join("noext"), "").unwrap();
        assert_eq!((f("a.pdf").unwrap().as_str(), f("noext").unwrap().as_str()), ("a (2).pdf", "noext (1)"));
        std::fs::remove_dir_all(&d).unwrap();
        assert_eq!(f("a.pdf"), None);
    }

    fn labels(t: Target, incog: bool) -> String {
        page_items(&t, incog).iter().map(|v| v[0].as_str().unwrap_or("-").to_string()).collect::<Vec<_>>().join("|")
    }

    #[test]
    fn items_fit_the_target() {
        let page = || Target { page: "https://a.com/".into(), ..Default::default() };
        assert_eq!(labels(page(), false), "Bookmark this page|Add to home page|Translate this page|Open in incognito tab|-|Download links on this page\u{2026}|Download pictures on this page\u{2026}|-");
        assert_eq!(labels(Target { editable: true, ..page() }, false), "");
        assert_eq!(labels(Target { link: "javascript:x".into(), page: "about:blank".into(), ..Default::default() }, false), "");
        assert_eq!(labels(Target { link: "https://b.com".into(), ..page() }, true), "Open link in new tab|-");
        assert_eq!(
            labels(Target { selection: "a  long\nselected text that goes on and on".into(), ..page() }, false),
            "Search for \"a long selected text that go\u{2026}\"|Translate selection|-"
        );
    }
}
