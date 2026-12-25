//! Full screen from a maximized window. Windows goes on calling such a window maximized, and tao keeps
//! every maximized window clear of the taskbar. So the page ended above it, and Windows drew an old
//! window frame in the strip that was left. While full screen is on, the page gets the whole window.

#[cfg(windows)]
mod win {
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows::Win32::UI::WindowsAndMessaging::WM_NCCALCSIZE;

    static FULL: AtomicBool = AtomicBool::new(false);

    /// Has to be told before the window changes.
    pub fn full(on: bool) {
        FULL.store(on, Ordering::Relaxed);
    }

    unsafe extern "system" fn heard(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
        if m == WM_NCCALCSIZE && FULL.load(Ordering::Relaxed) {
            return LRESULT(0); // no frame: the inside is as large as the window
        }
        DefSubclassProc(h, m, w, l)
    }

    /// Once, after the window has been made: whoever comes last is asked first.
    pub fn listen(hwnd: isize) {
        let _ = unsafe { SetWindowSubclass(HWND(hwnd as *mut _), Some(heard), 72, 0) };
    }
}
#[cfg(windows)]
pub use win::{full, listen};

#[cfg(not(windows))]
pub fn full(_: bool) {}
#[cfg(not(windows))]
pub fn listen(_: isize) {}
