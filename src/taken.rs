//! Downloads with a speed limit that only the web engine may fetch. Some websites refuse everything that is
//! not a real browser, so the helper cannot help there, and the engine itself knows no limit. But it can hand
//! over a file as a stream (DevTools protocol: Fetch.takeResponseBodyAsStream), which is read here as fast as
//! the limit allows. The website sees a browser on a slow line; nothing is ever stopped.
//!
//! The stream lives as long as the request of its page: when the page is left, it ends. So a hidden page of
//! our own asks for the same file, and the page of the user is free. Where the website does not give the file
//! a second time, it stays with its page.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{json, Value};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use crate::wvext::{self, DlInfo, Line, Offer};

/// Smaller ones are there at once.
const LEAST: i64 = 256 * 1024;
const EVERY: u32 = 15;
/// So long the hidden page has to get the file.
const WAIT: Duration = Duration::from_secs(20);
/// Nothing came for so long: the connection is dead, or its page has crashed.
const DEAD: Duration = Duration::from_secs(90);

/// What the browser wants to hear about.
pub struct Ears {
    pub tell: Box<dyn Fn(DlInfo)>,
    pub offer: Box<dyn Fn(Offer)>,
    /// this one needs a page of its own
    pub alone: Box<dyn Fn(u64)>,
}

struct Job {
    ears: Rc<Ears>,
    url: String,
    refer: String,
    path: PathBuf,
    file: Option<File>,
    got: i64,
    total: i64,
    /// downloading, paused or failed
    state: &'static str,
    note: String,
    incog: bool,
    /// it cannot be asked for again (a form was sent)
    once: bool,
    /// where it comes from: the page, its request, and the stream; 0: nowhere yet
    view: u64,
    /// that is a page of the user
    home: bool,
    line: Option<Line>,
    request: String,
    stream: String,
    /// changes with each stream: answers for an old one count for nothing
    run: u64,
    /// a piece was asked for, and when
    busy: bool,
    asked: Instant,
    /// the hidden page that is to get it, and since when
    worker: u64,
    since: Instant,
    tries: u8,
    /// its own limit
    limit: u64,
    credit: f64,
    at: Instant,
    told: Instant,
}
thread_local! {
    static JOBS: RefCell<HashMap<u64, Job>> = RefCell::new(HashMap::new());
    static ON: Cell<bool> = const { Cell::new(false) };
    /// what each may take of the limit for everything
    static SHARE: Cell<u64> = const { Cell::new(0) };
    static CLOCK: Cell<usize> = const { Cell::new(0) };
    static RUNS: Cell<u64> = const { Cell::new(0) };
}
fn with<T>(id: u64, f: impl FnOnce(&mut Job) -> T) -> Option<T> {
    JOBS.with(|j| j.borrow_mut().get_mut(&id).map(f))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Paused {
    request_id: String,
    request: Request,
    #[serde(default)]
    response_status_code: u16,
    #[serde(default)]
    response_headers: Vec<Header>,
}
#[derive(Deserialize)]
struct Request {
    url: String,
    #[serde(default)]
    method: String,
    #[serde(default)]
    headers: HashMap<String, Value>,
}
#[derive(Deserialize)]
struct Header {
    name: String,
    #[serde(default)]
    value: String,
}
impl Paused {
    fn head(&self, name: &str) -> Option<&str> {
        self.response_headers.iter().find(|h| h.name.eq_ignore_ascii_case(name)).map(|h| h.value.as_str())
    }
    /// The size, if it is a file to be saved. In doubt no: then the engine does what it always does.
    fn file(&self) -> Option<i64> {
        if self.response_status_code != 200 || !self.request.url.starts_with("http") || self.head("content-encoding").is_some_and(|e| !e.trim().is_empty() && e != "identity") {
            return None;
        }
        let size: i64 = self.head("content-length")?.trim().parse().ok().filter(|n| *n >= LEAST)?;
        let kind = self.head("content-type").unwrap_or("").split(';').next().unwrap_or("").trim().to_ascii_lowercase();
        let how = self.head("content-disposition").unwrap_or("").trim_start().to_ascii_lowercase();
        (how.starts_with("attachment") || is_file(&kind)).then_some(size)
    }
}
/// Kinds that no browser shows.
fn is_file(kind: &str) -> bool {
    let Some(k) = kind.strip_prefix("application/") else { return kind == "binary/octet-stream" };
    let k = k.strip_prefix("x-").unwrap_or(k);
    matches!(
        k,
        "octet-stream" | "zip" | "zip-compressed" | "7z-compressed" | "rar" | "rar-compressed" | "vnd.rar" | "gzip" | "gtar" | "tar" | "bzip2" | "xz" | "iso9660-image" | "cd-image" | "msdownload" | "msdos-program" | "dosexec" | "msi"
            | "ms-installer" | "vnd.android.package-archive" | "apple-diskimage" | "bittorrent" | "download" | "force-download"
    )
}

/// Listens to the engine about the files that a page gets. `view`: the number of the page.
pub fn watch(line: &Line, view: u64, incog: bool, ears: Ears) {
    let ears = Rc::new(ears);
    line.on("Fetch.requestPaused", move |line, s| paused(line, view, incog, &ears, s));
}
/// While there is a limit, answers are looked at before the engine makes downloads of them.
pub fn arm(line: &Line, on: bool) {
    if on {
        line.call("Fetch.enable", &json!({"patterns": [{"urlPattern": "*", "resourceType": "Document", "requestStage": "Response"}]}).to_string(), |_| {});
    } else {
        line.call("Fetch.disable", "{}", |_| {});
    }
}
pub fn set_on(on: bool) {
    ON.with(|o| o.set(on));
}

fn paused(line: &Line, view: u64, incog: bool, ears: &Rc<Ears>, s: &str) {
    let Ok(p) = serde_json::from_str::<Paused>(s) else {
        // (never leave a page waiting)
        if let Some(id) = serde_json::from_str::<Value>(s).ok().and_then(|v| v["requestId"].as_str().map(String::from)) {
            go_on(line, &id);
        }
        return;
    };
    let size = p.file();
    let waits = JOBS.with(|j| j.borrow().iter().find(|(_, j)| j.worker == view).map(|(id, j)| (*id, j.total)));
    if let Some((id, total)) = waits {
        // the hidden page
        if (300..400).contains(&p.response_status_code) {
            return go_on(line, &p.request_id);
        }
        if size.is_some_and(|n| total == 0 || n == total) {
            take(line, view, p, size.unwrap_or(0), move |stream, p, size| {
                let old = with(id, |j| {
                    let old = j.leave();
                    (j.worker, j.home) = (0, false);
                    j.total = size;
                    old
                });
                if let Some(old) = old {
                    end_request(old);
                    begin(id, stream, p);
                }
            });
        } else {
            refuse(line, &p.request_id);
            no_worker(id);
        }
        return;
    }
    let (Some(size), true) = (size, ON.with(Cell::get)) else { return go_on(line, &p.request_id) };
    let (ears, line2) = (ears.clone(), line.clone());
    take(line, view, p, size, move |stream, p, size| {
        let name = mdm_engine::naming::file_name(p.head("content-disposition"), &p.request.url.parse().unwrap_or_else(|_| "http://x/download".parse().unwrap()));
        let mime = p.head("content-type").unwrap_or("").to_string();
        let Some(path) = wvext::place_for(&line2, &name, &mime) else {
            // no folder to put it in; the engine will say so itself the next time
            line2.call("IO.close", &json!({"handle": stream.stream}).to_string(), |_| {});
            refuse(&line2, &p.request_id);
            return;
        };
        let id = wvext::new_id();
        let refer = p.request.headers.iter().find(|h| h.0.eq_ignore_ascii_case("referer")).and_then(|h| h.1.as_str()).unwrap_or("").to_string();
        let once = !p.request.method.eq_ignore_ascii_case("GET");
        let url = p.request.url.clone();
        JOBS.with(|j| j.borrow_mut().insert(id, new_job(ears.clone(), &url, &refer, &path, size, incog, once)));
        begin(id, stream, p);
        with(id, |j| j.home = true);
        report(id);
        // Can the helper have it? It goes on where it was after a pause or the next day.
        if incog || once {
            alone(id);
        } else {
            let mut o = Offer { op: id, url, path: path.to_string_lossy().into(), total: size, mime, page: line2.source(), agent: line2.agent(), cookies: Vec::new() };
            let url = o.url.clone();
            line2.cookies(&url, move |c| {
                o.cookies = c;
                (ears.offer)(o);
            });
        }
    });
}
fn new_job(ears: Rc<Ears>, url: &str, refer: &str, path: &Path, total: i64, incog: bool, once: bool) -> Job {
    let now = Instant::now();
    Job {
        ears, url: url.into(), refer: refer.into(), path: path.into(), file: None, got: 0, total, state: "downloading", note: String::new(), incog, once,
        view: 0, home: false, line: None, request: String::new(), stream: String::new(), run: 0, busy: false, asked: now, worker: 0, since: now, tries: 0, limit: 0, credit: 0.0, at: now, told: now,
    }
}

fn go_on(line: &Line, request: &str) {
    line.call("Fetch.continueRequest", &json!({"requestId": request}).to_string(), |_| {});
}
fn refuse(line: &Line, request: &str) {
    line.call("Fetch.failRequest", &json!({"requestId": request, "errorReason": "Aborted"}).to_string(), |_| {});
}
struct Stream {
    line: Line,
    view: u64,
    stream: String,
}
/// Takes the file out of the engine's hands; if it does not give it, the engine goes on as always.
fn take(line: &Line, view: u64, p: Paused, size: i64, then: impl FnOnce(Stream, Paused, i64) + 'static) {
    let l = line.clone();
    line.call("Fetch.takeResponseBodyAsStream", &json!({"requestId": p.request_id}).to_string(), move |r| {
        let stream = r.and_then(|s| serde_json::from_str::<Value>(s).ok()).and_then(|v| v["stream"].as_str().map(String::from));
        match stream {
            Some(stream) => then(Stream { line: l, view, stream }, p, size),
            None => go_on(&l, &p.request_id),
        }
    });
}

impl Job {
    fn part(&self) -> PathBuf {
        let mut p = self.path.as_os_str().to_owned();
        p.push(".crdownload");
        p.into()
    }
    /// Lets go of where it came from.
    fn leave(&mut self) -> Option<(Line, String, String)> {
        (self.view, self.home, self.busy, self.run) = (0, false, false, 0);
        let (r, s) = (std::mem::take(&mut self.request), std::mem::take(&mut self.stream));
        self.line.take().map(|l| (l, r, s))
    }
    fn rate(&self) -> f64 {
        let (a, b) = (self.limit, SHARE.with(Cell::get));
        (if a == 0 || b == 0 { a.max(b) } else { a.min(b) }) as f64
    }
}
fn end_request(old: Option<(Line, String, String)>) {
    if let Some((line, request, stream)) = old {
        line.call("IO.close", &json!({"handle": stream}).to_string(), |_| {});
        refuse(&line, &request);
    }
}

/// The file comes from this stream now, from its first byte.
fn begin(id: u64, s: Stream, p: Paused) {
    with(id, |j| {
        j.run = RUNS.with(|r| r.replace(r.get() + 1)) + 1;
        (j.line, j.view, j.stream, j.request) = (Some(s.line), s.view, s.stream, p.request_id);
        (j.got, j.busy, j.credit, j.at) = (0, false, 0.0, Instant::now());
        j.file = None;
        j.file = File::create(j.part()).ok();
        if j.state == "failed" {
            j.state = "downloading";
        }
    });
    if with(id, |j| j.file.is_none()) == Some(true) {
        fail(id, "The file could not be written. Is there room on the disk?");
        return;
    }
    wake();
}

/// It should get a page of its own.
fn alone(id: u64) {
    let ask = with(id, |j| {
        let soon = j.view != 0 && ((j.total - j.got) as f64) < j.rate() * 20.0;
        let yes = !j.once && !soon && j.worker == 0 && j.tries < 3;
        if yes {
            j.tries += 1;
            j.since = Instant::now();
        }
        yes.then(|| j.ears.clone())
    });
    if let Some(Some(e)) = ask {
        (e.alone)(id);
    }
}
/// The browser has made a hidden page for it. The address and where it was found.
pub fn expect(id: u64, view: u64) -> Option<(String, String)> {
    wake();
    with(id, |j| {
        (j.worker, j.since) = (view, Instant::now());
        (j.url.clone(), j.refer.clone())
    })
}
pub fn is_incognito(id: u64) -> bool {
    with(id, |j| j.incog).unwrap_or(false)
}
/// The website does not give it a second time.
fn no_worker(id: u64) {
    let lost = with(id, |j| {
        j.worker = 0;
        j.view == 0
    });
    if lost == Some(true) {
        fail(id, "The website does not send this file a second time. Start the download again on its page.");
    }
}
/// Does a download need this page?
pub fn needs(view: u64) -> bool {
    JOBS.with(|j| j.borrow().values().any(|j| j.view == view || j.worker == view))
}

/// It ended before it was complete.
fn cut(id: u64) {
    let again = with(id, |j| {
        let old = j.leave();
        (j.got, j.file) = (0, None);
        (old, j.state != "paused" && !j.once && (j.worker != 0 || j.tries < 3))
    });
    let Some((old, again)) = again else { return };
    end_request(old);
    if again {
        report(id);
        alone(id);
    } else {
        fail(id, "The connection was lost before the file was complete. It has to begin again.");
    }
}
fn fail(id: u64, note: &str) {
    let old = with(id, |j| {
        (j.state, j.note, j.file, j.got) = ("failed", note.into(), None, 0);
        let _ = std::fs::remove_file(j.part());
        j.leave()
    });
    if let Some(old) = old {
        end_request(old);
        report(id);
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Read<'a> {
    #[serde(default)]
    base64_encoded: bool,
    #[serde(borrow, default)]
    data: std::borrow::Cow<'a, str>,
    #[serde(default)]
    eof: bool,
}

/// Asks for the next piece, if it is time.
fn next(id: u64) {
    let ask = with(id, |j| {
        let now = Instant::now();
        let secs = now.duration_since(j.at).as_secs_f64();
        j.at = now;
        let rate = j.rate();
        j.credit = if rate > 0.0 { (j.credit + rate * secs).min(rate * 0.25) } else { 0.0 };
        if j.busy || j.state != "downloading" || j.credit < 0.0 {
            return None;
        }
        let line = j.line.clone()?;
        (j.busy, j.asked) = (true, now);
        let size = if rate > 0.0 { (rate / 10.0).clamp(4096.0, 1e6) as u32 } else { 1_000_000 };
        Some((line, j.stream.clone(), size, j.run))
    });
    let Some(Some((line, stream, size, run))) = ask else { return };
    line.call("IO.read", &json!({"handle": stream, "size": size}).to_string(), move |r| piece(id, run, r));
}
fn piece(id: u64, run: u64, r: Option<&str>) {
    let read = r.and_then(|s| serde_json::from_str::<Read>(s).ok());
    enum Then {
        On,
        Cut,
        Done,
        Full,
    }
    let then = with(id, |j| {
        if j.run != run {
            return None;
        }
        j.busy = false;
        let Some(r) = read else { return Some(Then::Cut) };
        let b = if r.base64_encoded { crate::webstore::unbase64(&r.data).unwrap_or_default() } else { r.data.as_bytes().to_vec() };
        if !b.is_empty() {
            if !j.file.as_mut().is_some_and(|f| f.write_all(&b).is_ok()) {
                return Some(Then::Full);
            }
        }
        j.got += b.len() as i64;
        if j.rate() > 0.0 {
            j.credit -= b.len() as f64;
        }
        Some(if j.got >= j.total {
            Then::Done
        } else if r.eof {
            Then::Cut
        } else {
            Then::On
        })
    });
    match then.flatten() {
        Some(Then::On) => next(id),
        Some(Then::Cut) => cut(id),
        Some(Then::Full) => fail(id, "The file could not be written. Is there room on the disk?"),
        Some(Then::Done) => done(id),
        None => {}
    }
}
fn done(id: u64) {
    let Some(mut j) = JOBS.with(|j| j.borrow_mut().remove(&id)) else { return };
    let old = j.leave();
    end_request(old);
    let ok = j.file.take().is_some_and(|f| f.sync_all().is_ok());
    let part = j.part();
    if j.path.exists() {
        // somebody else had the same name meanwhile
        if let (Some(d), Some(n)) = (j.path.parent(), j.path.file_name()) {
            let to = wvext::free_place(d, &n.to_string_lossy());
            if let Some(to) = to {
                j.path = to;
            }
        }
    }
    if ok && std::fs::rename(&part, &j.path).is_ok() {
        if !j.incog {
            crate::dlhelper::mark(&j.path, &j.url, &j.refer);
        } else {
            crate::dlhelper::mark(&j.path, "about:internet", "");
        }
        j.state = "done";
    } else {
        let _ = std::fs::remove_file(&part);
        (j.state, j.note) = ("failed", "The file could not be written. Is there room on the disk?".into());
    }
    (j.ears.tell)(info(id, &j));
}

fn info(id: u64, j: &Job) -> DlInfo {
    DlInfo { id, url: j.url.clone(), path: j.path.to_string_lossy().into(), got: j.got, total: j.total, state: j.state, can_resume: j.state != "failed" || !j.once, incog: j.incog, note: j.note.clone(), ..Default::default() }
}
fn report(id: u64) {
    let say = with(id, |j| {
        j.told = Instant::now();
        (j.ears.clone(), info(id, j))
    });
    if let Some((e, i)) = say {
        (e.tell)(i);
    }
}

fn wake() {
    if CLOCK.with(Cell::get) == 0 {
        CLOCK.with(|c| c.set(unsafe { SetTimer(None, 0, EVERY, Some(clock)) }));
    }
}
unsafe extern "system" fn clock(_: HWND, _: u32, n: usize, _: u32) {
    let dead: Vec<u64> = JOBS.with(|j| j.borrow().iter().filter(|(_, j)| j.busy && j.state == "downloading" && j.asked.elapsed() > DEAD).map(|(i, _)| *i).collect());
    dead.into_iter().for_each(cut);
    let all: Vec<(u64, bool, bool, bool)> = JOBS.with(|j| {
        j.borrow().iter().map(|(i, j)| (*i, j.state == "downloading", j.told.elapsed() > Duration::from_millis(250), (j.worker != 0 || j.view == 0) && j.since.elapsed() > WAIT)).collect()
    });
    let mut busy = false;
    for (id, runs, tell, late) in all {
        if runs {
            busy = true;
            if late {
                no_worker(id);
            }
            next(id);
            if tell {
                report(id);
            }
        }
    }
    if !busy {
        let _ = KillTimer(None, n);
        CLOCK.with(|c| c.set(0));
    }
}

// ---------------------------------------------------------------- for the browser

/// How a limit for everything is shared: for each of these, and for all of the helper together.
pub fn share(limit: u64, here: u64, helper: u64) -> (u64, u64) {
    let each = limit / (here + helper).max(1);
    match (limit, helper) {
        (0, _) => (0, 0),
        (_, 0) => (each.max(1), limit),
        _ => (each.max(1), if here == 0 { limit } else { (each * helper).max(1) }),
    }
}

pub fn has(id: u64) -> bool {
    JOBS.with(|j| j.borrow().contains_key(&id))
}
/// It ends with its page, because the website gave it only there.
pub fn stays(id: u64) -> bool {
    with(id, |j| j.home && j.worker == 0 && j.state == "downloading" && (j.once || j.tries > 0)).unwrap_or(false)
}
pub fn set_share(n: u64) {
    SHARE.with(|s| s.set(n));
}
pub fn set_limit(id: u64, n: u64) {
    with(id, |j| (j.limit, j.credit) = (n, 0.0));
}
/// The helper tries the same file, or no longer does.
pub fn offered(id: u64, on: bool) {
    if !on {
        alone(id);
    }
}
/// The helper has it.
pub fn give_up(id: u64) -> bool {
    let Some(mut j) = JOBS.with(|j| j.borrow_mut().remove(&id)) else { return false };
    end_request(j.leave());
    j.file = None;
    let _ = std::fs::remove_file(j.part());
    true
}
/// `what`: pause, resume or cancel.
pub fn control(id: u64, what: &str) {
    match what {
        "pause" => {
            with(id, |j| {
                if j.state == "downloading" {
                    j.state = "paused";
                }
            });
        }
        "resume" => {
            let anew = with(id, |j| {
                let anew = j.state == "failed" || j.view == 0;
                (j.state, j.at, j.asked) = ("downloading", Instant::now(), Instant::now());
                if anew {
                    (j.tries, j.since) = (0, Instant::now());
                    j.note.clear();
                }
                anew
            });
            wake();
            if anew == Some(true) {
                alone(id);
            }
        }
        "cancel" => {
            let Some(mut j) = JOBS.with(|j| j.borrow_mut().remove(&id)) else { return };
            end_request(j.leave());
            j.file = None;
            let _ = std::fs::remove_file(j.part());
            j.state = "canceled";
            (j.ears.tell)(info(id, &j));
            return;
        }
        _ => {}
    }
    report(id);
}
/// A download that the engine makes at full speed begins again here, in a hidden page.
pub fn again(id: u64, url: &str, refer: &str, path: &Path, total: i64, incog: bool, ears: Ears) {
    JOBS.with(|j| j.borrow_mut().insert(id, new_job(Rc::new(ears), url, refer, path, total, incog, false)));
    report(id);
    wake();
    alone(id);
}
/// Interust closes.
pub fn end() {
    for (_, mut j) in JOBS.with(|j| std::mem::take(&mut *j.borrow_mut())) {
        j.file = None;
        let _ = std::fs::remove_file(j.part());
    }
}
