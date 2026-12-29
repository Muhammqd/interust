//! The download helper: `interust --dl-helper`, a second process that runs Mister Download
//! Manager's engine (vendor/mdm-engine, GPL-3.0). It exists only while something downloads, so
//! the engine's memory goes back to Windows afterwards and a crash cannot take the browser down.
//!
//! One JSON command per line on stdin, one JSON event per line on stdout. When stdin closes (the
//! browser asked, quit or crashed) every download is stopped with its progress saved.

use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use mdm_engine::cookies::CookieJar;
use mdm_engine::download::{download_retry_wait, FileHook, State};
use mdm_engine::limiter::Limiter;
use mdm_engine::state::{state_path, ResumeState};
use mdm_engine::{check_fresh_address, Destination, Download, FreshCheck, FreshExpect, Options, Proxy, Request};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::mpsc;

/// How long the engine may take to prove it can fetch a file before the browser keeps it.
const PROVE: Duration = Duration::from_secs(20);
/// With a speed limit: so long the server has time to say whether it sends parts of the file.
const ONE_PIECE: Duration = Duration::from_secs(4);
/// Tries after a lost connection, on top of the engine's own quick ones (about ten minutes).
const RETRIES: u32 = 20;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Cookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    pub secure: bool,
    /// seconds since 1970; None = until the browser closes
    pub expires: Option<f64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Start {
    pub id: u64,
    /// the browser's own download of the same file, given up once the engine has proved itself
    pub op: u64,
    pub url: String,
    pub path: PathBuf,
    pub size: u64,
    /// bytes already here, when going on
    pub got: u64,
    pub mime: String,
    pub referer: String,
    pub agent: String,
    pub cookies: Vec<Cookie>,
    /// new: prove it first; resume: go on; refresh: go on from another address; direct: a link
    pub mode: Mode,
    pub limit: u64,
}
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    New,
    Resume,
    Refresh,
    /// only a link: `path` is the folder and the server names the file
    Direct,
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "c", rename_all = "lowercase")]
pub enum Cmd {
    Opts { limit: u64, conns: u32 },
    Start(Box<Start>),
    Stop { id: u64 },
    /// Stop and delete what arrived.
    Drop { id: u64, path: PathBuf },
    Limit { id: u64, limit: u64 },
    /// Wait with the connection open, or go on. For a file that the website sends only in one piece: after
    /// a real stop it would begin again.
    Hold { id: u64, on: bool },
}

enum Ctl {
    Stop,
    Drop,
    Limit(u64),
    Hold(bool),
    Conns(u32),
}

/// Delete a download's unfinished file and its resume state.
pub fn remove_parts(path: &Path) {
    let mut part = path.as_os_str().to_owned();
    part.push(".mdm.part");
    let _ = std::fs::remove_file(PathBuf::from(part));
    let mut state = path.as_os_str().to_owned();
    state.push(".mdm.json");
    let _ = std::fs::remove_file(PathBuf::from(state));
}

fn say(v: serde_json::Value) {
    let mut o = std::io::stdout().lock();
    if writeln!(o, "{v}").and_then(|_| o.flush()).is_err() {
        // the browser is gone; stdin closes too and ends the process properly
    }
}

/// Mark the file as coming from the internet, as browsers do, so Windows SmartScreen checks it.
pub fn mark(path: &Path, url: &str, referer: &str) {
    #[cfg(windows)]
    {
        let clean = |s: &str| s.replace(['\r', '\n'], "");
        let mut s = path.as_os_str().to_owned();
        s.push(":Zone.Identifier");
        let mut t = "[ZoneTransfer]\r\nZoneId=3\r\n".to_string();
        if !referer.is_empty() {
            t.push_str(&format!("ReferrerUrl={}\r\n", clean(referer)));
        }
        t.push_str(&format!("HostUrl={}\r\n", clean(url)));
        let _ = std::fs::write(PathBuf::from(s), t);
    }
    #[cfg(not(windows))]
    let _ = (path, url, referer);
}

fn options(s: &Start, global: &Arc<Limiter>, conns: u32) -> Options {
    let jar = CookieJar::new();
    for c in &s.cookies {
        let host_only = !c.domain.starts_with('.');
        jar.add_browser(&c.name, &c.value, &c.domain, host_only, &c.path, c.secure, c.expires);
    }
    let (url, referer) = (s.url.clone(), s.referer.clone());
    let mut o = Options {
        max_connections: conns,
        speed_limit: (s.limit > 0).then_some(s.limit),
        global: Some(global.clone()),
        proxy: Proxy::System,
        cookie_jar: Some(Arc::new(jar)),
        expected_size: (s.size > 0).then_some(s.size),
        expected_type: (!s.mime.is_empty()).then(|| s.mime.clone()),
        on_file_created: Some(FileHook::new(move |p| mark(p, &url, &referer))),
        ..Options::default()
    };
    if !s.agent.is_empty() {
        o.speak_as(s.agent.clone());
    }
    o
}

fn headers(s: &Start) -> http::HeaderMap {
    let mut h = http::HeaderMap::new();
    if let Ok(v) = s.referer.parse() {
        if !s.referer.is_empty() {
            h.insert(http::header::REFERER, v);
        }
    }
    h
}

/// Check that `s.url` is the same file as the one half downloaded, then put it in the resume state.
async fn readdress(s: &Start, opts: &Options) -> Result<(), String> {
    let url: url::Url = s.url.parse().map_err(|_| "Not a web address.".to_string())?;
    let state = state_path(&s.path);
    let expect = FreshExpect { state_file: Some(state.clone()), size: Some(s.size), ..Default::default() };
    match check_fresh_address(url.clone(), headers(s), opts, expect).await {
        Ok(FreshCheck::Match { .. }) => {}
        Ok(FreshCheck::Mismatch(_)) => return Err("That link leads to a different file.".into()),
        Err(e) => return Err(e.to_string()),
    }
    let mut saved = ResumeState::load(&state)?;
    saved.url = url.clone();
    saved.final_url = url;
    let tmp = state.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(&saved).map_err(|e| e.to_string())?)
        .and_then(|_| std::fs::rename(&tmp, &state))
        .map_err(|e| e.to_string())
}

async fn drive(mut s: Start, global: Arc<Limiter>, mut conns: u32, mut ctl: mpsc::UnboundedReceiver<Ctl>) {
    // `proved`: the browser has handed the file over; until then a failure changes nothing for it.
    let mut proved = matches!(s.mode, Mode::Resume | Mode::Direct);
    let mut resume = matches!(s.mode, Mode::Resume | Mode::Refresh);
    let mut named = s.mode != Mode::Direct; // `path` is the file, not only its folder
    let (mut tries, mut last_got, mut shown) = (0u32, s.got, s.got);
    let base = s.got;
    let began = Instant::now();
    let reject = |s: &Start, why: &str| say(json!({"e": "reject", "id": s.id, "op": s.op, "why": why}));

    let (mut one, mut held) = (false, false); // one piece only; and it waits
    let fresh = s.mode == Mode::New;
    let mut before = None; // the resume state as it was, should the new address turn out wrong
    if s.mode == Mode::Refresh {
        before = std::fs::read(state_path(&s.path)).ok();
        if let Err(e) = readdress(&s, &options(&s, &global, conns)).await {
            reject(&s, &e);
            return;
        }
        s.mode = Mode::Resume;
    }
    loop {
        let url: url::Url = match s.url.parse() {
            Ok(u) => u,
            Err(_) => return reject(&s, "Not a web address."),
        };
        let opts = options(&s, &global, conns);
        let req = Request { url, headers: headers(&s), dest: if named { Destination::Free(s.path.clone()) } else { Destination::Dir(s.path.clone()) } };
        let state = state_path(&s.path);
        let d = if !named {
            Download::start(req, opts)
        } else if resume {
            Download::resume_or_start(state, req, opts, None, shown)
        } else {
            Download::start_or_resume_own(state, req, opts, None)
        };
        let mut tick = tokio::time::interval(Duration::from_millis(250));
        let mut quiet = false; // told to stop: the browser already shows it so
        let mut delete = false;
        let end = loop {
            tokio::select! {
                _ = tick.tick() => {}
                // once told to stop, nothing more is read: a closed channel would answer at once
                c = ctl.recv(), if !quiet => match c {
                    Some(Ctl::Limit(n)) => { s.limit = n; if !held { d.set_speed_limit((n > 0).then_some(n)); } }
                    // (one byte in a second)
                    Some(Ctl::Hold(on)) => { held = on; d.set_speed_limit(if on { Some(1) } else { (s.limit > 0).then_some(s.limit) }); }
                    Some(Ctl::Conns(n)) => { conns = n; d.set_connections(n); }
                    c => { quiet = true; delete = matches!(c, Some(Ctl::Drop)); d.cancel(); }
                }
            }
            let v = d.snapshot();
            if let Some(f) = &v.file {
                s.path = f.clone();
                named = true;
            }
            if quiet {
                if matches!(v.state, State::Done | State::Failed | State::Cancelled) {
                    break v;
                }
                continue;
            }
            one = v.resumable == Some(false) || v.resumable.is_none() && began.elapsed() > ONE_PIECE;
            shown = v.downloaded;
            if v.downloaded > last_got {
                last_got = v.downloaded;
                if v.state == State::Downloading {
                    tries = 0;
                }
            }
            let ends = matches!(v.state, State::Done | State::Failed | State::Cancelled);
            if !proved {
                // new bytes, so the engine has also compared what was here with the server's
                let moving = v.downloaded > base && v.state != State::Probing && v.state != State::Failed;
                // A website that sends a file only in one piece is quicker with the browser itself; but only
                // here a speed limit can be kept.
                let capped = s.limit > 0 || global.get().is_some();
                let whole = v.resumable == Some(false) || began.elapsed() > ONE_PIECE;
                let same = v.size == Some(s.size) && (v.resumable == Some(true) || v.state == State::Done || capped && whole);
                if moving && same {
                    proved = true;
                    let whole = v.file.as_ref().filter(|_| v.state == State::Done);
                    say(json!({"e": "accept", "id": s.id, "op": s.op, "path": whole, "one": one}));
                } else if ends
                    || v.size.is_some_and(|n| n != s.size)
                    || moving && v.resumable == Some(false)
                    || began.elapsed() > if capped { PROVE / 2 } else { PROVE }
                {
                    // (`resumable` is None until the server has answered a request for a part)
                    let why = v.error.unwrap_or_else(|| "The server does not allow fast downloads.".into());
                    d.cancel();
                    let out = d.wait().await;
                    if fresh {
                        remove_parts(&s.path);
                        if let Ok(o) = out {
                            let _ = std::fs::remove_file(o.path); // finished, but another file
                        }
                    }
                    if let Some(b) = &before {
                        let _ = std::fs::write(state_path(&s.path), b); // back to the old address
                    }
                    return reject(&s, &why);
                }
            }
            if ends {
                break v;
            }
            if proved && !held {
                say(json!({"e": "up", "id": s.id, "state": "downloading", "one": one, "got": v.downloaded,
                           "total": v.size.unwrap_or(s.size), "path": if named { s.path.as_path() } else { Path::new("") }}));
            }
        };
        let _ = d.wait().await;
        if quiet {
            if delete {
                remove_parts(&s.path);
                // finished in the same moment: the browser knows whether the file is to stay
                if end.state == State::Done {
                    say(json!({"e": "up", "id": s.id, "state": "done", "path": s.path}));
                }
            }
            return;
        }
        let up = |state: &str, note: &str, new_link: bool| {
            say(json!({"e": "up", "id": s.id, "state": state, "got": end.downloaded, "note": note,
                       "total": end.size.unwrap_or(s.size), "path": if named { s.path.as_path() } else { Path::new("") }, "new_link": new_link}))
        };
        if end.state == State::Done {
            return up("done", "", false);
        }
        let Some(err) = end.failure.clone() else { return up("paused", "", false) };
        if one && end.downloaded > 0 {
            remove_parts(&s.path);
            return up("failed", "The connection was lost. This website cannot continue a file, so it has to begin again.", false);
        }
        if !err.transient() || tries >= RETRIES {
            return up("failed", &err.to_string(), err.wants_new_address());
        }
        tries += 1;
        resume = true;
        up("waiting", "", false);
        let wake = tokio::time::sleep(download_retry_wait(&err, tries));
        tokio::pin!(wake);
        loop {
            tokio::select! {
                _ = &mut wake => break,
                c = ctl.recv() => match c {
                    Some(Ctl::Limit(n)) => s.limit = n,
                    Some(Ctl::Hold(_)) => {}
                    Some(Ctl::Conns(n)) => conns = n,
                    c => {
                        if matches!(c, Some(Ctl::Drop)) { remove_parts(&s.path); }
                        return;
                    }
                }
            }
        }
    }
}

pub fn run() {
    let Ok(rt) = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() else { return };
    let (tx, mut rx) = mpsc::unbounded_channel::<Cmd>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if let Ok(c) = serde_json::from_str(&line) {
                if tx.send(c).is_err() {
                    break;
                }
            }
        }
    });
    rt.block_on(async move {
        let global = Arc::new(Limiter::new(None));
        let mut conns = 8;
        let mut jobs: HashMap<u64, mpsc::UnboundedSender<Ctl>> = HashMap::new();
        let mut tasks = tokio::task::JoinSet::new();
        while let Some(cmd) = rx.recv().await {
            while tasks.try_join_next().is_some() {}
            match cmd {
                Cmd::Opts { limit, conns: n } => {
                    global.set((limit > 0).then_some(limit));
                    conns = n.clamp(1, 16);
                    for j in jobs.values() {
                        let _ = j.send(Ctl::Conns(conns));
                    }
                }
                Cmd::Start(s) => {
                    let (t, r) = mpsc::unbounded_channel();
                    // an older run of the same download ends first; the engine waits for its files
                    if let Some(old) = jobs.insert(s.id, t) {
                        let _ = old.send(Ctl::Stop);
                    }
                    tasks.spawn(drive(*s, global.clone(), conns, r));
                }
                Cmd::Stop { id } => {
                    if let Some(j) = jobs.remove(&id) {
                        let _ = j.send(Ctl::Stop);
                    }
                }
                Cmd::Drop { id, path } => match jobs.remove(&id) {
                    Some(j) if j.send(Ctl::Drop).is_ok() => {}
                    _ => remove_parts(&path),
                },
                Cmd::Hold { id, on } => {
                    if let Some(j) = jobs.get(&id) {
                        let _ = j.send(Ctl::Hold(on));
                    }
                }
                Cmd::Limit { id, limit } => {
                    if let Some(j) = jobs.get(&id) {
                        let _ = j.send(Ctl::Limit(limit));
                    }
                }
            }
        }
        // stdin closed: save everything, then leave
        for (_, j) in jobs {
            let _ = j.send(Ctl::Stop);
        }
        let _ = tokio::time::timeout(Duration::from_secs(15), async { while tasks.join_next().await.is_some() {} }).await;
    });
    rt.shutdown_timeout(Duration::from_secs(1));
}
