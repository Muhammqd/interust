//! Follows the downloads of the web engine. Its own word is not enough: WebView2 sometimes stops telling
//! about a download (known at Microsoft, WebView2Feedback #5857, #5638 and #4435). The bar then stands still,
//! and "finished" never comes although the file is there. So we ask by ourselves again and again, and look
//! at the file.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// What the disk says about one download.
pub struct Disk {
    began: SystemTime,
    /// a file of that name was there before (the user chose to write over it)
    there: bool,
    /// how large the finished file was the last time, and how many times in a row
    seen: (u64, u32),
}
impl Disk {
    pub fn new(path: &Path) -> Disk {
        // (disks do not keep the time exactly)
        Disk { began: SystemTime::now() - Duration::from_secs(3), there: path.exists(), seen: (0, 0) }
    }
    /// The size of the file if it is complete. The engine gives a file its real name only at the very end;
    /// until then it is called "....crdownload". `total`: 0 if nobody knows.
    pub fn finished(&mut self, path: &Path, total: u64) -> Option<u64> {
        let m = std::fs::metadata(path).ok().filter(|m| m.is_file() && m.len() > 0)?;
        let n = m.len();
        if self.there && m.modified().is_ok_and(|t| t < self.began) {
            return None; // still the old one
        }
        self.seen = if self.seen.0 == n { (n, self.seen.1 + 1) } else { (n, 1) };
        // not the size that was announced (it may have come packed): only when nothing happens any more
        let sure = if n == total { 1 } else if total == 0 && !self.there { 2 } else { 6 };
        (self.seen.1 >= sure).then_some(n)
    }
    /// Is there an unfinished file that could be this one?
    pub fn coming(&self, path: &Path) -> bool {
        let mut own = path.as_os_str().to_owned();
        own.push(".crdownload");
        Path::new(&own).exists() || !self.parts(path).is_empty()
    }
    /// Programs are called "Unconfirmed 123456.crdownload" until the end.
    fn parts(&self, path: &Path) -> Vec<PathBuf> {
        let l = std::fs::read_dir(path.parent().unwrap_or(path)).into_iter().flatten().flatten().filter(|e| {
            let n = e.file_name();
            let n = n.to_string_lossy();
            n.starts_with("Unconfirmed ") && n.ends_with(".crdownload") && e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t >= self.began)
        });
        l.map(|e| e.path()).collect()
    }
    /// How much of the unfinished file is on the disk.
    pub fn arrived(&self, path: &Path) -> u64 {
        let size = |p: &Path| std::fs::metadata(p).map_or(0, |m| m.len());
        let mut own = path.as_os_str().to_owned();
        own.push(".crdownload");
        let n = size(Path::new(&own));
        if n > 0 {
            return n;
        }
        // with two of them nobody knows which is which
        match &self.parts(path)[..] {
            [one] => size(one),
            _ => 0,
        }
    }
}

/// Less on the disk than was announced? (More is fine: it came packed.)
pub fn cut_off(there: i64, announced: i64) -> bool {
    announced > 0 && there < announced
}

/// A file that came a second time because the engine and the helper both finished it.
pub fn same_place(a: &str, b: &str) -> bool {
    PathBuf::from(a.to_lowercase()) == PathBuf::from(b.to_lowercase())
}

#[cfg(windows)]
pub use win::*;

#[cfg(windows)]
mod win {
    use super::Disk;
    use crate::wvext::DlInfo;
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::path::Path;
    use std::rc::Rc;
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{BOOL, HWND};
    use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

    /// So often we ask.
    const EVERY: u32 = 400;

    struct Op {
        op: ICoreWebView2DownloadOperation,
        incog: bool,
        tell: Rc<dyn Fn(DlInfo)>,
        disk: RefCell<Disk>,
        /// The helper tries the same file. If it is quicker, the finished file is its own, and may have the
        /// very name that this one is to get.
        offered: Cell<bool>,
        /// what was said last: how much, and the state
        said: Cell<(i64, &'static str)>,
        /// the size that was announced (the engine forgets it when the connection ends too early)
        size: Cell<i64>,
    }
    thread_local! {
        static OPS: RefCell<HashMap<u64, Rc<Op>>> = RefCell::new(HashMap::new());
        static CLOCK: Cell<usize> = const { Cell::new(0) };
    }

    fn text(f: impl FnOnce(*mut PWSTR) -> windows::core::Result<()>) -> String {
        let mut p = PWSTR::null();
        match f(&mut p) {
            Ok(()) if !p.is_null() => webview2_com::take_pwstr(p),
            _ => String::new(),
        }
    }

    /// `path`: where it will be.
    pub fn follow(id: u64, op: &ICoreWebView2DownloadOperation, path: &Path, incog: bool, tell: Rc<dyn Fn(DlInfo)>) {
        let o = Op { op: op.clone(), incog, tell, disk: RefCell::new(Disk::new(path)), offered: Cell::new(false), said: Cell::new((-1, "")), size: Cell::new(0) };
        OPS.with(|m| m.borrow_mut().insert(id, Rc::new(o)));
        ask_again();
    }
    fn ask_again() {
        if CLOCK.with(Cell::get) == 0 {
            CLOCK.with(|c| c.set(unsafe { SetTimer(None, 0, EVERY, Some(clock)) }));
        }
    }
    unsafe extern "system" fn clock(_: HWND, _: u32, n: usize, _: u32) {
        let all: Vec<(u64, Rc<Op>)> = OPS.with(|m| m.borrow().iter().map(|(i, o)| (*i, o.clone())).collect());
        let mut busy = false;
        for (id, o) in all {
            // (one that rests is only looked at again after a button was pressed)
            if matches!(o.said.get().1, "" | "downloading") {
                report(id);
                busy = true;
            }
        }
        if !busy {
            let _ = KillTimer(None, n);
            CLOCK.with(|c| c.set(0));
        }
    }

    /// Tells the browser how a download is doing.
    pub fn report(id: u64) {
        let Some(o) = OPS.with(|m| m.borrow().get(&id).cloned()) else { return };
        let (mut got, mut total) = (0i64, 0i64);
        let mut st = COREWEBVIEW2_DOWNLOAD_STATE::default();
        let mut why = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
        let mut can = BOOL(0);
        unsafe {
            let _ = o.op.BytesReceived(&mut got);
            let _ = o.op.TotalBytesToReceive(&mut total);
            let _ = o.op.State(&mut st);
            let _ = o.op.InterruptReason(&mut why);
            let _ = o.op.CanResume(&mut can);
        }
        let path = text(|p| unsafe { o.op.ResultFilePath(p) });
        let mut state = if st == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
            "done"
        } else if st == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
            "downloading"
        } else if why == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED {
            "paused"
        } else if why == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED {
            "canceled"
        } else {
            "failed"
        };
        total = total.max(0);
        o.size.set(o.size.get().max(total));
        if state == "downloading" && !path.is_empty() {
            let file = Path::new(&path);
            let mut disk = o.disk.borrow_mut();
            if let Some(n) = disk.finished(file, total as u64).filter(|_| !(o.offered.get() && disk.coming(file))) {
                state = "done";
                (got, total) = (n as i64, n as i64);
            } else if got <= o.said.get().0 {
                // no news from the engine: what does the disk say?
                got = got.max(o.said.get().0).max(disk.arrived(file) as i64);
                if total > 0 {
                    got = got.min(total);
                }
            }
        }
        // The engine also calls a file finished when the website hung up in the middle of it.
        let mut note = String::new();
        let over = state == "done" || state == "canceled" || st == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED;
        if state == "done" {
            let there = std::fs::metadata(&path).map_or(got, |m| m.len() as i64);
            if super::cut_off(there, o.size.get()) {
                state = "failed";
                (got, total) = (there, o.size.get());
                note = "The website ended the download too early. The file is not complete.".into();
                can = BOOL(0);
            }
        }
        o.said.set((got, state));
        let url = text(|p| unsafe { o.op.Uri(p) });
        let info = DlInfo { id, url, path, got, total, state, can_resume: can.as_bool(), incog: o.incog, note, ..Default::default() };
        if over {
            OPS.with(|m| m.borrow_mut().remove(&id));
        }
        (o.tell)(info);
    }

    /// The helper tries to fetch the same file, or no longer does.
    pub fn offered(id: u64, on: bool) {
        if let Some(o) = OPS.with(|m| m.borrow().get(&id).cloned()) {
            o.offered.set(on);
        }
    }

    /// The helper has the file: end the engine's own download of it, unseen. False when that is
    /// already over (finished or cancelled). `helpers`: the finished file of the helper, if it has one.
    pub fn give_up(id: u64, helpers: &str) -> bool {
        let Some(o) = OPS.with(|m| m.borrow().get(&id).cloned()) else { return false };
        let path = text(|p| unsafe { o.op.ResultFilePath(p) });
        if helpers.is_empty() || !super::same_place(helpers, &path) {
            report(id); // it may have finished without a word
            if OPS.with(|m| !m.borrow().contains_key(&id)) {
                return false;
            }
        }
        OPS.with(|m| m.borrow_mut().remove(&id));
        let _ = unsafe { o.op.Cancel() };
        true
    }

    /// `what`: pause, resume or cancel.
    pub fn control(id: u64, what: &str) {
        let Some(o) = OPS.with(|m| m.borrow().get(&id).cloned()) else { return };
        let _ = unsafe {
            match what {
                "pause" => o.op.Pause(),
                "resume" => o.op.Resume(),
                "cancel" => o.op.Cancel(),
                _ => Ok(()),
            }
        };
        if what == "resume" {
            o.said.set((o.said.get().0, ""));
        }
        report(id);
        ask_again();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn looks_at_the_file() {
        let d = std::env::temp_dir().join(format!("dlwatch-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let p = d.join("Setup.exe");
        let mut k = Disk::new(&p);
        assert_eq!((k.finished(&p, 100), k.arrived(&p)), (None, 0));
        // a program on its way, then complete
        let part = d.join("Unconfirmed 1234.crdownload");
        fs::write(&part, [0; 40]).unwrap();
        assert_eq!((k.finished(&p, 100), k.arrived(&p)), (None, 40));
        // two of them: nobody knows
        fs::write(d.join("Unconfirmed 99.crdownload"), [0; 7]).unwrap();
        assert!(k.arrived(&p) == 0 && k.coming(&p));
        fs::write(d.join("Setup.exe.crdownload"), [0; 55]).unwrap();
        assert_eq!(k.arrived(&p), 55);
        fs::write(&part, [0; 100]).unwrap();
        fs::rename(&part, &p).unwrap();
        assert_eq!(k.finished(&p, 100), Some(100));
        // size not announced: when it was the same twice; not the announced size: later
        let mut k = Disk { there: false, ..Disk::new(&p) };
        assert_eq!((k.finished(&p, 0), k.finished(&p, 0)), (None, Some(100)));
        let mut k = Disk { there: false, ..Disk::new(&p) };
        assert_eq!((0..6).map(|_| k.finished(&p, 70)).collect::<Vec<_>>(), [None, None, None, None, None, Some(100)]);
        // an empty file is nothing
        fs::write(&p, "").unwrap();
        assert_eq!((k.finished(&p, 0), k.finished(&p, 0)), (None, None));
        // to be written over: the old file is not the new one, even with the same size
        fs::write(&p, [1; 100]).unwrap();
        let old = SystemTime::now() - Duration::from_secs(3600);
        fs::File::options().write(true).open(&p).unwrap().set_modified(old).unwrap();
        let mut k = Disk::new(&p);
        assert_eq!((0..9).filter_map(|_| k.finished(&p, 100)).count(), 0);
        fs::write(&p, [2; 100]).unwrap();
        assert_eq!(k.finished(&p, 100), Some(100));
        assert_eq!(k.finished(&d, 0), None);
        fs::remove_dir_all(&d).unwrap();
        assert!(cut_off(1_000_000, 1_000_000_000) && !cut_off(100, 100) && !cut_off(300, 100) && !cut_off(5, 0) && !cut_off(5, -1));
        assert!(same_place("C:/A/b.EXE", "c:/a/B.exe") && !same_place("a.exe", "a (1).exe"));
    }
}
