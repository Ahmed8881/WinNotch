//! Small questions for Windows.

use std::path::PathBuf;

use windows::{
    core::{w, Owned, GUID, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        Globalization::*,
        Graphics::Gdi::*,
        System::{
            Com::CoTaskMemFree,
            SystemInformation::{GetLocalTime, GetSystemTimeAsFileTime, GetTickCount64},
            Threading::*,
        },
        UI::{
            Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
            Shell::{FOLDERID_Documents, FOLDERID_Downloads, SHGetKnownFolderPath, ShellExecuteW, KF_FLAG_DEFAULT},
            WindowsAndMessaging::*,
        },
    },
};

use crate::{dates, settings::Clock, visibility::Front};

pub fn now() -> u64 {
    unsafe { GetTickCount64() }
}

/// Time and date the way the user wants them, and how long until the next minute.
pub fn clock(style: Clock, seconds: bool) -> (String, String, u64) {
    let format = match (style, seconds) {
        (Clock::Windows, _) => PCWSTR::null(),
        (Clock::Twelve, false) => w!("h:mm tt"),
        (Clock::Twelve, true) => w!("h:mm:ss tt"),
        (Clock::Day, false) => w!("HH:mm"),
        (Clock::Day, true) => w!("HH:mm:ss"),
    };
    // Windows only takes this flag without a format.
    let flags = if format.is_null() && !seconds { TIME_NOSECONDS } else { Default::default() };
    let mut buffer = [0u16; 128];
    unsafe {
        let local = GetLocalTime();
        let length = GetTimeFormatEx(PCWSTR::null(), flags, Some(&local), format, Some(&mut buffer));
        let time = text(&buffer, length);
        let left = 60_000 - u64::from(local.wSecond) * 1000 - u64::from(local.wMilliseconds).min(999);
        (time, date(DATE_LONGDATE, PCWSTR::null()), left)
    }
}

/// Such as "Tue 29 Dec".
pub fn short_date() -> String {
    date(Default::default(), w!("ddd d MMM"))
}

/// Such as "2026-12-29", for file names.
pub fn file_date() -> String {
    date(Default::default(), w!("yyyy-MM-dd"))
}

fn date(flags: ENUM_DATE_FORMATS_FLAGS, format: PCWSTR) -> String {
    let mut buffer = [0u16; 128];
    let length = unsafe { GetDateFormatEx(PCWSTR::null(), flags, None, format, Some(&mut buffer), PCWSTR::null()) };
    text(&buffer, length)
}

/// Universal time in units of 100 nanoseconds since 1601.
pub fn file_time() -> i64 {
    let time = unsafe { GetSystemTimeAsFileTime() };
    (i64::from(time.dwHighDateTime) << 32) | i64::from(time.dwLowDateTime)
}

/// When today began here, in seconds since 1970.
pub fn midnight() -> i64 {
    let local = unsafe { GetLocalTime() };
    let today = i64::from(local.wHour) * 3600 + i64::from(local.wMinute) * 60 + i64::from(local.wSecond);
    file_time() / 10_000_000 - 11_644_473_600 - today
}

pub fn downloads() -> Option<PathBuf> {
    known_folder(&FOLDERID_Downloads)
}

pub fn documents() -> Option<PathBuf> {
    known_folder(&FOLDERID_Documents)
}

fn known_folder(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let folder = path.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(path.0.cast()));
        folder
    }
}

/// Local time in minutes since 1970.
pub fn local_minutes() -> i64 {
    let now = unsafe { GetLocalTime() };
    let day = dates::from_civil(now.wYear.into(), now.wMonth.into(), now.wDay.into());
    day * 24 * 60 + i64::from(now.wHour) * 60 + i64::from(now.wMinute)
}

/// Such as "Tue 6:52 PM".
pub fn day_and_time(at: &SYSTEMTIME) -> String {
    let (mut day, mut time) = ([0u16; 32], [0u16; 32]);
    let none = PCWSTR::null();
    unsafe {
        let length = GetDateFormatEx(none, Default::default(), Some(at), w!("ddd"), Some(&mut day), none);
        let day = text(&day, length);
        let length = GetTimeFormatEx(none, TIME_NOSECONDS, Some(at), none, Some(&mut time));
        format!("{day} {}", text(&time, length))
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

/// Milliseconds since the keyboard or mouse was last used.
pub fn idle() -> u64 {
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    let _ = unsafe { GetLastInputInfo(&mut last) };
    // The last use is counted in 32 bits, which start over every 49 days.
    u64::from((now() as u32).wrapping_sub(last.dwTime))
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
