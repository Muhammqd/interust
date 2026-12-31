// No black console window behind the browser. `cargo run` without --release still has one, for messages.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bridge;
mod chrome_ext;
mod dlhelper;
mod dlwatch;
mod engine;
#[cfg(windows)]
mod film;
mod fillbox;
mod form;
mod frame;
mod maker;
mod front;
mod guess;
mod guesslist;
mod banner;
mod homelook;
mod homepage;
mod icons;
mod import;
mod lists;
#[cfg(windows)]
mod menu;
#[cfg(windows)]
mod native;
#[cfg(windows)]
mod paint;
#[cfg(windows)]
mod pics;
#[cfg(windows)]
mod links;
mod opener;
mod owner;
mod passwords;
mod signin;
mod siteicon;
mod screens;
mod settings;
mod shared;
mod popups;
mod sorting;
mod stats;
mod system;
mod taken;
mod translate;
mod translate_ms;
mod tray;
mod update;
mod values;
mod webstore;
mod wvext;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use shared::*;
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
/// Height of the three-dots menu row (as in native.rs).
const MENU_H: f64 = 46.0;
/// Height of the download bar at the bottom (as in native.rs).
const SHELF_H: f64 = 60.0;

const START_HTML: &str = include_str!("../assets/start.html");
const PAGE_JS: &str = include_str!("../assets/page.js");
const ICON_RGBA: &[u8] = include_bytes!("../assets/icon64.rgba");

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
    /// offer to save passwords, and fill them in
    pw_on: bool,
    /// suggestions while typing an address
    suggest: bool,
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
    /// for which "q-fps" wallpaper.film was made; with "x" in front: that one could not be made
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
    /// store extensions that are off, as the web engine last said; `crx_seen`: it has been asked
    crx_off: Vec<String>,
    crx_seen: bool,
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
            pw_on: true,
            suggest: true,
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
            crx_off: Vec::new(),
            crx_seen: false,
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

/// The screen "Import from another browser".
#[derive(Default)]
struct Import {
    found: Vec<import::Source>,
    /// not wanted: bookmarks, history
    no: [bool; 2],
    /// which one is being read
    busy: Option<usize>,
    said: String,
    err: String,
    /// what has come in, for "Undo"
    marks: HashSet<String>,
    pages: HashSet<(String, u64)>,
}
/// So many lines of the history and the bookmarks are shown at once.
const LINES: usize = 500;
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
    /// the website sends it only in one piece: a stopped one has to begin again
    one: bool,
    /// such a one that waits with its connection open
    #[serde(skip)]
    held: bool,
    /// bytes and seconds measured in this run, for the statistics
    #[serde(skip)]
    moved: u64,
    #[serde(skip)]
    secs: f64,
    #[serde(skip)]
    sample: (Instant, i64),
}

const BAD_FILM: &str = "That video cannot be played here. MP4 (H.264) and WebM work.";
/// Stands for the still picture of a video until there is one: a single dark point.
const NO_STILL: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYGD4DwABDAEAhQf0TwAAAABJRU5ErkJggg==";

/// A picture from the first second of a film, for wallpaper.txt.
fn still_of(film: &Path) -> Option<String> {
    let s = format!("data:image/jpeg;base64,{}", webstore::base64(&film::still(film, 500)?));
    homepage::is_wallpaper(&s).then_some(s)
}
/// What a film is made from.
fn film_source(kind: &str) -> PathBuf {
    data_dir().join(match kind {
        "video/mp4" => "source.mp4",
        "video/webm" => "source.webm",
        "image/gif" => "source.gif",
        _ => "source.webp",
    })
}
/// How long a page that is not seen any more waits before it is closed, and the engine after the last one.
const WAIT: Duration = Duration::from_secs(6);

fn film_part() -> PathBuf {
    data_dir().join("film.part")
}
fn film_file() -> PathBuf {
    data_dir().join("wallpaper.film")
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
fn tune<'a>(b: WebViewBuilder<'a>, ask: Option<&wvext::Ask>) -> WebViewBuilder<'a> {
    use wry::WebViewBuilderExtWindows;
    let b = match ask.and_then(|a| a.environment()) {
        Some(e) => b.with_environment(e),
        None => b,
    };
    b.with_additional_browser_args(ARGS.get().cloned().unwrap_or_default())
        // every webview must agree on this, because they share one environment
        .with_browser_extensions_enabled(true)
}
#[cfg(not(windows))]
fn tune<'a>(b: WebViewBuilder<'a>, _: Option<&wvext::Ask>) -> WebViewBuilder<'a> {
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
    } else if has(maker::ARG) {
        "film"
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

/// After the web engine has ended: what it left behind in our own process goes back to Windows.
#[cfg(windows)]
fn give_back() {
    use windows::Win32::System::Memory::{GetProcessHeaps, HeapCompact, HEAP_FLAGS};
    let mut h = [windows::Win32::Foundation::HANDLE::default(); 64];
    unsafe {
        let n = GetProcessHeaps(&mut h) as usize;
        for h in h.iter().take(n) {
            HeapCompact(*h, HEAP_FLAGS(0));
        }
    }
    trim_working_set(&[std::process::id()]);
}
#[cfg(not(windows))]
fn give_back() {}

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

/// As JavaScript that is safe inside a <script> element, and among the places that start_page() fills in.
fn in_script(v: &Value) -> String {
    v.to_string().replace('<', "\\u003c").replace("__", "\\u005f\\u005f")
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
    /// a link from another program
    Link(String),
    /// what another browser had
    Imported(Result<import::Got, String>),
    /// about signing in, from a page: its address, what, and more
    Pw(u64, String, String, passwords::Secret),
    /// is it the owner of the computer?
    PwOwner(owner::Answer),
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
    /// from the process that makes the film of a wallpaper, and its number
    Film(u64, maker::Word),
    TrDone(u64, String, Result<Vec<String>, String>),
    /// a page asks for a window: the tab, the address, and the number of what waits for the answer
    NewTabFrom(u64, String, u64),
    /// a page closed itself
    PageOver(u64),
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
    /// a download that needs a hidden page of its own
    DlAlone(u64),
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
    /// the web engine does not know an extension that is to be on
    CrxMissing(String),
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

/// The web page of a tab. There is none while the home page is shown, and while a tab of the last time
/// still sleeps: with no page at all, the web engine is not running.
#[derive(Default)]
struct View(Option<WebView>);
impl View {
    fn get(&self) -> Option<&WebView> {
        self.0.as_ref()
    }
    fn on<T: Default>(&self, f: impl FnOnce(&WebView) -> wry::Result<T>) -> wry::Result<T> {
        self.0.as_ref().map_or(Ok(T::default()), f)
    }
    fn evaluate_script(&self, js: &str) -> wry::Result<()> {
        self.on(|w| w.evaluate_script(js))
    }
    fn load_url(&self, u: &str) -> wry::Result<()> {
        self.on(|w| w.load_url(u))
    }
    fn focus(&self) -> wry::Result<()> {
        self.on(|w| w.focus())
    }
    fn set_visible(&self, on: bool) -> wry::Result<()> {
        self.on(|w| w.set_visible(on))
    }
    fn set_bounds(&self, r: Rect) -> wry::Result<()> {
        self.on(|w| w.set_bounds(r))
    }
    fn zoom(&self, z: f64) -> wry::Result<()> {
        self.on(|w| w.zoom(z))
    }
    fn url(&self) -> wry::Result<String> {
        self.on(|w| w.url())
    }
    fn open_devtools(&self) {
        if let Some(w) = &self.0 {
            w.open_devtools()
        }
    }
}

/// What a tab without a website shows.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Home {
    /// a website
    No,
    /// the home page that Interust draws itself (native.rs)
    Own,
    /// the home page as a web page, for moving wallpapers that Windows cannot play (start.html)
    Web,
}

struct Tab {
    id: u64,
    webview: View,
    home: Home,
    /// the website began on our own home page, so Back leads there
    from_home: bool,
    /// Back led from a website to the home page: when, and where Forward leads. The page itself
    /// waits only `WAIT`.
    left: Option<Instant>,
    fwd: String,
    /// nothing of the new page can be seen yet; what was there before stays until then
    pending: Option<Instant>,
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
    /// the tab of the page that opened this one as a window of its own and may still talk with it
    tied: Option<u64>,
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
    /// the last page that was closed. It keeps the web engine, and with it the sign-ins of this
    /// session, for a moment
    helper: Option<WebView>,
    /// hidden pages that a download comes through, by their number
    carriers: Vec<(u64, WebView)>,
    /// pages are watched for files, because there is a speed limit
    armed: bool,
    /// what the helper may take of the limit
    shared: u64,
    helper_at: Instant,
    /// the cookies of the engine that rests or has ended (None: not here yet), and whether the next one needs them
    kept: Rc<RefCell<Option<Vec<wvext::Kept>>>>,
    kept_due: bool,
    /// the engine has just ended: tidy up
    tidy: Option<Instant>,
    /// the wallpaper that our home page has in memory
    wall_there: Option<(u64, bool)>,
    /// a website has been open since the engine began, so there may be sign-ins to keep
    visited: bool,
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
    import: Import,
    signin: signin::SignIn,
    /// what is searched for in the history or the bookmarks, and which folders are open
    find: String,
    folds: HashSet<String>,
    downloads: Vec<Download>,
    /// downloads shown in the bar at the bottom, newest first
    shelf: Vec<u64>,
    shelf_open: bool,
    engine: engine::Engine,
    /// offers the helper is trying: its download -> (WebView2's download, address, page)
    offers: HashMap<u64, (u64, String, String)>,
    /// downloads that the web engine finished before the helper; only their second file is to go
    unwanted: HashSet<u64>,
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
    /// the film being made: its number, the process, for which quality, and what a new wallpaper is (video/mp4 ...)
    making: Option<(u64, std::process::Child, String, Option<String>)>,
    /// the same for the film that a home page (its number) is making
    film_next: (u64, u64),
    update: Option<update::State>,
    update_busy: bool,
    /// when to look for a new version next
    update_at: Instant,
    /// popups (true) and redirects waiting for the page to say what was clicked
    waiting: Vec<(u64, String, bool, Instant, Option<wvext::Ask>)>,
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
    /// where everything on the home page is
    look: homelook::Look,
    /// how both were before each change in "Customize", and which time it was opened
    undo: (u64, Vec<(Vec<homepage::Site>, homelook::Look)>),
    /// our own home page is there in place of the web page, to be changed: 2 while it is on its way
    home_own: u8,
    /// does Windows open links here? (asked while the settings are open)
    default: Option<bool>,
    /// addresses whose logo was already looked for
    home_tried: HashSet<String>,
    /// three-dots menu open
    menu: bool,
    /// translation requests waiting for an answer
    tr_active: usize,
    /// id -> enabled, for extensions WebView2 currently has loaded
    crx_loaded: HashMap<String, bool>,
    /// what was just switched, until the web engine says the same
    crx_want: HashMap<String, (bool, Instant)>,
}

impl Browser {
    fn new(
        window: Window,
        proxy: EventLoopProxy<UserEvent>,
        settings: Settings,
        startup_args: String,
        cfg: Arc<Mutex<String>>,
        seed: u32,
    ) -> Browser {
        let mut b = Browser {
            window,
            helper: None,
            carriers: Vec::new(),
            armed: false,
            shared: 0,
            helper_at: Instant::now(),
            kept: Rc::default(),
            kept_due: false,
            tidy: None,
            wall_there: None,
            visited: false,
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
            ui_hidden: false,
            minimized: false,
            in_tray: false,
            restore: Default::default(),
            session: String::new(),
            fullscreen: false,
            history: load_json("history.json"),
            bookmarks: load_json("bookmarks.json"),
            import: Import::default(),
            signin: signin::SignIn::new(&data_dir()),
            find: String::new(),
            folds: HashSet::new(),
            downloads: Vec::new(),
            shelf: Vec::new(),
            shelf_open: false,
            engine: engine::Engine::default(),
            offers: HashMap::new(),
            unwanted: HashSet::new(),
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
            making: None,
            film_next: (0, u64::MAX),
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
            look: fs::read_to_string(data_dir().join("home-look.json")).ok().and_then(|s| homelook::Look::parse(&s)).unwrap_or_default(),
            undo: Default::default(),
            home_own: 0,
            default: None,
            home_tried: HashSet::new(),
            menu: false,
            tr_active: 0,
            crx_loaded: HashMap::new(),
            crx_want: HashMap::new(),
        };
        wvext::set_download_dirs(b.dirs());
        b.load_dls();
        b.apply_layout();
        b.push_state();
        b.open_session();
        if !b.settings.setup_done {
            b.panel = Some("setup".into());
            b.apply_layout();
            b.show_active();
            b.push_state();
            b.focus_page();
        }
        b.push_sites();
        b.push_update();
        b.measure();
        b.push_mem();
        b.home_logos();
        if b.settings.clear_pending {
            b.settings.clear_pending = false;
            save_json("settings.json", &b.settings);
            b.need_engine();
            if let Some(w) = b.engine_view() {
                let _ = w.clear_all_browsing_data();
            }
        }
        b
    }

    // ---------------------------------------------------------- layout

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
        for t in &self.tabs {
            let _ = t.webview.set_bounds(self.content_bounds());
        }
        self.show_screen();
        native::layout(self.look());
    }

    /// How the window is filled just now, for the parts that Interust draws itself.
    fn look(&self) -> native::Look {
        let z = self.window.inner_size();
        let setup = self.panel.as_deref() == Some("setup");
        native::Look {
            w: z.width as i32,
            h: z.height as i32,
            scale: self.window.scale_factor() as f32,
            full: self.fullscreen || self.kiosk,
            note: self.fullscreen && self.fs_note,
            mini: self.ui_hidden,
            menu: self.menu,
            setup,
            shelf: self.shelf_open,
            home: self.home_seen(),
        }
    }

    /// Is our own home page on the screen? Also while the first page of a tab is on its way.
    fn home_seen(&self) -> bool {
        self.panel.is_none() && self.tabs.get(self.active).is_none_or(|t| t.home == Home::Own || (t.pending.is_some() && (t.from_home || t.home == Home::Web)))
    }
    fn show_screen(&self) {
        let l = self.look();
        let (t, b) = (native::top(&l), native::bottom(&l));
        let name = self.panel.as_deref().filter(|_| !self.in_tray);
        screens::show(name, (0, t, l.w, l.h - t - b), l.scale);
    }

    fn show_active(&mut self) {
        self.pw_close();
        for (i, t) in self.tabs.iter().enumerate() {
            let _ = t.webview.set_visible(i == self.active && self.panel.is_none() && !self.in_tray && t.home != Home::Own && t.pending.is_none());
            if let Some(w) = t.webview.get() {
                wvext::set_low(w, i != self.active || self.minimized);
            }
        }
        // the picture is in memory only while it can be seen
        let want = (self.home_seen() && self.settings.wallpaper && !self.in_tray).then_some((self.wall_id, self.film_ready() && self.settings.wall_play && !system::battery_saver()));
        if want != self.wall_there {
            self.wall_there = want;
            let dim = self.settings.wall_dim;
            if !want.is_some_and(|w| w.1) || !native::film(&film_file(), dim, self.focused && !self.minimized) {
                native::wallpaper(want.map(|_| data_dir().join("wallpaper.txt")).as_deref(), dim);
            }
        }
        native::film_play(self.focused && !self.minimized);
        self.show_screen();
        native::layout(self.look());
    }

    /// The keyboard to what is on the screen.
    fn focus_page(&self) {
        if self.panel.is_some() {
            screens::focus();
        } else if self.home_seen() {
            native::focus_home();
        } else if let Some(t) = self.tabs.get(self.active) {
            let _ = t.webview.focus();
        }
    }

    /// Use less memory while the window is minimized.
    fn check_minimized(&mut self) {
        let m = self.window.is_minimized() || self.in_tray;
        if m != self.minimized {
            self.minimized = m;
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
        self.signin.end();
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
        native::call("update", &v);
        screens::call("update", &json!({"u": v, "me": me}));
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
        native::moved();
        self.show_active();
        self.run_gc();
        self.check_minimized();
        if !self.settings.tray_told {
            self.settings.tray_told = true;
            save_json("settings.json", &self.settings);
        }
        true
    }

    /// A link that another program opens. `first`: Interust was started for it.
    fn on_link(&mut self, link: &str, first: bool) {
        let Some(link) = opener::clean(link) else { return };
        self.leave_full();
        // the empty page of the start is there for it
        let empty = self.tabs.get(self.active).is_some_and(|t| t.url.is_empty() && !t.incognito);
        if first && empty {
            self.panel = None; // (the first setup comes the next time)
            self.apply_layout();
            self.navigate(&link);
            self.show_active();
            self.push_state();
        } else {
            self.show_window();
            self.new_tab(Some(link), false, None);
            self.apply_layout();
        }
    }

    /// Asks Windows whether links open here, for the settings.
    fn check_default(&mut self) {
        if self.panel.as_deref() == Some("settings") {
            let now = opener::is_default();
            if now != self.default {
                self.default = now;
                self.push_state();
            }
        }
    }

    /// Show the window, wherever it is.
    fn show_window(&mut self) {
        if self.in_tray {
            self.in_tray = false;
            tray::icon(self.hwnd(), false, false);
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
        let at = at.min(self.tabs.len());
        let group = t.group.filter(|g| self.groups.iter().any(|x| x.id == *g));
        let sleeps = !t.url.is_empty();
        let tab = self.tab_of(id, None, t.url, false, group);
        self.tabs.insert(at, Tab { title: t.title, discarded: sleeps, ..tab });
        if at <= self.active {
            self.active += 1;
        }
        if self.restore.is_empty() {
            self.cleanup_groups();
        } else {
            let _ = self.proxy.send_event(UserEvent::Restore);
        }
        self.push_state();
    }

    fn tab_of(&self, id: u64, webview: Option<WebView>, url: String, incognito: bool, group: Option<u64>) -> Tab {
        Tab {
            id,
            home: if !url.is_empty() { Home::No } else if webview.is_some() { Home::Web } else { Home::Own },
            webview: View(webview),
            from_home: false,
            left: None,
            fwd: String::new(),
            pending: None,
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
            tied: None,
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
            .replace("__LOOK__", &self.look_json())
    }

    /// `later`: `url` is opened by the caller. `ask`: the page takes the place of the window that another
    /// page asked for, and the engine opens the address in it.
    fn make_webview(&self, id: u64, url: Option<&str>, incognito: bool, behind: bool, later: bool, ask: Option<&wvext::Ask>) -> wry::Result<WebView> {
        let later = later || ask.is_some();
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

        let mut b = tune(WebViewBuilder::new(), ask)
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
        let first = url.filter(|u| self.settings.dl_limit_kb > 0 && !later && u.starts_with("http") && wvext::CAN_LINE);
        let b = match url {
            Some(_) if later => b,
            // (with a speed limit the page is watched before it opens its first address)
            Some(_) if first.is_some() => b,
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
        watch_engine(&wv);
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
                Some(Msg::Pw(k, x)) => UserEvent::Pw(id, source.to_string(), k.to_string(), passwords::Secret::new(x.to_string())),
                None => return,
            };
            let _ = p_ipc.send_event(ev);
        });
        wvext::on_new_window(
            &wv,
            move |u| popups::never(id, u),
            move |u, n| {
                popups::asked(id, &u);
                let _ = p_win.send_event(UserEvent::NewTabFrom(id, u, n));
            },
        );
        let (p_url, p_fs, p_over) = (self.proxy.clone(), self.proxy.clone(), self.proxy.clone());
        wvext::on_close(&wv, move || {
            let _ = p_over.send_event(UserEvent::PageOver(id));
        });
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
        if let (Some(a), Some(u)) = (ask, url) {
            if !a.join(&wv) {
                let _ = wv.load_url(u); // on its own then, without the page that asked
            }
        }
        if let Some(line) = wvext::line(&wv) {
            taken::watch(&line, id, incognito, self.dl_ears(id));
            if self.settings.dl_limit_kb > 0 {
                taken::set_on(true);
                taken::arm(&line, true);
                if let Some(u) = first {
                    line.go(u);
                }
            }
        }
        wvext::page_menu(&wv, incognito, move |cmd| {
            let _ = p_menu.send_event(UserEvent::Ui(cmd));
        });
        Ok(wv)
    }

    // ---------------------------------------------------------- tabs & groups

    fn new_tab(&mut self, url: Option<String>, incognito: bool, group: Option<u64>) {
        self.open_tab(url, incognito, group, false, None);
    }

    /// `behind`: load it without leaving the current tab. `ask`: the page that asked for it is waiting.
    fn open_tab(&mut self, url: Option<String>, incognito: bool, group: Option<u64>, behind: bool, ask: Option<wvext::Ask>) {
        self.next_id += 1;
        let id = self.next_id;
        if let Some(u) = url.as_deref().filter(|_| !popups::is_fresh(id)) {
            popups::wanted(id, u);
        }
        // our own home page needs no web engine
        let page = if url.is_some() || self.web_home() { self.make_page(id, url.as_deref(), incognito, behind, ask.as_ref()).map(Some) } else { Ok(None) };
        drop(ask); // the page that asked goes on, and the new one begins
        if let Ok(wv) = page {
            let new_page = wv.is_some();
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
            native::clear_search();
            self.show_active();
            self.focus_page();
            self.push_state();
            if new_page {
                self.engine_began();
            }
        } else {
            self.no_engine();
        }
    }

    /// Does the home page have to be a web page? Only for a moving wallpaper that could not be made into a film.
    fn web_home(&self) -> bool {
        let s = &self.settings;
        self.home_own == 0 && s.wallpaper && s.wall_play && !s.wall_move.is_empty() && s.wall_made.starts_with(['x', 'z']) && s.wall_made[1..] == self.wall_key() && !system::battery_saver()
    }

    /// Is the moving wallpaper there in the form that Interust plays itself (film.rs)? While one of another
    /// quality is being made, the one from before goes on.
    fn film_ready(&self) -> bool {
        let s = &self.settings;
        s.wallpaper && !s.wall_move.is_empty() && !s.wall_made.starts_with(['x', 'z']) && film::check(&film_file()).is_some()
    }

    fn no_engine(&self) {
        message_box("The page could not be opened", "The web engine of Windows (WebView2) did not start. Restarting the computer usually helps.");
    }

    /// Opens a website in a tab that shows the home page or sleeps without a page.
    fn open_page(&mut self, i: usize, url: &str) {
        let (old, incog, from_home) = (self.tabs[i].id, self.tabs[i].incognito, self.tabs[i].home != Home::No);
        (self.tabs[i].left, self.tabs[i].fwd) = (None, String::new());
        self.drop_page(i);
        // under a new number, so that nothing which the page before still has to say counts for this one
        self.next_id += 1;
        let id = self.next_id;
        self.tabs[i].id = id;
        popups::closed(old);
        popups::wanted(id, url);
        match self.make_page(id, Some(url), incog, true, None) {
            Ok(wv) => {
                // (making it lets other things happen meanwhile)
                let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return };
                if self.tabs[i].muted {
                    wvext::set_muted(&wv, true);
                }
                let (ver, ext) = (self.cfg_ver, self.ext_ver);
                let t = &mut self.tabs[i];
                t.webview = View(Some(wv));
                (t.home, t.from_home, t.pending) = (Home::No, from_home, Some(Instant::now()));
                (t.baked_ver, t.baked_ext_ver) = (ver, ext);
                self.engine_began();
            }
            Err(_) => {
                self.to_home(i);
                self.no_engine();
            }
        }
    }

    /// The engine may just be ending when the first page after a while is wanted; then it is asked again.
    fn make_page(&mut self, id: u64, url: Option<&str>, incog: bool, behind: bool, ask: Option<&wvext::Ask>) -> wry::Result<WebView> {
        self.visited |= url.is_some_and(|u| !u.starts_with("about:"));
        self.tidy = None;
        // a new engine gets the cookies of the one before first, so it does not open the address by itself
        let kept = if self.kept_due && !incog && ask.is_none() && url.is_some_and(|u| !u.starts_with("about:")) {
            self.kept_due = false;
            self.kept.borrow_mut().take().filter(|k| !k.is_empty())
        } else {
            None
        };
        let mut r = self.make_webview(id, url, incog, behind, kept.is_some(), ask);
        for _ in 0..4 {
            if r.is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(400));
            r = self.make_webview(id, url, incog, behind, kept.is_some(), ask);
        }
        if let (Ok(w), Some(k), Some(u)) = (&r, kept, url) {
            wvext::give_cookies(w, &k);
            let _ = w.load_url(u);
        }
        r
    }

    /// A page that filled the screen is not in front any more.
    fn leave_full(&mut self) {
        if self.fullscreen {
            self.fullscreen = false;
            self.fs_note = false;
            native::call("fs", &Value::Null);
            self.sync_window_fs();
            self.apply_layout();
        }
    }

    /// The page of a tab ends.
    fn drop_page(&mut self, i: usize) {
        if i == self.active {
            self.leave_full();
        }
        let v = std::mem::take(&mut self.tabs[i].webview);
        self.tabs[i].pending = None;
        let incog = self.tabs[i].incognito;
        self.retire(v, incog, self.tabs[i].id);
    }

    /// A page is no longer needed. The last one stays for a moment (see `helper`).
    fn retire(&mut self, v: View, incog: bool, id: u64) {
        let Some(w) = v.0 else { return };
        if taken::needs(id) && !self.exit {
            // a file still comes through it
            let _ = w.set_visible(false);
            self.carriers.push((id, w));
            return;
        }
        if !incog && self.visited && !self.exit && self.tabs.iter().all(|t| t.webview.0.is_none()) {
            let _ = w.set_visible(false);
            let _ = w.load_url("about:blank");
            wvext::set_low(&w, true);
            // sign-ins that end with the engine are remembered (in memory only) for the next one
            *self.kept.borrow_mut() = None;
            let kept = self.kept.clone();
            wvext::session_cookies(&w, move |c| *kept.borrow_mut() = Some(c));
            self.helper = Some(w);
            self.helper_at = Instant::now();
            self.tick_in(WAIT);
        } else {
            wvext::close(&w);
            self.engine_over();
        }
    }

    /// The hidden pages that no download needs any more.
    fn carriers_over(&mut self) {
        let old = std::mem::take(&mut self.carriers);
        let n = old.len();
        for (id, w) in old {
            if taken::needs(id) {
                self.carriers.push((id, w));
            } else {
                wvext::close(&w);
            }
        }
        if self.carriers.len() < n {
            self.engine_over();
        }
    }
    fn dl_ears(&self, tab: u64) -> taken::Ears {
        let (a, b, c) = (self.proxy.clone(), self.proxy.clone(), self.proxy.clone());
        taken::Ears {
            tell: Box::new(move |i| {
                let _ = a.send_event(UserEvent::Dl(i));
            }),
            offer: Box::new(move |o| {
                let _ = b.send_event(UserEvent::DlOffer(tab, Box::new(o)));
            }),
            alone: Box::new(move |id| {
                let _ = c.send_event(UserEvent::DlAlone(id));
            }),
        }
    }
    /// The file of a download is asked for once more in a page that nobody sees, so that the user's own page
    /// can be left.
    fn dl_alone(&mut self, id: u64) {
        if !taken::has(id) {
            return;
        }
        self.next_id += 1;
        let view = self.next_id;
        let Ok(w) = self.make_page(view, Some("about:blank"), taken::is_incognito(id), true, None) else { return };
        if let (Some(line), Some((url, refer))) = (wvext::line(&w), taken::expect(id, view)) {
            if self.settings.dl_limit_kb == 0 {
                taken::arm(&line, true); // (otherwise it is already)
            }
            let mut go = json!({"url": url, "transitionType": "link"});
            if !refer.is_empty() {
                go["referrer"] = json!(refer);
            }
            line.call("Page.navigate", &go.to_string(), |_| {});
        }
        self.carriers.push((view, w));
    }
    /// Pages are watched for files only while there is a limit.
    fn arm_pages(&mut self) {
        let on = self.settings.dl_limit_kb > 0;
        taken::set_on(on);
        if std::mem::replace(&mut self.armed, on) == on {
            return;
        }
        for t in self.tabs.iter().filter(|t| on || !taken::needs(t.id)) {
            if let Some(l) = t.webview.0.as_ref().and_then(wvext::line) {
                taken::arm(&l, on);
            }
        }
        if let Some(l) = self.helper.as_ref().and_then(wvext::line) {
            taken::arm(&l, on);
        }
    }
    /// The speed limit is for everything together. To be called when a download begins or ends, and when the
    /// limit changes.
    fn share_limit(&mut self) {
        let here = self.downloads.iter().filter(|d| !d.engine && d.state == "downloading" && taken::has(d.id)).count() as u64;
        let (each, helper) = taken::share(self.settings.dl_limit_kb as u64 * 1000, here, self.dl_running() as u64);
        taken::set_share(each);
        if std::mem::replace(&mut self.shared, helper) != helper {
            let o = self.eng_opts();
            self.engine.write(&o);
        }
    }

    /// Lets go of what is only kept for a while. With the last page the web engine ends.
    fn rest(&mut self) {
        let loading = self.downloads.iter().any(|d| !d.engine && (d.state == "downloading" || d.state == "paused"));
        // websites left with Back: the page waits a moment for Forward, then only its address does
        let left: Vec<usize> = (0..self.tabs.len()).filter(|&i| self.tabs[i].left.is_some_and(|l| l.elapsed() >= WAIT)).collect();
        for i in left.into_iter().filter(|_| !loading) {
            self.tabs[i].left = None;
            if self.tabs[i].home == Home::Own {
                self.drop_page(i);
            }
        }
        let others = self.tabs.iter().any(|t| t.webview.0.is_some());
        let kept = self.kept.borrow().is_some() || self.helper_at.elapsed() > Duration::from_secs(20);
        if self.helper.is_some() && !loading && (others || (kept && self.helper_at.elapsed() >= WAIT)) {
            if let Some(w) = self.helper.take() {
                wvext::close(&w);
                self.visited = others;
                self.kept_due |= !others;
                self.engine_over();
            }
        }
        // a page that shows nothing for long is shown as it is
        let late: Vec<u64> = self.tabs.iter().filter(|t| t.pending.is_some_and(|p| p.elapsed() > Duration::from_secs(8))).map(|t| t.id).collect();
        for id in late {
            self.page_seen(id);
        }
    }

    /// Any page, for what the whole engine is asked: extensions, cookies, cleaning.
    fn engine_view(&self) -> Option<&WebView> {
        self.tabs.iter().filter(|t| !t.incognito).find_map(|t| t.webview.get()).or(self.helper.as_ref())
    }
    fn need_engine(&mut self) {
        if self.engine_view().is_none() {
            self.next_id += 1;
            self.helper = self.make_page(self.next_id, Some("about:blank"), false, true, None).ok();
            // (they stay due: the first website gets them too)
            if let (true, Some(w), Some(k)) = (self.kept_due, &self.helper, self.kept.borrow().as_ref()) {
                wvext::give_cookies(w, k);
            }
            self.helper_at = Instant::now();
        }
    }
    /// The engine runs, maybe for the first time: are all extensions there?
    /// A page has been closed. If it was the last one, the engine ends with it.
    fn engine_over(&mut self) {
        if self.helper.is_none() && self.carriers.is_empty() && self.tabs.iter().all(|t| t.webview.0.is_none()) {
            self.tidy = Some(Instant::now());
            self.tick_in(Duration::from_millis(1500));
        }
    }
    /// One tick more, just when something is due.
    fn tick_in(&self, d: Duration) {
        let p = self.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(d + Duration::from_millis(50));
            let _ = p.send_event(UserEvent::Tick);
        });
    }

    fn engine_began(&mut self) {
        if !self.crx_checked {
            self.crx_refresh();
        }
    }

    /// The tab shows the home page again.
    fn to_home(&mut self, i: usize) {
        if self.web_home() {
            let id = self.tabs[i].id;
            self.tabs[i].url.clear();
            self.tabs[i].title.clear();
            return self.renew_home(id, i == self.active);
        }
        let t = &mut self.tabs[i];
        t.url.clear();
        t.title.clear();
        (t.home, t.pending, t.discarded) = (Home::Own, None, false);
        self.show_active();
        if i == self.active && self.panel.is_none() {
            self.focus_page();
        }
        self.push_state();
    }

    /// The home page of a tab as it should be now: ours, or a web page.
    fn settle_home(&mut self, i: usize) {
        match self.tabs[i].home {
            Home::Own if self.web_home() => {
                let id = self.tabs[i].id;
                self.renew_home(id, i == self.active && self.panel.is_none());
            }
            Home::Web if !self.web_home() => {
                self.drop_page(i);
                self.to_home(i);
            }
            _ => {}
        }
    }

    /// The new page of a tab has something to show.
    fn page_seen(&mut self, id: u64) {
        let Some(i) = self.tabs.iter().position(|t| t.id == id && t.pending.is_some()) else { return };
        self.tabs[i].pending = None;
        // whoever types into the toolbar goes on
        let busy = native::in_url();
        self.show_active();
        if i == self.active && self.panel.is_none() && !busy {
            self.focus_page();
        }
    }

    fn activate(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        if self.active != idx {
            self.leave_full();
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
                if self.tabs[idx].webview.0.is_some() {
                    let _ = self.tabs[idx].webview.load_url(&u);
                } else {
                    self.open_page(idx, &u);
                }
            }
        }
        if idx >= self.tabs.len() {
            return;
        }
        self.settle_home(idx);
        if self.tabs[idx].home == Home::Own {
            native::clear_search();
        }
        self.tabs[idx].last_active = Instant::now();
        self.show_active();
        if self.panel.is_none() {
            self.focus_page();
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
        if i == self.active {
            self.leave_full();
        }
        let gone = self.tabs.remove(i);
        let incog = gone.incognito;
        self.retire(gone.webview, incog, id);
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

    fn go_active(&mut self, to: &str) {
        let i = self.active;
        let Some(t) = self.tabs.get(i) else { return };
        let Some(w) = t.webview.get() else {
            // the website that Back led away from has been closed meanwhile
            if to == "forward" && t.home == Home::Own && !t.fwd.is_empty() {
                let u = t.fwd.clone();
                self.navigate(&u);
            }
            return;
        };
        match (to, t.home) {
            // before the first website there was the home page
            ("back", Home::No) if t.from_home && !wvext::can_back(w) => {
                let u = w.url().unwrap_or_default();
                wvext::set_muted(w, true); // (it is not seen any more)
                self.to_home(i);
                if let Some(t) = self.tabs.get_mut(i).filter(|t| t.home == Home::Own) {
                    t.left = Some(Instant::now());
                    t.fwd = if may_open(&u) { u } else { String::new() };
                }
                self.tick_in(WAIT);
            }
            // forward again: the page is still there
            ("forward", Home::Own) => {
                let (u, title) = (w.url().unwrap_or_default(), wvext::title(w));
                wvext::set_muted(w, t.muted);
                let t = &mut self.tabs[i];
                (t.home, t.url, t.title) = (Home::No, bridge::shown(&u), title);
                (t.left, t.fwd) = (None, String::new());
                self.show_active();
                self.focus_page();
            }
            (_, Home::Own) => {}
            _ => wvext::go(w, to),
        }
    }

    fn eval_active(&self, js: &str) {
        if let Some(t) = self.tabs.get(self.active) {
            let _ = t.webview.evaluate_script(js);
        }
    }

    /// Shows what fits to `q` from the history, the bookmarks and the home page.
    fn guess(&self, q: &str) {
        let typed = q.trim();
        if !self.settings.suggest || typed.is_empty() {
            return;
        }
        let home = self.home.iter().map(|h| (h.url.as_str(), h.name.as_str()));
        let rows = guess::rows(q, self.settings.engine, &self.history, home, &self.bookmarks);
        native::guesses(q, &json!(rows));
    }

    fn navigate(&mut self, url: &str) {
        if self.active >= self.tabs.len() {
            return;
        }
        self.tabs[self.active].discarded = false;
        self.tabs[self.active].url = bridge::shown(url); // where the user is going, not a page
        popups::wanted(self.tabs[self.active].id, url);
        let i = self.active;
        if self.tabs[i].home == Home::Own || self.tabs[i].webview.0.is_none() {
            self.open_page(i, url);
            self.show_active();
            native::clear_search();
        } else {
            let _ = self.tabs[i].webview.load_url(url);
        }
        self.focus_page();
    }

    // ---------------------------------------------------------- panels

    fn close_panel(&mut self) {
        if self.panel.is_some() {
            self.panel = None;
            self.apply_layout();
            self.show_active();
            self.focus_page();
        }
    }

    /// Reads another browser's bookmarks and history, beside everything else.
    fn import_go(&mut self, i: usize) {
        let x = &mut self.import;
        let Some(from) = x.found.get(i).filter(|_| x.busy.is_none() && x.no != [true, true]).cloned() else { return };
        *x = Import { found: std::mem::take(&mut x.found), no: x.no, busy: Some(i), ..Default::default() };
        let (proxy, no) = (self.proxy.clone(), x.no);
        std::thread::spawn(move || {
            let _ = proxy.send_event(UserEvent::Imported(import::read(&from, !no[0], !no[1])));
        });
        self.push_lists();
    }

    fn imported(&mut self, got: Result<import::Got, String>) {
        let from = self.import.busy.take().and_then(|i| self.import.found.get(i)).map(|f| f.name.clone()).unwrap_or_default();
        match got {
            Err(e) => self.import.err = e,
            Ok(got) => {
                // only what is new
                let mut have: HashSet<String> = self.bookmarks.iter().map(|b| b.url.clone()).collect();
                for m in got.marks {
                    if have.insert(m.url.clone()) {
                        self.import.marks.insert(m.url.clone());
                        let title = if m.title.is_empty() { host_of(&m.url) } else { m.title };
                        self.bookmarks.push(Bookmark { url: m.url, title, folder: m.folder });
                    }
                }
                let mut last: HashMap<String, u64> = HashMap::new();
                for h in &self.history {
                    let t = last.entry(h.url.clone()).or_default();
                    *t = h.time.max(*t);
                }
                // nothing of ours has to go for it, so only the newest that there is room for
                let (room, now) = (import::PAGES.saturating_sub(self.history.len()), now());
                for p in got.pages.into_iter().filter(|p| p.time > 0 && last.get(&p.url).is_none_or(|t| *t < p.time)).take(room) {
                    let time = p.time.min(now);
                    self.import.pages.insert((p.url.clone(), time));
                    self.history.push(HistoryItem { url: p.url, title: p.title, time });
                }
                self.history.sort_by_key(|h| h.time);
                let n = |n: usize, one: &str, many: &str| format!("{} {}", stats::thousands(n as u64), if n == 1 { one } else { many });
                let (m, p, no) = (self.import.marks.len(), self.import.pages.len(), self.import.no);
                let (marks, pages) = (n(m, "bookmark", "bookmarks"), n(p, "page of the history", "pages of the history"));
                self.import.said = match no {
                    _ if m + p == 0 => format!("There was nothing new in {from}."),
                    [false, false] => format!("Done. From {from}: {marks} and {pages}."),
                    [false, _] => format!("Done. From {from}: {marks}."),
                    _ => format!("Done. From {from}: {pages}."),
                };
                self.data_dirty = true;
            }
        }
        self.push_lists();
        self.push_state();
    }

    fn toggle_panel(&mut self, name: &str) {
        if !screens::knows(name) {
            return;
        }
        self.find.clear();
        self.folds.clear();
        if name == "import" && self.panel.as_deref() != Some(name) && self.import.busy.is_none() {
            self.import = Import { found: import::here(), ..Default::default() };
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
        self.apply_layout(); // (the first setup has no toolbar)
        self.show_active();
        self.focus_page();
        self.push_lists();
        self.push_state();
        self.check_default();
        if self.panel.as_deref() == Some("memory") {
            self.measure();
            self.push_mem();
            self.push_parts();
        }
        if self.panel.as_deref() == Some("extensions") {
            // which ones are on is known from the last time; only the very first time the engine is asked
            if !self.settings.crx_seen && !crx_installed().is_empty() {
                self.need_engine();
            }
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
            // something is typed into the address bar or the search box of the home page
            "guess" => self.guess(&s("q")),
            "guess_del" => {
                let u = s("url");
                self.history.retain(|h| guess::bare(&h.url) != guess::bare(&u));
                self.data_dirty = true;
                self.push_lists();
                self.guess(&native::guess_text());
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
            // what is typed into the search box of the history or the bookmarks
            "find" => {
                self.find = s("q").trim().to_lowercase();
                self.push_lists();
            }
            "fold" => {
                let f = s("folder");
                if !self.folds.remove(&f) {
                    self.folds.insert(f);
                }
                self.push_lists();
            }
            "bookmark_move" => {
                let (u, to) = (s("url"), s("folder"));
                if let Some(b) = self.bookmarks.iter_mut().find(|b| b.url == u) {
                    b.folder = to;
                    self.data_dirty = true;
                    self.push_lists();
                }
            }
            // with the folders that are in it
            "folder_del" => {
                let f = s("folder");
                if !f.is_empty() {
                    let inner = format!("{f} / ");
                    self.bookmarks.retain(|b| b.folder != f && !b.folder.starts_with(&inner));
                    self.data_dirty = true;
                    self.push_lists();
                    self.push_state();
                }
            }
            "import_set" => {
                if let Some(x) = v["i"].as_u64().and_then(|i| self.import.no.get_mut(i as usize)) {
                    *x = !*x;
                    self.push_lists();
                }
            }
            "import_go" => self.import_go(v["i"].as_u64().unwrap_or(u64::MAX) as usize),
            c if c.starts_with("pw_") => self.pw_do(c, &v),
            "import_undo" => {
                let (m, p) = (std::mem::take(&mut self.import.marks), std::mem::take(&mut self.import.pages));
                self.bookmarks.retain(|b| !m.contains(&b.url));
                self.history.retain(|h| !p.contains(&(h.url.clone(), h.time)));
                self.import.said = "Undone. Interust is as it was before.".into();
                self.data_dirty = true;
                self.push_lists();
                self.push_state();
            }
            // the first setup ends with it
            "setup_import" => {
                self.settings.setup_done = true;
                save_json("settings.json", &self.settings);
                self.panel = None;
                self.toggle_panel("import");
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
                    self.open_tab(Some(u), v["incog"].as_bool().unwrap_or(false), None, true, None);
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
                    self.bookmarks.insert(0, Bookmark { title: title.unwrap_or_else(|| host_of(&url)), url, folder: String::new() });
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
                    if let Some(w) = t.webview.get() {
                        wvext::set_muted(w, t.muted);
                    }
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
                native::call("ask", &v);
            }
            "limit_ask" => {
                let id = v["id"].as_u64();
                let kb = match id {
                    Some(id) => self.downloads.iter().find(|d| d.id == id).map_or(0, |d| d.limit / 1000),
                    None => self.settings.dl_limit_kb as u64,
                };
                native::call("ask_limit", &json!({"id": id, "now": if kb > 0 { values::speed(kb) } else { String::new() }}));
            }
            "limit_own" => {
                let (id, t) = (v["id"].as_u64(), s("name"));
                match (values::speed_of(&t), id) {
                    (Some(kb), Some(id)) => self.dl_do(id, "limit", kb * 1000),
                    (Some(kb), None) => self.apply_setting("dl_limit_kb", &json!(kb)),
                    _ if t.trim().is_empty() => {}
                    _ => native::call("ask_limit", &json!({"id": id, "now": t, "bad": true})),
                }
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
                (*self.kept.borrow_mut(), self.kept_due) = (None, false);
                self.need_engine();
                if let Some(w) = self.engine_view() {
                    let _ = w.clear_all_browsing_data();
                }
            }
            "cleanup_now" => {
                self.run_gc();
                self.discard_idle(usize::MAX, 600);
                give_back();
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
            "wallpaper" => self.set_wallpaper(""),
            "wall_choose" => self.choose_wallpaper(),
            "home_set" => {
                if let Some(site) = homepage::parse(&json!([v["site"]]).to_string()).and_then(|mut l| l.pop()) {
                    self.home_before();
                    match v["i"].as_u64().map(|i| i as usize) {
                        Some(i) if i < self.home.len() => self.home[i] = homepage::Site { at: self.home[i].at, ..site },
                        None if self.home.len() < homepage::MAX_SITES => self.home.push(site),
                        _ => return,
                    }
                    self.home_changed();
                }
            }
            "home_move" => {
                let (from, to) = (v["from"].as_u64().unwrap_or(u64::MAX) as usize, v["to"].as_u64().unwrap_or(u64::MAX) as usize);
                if from.max(to) < self.home.len() {
                    self.home_before();
                    let x = self.home.remove(from);
                    self.home.insert(to, homepage::Site { at: None, ..x });
                    self.home_changed();
                }
            }
            "home_del" => {
                if let Some(i) = v["i"].as_u64().map(|i| i as usize).filter(|i| *i < self.home.len()) {
                    self.home_before();
                    self.home.remove(i);
                    self.home_changed();
                }
            }
            "home_place" => {
                let (what, at) = (s("what"), serde_json::from_value::<homelook::Place>(v["at"].clone()).ok().and_then(homelook::Place::clean));
                self.home_before();
                match what.strip_prefix("s:") {
                    Some(i) => {
                        if let Some(x) = i.parse::<usize>().ok().and_then(|i| self.home.get_mut(i)) {
                            x.at = at;
                        }
                    }
                    None => self.look.place(&what, at),
                }
                self.home_changed();
            }
            "home_hide" | "home_show" => {
                self.home_before();
                if s("c") == "home_hide" {
                    self.look.hide(&s("what"));
                } else {
                    self.look.show(&s("what"));
                }
                self.home_changed();
            }
            "home_words" => {
                if let Ok(w) = serde_json::from_value::<homelook::Words>(v["words"].clone()) {
                    self.home_before();
                    self.look.write(&s("id"), w);
                    self.home_changed();
                }
            }
            "home_reset" => {
                self.home_before();
                self.look = Default::default();
                for x in &mut self.home {
                    x.at = None;
                }
                self.home_changed();
            }
            "home_undo" => {
                if let Some((sites, look)) = self.undo.1.pop() {
                    (self.home, self.look) = (sites, look);
                    self.home_changed();
                }
            }
            "home_done" => self.home_done(),
            "home_edit" => self.home_edit(false),
            "default" => {
                if !opener::register() {
                    message_box("Default browser", "Interust could not enter itself in the list of browsers of Windows.");
                } else if !opener::settings() {
                    message_box("Default browser", "Open the Windows settings, then Apps, Default apps, Interust, and choose it there for HTTP and HTTPS.");
                }
            }
            "open_behind" => {
                let url = s("url");
                if url.starts_with("http://") || url.starts_with("https://") {
                    let incog = self.tabs.get(self.active).is_some_and(|t| t.incognito);
                    self.open_tab(Some(url), incog, None, true, None);
                }
            }
            "copy" => native::copy(&s("text")),
            // the window came to the front, and nothing in it has the keyboard
            "refocus" if native::nobody() => {
                if !native::focus_again() {
                    self.focus_page();
                }
            }
            "hide" => {
                self.ui_hidden = !self.ui_hidden;
                let was = self.panel.take().is_some();
                self.show_active();
                self.apply_layout();
                if was {
                    self.focus_page();
                }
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
                self.push_state();
                native::focus_url();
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

    fn home_json(&self) -> String {
        in_script(&json!(self.home))
    }

    fn look_json(&self) -> String {
        in_script(&json!(self.look))
    }

    /// Before something on the home page changes: "Undo" goes back to this.
    fn home_before(&mut self) {
        let Some(n) = native::editing() else {
            self.undo.1.clear();
            return;
        };
        if self.undo.0 != n {
            self.undo = (n, Vec::new());
        }
        if self.undo.1.len() >= 15 {
            self.undo.1.remove(0);
        }
        self.undo.1.push((self.home.clone(), self.look.clone()));
    }

    /// "Customize", from anywhere: on the home page of the tab in front, or on one in a new tab.
    fn home_edit(&mut self, add: bool) {
        self.close_panel();
        if self.tabs.get(self.active).is_none_or(|t| t.home == Home::No || !t.url.is_empty()) {
            self.new_tab(None, false, None);
        }
        if self.web_home() {
            // the web page cannot be changed, ours can; it goes back afterwards
            self.home_own = 2;
            self.settle_home(self.active);
        }
        self.show_active();
        native::customize();
        self.home_own = self.home_own.min(1);
        if add {
            native::add_site();
        }
        self.push_state();
    }

    /// "Customize" was closed.
    fn home_done(&mut self) {
        self.undo.1 = Vec::new();
        if std::mem::take(&mut self.home_own) > 0 && self.active < self.tabs.len() {
            self.settle_home(self.active);
            self.show_active();
        }
    }

    fn push_sites(&self) {
        let undo = native::editing().is_some_and(|n| n == self.undo.0) && !self.undo.1.is_empty();
        native::call("home_look", &json!({"look": self.look, "undo": undo}));
        native::call("sites", &json!(self.home));
    }

    fn home_changed(&mut self) {
        save_json("home.json", &self.home);
        save_json("home-look.json", &self.look);
        self.push_sites();
        let js = format!("window.__rbHome&&window.__rbHome({},{})", self.home_json(), self.look_json());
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
        if raw == "edit" || raw == "add" {
            if self.tabs.get(self.active).is_some_and(|t| t.id == id) {
                self.home_edit(raw == "add");
            }
            return;
        }
        if raw == "wall!" {
            self.wall_sent = true; // the short way does not work on this computer
            return self.show_wallpaper(Some(id), false);
        }
        if raw == "wallbad" {
            // neither Windows nor the web engine can play it
            if self.settings.wall_made.starts_with('z') {
                self.set_wallpaper("");
                message_box("Wallpaper", BAD_FILM);
            }
            return;
        }
        if raw == "wall?" {
            // read from the disk each time, so that the picture takes no memory in between
            return self.show_wallpaper(Some(id), false);
        }
        if let Some(x) = raw.strip_prefix("filmd=") {
            if let [wall, key, n, ms] = x.split('|').collect::<Vec<_>>()[..] {
                if wall == self.wall_id.to_string() && key == self.wall_key() {
                    self.film_made(id, key, n.parse().unwrap_or(0), ms.parse().unwrap_or(0));
                }
            }
            return;
        }
        if let Some((n, x)) = raw.strip_prefix("film").and_then(|x| x.split_once(':')) {
            if let Some((ms, b)) = x.split_once(':') {
                if let (Ok(n), Ok(ms)) = (n.parse(), ms.parse()) {
                    self.film_piece(id, n, ms, b);
                }
            }
            return;
        }
        if let Some((wall, n)) = raw.strip_prefix("wallv?").and_then(|x| x.split_once(':')) {
            if wall == self.wall_id.to_string() {
                self.send_piece(id, n.parse().unwrap_or(u64::MAX));
            }
        }
    }

    /// `img`: the picture, "" for none.
    fn set_wallpaper(&mut self, img: &str) {
        let file = data_dir().join("wallpaper.txt");
        if !img.is_empty() && !homepage::is_wallpaper(img) {
            return;
        }
        let _ = fs::remove_file(data_dir().join("wallpaper.bin"));
        let _ = fs::remove_file(data_dir().join("wallpaper.part"));
        if img.is_empty() {
            let _ = fs::remove_file(file);
        } else if fs::write(file, img).is_err() {
            return;
        }
        self.film_next = (0, u64::MAX);
        let _ = fs::remove_file(film_part());
        self.wall_id += 1;
        self.settings.wallpaper = !img.is_empty();
        self.settings.wall_move.clear();
        self.settings.wall_made.clear();
        self.stop_making();
        native::wallpaper(None, 0);
        self.wall_there = None;
        let _ = fs::remove_file(film_file());
        save_json("settings.json", &self.settings);
        // The engine keeps much of what a page once needed for unpacking pictures and videos. So every
        // home page that is a web page starts anew, in a process of its own, and the old ones end.
        self.homes_anew(false);
        self.push_state();
    }

    fn homes_anew(&mut self, focus: bool) {
        let web = self.web_home();
        let ids: Vec<u64> = self.tabs.iter().filter(|t| t.home == Home::Web && !t.discarded).map(|t| t.id).collect();
        for id in ids {
            if web {
                self.renew_home(id, focus);
            } else if let Some(i) = self.tabs.iter().position(|t| t.id == id) {
                self.drop_page(i);
                self.to_home(i);
            }
        }
        if self.active < self.tabs.len() {
            self.settle_home(self.active);
        }
        self.show_active();
    }

    /// The quality that the user wants the moving wallpaper to have.
    fn wall_key(&self) -> String {
        format!("{}-{}", self.settings.wall_q, self.settings.wall_fps)
    }

    /// The next picture of the film that a home page makes (see film.rs), and its time.
    fn film_piece(&mut self, tab: u64, n: u64, ms: u32, b64: &str) {
        if n == 0 {
            let _ = fs::remove_file(film_part());
            self.film_next = (tab, 0);
        }
        if self.film_next.0 != tab {
            // another home page has begun one meanwhile: this one begins anew
            return self.show_wallpaper(Some(tab), false);
        }
        let room = fs::metadata(film_part()).map_or(0, |m| m.len()) < film::ALL_MAX;
        let b = webstore::unbase64(b64).filter(|b| n == self.film_next.1 && room && b.starts_with(&[0xFF, 0xD8]));
        let ok = b.is_some_and(|b| {
            let f = fs::OpenOptions::new().create(true).append(true).open(film_part());
            f.and_then(|mut f| f.write_all(&film::head(ms, b.len() as u32)).and_then(|_| f.write_all(&b))).is_ok()
        });
        self.film_next.1 = if ok { n + 1 } else { u64::MAX };
    }

    /// The film is complete, or could not be made (`n`: 0). `ms`: how long it is.
    fn film_made(&mut self, tab: u64, key: &str, n: u64, ms: u32) {
        if n > 0 && self.film_next.0 != tab {
            return self.show_wallpaper(Some(tab), false);
        }
        let whole = n > 0 && ms > 0 && self.film_next.1 == n;
        self.film_next = (0, u64::MAX);
        let made = whole
            && fs::OpenOptions::new().append(true).open(film_part()).and_then(|mut f| f.write_all(&film::tail(n as u32, ms))).is_ok()
            && film::check(&film_part()).is_some()
            && {
                native::wallpaper(None, 0); // (the old one may still be playing)
                self.wall_there = None;
                fs::rename(film_part(), film_file()).is_ok()
            };
        self.settings.wall_made = if made { key.into() } else { format!("z{key}") };
        save_json("settings.json", &self.settings);
        let _ = fs::remove_file(film_part());
        if made {
            self.wall_id += 1;
            if let Some(s) = still_of(&film_file()).filter(|_| fs::metadata(data_dir().join("wallpaper.txt")).map_or(0, |m| m.len()) < 1000) {
                let _ = fs::write(data_dir().join("wallpaper.txt"), s);
            }
            // our own home page shows it, and the web engine can go
            self.homes_anew(false);
        }
        self.push_state();
    }

    /// Is the web page to try making the film? (Not of a moving WebP: a page cannot read its pictures one by one.)
    fn film_wanted(&self) -> bool {
        let s = &self.settings;
        s.wall_move != "image/webp" && s.wall_made == format!("x{}", self.wall_key())
    }

    /// "Change wallpaper": a picture is used at once, a video or a moving picture after its film is made.
    fn choose_wallpaper(&mut self) {
        let kinds: Vec<&str> = pics::KINDS.iter().chain(&["mp4", "m4v", "webm"]).copied().collect();
        let mut d = rfd::FileDialog::new().set_title("Choose a wallpaper").add_filter("Pictures and videos", &kinds).add_filter("All files", &["*"]);
        d = d.set_parent(&self.window);
        let Some(file) = d.pick_file() else { return };
        native::call("home_err", &json!(""));
        if let Err(e) = self.take_wallpaper(&file) {
            // where it was chosen
            if self.home_seen() {
                native::call("home_err", &json!(e));
            } else {
                message_box("Wallpaper", &e);
            }
        }
    }

    fn take_wallpaper(&mut self, file: &Path) -> Result<(), String> {
        let mut head = Vec::new();
        let size = fs::File::open(file).and_then(|f| { let n = f.metadata()?.len(); f.take(4096).read_to_end(&mut head).map(|_| n) }).map_err(|_| "The file could not be read.".to_string())?;
        let Some(kind) = homepage::moving_kind(&head) else {
            let m = self.window.current_monitor().map(|m| m.size()).unwrap_or(tao::dpi::PhysicalSize::new(1920, 1080));
            let bg = paint::hex(&self.settings.theme.bg).unwrap_or((0, 0, 0));
            let bad = if head.get(4..8) == Some(b"ftyp") { BAD_FILM } else { "That file is not a picture Interust can open." };
            let img = pics::new_wallpaper(file, (m.width, m.height), bg).ok_or(bad)?;
            self.set_wallpaper(&img);
            return Ok(());
        };
        if size > homepage::MOVE_MAX {
            return Err("That one is too large. Choose one of at most 40 MB; a short loop of 10 to 20 seconds is best.".into());
        }
        self.stop_making();
        fs::copy(file, film_source(kind)).map_err(|_| "The file could not be copied. Is there room on the disk?".to_string())?;
        self.make_film(kind, true);
        Ok(())
    }

    fn stop_making(&mut self) {
        if let Some((_, mut p, _, new)) = self.making.take() {
            let _ = p.kill();
            let _ = p.wait();
            let _ = fs::remove_file(film_part());
            if let Some(k) = new {
                let _ = fs::remove_file(film_source(&k));
            }
            native::call("home_note", &json!(""));
        }
    }

    /// Starts making the film of the wallpaper there is, if it is missing or has another quality.
    fn check_film(&mut self) {
        let s = &self.settings;
        if !s.wallpaper || !s.wall_play || s.wall_move.is_empty() || s.wall_made.starts_with(['x', 'z']) && s.wall_made[1..] == self.wall_key() {
            // (a new one on its way goes on)
            if self.making.as_ref().is_some_and(|m| m.3.is_none()) {
                self.stop_making();
            }
            return;
        }
        let key = self.wall_key();
        if self.making.as_ref().is_some_and(|m| m.2 == key) {
            return;
        }
        // a new wallpaper on its way begins anew with the new quality
        if let Some(kind) = self.making.as_ref().and_then(|m| m.3.clone()) {
            if let Some((_, mut p, _, _)) = self.making.take() {
                let _ = p.kill();
                let _ = p.wait();
            }
            return self.make_film(&kind, true);
        }
        self.stop_making();
        if self.settings.wall_made == key && film::check(&film_file()).is_some() {
            return;
        }
        let kind = self.settings.wall_move.clone();
        let from = film_source(&kind);
        let _ = fs::remove_file(&from);
        let bin = data_dir().join("wallpaper.bin");
        // (its name has to tell Windows what it is; a second name for the same file costs nothing)
        if fs::hard_link(&bin, &from).or_else(|_| fs::copy(&bin, &from).map(|_| ())).is_ok() {
            self.make_film(&kind, false);
        }
    }

    fn make_film(&mut self, kind: &str, new: bool) {
        self.next_id += 1;
        let (n, proxy) = (self.next_id, self.proxy.clone());
        let or = |v: u32, best: u32| if v == 0 { best } else { v };
        let s = &self.settings;
        let (from, to) = (film_source(kind), film_part());
        let j = maker::Job { file: &from, kind, q: or(s.wall_q.into(), 1080), fps: or(s.wall_fps.into(), 30), bg: s.theme.bg.clone(), to: &to };
        let r = maker::start(j, move |w| {
            let _ = proxy.send_event(UserEvent::Film(n, w));
        });
        match r {
            Ok(p) => {
                self.making = Some((n, p, self.wall_key(), new.then(|| kind.to_string())));
                native::call("home_note", &json!("Getting the wallpaper ready\u{2026}"));
            }
            Err(_) => native::call("home_err", &json!("The wallpaper could not be made ready.")),
        }
    }

    fn on_film(&mut self, n: u64, w: maker::Word) {
        if self.making.as_ref().map(|m| m.0) != Some(n) {
            return;
        }
        let ok = match w {
            maker::Word::Part(p) => return native::call("home_note", &json!(format!("Getting the wallpaper ready: {p}%"))),
            maker::Word::Over(ok) => ok,
        };
        let Some((_, mut p, key, new)) = self.making.take() else { return };
        let _ = p.kill(); // (it may hang)
        let _ = p.wait();
        native::call("home_note", &json!(""));
        let ok = ok && film::check(&film_part()).is_some();
        let kind = new.clone().unwrap_or_else(|| self.settings.wall_move.clone());
        let from = film_source(&kind);
        native::wallpaper(None, 0); // the one that plays lets go of its file
        self.wall_there = None;
        if new.is_some() {
            let still = if ok { still_of(&film_part()) } else { Some(NO_STILL.to_string()) };
            let moved = still.is_some_and(|s| fs::write(data_dir().join("wallpaper.txt"), s).is_ok()) && fs::rename(&from, data_dir().join("wallpaper.bin")).is_ok();
            if !moved {
                let _ = fs::remove_file(&from);
                let _ = fs::remove_file(film_part());
                native::call("home_err", &json!("The wallpaper could not be saved."));
                return self.show_active();
            }
            self.settings.wallpaper = true;
            self.settings.wall_play = true;
            self.settings.wall_move = kind;
        } else {
            let _ = fs::remove_file(&from);
        }
        let done = ok && fs::rename(film_part(), film_file()).is_ok();
        if !done {
            let _ = fs::remove_file(film_part());
            let _ = fs::remove_file(film_file());
        }
        // what Windows cannot unpack, the web engine often can
        self.settings.wall_made = if done { key } else { format!("x{key}") };
        self.wall_id += 1;
        save_json("settings.json", &self.settings);
        self.homes_anew(false);
        self.push_state();
    }

    /// Puts a new home page, as a web page, in the place of what the tab shows.
    fn renew_home(&mut self, id: u64, focus: bool) {
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return };
        self.next_id += 1;
        let (new, incog) = (self.next_id, self.tabs[i].incognito);
        // first, or the new page could be put into the same process
        if let Some(w) = std::mem::take(&mut self.tabs[i].webview).0 {
            wvext::close(&w);
        }
        let page = self.make_page(new, None, incog, true, None);
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return };
        let ok = page.is_ok();
        let t = &mut self.tabs[i];
        t.webview = View(page.ok());
        if ok {
            t.id = new;
            (t.home, t.from_home, t.pending) = (Home::Web, false, Some(Instant::now()));
            popups::closed(id);
            self.show_active();
            if focus && i == self.active && self.panel.is_none() {
                self.focus_page();
            }
            self.engine_began();
        } else {
            (t.home, t.pending) = (Home::Own, None);
            self.no_engine();
        }
        self.push_state();
    }

    /// Only one piece is in memory at a time, and only when a home page asks for it.
    fn send_piece(&self, tab: u64, n: u64) {
        use std::io::Seek;
        let mut b = Vec::new();
        if let Some(at) = n.checked_mul(homepage::PIECE).filter(|at| *at < homepage::MOVE_MAX) {
            let _ = fs::File::open(data_dir().join("wallpaper.bin")).and_then(|mut f| {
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
        if on {
            self.check_default(); // back from the Windows settings, perhaps
        }
        native::film_play(on && !self.minimized);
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
                let len = fs::metadata(data_dir().join("wallpaper.bin")).map_or(0, |m| m.len());
                if len > 0 {
                    o["move"] = json!({"id": n, "k": s.wall_move, "n": len.div_ceil(homepage::PIECE), "src": format!("{at}/move?{n}")});
                    if self.film_wanted() {
                        let or = |v: u32, best: u32| if v == 0 { best } else { v };
                        o["move"]["make"] = json!({"key": self.wall_key(), "q": or(s.wall_q.into(), 1080), "fps": or(s.wall_fps.into(), 30)});
                    }
                }
            }
        }
        let js = format!("window.__rbWall&&(window.__rbWall({o}),window.__rbWallPlay({}))", self.focused);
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
            let res = translate_ms::translate(&key, &region, &to, &q);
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
            self.open_from(id, translate::google_text(text.trim(), &to), None, false);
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
        self.push_lists();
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
                self.crx_done();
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
            self.crx_done();
            return;
        }
        let proxy = self.proxy.clone();
        self.need_engine();
        let Some(w) = self.engine_view() else {
            let _ = fs::remove_dir_all(&dest);
            return self.crx_done();
        };
        chrome_ext::add(w, &dest, move |r| {
            let _ = proxy.send_event(UserEvent::CrxAdded(p.id, p.name, r));
        });
    }

    fn crx_done(&mut self) {
        self.crx_busy = false;
        self.push_lists();
    }

    fn on_crx_added(&mut self, id: String, name: String, r: Result<(), String>) {
        self.crx_done();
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
        let Some(w) = self.engine_view() else { return };
        chrome_ext::list(w, move |l| {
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
        self.crx_want.insert(id.clone(), (on, Instant::now()));
        self.push_lists();
        self.need_engine();
        let Some(w) = self.engine_view() else { return };
        let proxy = self.proxy.clone();
        chrome_ext::set_enabled(w, id.clone(), on, move |known| {
            let _ = proxy.send_event(if known || !on { UserEvent::CrxChanged } else { UserEvent::CrxMissing(id) });
        });
    }

    /// The folder is there but the profile forgot it (its data folder was deleted, say).
    fn crx_again(&mut self, id: String) {
        let Some(w) = self.engine_view() else { return };
        let changed = self.crx_changed();
        chrome_ext::add(w, &crx_dir().join(&id), move |r| {
            if let Err(e) = r {
                message_box("Extension not loaded", &e);
            }
            changed();
        });
    }

    fn crx_remove(&mut self, id: String) {
        if !crx_installed().contains(&id) {
            return;
        }
        let dir = crx_dir().join(&id);
        let changed = self.crx_changed();
        self.need_engine();
        let Some(w) = self.engine_view() else { return };
        chrome_ext::remove(w, id, move || {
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
            self.bookmarks.insert(0, Bookmark { url, title, folder: String::new() });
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
                "wall_q" => s.wall_q = n.filter(|n| [0, 1440, 720, 480].contains(n)).unwrap_or(0) as u16,
                "wall_fps" => s.wall_fps = n.filter(|n| [0, 60, 24, 15].contains(n)).unwrap_or(0) as u8,
                "wall_dim" => s.wall_dim = n.unwrap_or(30).min(90) as u8,
                "safe_sites" => s.safe_sites = b.unwrap_or(s.safe_sites),
                "suggest" => s.suggest = b.unwrap_or(s.suggest),
                "auto_update" => s.auto_update = b.unwrap_or(s.auto_update),
                "pw_on" => s.pw_on = b.unwrap_or(s.pw_on),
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
                        if settings::LANGS.iter().any(|l| l.0 == x) {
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
            native::dim(self.settings.wall_dim);
            self.show_wallpaper(None, true);
        }
        if ["wall_play", "wall_q", "wall_fps"].contains(&k) {
            self.check_film();
            self.homes_anew(false);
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
            self.arm_pages();
            self.share_limit();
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
        taken::end();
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
        if self.tabs[i].home == Home::Own {
            return; // a page that waits behind the home page
        }
        let shown = bridge::shown(&u);
        if self.tabs[i].home == Home::No && shown.is_empty() && self.tabs[i].from_home {
            // the address led to no page (a download): the home page stays
            self.drop_page(i);
            return self.to_home(i);
        }
        if self.tabs[i].home == Home::Web && !shown.is_empty() {
            self.tabs[i].home = Home::No;
        } else if self.tabs[i].home == Home::No && shown.is_empty() {
            self.tabs[i].home = Home::Web;
        }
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
        if self.tabs[i].discarded || self.tabs[i].home == Home::Own || self.tabs[i].title == title {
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
        self.data_dirty |= remember(&mut self.history, url, title);
    }

    /// A page finished loading: if settings changed since this tab was created, refresh
    /// the page's live shield settings.
    fn on_loaded(&mut self, id: u64) {
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return };
        if self.tabs[i].discarded {
            return;
        }
        if self.tabs[i].webview.0.is_none() {
            return;
        }
        // an address that was opened but led to no page of its own (a download, no answer)
        if let Ok(u) = self.tabs[i].webview.url() {
            self.on_url(id, u);
        }
        self.page_seen(id);
        let Some(i) = self.tabs.iter().position(|t| t.id == id && t.home != Home::Own) else { return };
        if self.tabs[i].url.is_empty() {
            let _ = self.tabs[i]
                .webview
                .evaluate_script(&format!("window.__rbHome&&window.__rbHome({},{})", self.home_json(), self.look_json()));
        }
        // per-site zoom
        let host = host_of(&self.tabs[i].url);
        let z = self.zoom.get(&host).copied().unwrap_or(1.0);
        let _ = self.tabs[i].webview.zoom(z);
        self.pw_loaded(i);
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
        native::call("fs", &if self.fs_note { json!(site) } else { Value::Null });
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
        let was = self.panel.take().is_some();
        self.show_active();
        self.sync_window_fs();
        self.apply_layout();
        if was {
            self.focus_page();
        }
        self.push_state();
    }

    /// A page asks for a new window.
    fn on_popup(&mut self, src: u64, url: String, ask: Option<wvext::Ask>) {
        let page = self.tabs.iter().find(|t| t.id == src).map(|t| t.url.clone()).unwrap_or_default();
        let from_extension = url.starts_with("chrome-extension://") && page.starts_with("chrome-extension://");
        if !(url.starts_with("http://") || url.starts_with("https://") || from_extension) {
            return;
        }
        match popups::popup(src, &page, &url) {
            popups::Say::Link => {
                popups::fresh(self.next_id + 1, &page, false);
                let tied = ask.as_ref().is_some_and(|a| a.sized());
                self.open_from(src, url, ask, tied);
            }
            popups::Say::Open(strict) => {
                // many windows from one click
                if self.settings.shields && self.settings.block_popups && self.last_popup.elapsed() < Duration::from_millis(1500) {
                    return;
                }
                self.last_popup = Instant::now();
                popups::fresh(self.next_id + 1, &page, strict);
                self.open_from(src, url, ask, true);
            }
            popups::Say::Wait => self.wait_popup(src, url, true, ask),
            popups::Say::Ad => self.popup_blocked(src, url, true),
        }
    }

    /// Opens an address in a new tab next to what tab `src` belongs to. `tied`: the two pages need each other.
    fn open_from(&mut self, src: u64, url: String, ask: Option<wvext::Ask>, tied: bool) {
        let (inc, grp, opener) = self
            .tabs
            .iter()
            .find(|t| t.id == src)
            .map(|t| (t.incognito, t.group, t.url.clone()))
            .unwrap_or((false, None, String::new()));
        let (tied, id) = (tied && ask.is_some(), self.next_id + 1);
        self.open_tab(Some(url), inc, grp, false, ask);
        if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
            t.opener = opener;
            t.tied = tied.then_some(src);
        }
    }

    fn wait_popup(&mut self, tab: u64, url: String, popup: bool, ask: Option<wvext::Ask>) {
        if self.waiting.len() >= 8 {
            return;
        }
        self.waiting.push((tab, url, popup, Instant::now(), ask));
        let p = self.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(250));
            let _ = p.send_event(UserEvent::PopupCheck);
        });
    }

    fn check_popups(&mut self) {
        let (due, later) = std::mem::take(&mut self.waiting).into_iter().partition(|w: &(u64, String, bool, Instant, Option<wvext::Ask>)| w.3.elapsed() >= Duration::from_millis(240));
        self.waiting = later;
        for (tab, url, popup, _, ask) in due {
            if !popups::has_link(tab, &url) {
                if ask.is_some() {
                    // The page may stand still while it waits for its window, and with it the word from a
                    // frame inside it. So it gets none, and a moment more; a tab would stand alone then.
                    drop(ask);
                    self.wait_popup(tab, url, popup, None);
                } else {
                    self.popup_blocked(tab, url, popup);
                }
            } else if popup {
                self.on_popup(tab, url, ask);
            } else if let Some(t) = self.tabs.iter().find(|t| t.id == tab) {
                popups::wanted(tab, &url);
                let _ = t.webview.load_url(&url);
            }
        }
    }

    /// A page closed itself. That counts for windows that a page opened: signing in is done, for example,
    /// and the page that wanted it comes back to the front. Any other tab belongs to the user.
    fn page_over(&mut self, id: u64) {
        let Some(t) = self.tabs.iter().find(|t| t.id == id).filter(|t| !t.opener.is_empty()) else { return };
        let (url, front) = (t.url.clone(), self.tabs.get(self.active).is_some_and(|t| t.id == id));
        let from = |o: &&Tab| o.id != id && if t.tied.is_some() { t.tied == Some(o.id) } else { o.url == t.opener };
        let back = self.tabs.iter().find(from).map(|o| o.id);
        if self.tabs.len() == 1 {
            self.new_tab(None, false, None);
        }
        self.close_tab(id);
        if self.closed.last() == Some(&url) {
            self.closed.pop(); // nothing to come back to
        }
        if let Some(i) = self.tabs.iter().position(|t| Some(t.id) == back).filter(|&i| front && i != self.active) {
            self.activate(i);
            self.push_state();
        }
    }

    /// Two pages that work together, one opened by the other: neither may be put to sleep meanwhile.
    fn working(&self, t: &Tab) -> bool {
        let long = Duration::from_secs(1800);
        let pair = |a: &Tab, b: &Tab| a.tied == Some(b.id) && a.last_active.elapsed().min(b.last_active.elapsed()) < long;
        self.tabs.iter().any(|o| pair(o, t) || pair(t, o))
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
            self.wait_popup(id, url, false, None);
        }
    }

    fn popup_blocked(&mut self, tab: u64, url: String, popup: bool) {
        let page = self.tabs.iter().find(|t| t.id == tab).map(|t| t.url.clone()).unwrap_or_default();
        let say = json!({"to": host_of(&url), "from": popups::site(&host_of(&page)), "url": url, "popup": popup});
        self.blocked = Some((tab, page, url, popup));
        native::call("blocked", &say);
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
            _ => self.open_from(tab, url, None, false),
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
                        later: false, fresh: false, one: false, held: false, moved: 0, secs: 0.0,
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
            self.share_limit();
            self.carriers_over();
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
        self.share_limit();
        self.carriers_over();
        self.push_dl();
        self.push_state();
    }

    // ---------------------------------------------------------- fast downloads (the helper)

    /// Small files are quicker without a helper. With a speed limit it takes nearly all of them,
    /// since only it can hold to one; while a download waits for a new link, any file may be it.
    fn set_fast_min(&self) {
        let s = &self.settings;
        wvext::set_fast_min(if !s.dl_fast && s.dl_limit_kb == 0 {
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
        dlhelper::Cmd::Opts { limit: self.shared, conns: if self.settings.dl_fast { self.settings.dl_conns } else { 1 } }
    }

    fn eng_send(&mut self, cmd: dlhelper::Cmd) {
        let (opts, proxy) = (self.eng_opts(), self.proxy.clone());
        self.engine.send(&cmd, opts, move |gen, v| {
            let _ = proxy.send_event(UserEvent::Eng(gen, v));
        });
    }

    // (a download of the web engine is either all its own, or read out of it in taken.rs)
    fn op_offered(id: u64, on: bool) {
        if taken::has(id) { taken::offered(id, on) } else { wvext::offered(id, on) }
    }
    fn op_give_up(id: u64, helpers: &str) -> bool {
        taken::give_up(id) || wvext::give_up(id, helpers)
    }
    fn op_control(id: u64, what: &str) {
        if taken::has(id) { taken::control(id, what) } else { wvext::control(id, what) }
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
        if let Some(d) = self.downloads.iter_mut().find(|d| d.id == o.op) {
            d.page = page.clone();
        }
        self.offers.insert(id, (o.op, o.url.clone(), page.clone()));
        Self::op_offered(o.op, true);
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
            for (_, (op, ..)) in self.offers.drain() {
                Self::op_offered(op, false);
            }
            let lost: Vec<u64> = self
                .downloads
                .iter()
                .filter(|d| d.engine && (d.state == "downloading" || d.state == "waiting"))
                .map(|d| d.id)
                .collect();
            self.downloads.iter_mut().for_each(|d| d.held = false);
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
                if !Self::op_give_up(op, v["path"].as_str().unwrap_or("")) {
                    // WebView2 finished first, or the user cancelled; what the helper has is of no use
                    if !refreshed {
                        self.unwanted.insert(id);
                    }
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
                if max > 0 && self.dl_running() > max && v["one"] != true {
                    self.engine.write(&dlhelper::Cmd::Stop { id });
                    self.dl_local(id, "queued", "");
                }
                self.save_dls();
            }
            "reject" => {
                // WebView2 simply goes on with its download
                if let Some((op, ..)) = self.offers.remove(&id) {
                    Self::op_offered(op, false);
                    if op != id {
                        if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
                            d.note = "That was a different file.".into();
                        }
                        self.push_dl();
                    }
                }
            }
            "up" if self.unwanted.contains(&id) => {
                // it was as quick, and its file lies beside the other one
                if v["state"] == "done" {
                    self.unwanted.remove(&id);
                    let twice = v["path"].as_str().unwrap_or("");
                    let own = self.downloads.iter().find(|d| d.id == id).map(|d| d.path.clone()).unwrap_or_default();
                    if !twice.is_empty() && !dlwatch::same_place(twice, &own) {
                        let _ = fs::remove_file(twice);
                    }
                }
            }
            // (it was said before the pause)
            "up" if v["state"] == "downloading" && self.downloads.iter().any(|d| d.id == id && d.held) => {}
            "up" => {
                if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
                    d.one = v["one"].as_bool().unwrap_or(d.one);
                    d.held = false;
                }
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
        if !d.engine && what == "limit" {
            d.limit = n;
            taken::set_limit(id, n);
            self.push_dl();
            return;
        }
        if !d.engine && what == "solo" {
            // it began before there was a limit: once more, through a page of our own
            let (url, page, path, total, incog) = (d.url.clone(), d.page.clone(), PathBuf::from(&d.path), d.total, d.incog);
            if !url.starts_with("http") || !Self::op_give_up(id, "") {
                return;
            }
            self.offers.retain(|_, o| o.0 != id);
            taken::again(id, &url, &engine::referer(&page, &url), &path, total, incog, self.dl_ears(0));
            return;
        }
        if !d.engine {
            if what == "cancel" && d.state == "failed" {
                self.dl_forget(id);
            }
            Self::op_control(id, what);
            return;
        }
        match what {
            "pause" => {
                self.dl_stop(id);
                self.dl_local(id, "paused", "");
                self.pump();
            }
            "resume" if d.held => {
                d.held = false;
                self.engine.write(&dlhelper::Cmd::Hold { id, on: false });
                self.dl_local(id, "downloading", "");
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
                    self.unwanted.insert(id);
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

    /// For a pause.
    fn dl_stop(&mut self, id: u64) {
        let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) else { return };
        d.held = d.one && d.state == "downloading";
        self.engine.write(&if d.held { dlhelper::Cmd::Hold { id, on: true } } else { dlhelper::Cmd::Stop { id } });
    }

    fn dl_start(&mut self, id: u64) {
        if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id && d.one) {
            // what is there of it is of no use
            let path = PathBuf::from(&d.path);
            if !d.fresh {
                dlhelper::remove_parts(&path);
                d.path = path.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
            }
            (d.fresh, d.one, d.held, d.got) = (true, false, false, 0);
        }
        let Some(url) = self.downloads.iter().find(|d| d.id == id).map(|d| d.url.clone()) else { return };
        self.dl_local(id, "downloading", "");
        let proxy = self.proxy.clone();
        self.need_engine();
        let Some(w) = self.engine_view() else { return };
        wvext::identity(w, &url, move |c, agent| {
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
                Self::op_control(id, "pause");
                continue;
            }
            if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
                d.later = false;
            }
            if what == "pause" {
                self.dl_stop(id);
                self.dl_local(id, "paused", "");
            } else if self.downloads.iter().any(|d| d.id == id && d.held) {
                self.dl_do(id, "resume", 0);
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
        screens::links_found(&g);
    }

    fn add_links(&mut self, v: &Value) {
        let (later, page) = (v["later"].as_bool().unwrap_or(false), v["page"].as_str().unwrap_or("").to_string());
        // (the engine is not started only to be asked for the folder)
        let (dirs, normal) = (self.dirs(), self.engine_view().map_or_else(system::downloads_dir, wvext::default_dir));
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
                    later, fresh: true, one: false, held: false, moved: 0, secs: 0.0, sample: (Instant::now(), 0),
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
                one: d.one,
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
                got: if d.one { 0 } else { d.got },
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
                one: d.one,
                held: false,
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
        {
            // the whole list only while it is on screen; it can be hundreds long
            // The web engine cannot keep to a speed limit. Where the helper could not take the file over, the
            // card says so, and offers to begin again with the helper alone.
            let capped = self.settings.dl_limit_kb > 0;
            let say = |d: &Download| {
                let mut v = json!(d);
                let held = taken::has(d.id);
                if held {
                    v["held"] = json!(true);
                    v["stay"] = json!(taken::stays(d.id));
                    v["limited"] = json!(capped || d.limit > 0);
                }
                if capped && !held && !d.engine && d.state == "downloading" && now().saturating_sub(d.time) > 2 && !self.offers.values().any(|o| o.0 == d.id) {
                    v["free"] = json!(if d.url.starts_with("http") { 2 } else { 1 });
                }
                v
            };
            if self.panel.as_deref() == Some("downloads") {
                screens::call("downloads", &json!(self.downloads.iter().map(say).collect::<Vec<_>>()));
            }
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
            native::call("dl", &json!([bar.iter().map(|d| say(d)).collect::<Vec<_>>(), n]));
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
        screens::call("memory", &json!(parts));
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
                    && !self.working(t)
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
        self.arm_pages();
        self.share_limit();
        self.carriers_over();
        self.rest();
        if self.tidy.is_some_and(|t| t.elapsed() > Duration::from_secs(1)) {
            self.tidy = None;
            give_back();
        }
        self.measure();
        // (what is kept for "Undo" only as long as it is there)
        if self.panel.as_deref() != Some("import") && self.import.busy.is_none() && !self.import.found.is_empty() {
            self.import = Import::default();
            give_back();
        }
        if self.home_own == 1 && native::editing().is_none() {
            self.home_done(); // (left by going to another tab)
        }
        self.check_minimized();
        self.check_front();
        self.pw_tick();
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
            && !self.downloads.iter().any(|d| d.engine && (d.held || d.state == "downloading" || d.state == "waiting"))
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
        // a switch that nothing came of goes back
        if self.crx_want.values().any(|w| w.1.elapsed() > Duration::from_secs(8)) {
            self.crx_want.clear();
            self.push_lists();
        }
        self.push_mem();
    }

    // ---------------------------------------------------------- pushing state to the UI

    fn push_mem(&self) {
        native::call("mem", &json!(self.mem_mb));
    }

    fn push_state(&self) {
        if self.tabs.is_empty() {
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
        let (pw, pw_ask) = self.pw_state();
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
            "default": self.default,
            "theme": theme,
            "menu": self.menu,
            "after": self.after,
            "pw": pw,
            "pw_ask": pw_ask,
            "power": self.power_at.map(|t| 60u64.saturating_sub(t.elapsed().as_secs())),
            "pinned": self.home.iter().any(|h| h.url == t.url),
            "can_pin": t.url.starts_with("http") && self.home.len() < homepage::MAX_SITES,
            "dl_active": self.downloads.iter().filter(|d| d.state == "downloading").count(),
        });
        native::call("state", &st);
        screens::call("state", &st);
    }

    fn push_lists(&self) {
        match self.panel.as_deref().unwrap_or("") {
            "history" => {
                let mut l: Vec<_> = self.history.iter().rev().filter(|h| self.finds(&h.title, &h.url)).take(LINES + 1).collect();
                let more = l.len() > LINES;
                l.truncate(LINES);
                screens::call("history", &json!({"list": l, "more": more, "any": !self.history.is_empty()}));
            }
            "bookmarks" => {
                // the folders in the order in which they come
                let mut folders: Vec<(&str, usize, bool)> = Vec::new();
                for b in self.bookmarks.iter().filter(|b| !b.folder.is_empty()) {
                    match folders.iter_mut().find(|f| f.0 == b.folder) {
                        Some(f) => f.1 += 1,
                        None => folders.push((&b.folder, 1, self.folds.contains(&b.folder))),
                    }
                }
                let find = !self.find.is_empty();
                // (each folder that is open has so many lines of its own)
                let (mut n, mut more) = (HashMap::new(), false);
                let l: Vec<_> = self
                    .bookmarks
                    .iter()
                    .filter(|b| if find { self.finds(&b.title, &b.url) } else { b.folder.is_empty() || self.folds.contains(&b.folder) })
                    .filter(|b| {
                        let n: &mut usize = n.entry(if find { "" } else { &b.folder }).or_default();
                        *n += 1;
                        more |= *n > LINES;
                        *n <= LINES
                    })
                    .collect();
                screens::call("bookmarks", &json!({"list": l, "folders": folders, "find": find, "more": more, "any": !self.bookmarks.is_empty()}));
            }
            "passwords" => self.push_passwords(),
            "import" => {
                let x = &self.import;
                let found: Vec<_> = x.found.iter().map(|f| [&f.name, &f.who]).collect();
                screens::call("import", &json!({"found": found, "no": x.no, "busy": x.busy, "said": x.said, "err": x.err, "undo": x.marks.len() + x.pages.len() > 0}));
            }
            "stats" => screens::call("stats", &json!(self.stats)),
            "downloads" => screens::call("downloads", &json!(self.downloads)),
            "settings" => self.push_update(),
            "extensions" => screens::call("extensions", &self.ext_list()),
            _ => {}
        }
    }

    fn finds(&self, title: &str, url: &str) -> bool {
        self.find.is_empty() || title.to_lowercase().contains(&self.find) || url.to_lowercase().contains(&self.find)
    }

    /// Everything on the Extensions screen.
    fn ext_list(&self) -> Value {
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
                            "enabled": self.crx_want.get(id).map(|w| w.0).or(self.crx_loaded.get(id).copied()).unwrap_or(!self.settings.crx_off.contains(id)),
                            "page": webstore::page_url(id, &dir).is_some()}))
            })
            .collect();
        json!({"extensions": exts, "chrome": chrome, "busy": self.crx_busy})
    }

    // ---------------------------------------------------------- event dispatch

    fn on_event(&mut self, ev: UserEvent) {
        match ev {
            UserEvent::Ui(m) => self.handle_ui(&m),
            UserEvent::Url(id, u) => {
                self.on_url(id, u);
                self.page_seen(id);
            }
            UserEvent::Title(id, t) => self.on_title(id, t),
            UserEvent::Fullscreen(id, on) => self.on_fullscreen(id, on),
            UserEvent::Home(id, raw) => self.on_home(id, &raw),
            UserEvent::Film(n, w) => self.on_film(n, w),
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
            UserEvent::NewTabFrom(id, u, n) => {
                let ask = wvext::ask(n);
                self.on_popup(id, u, ask)
            }
            UserEvent::PageOver(id) => self.page_over(id),
            UserEvent::NavStopped(id, u) => self.on_nav_stopped(id, u),
            UserEvent::PopupCheck => self.check_popups(),
            UserEvent::Front => self.check_front(),
            UserEvent::FsNoteOver => {
                self.fs_note = false;
                native::call("fs", &Value::Null);
                self.apply_layout();
            }
            UserEvent::Update(s) => self.on_update(s),
            UserEvent::Dl(i) => self.on_download(i),
            UserEvent::DlOffer(tab, o) => self.on_offer(tab, *o),
            UserEvent::DlAlone(id) => self.dl_alone(id),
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
            UserEvent::Link(u) => self.on_link(&u, false),
            UserEvent::Imported(g) => self.imported(g),
            UserEvent::Pw(id, source, kind, x) => self.on_pw(id, &source, &kind, x),
            UserEvent::PwOwner(a) => self.pw_owner(a),
            UserEvent::CrxRequest(link) => self.crx_install(&link),
            UserEvent::CrxReady(res) => self.on_crx_ready(res),
            UserEvent::CrxAdded(id, name, r) => self.on_crx_added(id, name, r),
            UserEvent::CrxChanged => self.crx_refresh(),
            UserEvent::CrxMissing(id) => self.crx_again(id),
            UserEvent::CrxState(l) => {
                self.crx_loaded = l.into_iter().collect();
                if !self.crx_checked {
                    self.crx_checked = true;
                    for id in crx_installed() {
                        if !self.crx_loaded.contains_key(&id) {
                            let changed = self.crx_changed();
                            if let Some(w) = self.engine_view() {
                                chrome_ext::add(w, &crx_dir().join(&id), move |_| changed());
                            }
                        }
                    }
                }
                // remembered, so that the list can be shown without the engine
                let have = crx_installed();
                let off: Vec<String> = have.iter().filter(|i| self.crx_loaded.get(*i) == Some(&false)).cloned().collect();
                if off != self.settings.crx_off || !self.settings.crx_seen {
                    (self.settings.crx_off, self.settings.crx_seen) = (off, true);
                    save_json("settings.json", &self.settings);
                }
                let now = &self.crx_loaded;
                self.crx_want.retain(|id, w| now.get(id) != Some(&w.0) && w.1.elapsed() < Duration::from_secs(5));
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
    if std::env::args().nth(1).as_deref() == Some(maker::ARG) {
        return maker::run();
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


/// Given to the program when it starts itself anew.
const AGAIN: &str = "--again";

/// Writes down when a process of the engine ends by itself.
fn watch_engine(w: &WebView) {
    wvext::on_failed(w, |what| {
        let file = data_dir().join("engine-log.txt");
        let old = fs::read_to_string(&file).unwrap_or_default();
        let from = old.len().saturating_sub(8000);
        let old = old.get(from..).unwrap_or("");
        let (day, m) = system::local_now();
        let _ = fs::write(&file, format!("{old}{day} {:02}:{:02} {} {what}\r\n", m / 60, m % 60, env!("CARGO_PKG_VERSION")));
    });
}

fn start() -> wry::Result<()> {
    // a second one would write over the settings of the first; that one shows its window instead
    let link = opener::given();
    if !tray::only_one(std::env::args().nth(1).as_deref() == Some(AGAIN), link.as_deref()) {
        return Ok(());
    }
    use_fixed_profile();
    let mut settings: Settings = load_json("settings.json");
    // what was left when Interust ended in the middle of making one
    let _ = fs::remove_file(film_part());
    let _ = fs::remove_file(data_dir().join("wallpaper.small")); // of versions before 0.19
    for k in ["video/mp4", "video/webm", "image/gif", "image/webp"] {
        let _ = fs::remove_file(film_source(k));
    }
    // these two are what 0 stands for now
    if settings.wall_q == 1080 {
        settings.wall_q = 0;
    }
    if settings.wall_fps == 30 {
        settings.wall_fps = 0;
    }
    if settings.heap_mb > 0 && settings.heap_mb < 512 {
        settings.heap_mb = 512; // older builds allowed caps that are too small for YouTube
    }
    seed_extensions(&mut settings);
    let args = build_args(&settings);
    let _ = ARGS.set(args.clone());

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let p_link = proxy.clone();
    opener::listen(move |u| {
        let _ = p_link.send_event(UserEvent::Link(u));
    });

    let icon = Icon::from_rgba(ICON_RGBA.to_vec(), 64, 64).ok();
    let window = WindowBuilder::new()
        .with_title("Interust")
        .with_window_icon(icon)
        .with_decorations(false)
        .with_inner_size(tao::dpi::LogicalSize::new(1280.0, 800.0))
        .with_min_inner_size(tao::dpi::LogicalSize::new(600.0, 380.0))
        .build(&event_loop)
        .unwrap();

    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(1);
    popup_rules(&settings);
    let cfg = Arc::new(Mutex::new(cfg_json(&settings, seed)));

    let p_front = proxy.clone();
    front::watch(move || {
        let _ = p_front.send_event(UserEvent::Front);
    });
    let ui_proxy = proxy.clone();
    use tao::platform::windows::WindowExtWindows;
    native::start(window.hwnd() as isize, move |m| {
        let _ = ui_proxy.send_event(UserEvent::Ui(m));
    });
    let ui_proxy = proxy.clone();
    screens::start(window.hwnd() as isize, move |m| {
        let _ = ui_proxy.send_event(UserEvent::Ui(m));
    });
    let mut browser = Browser::new(window, proxy.clone(), settings, args, cfg, seed);
    let tray_proxy = proxy.clone();
    let p_focus = proxy.clone();
    frame::listen(browser.hwnd(), move || {
        let _ = p_focus.send_event(UserEvent::Ui("{\"c\":\"refocus\"}".into()));
    });
    tray::listen(browser.hwnd(), move |a| {
        let _ = tray_proxy.send_event(UserEvent::Tray(a));
    });
    browser.check_film();
    if let Some(u) = link {
        browser.on_link(&u, true);
    }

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
                browser.pw_close();
                browser.apply_layout();
                browser.check_minimized();
            }
            Event::WindowEvent { event: WindowEvent::Moved(_), .. } => {
                browser.pw_close();
                native::moved();
            }
            Event::WindowEvent { event: WindowEvent::Focused(on), .. } => {
                if on {
                    browser.check_minimized();
                } else {
                    browser.pw_close();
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
