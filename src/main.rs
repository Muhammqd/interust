// No black console window behind the browser. `cargo run` without --release still has one, for messages.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bridge;
mod chrome_ext;
mod dlhelper;
mod engine;
mod frame;
mod front;
mod homepage;
mod lists;
mod popups;
mod sorting;
mod stats;
mod system;
mod translate;
mod tray;
mod update;
mod webstore;
mod wvext;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use tao::{
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::{Fullscreen, Icon, Window, WindowBuilder},
};
use wry::{
    dpi::{LogicalPosition, LogicalSize},
    PageLoadEvent, Rect, WebView, WebViewBuilder,
};

const SIDEBAR_W: f64 = 0.0;
const TOP_H: f64 = 90.0;
const PAD: f64 = 0.0;
/// the note above a page that has just gone full screen
const FS_NOTE_H: f64 = 38.0;
const STRIP_H: f64 = 14.0;
/// Height of the three-dots menu row; ui.html uses the same number.
const MENU_H: f64 = 46.0;
/// Height of the download bar at the bottom; ui.html uses the same number.
const SHELF_H: f64 = 60.0;

const UI_HTML: &str = include_str!("../assets/ui.html");
const START_HTML: &str = include_str!("../assets/start.html");
const PAGE_JS: &str = include_str!("../assets/page.js");
const ICON_RGBA: &[u8] = include_bytes!("../assets/icon64.rgba");

const ENGINES: [(&str, &str); 4] = [
    ("DuckDuckGo", "https://duckduckgo.com/?q="),
    ("Google", "https://www.google.com/search?q="),
    ("Bing", "https://www.bing.com/search?q="),
    ("Brave Search", "https://search.brave.com/search?q="),
];
const LANGS: [&str; 16] = [
    "en", "ar", "ckb", "ku", "fa", "tr", "fr", "es", "de", "ru", "hi", "pt", "it", "ja", "ko", "zh-CN",
];
const GROUP_COLORS: [&str; 8] = [
    "#8ab4f8", "#f28b82", "#fdd663", "#81c995", "#c58af9", "#78d9ec", "#ff8bcb", "#fcad70",
];

// ============================================================ settings & data

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct Theme {
    bg: String,
    text: String,
    accent: String,
}
impl Default for Theme {
    fn default() -> Self {
        Theme { bg: "#202124".into(), text: "#e8eaed".into(), accent: "#8ab4f8".into() }
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct Settings {
    engine: usize,
    // performance
    gpu: bool,
    calm_gpu: bool,
    low_memory: bool,
    heap_mb: u32,
    ram_limit_mb: u32,
    auto_cleanup: bool,
    discard_minutes: u32,
    cpu_limit: u32,
    video_quality: u32,
    hard_limit: bool,
    // shields
    shields: bool,
    block_ads: bool,
    block_trackers: bool,
    block_scripts: u8,
    block_fingerprint: bool,
    cookies: u8,
    clear_cookies_on_exit: bool,
    block_popups: bool,
    auto_update: bool,
    /// Microsoft SmartScreen: warnings about fake and harmful sites and downloads
    safe_sites: bool,
    /// the picture itself is in wallpaper.txt
    wallpaper: bool,
    wall_dim: u8,
    /// what is in wallpaper.bin (video/mp4, ...); empty: the wallpaper does not move
    wall_move: String,
    wall_play: bool,
    /// at most so many lines, and pictures a second; 0: as it is
    wall_q: u16,
    wall_fps: u8,
    /// for which "q-fps" wallpaper.small was made; with "!" in front: that one is not needed
    wall_made: String,
    /// sites that may open popups
    popup_sites: Vec<String>,
    shield_off_hosts: Vec<String>,
    // translation
    translate: u8,
    translate_to: String,
    /// the user's own Microsoft Translator key; never given to web pages
    ms_key: String,
    ms_region: String,
    /// closing the window: 0 ends Interust, 1 too but the tabs come back at the next start,
    /// 2 keeps it running next to the clock
    on_close: u8,
    /// the user was told where it went
    tray_told: bool,
    /// the first-start setup was finished or skipped
    setup_done: bool,
    // look
    theme: Theme,
    clear_pending: bool,
    ext_off: Vec<String>,
    ext_seeded: bool,
    /// where downloads are saved; empty = the normal Downloads folder
    dl_dir: String,
    /// fetch big files in several parts at once, through the download helper
    dl_fast: bool,
    dl_conns: u32,
    /// for all fast downloads together, KB/s; 0 = none
    dl_limit_kb: u32,
    /// a folder for each type of file, and the ones the user chose
    dl_sort: bool,
    dl_dirs: HashMap<String, String>,
    /// fast downloads at the same time; 0 = any number
    dl_max: u32,
    /// "download later" runs in these hours (minutes of the day)
    dl_sched: bool,
    dl_from: u32,
    dl_to: u32,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            engine: 0,
            gpu: true,
            calm_gpu: true,
            low_memory: false,
            heap_mb: 0,
            ram_limit_mb: 0,
            auto_cleanup: true,
            discard_minutes: 0,
            cpu_limit: 100,
            video_quality: 0,
            hard_limit: false,
            shields: true,
            block_ads: true,
            block_trackers: true,
            block_scripts: 0,
            block_fingerprint: true,
            cookies: 0,
            clear_cookies_on_exit: false,
            block_popups: true,
            auto_update: true,
            safe_sites: true,
            wallpaper: false,
            wall_dim: 30,
            wall_move: String::new(),
            wall_play: true,
            wall_q: 0,
            wall_fps: 0,
            wall_made: String::new(),
            popup_sites: Vec::new(),
            shield_off_hosts: Vec::new(),
            translate: 1,
            translate_to: "en".into(),
            ms_key: String::new(),
            ms_region: String::new(),
            on_close: 0,
            tray_told: false,
            setup_done: false,
            theme: Theme::default(),
            clear_pending: false,
            ext_off: Vec::new(),
            ext_seeded: false,
            dl_dir: String::new(),
            dl_fast: true,
            dl_conns: 8,
            dl_limit_kb: 0,
            dl_sort: false,
            dl_dirs: HashMap::new(),
            dl_max: 4,
            dl_sched: true,
            dl_from: 60,
            dl_to: 420,
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
struct HistoryItem {
    url: String,
    title: String,
    time: u64,
}
#[derive(Serialize, Deserialize, Clone)]
struct Bookmark {
    url: String,
    title: String,
}
#[derive(Serialize, Clone)]
struct Download {
    id: u64,
    name: String,
    url: String,
    path: String,
    /// see wvext::DlInfo
    state: String,
    time: u64,
    got: i64,
    total: i64,
    /// bytes per second
    speed: f64,
    can_resume: bool,
    incog: bool,
    /// run by the download helper
    engine: bool,
    note: String,
    new_link: bool,
    /// the web page it was started from
    page: String,
    /// bytes per second; 0 = none
    limit: u64,
    /// only in the hours set for it, or when the user says so
    later: bool,
    /// a link not started yet: `path` is only the folder
    fresh: bool,
    /// bytes and seconds measured in this run, for the statistics
    #[serde(skip)]
    moved: u64,
    #[serde(skip)]
    secs: f64,
    #[serde(skip)]
    sample: (Instant, i64),
}

/// Moves a film whose pieces have all come in to its place, if it is what the page says it is.
fn take_film(part: &Path, to: &Path, kind: &str, size: u64) -> bool {
    let mut head = [0u8; 16];
    let whole = size > 0 && size <= homepage::MOVE_MAX && fs::metadata(part).is_ok_and(|m| m.len() == size);
    let right = whole && fs::File::open(part).and_then(|mut f| f.read_exact(&mut head)).is_ok() && homepage::is_moving(kind, &head);
    let ok = right && fs::rename(part, to).is_ok();
    if !ok {
        let _ = fs::remove_file(part);
    }
    ok
}

fn data_dir() -> PathBuf {
    let base = std::env::var("APPDATA")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_else(|_| ".".into());
    let (new, old) = (PathBuf::from(&base).join("Interust"), PathBuf::from(&base).join("rust-browser"));
    // The browser used to be called Rust Browser: keep its settings, history and extensions.
    if !new.exists() && old.exists() && fs::rename(&old, &new).is_err() {
        return old;
    }
    let _ = fs::create_dir_all(&new);
    new
}

/// Cookies and sign-ins live in one fixed folder. By default WebView2 puts them next to the .exe,
/// so every new copy of the project started signed out.
fn use_fixed_profile() {
    let base = std::env::var("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|_| data_dir());
    let dir = base.join("Interust").join("WebView2");
    if !dir.exists() {
        let _ = fs::create_dir_all(dir.with_file_name(""));
        if let Some(exe_dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)) {
            // same project folder as before the rename: carry the sign-ins over
            let _ = fs::rename(exe_dir.join("rust-browser.exe.WebView2"), &dir);
        }
    }
    std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", &dir);
}
fn load_json<T: DeserializeOwned + Default>(name: &str) -> T {
    fs::read_to_string(data_dir().join(name))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}
fn save_json<T: Serialize>(name: &str, v: &T) {
    if let Ok(s) = serde_json::to_string(v) {
        let _ = fs::write(data_dir().join(name), s);
    }
}
fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

// ============================================================ chromium flags

static ARGS: OnceLock<String> = OnceLock::new();

fn push_rules(rules: &mut Vec<String>, list: &[&str]) {
    for d in list {
        if lists::NO_DNS_BLOCK.contains(d) {
            continue;
        }
        rules.push(format!("MAP {d} ~NOTFOUND"));
        rules.push(format!("MAP *.{d} ~NOTFOUND"));
    }
}

/// Command-line flags for the WebView2 engine. Every webview must use the same string,
/// and a change needs a restart.
fn build_args(s: &Settings) -> String {
    let mut feats = String::from("msWebOOUI,msPdfOOUI");
    if !s.safe_sites {
        feats.push_str(",msSmartScreenProtection");
    }
    // an empty page process kept ready for the next website: memory for a moment of speed
    feats.push_str(",SpareRendererForSitePerProcess");
    let mut parts: Vec<String> = Vec::new();
    let mut js = String::from("--expose-gc");
    if s.heap_mb > 0 {
        js.push_str(&format!(" --max-old-space-size={}", s.heap_mb));
    }
    if s.low_memory {
        feats.push_str(",BackForwardCache");
        parts.push("--renderer-process-limit=2".into());
    } else {
        parts.push("--renderer-process-limit=3".into());
    }
    if !s.gpu {
        parts.push("--disable-gpu".into());
    } else if s.calm_gpu {
        // No layers of their own on the screen for videos. Together with G-Sync or two graphics chips,
        // those can make Windows' own window manager fail. (Newer engines read the second spelling.)
        feats.push_str(",DirectCompositionVideoOverlays,DirectCompositionSoftwareOverlays");
        for f in ["--disable-direct-composition-video-overlays", "--disable_direct_composition_video_overlays=1", "--disable_direct_composition_sw_video_overlays=1"] {
            parts.push(f.into());
        }
    }
    if s.shields && s.cookies > 0 {
        parts.push("--test-third-party-cookie-phaseout".into());
    }
    if s.shields && (s.block_ads || s.block_trackers) {
        let mut rules = Vec::new();
        if s.block_ads {
            push_rules(&mut rules, lists::AD_DOMAINS);
        }
        if s.block_trackers {
            push_rules(&mut rules, lists::TRACKER_DOMAINS);
        }
        parts.push(format!("--host-resolver-rules=\"{}\"", rules.join(",")));
    }
    format!("--disable-features={} --js-flags=\"{}\" {}", feats, js, parts.join(" "))
}

#[cfg(windows)]
fn tune(b: WebViewBuilder<'_>) -> WebViewBuilder<'_> {
    use wry::WebViewBuilderExtWindows;
    b.with_additional_browser_args(ARGS.get().cloned().unwrap_or_default())
        // every webview must agree on this, because they share one environment
        .with_browser_extensions_enabled(true)
}
#[cfg(not(windows))]
fn tune(b: WebViewBuilder<'_>) -> WebViewBuilder<'_> {
    b
}

fn popup_rules(s: &Settings) {
    popups::set(s.shields && s.block_popups, &s.shield_off_hosts, &s.popup_sites);
}

fn cfg_json(s: &Settings, seed: u32) -> String {
    json!({
        "on": s.shields, "ads": s.block_ads, "trk": s.block_trackers, "scr": s.block_scripts,
        "fp": s.block_fingerprint, "ck": s.cookies, "off": s.shield_off_hosts,
        "tr": s.translate, "tl": s.translate_to, "tk": !s.ms_key.is_empty(), "seed": seed, "vq": s.video_quality, "pop": s.block_popups,
        "adD": lists::AD_DOMAINS, "trD": lists::TRACKER_DOMAINS
    })
    .to_string()
}

// ============================================================ theme

fn hex(s: &str) -> Option<(u8, u8, u8)> {
    let s = s.strip_prefix('#')?;
    if s.len() != 6 || !s.is_ascii() {
        return None;
    }
    let p = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
    Some((p(0)?, p(2)?, p(4)?))
}
fn mix(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> String {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    format!("#{:02x}{:02x}{:02x}", f(a.0, b.0), f(a.1, b.1), f(a.2, b.2))
}
fn lum(c: (u8, u8, u8)) -> f32 {
    (0.299 * c.0 as f32 + 0.587 * c.1 as f32 + 0.114 * c.2 as f32) / 255.0
}
fn theme_vars(t: &Theme) -> Vec<(&'static str, String)> {
    let bg = hex(&t.bg).unwrap_or((32, 33, 36));
    let tx = hex(&t.text).unwrap_or((232, 234, 237));
    let ac = hex(&t.accent).unwrap_or((138, 180, 248));
    vec![
        ("bg", t.bg.clone()),
        ("text", t.text.clone()),
        ("acc", t.accent.clone()),
        ("panel", mix(bg, tx, 0.05)),
        ("panel2", mix(bg, tx, 0.11)),
        ("line", mix(bg, tx, 0.18)),
        ("muted", mix(tx, bg, 0.45)),
        ("acct", if lum(ac) > 0.6 { "#111111".into() } else { "#ffffff".into() }),
    ]
}
fn theme_css(t: &Theme) -> String {
    theme_vars(t).iter().map(|(k, v)| format!("--{k}:{v};")).collect()
}

// ============================================================ small helpers

fn normalize(input: &str, search: &str) -> String {
    let s = input.trim();
    if bridge::may_open(s) {
        s.to_string()
    } else if s.contains('.') && !s.contains(' ') {
        format!("https://{s}")
    } else {
        let q: String = s
            .bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
                b' ' => "+".to_string(),
                _ => format!("%{:02X}", b),
            })
            .collect();
        format!("{search}{q}")
    }
}

fn host_of(u: &str) -> String {
    let rest = match u.split_once("://") {
        Some((_, r)) => r,
        None => return String::new(),
    };
    let end = rest.find(|c: char| c == '/' || c == '?' || c == '#').unwrap_or(rest.len());
    let auth = &rest[..end];
    let auth = auth.rsplit('@').next().unwrap_or(auth);
    let port = auth.rfind(']').unwrap_or(0); // the colons of [::1] are not a port's
    auth[..auth[port..].find(':').map_or(auth.len(), |i| port + i)].to_lowercase()
}

fn descendants(sys: &System, root: u32) -> Vec<u32> {
    let mut out = Vec::new();
    let mut frontier = vec![Pid::from_u32(root)];
    while let Some(p) = frontier.pop() {
        for (pid, proc_) in sys.processes() {
            if proc_.parent() == Some(p) {
                out.push(pid.as_u32());
                frontier.push(*pid);
            }
        }
    }
    out
}

/// What a process of the web engine is for, from the options it was started with.
fn part_of(cmd: &[String]) -> &'static str {
    let has = |s: &str| cmd.iter().any(|a| a.contains(s));
    if has(engine::ARG) {
        "download"
    } else if has("--extension-process") {
        "ext"
    } else if has("--type=renderer") {
        "page"
    } else if has("--type=gpu-process") {
        "gpu"
    } else if has("network.mojom") {
        "net"
    } else if has("--type=") {
        "help"
    } else if cmd.is_empty() {
        "other"
    } else {
        "core"
    }
}

/// Limit which CPU cores the web engine processes may use.
#[cfg(windows)]
fn apply_cpu_limit(pids: &[u32], pct: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, SetPriorityClass, SetProcessAffinityMask, BELOW_NORMAL_PRIORITY_CLASS,
        NORMAL_PRIORITY_CLASS, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION,
    };
    let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(63);
    let k = ((n as u32 * pct.clamp(1, 100) + 99) / 100).max(1).min(n as u32) as usize;
    let mask: usize = (1usize << k) - 1;
    let all: usize = (1usize << n) - 1;
    for &pid in pids {
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let _ = SetPriorityClass(
                    h,
                    if pct < 100 { BELOW_NORMAL_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS },
                );
                let _ = SetProcessAffinityMask(h, if pct < 100 { mask } else { all });
                let _ = CloseHandle(h);
            }
        }
    }
}
#[cfg(not(windows))]
fn apply_cpu_limit(_pids: &[u32], _pct: u32) {}

/// Ask Windows to move memory the web engine is not using right now out of RAM.
/// The pages stay available and come back on demand, so nothing is lost.
#[cfg(windows)]
fn trim_working_set(pids: &[u32]) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Memory::{SetProcessWorkingSetSizeEx, SETPROCESSWORKINGSETSIZEEX_FLAGS};
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
    };
    for &pid in pids {
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let _ = SetProcessWorkingSetSizeEx(h, usize::MAX, usize::MAX, SETPROCESSWORKINGSETSIZEEX_FLAGS(0));
                let _ = CloseHandle(h);
            }
        }
    }
}
#[cfg(not(windows))]
fn trim_working_set(_pids: &[u32]) {}

/// Private working set of a process in bytes (what Task Manager's Memory column shows).
#[cfg(windows)]
fn private_ws_bytes(pid: u32) -> Option<u64> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
    };
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut c = PROCESS_MEMORY_COUNTERS_EX2::default();
        c.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
        let ok = GetProcessMemoryInfo(
            h,
            &mut c as *mut PROCESS_MEMORY_COUNTERS_EX2 as *mut PROCESS_MEMORY_COUNTERS,
            c.cb,
        )
        .is_ok();
        let _ = CloseHandle(h);
        if ok && c.PrivateWorkingSetSize > 0 {
            Some(c.PrivateWorkingSetSize as u64)
        } else {
            None
        }
    }
}
#[cfg(not(windows))]
fn private_ws_bytes(_pid: u32) -> Option<u64> {
    None
}

/// Reloads a page to free all of its memory. On YouTube it resumes at the same time.
const RELOAD_JS: &str = "(function(){var v=document.querySelector('video');var t=v&&isFinite(v.currentTime)?Math.floor(v.currentTime):0;var u=new URL(location.href);if(/(^|\\.)youtube\\.com$/.test(location.hostname)&&t>5){u.searchParams.set('t',t+'s')}location.replace(u.href)})()";

// ============================================================ extensions
// An extension is a folder in %APPDATA%\Interust\extensions with a manifest.json plus
// .js and/or .css files. Scripts and styles are injected into matching pages.

#[derive(Deserialize, Default)]
#[serde(default)]
struct ExtManifest {
    name: String,
    version: String,
    description: String,
    matches: Vec<String>,
    css: Vec<String>,
    js: Vec<String>,
    run_at: String,
    all_frames: bool,
}

#[derive(Clone)]
struct Extension {
    id: String,
    name: String,
    version: String,
    description: String,
    matches: Vec<String>,
    css: String,
    js: String,
    run_at: String,
    all_frames: bool,
}

fn ext_dir() -> PathBuf {
    let p = data_dir().join("extensions");
    let _ = fs::create_dir_all(&p);
    p
}

fn safe_rel(p: &str) -> bool {
    !p.is_empty() && !p.contains("..") && !p.starts_with('/') && !p.starts_with('\\') && !p.contains(':')
}

fn read_files(dir: &PathBuf, files: &[String]) -> String {
    let mut out = String::new();
    for f in files {
        if safe_rel(f) {
            if let Ok(t) = fs::read_to_string(dir.join(f)) {
                if t.len() < 2_000_000 {
                    out.push_str(&t);
                    out.push('\n');
                }
            }
        }
    }
    out
}

fn load_extensions() -> Vec<Extension> {
    let mut v = Vec::new();
    let Ok(rd) = fs::read_dir(ext_dir()) else { return v };
    let mut dirs: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.sort();
    for d in dirs {
        let Ok(txt) = fs::read_to_string(d.join("manifest.json")) else { continue };
        let Ok(m) = serde_json::from_str::<ExtManifest>(&txt) else { continue };
        let id = d.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        v.push(Extension {
            name: if m.name.is_empty() { id.clone() } else { m.name.clone() },
            version: m.version.clone(),
            description: m.description.clone(),
            matches: if m.matches.is_empty() { vec!["*://*/*".to_string()] } else { m.matches.clone() },
            css: read_files(&d, &m.css),
            js: read_files(&d, &m.js),
            run_at: m.run_at.clone(),
            all_frames: m.all_frames,
            id,
        });
    }
    v
}

const EXT_TEMPLATE: &str = r#"(function(){
  var KEY=__KEY__; if(window[KEY])return;
  var isTop=false;try{isTop=window.top===window}catch(x){}
  if(!isTop&&!__ALL__)return;
  // the same rules as bridge::fits
  function glob(p,x){return new RegExp('^'+p.replace(/[.+?^${}()|[\]\\]/g,'\\$&').replace(/\*/g,'.*')+'$').test(x)}
  function fits(p){
    p=p.trim();if(!/^https?:$/.test(location.protocol))return false;
    if(p==='*'||p==='<all_urls>')return true;
    var i=p.indexOf('://'),ps=i<0?'*':p.slice(0,i),r=i<0?p:p.slice(i+3),k=r.indexOf('/'),ph=(k<0?r:r.slice(0,k)).toLowerCase(),pp=k<0?'*':r.slice(k),h=location.host;
    var b=ph.slice(0,2)==='*.'?ph.slice(2):'*';
    return glob(ps,location.protocol.slice(0,-1))&&(b.indexOf('*')<0?h===b||h.slice(-b.length-1)==='.'+b:glob(ph,h))&&glob(pp,location.pathname+location.search);
  }
  var M=__MATCHES__,ok=M.some(fits);
  if(!ok)return;
  window[KEY]=1;
  var CSS=__CSS__;
  if(CSS){try{var sh=new CSSStyleSheet();sh.replaceSync(CSS);document.adoptedStyleSheets=[].concat(document.adoptedStyleSheets||[],[sh])}catch(e){}}
  function run(){try{
__JS__
  }catch(e){try{console.error('[extension]',e)}catch(x){}}}
  if('__AT__'==='start'||document.readyState!=='loading')run();else document.addEventListener('DOMContentLoaded',run);
})();"#;

fn ext_script(e: &Extension) -> String {
    let key = serde_json::to_string(&format!("__rbx_{}", e.id)).unwrap_or_else(|_| "\"__rbx\"".into());
    let matches = serde_json::to_string(&e.matches).unwrap_or_else(|_| "[]".into());
    let css = serde_json::to_string(&e.css).unwrap_or_else(|_| "\"\"".into());
    let at = if e.run_at.contains("start") { "start" } else { "end" };
    EXT_TEMPLATE
        .replace("__KEY__", &key)
        .replace("__ALL__", if e.all_frames { "true" } else { "false" })
        .replace("__MATCHES__", &matches)
        .replace("__CSS__", &css)
        .replace("__AT__", at)
        .replace("__JS__", &e.js)
}

fn slug(s: &str) -> String {
    let o: String = s
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let o = o.trim_matches('-').to_string();
    if o.is_empty() {
        "extension".to_string()
    } else {
        o.chars().take(40).collect()
    }
}

fn unique_id(base: &str) -> String {
    let dir = ext_dir();
    let mut id = base.to_string();
    let mut n = 2;
    while dir.join(&id).exists() {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

fn copy_dir(src: &PathBuf, dst: &PathBuf) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for e in fs::read_dir(src)? {
        let e = e?;
        let p = e.path();
        let t = dst.join(e.file_name());
        if p.is_dir() {
            copy_dir(&p, &t)?;
        } else {
            fs::copy(&p, &t)?;
        }
    }
    Ok(())
}

/// Install a single .js (user script, @match headers understood) or .css file as an extension.
fn install_file(path: &PathBuf) -> Option<()> {
    let src = fs::read_to_string(path).ok()?;
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    let stem = path.file_stem()?.to_string_lossy().to_string();
    let (mut name, mut desc, mut at) = (stem, String::new(), String::new());
    let mut matches: Vec<String> = Vec::new();
    if ext == "js" {
        let mut inside = false;
        for line in src.lines() {
            let l = line.trim();
            if l.starts_with("// ==UserScript==") {
                inside = true;
                continue;
            }
            if l.starts_with("// ==/UserScript==") {
                break;
            }
            if !inside {
                continue;
            }
            let l = l.trim_start_matches('/').trim();
            if let Some(v) = l.strip_prefix("@name ") {
                name = v.trim().to_string();
            } else if let Some(v) = l.strip_prefix("@description ") {
                desc = v.trim().to_string();
            } else if let Some(v) = l.strip_prefix("@match ") {
                matches.push(v.trim().to_string());
            } else if let Some(v) = l.strip_prefix("@include ") {
                let v = v.trim();
                if !v.starts_with('/') {
                    matches.push(v.to_string());
                }
            } else if let Some(v) = l.strip_prefix("@run-at ") {
                at = v.trim().to_string();
            }
        }
    }
    if matches.is_empty() {
        matches.push("*://*/*".to_string());
    }
    let id = unique_id(&slug(&name));
    let d = ext_dir().join(&id);
    fs::create_dir_all(&d).ok()?;
    let file = if ext == "css" { "style.css" } else { "content.js" };
    fs::write(d.join(file), &src).ok()?;
    let mut m = json!({"name": name, "version": "1.0", "description": desc, "matches": matches, "run_at": at});
    if ext == "css" {
        m["css"] = json!(["style.css"]);
    } else {
        m["js"] = json!(["content.js"]);
    }
    fs::write(d.join("manifest.json"), m.to_string()).ok()?;
    Some(())
}

fn write_ext(id: &str, manifest: &str, files: &[(&str, &str)]) {
    let d = ext_dir().join(id);
    let _ = fs::create_dir_all(&d);
    let _ = fs::write(d.join("manifest.json"), manifest);
    for (n, c) in files {
        let _ = fs::write(d.join(n), c);
    }
}

/// First run: install a couple of example extensions.
fn seed_extensions(s: &mut Settings) {
    if s.ext_seeded {
        return;
    }
    write_ext(
        "dark-mode",
        r#"{"name":"Dark Mode","version":"1.0","description":"Turns light websites dark. Photos and videos keep their colours.","matches":["*://*/*"],"css":["style.css"],"run_at":"document_start"}"#,
        &[(
            "style.css",
            "html{filter:invert(1) hue-rotate(180deg)!important;background:#fff!important}\nimg,picture,video,canvas,svg,[style*=\"background-image\"]{filter:invert(1) hue-rotate(180deg)!important}\n",
        )],
    );
    write_ext(
        "cookie-banner-hider",
        r#"{"name":"Cookie Banner Hider","version":"1.0","description":"Hides common cookie consent pop-ups.","matches":["*://*/*"],"css":["style.css"],"run_at":"document_start"}"#,
        &[(
            "style.css",
            "#onetrust-banner-sdk,#onetrust-consent-sdk,#CybotCookiebotDialog,#cookie-banner,#cookie-consent,#cookieNotice,.cookie-banner,.cookie-consent,.cookie-notice,.cc-window,.cc-banner,.fc-consent-root,#didomi-host,.qc-cmp2-container{display:none!important}\n",
        )],
    );
    let _ = fs::write(
        ext_dir().join("README.txt"),
        "Each folder here is an extension. It needs a manifest.json, for example:\n\n\
         {\"name\":\"My extension\",\"version\":\"1.0\",\"description\":\"What it does\",\n\
          \"matches\":[\"*://*.example.com/*\"],\"css\":[\"style.css\"],\"js\":[\"content.js\"],\n\
          \"run_at\":\"document_start\",\"all_frames\":false}\n\n\
         matches uses Chrome-style patterns (* is a wildcard). Use the Add buttons in the\n\
         Extensions panel to install a folder, or a single .js user script / .css file.\n",
    );
    s.ext_off.push("dark-mode".to_string());
    s.ext_seeded = true;
    save_json("settings.json", s);
}

// ============================================================ Chrome Web Store extensions

/// Installed store extensions, one folder per ID. WebView2 loads them from here, so they must stay.
fn crx_dir() -> PathBuf {
    let p = data_dir().join("chrome-extensions");
    let _ = fs::create_dir_all(&p);
    p
}
fn crx_staging() -> PathBuf {
    data_dir().join("chrome-staging")
}
fn crx_installed() -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(crx_dir())
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().join("manifest.json").exists())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    v.sort();
    v
}

fn message_box(title: &str, text: &str) {
    let _ = rfd::MessageDialog::new().set_title(title).set_description(text).show();
}

const ZOOMS: [f64; 17] = [
    0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0, 5.0,
];

// ============================================================ browser state

#[derive(Debug)]
enum UserEvent {
    Tray(tray::Act),
    /// open the next tab of the last time
    Restore,
    Ui(String),
    Url(u64, String),
    Title(u64, String),
    Fullscreen(u64, bool),
    PageKey(u64, String),
    Vol(u64, bool),
    TrAsk(u64, String),
    /// open through Google's website translator: (tab, selected text, automatic)
    TrPage(u64, String, bool),
    TrBack(u64),
    /// a click in a page closes the menu
    PageClick,
    /// the home page changed its list of sites
    Home(u64, String),
    HomeLogo(String, Option<String>),
    TrDone(u64, String, Result<Vec<String>, String>),
    NewTabFrom(u64, String),
    /// this tab was stopped from going there
    NavStopped(u64, String),
    Update(update::State),
    /// the note about a full screen page has been there long enough
    FsNoteOver,
    /// another window came to the front, maybe ours
    Front,
    /// look again at what `waiting` holds
    PopupCheck,
    Dl(wvext::DlInfo),
    /// a tab's download that the helper may take over
    DlOffer(u64, Box<wvext::Offer>),
    /// cookies and user agent for going on with a download
    DlGo(u64, Vec<dlhelper::Cookie>, String),
    /// a word from the helper with this number; None = it has ended
    Eng(u64, Option<Value>),
    /// links or pictures collected from a page
    Grabbed(u64, String),
    Loaded(u64),
    Tick,
    CrxRequest(String),
    CrxReady(Result<webstore::Package, String>),
    CrxAdded(String, String, Result<(), String>),
    CrxChanged,
    CrxState(Vec<(String, bool)>),
}

/// The open tabs, kept in session.json. Never incognito ones.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Session {
    active: usize,
    tabs: Vec<SavedTab>,
    groups: Vec<Group>,
    /// for the next start only: Interust restarts itself
    once: bool,
}
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct SavedTab {
    url: String,
    title: String,
    group: Option<u64>,
}

struct Tab {
    id: u64,
    webview: WebView,
    title: String,
    url: String,
    incognito: bool,
    group: Option<u64>,
    last_active: Instant,
    discarded: bool,
    baked_ver: u32,
    baked_ext_ver: u32,
    /// volume boost, 1.0 = normal
    vol: f64,
    /// the page's audio cannot be boosted
    vol_no: bool,
    muted: bool,
    /// the page whose link opened this tab
    opener: String,
    /// address a Google-translated page came from
    tr_from: String,
    /// pages already translated automatically, so Back and Show original are not undone
    tr_seen: HashSet<String>,
}
#[derive(Clone, Serialize, Deserialize)]
struct Group {
    id: u64,
    name: String,
    color: String,
    collapsed: bool,
}

struct Browser {
    window: Window,
    ui: WebView,
    proxy: EventLoopProxy<UserEvent>,
    cfg: Arc<Mutex<String>>,
    seed: u32,
    cfg_ver: u32,
    settings: Settings,
    startup_args: String,
    tabs: Vec<Tab>,
    groups: Vec<Group>,
    active: usize,
    next_id: u64,
    next_group: u64,
    panel: Option<String>,
    ui_ready: bool,
    ui_hidden: bool,
    minimized: bool,
    /// only the icon next to the clock is left
    in_tray: bool,
    /// tabs of the last time still to be opened, with their places
    restore: std::collections::VecDeque<(usize, SavedTab)>,
    /// session.json as it is on the disk
    session: String,
    fullscreen: bool,
    history: Vec<HistoryItem>,
    bookmarks: Vec<Bookmark>,
    downloads: Vec<Download>,
    /// downloads shown in the bar at the bottom, newest first
    shelf: Vec<u64>,
    shelf_open: bool,
    engine: engine::Engine,
    /// offers the helper is trying: its download -> (WebView2's download, address, page)
    offers: HashMap<u64, (u64, String, String)>,
    /// the download waiting for a new link
    refresh: Option<u64>,
    dl_pushed: Instant,
    stats: stats::Stats,
    /// the tab asked for its links
    grab: Option<u64>,
    /// when everything has finished: 1 = close the browser, 2 = shut the computer down
    after: u8,
    /// something was downloading since `after` was chosen
    after_work: bool,
    power_at: Option<Instant>,
    awake: bool,
    /// last time a download started, finished or stopped
    shelf_at: Instant,
    data_dirty: bool,
    sys: System,
    pids: Vec<u32>,
    mem_mb: u64,
    last_nav: Instant,
    cleaned: bool,
    last_gc: Instant,
    last_popup: Instant,
    /// the secret of the home page (bridge.rs)
    home_word: String,
    /// sites that were full screen since the start, and whether the note about it is up
    fs_seen: HashSet<String>,
    fs_note: bool,
    focused: bool,
    wall_id: u64,
    /// part of the wallpaper's address, so that no website can ask for it
    wall_word: String,
    /// the wallpaper has to be sent to the page, it cannot fetch it
    wall_sent: bool,
    /// open the next home page ready for choosing
    wall_edit: bool,
    /// the piece of a new wallpaper that comes next
    wall_next: u64,
    update: Option<update::State>,
    update_busy: bool,
    /// when to look for a new version next
    update_at: Instant,
    /// popups (true) and redirects waiting for the page to say what was clicked
    waiting: Vec<(u64, String, bool, Instant)>,
    /// the last one that was blocked: tab, page, address, popup or redirect
    blocked: Option<(u64, String, String, bool)>,
    cpu_applied: u32,
    over_ticks: u32,
    last_trim: Instant,
    last_hard: Instant,
    extensions: Vec<Extension>,
    ext_ver: u32,
    zoom: HashMap<String, f64>,
    closed: Vec<String>,
    kiosk: bool,
    exit: bool,
    crx_busy: bool,
    crx_checked: bool,
    home: Vec<homepage::Site>,
    /// addresses whose logo was already looked for
    home_tried: HashSet<String>,
    /// three-dots menu open
    menu: bool,
    /// translation requests waiting for an answer
    tr_active: usize,
    /// id -> enabled, for extensions WebView2 currently has loaded
    crx_loaded: HashMap<String, bool>,
}

impl Browser {
    fn new(
        window: Window,
        ui: WebView,
        proxy: EventLoopProxy<UserEvent>,
        settings: Settings,
        startup_args: String,
        cfg: Arc<Mutex<String>>,
        seed: u32,
    ) -> Browser {
        let mut b = Browser {
            window,
            ui,
            proxy,
            cfg,
            seed,
            cfg_ver: 0,
            settings,
            startup_args,
            tabs: Vec::new(),
            groups: Vec::new(),
            active: 0,
            next_id: 0,
            next_group: 0,
            panel: None,
            ui_ready: false,
            ui_hidden: false,
            minimized: false,
            in_tray: false,
            restore: Default::default(),
            session: String::new(),
            fullscreen: false,
            history: load_json("history.json"),
            bookmarks: load_json("bookmarks.json"),
            downloads: Vec::new(),
            shelf: Vec::new(),
            shelf_open: false,
            engine: engine::Engine::default(),
            offers: HashMap::new(),
            refresh: None,
            dl_pushed: Instant::now(),
            stats: load_json("stats.json"),
            grab: None,
            after: 0,
            after_work: false,
            power_at: None,
            awake: false,
            shelf_at: Instant::now(),
            data_dirty: false,
            sys: System::new(),
            pids: Vec::new(),
            mem_mb: 0,
            last_nav: Instant::now(),
            cleaned: true,
            last_gc: Instant::now(),
            waiting: Vec::new(),
            blocked: None,
            update: None,
            update_busy: false,
            update_at: Instant::now() + Duration::from_secs(30),
            home_word: bridge::secret(),
            fs_seen: HashSet::new(),
            fs_note: false,
            focused: true,
            wall_id: 1,
            wall_word: bridge::secret(),
            wall_sent: false,
            wall_edit: false,
            wall_next: u64::MAX,
            last_popup: Instant::now()
                .checked_sub(Duration::from_secs(10))
                .unwrap_or_else(Instant::now),
            cpu_applied: 100,
            over_ticks: 0,
            last_trim: Instant::now(),
            last_hard: Instant::now(),
            extensions: load_extensions(),
            ext_ver: 0,
            zoom: load_json("zoom.json"),
            closed: Vec::new(),
            kiosk: false,
            exit: false,
            crx_busy: false,
            crx_checked: false,
            home: fs::read_to_string(data_dir().join("home.json"))
                .ok()
                .and_then(|s| homepage::parse(&s))
                .unwrap_or_else(homepage::defaults),
            home_tried: HashSet::new(),
            menu: false,
            tr_active: 0,
            crx_loaded: HashMap::new(),
        };
        wvext::set_download_dirs(b.dirs());
        b.load_dls();
        b.open_session();
        if !b.settings.setup_done {
            b.panel = Some("setup".into());
            b.show_active();
        }
        b.home_logos();
        if b.settings.clear_pending {
            b.settings.clear_pending = false;
            save_json("settings.json", &b.settings);
            if let Some(t) = b.tabs.first() {
                let _ = t.webview.clear_all_browsing_data();
            }
        }
        b
    }

    // ---------------------------------------------------------- layout

    fn full_rect(&self) -> Rect {
        let s = self.window.inner_size().to_logical::<f64>(self.window.scale_factor());
        Rect {
            position: LogicalPosition::new(0.0, 0.0).into(),
            size: LogicalSize::new(s.width, s.height).into(),
        }
    }

    fn content_bounds(&self) -> Rect {
        let s = self.window.inner_size().to_logical::<f64>(self.window.scale_factor());
        let shelf = if self.shelf_open { SHELF_H } else { 0.0 };
        let (x, y, w, h) = if self.fullscreen && self.fs_note {
            (0.0, FS_NOTE_H, s.width, s.height - FS_NOTE_H)
        } else if self.fullscreen || self.kiosk {
            (0.0, 0.0, s.width, s.height)
        } else if self.ui_hidden {
            (0.0, STRIP_H, s.width, s.height - STRIP_H - shelf)
        } else {
            let top = TOP_H + if self.menu { MENU_H } else { 0.0 };
            (SIDEBAR_W, top, s.width - SIDEBAR_W - PAD, s.height - top - PAD - shelf)
        };
        Rect {
            position: LogicalPosition::new(x, y).into(),
            size: LogicalSize::new(w.max(0.0), h.max(0.0)).into(),
        }
    }

    fn apply_layout(&self) {
        let _ = self.ui.set_bounds(self.full_rect());
        for t in &self.tabs {
            let _ = t.webview.set_bounds(self.content_bounds());
        }
    }

    fn show_active(&self) {
        for (i, t) in self.tabs.iter().enumerate() {
            let _ = t.webview.set_visible(i == self.active && self.panel.is_none() && !self.in_tray);
            wvext::set_low(&t.webview, i != self.active || self.minimized);
        }
    }

    /// Use less memory while the window is minimized.
    fn check_minimized(&mut self) {
        let m = self.window.is_minimized() || self.in_tray;
        if m != self.minimized {
            self.minimized = m;
            wvext::set_low(&self.ui, m);
            self.show_active();
        }
    }

    // ---------------------------------------------------------- closing, and the tabs of the last time

    /// The window's own close button, or Alt+F4.
    fn close_window(&mut self) {
        if self.settings.on_close == 2 && self.to_tray() {
            return;
        }
        self.quit();
    }

    fn quit(&mut self) {
        if self.settings.on_close > 0 {
            self.save_session(false);
        } else {
            let _ = fs::remove_file(data_dir().join("session.json"));
        }
        tray::icon(self.hwnd(), false, false);
        self.shutdown();
        if let Some(update::State::Ready(r)) = &self.update {
            update::install(r, false); // the next start is the new version
        }
        self.exit = true;
    }

    // ---------------------------------------------------------- new versions

    fn check_update(&mut self) {
        if self.update_busy || !update::possible() {
            return;
        }
        self.update_busy = true;
        self.update_at = Instant::now() + Duration::from_secs(24 * 3600);
        let p = self.proxy.clone();
        update::check(move |s| {
            let _ = p.send_event(UserEvent::Update(s));
        });
    }

    fn on_update(&mut self, s: update::State) {
        use update::State::*;
        self.update_busy = matches!(s, Checking | Loading(..));
        if matches!(s, Failed(_)) {
            self.update_at = Instant::now() + Duration::from_secs(3 * 3600);
        }
        // one that waits to be installed stays until there is something better
        if matches!(self.update, Some(Ready(_))) && !matches!(s, Ready(_) | Latest) {
            return;
        }
        self.update = Some(s);
        self.push_update();
    }

    fn push_update(&self) {
        use update::State::*;
        let v = match &self.update {
            None => json!({"s": ""}),
            Some(Checking) => json!({"s": "checking"}),
            Some(Latest) => json!({"s": "latest"}),
            Some(Loading(v, pct)) => json!({"s": "loading", "v": v, "pct": pct}),
            Some(Ready(r)) => json!({"s": "ready", "v": r.version, "n": r.notes}),
            Some(Failed(why)) => json!({"s": "failed", "n": why}),
        };
        let me = json!({"can": update::possible(), "now": update::NOW, "news": update::news()});
        let _ = self.ui.evaluate_script(&format!("rb.update({v},{me})"));
    }

    fn hwnd(&self) -> isize {
        #[cfg(windows)]
        {
            use tao::platform::windows::WindowExtWindows;
            self.window.hwnd()
        }
        #[cfg(not(windows))]
        0
    }

    /// Hide everything but the icon next to the clock. False: Windows did not take the icon.
    fn to_tray(&mut self) -> bool {
        if !tray::icon(self.hwnd(), true, !self.settings.tray_told) {
            return false;
        }
        self.save_session(false);
        self.save_data();
        self.in_tray = true;
        self.window.set_visible(false);
        let _ = self.ui.set_visible(false);
        self.run_gc();
        self.check_minimized();
        if !self.settings.tray_told {
            self.settings.tray_told = true;
            save_json("settings.json", &self.settings);
        }
        true
    }

    /// Show the window, wherever it is.
    fn show_window(&mut self) {
        if self.in_tray {
            self.in_tray = false;
            tray::icon(self.hwnd(), false, false);
            let _ = self.ui.set_visible(true);
            self.window.set_visible(true);
        }
        if self.window.is_minimized() {
            self.window.set_minimized(false);
        }
        self.window.set_focus();
        self.minimized = true; // so that the next line surely gives the pages their memory back
        self.check_minimized();
        self.show_active();
        self.apply_layout();
    }

    /// Write down the open tabs, when they changed.
    fn save_session(&mut self, once: bool) {
        if !self.restore.is_empty() {
            return; // the file still has the ones that are not open yet
        }
        let keep = |t: &&Tab| !t.incognito && (t.url.is_empty() || t.url.starts_with("http://") || t.url.starts_with("https://"));
        let tabs: Vec<SavedTab> = self
            .tabs
            .iter()
            .filter(keep)
            .map(|t| SavedTab { url: t.url.clone(), title: t.title.clone(), group: t.group })
            .collect();
        let active = self.tabs.iter().take(self.active).filter(keep).count().min(tabs.len().saturating_sub(1));
        let s = json!(Session { active, tabs, groups: self.groups.clone(), once }).to_string();
        if s != self.session {
            // whole or not at all, should the computer go off meanwhile
            let (tmp, to) = (data_dir().join("session.tmp"), data_dir().join("session.json"));
            if fs::write(&tmp, &s).and_then(|_| fs::rename(&tmp, &to)).is_ok() {
                self.session = s;
            }
        }
    }

    /// The first tab of this start: a new one, or those of the last time. Only the tab in front is
    /// loaded; the others follow asleep and load when they are opened.
    fn open_session(&mut self) {
        let mut s: Session = load_json("session.json");
        if self.settings.on_close == 0 {
            let _ = fs::remove_file(data_dir().join("session.json"));
        }
        if (self.settings.on_close == 0 && !s.once) || s.tabs.iter().all(|t| t.url.is_empty()) {
            return self.new_tab(None, false, None);
        }
        s.tabs.truncate(300);
        let active = s.active.min(s.tabs.len() - 1);
        self.next_group = s.groups.iter().map(|g| g.id).max().unwrap_or(0);
        self.groups = s.groups;
        for (i, t) in s.tabs.into_iter().enumerate() {
            if i == active {
                self.new_tab(Some(t.url).filter(|u| !u.is_empty()), false, t.group);
            } else {
                self.restore.push_back((i, t));
            }
        }
        if !self.restore.is_empty() {
            let _ = self.proxy.send_event(UserEvent::Restore);
        }
    }

    /// One more tab of the last time; one at a time, so that the window stays quick.
    fn restore_one(&mut self) {
        let Some((at, t)) = self.restore.pop_front() else { return };
        self.next_id += 1;
        let id = self.next_id;
        if let Ok(wv) = self.make_webview(id, Some("about:blank"), false, true) {
            wvext::set_low(&wv, true);
            let at = at.min(self.tabs.len());
            let group = t.group.filter(|g| self.groups.iter().any(|x| x.id == *g));
            let tab = self.tab_of(id, wv, t.url, false, group);
            self.tabs.insert(at, Tab { title: t.title, discarded: true, ..tab });
            if at <= self.active {
                self.active += 1;
            }
        }
        if self.restore.is_empty() {
            self.cleanup_groups();
        } else {
            let _ = self.proxy.send_event(UserEvent::Restore);
        }
        self.push_state();
    }

    fn tab_of(&self, id: u64, webview: WebView, url: String, incognito: bool, group: Option<u64>) -> Tab {
        Tab {
            id,
            webview,
            title: String::new(),
            url,
            incognito,
            group,
            last_active: Instant::now(),
            discarded: false,
            baked_ver: self.cfg_ver,
            baked_ext_ver: self.ext_ver,
            vol: 1.0,
            vol_no: false,
            tr_from: String::new(),
            tr_seen: HashSet::new(),
            muted: false,
            opener: String::new(),
        }
    }

    // ---------------------------------------------------------- webview creation

    fn start_page(&self, incognito: bool) -> String {
        let note = if incognito {
            "<p class=\"note\">You are in an incognito tab. Pages you visit here are not saved to history, and their cookies are discarded when the last incognito tab closes.</p>"
        } else {
            ""
        };
        START_HTML
            .replace("__THEME__", &theme_css(&self.settings.theme))
            .replace("__NOTE__", note)
            .replace("__SEARCH__", ENGINES[self.settings.engine.min(3)].1)
            .replace("__WORD__", &self.home_word)
            .replace("__HOME__", &self.home_json())
    }

    fn make_webview(&self, id: u64, url: Option<&str>, incognito: bool, behind: bool) -> wry::Result<WebView> {
        let (p_ipc, p_nav, p_title, p_win, p_dl, p_menu, p_load) = (
            self.proxy.clone(),
            self.proxy.clone(),
            self.proxy.clone(),
            self.proxy.clone(),
            self.proxy.clone(),
            self.proxy.clone(),
            self.proxy.clone(),
        );
        let word = bridge::secret();
        let init = PAGE_JS.replace("__WORD__", &word).replace("__CFG__", &self.cfg.lock().map(|g| g.clone()).unwrap_or_default());

        let mut b = tune(WebViewBuilder::new())
            .with_bounds(self.content_bounds())
            .with_hotkeys_zoom(false)
            .with_visible(!behind)
            .with_focused(!behind)
            .with_initialization_script(&init)
            .with_navigation_handler(move |u| {
                if !popups::navigation(id, &u) {
                    let _ = p_nav.send_event(UserEvent::NavStopped(id, u));
                    return false;
                }
                true
            })
            .with_on_page_load_handler(move |ev, _u| {
                if matches!(ev, PageLoadEvent::Finished) {
                    let _ = p_load.send_event(UserEvent::Loaded(id));
                }
            })
            .with_document_title_changed_handler(move |t| {
                let _ = p_title.send_event(UserEvent::Title(id, t));
            })
            .with_new_window_req_handler(move |u: String| {
                popups::asked(id, &u);
                let _ = p_win.send_event(UserEvent::NewTabFrom(id, u));
                false
            });
        if !incognito {
            for e in &self.extensions {
                if !self.settings.ext_off.contains(&e.id) {
                    b = b.with_initialization_script(&ext_script(e));
                }
            }
        }
        if incognito {
            b = b.with_incognito(true);
        }
        let b = match url {
            Some(u) => b.with_url(u),
            None => {
                let (dir, word) = (data_dir(), self.wall_word.clone());
                b.with_custom_protocol(homepage::WALL.into(), move |_, q| {
                    homepage::wall_file(&dir, &word, q.uri().path(), q.headers().get("range").and_then(|v| v.to_str().ok()))
                })
                .with_html(self.start_page(incognito))
            }
        };
        let wv = b.build_as_child(&self.window)?;
        let home = self.home_word.clone();
        wvext::on_message(&wv, move |source, m| {
            use bridge::Msg;
            let ev = match bridge::read(&word, &home, source, m) {
                Some(Msg::Install) => UserEvent::CrxRequest(source.to_string()),
                Some(Msg::Vol(ok)) => UserEvent::Vol(id, ok),
                Some(Msg::Home(h)) => UserEvent::Home(id, h.to_string()),
                Some(Msg::Click) => UserEvent::PageClick,
                Some(Msg::Link(l)) => return popups::clicked(id, l),
                Some(Msg::Links(l)) => UserEvent::Grabbed(id, l.to_string()),
                Some(Msg::TrBack) => UserEvent::TrBack(id),
                Some(Msg::TrAuto) => UserEvent::TrPage(id, String::new(), true),
                Some(Msg::TrPage(t)) => UserEvent::TrPage(id, t.chars().take(1500).collect(), false),
                Some(Msg::Tr(t)) => UserEvent::TrAsk(id, t.to_string()),
                Some(Msg::Key(k)) => UserEvent::PageKey(id, k.to_string()),
                None => return,
            };
            let _ = p_ipc.send_event(ev);
        });
        let (p_url, p_fs) = (self.proxy.clone(), self.proxy.clone());
        wvext::on_source(&wv, move |u| {
            let _ = p_url.send_event(UserEvent::Url(id, u));
        });
        wvext::on_fullscreen(&wv, move |on| {
            let _ = p_fs.send_event(UserEvent::Fullscreen(id, on));
        });
        let p_offer = self.proxy.clone();
        wvext::watch_downloads(
            &wv,
            incognito,
            move |i| {
                let _ = p_dl.send_event(UserEvent::Dl(i));
            },
            move |o| {
                let _ = p_offer.send_event(UserEvent::DlOffer(id, Box::new(o)));
            },
        );
        wvext::page_menu(&wv, incognito, move |cmd| {
            let _ = p_menu.send_event(UserEvent::Ui(cmd));
        });
        Ok(wv)
    }

    // ---------------------------------------------------------- tabs & groups

    fn new_tab(&mut self, url: Option<String>, incognito: bool, group: Option<u64>) {
        self.open_tab(url, incognito, group, false);
    }

    /// `behind`: load it without leaving the current tab.
    fn open_tab(&mut self, url: Option<String>, incognito: bool, group: Option<u64>, behind: bool) {
        self.next_id += 1;
        let id = self.next_id;
        if let Some(u) = url.as_deref().filter(|_| !popups::is_fresh(id)) {
            popups::wanted(id, u);
        }
        if let Ok(wv) = self.make_webview(id, url.as_deref(), incognito, behind) {
            if !behind && self.active < self.tabs.len() {
                self.tabs[self.active].last_active = Instant::now();
            }
            if !behind {
                self.panel = None;
            }
            let tab = self.tab_of(id, wv, url.unwrap_or_default(), incognito, group);
            self.tabs.push(tab);
            if behind {
                self.push_state();
                return;
            }
            self.active = self.tabs.len() - 1;
            self.show_active();
            let _ = self.tabs[self.active].webview.focus();
            self.push_state();
        }
    }

    fn activate(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        if self.active < self.tabs.len() && self.active != idx {
            self.tabs[self.active].last_active = Instant::now();
        }
        self.active = idx;
        if self.tabs[idx].discarded {
            self.tabs[idx].discarded = false;
            let u = self.tabs[idx].url.clone();
            if !u.is_empty() {
                popups::wanted(self.tabs[idx].id, &u);
                let _ = self.tabs[idx].webview.load_url(&u);
            }
        }
        self.tabs[idx].last_active = Instant::now();
        self.show_active();
        if self.panel.is_none() {
            let _ = self.tabs[idx].webview.focus();
        }
    }

    fn close_tab(&mut self, id: u64) {
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return };
        if self.tabs.len() == 1 && self.restore.is_empty() {
            if self.settings.on_close != 2 {
                // the user closed the tab itself, so it does not come back
                self.tabs[i].url.clear();
                return self.quit();
            }
            self.new_tab(None, false, None);
            self.close_tab(id);
            self.close_window();
            return;
        }
        if !self.tabs[i].incognito && self.tabs[i].url.starts_with("http") {
            self.closed.push(self.tabs[i].url.clone());
            if self.closed.len() > 20 {
                self.closed.remove(0);
            }
        }
        self.tabs.remove(i);
        popups::closed(id);
        if !self.tabs.iter().any(|t| t.incognito) {
            // leave no trace of finished incognito downloads
            let gone: Vec<u64> =
                self.downloads.iter().filter(|d| d.incog && (d.state == "done" || d.state == "failed")).map(|d| d.id).collect();
            if !gone.is_empty() {
                self.downloads.retain(|d| !gone.contains(&d.id));
                self.shelf.retain(|x| !gone.contains(x));
                self.set_shelf();
                self.push_dl();
            }
        }
        if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        } else if i < self.active {
            self.active -= 1;
        }
        self.cleanup_groups();
        let a = self.active;
        self.activate(a);
        self.push_state();
    }

    fn cleanup_groups(&mut self) {
        self.groups.retain(|g| self.tabs.iter().any(|t| t.group == Some(g.id)));
    }

    fn group_new(&mut self, tab: u64, name: String) {
        self.next_group += 1;
        let id = self.next_group;
        let color = GROUP_COLORS[((id - 1) % 8) as usize].to_string();
        let name: String = name.trim().chars().take(24).collect();
        self.groups.push(Group {
            id,
            name: if name.is_empty() { "Group".into() } else { name },
            color,
            collapsed: false,
        });
        if let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab) {
            t.group = Some(id);
        }
        self.cleanup_groups();
        self.push_state();
    }

    fn go_active(&self, to: &str) {
        if let Some(t) = self.tabs.get(self.active) {
            wvext::go(&t.webview, to);
        }
    }

    fn eval_active(&self, js: &str) {
        if let Some(t) = self.tabs.get(self.active) {
            let _ = t.webview.evaluate_script(js);
        }
    }

    fn navigate(&mut self, url: &str) {
        if self.active >= self.tabs.len() {
            return;
        }
        self.tabs[self.active].discarded = false;
        self.tabs[self.active].url = bridge::shown(url); // where the user is going, not a page
        popups::wanted(self.tabs[self.active].id, url);
        let _ = self.tabs[self.active].webview.load_url(url);
        let _ = self.tabs[self.active].webview.focus();
    }

    // ---------------------------------------------------------- panels

    fn close_panel(&mut self) {
        if self.panel.is_some() {
            self.panel = None;
            self.show_active();
        }
    }

    fn toggle_panel(&mut self, name: &str) {
        if !["settings", "history", "bookmarks", "downloads", "extensions", "links", "stats", "setup", "memory"].contains(&name) {
            return;
        }
        if self.panel.as_deref() == Some(name) {
            self.panel = None;
            if name == "setup" {
                self.settings.setup_done = true; // left with Esc
                save_json("settings.json", &self.settings);
            }
        } else {
            self.panel = Some(name.to_string());
            if self.ui_hidden {
                self.ui_hidden = false;
                self.apply_layout();
            }
        }
        self.show_active();
        self.push_lists();
        self.push_state();
        if self.panel.as_deref() == Some("memory") {
            self.measure();
            self.push_mem();
            self.push_parts();
        }
        if self.panel.as_deref() == Some("extensions") {
            self.crx_refresh();
        }
    }

    // ---------------------------------------------------------- UI messages

    fn handle_ui(&mut self, raw: &str) {
        let Ok(v) = serde_json::from_str::<Value>(raw) else { return };
        let c = v["c"].as_str().unwrap_or("").to_string();
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        // any other command from the toolbar or a panel also closes the menu
        if c != "menu" {
            self.set_menu(false);
        }
        match c.as_str() {
            "menu" => self.set_menu(!self.menu),
            "menu_close" => {}
            "home_add" => {
                if let Some(t) = self.tabs.get(self.active) {
                    let (name, url) = (t.title.clone(), t.url.clone());
                    if url.starts_with("http") && self.home.len() < homepage::MAX_SITES && !self.home.iter().any(|h| h.url == url) {
                        let name = if name.is_empty() { host_of(&url) } else { name };
                        self.home.push(homepage::Site { name: name.chars().take(40).collect(), url, kind: "auto".into(), ..Default::default() });
                        self.home_changed();
                    }
                }
            }
            "setup_done" => {
                self.settings.setup_done = true;
                save_json("settings.json", &self.settings);
                self.close_panel();
                self.push_state();
            }
            "ready" => {
                self.ui_ready = true;
                self.push_state();
                self.measure();
                self.push_mem();
                let types: serde_json::Map<String, Value> =
                    sorting::TYPES.iter().map(|(k, l)| (k.to_string(), json!(l.split(' ').collect::<Vec<_>>()))).collect();
                let _ = self.ui.evaluate_script(&format!("rb.types={}", Value::Object(types)));
                self.push_dl();
                self.push_update();
                self.crx_refresh();
                if self.panel.is_some() {
                    let _ = self.ui.focus();
                }
            }
            "nav" => {
                let q = s("q");
                self.close_panel();
                let u = normalize(&q, ENGINES[self.settings.engine.min(3)].1);
                self.navigate(&u);
                self.push_state();
            }
            "back" => {
                self.close_panel();
                self.go_active("back");
                self.push_state();
            }
            "forward" => {
                self.close_panel();
                self.go_active("forward");
                self.push_state();
            }
            "reload" => {
                self.close_panel();
                self.go_active("reload");
                self.push_state();
            }
            "newtab" => self.new_tab(None, false, None),
            "incog" => self.new_tab(None, true, None),
            "switch" => {
                if let Some(id) = v["id"].as_u64() {
                    self.panel = None;
                    if let Some(i) = self.tabs.iter().position(|t| t.id == id) {
                        self.activate(i);
                    }
                    self.push_state();
                }
            }
            "close" => {
                if let Some(id) = v["id"].as_u64() {
                    self.close_tab(id);
                }
            }
            "group_new" => {
                if let Some(t) = v["tab"].as_u64() {
                    self.group_new(t, s("name"));
                }
            }
            "group_add" => {
                if let (Some(t), Some(g)) = (v["tab"].as_u64(), v["g"].as_u64()) {
                    if self.groups.iter().any(|x| x.id == g) {
                        if let Some(tab) = self.tabs.iter_mut().find(|x| x.id == t) {
                            tab.group = Some(g);
                        }
                    }
                    self.cleanup_groups();
                    self.push_state();
                }
            }
            "group_remove" => {
                if let Some(t) = v["tab"].as_u64() {
                    if let Some(tab) = self.tabs.iter_mut().find(|x| x.id == t) {
                        tab.group = None;
                    }
                    self.cleanup_groups();
                    self.push_state();
                }
            }
            "group_toggle" => {
                if let Some(g) = v["g"].as_u64() {
                    if let Some(x) = self.groups.iter_mut().find(|x| x.id == g) {
                        x.collapsed = !x.collapsed;
                    }
                    self.push_state();
                }
            }
            "group_close" => {
                if let Some(g) = v["g"].as_u64() {
                    let ids: Vec<u64> =
                        self.tabs.iter().filter(|t| t.group == Some(g)).map(|t| t.id).collect();
                    if ids.len() == self.tabs.len() {
                        self.new_tab(None, false, None);
                    }
                    for id in ids {
                        self.close_tab(id);
                    }
                }
            }
            "panel" => {
                let n = s("name");
                self.toggle_panel(&n);
            }
            "open" => {
                let u = s("url");
                self.close_panel();
                if u.starts_with("http://") || u.starts_with("https://") {
                    self.navigate(&u);
                }
                self.push_state();
            }
            "bookmark_toggle" => self.toggle_bookmark(),
            "bookmark_del" => {
                let u = s("url");
                self.bookmarks.retain(|b| b.url != u);
                self.data_dirty = true;
                self.push_lists();
                self.push_state();
            }
            "history_clear" => {
                self.history.clear();
                self.data_dirty = true;
                self.push_lists();
            }
            "history_del" => {
                let u = s("url");
                let t = v["time"].as_u64().unwrap_or(0);
                self.history.retain(|h| !(h.url == u && h.time == t));
                self.data_dirty = true;
                self.push_lists();
            }
            "dl_clear" => {
                self.downloads.retain(|d| d.state == "downloading" || d.state == "paused" || (d.engine && d.state != "done"));
                let kept: Vec<u64> = self.downloads.iter().map(|d| d.id).collect();
                self.shelf.retain(|x| kept.contains(x));
                self.set_shelf();
                self.push_dl();
                self.push_lists();
                self.push_state();
            }
            "dl_do" => {
                let a = s("a");
                self.dl_do(v["id"].as_u64().unwrap_or(0), &a, v["n"].as_u64().unwrap_or(0));
            }
            "dl_dir_pick" => {
                let mut d = rfd::FileDialog::new().set_title("Save downloads in");
                if !self.settings.dl_dir.is_empty() {
                    d = d.set_directory(&self.settings.dl_dir);
                }
                if let Some(p) = d.pick_folder() {
                    self.set_dl_dir(&s("kind"), p.to_string_lossy().to_string());
                }
            }
            "dl_dir_reset" => self.set_dl_dir(&s("kind"), String::new()),
            "dl_all" => self.dl_all(&s("a")),
            "dl_after" => {
                self.after = v["v"].as_u64().unwrap_or(0).min(2) as u8;
                self.after_work = false;
                self.power_at = None;
                self.set_shelf();
                self.push_dl();
                self.push_state();
            }
            "grab" => {
                if let Some(t) = self.tabs.get(self.active).filter(|t| !t.incognito && t.url.starts_with("http")) {
                    let what = if s("what") == "images" { "images" } else { "links" };
                    self.grab = Some(t.id);
                    let _ = t.webview.evaluate_script(&include_str!("../assets/grab.js").replace("__W__", what));
                }
            }
            "grab_add" => self.add_links(&v),
            "stats_clear" => {
                self.stats = stats::Stats { dirty: true, ..Default::default() };
                self.push_lists();
            }
            "dl_shelf_close" => self.close_shelf(),
            "popup_open" => self.popup_open(v["always"].as_bool().unwrap_or(false)),
            "popup_forget" => {
                let site = s("site");
                self.settings.popup_sites.retain(|x| *x != site);
                save_json("settings.json", &self.settings);
                self.update_cfg();
                self.push_state();
            }
            "open_tab" => {
                let u = s("url");
                if u.starts_with("http://") || u.starts_with("https://") {
                    self.open_tab(Some(u), v["incog"].as_bool().unwrap_or(false), None, true);
                }
            }
            "lens" => {
                let u = format!("https://lens.google.com/uploadbyurl?url={}", translate::encode(&s("url")));
                self.new_tab(Some(u), v["incog"].as_bool().unwrap_or(false), None);
            }
            "search_text" => {
                let u = format!("{}{}", ENGINES[self.settings.engine.min(3)].1, translate::encode(&s("q")));
                self.new_tab(Some(u), v["incog"].as_bool().unwrap_or(false), None);
            }
            "translate_text" => {
                let u = translate::google_text(&s("q"), &self.settings.translate_to);
                self.new_tab(Some(u), v["incog"].as_bool().unwrap_or(false), None);
            }
            "bookmark_url" => {
                let url = s("url");
                if url.starts_with("http") && !self.bookmarks.iter().any(|b| b.url == url) {
                    let title = self.tabs.iter().find(|t| t.url == url && !t.title.is_empty()).map(|t| t.title.clone());
                    self.bookmarks.insert(0, Bookmark { title: title.unwrap_or_else(|| host_of(&url)), url });
                    self.data_dirty = true;
                    self.push_lists();
                    self.push_state();
                }
            }
            "tab_reload" => {
                if let Some(t) = self.tabs.iter().find(|t| Some(t.id) == v["id"].as_u64() && !t.discarded) {
                    let _ = t.webview.evaluate_script("location.reload()");
                }
            }
            "tab_dup" => {
                if let Some(t) = self.tabs.iter().find(|t| Some(t.id) == v["id"].as_u64()) {
                    let (u, inc, g) = (t.url.clone(), t.incognito, t.group);
                    self.new_tab((!u.is_empty()).then_some(u), inc, g);
                }
            }
            "tab_mute" => {
                if let Some(t) = self.tabs.iter_mut().find(|t| Some(t.id) == v["id"].as_u64()) {
                    t.muted = !t.muted;
                    wvext::set_muted(&t.webview, t.muted);
                }
                self.push_state();
            }
            "tabs_close" => {
                let ids: Vec<u64> = v["ids"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect();
                for id in ids {
                    self.close_tab(id);
                }
            }
            "group_ask" => {
                // asks for a name in the toolbar view, which answers with group_new or group_rename
                let _ = self.ui.evaluate_script(&format!("rb.askGroup({},{})", v["tab"], v["g"]));
            }
            "group_rename" => {
                let n: String = s("name").trim().chars().take(24).collect();
                if let Some(g) = self.groups.iter_mut().find(|g| Some(g.id) == v["g"].as_u64()) {
                    if !n.is_empty() {
                        g.name = n;
                    }
                }
                self.push_state();
            }
            "dl_open" => self.dl_action(v["id"].as_u64().unwrap_or(0), false),
            "dl_show" => self.dl_action(v["id"].as_u64().unwrap_or(0), true),
            "set" => {
                let k = s("k");
                self.apply_setting(&k, &v["v"]);
            }
            "shield_site" => self.toggle_site_shield(),
            "clear_data" => {
                if let Some(t) = self.tabs.iter().find(|t| !t.incognito) {
                    let _ = t.webview.clear_all_browsing_data();
                }
            }
            "cleanup_now" => {
                self.run_gc();
                self.discard_idle(usize::MAX, 600);
                self.ui.evaluate_script("try{window.gc&&window.gc()}catch(e){}").ok();
            }
            "profile" => {
                let name = s("name");
                {
                    let st = &mut self.settings;
                    match name.as_str() {
                        "lean" => {
                            st.ram_limit_mb = 500;
                            st.heap_mb = 768;
                            st.low_memory = true;
                            st.auto_cleanup = true;
                            st.discard_minutes = 10;
                            st.video_quality = 720;
                            st.hard_limit = true;
                        }
                        "balanced" => {
                            st.ram_limit_mb = 0;
                            st.heap_mb = 0;
                            st.low_memory = false;
                            st.auto_cleanup = true;
                            st.discard_minutes = 0;
                            st.video_quality = 0;
                            st.hard_limit = false;
                        }
                        "performance" => {
                            st.ram_limit_mb = 0;
                            st.heap_mb = 0;
                            st.low_memory = false;
                            st.auto_cleanup = false;
                            st.discard_minutes = 0;
                            st.video_quality = 0;
                            st.cpu_limit = 100;
                            st.gpu = true;
                            st.hard_limit = false;
                        }
                        _ => return,
                    }
                }
                save_json("settings.json", &self.settings);
                self.update_cfg();
                self.push_state();
            }
            "drag" => {
                let _ = self.window.drag_window();
            }
            "win" => match s("a").as_str() {
                "min" => self.window.set_minimized(true),
                "max" => self.window.set_maximized(!self.window.is_maximized()),
                "close" => self.close_window(),
                _ => {}
            },
            "ext_toggle" => {
                let id = s("id");
                let on = v["on"].as_bool().unwrap_or(true);
                self.settings.ext_off.retain(|x| *x != id);
                if !on {
                    self.settings.ext_off.push(id);
                }
                save_json("settings.json", &self.settings);
                self.ext_ver += 1;
                if on {
                    self.apply_extensions_live();
                }
                self.push_lists();
            }
            "ext_remove" => {
                let id = s("id");
                if safe_rel(&id) && !id.contains('/') && !id.contains('\\') {
                    let _ = fs::remove_dir_all(ext_dir().join(&id));
                }
                self.reload_extensions();
                self.push_lists();
            }
            "ext_add_folder" => {
                if let Some(src) = rfd::FileDialog::new().set_title("Choose an extension folder").pick_folder() {
                    if src.join("manifest.json").exists() {
                        let base = slug(&src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
                        let id = unique_id(&base);
                        let _ = copy_dir(&src, &ext_dir().join(&id));
                    }
                }
                self.reload_extensions();
                self.apply_extensions_live();
                self.push_lists();
            }
            "ext_add_file" => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Choose a user script (.js) or style (.css)")
                    .add_filter("Script or style", &["js", "css"])
                    .pick_file()
                {
                    let _ = install_file(&path);
                }
                self.reload_extensions();
                self.apply_extensions_live();
                self.push_lists();
            }
            "ext_open_dir" => {
                #[cfg(windows)]
                {
                    let _ = std::process::Command::new("explorer").arg(ext_dir()).spawn();
                }
            }
            "ext_reload" => {
                self.reload_extensions();
                self.apply_extensions_live();
                self.push_lists();
            }
            "translate" => {
                self.close_panel();
                // on a Google-translated page the button goes back to the original
                if !self.tr_back() {
                    self.eval_active("window.__rbTr&&window.__rbTr()");
                }
                self.push_state();
            }
            "vol" => {
                let pct = v["v"].as_f64().unwrap_or(100.0).clamp(100.0, 600.0);
                if let Some(t) = self.tabs.get_mut(self.active) {
                    t.vol = pct / 100.0;
                    t.vol_no = false;
                    let _ = t.webview.evaluate_script(&format!("window.__rbVol&&window.__rbVol({})", t.vol));
                }
                self.push_state();
            }
            "crx_install" => self.crx_install(&s("q")),
            "crx_store" => {
                self.new_tab(Some("https://chromewebstore.google.com/".into()), false, None);
            }
            "crx_toggle" => self.crx_toggle(s("id"), v["on"].as_bool().unwrap_or(true)),
            "crx_remove" => self.crx_remove(s("id")),
            "crx_open" => {
                let id = s("id");
                if crx_installed().contains(&id) {
                    if let Some(u) = webstore::page_url(&id, &crx_dir().join(&id)) {
                        self.new_tab(Some(u), false, None);
                    }
                }
            }
            "restart" => self.restart(),
            "update_check" => self.check_update(),
            "wallpaper" => self.set_wallpaper(None, "", "", 0),
            // on the home page and not here: what it takes to unpack a picture goes with that page, while
            // the toolbar's page stays as long as Interust runs
            "wall_choose" => {
                self.close_panel();
                match self.tabs.iter().position(|t| t.url.is_empty() && !t.incognito) {
                    Some(i) => {
                        self.activate(i);
                        let _ = self.tabs[i].webview.evaluate_script("window.__rbEdit&&window.__rbEdit()");
                    }
                    None => {
                        self.wall_edit = true; // as soon as the page is there
                        self.new_tab(None, false, None);
                    }
                }
                self.push_state();
            }
            "hide" => {
                self.ui_hidden = !self.ui_hidden;
                self.panel = None;
                self.show_active();
                self.apply_layout();
                self.push_state();
            }
            "key" => {
                let k = s("k");
                self.handle_key(&k);
            }
            _ => {}
        }
    }

    fn handle_key(&mut self, cmd: &str) {
        self.set_menu(false);
        match cmd {
            "newtab" => self.new_tab(None, false, None),
            "incog" => self.new_tab(None, true, None),
            "reopen" => {
                if let Some(u) = self.closed.pop() {
                    self.new_tab(Some(u), false, None);
                }
            }
            "closetab" => {
                if let Some(t) = self.tabs.get(self.active) {
                    let id = t.id;
                    self.close_tab(id);
                }
            }
            "url" => {
                self.close_panel();
                if self.ui_hidden {
                    self.ui_hidden = false;
                    self.apply_layout();
                }
                let _ = self.ui.focus();
                let _ = self.ui.evaluate_script("rb.focusUrl()");
                self.push_state();
            }
            "history" | "downloads" | "bookmarks" | "settings" | "extensions" => self.toggle_panel(cmd),
            "bookmark" => self.toggle_bookmark(),
            "reload" | "hardreload" => {
                self.close_panel();
                self.go_active("reload");
                self.push_state();
            }
            "back" => {
                self.close_panel();
                self.go_active("back");
                self.push_state();
            }
            "forward" => {
                self.close_panel();
                self.go_active("forward");
                self.push_state();
            }
            "nexttab" => self.cycle_tab(1),
            "prevtab" => self.cycle_tab(-1),
            "fullscreen" => self.toggle_kiosk(),
            "devtools" => {
                if let Some(t) = self.tabs.get(self.active) {
                    t.webview.open_devtools();
                }
            }
            "zoomin" => self.zoom_step(1),
            "zoomout" => self.zoom_step(-1),
            "zoomreset" => {
                if let Some(t) = self.tabs.get(self.active) {
                    let host = host_of(&t.url);
                    if !host.is_empty() {
                        self.set_zoom(&host, 1.0);
                    }
                }
            }
            c if c.len() == 4 && c.starts_with("tab") => {
                if let Some(n) = c[3..].parse::<usize>().ok().filter(|n| (1..=9).contains(n)) {
                    self.goto_tab(n);
                }
            }
            _ => {}
        }
    }

    fn cycle_tab(&mut self, dir: i32) {
        let n = self.tabs.len() as i32;
        if n < 2 {
            return;
        }
        let idx = (self.active as i32 + dir).rem_euclid(n) as usize;
        self.panel = None;
        self.activate(idx);
        self.push_state();
    }

    /// Ctrl+1..8 jump to that tab, Ctrl+9 jumps to the last one.
    fn goto_tab(&mut self, n: usize) {
        if self.tabs.is_empty() {
            return;
        }
        let idx = if n == 9 { self.tabs.len() - 1 } else { n - 1 };
        if idx >= self.tabs.len() {
            return;
        }
        self.panel = None;
        self.activate(idx);
        self.push_state();
    }

    fn zoom_step(&mut self, dir: i32) {
        let Some(t) = self.tabs.get(self.active) else { return };
        let host = host_of(&t.url);
        if host.is_empty() {
            return;
        }
        let cur = self.zoom.get(&host).copied().unwrap_or(1.0);
        let mut idx = 7usize;
        let mut best = f64::MAX;
        for (i, z) in ZOOMS.iter().enumerate() {
            let d = (z - cur).abs();
            if d < best {
                best = d;
                idx = i;
            }
        }
        let ni = (idx as i32 + dir).clamp(0, ZOOMS.len() as i32 - 1) as usize;
        self.set_zoom(&host, ZOOMS[ni]);
    }

    fn set_zoom(&mut self, host: &str, z: f64) {
        if (z - 1.0).abs() < 0.001 {
            self.zoom.remove(host);
        } else {
            self.zoom.insert(host.to_string(), z);
        }
        save_json("zoom.json", &self.zoom);
        for t in &self.tabs {
            if !t.discarded && host_of(&t.url) == host {
                let _ = t.webview.zoom(z);
            }
        }
        self.push_state();
    }

    // ---------------------------------------------------------- three-dots menu

    /// The menu is a row of the UI view. The page moves down to make room, because a tab's
    /// webview covers everything the UI draws behind it.
    fn set_menu(&mut self, open: bool) {
        if self.menu != open {
            self.menu = open;
            self.apply_layout();
            self.push_state();
        }
    }

    // ---------------------------------------------------------- home page sites

    /// The list as JavaScript that is safe inside a <script> element.
    fn home_json(&self) -> String {
        json!(self.home).to_string().replace('<', "\\u003c")
    }

    fn home_changed(&mut self) {
        save_json("home.json", &self.home);
        let js = format!("window.__rbHome&&window.__rbHome({})", self.home_json());
        for t in self.tabs.iter().filter(|t| t.url.is_empty() && !t.discarded) {
            let _ = t.webview.evaluate_script(&js);
        }
        self.home_logos();
    }

    /// Fetch missing website logos in the background, once per address and run.
    fn home_logos(&mut self) {
        for s in &self.home {
            if s.kind == "auto" && s.img.is_empty() && self.home_tried.insert(s.url.clone()) {
                let (proxy, url) = (self.proxy.clone(), s.url.clone());
                std::thread::spawn(move || {
                    let img = homepage::fetch_logo(&url);
                    let _ = proxy.send_event(UserEvent::HomeLogo(url, img));
                });
            }
        }
    }

    fn on_home(&mut self, id: u64, raw: &str) {
        if !self.tabs.iter().any(|t| t.id == id && t.url.is_empty()) {
            return;
        }
        if raw == "wall!" {
            self.wall_sent = true; // the short way does not work on this computer
            return self.show_wallpaper(Some(id), false);
        }
        if raw == "wall?" {
            // read from the disk each time, so that the picture takes no memory in between
            return self.show_wallpaper(Some(id), false);
        }
        if let Some(img) = raw.strip_prefix("wall=") {
            return self.set_wallpaper(Some(id), img, "", 0);
        }
        if let Some((kind, (size, img))) = raw.strip_prefix("wallm=").and_then(|x| x.split_once('|')).and_then(|(k, x)| Some((k, x.split_once('|')?))) {
            return self.set_wallpaper(Some(id), img, kind, size.parse().unwrap_or(0));
        }
        if let Some(x) = raw.strip_prefix("walls=") {
            if let [wall, key, size, focus] = x.split('|').collect::<Vec<_>>()[..] {
                if wall == self.wall_id.to_string() && key == self.wall_key() {
                    self.small_wallpaper(id, key, size.parse().unwrap_or(0), focus == "1");
                }
            }
            return;
        }
        if let Some((n, b)) = raw.strip_prefix("wallp").and_then(|x| x.split_once(':')) {
            return self.wall_piece(n.parse().unwrap_or(u64::MAX), b);
        }
        if let Some((wall, n)) = raw.strip_prefix("wallv?").and_then(|x| x.split_once(':')) {
            if wall == self.wall_id.to_string() {
                self.send_piece(id, n.parse().unwrap_or(u64::MAX));
            }
            return;
        }
        if let Some(l) = homepage::parse(raw) {
            self.home = l;
            self.home_changed();
        }
    }

    /// The next piece of a moving wallpaper that the user has chosen.
    fn wall_piece(&mut self, n: u64, b64: &str) {
        let part = data_dir().join("wallpaper.part");
        if n == 0 {
            let _ = fs::remove_file(&part);
            self.wall_next = 0;
        }
        let b = webstore::unbase64(b64).filter(|b| n == self.wall_next && n <= homepage::MOVE_MAX / homepage::PIECE_IN && !b.is_empty());
        let ok = b.is_some_and(|b| fs::OpenOptions::new().create(true).append(true).open(&part).and_then(|mut f| f.write_all(&b)).is_ok());
        self.wall_next = if ok { n + 1 } else { u64::MAX }; // one lost piece, and the rest is of no use
    }

    /// `img`: the picture, or the still picture of a moving one that has just come in pieces.
    /// `from`: the home page on which it was chosen.
    fn set_wallpaper(&mut self, from: Option<u64>, img: &str, kind: &str, size: u64) {
        let (file, part, film) = (data_dir().join("wallpaper.txt"), data_dir().join("wallpaper.part"), data_dir().join("wallpaper.bin"));
        if !img.is_empty() && !homepage::is_wallpaper(img) {
            return;
        }
        if !kind.is_empty() {
            if !take_film(&part, &film, kind, size) {
                return;
            }
        } else {
            let _ = fs::remove_file(&film);
        }
        if img.is_empty() {
            let _ = fs::remove_file(file);
        } else if fs::write(file, img).is_err() {
            return;
        }
        self.wall_next = u64::MAX;
        self.wall_id += 1;
        self.settings.wallpaper = !img.is_empty();
        self.settings.wall_move = kind.into();
        self.settings.wall_made.clear();
        let _ = fs::remove_file(data_dir().join("wallpaper.small"));
        save_json("settings.json", &self.settings);
        // The engine keeps much of what a page once needed for unpacking pictures and videos. So every
        // home page that is open starts anew, in a process of its own, and the old ones end.
        let ids: Vec<u64> = self.tabs.iter().filter(|t| t.url.is_empty() && !t.discarded).map(|t| t.id).collect();
        for id in ids {
            self.renew_home(id, from.is_some());
        }
        self.push_state();
    }

    /// The quality that the user wants the moving wallpaper to have.
    fn wall_key(&self) -> String {
        format!("{}-{}", self.settings.wall_q, self.settings.wall_fps)
    }

    /// The home page has made the lighter film (its pieces have come in), or says that there is no need (size 0).
    fn small_wallpaper(&mut self, tab: u64, key: &str, size: u64, focus: bool) {
        self.wall_next = u64::MAX;
        let made = size > 0 && take_film(&data_dir().join("wallpaper.part"), &data_dir().join("wallpaper.small"), "video/webm", size);
        self.settings.wall_made = if made { key.into() } else { format!("!{key}") };
        save_json("settings.json", &self.settings);
        if made {
            self.wall_id += 1;
            // the page that did the work goes, and its memory with it
            self.renew_home(tab, focus);
            for id in self.tabs.iter().filter(|t| t.url.is_empty() && !t.discarded).map(|t| t.id).collect::<Vec<_>>() {
                self.show_wallpaper(Some(id), false);
            }
        }
        self.push_state();
    }

    /// Which film plays: its file, its name for the home page, its kind; and whether a lighter one is to be made.
    fn wall_film(&self) -> (PathBuf, &'static str, String, bool) {
        let (s, key) = (&self.settings, self.wall_key());
        let small = data_dir().join("wallpaper.small");
        // a GIF needs so much memory that it becomes a video in any case
        let plain = s.wall_move == "image/webp" || (key == "0-0" && s.wall_move != "image/gif");
        if !plain && s.wall_made == key && small.exists() {
            return (small, "small", "video/webm".into(), false);
        }
        (data_dir().join("wallpaper.bin"), "move", s.wall_move.clone(), !plain && s.wall_made != format!("!{key}"))
    }

    /// Puts a new page in the place of an open home page.
    fn renew_home(&mut self, id: u64, focus: bool) {
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return };
        self.next_id += 1;
        let new = self.next_id;
        wvext::close(&self.tabs[i].webview); // first, or the new page could be put into the same process
        if let Ok(wv) = self.make_webview(new, None, self.tabs[i].incognito, true) {
            self.tabs[i].id = new;
            self.tabs[i].webview = wv;
            self.show_active();
            if focus && i == self.active && self.panel.is_none() {
                let _ = self.tabs[i].webview.focus();
            }
            popups::closed(id);
        }
    }

    /// Only one piece is in memory at a time, and only when a home page asks for it.
    fn send_piece(&self, tab: u64, n: u64) {
        use std::io::Seek;
        let mut b = Vec::new();
        if let Some(at) = n.checked_mul(homepage::PIECE).filter(|at| *at < homepage::MOVE_MAX) {
            let _ = fs::File::open(self.wall_film().0).and_then(|mut f| {
                f.seek(std::io::SeekFrom::Start(at))?;
                f.take(homepage::PIECE).read_to_end(&mut b)
            });
        }
        if let Some(t) = self.tabs.iter().find(|t| t.id == tab) {
            let _ = t.webview.evaluate_script(&format!("window.__rbWallPart&&window.__rbWallPart({},{n},\"{}\")", self.wall_id, webstore::base64(&b)));
        }
    }

    /// The moving wallpaper stops while another program is in front or Interust is minimized.
    fn check_front(&mut self) {
        let on = front::is_front(self.hwnd());
        if on == self.focused {
            return;
        }
        self.focused = on;
        if self.settings.wall_move.is_empty() {
            return;
        }
        if let Some(t) = self.tabs.get(self.active).filter(|t| t.url.is_empty() && !t.discarded) {
            let _ = t.webview.evaluate_script(&format!("window.__rbWallPlay&&window.__rbWallPlay({on})"));
        }
    }

    /// For one home page, or for all that are open.
    fn show_wallpaper(&mut self, tab: Option<u64>, only_dim: bool) {
        let s = &self.settings;
        let mut o = json!({"dim": s.wall_dim});
        if !only_dim {
            let at = format!("http://{}.localhost/{}", homepage::WALL, self.wall_word);
            let n = self.wall_id;
            o["still"] = if !s.wallpaper {
                json!("")
            } else if self.wall_sent {
                json!(fs::read_to_string(data_dir().join("wallpaper.txt")).ok().filter(|s| homepage::is_wallpaper(s)).unwrap_or_default())
            } else {
                json!(format!("{at}/still?{n}"))
            };
            if s.wallpaper && s.wall_play && !s.wall_move.is_empty() && !system::battery_saver() {
                let (file, name, kind, make) = self.wall_film();
                let len = fs::metadata(file).map_or(0, |m| m.len());
                if len > 0 {
                    o["move"] = json!({"id": n, "k": kind, "n": len.div_ceil(homepage::PIECE), "src": format!("{at}/{name}?{n}")});
                    if make {
                        o["move"]["make"] = json!({"key": self.wall_key(), "q": s.wall_q, "fps": s.wall_fps});
                    }
                }
            }
        }
        let edit = if std::mem::take(&mut self.wall_edit) { "window.__rbEdit&&window.__rbEdit();" } else { "" };
        let js = format!("window.__rbWall&&(window.__rbWall({o}),window.__rbWallPlay({}));{edit}", self.focused);
        for t in self.tabs.iter().filter(|t| t.url.is_empty() && !t.discarded && tab.map_or(true, |id| id == t.id)) {
            let _ = t.webview.evaluate_script(&js);
        }
    }

    fn on_home_logo(&mut self, url: String, img: Option<String>) {
        let Some(img) = img else { return };
        for s in self.home.iter_mut().filter(|s| s.kind == "auto" && s.url == url) {
            s.img = img.clone();
        }
        self.home_tried.remove(&url);
        self.home_changed();
    }

    // ---------------------------------------------------------- translation

    fn on_tr_ask(&mut self, id: u64, raw: &str) {
        let Some((r, q)) = translate::parse_request(raw) else { return };
        if self.settings.ms_key.is_empty() {
            return;
        }
        if self.tr_active >= 8 {
            self.tr_reply(id, &r, Err("busy".into()));
            return;
        }
        self.tr_active += 1;
        let (proxy, to) = (self.proxy.clone(), self.settings.translate_to.clone());
        let (key, region) = (self.settings.ms_key.clone(), self.settings.ms_region.clone());
        std::thread::spawn(move || {
            let res = translate::translate(&key, &region, &to, &q);
            let _ = proxy.send_event(UserEvent::TrDone(id, r, res));
        });
    }

    fn tr_back(&mut self) -> bool {
        let Some(t) = self.tabs.get_mut(self.active) else { return false };
        if !host_of(&t.url).ends_with(".translate.goog") {
            return false;
        }
        let u = translate::original(&t.url).unwrap_or_else(|| t.tr_from.clone());
        if u.is_empty() {
            return false;
        }
        t.tr_seen.insert(u.clone());
        self.navigate(&u);
        true
    }

    fn on_tr_page(&mut self, id: u64, text: String, auto: bool) {
        let to = self.settings.translate_to.clone();
        // only the tab the user is looking at, unless the user chose automatic translation
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return };
        if auto {
            if self.settings.translate != 2 || self.tabs[i].incognito {
                return;
            }
        } else if i != self.active {
            return;
        }
        if !text.trim().is_empty() {
            self.open_from(id, translate::google_text(text.trim(), &to));
            return;
        }
        let u = self.tabs[i].url.clone();
        if !(u.starts_with("http://") || u.starts_with("https://")) || host_of(&u).ends_with(".translate.goog") {
            return;
        }
        if !self.tabs[i].tr_seen.insert(u.clone()) && auto {
            return;
        }
        let _ = self.tabs[i].webview.load_url(&translate::google_page(&u, &to));
        self.tabs[i].tr_from = u;
    }

    fn tr_reply(&self, id: u64, r: &str, res: Result<Vec<String>, String>) {
        let (out, err) = match res {
            Ok(v) => (json!(v), Value::Null),
            Err(e) => (Value::Null, json!(e)),
        };
        if let Some(t) = self.tabs.iter().find(|t| t.id == id) {
            let _ = t.webview.evaluate_script(&format!(
                "window.__rbTrDone&&window.__rbTrDone({},{},{})",
                json!(r),
                out,
                err
            ));
        }
    }

    // ---------------------------------------------------------- Chrome Web Store

    fn crx_install(&mut self, input: &str) {
        let Some(id) = webstore::parse_id(input) else {
            message_box("Add extension", "Paste a Chrome Web Store link or a 32-letter extension ID.");
            return;
        };
        if self.crx_busy {
            return;
        }
        self.crx_busy = true;
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let ver = wry::webview_version().unwrap_or_else(|_| "130.0.0.0".into());
            let res = webstore::download(&id, &ver)
                .and_then(|crx| webstore::unpack(&crx, &id, &crx_staging()));
            let _ = proxy.send_event(UserEvent::CrxReady(res));
        });
    }

    /// Downloaded and unpacked: ask the user, then hand the folder to WebView2.
    fn on_crx_ready(&mut self, res: Result<webstore::Package, String>) {
        let p = match res {
            Ok(p) => p,
            Err(e) => {
                self.crx_busy = false;
                message_box("Extension not installed", &e);
                return;
            }
        };
        // Chrome allows tab capture only after a click on a real toolbar icon, which WebView2 lacks.
        let warn = if p.access.iter().any(|a| a == "tabCapture") {
            "WARNING: this extension captures tab sound or video, which cannot work in this browser. \
             To make sound louder, use the speaker button in the toolbar instead.\n\n"
        } else {
            ""
        };
        let answer = rfd::MessageDialog::new()
            .set_title("Add extension?")
            .set_description(format!("{warn}{}", webstore::question(&p)))
            .set_buttons(rfd::MessageButtons::YesNo)
            .show();
        let dest = crx_dir().join(&p.id);
        let moved = answer == rfd::MessageDialogResult::Yes && {
            let _ = fs::remove_dir_all(&dest);
            fs::rename(&p.staged, &dest).is_ok()
        };
        if !moved {
            let _ = fs::remove_dir_all(&p.staged);
            self.crx_busy = false;
            return;
        }
        let proxy = self.proxy.clone();
        chrome_ext::add(&self.ui, &dest, move |r| {
            let _ = proxy.send_event(UserEvent::CrxAdded(p.id, p.name, r));
        });
    }

    fn on_crx_added(&mut self, id: String, name: String, r: Result<(), String>) {
        self.crx_busy = false;
        match r {
            Ok(()) => message_box("Extension added", &format!("\"{name}\" was added. Reload open pages to use it.")),
            Err(e) => {
                let _ = fs::remove_dir_all(crx_dir().join(&id));
                message_box("Extension not installed", &format!("WebView2 could not load \"{name}\":\n{e}"));
            }
        }
        self.crx_refresh();
    }

    fn crx_refresh(&self) {
        let proxy = self.proxy.clone();
        chrome_ext::list(&self.ui, move |l| {
            let _ = proxy.send_event(UserEvent::CrxState(l));
        });
    }

    fn crx_changed(&self) -> impl FnOnce() + 'static {
        let proxy = self.proxy.clone();
        move || {
            let _ = proxy.send_event(UserEvent::CrxChanged);
        }
    }

    fn crx_toggle(&mut self, id: String, on: bool) {
        if !crx_installed().contains(&id) {
            return;
        }
        if self.crx_loaded.contains_key(&id) {
            chrome_ext::set_enabled(&self.ui, id, on, self.crx_changed());
        } else if on {
            // the folder is there but the profile forgot it (e.g. its data folder was deleted)
            let changed = self.crx_changed();
            chrome_ext::add(&self.ui, &crx_dir().join(&id), move |r| {
                if let Err(e) = r {
                    message_box("Extension not loaded", &e);
                }
                changed();
            });
        }
    }

    fn crx_remove(&mut self, id: String) {
        if !crx_installed().contains(&id) {
            return;
        }
        let dir = crx_dir().join(&id);
        let changed = self.crx_changed();
        chrome_ext::remove(&self.ui, id, move || {
            let _ = fs::remove_dir_all(dir);
            changed();
        });
    }

    // ---------------------------------------------------------- extensions

    fn reload_extensions(&mut self) {
        self.extensions = load_extensions();
        self.ext_ver += 1;
    }

    fn apply_extensions_live(&self) {
        for t in &self.tabs {
            self.extensions_into(t);
        }
    }

    /// Into a page that is already open. The address is checked here: a page that runs could trick
    /// the check inside the script and read what is meant for another site.
    fn extensions_into(&self, t: &Tab) {
        if t.incognito || t.discarded {
            return;
        }
        for e in &self.extensions {
            if !self.settings.ext_off.contains(&e.id) && e.matches.iter().any(|m| bridge::fits(m, &t.url)) {
                let _ = t.webview.evaluate_script(&ext_script(e));
            }
        }
    }

    fn toggle_bookmark(&mut self) {
        let Some(t) = self.tabs.get(self.active) else { return };
        if !(t.url.starts_with("http://") || t.url.starts_with("https://")) {
            return;
        }
        let (url, title) = (t.url.clone(), t.title.clone());
        if self.bookmarks.iter().any(|b| b.url == url) {
            self.bookmarks.retain(|b| b.url != url);
        } else {
            self.bookmarks.insert(0, Bookmark { url, title });
        }
        self.data_dirty = true;
        self.push_lists();
        self.push_state();
    }

    fn toggle_site_shield(&mut self) {
        let host = match self.tabs.get(self.active) {
            Some(t) => host_of(&t.url),
            None => return,
        };
        if host.is_empty() {
            return;
        }
        if let Some(i) = self.settings.shield_off_hosts.iter().position(|h| *h == host) {
            self.settings.shield_off_hosts.remove(i);
        } else {
            self.settings.shield_off_hosts.push(host);
        }
        save_json("settings.json", &self.settings);
        self.update_cfg();
        self.push_state();
        self.eval_active("location.reload()");
    }

    fn dl_action(&mut self, id: u64, show: bool) {
        let Some(d) = self.downloads.iter().find(|d| d.id == id) else { return };
        if d.state != "done" {
            return;
        }
        let path = d.path.clone();
        #[cfg(windows)]
        {
            let mut cmd = std::process::Command::new("explorer");
            use std::os::windows::process::CommandExt;
            if show {
                // explorer wants the quotes around the path only
                cmd.raw_arg(format!("/select,\"{path}\""));
            } else {
                // always in quotes: explorer takes a comma in a name for the start of an option
                cmd.raw_arg(format!("\"{path}\""));
            }
            let _ = cmd.spawn();
        }
        #[cfg(not(windows))]
        {
            let _ = (show, path);
        }
    }

    // ---------------------------------------------------------- settings

    fn apply_setting(&mut self, k: &str, v: &Value) {
        {
            let s = &mut self.settings;
            let b = v.as_bool();
            let n = v.as_u64();
            match k {
                "engine" => {
                    if let Some(n) = n {
                        if (n as usize) < ENGINES.len() {
                            s.engine = n as usize;
                        }
                    }
                }
                "on_close" => s.on_close = n.unwrap_or(0).min(2) as u8,
                "calm_gpu" => s.calm_gpu = b.unwrap_or(s.calm_gpu),
                "gpu" => s.gpu = b.unwrap_or(s.gpu),
                "hard_limit" => s.hard_limit = b.unwrap_or(s.hard_limit),
                "low_memory" => s.low_memory = b.unwrap_or(s.low_memory),
                "auto_cleanup" => s.auto_cleanup = b.unwrap_or(s.auto_cleanup),
                "shields" => s.shields = b.unwrap_or(s.shields),
                "block_ads" => s.block_ads = b.unwrap_or(s.block_ads),
                "block_trackers" => s.block_trackers = b.unwrap_or(s.block_trackers),
                "block_fingerprint" => s.block_fingerprint = b.unwrap_or(s.block_fingerprint),
                "clear_cookies_on_exit" => s.clear_cookies_on_exit = b.unwrap_or(s.clear_cookies_on_exit),
                "wall_play" => s.wall_play = b.unwrap_or(s.wall_play),
                "wall_q" => s.wall_q = n.filter(|n| [0, 1080, 720, 480].contains(n)).unwrap_or(0) as u16,
                "wall_fps" => s.wall_fps = n.filter(|n| [0, 60, 30, 24, 15].contains(n)).unwrap_or(0) as u8,
                "wall_dim" => s.wall_dim = n.unwrap_or(30).min(90) as u8,
                "safe_sites" => s.safe_sites = b.unwrap_or(s.safe_sites),
                "auto_update" => s.auto_update = b.unwrap_or(s.auto_update),
                "block_popups" => s.block_popups = b.unwrap_or(s.block_popups),
                "heap_mb" => {
                    s.heap_mb = match n.unwrap_or(0) {
                        0 => 0,
                        x => x.clamp(512, 8192) as u32,
                    }
                }
                "ram_limit_mb" => s.ram_limit_mb = n.unwrap_or(0).min(16384) as u32,
                "discard_minutes" => s.discard_minutes = n.unwrap_or(0).min(1440) as u32,
                "cpu_limit" => s.cpu_limit = (n.unwrap_or(100) as u32).clamp(10, 100),
                "video_quality" => {
                    let q = n.unwrap_or(0) as u32;
                    s.video_quality = if [0, 360, 480, 720, 1080].contains(&q) { q } else { 0 };
                }
                "block_scripts" => s.block_scripts = n.unwrap_or(0).min(2) as u8,
                "cookies" => s.cookies = n.unwrap_or(0).min(2) as u8,
                "translate" => s.translate = n.unwrap_or(0).min(2) as u8,
                "dl_fast" => s.dl_fast = b.unwrap_or(s.dl_fast),
                "dl_sort" => s.dl_sort = b.unwrap_or(s.dl_sort),
                "dl_max" => s.dl_max = n.unwrap_or(4).min(20) as u32,
                "dl_sched" => s.dl_sched = b.unwrap_or(s.dl_sched),
                "dl_from" => s.dl_from = n.unwrap_or(60).min(1439) as u32,
                "dl_to" => s.dl_to = n.unwrap_or(420).min(1439) as u32,
                "dl_conns" => s.dl_conns = (n.unwrap_or(8) as u32).clamp(1, 16),
                "dl_limit_kb" => s.dl_limit_kb = n.unwrap_or(0).min(1_000_000) as u32,
                "ms_key" | "ms_region" => {
                    let x: String = v.as_str().unwrap_or("").chars().filter(char::is_ascii_alphanumeric).take(128).collect();
                    if k == "ms_key" {
                        s.ms_key = x;
                    } else {
                        s.ms_region = x.to_lowercase();
                    }
                }
                "translate_to" => {
                    if let Some(x) = v.as_str() {
                        if LANGS.contains(&x) {
                            s.translate_to = x.to_string();
                        }
                    }
                }
                "theme" => {
                    if let (Some(bg), Some(tx), Some(ac)) =
                        (v["bg"].as_str(), v["text"].as_str(), v["accent"].as_str())
                    {
                        if hex(bg).is_some() && hex(tx).is_some() && hex(ac).is_some() {
                            s.theme = Theme { bg: bg.into(), text: tx.into(), accent: ac.into() };
                        }
                    }
                }
                _ => return,
            }
        }
        save_json("settings.json", &self.settings);
        self.update_cfg();
        if k == "on_close" {
            self.session.clear();
            if self.settings.on_close > 0 {
                self.save_session(false);
            } else {
                let _ = fs::remove_file(data_dir().join("session.json"));
            }
        }
        if k == "wall_dim" {
            self.show_wallpaper(None, true);
        }
        if ["wall_play", "wall_q", "wall_fps"].contains(&k) {
            self.show_wallpaper(None, false);
        }
        if k == "theme" {
            // new tab pages that are already open
            let js = format!("window.__rbTheme&&window.__rbTheme({})", json!(theme_css(&self.settings.theme)));
            for t in self.tabs.iter().filter(|t| t.url.is_empty() && !t.discarded) {
                let _ = t.webview.evaluate_script(&js);
            }
        }
        if k == "cpu_limit" {
            self.tick_cpu();
        }
        if k.starts_with("dl_") {
            self.set_fast_min();
            let o = self.eng_opts();
            self.engine.write(&o);
            wvext::set_download_dirs(self.dirs());
            self.pump();
        }
        self.push_state();
    }

    fn update_cfg(&mut self) {
        popup_rules(&self.settings);
        self.cfg_ver += 1;
        let j = cfg_json(&self.settings, self.seed);
        if let Ok(mut g) = self.cfg.lock() {
            *g = j.clone();
        }
        let js = format!("window.__rbSet&&window.__rbSet({})", j);
        for t in &self.tabs {
            if !t.discarded {
                let _ = t.webview.evaluate_script(&js);
            }
        }
    }

    fn restart(&mut self) {
        self.save_session(true);
        self.shutdown();
        self.exit = true;
        if let Some(update::State::Ready(r)) = &self.update {
            if update::install(r, true) {
                return;
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                // raw_arg: Rust would escape the inner quotes as \" which cmd.exe does not understand.
                let _ = std::process::Command::new("cmd")
                    .raw_arg(format!("/C \"ping 127.0.0.1 -n 3 >nul & start \"\" \"{}\" {AGAIN}\"", exe.display()))
                    .creation_flags(0x0800_0000)
                    .spawn();
            }
            #[cfg(not(windows))]
            {
                let _ = std::process::Command::new(exe).spawn();
            }
        }
    }

    fn shutdown(&mut self) {
        self.save_data();
        self.save_dls();
        save_json("stats.json", &self.stats);
        self.engine.close();
        if self.settings.clear_cookies_on_exit {
            self.settings.clear_pending = true;
        }
        save_json("settings.json", &self.settings);
    }

    fn save_data(&mut self) {
        save_json("history.json", &self.history);
        save_json("bookmarks.json", &self.bookmarks);
        self.data_dirty = false;
    }

    // ---------------------------------------------------------- page events

    /// The page that is shown now, by the web engine's own word.
    fn on_url(&mut self, id: u64, u: String) {
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return };
        if self.tabs[i].discarded {
            return;
        }
        if u.starts_with("chrome-error:") {
            return; // the page that did not open keeps its address
        }
        let shown = bridge::shown(&u);
        if self.tabs[i].url != shown {
            self.tabs[i].url = shown;
            if i == self.active {
                self.last_nav = Instant::now();
                self.cleaned = false;
            }
            self.push_state();
        }
    }

    fn on_title(&mut self, id: u64, title: String) {
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return };
        // a page may set a title of any length, as often as it likes
        let title: String = title.chars().take(300).collect();
        if self.tabs[i].discarded || self.tabs[i].title == title {
            return;
        }
        self.tabs[i].title = title.clone();
        if !self.tabs[i].incognito && !title.is_empty() {
            let u = self.tabs[i].url.clone();
            self.add_history(&u, &title);
        }
        if i == self.active {
            self.last_nav = Instant::now();
            self.cleaned = false;
        }
        self.push_state();
    }

    fn add_history(&mut self, url: &str, title: &str) {
        if !(url.starts_with("http://") || url.starts_with("https://")) || url.len() > 4000 {
            return;
        }
        let t = now();
        if let Some(last) = self.history.last_mut() {
            if last.url == url {
                last.title = title.to_string();
                last.time = t;
                self.data_dirty = true;
                return;
            }
        }
        self.history.push(HistoryItem { url: url.into(), title: title.into(), time: t });
        if self.history.len() > 3000 {
            self.history.drain(0..500);
        }
        self.data_dirty = true;
    }

    /// A page finished loading: if settings changed since this tab was created, refresh
    /// the page's live shield settings.
    fn on_loaded(&mut self, id: u64) {
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return };
        if self.tabs[i].discarded {
            return;
        }
        // an address that was opened but led to no page of its own (a download, no answer)
        if let Ok(u) = self.tabs[i].webview.url() {
            self.on_url(id, u);
        }
        if self.tabs[i].url.is_empty() {
            let _ = self.tabs[i]
                .webview
                .evaluate_script(&format!("window.__rbHome&&window.__rbHome({})", self.home_json()));
        }
        // per-site zoom
        let host = host_of(&self.tabs[i].url);
        let z = self.zoom.get(&host).copied().unwrap_or(1.0);
        let _ = self.tabs[i].webview.zoom(z);
        // a new page starts at normal volume, so give it this tab's boost again
        self.tabs[i].vol_no = false;
        if self.tabs[i].vol > 1.0 {
            let _ = self.tabs[i]
                .webview
                .evaluate_script(&format!("window.__rbVol&&window.__rbVol({})", self.tabs[i].vol));
        }
        // shield settings changed since this tab was created
        if self.tabs[i].baked_ver != self.cfg_ver {
            let j = self.cfg.lock().map(|g| g.clone()).unwrap_or_default();
            let _ = self.tabs[i]
                .webview
                .evaluate_script(&format!("window.__rbSet&&window.__rbSet({})", j));
        }
        // extensions installed or enabled since this tab was created
        if self.tabs[i].baked_ext_ver != self.ext_ver && !self.tabs[i].incognito {
            self.extensions_into(&self.tabs[i]);
        }
    }

    fn on_fullscreen(&mut self, id: u64, on: bool) {
        if self.tabs.get(self.active).map(|t| t.id) != Some(id) || on == self.fullscreen {
            return;
        }
        self.fullscreen = on;
        // A page that fills the screen can paint a browser with any address in it, so the first time
        // the browser says whose page it is. The page cannot cover this.
        let site = popups::site(&host_of(&self.tabs[self.active].url)).to_string();
        self.fs_note = on && self.fs_seen.insert(site.clone());
        if self.fs_note {
            let p = self.proxy.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(3500));
                let _ = p.send_event(UserEvent::FsNoteOver);
            });
        }
        let _ = self.ui.evaluate_script(&format!("rb.fs({})", if self.fs_note { json!(site) } else { Value::Null }));
        self.sync_window_fs();
        self.apply_layout();
    }

    fn sync_window_fs(&self) {
        let on = self.fullscreen || self.kiosk;
        frame::full(on);
        self.window.set_fullscreen(if on {
            Some(Fullscreen::Borderless(None))
        } else {
            None
        });
    }

    /// F11: whole-window fullscreen with the toolbar hidden.
    fn toggle_kiosk(&mut self) {
        self.kiosk = !self.kiosk;
        self.panel = None;
        self.show_active();
        self.sync_window_fs();
        self.apply_layout();
        self.push_state();
    }

    /// A page asks for a new window.
    fn on_popup(&mut self, src: u64, url: String) {
        let page = self.tabs.iter().find(|t| t.id == src).map(|t| t.url.clone()).unwrap_or_default();
        let from_extension = url.starts_with("chrome-extension://") && page.starts_with("chrome-extension://");
        if !(url.starts_with("http://") || url.starts_with("https://") || from_extension) {
            return;
        }
        match popups::popup(src, &page, &url) {
            popups::Say::Link => {
                popups::fresh(self.next_id + 1, &page, false);
                self.open_from(src, url);
            }
            popups::Say::Open(strict) => {
                // many windows from one click
                if self.settings.shields && self.settings.block_popups && self.last_popup.elapsed() < Duration::from_millis(1500) {
                    return;
                }
                self.last_popup = Instant::now();
                popups::fresh(self.next_id + 1, &page, strict);
                self.open_from(src, url);
            }
            popups::Say::Wait => self.wait_popup(src, url, true),
            popups::Say::Ad => self.popup_blocked(src, url, true),
        }
    }

    /// Opens an address in a new tab next to what tab `src` belongs to.
    fn open_from(&mut self, src: u64, url: String) {
        let (inc, grp, opener) = self
            .tabs
            .iter()
            .find(|t| t.id == src)
            .map(|t| (t.incognito, t.group, t.url.clone()))
            .unwrap_or((false, None, String::new()));
        self.new_tab(Some(url), inc, grp);
        if let Some(t) = self.tabs.last_mut() {
            t.opener = opener;
        }
    }

    fn wait_popup(&mut self, tab: u64, url: String, popup: bool) {
        if self.waiting.len() >= 8 {
            return;
        }
        self.waiting.push((tab, url, popup, Instant::now()));
        let p = self.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(250));
            let _ = p.send_event(UserEvent::PopupCheck);
        });
    }

    fn check_popups(&mut self) {
        let (due, later) = std::mem::take(&mut self.waiting).into_iter().partition(|w: &(u64, String, bool, Instant)| w.3.elapsed() >= Duration::from_millis(240));
        self.waiting = later;
        for (tab, url, popup, _) in due {
            if !popups::has_link(tab, &url) {
                self.popup_blocked(tab, url, popup);
            } else if popup {
                self.on_popup(tab, url);
            } else if let Some(t) = self.tabs.iter().find(|t| t.id == tab) {
                popups::wanted(tab, &url);
                let _ = t.webview.load_url(&url);
            }
        }
    }

    /// A tab was about to leave for an ad.
    fn on_nav_stopped(&mut self, id: u64, url: String) {
        let Some(t) = self.tabs.iter().find(|t| t.id == id) else {
            // the tab is still being made
            return self.popup_blocked(id, url, false);
        };
        if popups::is_fresh(id) {
            // a popup that turned out to be an ad: back to the page it came from
            let opener = t.opener.clone();
            let back = self.tabs.iter().find(|t| t.id != id && !opener.is_empty() && t.url == opener).map(|t| t.id);
            let was_open = self.tabs.get(self.active).is_some_and(|t| t.id == id);
            let closed = self.closed.len();
            if self.tabs.len() > 1 {
                self.close_tab(id);
                self.closed.truncate(closed); // Ctrl+Shift+T should not bring an ad back
                if let Some(i) = back.and_then(|b| self.tabs.iter().position(|t| t.id == b)).filter(|_| was_open) {
                    self.activate(i);
                }
                self.push_state();
            }
            self.popup_blocked(back.unwrap_or(id), url, true);
        } else if popups::listed(&host_of(&url)) {
            self.popup_blocked(id, url, false);
        } else {
            self.wait_popup(id, url, false);
        }
    }

    fn popup_blocked(&mut self, tab: u64, url: String, popup: bool) {
        let page = self.tabs.iter().find(|t| t.id == tab).map(|t| t.url.clone()).unwrap_or_default();
        let say = json!({"to": host_of(&url), "from": popups::site(&host_of(&page)), "url": url, "popup": popup});
        self.blocked = Some((tab, page, url, popup));
        let _ = self.ui.evaluate_script(&format!("rb.blocked({say})"));
    }

    /// The buttons of the notice: open it after all, and maybe always for this site.
    fn popup_open(&mut self, always: bool) {
        let Some((tab, page, url, popup)) = self.blocked.take() else { return };
        let site = popups::site(&host_of(&page)).to_string();
        if always && !site.is_empty() && !self.settings.popup_sites.contains(&site) {
            self.settings.popup_sites.push(site);
            save_json("settings.json", &self.settings);
            self.update_cfg();
        }
        match self.tabs.iter().find(|t| t.id == tab) {
            Some(t) if !popup => {
                popups::wanted(tab, &url);
                let _ = t.webview.load_url(&url);
            }
            _ => self.open_from(tab, url),
        }
    }

    fn on_download(&mut self, i: wvext::DlInfo) {
        if i.state == "canceled" {
            self.dl_forget(i.id);
            return;
        }
        let name = PathBuf::from(&i.path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "download".into());
        let k = match self.downloads.iter().position(|d| d.id == i.id) {
            // WebView2 has nothing more to say about a file that the helper took over
            Some(k) if self.downloads[k].engine && !i.engine => return,
            Some(k) => k,
            None if i.engine => return, // cancelled meanwhile
            None => {
                self.downloads.insert(
                    0,
                    Download {
                        id: i.id, name: String::new(), url: i.url.clone(), path: String::new(), state: String::new(),
                        time: now(), got: 0, total: 0, speed: 0.0, can_resume: false, incog: i.incog,
                        engine: false, note: String::new(), new_link: false, page: String::new(), limit: 0,
                        later: false, fresh: false, moved: 0, secs: 0.0,
                        sample: (Instant::now(), i.got),
                    },
                );
                0
            }
        };
        let d = &mut self.downloads[k];
        let changed = d.state != i.state;
        let secs = d.sample.0.elapsed().as_secs_f64();
        if changed {
            d.speed = 0.0;
            d.sample = (Instant::now(), i.got);
        } else if secs > 0.2 {
            let s = (i.got - d.sample.1).max(0) as f64 / secs;
            d.speed = if d.speed > 0.0 { d.speed * 0.8 + s * 0.2 } else { s };
            if i.state == "downloading" {
                d.moved += (i.got - d.sample.1).max(0) as u64;
                d.secs += secs;
            }
            d.sample = (Instant::now(), i.got);
        }
        if !i.path.is_empty() {
            d.name = name;
            d.path = i.path;
            d.fresh = false;
        }
        d.got = i.got;
        d.total = i.total;
        d.state = i.state.into();
        d.can_resume = i.can_resume;
        d.note = i.note;
        d.new_link = i.new_link;
        if changed && i.state == "downloading" && !self.shelf.contains(&i.id) {
            self.shelf.insert(0, i.id);
        }
        if changed && !i.incog && (i.state == "done" || i.state == "failed") {
            let (day, _) = system::local_now();
            if i.state == "done" {
                self.stats.done(&day, &host_of(&d.url), d.total.max(d.got).max(0) as u64, d.moved, d.secs);
            } else {
                self.stats.fail(&day);
            }
        }
        self.set_shelf();
        if changed {
            self.push_dl();
            self.shelf_at = Instant::now();
            self.save_dls();
            self.push_state();
        } else if !self.minimized && self.dl_pushed.elapsed() > Duration::from_millis(1000) {
            self.dl_pushed = Instant::now();
            self.push_dl();
        }
    }

    fn dl_forget(&mut self, id: u64) {
        self.downloads.retain(|d| d.id != id);
        self.shelf.retain(|x| *x != id);
        if self.refresh == Some(id) {
            self.refresh = None;
            self.set_fast_min();
        }
        self.set_shelf();
        self.save_dls();
        self.push_dl();
        self.push_state();
    }

    // ---------------------------------------------------------- fast downloads (the helper)

    /// Small files are quicker without a helper. With a speed limit it takes nearly all of them,
    /// since only it can hold to one; while a download waits for a new link, any file may be it.
    fn set_fast_min(&self) {
        let s = &self.settings;
        wvext::set_fast_min(if !s.dl_fast {
            0
        } else if self.refresh.is_some() {
            1
        } else if s.dl_limit_kb > 0 {
            256 * 1024
        } else {
            5_000_000
        });
    }

    fn eng_opts(&self) -> dlhelper::Cmd {
        dlhelper::Cmd::Opts { limit: self.settings.dl_limit_kb as u64 * 1000, conns: self.settings.dl_conns }
    }

    fn eng_send(&mut self, cmd: dlhelper::Cmd) {
        let (opts, proxy) = (self.eng_opts(), self.proxy.clone());
        self.engine.send(&cmd, opts, move |gen, v| {
            let _ = proxy.send_event(UserEvent::Eng(gen, v));
        });
    }

    fn on_offer(&mut self, tab: u64, o: wvext::Offer) {
        if !self.downloads.iter().any(|d| d.id == o.op && d.state == "downloading") {
            return;
        }
        let page = if o.page.starts_with("http") {
            o.page
        } else {
            self.tabs.iter().find(|t| t.id == tab).map(|t| t.opener.clone()).unwrap_or_default()
        };
        let waiting = self.refresh.and_then(|id| self.downloads.iter().find(|d| d.id == id && d.total == o.total));
        let (id, path, got, limit, mode) = match waiting {
            Some(d) => (d.id, d.path.clone(), d.got, d.limit, dlhelper::Mode::Refresh),
            None => (o.op, o.path, 0, 0, dlhelper::Mode::New),
        };
        self.offers.insert(id, (o.op, o.url.clone(), page.clone()));
        self.eng_send(dlhelper::Cmd::Start(Box::new(dlhelper::Start {
            id,
            op: o.op,
            referer: engine::referer(&page, &o.url),
            url: o.url,
            path: path.into(),
            size: o.total.max(0) as u64,
            got: got.max(0) as u64,
            mime: o.mime,
            agent: o.agent,
            cookies: o.cookies,
            mode,
            limit,
        })));
    }

    fn on_engine(&mut self, gen: u64, v: Option<Value>) {
        if gen != self.engine.gen {
            return;
        }
        let Some(v) = v else {
            // it ended without being asked to
            self.engine.close();
            self.offers.clear();
            let lost: Vec<u64> = self
                .downloads
                .iter()
                .filter(|d| d.engine && (d.state == "downloading" || d.state == "waiting"))
                .map(|d| d.id)
                .collect();
            for id in lost {
                self.dl_local(id, "failed", "The download helper stopped.");
            }
            return;
        };
        let id = v["id"].as_u64().unwrap_or(0);
        match v["e"].as_str().unwrap_or("") {
            "accept" => {
                let Some((op, url, page)) = self.offers.remove(&id) else { return };
                let refreshed = id != op;
                if !wvext::give_up(op) {
                    // WebView2 finished first, or the user cancelled
                    self.engine.write(&if refreshed {
                        dlhelper::Cmd::Stop { id }
                    } else {
                        let path = self.downloads.iter().find(|d| d.id == id).map(|d| d.path.clone());
                        dlhelper::Cmd::Drop { id, path: path.unwrap_or_default().into() }
                    });
                    return;
                }
                if refreshed {
                    self.dl_forget(op);
                    self.refresh = None;
                    self.set_fast_min();
                }
                if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
                    d.engine = true;
                    d.url = url;
                    d.page = page;
                    d.speed = 0.0;
                }
                let max = self.settings.dl_max as usize;
                if max > 0 && self.dl_running() > max {
                    self.engine.write(&dlhelper::Cmd::Stop { id });
                    self.dl_local(id, "queued", "");
                }
                self.save_dls();
            }
            "reject" => {
                // WebView2 simply goes on with its download
                if let Some((op, ..)) = self.offers.remove(&id) {
                    if op != id {
                        if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
                            d.note = "That was a different file.".into();
                        }
                        self.push_dl();
                    }
                }
            }
            "up" => {
                let state = match v["state"].as_str().unwrap_or("") {
                    "downloading" => "downloading",
                    "waiting" => "waiting",
                    "done" => "done",
                    "paused" => "paused",
                    _ => "failed",
                };
                self.on_download(wvext::DlInfo {
                    id,
                    path: v["path"].as_str().unwrap_or("").to_string(),
                    got: v["got"].as_i64().unwrap_or(0),
                    total: v["total"].as_i64().unwrap_or(0),
                    state,
                    can_resume: true,
                    engine: true,
                    note: v["note"].as_str().unwrap_or("").to_string(),
                    new_link: v["new_link"].as_bool().unwrap_or(false),
                    ..Default::default()
                });
                if state != "downloading" {
                    self.pump();
                }
            }
            _ => {}
        }
    }

    /// A state of a helper's download that the browser decides itself.
    fn dl_local(&mut self, id: u64, state: &'static str, note: &str) {
        let Some(d) = self.downloads.iter().find(|d| d.id == id) else { return };
        self.on_download(wvext::DlInfo {
            id,
            path: if d.fresh { String::new() } else { d.path.clone() },
            got: d.got,
            total: d.total,
            state,
            can_resume: true,
            engine: true,
            note: note.into(),
            ..Default::default()
        });
    }

    /// A button or menu item of a download.
    fn dl_do(&mut self, id: u64, what: &str, n: u64) {
        let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) else { return };
        if !d.engine {
            if what == "cancel" && d.state == "failed" {
                self.dl_forget(id);
            }
            wvext::control(id, what);
            return;
        }
        match what {
            "pause" => {
                self.engine.write(&dlhelper::Cmd::Stop { id });
                self.dl_local(id, "paused", "");
                self.pump();
            }
            "resume" => {
                d.later = false;
                self.dl_local(id, "queued", "");
                self.pump();
            }
            // now, whatever the number of downloads
            "now" => {
                d.later = false;
                self.dl_start(id);
            }
            "later" => {
                d.later = true;
                self.engine.write(&dlhelper::Cmd::Stop { id });
                self.dl_local(id, "queued", "");
                self.pump();
            }
            "cancel" => {
                let path = PathBuf::from(&d.path);
                if self.engine.running() {
                    self.engine.write(&dlhelper::Cmd::Drop { id, path });
                } else {
                    dlhelper::remove_parts(&path);
                }
                self.dl_forget(id);
                self.pump();
            }
            "limit" => {
                d.limit = n;
                self.engine.write(&dlhelper::Cmd::Limit { id, limit: n });
                self.push_dl();
                self.save_dls();
            }
            "newlink" => {
                d.note = "Start the same download again on its page.".into();
                let page = d.page.clone();
                self.refresh = Some(id);
                self.set_fast_min();
                self.push_dl();
                if page.starts_with("http") {
                    self.new_tab(Some(page), false, None);
                }
            }
            _ => {}
        }
    }

    fn dl_running(&self) -> usize {
        self.downloads.iter().filter(|d| d.engine && (d.state == "downloading" || d.state == "waiting")).count()
    }

    fn dl_start(&mut self, id: u64) {
        let Some(url) = self.downloads.iter().find(|d| d.id == id).map(|d| d.url.clone()) else { return };
        self.dl_local(id, "downloading", "");
        let proxy = self.proxy.clone();
        wvext::identity(&self.ui, &url, move |c, agent| {
            let _ = proxy.send_event(UserEvent::DlGo(id, c, agent));
        });
    }

    fn later_hours(&self) -> bool {
        let s = &self.settings;
        s.dl_sched && sorting::in_hours(system::local_now().1, s.dl_from, s.dl_to)
    }

    /// Start waiting downloads, oldest first, while there is room.
    fn pump(&mut self) {
        let (max, open) = (self.settings.dl_max as usize, self.later_hours());
        let room = if max == 0 { usize::MAX } else { max.saturating_sub(self.dl_running()) };
        let next: Vec<u64> = self
            .downloads
            .iter()
            .rev()
            .filter(|d| d.state == "queued" && (!d.later || open))
            .take(room)
            .map(|d| d.id)
            .collect();
        for id in next {
            self.dl_start(id);
        }
    }

    fn dl_all(&mut self, what: &str) {
        let ids: Vec<(u64, bool)> = self
            .downloads
            .iter()
            .filter(|d| match what {
                "pause" => ["downloading", "waiting", "queued"].contains(&d.state.as_str()) && !(d.later && d.state == "queued"),
                "resume" => d.engine && d.can_resume && (d.state == "paused" || d.state == "failed"),
                _ => d.state == "queued" && d.later,
            })
            .map(|d| (d.id, d.engine))
            .collect();
        for (id, engine) in ids {
            if !engine {
                wvext::control(id, "pause");
                continue;
            }
            if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
                d.later = false;
            }
            if what == "pause" {
                self.engine.write(&dlhelper::Cmd::Stop { id });
                self.dl_local(id, "paused", "");
            } else {
                self.dl_local(id, "queued", "");
            }
        }
        if what != "pause" {
            self.pump();
        }
    }

    // ---------------------------------------------------------- many links

    /// A page's answer to "Download links on this page". Only the tab that was asked is heard.
    fn on_grabbed(&mut self, tab: u64, raw: &str) {
        if self.grab.take() != Some(tab) || raw.len() > 4_000_000 {
            return;
        }
        let Ok(v) = serde_json::from_str::<Value>(raw) else { return };
        let items: Vec<&Value> = v["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|x| x[0].as_str().is_some_and(|u| u.starts_with("http://") || u.starts_with("https://")))
            .take(2000)
            .collect();
        let page = self.tabs.iter().find(|t| t.id == tab).map(|t| t.url.clone()).unwrap_or_default();
        let g = json!({"page": page, "what": if v["what"] == "images" { "images" } else { "links" }, "items": items});
        if self.panel.as_deref() != Some("links") {
            self.toggle_panel("links");
        }
        let _ = self.ui.evaluate_script(&format!("rb.grab({g})"));
    }

    fn add_links(&mut self, v: &Value) {
        let (later, page) = (v["later"].as_bool().unwrap_or(false), v["page"].as_str().unwrap_or("").to_string());
        let (dirs, normal) = (self.dirs(), wvext::default_dir(&self.ui));
        for x in v["urls"].as_array().into_iter().flatten().take(2000) {
            let (url, hint) = (x[0].as_str().unwrap_or(""), x[1].as_str().unwrap_or(""));
            let busy = |d: &Download| d.url == url && d.engine && d.state != "done";
            if !(url.starts_with("http://") || url.starts_with("https://")) || self.downloads.iter().any(busy) {
                continue;
            }
            let name = sorting::name_in(url);
            self.downloads.insert(
                0,
                Download {
                    id: wvext::new_id(), path: dirs.folder(&name, hint, &normal).to_string_lossy().to_string(), name,
                    url: url.into(), state: "queued".into(), time: now(), got: 0, total: 0, speed: 0.0, can_resume: true,
                    incog: false, engine: true, note: String::new(), new_link: false, page: page.clone(), limit: 0,
                    later, fresh: true, moved: 0, secs: 0.0, sample: (Instant::now(), 0),
                },
            );
        }
        self.save_dls();
        if self.panel.as_deref() != Some("downloads") {
            self.toggle_panel("downloads");
        }
        self.pump();
        self.push_dl();
    }

    fn on_dl_go(&mut self, id: u64, cookies: Vec<dlhelper::Cookie>, agent: String) {
        let Some(d) = self.downloads.iter().find(|d| d.id == id && d.engine && d.state == "downloading") else { return };
        let start = dlhelper::Start {
            id,
            referer: engine::referer(&d.page, &d.url),
            url: d.url.clone(),
            path: d.path.clone().into(),
            size: d.total.max(0) as u64,
            got: d.got.max(0) as u64,
            agent,
            cookies,
            mode: if d.fresh { dlhelper::Mode::Direct } else { dlhelper::Mode::Resume },
            limit: d.limit,
            ..Default::default()
        };
        self.eng_send(dlhelper::Cmd::Start(Box::new(start)));
    }

    /// Unfinished downloads survive a restart.
    fn save_dls(&self) {
        let l: Vec<engine::Saved> = self
            .downloads
            .iter()
            .filter(|d| d.engine && d.state != "done")
            .map(|d| engine::Saved {
                id: d.id,
                name: d.name.clone(),
                url: d.url.clone(),
                path: d.path.clone(),
                page: d.page.clone(),
                got: d.got,
                total: d.total,
                time: d.time,
                limit: d.limit,
                note: d.note.clone(),
                new_link: d.new_link,
                running: d.state == "downloading" || d.state == "waiting",
                failed: d.state == "failed",
                later: d.later && d.state == "queued",
                fresh: d.fresh,
                video: None,
            })
            .collect();
        save_json("downloads.json", &l);
    }

    fn load_dls(&mut self) {
        let l: Vec<engine::Saved> = load_json("downloads.json");
        wvext::first_id(l.iter().map(|d| d.id).max().unwrap_or(0) + 1);
        let mut old = false;
        for d in l {
            if d.video.is_some() {
                // its unfinished pieces are of no use without the video tools
                if !d.path.is_empty() {
                    let _ = fs::remove_dir_all(PathBuf::from(&d.path).join(format!(".interust-video-{}-{}", d.time, d.id)));
                }
                old = true;
                continue;
            }
            if d.running {
                self.shelf.push(d.id);
            }
            self.downloads.push(Download {
                id: d.id,
                name: d.name,
                url: d.url,
                path: d.path,
                state: if d.failed { "failed" } else if d.later { "queued" } else { "paused" }.into(),
                time: d.time,
                got: d.got,
                total: d.total,
                speed: 0.0,
                can_resume: true,
                incog: false,
                engine: true,
                note: d.note,
                new_link: d.new_link,
                page: d.page,
                limit: d.limit,
                later: d.later,
                fresh: d.fresh,
                moved: 0,
                secs: 0.0,
                sample: (Instant::now(), d.got),
            });
        }
        if old {
            self.save_dls();
        }
        // yt-dlp and ffmpeg, which version 0.9 fetched for videos
        let tools = data_dir().join("tools");
        if tools.join("have.json").exists() || tools.join("log.txt").exists() {
            std::thread::spawn(move || {
                let _ = fs::remove_dir_all(tools);
            });
        }
        self.set_fast_min();
        self.set_shelf();
    }

    /// Show the download bar while it has something in it.
    fn set_shelf(&mut self) {
        let open = !self.shelf.is_empty() || self.power_at.is_some();
        if open != self.shelf_open {
            self.shelf_open = open;
            self.apply_layout();
        }
    }

    fn close_shelf(&mut self) {
        self.shelf.clear();
        self.set_shelf();
        self.push_dl();
    }

    fn dirs(&self) -> sorting::Dirs {
        let s = &self.settings;
        sorting::Dirs { base: s.dl_dir.clone(), by_type: s.dl_sort, own: s.dl_dirs.clone() }
    }

    /// `kind` empty: the folder for everything. `dir` empty: back to the normal one.
    fn set_dl_dir(&mut self, kind: &str, dir: String) {
        if kind.is_empty() {
            self.settings.dl_dir = dir;
        } else if dir.is_empty() {
            self.settings.dl_dirs.remove(kind);
        } else if sorting::TYPES.iter().any(|t| t.0 == kind) {
            self.settings.dl_dirs.insert(kind.into(), dir);
        }
        wvext::set_download_dirs(self.dirs());
        save_json("settings.json", &self.settings);
        self.push_state();
        self.push_lists();
    }

    fn push_dl(&self) {
        if self.ui_ready {
            // the whole list only while it is on screen; it can be hundreds long
            let full = self.panel.as_deref() == Some("downloads");
            let rank = |d: &Download| match d.state.as_str() {
                "downloading" | "waiting" => 0,
                "failed" => 1,
                "paused" => 2,
                "queued" => 3,
                _ => 4,
            };
            let mut bar: Vec<&Download> =
                self.shelf.iter().filter_map(|id| self.downloads.iter().find(|d| d.id == *id)).collect();
            bar.sort_by_key(|d| rank(d));
            let (n, bar) = (bar.len(), &bar[..bar.len().min(3)]);
            let all = if full { json!(self.downloads) } else { Value::Null };
            let _ = self.ui.evaluate_script(&format!("rb.dl({},{},{})", json!(bar), n, all));
        }
    }

    // ---------------------------------------------------------- performance

    fn measure(&mut self) {
        // only who started whom; everything else would be asked of every program on the computer
        self.sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_memory());
        let me = std::process::id();
        let pids = descendants(&self.sys, me);
        let mut total = 0u64;
        for p in pids.iter().chain(std::iter::once(&me)) {
            // Private working set is the number Task Manager shows. Plain working set
            // counts shared memory once per process and badly overstates the total.
            total += match private_ws_bytes(*p) {
                Some(b) => b,
                None => self.sys.process(Pid::from_u32(*p)).map(|pr| pr.memory()).unwrap_or(0),
            };
        }
        self.mem_mb = total / 1_048_576;
        self.pids = pids;
    }

    /// The number in the toolbar, taken apart: what the memory is used for, the biggest first.
    fn push_parts(&mut self) {
        let me = std::process::id();
        let all: Vec<Pid> = self.pids.iter().map(|p| Pid::from_u32(*p)).collect();
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&all),
            false,
            ProcessRefreshKind::nothing().with_memory().with_cmd(UpdateKind::OnlyIfNotSet),
        );
        let mut parts: Vec<(&str, u64, u32)> = Vec::new();
        for p in self.pids.iter().chain(std::iter::once(&me)) {
            let proc_ = self.sys.process(Pid::from_u32(*p));
            let bytes = private_ws_bytes(*p).or(proc_.map(|p| p.memory())).unwrap_or(0);
            let cmd: Vec<String> = proc_.map(|p| p.cmd().iter().map(|a| a.to_string_lossy().to_string()).collect()).unwrap_or_default();
            let what = if *p == me { "app" } else { part_of(&cmd) };
            match parts.iter_mut().find(|x| x.0 == what) {
                Some(x) => (x.1, x.2) = (x.1 + bytes, x.2 + 1),
                None => parts.push((what, bytes, 1)),
            }
        }
        parts.sort_by_key(|x| std::cmp::Reverse(x.1));
        if self.ui_ready {
            let _ = self.ui.evaluate_script(&format!("rb.parts({})", json!(parts)));
        }
    }

    /// The engine's processes that may be slowed down or trimmed. Never the graphics process: it
    /// holds the pictures that Windows' window manager waits for, and a graphics driver that is kept
    /// waiting can take the whole screen down.
    fn tame_pids(&mut self) -> Vec<u32> {
        let all: Vec<Pid> = self.pids.iter().map(|p| Pid::from_u32(*p)).collect();
        self.sys.refresh_processes_specifics(ProcessesToUpdate::Some(&all), false, ProcessRefreshKind::nothing().with_cmd(UpdateKind::OnlyIfNotSet));
        all.iter()
            .filter(|p| {
                let cmd: Vec<String> = self.sys.process(**p).map(|p| p.cmd().iter().map(|a| a.to_string_lossy().to_string()).collect()).unwrap_or_default();
                !matches!(part_of(&cmd), "gpu" | "other")
            })
            .map(|p| p.as_u32())
            .collect()
    }

    fn tick_cpu(&mut self) {
        self.measure();
        apply_cpu_limit(&self.tame_pids(), self.settings.cpu_limit);
        self.cpu_applied = self.settings.cpu_limit;
    }

    fn run_gc(&mut self) {
        for t in &self.tabs {
            if !t.discarded {
                let _ = t.webview.evaluate_script("window.__rbGc&&window.__rbGc()");
            }
        }
        self.last_gc = Instant::now();
    }

    /// Put up to `max` background tabs that have been idle for `min_secs` to sleep.
    fn discard_idle(&mut self, max: usize, min_secs: u64) {
        let mut idx: Vec<usize> = (0..self.tabs.len())
            .filter(|&i| {
                let t = &self.tabs[i];
                i != self.active
                    && !t.discarded
                    && !t.url.is_empty()
                    && t.last_active.elapsed() > Duration::from_secs(min_secs)
            })
            .collect();
        idx.sort_by_key(|&i| self.tabs[i].last_active);
        for i in idx.into_iter().take(max) {
            self.tabs[i].discarded = true;
            let _ = self.tabs[i].webview.load_url("about:blank");
        }
        self.push_state();
    }

    fn tick(&mut self) {
        self.measure();
        self.check_minimized();
        self.check_front();
        if self.panel.as_deref() == Some("memory") {
            self.push_parts();
        }

        if self.settings.cpu_limit < 100 || self.cpu_applied < 100 {
            apply_cpu_limit(&self.tame_pids(), self.settings.cpu_limit);
            self.cpu_applied = self.settings.cpu_limit;
        }

        if self.settings.auto_cleanup {
            let settled = self.last_nav.elapsed() > Duration::from_secs(6);
            if (settled && !self.cleaned) || self.last_gc.elapsed() > Duration::from_secs(300) {
                self.run_gc();
                self.cleaned = true;
            }
        }

        if self.settings.ram_limit_mb > 0 && self.mem_mb > self.settings.ram_limit_mb as u64 {
            self.over_ticks += 1;
            self.run_gc();
            self.discard_idle(1, 60);
            if self.last_trim.elapsed() > Duration::from_secs(45)
                && (self.over_ticks >= 3 || self.mem_mb * 10 > self.settings.ram_limit_mb as u64 * 11)
            {
                trim_working_set(&self.tame_pids());
                self.last_trim = Instant::now();
            }
            if self.over_ticks >= 3 {
                // Still over the limit: ask the page to drop to a lower video quality.
                self.eval_active("window.__rbLean&&window.__rbLean()");
            }
            if self.settings.hard_limit
                && self.over_ticks >= 12
                && self.last_hard.elapsed() > Duration::from_secs(180)
            {
                // Last resort: reload the page to release all of its memory.
                self.eval_active(RELOAD_JS);
                self.last_hard = Instant::now();
                self.over_ticks = 0;
            }
        } else {
            self.over_ticks = 0;
        }
        if self.settings.discard_minutes > 0 {
            self.discard_idle(usize::MAX, self.settings.discard_minutes as u64 * 60);
        }

        // the hours for "download later" begin and end
        if self.settings.dl_sched && !self.later_hours() {
            let over: Vec<u64> = self
                .downloads
                .iter()
                .filter(|d| d.engine && d.later && (d.state == "downloading" || d.state == "waiting"))
                .map(|d| d.id)
                .collect();
            for id in over {
                self.engine.write(&dlhelper::Cmd::Stop { id });
                self.dl_local(id, "queued", "");
            }
        }
        self.pump();

        if self.settings.auto_update && Instant::now() >= self.update_at {
            self.check_update();
        }

        let active = self.downloads.iter().any(|d| d.state == "downloading" || d.state == "waiting");
        let to_come = self.downloads.iter().any(|d| d.state == "queued" && (!d.later || self.settings.dl_sched));
        if (active || to_come) != self.awake {
            self.awake = active || to_come;
            system::keep_awake(self.awake);
        }
        if self.after > 0 {
            self.after_work |= active;
            if active || to_come {
                if self.power_at.take().is_some() {
                    self.set_shelf();
                    self.push_state();
                }
            } else if let Some(t) = self.power_at {
                if t.elapsed() >= Duration::from_secs(60) {
                    if self.after == 2 {
                        system::shut_down();
                    }
                    self.shutdown();
                    self.exit = true;
                }
            } else if self.after_work {
                self.power_at = Some(Instant::now());
                self.show_window(); // the countdown can be stopped there
                self.set_shelf();
                self.push_dl();
                self.push_state();
            }
        }
        if self.settings.on_close > 0 {
            self.save_session(false);
        }
        if self.stats.dirty {
            self.stats.dirty = false;
            save_json("stats.json", &self.stats);
        }

        // nothing left to download: let the helper go, and its memory with it
        if self.engine.running()
            && self.offers.is_empty()
            && !self.downloads.iter().any(|d| d.engine && (d.state == "downloading" || d.state == "waiting"))
        {
            self.engine.close();
        }

        // the download bar leaves by itself once everything in it is finished
        if self.shelf_open
            && self.shelf_at.elapsed() > Duration::from_secs(10)
            && self.downloads.iter().filter(|d| self.shelf.contains(&d.id)).all(|d| d.state == "done")
        {
            self.close_shelf();
        }

        if self.data_dirty {
            self.save_data();
        }
        self.push_mem();
    }

    // ---------------------------------------------------------- pushing state to the UI

    fn push_mem(&self) {
        if self.ui_ready {
            let _ = self.ui.evaluate_script(&format!("rb.mem({})", self.mem_mb));
        }
    }

    fn push_state(&self) {
        if !self.ui_ready || self.tabs.is_empty() {
            return;
        }
        let t = &self.tabs[self.active];
        let host = host_of(&t.url);
        let zoom_pct = (self.zoom.get(&host).copied().unwrap_or(1.0) * 100.0).round() as i64;
        let tabs: Vec<Value> = self
            .tabs
            .iter()
            .map(|t| {
                json!({"id": t.id, "title": t.title, "url": t.url, "incog": t.incognito,
                       "group": t.group, "discarded": t.discarded, "muted": t.muted})
            })
            .collect();
        let groups: Vec<Value> = self
            .groups
            .iter()
            .map(|g| json!({"id": g.id, "name": g.name, "color": g.color, "collapsed": g.collapsed}))
            .collect();
        let mut theme = serde_json::Map::new();
        for (k, v) in theme_vars(&self.settings.theme) {
            theme.insert(k.to_string(), Value::String(v));
        }
        let st = json!({
            "tabs": tabs,
            "groups": groups,
            "active": t.id,
            "panel": self.panel.clone().unwrap_or_default(),
            "url": t.url,
            "incog": t.incognito,
            "starred": !t.url.is_empty() && self.bookmarks.iter().any(|b| b.url == t.url),
            "hidden": self.ui_hidden,
            "zoom": zoom_pct,
            "vol": (t.vol * 100.0).round() as i64,
            "vol_no": t.vol_no,
            "shield_off": self.settings.shield_off_hosts.contains(&host),
            "restart": build_args(&self.settings) != self.startup_args,
            "settings": self.settings,
            "theme": theme,
            "menu": self.menu,
            "after": self.after,
            "power": self.power_at.map(|t| 60u64.saturating_sub(t.elapsed().as_secs())),
            "pinned": self.home.iter().any(|h| h.url == t.url),
            "can_pin": t.url.starts_with("http") && self.home.len() < homepage::MAX_SITES,
            "dl_active": self.downloads.iter().filter(|d| d.state == "downloading").count(),
        });
        let _ = self.ui.evaluate_script(&format!("rb.state({})", st));
    }

    fn push_lists(&self) {
        if !self.ui_ready {
            return;
        }
        let hist: Vec<&HistoryItem> = self.history.iter().rev().take(500).collect();
        let exts: Vec<Value> = self
            .extensions
            .iter()
            .map(|e| {
                json!({"id": e.id, "name": e.name, "version": e.version, "description": e.description,
                       "matches": e.matches, "enabled": !self.settings.ext_off.contains(&e.id)})
            })
            .collect();
        let chrome: Vec<Value> = crx_installed()
            .iter()
            .filter_map(|id| {
                let dir = crx_dir().join(id);
                let (name, version) = webstore::describe(&dir)?;
                Some(json!({"id": id, "name": name, "version": version,
                            "enabled": self.crx_loaded.get(id).copied().unwrap_or(false),
                            "page": webstore::page_url(id, &dir).is_some()}))
            })
            .collect();
        let stats = if self.panel.as_deref() == Some("stats") { json!(self.stats) } else { Value::Null };
        let j = json!({"stats": stats, "history": hist, "bookmarks": self.bookmarks, "downloads": self.downloads,
                       "extensions": exts, "chrome": chrome});
        let _ = self.ui.evaluate_script(&format!("rb.lists({})", j));
    }

    // ---------------------------------------------------------- event dispatch

    fn on_event(&mut self, ev: UserEvent) {
        match ev {
            UserEvent::Ui(m) => self.handle_ui(&m),
            UserEvent::Url(id, u) => self.on_url(id, u),
            UserEvent::Title(id, t) => self.on_title(id, t),
            UserEvent::Fullscreen(id, on) => self.on_fullscreen(id, on),
            UserEvent::Home(id, raw) => self.on_home(id, &raw),
            UserEvent::HomeLogo(url, img) => self.on_home_logo(url, img),
            UserEvent::PageClick => self.set_menu(false),
            UserEvent::TrBack(id) => {
                if self.tabs.get(self.active).map(|t| t.id) == Some(id) {
                    self.tr_back();
                }
            }
            UserEvent::TrPage(id, text, auto) => self.on_tr_page(id, text, auto),
            UserEvent::TrAsk(id, raw) => self.on_tr_ask(id, &raw),
            UserEvent::TrDone(id, r, res) => {
                self.tr_active = self.tr_active.saturating_sub(1);
                self.tr_reply(id, &r, res);
            }
            UserEvent::Vol(id, ok) => {
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                    t.vol_no = !ok;
                    self.push_state();
                }
            }
            UserEvent::PageKey(id, k) => {
                if self.tabs.get(self.active).is_some_and(|t| t.id == id) {
                    self.handle_key(&k)
                }
            }
            UserEvent::NewTabFrom(id, u) => self.on_popup(id, u),
            UserEvent::NavStopped(id, u) => self.on_nav_stopped(id, u),
            UserEvent::PopupCheck => self.check_popups(),
            UserEvent::Front => self.check_front(),
            UserEvent::FsNoteOver => {
                self.fs_note = false;
                let _ = self.ui.evaluate_script("rb.fs(null)");
                self.apply_layout();
            }
            UserEvent::Update(s) => self.on_update(s),
            UserEvent::Dl(i) => self.on_download(i),
            UserEvent::DlOffer(tab, o) => self.on_offer(tab, *o),
            UserEvent::DlGo(id, c, agent) => self.on_dl_go(id, c, agent),
            UserEvent::Eng(gen, v) => self.on_engine(gen, v),
            UserEvent::Grabbed(id, l) => self.on_grabbed(id, &l),
            UserEvent::Loaded(id) => self.on_loaded(id),
            UserEvent::Tick => self.tick(),
            UserEvent::Restore => self.restore_one(),
            UserEvent::Tray(a) => match a {
                tray::Act::Open => self.show_window(),
                tray::Act::NewTab => {
                    self.show_window();
                    self.new_tab(None, false, None);
                }
                tray::Act::Quit => self.quit(),
            },
            UserEvent::CrxRequest(link) => self.crx_install(&link),
            UserEvent::CrxReady(res) => self.on_crx_ready(res),
            UserEvent::CrxAdded(id, name, r) => self.on_crx_added(id, name, r),
            UserEvent::CrxChanged => self.crx_refresh(),
            UserEvent::CrxState(l) => {
                self.crx_loaded = l.into_iter().collect();
                if !self.crx_checked {
                    self.crx_checked = true;
                    for id in crx_installed() {
                        if !self.crx_loaded.contains_key(&id) {
                            let changed = self.crx_changed();
                            chrome_ext::add(&self.ui, &crx_dir().join(&id), move |_| changed());
                        }
                    }
                }
                self.push_lists();
            }
        }
    }
}

// ============================================================ main

fn main() {
    if std::env::args().nth(1).as_deref() == Some(engine::ARG) {
        return dlhelper::run();
    }
    // there is no console to show a crash, so it is written down
    let normal = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let _ = fs::write(data_dir().join("crash.txt"), format!("Interust {}\r\n{p}\r\n", env!("CARGO_PKG_VERSION")));
        normal(p);
    }));
    // Windows 11 has the web engine; on Windows 10 it may be missing
    if wry::webview_version().is_err() && !get_webview2() {
        return;
    }
    if let Err(e) = start() {
        message_box("Interust could not start", &format!("The web engine of Windows (WebView2) did not start.\n\n{e}"));
    }
}

/// Offer Microsoft's own installer of the web engine. True: it is there now.
fn get_webview2() -> bool {
    const PAGE: &str = "https://developer.microsoft.com/microsoft-edge/webview2/";
    let yes = rfd::MessageDialog::new()
        .set_title("Interust")
        .set_description("Interust needs Microsoft Edge WebView2, the free web engine of Windows. It is missing on this computer.\n\nDownload and install it from Microsoft now?")
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        == rfd::MessageDialogResult::Yes;
    if !yes {
        return false;
    }
    let get = || -> Result<(), String> {
        let r = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(20))
            .timeout_read(Duration::from_secs(60))
            .https_only(true)
            .build()
            .get("https://go.microsoft.com/fwlink/p/?LinkId=2124703")
            .call()
            .map_err(|_| "Microsoft's website could not be reached.".to_string())?;
        let mut b = Vec::new();
        std::io::Read::read_to_end(&mut std::io::Read::take(r.into_reader(), 50_000_000), &mut b).map_err(|e| e.to_string())?;
        if !b.starts_with(b"MZ") {
            return Err("Microsoft's website gave an unexpected answer.".into());
        }
        // a new folder: the setup would also load libraries that something else left beside it
        let dir = std::env::temp_dir().join(format!("interust-{}", bridge::secret()));
        fs::create_dir(&dir).map_err(|e| e.to_string())?;
        let file = dir.join("MicrosoftEdgeWebview2Setup.exe");
        fs::write(&file, b).map_err(|e| e.to_string())?;
        // it shows its own progress window
        let done = std::process::Command::new(&file).arg("/install").status();
        let _ = fs::remove_file(&file);
        let _ = fs::remove_dir(&dir);
        done.map_err(|e| e.to_string())?;
        wry::webview_version().map(|_| ()).map_err(|_| "The installation was not finished.".to_string())
    };
    match get() {
        Ok(()) => true,
        Err(e) => {
            message_box("Interust", &format!("{e}\n\nYou can also install WebView2 yourself from:\n{PAGE}"));
            false
        }
    }
}

/// The toolbar's page has loaded.
static UI_THERE: AtomicBool = AtomicBool::new(false);

/// Given to the program when it starts itself anew.
const AGAIN: &str = "--again";

fn start() -> wry::Result<()> {
    // a second one would write over the settings of the first; that one shows its window instead
    if !tray::only_one(std::env::args().any(|a| a == AGAIN)) {
        return Ok(());
    }
    use_fixed_profile();
    let mut settings: Settings = load_json("settings.json");
    if settings.heap_mb > 0 && settings.heap_mb < 512 {
        settings.heap_mb = 512; // older builds allowed caps that are too small for YouTube
    }
    seed_extensions(&mut settings);
    let args = build_args(&settings);
    let _ = ARGS.set(args.clone());

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let icon = Icon::from_rgba(ICON_RGBA.to_vec(), 64, 64).ok();
    let window = WindowBuilder::new()
        .with_title("Interust")
        .with_window_icon(icon)
        .with_decorations(false)
        .with_inner_size(tao::dpi::LogicalSize::new(1280.0, 800.0))
        .build(&event_loop)
        .unwrap();

    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(1);
    popup_rules(&settings);
    let cfg = Arc::new(Mutex::new(cfg_json(&settings, seed)));

    let ui_proxy = proxy.clone();
    let ctx: Arc<Mutex<Vec<Value>>> = Arc::default();
    let ui_ctx = ctx.clone();
    let size = window.inner_size().to_logical::<f64>(window.scale_factor());
    let ui = tune(WebViewBuilder::new())
        .with_bounds(Rect {
            position: LogicalPosition::new(0.0, 0.0).into(),
            size: LogicalSize::new(size.width, size.height).into(),
        })
        .with_html(UI_HTML)
        // Once our own page is there, nothing else may ever open in this view: whatever is shown in
        // it can steer the browser.
        .with_navigation_handler(|u| !UI_THERE.load(Ordering::Relaxed) && bridge::is_own(&u))
        .with_new_window_req_handler(|_| false)
        .build_as_child(&window)?;
    let p_front = proxy.clone();
    front::watch(move || {
        let _ = p_front.send_event(UserEvent::Front);
    });
    wvext::no_drop(&ui);
    wvext::on_failed(&ui, |what| {
        let file = data_dir().join("engine-log.txt");
        let old = fs::read_to_string(&file).unwrap_or_default();
        let from = old.len().saturating_sub(8000);
        let old = old.get(from..).unwrap_or("");
        let (day, m) = system::local_now();
        let _ = fs::write(&file, format!("{old}{day} {:02}:{:02} {} {what}\r\n", m / 60, m % 60, env!("CARGO_PKG_VERSION")));
    });
    wvext::on_message(&ui, move |source, m| {
        if !bridge::is_own(source) {
            return;
        }
        UI_THERE.store(true, Ordering::Relaxed);
        // sent just before a right-click menu opens, so it must not wait in the event queue
        if let Some(m) = m.strip_prefix("ctx:") {
            if let Ok(mut g) = ui_ctx.lock() {
                *g = serde_json::from_str(m).unwrap_or_default();
            }
            return;
        }
        let _ = ui_proxy.send_event(UserEvent::Ui(m.to_string()));
    });
    let menu_proxy = proxy.clone();
    wvext::ui_menu(&ui, ctx, move |cmd| {
        let _ = menu_proxy.send_event(UserEvent::Ui(cmd));
    });

    let mut browser = Browser::new(window, ui, proxy.clone(), settings, args, cfg, seed);
    let tray_proxy = proxy.clone();
    frame::listen(browser.hwnd());
    tray::listen(browser.hwnd(), move |a| {
        let _ = tray_proxy.send_event(UserEvent::Tray(a));
    });

    let tick_proxy = proxy.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(5));
        if tick_proxy.send_event(UserEvent::Tick).is_err() {
            break;
        }
    });

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                browser.close_window();
                if browser.exit {
                    *control_flow = ControlFlow::Exit;
                }
            }
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } => {
                browser.apply_layout();
                browser.check_minimized();
            }
            Event::WindowEvent { event: WindowEvent::Focused(on), .. } => {
                if on {
                    browser.check_minimized();
                }
                browser.check_front(); // asks Windows; `on` alone would be wrong (see front.rs)
            }
            Event::UserEvent(ev) => {
                browser.on_event(ev);
                if browser.exit {
                    *control_flow = ControlFlow::Exit;
                }
            }
            _ => {}
        }
    });
}
