//! New versions of Interust, from the releases of its GitHub page.
//!
//! A release holds the setup program, `update.json` (version, what is new, size and SHA-256 of the
//! setup) and `update.json.sig`, made with a secret key that only the publisher has. Nothing is
//! downloaded, let alone started, before the signature is right. Everything happens in a thread
//! that ends when it is done, so between two checks this takes no memory.

use aws_lc_rs::{digest, signature};
use serde::Deserialize;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Both are put in when GitHub builds a release (.github/workflows/publish.yml). A copy that
/// somebody builds at home has neither, and does not replace itself.
const REPO: Option<&str> = option_env!("INTERUST_REPO");
const KEY: Option<&str> = option_env!("INTERUST_PUBKEY");

pub const NOW: &str = env!("CARGO_PKG_VERSION");
const NEWS: &str = include_str!("../WHATSNEW.txt");
const MAX_SETUP: u64 = 300 << 20;

#[derive(Debug, Clone)]
pub enum State {
    Checking,
    Latest,
    Loading(String, u64),
    Ready(Ready),
    Failed(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ready {
    pub version: String,
    pub notes: String,
    path: PathBuf,
    sha256: String,
}

#[derive(Deserialize)]
struct Info {
    version: String,
    #[serde(default)]
    notes: String,
    size: u64,
    sha256: String,
}

pub fn page() -> Option<String> {
    REPO.filter(|r| !r.is_empty()).map(|r| format!("https://github.com/{r}/releases/latest"))
}

/// Can this copy replace itself? It must come from the setup, so not from a folder of its own.
pub fn possible() -> bool {
    KEY.is_some_and(|k| !k.is_empty()) && page().is_some() && home().is_some()
}

fn home() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    dir.join("uninstall.exe").exists().then_some(dir)
}

/// What is new in this version.
pub fn news() -> String {
    NEWS.lines().skip(1).take_while(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("\n")
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if s.len() % 2 != 0 || !s.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

fn number(v: &str) -> Option<[u32; 3]> {
    let mut p = v.split('.').map(|x| x.parse().ok());
    let n = [p.next()??, p.next()??, p.next()??];
    p.next().is_none().then_some(n)
}

fn newer(v: &str, than: &str) -> bool {
    matches!((number(v), number(than)), (Some(a), Some(b)) if a > b)
}

fn signed(json: &[u8], sig: &str, key: &str) -> bool {
    let (Some(k), Some(s)) = (unhex(key), unhex(sig)) else { return false };
    signature::UnparsedPublicKey::new(&signature::ED25519, k).verify(json, &s).is_ok()
}

fn sum(path: &Path) -> Option<String> {
    let mut f = fs::File::open(path).ok()?;
    let mut c = digest::Context::new(&digest::SHA256);
    let mut b = vec![0; 1 << 16];
    loop {
        match f.read(&mut b).ok()? {
            0 => return Some(hex(c.finish().as_ref())),
            n => c.update(&b[..n]),
        }
    }
}

fn get(url: &str) -> Result<ureq::Response, String> {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(20))
        .timeout_read(Duration::from_secs(40))
        .https_only(!cfg!(test))
        .build()
        .get(url)
        .set("User-Agent", "Interust")
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(404, _) => "No version has been published yet.".into(),
            ureq::Error::Status(c, _) => format!("GitHub answered with error {c}."),
            ureq::Error::Transport(_) => "GitHub could not be reached. Check the internet connection.".into(),
        })
}

fn small(url: &str) -> Result<Vec<u8>, String> {
    let mut b = Vec::new();
    get(url)?.into_reader().take(200_000).read_to_end(&mut b).map_err(|_| "The connection was lost.".to_string())?;
    Ok(b)
}

/// Looks for a newer version and downloads it into `dir`. None: this is the newest one.
fn fetch(base: &str, key: &str, now: &str, dir: &Path, tell: &dyn Fn(State)) -> Result<Option<Ready>, String> {
    let json = small(&format!("{base}/update.json"))?;
    let sig = small(&format!("{base}/update.json.sig"))?;
    if !signed(&json, &String::from_utf8_lossy(&sig), key) {
        return Err("The update does not have the right signature, so it was not used.".into());
    }
    let i: Info = serde_json::from_slice(&json).map_err(|_| "The update could not be read.".to_string())?;
    let to = dir.join(format!("Interust-Setup-{}.exe", i.version));
    let is_new = newer(&i.version, now);
    // setups of earlier updates
    for f in fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = f.file_name().to_string_lossy().to_string();
        if n.starts_with("Interust-Setup-") && !(is_new && f.path() == to) {
            let _ = fs::remove_file(f.path());
        }
    }
    if !is_new {
        return Ok(None);
    }
    if i.size > MAX_SETUP {
        return Err("The update is too large.".into());
    }
    let ready = Ready { version: i.version.clone(), notes: i.notes, path: to.clone(), sha256: i.sha256.to_lowercase() };
    if sum(&to).as_deref() == Some(&ready.sha256) {
        return Ok(Some(ready)); // downloaded earlier
    }
    let full = |_| "The update could not be saved. Is the disk full?".to_string();
    fs::create_dir_all(dir).map_err(full)?;
    let part = to.with_extension("part");
    let mut from = get(&format!("{base}/Interust-Setup.exe"))?.into_reader().take(i.size + 1);
    let mut f = fs::File::create(&part).map_err(full)?;
    let (mut b, mut got, mut said) = (vec![0; 1 << 16], 0u64, 101);
    loop {
        let n = from.read(&mut b).map_err(|_| "The connection was lost.".to_string())?;
        if n == 0 {
            break;
        }
        f.write_all(&b[..n]).map_err(full)?;
        got += n as u64;
        let pct = (got * 100 / i.size.max(1)).min(100);
        if pct / 5 != said / 5 {
            said = pct;
            tell(State::Loading(i.version.clone(), pct));
        }
    }
    f.sync_all().map_err(full)?;
    drop(f);
    if sum(&part).as_deref() != Some(&ready.sha256) {
        let _ = fs::remove_file(&part);
        return Err("The update arrived damaged. Interust will try again later.".into());
    }
    fs::rename(&part, &to).map_err(full)?;
    Ok(Some(ready))
}

fn dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
    base.join("Interust").join("updates")
}

pub fn check(tell: impl Fn(State) + Send + 'static) {
    std::thread::spawn(move || {
        tell(State::Checking);
        let base = page().map(|p| p + "/download").unwrap_or_default();
        tell(match fetch(&base, KEY.unwrap_or(""), NOW, &dir(), &tell) {
            Ok(Some(r)) => State::Ready(r),
            Ok(None) => State::Latest,
            Err(e) => State::Failed(e),
        });
    });
}

/// Starts the setup, which waits until this program has ended. `again`: and then opens the new one.
pub fn install(r: &Ready, again: bool) -> bool {
    let Some(home) = home() else { return false };
    if sum(&r.path).as_deref() != Some(&r.sha256) {
        return false; // changed since it was checked
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new(&r.path);
        c.current_dir(dir()).raw_arg("/S /UPDATE");
        if again {
            c.raw_arg("/START");
        }
        // NSIS wants the folder last and without quotes
        return c.raw_arg(format!("/D={}", home.display())).spawn().is_ok();
    }
    #[cfg(not(windows))]
    {
        let _ = (home, again);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    /// A small web server: path -> what it answers.
    fn serve(files: HashMap<&'static str, Vec<u8>>) -> (String, Arc<Mutex<Vec<String>>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let (at, log) = (format!("http://{}", l.local_addr().unwrap()), Arc::new(Mutex::new(Vec::new())));
        let seen = log.clone();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let mut s = s.unwrap();
                let (mut q, mut b) = (Vec::new(), [0; 1024]);
                while !q.windows(4).any(|w| w == b"\r\n\r\n") {
                    let n = s.read(&mut b).unwrap();
                    q.extend_from_slice(&b[..n]);
                }
                let path = String::from_utf8_lossy(&q).split(' ').nth(1).unwrap().to_string();
                seen.lock().unwrap().push(path.clone());
                let _ = match files.get(path.as_str()) {
                    Some(f) => {
                        let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", f.len());
                        s.write_all(f)
                    }
                    None => write!(s, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
                };
            }
        });
        (at, log)
    }

    fn key(n: u8) -> (signature::Ed25519KeyPair, String) {
        use signature::KeyPair;
        let k = signature::Ed25519KeyPair::from_seed_unchecked(&[n; 32]).unwrap();
        let p = hex(k.public_key().as_ref());
        (k, p)
    }

    fn release(k: &signature::Ed25519KeyPair, version: &str, setup: &[u8], real: &[u8]) -> HashMap<&'static str, Vec<u8>> {
        let sha = hex(digest::digest(&digest::SHA256, real).as_ref());
        let j = serde_json::json!({"version": version, "notes": "- new", "size": real.len(), "sha256": sha}).to_string().into_bytes();
        let sig = hex(k.sign(&j).as_ref()).into_bytes();
        HashMap::from([("/update.json", j), ("/update.json.sig", sig), ("/Interust-Setup.exe", setup.to_vec())])
    }

    fn folder(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("interust-upd-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn versions() {
        assert!(newer("0.15.1", "0.15.0") && newer("0.16.0", "0.15.9") && newer("1.0.0", "0.99.99") && newer("0.15.10", "0.15.9"));
        assert!(!newer("0.15.0", "0.15.0") && !newer("0.14.9", "0.15.0") && !newer("../x", "0.1.0") && !newer("9", "0.1.0") && !newer("1.2.3.4", "0.1.0"));
    }

    #[test]
    fn news_is_about_this_version() {
        assert_eq!(NEWS.lines().next(), Some(NOW));
        assert!(!news().is_empty());
    }

    #[test]
    fn downloads_a_signed_update_once() {
        let (k, p) = key(1);
        let setup = vec![7u8; 400_000];
        let (at, log) = serve(release(&k, "0.2.0", &setup, &setup));
        let d = folder("ok");
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("Interust-Setup-0.0.9.exe"), "old").unwrap();
        fs::write(d.join("mine.txt"), "x").unwrap();
        let said = RefCell::new(0);
        let r = fetch(&at, &p, "0.1.0", &d, &|_| *said.borrow_mut() += 1).unwrap().unwrap();
        assert_eq!((r.version.as_str(), r.notes.as_str()), ("0.2.0", "- new"));
        assert_eq!(fs::read(&r.path).unwrap(), setup);
        assert!(*said.borrow() > 2);
        assert!(!d.join("Interust-Setup-0.0.9.exe").exists() && d.join("mine.txt").exists());
        // the next check does not download it again
        assert_eq!(fetch(&at, &p, "0.1.0", &d, &|_| ()).unwrap().unwrap(), r);
        assert_eq!(log.lock().unwrap().iter().filter(|x| x.ends_with(".exe")).count(), 1);
        // and once it is installed, the file goes
        assert!(fetch(&at, &p, "0.2.0", &d, &|_| ()).unwrap().is_none());
        assert!(!r.path.exists());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn refuses_what_is_not_right() {
        let (k, p) = key(1);
        let (thief, _) = key(2);
        let good = vec![7u8; 5000];
        let (at, log) = serve(release(&thief, "0.2.0", &good, &good));
        let d = folder("bad");
        assert!(fetch(&at, &p, "0.1.0", &d, &|_| ()).unwrap_err().contains("signature"));
        assert!(fetch(&at, "", "0.1.0", &d, &|_| ()).is_err());
        assert!(!log.lock().unwrap().iter().any(|x| x.ends_with(".exe")), "nothing is downloaded");
        // the right signature, but another program behind it
        for other in [vec![8u8; 5000], vec![7u8; 4999], vec![7u8; 9000]] {
            let (at, _) = serve(release(&k, "0.2.0", &other, &good));
            assert!(fetch(&at, &p, "0.1.0", &d, &|_| ()).unwrap_err().contains("damaged"));
            assert_eq!(fs::read_dir(&d).unwrap().count(), 0);
        }
        // a changed update.json
        let mut f = release(&k, "0.2.0", &good, &good);
        let j = String::from_utf8(f["/update.json"].clone()).unwrap().replace("0.2.0", "0.3.0");
        f.insert("/update.json", j.into_bytes());
        assert!(fetch(&serve(f).0, &p, "0.1.0", &d, &|_| ()).unwrap_err().contains("signature"));
        // an older version, signed long ago, is never installed over a newer one
        assert!(fetch(&serve(release(&k, "0.0.9", &good, &good)).0, &p, "0.1.0", &d, &|_| ()).unwrap().is_none());
        assert!(fetch(&serve(HashMap::new()).0, &p, "0.1.0", &d, &|_| ()).unwrap_err().contains("published"));
        assert!(fetch("http://127.0.0.1:9", &p, "0.1.0", &d, &|_| ()).unwrap_err().contains("internet"));
        let _ = fs::remove_dir_all(d);
    }
}
