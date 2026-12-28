//! Is it really the owner of the computer? Before a password can be read, Windows asks for the face, the
//! finger or the PIN. And the clipboard for a password: not in the history of Windows (Win+V), not sent to
//! other computers, and emptied after a while.

use windows::core::{w, HSTRING, PCWSTR};
use windows::Foundation::IAsyncOperation;
use windows::Security::Credentials::UI::{UserConsentVerificationResult as Got, UserConsentVerifier, UserConsentVerifierAvailability as Can};
use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::WinRT::IUserConsentVerifierInterop;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Answer {
    Yes,
    No,
    /// this computer has none of the three
    Cannot,
}

/// Asks beside everything else; `done` comes from another thread.
pub fn ask(me: isize, why: &str, done: impl FnOnce(Answer) + Send + 'static) {
    let why = HSTRING::from(why);
    std::thread::spawn(move || {
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let a = verify(HWND(me as _), &why).unwrap_or(Answer::Cannot);
        done(a);
        if com.is_ok() {
            unsafe { CoUninitialize() };
        }
    });
}
fn verify(me: HWND, why: &HSTRING) -> windows::core::Result<Answer> {
    if UserConsentVerifier::CheckAvailabilityAsync()?.get()? != Can::Available {
        return Ok(Answer::Cannot);
    }
    // in front of our window; Windows before 11 has only the other way
    let inside = || -> windows::core::Result<Got> {
        let f = windows::core::factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?;
        let op: IAsyncOperation<Got> = unsafe { f.RequestVerificationForWindowAsync(me, why)? };
        op.get()
    };
    let got = match inside() {
        Ok(g) => g,
        // (once it can ask, everything but a yes is a no)
        Err(_) => UserConsentVerifier::RequestVerificationAsync(why).and_then(|o| o.get()).unwrap_or(Got::Canceled),
    };
    Ok(if got == Got::Verified { Answer::Yes } else { Answer::No })
}

/// Puts it into the clipboard; the number says later whether it is still there.
pub fn copy(s: &str) -> Option<u32> {
    unsafe {
        OpenClipboard(None).ok()?;
        let _ = EmptyClipboard();
        let put = |f: u32, b: &[u8]| {
            let Ok(m) = GlobalAlloc(GMEM_MOVEABLE, b.len()) else { return false };
            let p = GlobalLock(m) as *mut u8;
            if p.is_null() {
                return false;
            }
            std::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len());
            let _ = GlobalUnlock(m);
            SetClipboardData(f, HANDLE(m.0)).is_ok()
        };
        let not = |n: PCWSTR| put(RegisterClipboardFormatW(n), &0u32.to_le_bytes());
        not(w!("ExcludeClipboardContentFromMonitorProcessing"));
        not(w!("CanIncludeInClipboardHistory"));
        not(w!("CanUploadToCloudClipboard"));
        let mut t: Vec<u8> = Vec::with_capacity(s.len() * 2 + 2);
        t.extend(s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        let ok = put(13, &t);
        crate::passwords::wipe(&mut t);
        let _ = CloseClipboard();
        ok.then(|| GetClipboardSequenceNumber())
    }
}
/// Empties the clipboard, if nothing else was copied since.
pub fn forget(n: u32) {
    unsafe {
        if GetClipboardSequenceNumber() == n && OpenClipboard(None).is_ok() {
            let _ = EmptyClipboard();
            let _ = CloseClipboard();
        }
    }
}

pub fn yes(me: isize, what: &str) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe { MessageBoxW(HWND(me as _), &HSTRING::from(what), w!("Interust"), MB_YESNO | MB_ICONQUESTION) == IDYES }
}
