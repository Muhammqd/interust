//! Is Interust the program in front? tao's `Focused` does not say that: it also tells of a loss when
//! a click moves the keyboard from the window to the page inside it.

#[cfg(windows)]
mod win {
    use std::cell::RefCell;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetAncestor, GetForegroundWindow, IsIconic, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, GA_ROOTOWNER, WINEVENT_OUTOFCONTEXT,
    };

    thread_local!(static TELL: RefCell<Option<Box<dyn Fn()>>> = const { RefCell::new(None) });

    /// In front, and not minimized. Windows that belong to it, such as "choose a file", count too.
    pub fn is_front(hwnd: isize) -> bool {
        let me = HWND(hwnd as _);
        unsafe {
            let f = GetForegroundWindow();
            !IsIconic(me).as_bool() && (f == me || GetAncestor(f, GA_ROOTOWNER) == me)
        }
    }

    unsafe extern "system" fn changed(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
        TELL.with(|t| {
            if let Some(f) = t.borrow().as_ref() {
                f()
            }
        });
    }

    /// Calls `tell` in this thread whenever another window comes to the front or one is minimized or
    /// restored. Windows sends word; nothing is asked again and again.
    pub fn watch(tell: impl Fn() + 'static) {
        TELL.with(|t| *t.borrow_mut() = Some(Box::new(tell)));
        // (the one before "minimize end" is "minimize start")
        for e in [EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND - 1, EVENT_SYSTEM_MINIMIZEEND] {
            unsafe { SetWinEventHook(e, e, None, Some(changed), 0, 0, WINEVENT_OUTOFCONTEXT) };
        }
    }
}
#[cfg(windows)]
pub use win::{is_front, watch};

#[cfg(not(windows))]
pub fn is_front(_: isize) -> bool {
    true
}
#[cfg(not(windows))]
pub fn watch(_: impl Fn() + 'static) {}
