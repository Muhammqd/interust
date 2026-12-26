//! The computer's clock, sleep and shutdown.

/// Today (`2026-12-23`) and the minute of the day, local time.
pub fn local_now() -> (String, u32) {
    #[cfg(windows)]
    {
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        (format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay), t.wHour as u32 * 60 + t.wMinute as u32)
    }
    #[cfg(not(windows))]
    ("2026-01-01".into(), 0)
}

/// The Downloads folder of Windows.
pub fn downloads_dir() -> std::path::PathBuf {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
        if let Ok(p) = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None) {
            let s = p.to_string().unwrap_or_default();
            windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
            if !s.is_empty() {
                return s.into();
            }
        }
    }
    std::path::PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("Downloads")
}

/// Month, day, hour and minute of a moment (seconds since 1970) on this computer's clock.
pub fn local(t: u64) -> (u32, u32, u32, u32) {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
        use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
        let f = t.saturating_add(11_644_473_600).saturating_mul(10_000_000);
        let f = FILETIME { dwLowDateTime: f as u32, dwHighDateTime: (f >> 32) as u32 };
        let (mut u, mut l) = (SYSTEMTIME::default(), SYSTEMTIME::default());
        if FileTimeToSystemTime(&f, &mut u).is_ok() && SystemTimeToTzSpecificLocalTime(None, &u, &mut l).is_ok() {
            return (l.wMonth as u32, l.wDay as u32, l.wHour as u32, l.wMinute as u32);
        }
    }
    let _ = t;
    (1, 1, 0, 0)
}

/// `14:05` or `2:05 PM`, as the user has it set in Windows.
pub fn clock(h: u32, m: u32) -> String {
    if half_day() {
        format!("{}:{m:02} {}", if h % 12 == 0 { 12 } else { h % 12 }, if h < 12 { "AM" } else { "PM" })
    } else {
        format!("{h:02}:{m:02}")
    }
}
fn half_day() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_ITIME};
        static YES: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        return *YES.get_or_init(|| {
            let mut b = [0u16; 8];
            let n = unsafe { GetLocaleInfoEx(windows::core::PCWSTR::null(), LOCALE_ITIME, Some(&mut b)) };
            n > 0 && b[0] == b'0' as u16
        });
    }
    #[cfg(not(windows))]
    false
}

/// Keep the computer from going to sleep by itself (the screen may still turn off).
pub fn keep_awake(on: bool) {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
        SetThreadExecutionState(if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS });
    }
    #[cfg(not(windows))]
    let _ = on;
}

/// Shut the computer down. Not forced: programs with unsaved work can still stop it.
pub fn shut_down() {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("shutdown").args(["/s", "/t", "10"]).creation_flags(0x0800_0000).spawn();
    }
}

/// Windows' battery saver is on.
#[cfg(windows)]
pub fn battery_saver() -> bool {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) }.is_ok() && s.SystemStatusFlag == 1
}
#[cfg(not(windows))]
pub fn battery_saver() -> bool {
    false
}
