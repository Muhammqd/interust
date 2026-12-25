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
