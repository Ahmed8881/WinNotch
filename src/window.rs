//! The settings window: an ordinary window, drawn like the notch. Its memory is freed when it closes.

use std::cell::RefCell;

use windows::{
    core::{w, Result, HSTRING},
    Win32::{
        Foundation::*,
        Graphics::{
            Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE},
            Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT},
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::WM_MOUSELEAVE,
            HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow},
            Input::KeyboardAndMouse::*,
            WindowsAndMessaging::*,
        },
    },
};

use crate::{
    lang::tr,
    panel::{self, button, Action, Item, Look, Row},
    render::Renderer,
    settings::{Accent, Page, Setting, Theme},
    system, tray, with_app,
};

const SIZE: (f32, f32) = (780.0, 560.0);
const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0);
const ROWS: usize = 9;
const SITE: &str = "https://ahmed8881.github.io/WinNotch/";
const SOURCE: &str = "https://github.com/Ahmed8881/WinNotch";
const PAGES: [(Page, &str, &str); 8] = [
    (Page::General, "\u{E713}", "General"),
    (Page::Look, "\u{E790}", "Look"),
    (Page::Companion, "\u{E76E}", "Eyes and pet"),
    (Page::Notch, "\u{E7F4}", "Notch"),
    (Page::Alerts, "\u{EA8F}", "Alerts"),
    (Page::Privacy, "\u{E72E}", "Privacy"),
    (Page::Backup, "\u{E8F7}", "Backup"),
    (Page::About, "\u{E946}", "About"),
];

struct Window {
    handle: HWND,
    renderer: Renderer,
    scale: f32,
    page: Page,
    scroll: usize,
    rows: usize,
    theme: Theme,
    accent: Accent,
    items: Vec<Item>,
    pointer: Option<(f32, f32)>,
    /// The item the keyboard is on.
    focus: Option<usize>,
}

thread_local! {
    static WINDOW: RefCell<Option<Window>> = const { RefCell::new(None) };
}

/// Neither the window nor the app may be borrowed when Windows can send messages, such as in a menu.
fn with_window<R>(action: impl FnOnce(&mut Window) -> R) -> Option<R> {
    WINDOW.with(|window| window.try_borrow_mut().ok()?.as_mut().map(action))
}

pub fn open() -> Result<()> {
    if let Some(handle) = with_window(|window| window.handle) {
        unsafe {
            let _ = ShowWindow(handle, SW_RESTORE);
            let _ = SetForegroundWindow(handle);
        }
        return Ok(());
    }
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: tray::icon().unwrap_or_default(),
            lpszClassName: w!("WinNotchSettings"),
            ..Default::default()
        };
        // Fails the second time, when the class is already there.
        RegisterClassW(&class);
        let dpi = GetDpiForSystem();
        let size = outer_size(dpi)?;
        let handle = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class.lpszClassName,
            w!("WinNotch"),
            STYLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            size.cx,
            size.cy,
            None,
            None,
            Some(instance),
            None,
        )?;
        let scale = GetDpiForWindow(handle) as f32 / 96.0;
        let window = Window {
            handle,
            renderer: Renderer::new(scale, SIZE)?,
            scale,
            page: Page::General,
            scroll: 0,
            rows: 0,
            theme: Theme::Black,
            accent: Accent::Cyan,
            items: Vec::new(),
            pointer: None,
            focus: None,
        };
        WINDOW.set(Some(window));
        refresh();
        let _ = ShowWindow(handle, SW_SHOW);
        let _ = SetForegroundWindow(handle);
    }
    Ok(())
}

fn outer_size(dpi: u32) -> Result<SIZE> {
    let scale = dpi as f32 / 96.0;
    let mut area = RECT { right: (SIZE.0 * scale) as i32, bottom: (SIZE.1 * scale) as i32, ..Default::default() };
    unsafe { AdjustWindowRectExForDpi(&mut area, STYLE, false, WINDOW_EX_STYLE::default(), dpi)? };
    Ok(windows::Win32::Foundation::SIZE { cx: area.right - area.left, cy: area.bottom - area.top })
}

/// Reads the settings again and draws.
pub fn refresh() {
    let Some((handle, page)) = with_window(|window| (window.handle, window.page)) else { return };
    let mut read = None;
    with_app(|app| read = Some((app.rows(page), app.settings.theme, app.settings.accent)));
    let Some((rows, theme, accent)) = read else { return };
    with_window(|window| {
        (window.theme, window.accent, window.rows) = (theme, accent, rows.len());
        window.scroll = window.scroll.min(rows.len().saturating_sub(ROWS));
        window.items = items(page, &rows, window.scroll);
    });
    let dark = windows::core::BOOL::from(!matches!(theme, Theme::Light | Theme::Silver | Theme::Ivory));
    unsafe {
        // Older versions of Windows 10 do not know this one, and keep a light title bar.
        let _ = DwmSetWindowAttribute(handle, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4);
        let _ = InvalidateRect(Some(handle), None, false);
    }
}

fn items(page: Page, rows: &[Row], scroll: usize) -> Vec<Item> {
    let (left, right) = (212.0, SIZE.0 - 24.0);
    let plain = |area, look, text: &str| Item { area, look, text: text.into(), action: None };
    let mut items = Vec::new();
    for (index, (tab, icon, name)) in PAGES.into_iter().enumerate() {
        let top = 24.0 + index as f32 * 44.0;
        let look = if tab == page { Look::Chosen } else { Look::Plain };
        items.push(button((16.0, top, 188.0, top + 38.0), look, tr(name), Action::Page(tab)));
        items.push(plain((16.0, top, 52.0, top + 38.0), Look::Glyph, icon));
        if tab == page {
            items.push(plain((left, 20.0, right, 60.0), Look::Title, tr(name)));
        }
    }
    let area = |row: usize| (left, 72.0 + row as f32 * 52.0, right, 72.0 + row as f32 * 52.0 + 46.0);
    if page == Page::About {
        let version = format!("WinNotch {}", env!("CARGO_PKG_VERSION"));
        let lines = [
            version.as_str(),
            "Free and open source, under the MIT licence.",
            "No account, no tracking. It goes online only for the tools that need it:",
            "weather (open-meteo.com), currencies (exchangerate-api.com), lyrics (lrclib.net),",
            "and Plausible or Stripe if you connect them.",
        ];
        for (row, line) in lines.into_iter().enumerate() {
            let top = 72.0 + row as f32 * 26.0;
            items.push(plain((left - 8.0, top, right, top + 26.0), Look::Name, line));
        }
        for (index, (name, link)) in [("Website", SITE), ("Source code", SOURCE)].into_iter().enumerate() {
            let left = left + index as f32 * 150.0;
            items.push(button((left, 220.0, left + 140.0, 256.0), Look::Button, name, Action::Visit(link)));
        }
        return items;
    }
    for (row, entry) in rows.iter().skip(scroll).take(ROWS).enumerate() {
        let area = area(row);
        items.push(button(area, Look::Row, &entry.name, Action::Change(entry.setting)));
        let value = if entry.is_switch() { Look::Switch(entry.chosen == 1) } else { Look::Value };
        items.push(plain((area.0, area.1, area.2 - 6.0, area.3), value, &entry.value()));
    }
    if rows.len() > ROWS {
        let more = if scroll + ROWS < rows.len() { "\u{E70D}" } else { "\u{E70E}" };
        let act = Action::Scroll(scroll + ROWS < rows.len());
        items.push(button((right - 36.0, 24.0, right, 56.0), Look::Icon, more, act));
    }
    items
}

fn act(index: usize) {
    let Some(Some((handle, item, scale))) =
        with_window(|window| Some((window.handle, window.items.get(index)?.clone(), window.scale)))
    else {
        return;
    };
    match item.action {
        Some(Action::Page(page)) => {
            with_window(|window| (window.page, window.scroll) = (page, 0));
        }
        Some(Action::Scroll(down)) => scroll(down),
        Some(Action::Visit(link)) => system::open(link),
        Some(Action::Change(setting)) => change(handle, setting, item.area, scale),
        _ => {}
    }
    refresh();
}

/// Switches change at once; the others offer a list.
fn change(handle: HWND, setting: Setting, area: panel::Area, scale: f32) {
    let mut found = None;
    with_app(|app| found = app.row(setting));
    let Some(row) = found else { return };
    let chosen = if row.labels.len() <= 2 {
        Some(row.next())
    } else {
        let mut corner = POINT { x: (area.2 * scale) as i32, y: (area.3 * scale) as i32 };
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::ClientToScreen(handle, &mut corner);
            let Ok(menu) = CreatePopupMenu() else { return };
            for (index, label) in row.labels.iter().enumerate() {
                let checked = if index == row.chosen { MF_CHECKED } else { MF_UNCHECKED };
                let _ = AppendMenuW(menu, MF_STRING | checked, index + 1, &HSTRING::from(tr(label)));
            }
            let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTALIGN;
            let choice = TrackPopupMenu(menu, flags, corner.x, corner.y, None, handle, None);
            let _ = DestroyMenu(menu);
            (choice.0 as usize).checked_sub(1)
        }
    };
    if let Some(chosen) = chosen {
        with_app(|app| {
            app.choose(setting, chosen);
            app.wake();
        });
    }
}

fn scroll(down: bool) {
    with_window(|window| {
        let last = window.rows.saturating_sub(ROWS);
        window.scroll = if down { (window.scroll + 1).min(last) } else { window.scroll.saturating_sub(1) };
    });
}

fn key(key: VIRTUAL_KEY) {
    let back = unsafe { GetKeyState(VK_SHIFT.0.into()) } < 0;
    let handle = with_window(|window| {
        window.focus = panel::next_item(&window.items, window.focus, key, back).or(window.focus);
        // Screen readers say the title of the window in front when it changes.
        let title = match window.focus.and_then(|index| window.items.get(index..)) {
            Some([item, value, ..]) if value.action.is_none() && item.area.1 == value.area.1 => match value.look {
                Look::Switch(on) => format!("{}: {}", item.text, tr(if on { "On" } else { "Off" })),
                Look::Value => format!("{}: {}", item.text, value.text),
                _ => item.text.clone(),
            },
            Some([item, ..]) => item.text.clone(),
            _ => "WinNotch".into(),
        };
        (window.handle, title)
    });
    if let Some((handle, title)) = handle {
        unsafe {
            let _ = SetWindowTextW(handle, &HSTRING::from(title));
            let _ = InvalidateRect(Some(handle), None, false);
        }
    }
}

extern "system" fn on_message(handle: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let place = |scale: f32| (f32::from(lparam.0 as i16) / scale, f32::from((lparam.0 >> 16) as i16) / scale);
    let redraw = || unsafe {
        let _ = InvalidateRect(Some(handle), None, false);
    };
    match message {
        WM_PAINT => unsafe {
            let mut paint = PAINTSTRUCT::default();
            let screen = BeginPaint(handle, &mut paint);
            with_window(|window| {
                let hover = window.pointer.and_then(|at| panel::hit(&window.items, at));
                let accent = window.accent.rgb();
                let _ = window.renderer.paint(screen, window.theme, accent, &window.items, hover, window.focus);
            });
            let _ = EndPaint(handle, &paint);
        },
        WM_ERASEBKGND => return LRESULT(1),
        WM_MOUSEMOVE => {
            let changed = with_window(|window| {
                let before = window.pointer.and_then(|at| panel::hit(&window.items, at));
                window.pointer = Some(place(window.scale));
                before != window.pointer.and_then(|at| panel::hit(&window.items, at))
            });
            let mut request = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: handle,
                dwHoverTime: 0,
            };
            let _ = unsafe { TrackMouseEvent(&mut request) };
            if changed == Some(true) {
                redraw();
            }
        }
        WM_MOUSELEAVE => {
            with_window(|window| window.pointer = None);
            redraw();
        }
        WM_LBUTTONUP => {
            let hit = with_window(|window| {
                window.focus = None;
                panel::hit(&window.items, place(window.scale))
            });
            if let Some(index) = hit.flatten() {
                act(index);
            }
        }
        WM_MOUSEWHEEL => {
            scroll((wparam.0 >> 16) as i16 <= 0);
            refresh();
        }
        WM_KEYDOWN => match VIRTUAL_KEY(wparam.0 as u16) {
            VK_ESCAPE => unsafe {
                let _ = DestroyWindow(handle);
            },
            VK_RETURN | VK_SPACE => {
                if let Some(index) = with_window(|window| window.focus).flatten() {
                    act(index);
                    key(VK_RETURN);
                }
            }
            pressed => key(pressed),
        },
        WM_DPICHANGED => {
            let dpi = wparam.0 as u16;
            with_window(|window| {
                let scale = f32::from(dpi) / 96.0;
                if let Ok(renderer) = Renderer::new(scale, SIZE) {
                    (window.renderer, window.scale) = (renderer, scale);
                }
            });
            // SAFETY: Windows passes the new place of the window with this message.
            if let Some(area) = unsafe { (lparam.0 as *const RECT).as_ref() } {
                let (width, height) = (area.right - area.left, area.bottom - area.top);
                unsafe {
                    let _ = SetWindowPos(handle, None, area.left, area.top, width, height, SWP_NOZORDER);
                }
            }
            redraw();
        }
        WM_DESTROY => {
            // Dropped after the borrow ends.
            drop(WINDOW.take());
        }
        _ => return unsafe { DefWindowProcW(handle, message, wparam, lparam) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_fits_in_the_window() {
        let row =
            Row { setting: Setting::Theme, name: "Theme".into(), labels: vec!["a", "b", "c"], chosen: 0, text: None };
        let rows: Vec<Row> = (0..12).map(|_| row.clone()).collect();
        for (page, ..) in PAGES {
            for item in items(page, &rows, 3) {
                let (left, top, right, bottom) = item.area;
                assert!(left >= 0.0 && top >= 0.0 && right <= SIZE.0 && bottom <= SIZE.1, "{item:?}");
            }
        }
        assert_eq!(items(Page::Look, &rows, 3).iter().filter(|item| item.look == Look::Row).count(), ROWS);
    }
}
