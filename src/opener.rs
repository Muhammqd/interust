//! Interust as the program that opens links: what Windows has to know about it, and the links that come in.

/// Before a link on the command line; everything after it is the link.
pub const ARG: &str = "--open";
/// The kinds of files that a browser shows.
const FILES: [&str; 6] = ["htm", "html", "xht", "xhtml", "pdf", "svg"];

/// The link in the command line with which Windows has started the program. Everything after `--open` counts
/// as one, so that no link can smuggle in something else for the program to do.
pub fn from_line(line: &str) -> Option<String> {
    // first the program itself, in quotes when there are blanks in its path
    let t = line.trim_start();
    let rest = match t.strip_prefix('"') {
        Some(t) => t.split_once('"')?.1,
        None => t.split_once(char::is_whitespace)?.1,
    };
    let link = rest.trim_start().strip_prefix(ARG)?;
    let link = link.strip_prefix([' ', '\t'])?.trim();
    clean(link.strip_prefix('"').map_or(link, |l| l.strip_suffix('"').unwrap_or(l)))
}

/// A link from another program: a website, or a page that is on this computer. Anything else is not opened.
pub fn clean(link: &str) -> Option<String> {
    let link = link.trim();
    if link.is_empty() || link.len() > 32_000 || link.chars().any(char::is_control) {
        return None;
    }
    let web = |u: &str| url::Url::parse(u).ok().filter(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some_and(|h| !h.is_empty())).map(|u| u.to_string());
    let low = link.to_ascii_lowercase();
    if low.starts_with("http:") || low.starts_with("https:") {
        return web(link);
    }
    // a file of this computer: C:\...; not one of the network, which would be told who opens it
    let path = if low.starts_with("file:") {
        let u = url::Url::parse(link).ok()?;
        if u.host_str().is_some_and(|h| !h.is_empty()) {
            return None;
        }
        let p = u.path().trim_start_matches('/');
        let mut b = Vec::new();
        let (raw, mut i) = (p.as_bytes(), 0);
        while i < raw.len() {
            let two = (raw[i] == b'%').then(|| p.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
            b.push(two.unwrap_or(raw[i]));
            i += if two.is_some() { 3 } else { 1 };
        }
        String::from_utf8(b).ok()?
    } else {
        link.to_string()
    };
    let b = path.as_bytes();
    let local = b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/');
    let kind = path.rsplit_once('.').map(|x| x.1.to_ascii_lowercase())?;
    if !local || !FILES.contains(&kind.as_str()) || path.chars().any(char::is_control) {
        return None;
    }
    let mut out = String::from("file:///");
    for c in path.replace('\\', "/").chars() {
        match c {
            '%' | '#' | '?' | '"' | '<' | '>' | '`' | '{' | '}' | '|' | '^' | ' ' => out += &format!("%{:02X}", c as u32),
            _ => out.push(c),
        }
    }
    url::Url::parse(&out).ok().map(|u| u.to_string())
}

/// What is written for Windows, below HKEY_CURRENT_USER: key, name ("" for the key itself), value.
/// The setup writes the same (installer/interust.nsi).
pub fn entries(exe: &str) -> Vec<(String, String, String)> {
    let (icon, open) = (format!("{exe},0"), format!("\"{exe}\" {ARG} \"%1\""));
    let client = r"Software\Clients\StartMenuInternet\Interust";
    let mut v = Vec::new();
    let mut put = |k: String, n: &str, x: &str| v.push((k, n.to_string(), x.to_string()));
    for (id, name) in [("InterustURL", "Interust link"), ("InterustHTML", "Interust page")] {
        let k = format!(r"Software\Classes\{id}");
        put(k.clone(), "", name);
        if id == "InterustURL" {
            put(k.clone(), "URL Protocol", "");
        }
        put(format!(r"{k}\DefaultIcon"), "", &icon);
        put(format!(r"{k}\Application"), "ApplicationName", "Interust");
        put(format!(r"{k}\Application"), "ApplicationIcon", &icon);
        put(format!(r"{k}\shell\open\command"), "", &open);
    }
    put(client.into(), "", "Interust");
    put(format!(r"{client}\DefaultIcon"), "", &icon);
    put(format!(r"{client}\shell\open\command"), "", &format!("\"{exe}\""));
    let cap = format!(r"{client}\Capabilities");
    put(cap.clone(), "ApplicationName", "Interust");
    put(cap.clone(), "ApplicationDescription", "A web browser that stays light on memory.");
    put(cap.clone(), "ApplicationIcon", &icon);
    put(format!(r"{cap}\StartMenu"), "StartMenuInternet", "Interust");
    for p in ["http", "https"] {
        put(format!(r"{cap}\URLAssociations"), p, "InterustURL");
    }
    for f in FILES {
        put(format!(r"{cap}\FileAssociations"), &format!(".{f}"), "InterustHTML");
    }
    put(r"Software\RegisteredApplications".into(), "Interust", &cap);
    v
}

#[cfg(windows)]
pub use win::*;

#[cfg(windows)]
mod win {
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::System::DataExchange::COPYDATASTRUCT;
    use windows::Win32::System::Environment::GetCommandLineW;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
    use windows::Win32::UI::Shell::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    /// The mark of a message with a link.
    const MARK: usize = 0x494E_5452;
    const CLASS: PCWSTR = w!("InterustLinks");
    type Tell = Box<dyn Fn(String)>;
    thread_local! {
        static TELL: std::cell::RefCell<Option<Tell>> = const { std::cell::RefCell::new(None) };
    }

    /// The link with which the program was started.
    pub fn given() -> Option<String> {
        super::from_line(&unsafe { GetCommandLineW().to_string() }.ok()?)
    }

    /// Hears the links that later starts of the program hand over.
    pub fn listen(f: impl Fn(String) + 'static) {
        TELL.with(|t| *t.borrow_mut() = Some(Box::new(f)));
        unsafe {
            let ins = GetModuleHandleW(None).unwrap_or_default();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(heard), hInstance: ins.into(), lpszClassName: CLASS, ..Default::default() });
            // a window that is never seen, only for messages
            let _ = CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, HWND_MESSAGE, None, ins, None);
        }
    }
    unsafe extern "system" fn heard(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if m != WM_COPYDATA {
            return DefWindowProcW(h, m, w, l);
        }
        let d = &*(l.0 as *const COPYDATASTRUCT);
        if d.dwData != MARK || d.lpData.is_null() || d.cbData == 0 || d.cbData > 32_000 {
            return LRESULT(0);
        }
        // every program could send this, so it is looked at again
        let b = std::slice::from_raw_parts(d.lpData as *const u8, d.cbData as usize);
        let link = std::str::from_utf8(b).ok().and_then(super::clean);
        let Some(link) = link else { return LRESULT(0) };
        TELL.with(|t| {
            if let Ok(Some(f)) = t.try_borrow().as_deref() {
                f(link);
            }
        });
        LRESULT(1)
    }

    /// Hands the link to the Interust that is running. False: there is none that listens (yet).
    pub fn hand_over(link: &str) -> bool {
        unsafe {
            let Ok(h) = FindWindowExW(HWND_MESSAGE, None, CLASS, None) else { return false };
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            // Windows lets only the program in front bring another one to the front
            let _ = AllowSetForegroundWindow(pid);
            let d = COPYDATASTRUCT { dwData: MARK, cbData: link.len() as u32, lpData: link.as_ptr() as *mut _ };
            // (without an answer the link still arrives, so it is not sent twice)
            let _ = SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(0), LPARAM(&d as *const _ as isize), SMTO_NORMAL, 10_000, None);
            true
        }
    }

    /// Tells Windows that this program can open links.
    pub fn register() -> bool {
        let Some(exe) = std::env::current_exe().ok().and_then(|e| e.to_str().map(String::from)) else { return false };
        let ok = super::entries(&exe).into_iter().all(|(k, n, v)| {
            let b: Vec<u16> = v.encode_utf16().chain([0]).collect();
            unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(k), &HSTRING::from(n), REG_SZ.0, Some(b.as_ptr() as *const _), b.len() as u32 * 2) }.is_ok()
        });
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
        ok
    }

    /// Do links of other programs open here? `None`: Windows does not say.
    pub fn is_default() -> Option<bool> {
        unsafe {
            let a: IApplicationAssociationRegistration = CoCreateInstance(&ApplicationAssociationRegistration, None, CLSCTX_INPROC_SERVER).ok()?;
            let id = |p: PCWSTR| -> Option<String> {
                let s = a.QueryCurrentDefault(p, AT_URLPROTOCOL, AL_EFFECTIVE).ok()?;
                let t = s.to_string().ok();
                windows::Win32::System::Com::CoTaskMemFree(Some(s.0 as *const _));
                t
            };
            let (x, y) = (id(w!("https"))?, id(w!("http")).unwrap_or_default());
            Some(x == "InterustURL" && y == x)
        }
    }

    /// The page of the Windows settings where the browser is chosen. Only the user can do that.
    pub fn settings() -> bool {
        // (Windows 10 does not know the part after the question mark and shows its general page)
        let open = |u: PCWSTR| unsafe { ShellExecuteW(None, w!("open"), u, None, None, SW_SHOWNORMAL) }.0 as isize > 32;
        open(w!("ms-settings:defaultapps?registeredAppUser=Interust")) || open(w!("ms-settings:defaultapps"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_the_command_line() {
        let l = |s: &str| from_line(s);
        let exe = r#""C:\Users\A B\AppData\Local\Programs\Interust\interust.exe""#;
        assert_eq!(l(&format!(r#"{exe} --open "https://a.example/x?y=1&z=2#q""#)).as_deref(), Some("https://a.example/x?y=1&z=2#q"));
        assert_eq!(l(&format!("{exe}  --open https://a.example")).as_deref(), Some("https://a.example/"));
        assert_eq!(l(r"C:\interust.exe --open http://a.example/").as_deref(), Some("http://a.example/"));
        // everything after --open is the link, whatever is in it
        assert_eq!(l(&format!(r#"{exe} --open "https://a.example/" --again""#)).as_deref(), Some("https://a.example/%22%20--again"));
        for bad in [String::new(), exe.into(), format!("{exe} --again"), format!("{exe} --opening https://a.example"), format!("{exe} --again --open https://a.example"), format!("{exe} --open"), format!(r#"{exe} --open """#), format!(r#"{exe} "https://a.example/""#)] {
            assert_eq!(l(&bad), None, "{bad}");
        }
    }
    #[test]
    fn takes_only_what_is_safe() {
        for (a, b) in [
            ("HTTPS://A.example", "https://a.example/"),
            ("http://[::1]:80/x", "http://[::1]/x"),
            (r"C:\My pages\100% #1.html", "file:///C:/My%20pages/100%25%20%231.html"),
            ("file:///C:/My%20pages/a.PDF", "file:///C:/My%20pages/a.PDF"),
            ("file:///c:/a%23b.svg", "file:///c:/a%23b.svg"),
        ] {
            assert_eq!(clean(a).as_deref(), Some(b), "{a}");
        }
        for bad in ["", "javascript:alert(1)", "http://", "https:", "data:text/html,x", "edge://settings", "file://server/share/x.html", r"\\server\share\x.html", r"\\?\C:\x.html", "//server/x.html", r"C:\Windows\system32\calc.exe", r"C:\x.html:stream", "C:x.html", "x.html", r"C:\x.hta", "file:///C:/x.exe", "ms-settings:", "--again", "https://a.example/\nx", "file:///C:/a%0Ab.html", "about:blank", "chrome-extension://aaaa/x.html"] {
            assert_eq!(clean(bad), None, "{bad}");
        }
        assert_eq!(clean(&format!("https://a.example/{}", "x".repeat(33_000))), None);
        // what comes out can go in again
        let f = clean(r"C:\Ä b\x.html").unwrap();
        assert_eq!(clean(&f).as_deref(), Some(f.as_str()));
    }
    #[test]
    fn what_windows_is_told() {
        let e = entries(r"C:\P F\interust.exe");
        let get = |k: &str, n: &str| e.iter().find(|x| x.0 == k && x.1 == n).map(|x| x.2.as_str());
        assert_eq!(get(r"Software\Classes\InterustURL\shell\open\command", ""), Some(r#""C:\P F\interust.exe" --open "%1""#));
        assert_eq!(get(r"Software\RegisteredApplications", "Interust"), Some(r"Software\Clients\StartMenuInternet\Interust\Capabilities"));
        assert_eq!(get(r"Software\Clients\StartMenuInternet\Interust\Capabilities\URLAssociations", "https"), Some("InterustURL"));
        // the setup says the same
        let setup = include_str!("../installer/interust.nsi").replace("${LINK}", "InterustURL").replace("${PAGE}", "InterustHTML");
        for (k, n, v) in &e {
            let (k, v) = (k.replace(r"Software\Clients\StartMenuInternet\Interust", "${CLIENT}"), v.replace(r"C:\P F\interust.exe", r"$INSTDIR\interust.exe").replace(r"Software\Clients\StartMenuInternet\Interust", "${CLIENT}"));
            let q = if v.contains('"') { format!("'{v}'") } else { format!("\"{v}\"") };
            let line = format!("WriteRegStr HKCU \"{k}\" \"{n}\" {q}");
            assert!(setup.contains(&line), "the setup does not write: {line}");
        }
    }
}
