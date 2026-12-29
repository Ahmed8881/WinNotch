//! Small questions for Windows.

use windows::{
    core::{Owned, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        Globalization::*,
        Graphics::Gdi::*,
        System::{
            SystemInformation::{GetLocalTime, GetTickCount64},
            Threading::*,
        },
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::*},
    },
};

use crate::visibility::Front;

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

/// Opens a web address or a file the way double-clicking it would.
pub fn open(target: &str) {
    unsafe {
        ShellExecuteW(None, PCWSTR::null(), &HSTRING::from(target), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

pub fn pointer() -> Option<POINT> {
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point).ok().map(|()| point) }
}

/// What is in front, or `None` for the taskbar and the notch itself, which do not change the answer.
pub fn front(notch: HWND) -> Option<Front> {
    unsafe {
        let app = GetForegroundWindow();
        if app.is_invalid() {
            return Some(Front::Desktop);
        }
        let mut name = [0u16; 32];
        let length = GetClassNameW(app, &mut name) as usize;
        match String::from_utf16_lossy(&name[..length]).as_str() {
            "Progman" | "WorkerW" => return Some(Front::Desktop),
            "Shell_TrayWnd" => return None,
            _ if app == notch => return None,
            _ => {}
        }
        let monitor = MonitorFromWindow(notch, MONITOR_DEFAULTTOPRIMARY);
        if MonitorFromWindow(app, MONITOR_DEFAULTTONEAREST) != monitor {
            return Some(Front::Window);
        }
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut rect = RECT::default();
        let covered = GetMonitorInfoW(monitor, &mut info).as_bool()
            && GetWindowRect(app, &mut rect).is_ok()
            && rect.left <= info.rcMonitor.left
            && rect.top <= info.rcMonitor.top
            && rect.right >= info.rcMonitor.right
            && rect.bottom >= info.rcMonitor.bottom;
        // A maximized window also covers the display when the taskbar auto-hides, but it keeps its caption.
        let caption = GetWindowLongW(app, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        Some(match () {
            _ if covered && !caption => Front::Fullscreen,
            _ if IsZoomed(app).as_bool() => Front::Maximized,
            _ => Front::Window,
        })
    }
}

/// File name of the program in front, in lower case.
pub fn front_program() -> Option<String> {
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut id));
        let process = Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?);
        let (mut path, mut length) = ([0u16; 1024], 1024);
        QueryFullProcessImageNameW(*process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length).ok()?;
        let path = String::from_utf16_lossy(&path[..length as usize]);
        path.rsplit('\\').next().map(str::to_lowercase)
    }
}
