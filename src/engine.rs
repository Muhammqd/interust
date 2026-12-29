//! The browser's side of the download helper (dlhelper.rs): starts it when needed, talks to it,
//! and lets it go when nothing is downloading.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::dlhelper::Cmd;

pub const ARG: &str = "--dl-helper";

#[derive(Default)]
pub struct Engine {
    stdin: Option<ChildStdin>,
    /// Counts the helpers started, so late words from an earlier one are told apart.
    pub gen: u64,
}

impl Engine {
    pub fn running(&self) -> bool {
        self.stdin.is_some()
    }

    /// `opts` goes first to a new helper; `tell(gen, None)` means that it has ended.
    pub fn send(&mut self, cmd: &Cmd, opts: Cmd, tell: impl Fn(u64, Option<Value>) + Send + 'static) {
        if self.stdin.is_none() {
            self.gen += 1;
            let gen = self.gen;
            match spawn() {
                Ok(mut child) => {
                    self.stdin = child.stdin.take();
                    let out = child.stdout.take();
                    std::thread::spawn(move || {
                        for line in out.into_iter().flat_map(|o| BufReader::new(o).lines()).map_while(Result::ok) {
                            if let Ok(v) = serde_json::from_str(&line) {
                                tell(gen, Some(v));
                            }
                        }
                        let _ = child.wait();
                        tell(gen, None);
                    });
                    self.write(&opts);
                }
                Err(_) => return tell(gen, None),
            }
        }
        self.write(cmd);
    }

    /// Only to a helper that runs.
    pub fn write(&mut self, cmd: &Cmd) {
        if let (Some(i), Ok(s)) = (&mut self.stdin, serde_json::to_string(cmd)) {
            let _ = writeln!(i, "{s}").and_then(|_| i.flush());
        }
    }

    /// The helper saves what it has and ends.
    pub fn close(&mut self) {
        self.stdin = None;
        self.gen += 1;
    }
}

fn spawn() -> std::io::Result<Child> {
    let mut c = Command::new(std::env::current_exe()?);
    c.arg(ARG).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // no console window
    }
    c.spawn()
}

/// What browsers send as Referer: the whole page address to the same site, else its site only,
/// and nothing from a secure page to an insecure address.
pub fn referer(page: &str, to: &str) -> String {
    let origin = |u: &str| -> Option<String> {
        let (s, r) = u.split_once("://")?;
        let host = r.split(['/', '?', '#']).next()?.rsplit('@').next()?;
        (s == "http" || s == "https").then(|| format!("{s}://{host}"))
    };
    let (Some(a), Some(b)) = (origin(page), origin(to)) else { return String::new() };
    if a == b {
        let u = page.split('#').next().unwrap_or("");
        return u.replacen(&format!("{}@", u.split("://").nth(1).and_then(|r| r.split('/').next()).and_then(|h| h.rsplit_once('@')).map_or("\0", |x| x.0)), "", 1);
    }
    if a.starts_with("https") && !b.starts_with("https") {
        return String::new();
    }
    a + "/"
}

/// An unfinished download, kept in downloads.json for the next start. No cookies.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Saved {
    pub id: u64,
    pub name: String,
    pub url: String,
    pub path: String,
    pub page: String,
    pub got: i64,
    pub total: i64,
    pub time: u64,
    pub limit: u64,
    pub note: String,
    pub new_link: bool,
    /// it was running when the browser closed
    pub running: bool,
    pub failed: bool,
    /// saved for later
    pub later: bool,
    pub fresh: bool,
    /// the website sends it only in one piece
    pub one: bool,
    /// set by version 0.9 for its video downloads, which are gone again
    #[serde(skip_serializing)]
    pub video: Option<serde_json::Value>,
}

#[cfg(test)]
mod tests {
    use super::referer;
    #[test]
    fn referers() {
        assert_eq!(referer("https://a.com/x?y#z", "https://a.com/f.zip"), "https://a.com/x?y");
        assert_eq!(referer("https://a.com/x?y", "https://b.com/f.zip"), "https://a.com/");
        assert_eq!(referer("https://a.com/x", "http://a.com/f.zip"), "");
        assert_eq!(referer("https://me:pw@a.com/x", "https://a.com/f"), "https://a.com/x");
        assert_eq!(referer("about:blank", "https://a.com/f"), "");
    }
}
