//! The icon next to the clock, and seeing to it that Interust runs only once.
//! Plain Windows calls: the icon sends its clicks to the browser's own window.

#[derive(Debug, Clone, Copy)]
pub enum Act {
    /// show the window again
    Open,
    NewTab,
    Quit,
}

#[cfg(windows)]
pub use win::*;

#[cfg(windows)]
mod win {
    use super::Act;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, OnceLock};
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::Shell::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    type Tell = Box<dyn Fn(Act) + Send>;
    static TELL: OnceLock<Mutex<Tell>> = OnceLock::new();
    static SHOWN: AtomicBool = AtomicBool::new(false);
    const CLICK: u32 = WM_APP + 71;

    fn tell(a: Act) {
        if let Some(Ok(f)) = TELL.get().map(|t| t.lock()) {
            f(a);
        }
    }
    /// A second start asks the first one for its window with this message.
    fn wake() -> u32 {
        unsafe { RegisterWindowMessageW(w!("InterustShowWindow")) }
    }
    /// Sent to all when the taskbar was started anew: its icons are gone.
    fn taskbar() -> u32 {
        unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }
    }

    /// True when no other Interust runs for this user. Otherwise that one shows its window.
    /// `wait`: the other one is just closing (a restart).
    /// `link`: what the other one is to open.
    pub fn only_one(wait: bool, link: Option<&str>) -> bool {
        for i in 0.. {
            unsafe {
                let Ok(m) = CreateMutexW(None, false, w!("Local\\InterustBrowser")) else { return true };
                if GetLastError() != ERROR_ALREADY_EXISTS {
                    return true; // held until the program ends
                }
                let _ = windows::Win32::Foundation::CloseHandle(m);
                // (it may just be starting, or just ending: then this one takes its place)
                if let Some(l) = link.filter(|_| i < 100) {
                    if crate::opener::hand_over(l) {
                        return false;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    continue;
                }
                if !wait || i >= 150 {
                    let _ = AllowSetForegroundWindow(ASFW_ANY);
                    let _ = PostMessageW(HWND_BROADCAST, wake(), WPARAM(0), LPARAM(0));
                    return false;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        true
    }

    /// Hear the icon's clicks through the browser's window.
    pub fn listen(hwnd: isize, f: impl Fn(Act) + Send + 'static) {
        let _ = TELL.set(Mutex::new(Box::new(f)));
        let _ = unsafe { SetWindowSubclass(HWND(hwnd as *mut _), Some(heard), 71, 0) };
    }

    unsafe extern "system" fn heard(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
        if m == CLICK {
            match l.0 as u32 {
                WM_LBUTTONUP | NIN_BALLOONUSERCLICK => tell(Act::Open),
                WM_RBUTTONUP => menu(h),
                _ => {}
            }
            return LRESULT(0);
        }
        if m >= 0xC000 {
            if m == wake() {
                tell(Act::Open);
            } else if m == taskbar() && SHOWN.load(Ordering::Relaxed) {
                icon(h.0 as isize, true, false);
            }
        }
        DefSubclassProc(h, m, w, l)
    }

    unsafe fn menu(h: HWND) {
        let Ok(m) = CreatePopupMenu() else { return };
        let _ = AppendMenuW(m, MF_STRING, 1, w!("Open Interust"));
        let _ = AppendMenuW(m, MF_STRING, 2, w!("New tab"));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(m, MF_STRING, 3, w!("Quit Interust"));
        let _ = SetMenuDefaultItem(m, 1, 0);
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        // or the menu would stay open after a click somewhere else
        let _ = SetForegroundWindow(h);
        let pick = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, p.x, p.y, 0, h, None).0;
        let _ = PostMessageW(h, WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(m);
        match pick {
            1 => tell(Act::Open),
            2 => tell(Act::NewTab),
            3 => tell(Act::Quit),
            _ => {}
        }
    }

    /// Show or remove the icon. `hello`: with a message that the browser is still there.
    pub fn icon(hwnd: isize, on: bool, hello: bool) -> bool {
        let put = |to: &mut [u16], s: &str| {
            for (a, b) in to.iter_mut().zip(s.encode_utf16().chain([0])) {
                *a = b;
            }
        };
        let mut d = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: HWND(hwnd as *mut _),
            uID: 1,
            ..Default::default()
        };
        SHOWN.store(on, Ordering::Relaxed);
        unsafe {
            if !on {
                return Shell_NotifyIconW(NIM_DELETE, &d).as_bool();
            }
            d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
            d.uCallbackMessage = CLICK;
            let (x, y) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
            // the program's own icon, number 1 in it
            let own = GetModuleHandleW(None).ok().and_then(|m| LoadImageW(m, PCWSTR(1 as *const u16), IMAGE_ICON, x, y, LR_SHARED).ok());
            d.hIcon = own.map(|i| HICON(i.0)).or_else(|| LoadIconW(None, IDI_APPLICATION).ok()).unwrap_or_default();
            put(&mut d.szTip, "Interust");
            if hello {
                d.uFlags |= NIF_INFO;
                put(&mut d.szInfoTitle, "Interust is still running");
                put(&mut d.szInfo, "Your tabs are kept here, next to the clock. Right-click the icon to quit.");
            }
            let ok = Shell_NotifyIconW(NIM_ADD, &d).as_bool() || Shell_NotifyIconW(NIM_MODIFY, &d).as_bool();
            SHOWN.store(ok, Ordering::Relaxed);
            ok
        }
    }
}

#[cfg(not(windows))]
pub fn only_one(_: bool, _: Option<&str>) -> bool {
    true
}
#[cfg(not(windows))]
pub fn listen(_: isize, _: impl Fn(Act) + Send + 'static) {}
#[cfg(not(windows))]
pub fn icon(_: isize, _: bool, _: bool) -> bool {
    false
}
