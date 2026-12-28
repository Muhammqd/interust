//! Bookmarks and history from the other browsers on this computer. Their files are only read, and a copy of
//! them at that: the other browser may be using them.

use serde_json::Value;
use std::path::{Path, PathBuf};

/// How many pages of the history, and how many bookmarks, are taken at most.
pub const PAGES: usize = 4500;
const MARKS: usize = 10_000;

/// A browser that is on this computer, or one of the persons ("profiles") in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub name: String,
    /// empty if there is only one
    pub who: String,
    pub firefox: bool,
    pub dir: PathBuf,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub url: String,
    pub title: String,
    /// "School / Biology"; empty: in none
    pub folder: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub url: String,
    pub title: String,
    /// seconds since 1970
    pub time: u64,
}
#[derive(Default, Debug)]
pub struct Got {
    pub marks: Vec<Mark>,
    /// the newest first
    pub pages: Vec<Page>,
}

// ------------------------------------------------------------------ which browsers there are

/// (name, below Roaming instead of Local, folder)
const CHROMIUM: [(&str, bool, &str); 12] = [
    ("Google Chrome", false, "Google/Chrome/User Data"),
    ("Google Chrome Beta", false, "Google/Chrome Beta/User Data"),
    ("Microsoft Edge", false, "Microsoft/Edge/User Data"),
    ("Brave", false, "BraveSoftware/Brave-Browser/User Data"),
    ("Opera", true, "Opera Software/Opera Stable"),
    ("Opera GX", true, "Opera Software/Opera GX Stable"),
    ("Opera Air", true, "Opera Software/Opera Air Stable"),
    ("Vivaldi", false, "Vivaldi/User Data"),
    ("Yandex Browser", false, "Yandex/YandexBrowser/User Data"),
    ("Thorium", false, "Thorium/User Data"),
    ("Chromium", false, "Chromium/User Data"),
    ("Helium", false, "imput/Helium/User Data"),
];
const FIREFOX: [(&str, bool, &str); 6] = [
    ("Firefox", true, "Mozilla/Firefox/Profiles"),
    // from the Microsoft Store
    ("Firefox", false, "Packages/Mozilla.Firefox_n80bbvh6b1yt2/LocalCache/Roaming/Mozilla/Firefox/Profiles"),
    ("LibreWolf", true, "librewolf/Profiles"),
    ("Zen Browser", true, "zen/Profiles"),
    ("Waterfox", true, "Waterfox/Profiles"),
    ("Floorp", true, "Floorp/Profiles"),
];

pub fn here() -> Vec<Source> {
    let dir = |k: &str| std::env::var_os(k).map(PathBuf::from).filter(|p| p.is_absolute());
    match (dir("LOCALAPPDATA"), dir("APPDATA")) {
        (Some(a), Some(b)) => find(&a, &b),
        _ => Vec::new(),
    }
}

pub fn find(local: &Path, roaming: &Path) -> Vec<Source> {
    let mut all = Vec::new();
    let has = |d: &Path| d.join("Bookmarks").is_file() || d.join("History").is_file();
    for (name, roam, sub) in CHROMIUM {
        let top = if roam { roaming } else { local }.join(sub);
        let mut l: Vec<(String, PathBuf)> = Vec::new();
        // Opera had everything in one folder for a long time
        if has(&top) {
            l.push((String::new(), top.clone()));
        } else {
            let state: Value = read_small(&top.join("Local State")).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
            for f in folders(&top) {
                let n = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
                if (n == "Default" || n.starts_with("Profile ")) && has(&f) {
                    let who = state["profile"]["info_cache"][&n]["name"].as_str().map(line).filter(|w| !w.is_empty());
                    l.push((who.unwrap_or(n), f));
                }
            }
        }
        add(&mut all, name, false, l);
    }
    for (name, roam, sub) in FIREFOX {
        let l = folders(&if roam { roaming } else { local }.join(sub)).into_iter().filter(|f| f.join("places.sqlite").is_file());
        // "x1y2z3.default-release"
        let l = l.map(|f| (f.file_name().unwrap_or_default().to_string_lossy().split_once('.').map(|x| line(x.1)).unwrap_or_default(), f)).collect();
        add(&mut all, name, true, l);
    }
    all
}
fn add(all: &mut Vec<Source>, name: &str, firefox: bool, l: Vec<(String, PathBuf)>) {
    let one = l.len() < 2;
    all.extend(l.into_iter().map(|(who, dir)| Source { name: name.into(), who: if one { String::new() } else { who }, firefox, dir }));
}
fn folders(d: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    v.sort();
    v
}
fn read_small(f: &Path) -> Option<String> {
    let n = std::fs::metadata(f).ok()?.len();
    (n < 100_000_000).then(|| std::fs::read(f).ok()).flatten().map(|b| String::from_utf8_lossy(&b).into_owned())
}

// ------------------------------------------------------------------ what is in them

/// One line of text, not endless.
fn line(s: &str) -> String {
    s.split(|c: char| c.is_control() || c.is_whitespace()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ").chars().take(300).collect()
}
/// Only websites; other kinds (scripts, pages of the other browser) would do nothing here, or harm.
fn website(u: &str) -> Option<String> {
    let low = u.get(..8).unwrap_or(u).to_ascii_lowercase();
    ((low.starts_with("http://") || low.starts_with("https://")) && u.len() <= 4000 && !u.chars().any(char::is_control)).then(|| u.to_string())
}
fn join(folder: &str, name: &str) -> String {
    let name = line(name);
    if folder.is_empty() || name.is_empty() {
        return format!("{folder}{name}");
    }
    format!("{folder} / {name}").chars().take(300).collect()
}

/// The file "Bookmarks" of Chrome and its relatives.
pub fn chromium_marks(raw: &str) -> Option<Vec<Mark>> {
    fn walk(v: &Value, folder: &str, out: &mut Vec<Mark>) {
        for x in v["children"].as_array().into_iter().flatten() {
            let name = x["name"].as_str().unwrap_or("");
            if x["children"].is_array() {
                walk(x, &join(folder, name), out);
            } else if let Some(url) = x["url"].as_str().and_then(website).filter(|_| out.len() < MARKS) {
                out.push(Mark { url, title: line(name), folder: folder.into() });
            }
        }
    }
    let v: Value = serde_json::from_str(raw).ok()?;
    let roots = v["roots"].as_object()?;
    let mut out = Vec::new();
    // the bar first, then the others; Opera has some of its own, one of them for deleted ones
    for k in ["bookmark_bar", "other", "synced"] {
        if let Some(r) = roots.get(k) {
            walk(r, "", &mut out);
        }
    }
    for (k, r) in roots.get("custom_root").and_then(Value::as_object).into_iter().flatten() {
        if !matches!(k.as_str(), "trash" | "speedDial") {
            walk(r, "", &mut out);
        }
    }
    Some(out)
}

/// A line of Firefox's table: id, 1 = page or 2 = folder, the folder it is in, title, own name, address.
type Entry = (i64, i64, i64, String, String, String);
/// They come in the order in which they are to be shown.
pub fn firefox_marks(rows: &[Entry]) -> Vec<Mark> {
    use std::collections::HashMap;
    let mut inside: HashMap<i64, Vec<&Entry>> = HashMap::new();
    for r in rows.iter().filter(|r| r.0 != r.2) {
        inside.entry(r.2).or_default().push(r);
    }
    fn walk(of: i64, folder: &str, deep: u8, inside: &HashMap<i64, Vec<&Entry>>, out: &mut Vec<Mark>) {
        for r in inside.get(&of).into_iter().flatten().filter(|_| deep < 40) {
            if r.1 == 2 {
                walk(r.0, &join(folder, &r.3), deep + 1, inside, out);
            } else if let Some(url) = website(&r.5).filter(|_| r.1 == 1 && out.len() < MARKS) {
                out.push(Mark { url, title: line(&r.3), folder: folder.into() });
            }
        }
    }
    let mut out = Vec::new();
    // (not "tags________": its folders are the tags, with the same pages once more)
    for top in ["toolbar_____", "menu________", "unfiled_____", "mobile______"] {
        if let Some(r) = rows.iter().find(|r| r.4 == top) {
            walk(r.0, "", 0, &inside, &mut out);
        }
    }
    out
}

/// Microseconds since 1601, as Chrome counts.
fn chrome_time(t: i64) -> u64 {
    (t / 1_000_000 - 11_644_473_600).max(0) as u64
}
fn page(url: &str, title: &str, time: u64) -> Option<Page> {
    Some(Page { url: website(url)?, title: line(title), time })
}

/// `marks`, `pages`: what is wanted. The error is for the user.
#[cfg(windows)]
pub fn read(from: &Source, marks: bool, pages: bool) -> Result<Got, String> {
    let busy = |_| format!("{0} is using its files just now. Close {0} and try again.", from.name);
    let odd = |e: String| format!("The files of {} could not be read ({e}).", from.name);
    let mut got = Got::default();
    let mut db = |file: &str, f: &mut dyn FnMut(&db::Db, &mut Got) -> Result<(), String>| {
        // (a copy that was taken in the middle of a change can be odd: then once more)
        let mut again = true;
        loop {
            got.pages.clear();
            let copy = Copy::of(&from.dir, file).map_err(busy)?;
            let end = db::Db::open(&copy.0.join(file)).and_then(|d| f(&d, &mut got));
            match end {
                Ok(()) => return Ok(()),
                Err(e) if !again => return Err(odd(e)),
                Err(_) => again = false,
            }
            std::thread::sleep(std::time::Duration::from_millis(400));
        }
    };
    if from.firefox {
        db("places.sqlite", &mut |d, got| {
            if marks {
                let mut l: Vec<Entry> = Vec::new();
                d.rows("SELECT b.id, b.type, b.parent, b.title, b.guid, p.url FROM moz_bookmarks b LEFT JOIN moz_places p ON p.id = b.fk ORDER BY b.parent, b.position LIMIT 200000", &mut |r| {
                    l.push((r.int(0), r.int(1), r.int(2), r.text(3), r.text(4), r.text(5)));
                })?;
                got.marks = firefox_marks(&l);
            }
            if pages {
                d.rows(&format!("SELECT url, title, last_visit_date FROM moz_places WHERE hidden = 0 AND last_visit_date > 0 AND url LIKE 'http%' ORDER BY last_visit_date DESC LIMIT {PAGES}"), &mut |r| {
                    got.pages.extend(page(&r.text(0), &r.text(1), (r.int(2) / 1_000_000).max(0) as u64));
                })?;
            }
            Ok(())
        })?;
        return Ok(got);
    }
    if pages && from.dir.join("History").is_file() {
        db("History", &mut |d, got| {
            d.rows(&format!("SELECT url, title, last_visit_time FROM urls WHERE hidden = 0 AND last_visit_time > 0 AND url LIKE 'http%' ORDER BY last_visit_time DESC LIMIT {PAGES}"), &mut |r| {
                got.pages.extend(page(&r.text(0), &r.text(1), chrome_time(r.int(2))));
            })
        })?;
    }
    let file = from.dir.join("Bookmarks");
    if marks && file.is_file() {
        // (it may be written at this moment)
        let raw = |_| read_small(&file).and_then(|s| chromium_marks(&s));
        got.marks = raw(()).or_else(|| {
            std::thread::sleep(std::time::Duration::from_millis(400));
            raw(())
        })
        .ok_or_else(|| odd("bookmarks".into()))?;
    }
    Ok(got)
}
#[cfg(not(windows))]
pub fn read(_: &Source, _: bool, _: bool) -> Result<Got, String> {
    Err(String::new())
}

/// A copy of a database in a folder of its own, which goes away again.
struct Copy(PathBuf);
impl Copy {
    fn of(dir: &Path, file: &str) -> std::io::Result<Copy> {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let to = Copy(std::env::temp_dir().join(format!("interust-import-{}-{n}", std::process::id())));
        std::fs::create_dir(&to.0)?;
        // what was not yet written into the file itself is beside it
        for end in ["-wal", "-journal", ""] {
            let from = dir.join(format!("{file}{end}"));
            if end.is_empty() || from.is_file() {
                std::fs::copy(&from, to.0.join(format!("{file}{end}")))?;
            }
        }
        Ok(to)
    }
}
impl Drop for Copy {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// SQLite, the kind of database that browsers use, is a part of Windows (winsqlite3.dll). It is loaded only
/// for the import and let go of afterwards.
#[cfg(windows)]
mod db {
    use std::ffi::{c_char, c_int, c_void, CStr, CString};
    use std::path::Path;
    use windows::core::{s, w, PCSTR};
    use windows::Win32::Foundation::{FreeLibrary, HMODULE};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

    type Ptr = *mut c_void;
    struct Lib {
        m: HMODULE,
        open: unsafe extern "system" fn(*const c_char, *mut Ptr, c_int, *const c_char) -> c_int,
        close: unsafe extern "system" fn(Ptr) -> c_int,
        prepare: unsafe extern "system" fn(Ptr, *const c_char, c_int, *mut Ptr, *mut *const c_char) -> c_int,
        step: unsafe extern "system" fn(Ptr) -> c_int,
        end: unsafe extern "system" fn(Ptr) -> c_int,
        int: unsafe extern "system" fn(Ptr, c_int) -> i64,
        text: unsafe extern "system" fn(Ptr, c_int) -> *const u8,
        bytes: unsafe extern "system" fn(Ptr, c_int) -> c_int,
        error: unsafe extern "system" fn(Ptr) -> *const c_char,
    }
    impl Lib {
        fn load() -> Option<Lib> {
            unsafe {
                let m = LoadLibraryExW(w!("winsqlite3.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
                let f = |n: PCSTR| GetProcAddress(m, n);
                macro_rules! get {
                    ($n:literal) => {
                        match f(s!($n)) {
                            Some(p) => std::mem::transmute(p),
                            None => {
                                let _ = FreeLibrary(m);
                                return None;
                            }
                        }
                    };
                }
                Some(Lib {
                    m,
                    open: get!("sqlite3_open_v2"),
                    close: get!("sqlite3_close"),
                    prepare: get!("sqlite3_prepare_v2"),
                    step: get!("sqlite3_step"),
                    end: get!("sqlite3_finalize"),
                    int: get!("sqlite3_column_int64"),
                    text: get!("sqlite3_column_text"),
                    bytes: get!("sqlite3_column_bytes"),
                    error: get!("sqlite3_errmsg"),
                })
            }
        }
    }
    pub struct Db {
        lib: Lib,
        db: Ptr,
    }
    pub struct Row<'a>(&'a Lib, Ptr);
    impl Row<'_> {
        pub fn int(&self, i: c_int) -> i64 {
            unsafe { (self.0.int)(self.1, i) }
        }
        pub fn text(&self, i: c_int) -> String {
            unsafe {
                let p = (self.0.text)(self.1, i);
                let n = (self.0.bytes)(self.1, i);
                if p.is_null() || n <= 0 { String::new() } else { String::from_utf8_lossy(std::slice::from_raw_parts(p, n as usize)).into_owned() }
            }
        }
    }
    impl Db {
        pub fn open(file: &Path) -> Result<Db, String> {
            let lib = Lib::load().ok_or("winsqlite3.dll is missing in Windows")?;
            let name = file.to_str().and_then(|f| CString::new(f).ok()).ok_or("its name")?;
            let mut d = Db { lib, db: std::ptr::null_mut() };
            // may be written to: a change that was cut off in the middle is put right, in our copy
            const READ_WRITE: c_int = 2;
            match unsafe { (d.lib.open)(name.as_ptr(), &mut d.db, READ_WRITE, std::ptr::null()) } {
                0 => Ok(d),
                _ => Err(d.error()),
            }
        }
        fn error(&self) -> String {
            if self.db.is_null() {
                return "no memory".into();
            }
            unsafe { CStr::from_ptr((self.lib.error)(self.db)) }.to_string_lossy().into_owned()
        }
        pub fn rows(&self, sql: &str, f: &mut dyn FnMut(&Row)) -> Result<(), String> {
            let sql = CString::new(sql).map_err(|e| e.to_string())?;
            let mut st: Ptr = std::ptr::null_mut();
            unsafe {
                if (self.lib.prepare)(self.db, sql.as_ptr(), -1, &mut st, std::ptr::null_mut()) != 0 {
                    return Err(self.error());
                }
                let end = loop {
                    match (self.lib.step)(st) {
                        100 => f(&Row(&self.lib, st)), // a row
                        101 => break Ok(()),           // that was the last one
                        _ => break Err(self.error()),
                    }
                };
                (self.lib.end)(st);
                end
            }
        }
    }
    impl Drop for Db {
        fn drop(&mut self) {
            unsafe {
                if !self.db.is_null() {
                    (self.lib.close)(self.db);
                }
                let _ = FreeLibrary(self.lib.m);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marks_of_chrome() {
        let raw = r#"{"roots":{"bookmark_bar":{"type":"folder","name":"Bookmarks bar","children":[
            {"type":"url","name":" A \n b ","url":"https://a.example/"},
            {"type":"folder","name":"School","children":[{"type":"url","name":"","url":"HTTP://b.example/x"},{"type":"folder","name":"Bio / 1","children":[{"type":"url","name":"زانکۆ","url":"https://c.example/"}]},{"type":"folder","name":"empty","children":[]}]},
            {"type":"url","name":"script","url":"javascript:alert(1)"},{"type":"url","name":"own","url":"chrome://settings"}]},
          "other":{"children":[{"type":"url","name":"O","url":"https://o.example/"}]},"synced":{"children":[]},
          "custom_root":{"trash":{"children":[{"name":"gone","url":"https://gone.example/"}]},"unsorted":{"children":[{"name":"U","url":"https://u.example/"}]}}},"version":1}"#;
        let l: Vec<_> = chromium_marks(raw).unwrap().into_iter().map(|m| (m.title, m.url, m.folder)).collect();
        let w = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
        assert_eq!(l, [w("A b", "https://a.example/", ""), w("", "HTTP://b.example/x", "School"), w("زانکۆ", "https://c.example/", "School / Bio / 1"), w("O", "https://o.example/", ""), w("U", "https://u.example/", "")]);
        for bad in ["", "{}", "[]", r#"{"roots":3}"#, &"[".repeat(5000)] {
            assert_eq!(chromium_marks(bad), None);
        }
        assert_eq!(chromium_marks(r#"{"roots":{"bookmark_bar":7,"other":{"children":[1,null,{"url":5},{"children":"x"}]}}}"#), Some(vec![]));
        let many = format!(r#"{{"roots":{{"other":{{"children":[{}]}}}}}}"#, vec![r#"{"name":"n","url":"https://a.b/"}"#; MARKS + 9].join(","));
        assert_eq!(chromium_marks(&many).unwrap().len(), MARKS);
    }
    #[test]
    fn marks_of_firefox() {
        let e = |id, kind, up, t: &str, g: &str, u: &str| (id, kind, up, t.to_string(), g.to_string(), u.to_string());
        let mut l = vec![
            e(1, 2, 0, "", "root________", ""), e(2, 2, 1, "menu", "menu________", ""), e(3, 2, 1, "toolbar", "toolbar_____", ""), e(4, 2, 1, "tags", "tags________", ""), e(5, 2, 1, "unfiled", "unfiled_____", ""),
            e(10, 1, 3, "On the bar", "a", "https://bar.example/"), e(11, 2, 3, "Lab", "b", ""), e(12, 1, 11, "Blood", "c", "https://blood.example/"), e(13, 3, 11, "", "line", ""), e(14, 1, 2, "Recent", "d", "place:sort=8"),
            e(20, 2, 4, "tag", "t", ""), e(21, 1, 20, "", "u", "https://bar.example/"), e(30, 1, 5, "Other", "v", "https://other.example/"),
        ];
        let show = |l: &[Entry]| firefox_marks(l).into_iter().map(|m| format!("{}|{}|{}", m.folder, m.title, m.url)).collect::<Vec<_>>();
        let right = ["|On the bar|https://bar.example/", "Lab|Blood|https://blood.example/", "|Other|https://other.example/"];
        assert_eq!(show(&l), right);
        // folders that are in each other have an end
        l.extend([e(40, 2, 41, "x", "x", ""), e(41, 2, 40, "y", "y", ""), e(42, 2, 42, "z", "z", ""), e(43, 2, 3, "loop", "w", "")]);
        l.push(e(43, 2, 43, "", "", ""));
        assert_eq!(show(&l), right);
        assert!(firefox_marks(&[]).is_empty());
    }
    #[test]
    fn times() {
        assert_eq!(chrome_time(13_379_472_000_000_000), 1_734_998_400);
        assert_eq!((chrome_time(0), chrome_time(-5), chrome_time(i64::MIN), chrome_time(i64::MAX) > 0), (0, 0, 0, true));
    }
    #[test]
    fn finds_them() {
        let t = std::env::temp_dir().join(format!("interust-find-{}", std::process::id()));
        let (l, r) = (t.join("L"), t.join("R"));
        let put = |p: PathBuf, s: &str| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, s).unwrap();
        };
        assert!(find(&l, &r).is_empty());
        put(l.join("Google/Chrome/User Data/Default/Bookmarks"), "{}");
        put(l.join("Google/Chrome/User Data/Profile 2/History"), "");
        put(l.join("Google/Chrome/User Data/Profile 3/Other"), "");
        put(l.join("Google/Chrome/User Data/System Profile/History"), "");
        put(l.join("Google/Chrome/User Data/Local State"), r#"{"profile":{"info_cache":{"Default":{"name":"Mohammed"}}}}"#);
        put(l.join("Microsoft/Edge/User Data/Default/History"), "");
        put(l.join("BraveSoftware/Brave-Browser/User Data/Local State"), "x");
        put(r.join("Opera Software/Opera GX Stable/Bookmarks"), "{}");
        put(r.join("Mozilla/Firefox/Profiles/a1.default/times.json"), "");
        put(r.join("Mozilla/Firefox/Profiles/b2.default-release/places.sqlite"), "");
        let f: Vec<_> = find(&l, &r).into_iter().map(|s| format!("{}|{}|{}", s.name, s.who, s.firefox)).collect();
        assert_eq!(f, ["Google Chrome|Mohammed|false", "Google Chrome|Profile 2|false", "Microsoft Edge||false", "Opera GX||false", "Firefox||true"]);
        let _ = std::fs::remove_dir_all(&t);
    }
}
