//! Small questions for Windows.

use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::*,
        Globalization::*,
        Graphics::Gdi::*,
        System::SystemInformation::{GetLocalTime, GetTickCount64},
        UI::WindowsAndMessaging::*,
    },
};

pub fn now() -> u64 {
    unsafe { GetTickCount64() }
}

/// Time and date in the user's own format, and how long until the time changes.
pub fn clock() -> (String, String, u64) {
    let mut buffer = [0u16; 128];
    unsafe {
        let local = GetLocalTime();
        let length = GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&local), PCWSTR::null(), Some(&mut buffer));
        let time = text(&buffer, length);
        let length = GetDateFormatEx(
            PCWSTR::null(),
            DATE_LONGDATE,
            Some(&local),
            PCWSTR::null(),
            Some(&mut buffer),
            PCWSTR::null(),
        );
        let date = text(&buffer, length);
        let left = 60_000 - u64::from(local.wSecond) * 1000 - u64::from(local.wMilliseconds).min(999);
        (time, date, left)
    }
}

/// `length` counts the closing zero, and is 0 when the call failed.
fn text(buffer: &[u16], length: i32) -> String {
    String::from_utf16_lossy(&buffer[..(length - 1).max(0) as usize])
}

pub fn pointer() -> Option<POINT> {
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point).ok().map(|()| point) }
}

/// True when another app fills the display the notch is on.
pub fn fullscreen_app_over(notch: HWND) -> bool {
    unsafe {
        let app = GetForegroundWindow();
        let monitor = MonitorFromWindow(notch, MONITOR_DEFAULTTOPRIMARY);
        if app.is_invalid() || app == notch || MonitorFromWindow(app, MONITOR_DEFAULTTONEAREST) != monitor {
            return false;
        }
        // A maximized window also covers the display when the taskbar auto-hides, but it keeps its caption.
        if GetWindowLongW(app, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0 {
            return false;
        }
        let mut name = [0u16; 32];
        let length = GetClassNameW(app, &mut name) as usize;
        if matches!(String::from_utf16_lossy(&name[..length]).as_str(), "Progman" | "WorkerW") {
            return false;
        }
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut rect = RECT::default();
        GetMonitorInfoW(monitor, &mut info).as_bool()
            && GetWindowRect(app, &mut rect).is_ok()
            && rect.left <= info.rcMonitor.left
            && rect.top <= info.rcMonitor.top
            && rect.right >= info.rcMonitor.right
            && rect.bottom >= info.rcMonitor.bottom
    }
}
