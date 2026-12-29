//! The settings window: an ordinary window, drawn like the notch. Its memory is freed when it closes.

use std::cell::RefCell;

use windows::{
    core::{w, Result, BOOL, HSTRING},
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::{MARGINS, WM_MOUSELEAVE},
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::*,
            WindowsAndMessaging::*,
        },
    },
};

use crate::{
    editor::{Editor, Step},
    lang::tr,
    panel::{self, button, Action, Item, Look, Row},
    render::Renderer,
    settings::{about, Accent, Choice, EyeStyle, Kind, Page, Setting, Settings, Shape, Theme, Visibility},
    system, tray, with_app,
};

/// At most. On small screens it is lower.
const SIZE: (f32, f32) = (950.0, 700.0);
const LOWEST: f32 = 510.0;
/// Room above it for the notch.
const ABOVE: f32 = 44.0;
const SIDE: f32 = 248.0;
const LEFT: f32 = SIDE + 48.0;
const RIGHT: f32 = SIZE.0 - 44.0;
/// Where the controls start.
const CONTROL: f32 = LEFT + 312.0;
/// With a system menu, Windows would draw its own buttons behind ours.
const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_CAPTION.0 | WS_MINIMIZEBOX.0);
const SLIDE: usize = 1;
const SITE: &str = "https://ahmed8881.github.io/WinNotch/";
const SOURCE: &str = "https://github.com/Ahmed8881/WinNotch";
const HELP: &str = "https://github.com/Ahmed8881/WinNotch/issues/new/choose";
/// Page, glyph, name, and what is on it.
const PAGES: [(Page, &str, &str, &str); 9] = [
    (Page::General, "\u{E713}", "General", "Start, shortcut, time and language"),
    (Page::Notch, "\u{E737}", "Notch", "Shape, size and behaviour"),
    (Page::Look, "\u{E790}", "Appearance", "Themes, colours and light"),
    (Page::Companion, "\u{E76E}", "Eyes and pet", "Who lives on the notch"),
    (Page::Tools, "\u{E71D}", "Tools", "What is on the tools page"),
    (Page::Alerts, "\u{EA8F}", "Alerts", "What may take over the notch for a moment"),
    (Page::Privacy, "\u{E72E}", "Privacy", "What WinNotch keeps, and for how long"),
    (Page::Backup, "\u{E8F7}", "Backup", "Your settings and notes, safe in Documents"),
    (Page::About, "\u{E946}", "About", "Free and open source"),
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Typing {
    Nothing,
    Search,
    Name,
}

struct Window {
    handle: HWND,
    renderer: Renderer,
    scale: f32,
    height: f32,
    /// Windows blurs what is behind.
    glass: bool,
    page: Page,
    /// How far the page is scrolled, where it is going, and how long it is.
    scroll: f32,
    target: f32,
    length: f32,
    settings: Settings,
    rows: Vec<Row>,
    query: Editor,
    name: Editor,
    typing: Typing,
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
        let handle = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class.lpszClassName,
            w!("WinNotch"),
            STYLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            200,
            200,
            None,
            None,
            Some(instance),
            None,
        )?;
        let scale = GetDpiForWindow(handle) as f32 / 96.0;
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(handle, MONITOR_DEFAULTTONEAREST), &mut info);
        let work = info.rcWork;
        let height = ((work.bottom - work.top) as f32 / scale - 2.0 * ABOVE).clamp(LOWEST, SIZE.1).floor();
        // The whole window is ours to draw, and Windows still gives it a shadow and round corners.
        let _ = DwmExtendFrameIntoClientArea(
            handle,
            &MARGINS { cyTopHeight: -1, cxLeftWidth: -1, cxRightWidth: -1, cyBottomHeight: -1 },
        );
        // Windows 11 has this; on Windows 10 the window stays solid.
        let backdrop = DWMSBT_TRANSIENTWINDOW;
        let glass = DwmSetWindowAttribute(handle, DWMWA_SYSTEMBACKDROP_TYPE, (&raw const backdrop).cast(), 4).is_ok();
        let window = Window {
            handle,
            renderer: Renderer::new(scale, (SIZE.0, height))?,
            scale,
            height,
            glass,
            page: Page::General,
            scroll: 0.0,
            target: 0.0,
            length: 0.0,
            settings: Settings::default(),
            rows: Vec::new(),
            query: Editor::default(),
            name: Editor::default(),
            typing: Typing::Nothing,
            items: Vec::new(),
            pointer: None,
            focus: None,
        };
        WINDOW.set(Some(window));
        refresh();
        let (width, height) = ((SIZE.0 * scale) as i32, (height * scale) as i32);
        let (x, y) = ((work.left + work.right - width) / 2, (work.top + work.bottom - height) / 2);
        let _ = SetWindowPos(handle, None, x, y, width, height, SWP_NOZORDER | SWP_FRAMECHANGED);
        let _ = ShowWindow(handle, SW_SHOW);
        let _ = SetForegroundWindow(handle);
    }
    Ok(())
}

/// Reads the settings again and draws.
pub fn refresh() {
    let Some((handle, page, query)) =
        with_window(|window| (window.handle, window.page, window.query.text().trim().to_lowercase()))
    else {
        return;
    };
    let mut read = None;
    with_app(|app| {
        let rows = if query.is_empty() {
            app.rows(page)
        } else {
            let all = PAGES.into_iter().flat_map(|(page, ..)| app.rows(page));
            let matches = |row: &Row| {
                row.name.to_lowercase().contains(&query) || about(row.setting).to_lowercase().contains(&query)
            };
            all.filter(matches).collect()
        };
        read = Some((rows, app.settings.clone()));
    });
    let Some((rows, settings)) = read else { return };
    let light = settings.is_light();
    with_window(|window| {
        if window.typing != Typing::Name {
            window.name = Editor::new(&settings.name, false);
        }
        (window.rows, window.settings) = (rows, settings);
        lay_out(window);
    });
    let dark = BOOL::from(!light);
    unsafe {
        // Older versions of Windows 10 do not know this one.
        let _ = DwmSetWindowAttribute(handle, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4);
        let _ = InvalidateRect(Some(handle), None, false);
    }
}

fn lay_out(window: &mut Window) {
    let measure = Measure {
        note: &|text, width| window.renderer.note_height(text, width),
        width: &|text| window.renderer.text_width(text),
    };
    let (items, length) = items(window, &measure);
    window.items = items;
    window.length = length;
    let last = (length - window.height).max(0.0);
    if window.scroll > last || window.target > last {
        (window.scroll, window.target) = (window.scroll.min(last), window.target.min(last));
        let (items, _) = self::items(
            window,
            &Measure {
                note: &|text, width| window.renderer.note_height(text, width),
                width: &|text| window.renderer.text_width(text),
            },
        );
        window.items = items;
    }
}

struct Measure<'a> {
    note: &'a dyn Fn(&str, f32) -> f32,
    width: &'a dyn Fn(&str) -> f32,
}

fn plain(area: panel::Area, look: Look, text: &str) -> Item {
    Item { area, look, text: text.into(), action: None }
}

/// What explains a setting, unless that would mix two languages.
fn note(setting: Setting) -> &'static str {
    let text = about(setting);
    if tr("Settings") == "Settings" {
        text
    } else {
        ""
    }
}

/// The name of the group that starts with this setting.
fn group(setting: Setting) -> Option<&'static str> {
    Some(match setting {
        Setting::Rest => "At rest",
        Setting::Hover => "Opening",
        Setting::Fullscreen => "Behaviour",
        Setting::Greetings => "Greetings",
        Setting::Water => "Reminders",
        _ => return None,
    })
}

/// A picture for each value of the settings that are easier to choose by looking.
fn picture(setting: Setting, index: usize) -> Option<Look> {
    Some(match setting {
        Setting::Visibility => Look::Shown(Visibility::ALL.get(index)?.0),
        Setting::Shape => Look::Outline(Shape::ALL.get(index)?.0),
        Setting::Theme => Look::Paint(Theme::ALL.get(index)?.0),
        Setting::Accent => Look::Swatch(Accent::ALL.get(index)?.0),
        Setting::EyeStyle => Look::Eyes(EyeStyle::ALL.get(index)?.0),
        Setting::Kind => Look::Portrait(Kind::ALL.get(index)?.0),
        _ => return None,
    })
}

/// Everything in the window, and how long the page is.
fn items(window: &Window, measure: &Measure) -> (Vec<Item>, f32) {
    let mut items = Vec::new();
    let searching = !window.query.text().trim().is_empty();
    let mut y = 40.0 - window.scroll;
    let mut put = |item: Item| items.push(item);
    let (.., title, subtitle) = PAGES[PAGES.iter().position(|(page, ..)| *page == window.page).unwrap_or(0)];
    let title = if searching { tr("Search") } else { tr(title) };
    put(plain((LEFT, y, RIGHT, y + 40.0), Look::Big, title));
    y += 42.0;
    if !searching && tr("Settings") == "Settings" {
        put(plain((LEFT, y, RIGHT, y + 20.0), Look::Note, subtitle));
        y += 20.0;
    }
    y += 24.0;

    if window.page == Page::About && !searching {
        let version = format!("WinNotch {}", env!("CARGO_PKG_VERSION"));
        put(plain((LEFT, y, RIGHT, y + 22.0), Look::Label, &version));
        y += 28.0;
        for text in [
            "Made in the open, under the MIT licence. There is no account, no trial and no tracking.",
            "It goes online only for the tools that need it: weather (open-meteo.com), currencies \
             (exchangerate-api.com), lyrics (lrclib.net), and Plausible or Stripe if you connect them.",
        ] {
            let height = (measure.note)(text, 480.0);
            put(plain((LEFT, y, LEFT + 480.0, y + height), Look::Note, text));
            y += height + 10.0;
        }
        y += 10.0;
        for (index, (name, link)) in
            [("Website", SITE), ("Source code", SOURCE), ("Report a problem", HELP)].into_iter().enumerate()
        {
            let left = LEFT + index as f32 * 156.0;
            put(button((left, y, left + 146.0, y + 38.0), Look::Button, tr(name), Action::Visit(link)));
        }
        y += 60.0;
    }

    if window.page == Page::Notch && !searching {
        put(plain((LEFT, y, RIGHT, y + 112.0), Look::Stage, ""));
        y += 140.0;
    }
    if window.rows.is_empty() && searching {
        put(plain((LEFT, y, RIGHT, y + 20.0), Look::Note, tr("Nothing found")));
    }
    for row in window.rows.iter().filter(|_| window.page != Page::About || searching) {
        if let Some(name) = group(row.setting).filter(|_| !searching && tr("Settings") == "Settings") {
            put(plain((LEFT, y, RIGHT, y + 18.0), Look::Section, name));
            y += 32.0;
        }
        let note = note(row.setting);
        if picture(row.setting, 0).is_some() {
            y = pictures(row, note, y, &mut put, measure);
            continue;
        }
        let wide = CONTROL - LEFT - 32.0;
        let notes = if note.is_empty() { 0.0 } else { (measure.note)(note, wide) + 3.0 };
        let height = (22.0 + notes).max(38.0);
        let top = y + (height - 22.0 - notes) / 2.0;
        put(plain((LEFT, top, CONTROL - 12.0, top + 22.0), Look::Label, &row.name));
        if !note.is_empty() {
            put(plain((LEFT, top + 25.0, LEFT + wide, top + 22.0 + notes), Look::Note, note));
        }
        control(row, window, y + height / 2.0, &mut put, measure);
        y += height + 28.0;
    }
    let length = y + window.scroll + 16.0;
    side(window, &mut put);
    (items, length)
}

fn pictures(row: &Row, note: &str, mut y: f32, put: &mut impl FnMut(Item), measure: &Measure) -> f32 {
    put(plain((LEFT, y, RIGHT, y + 22.0), Look::Label, &row.name));
    y += 25.0;
    if !note.is_empty() {
        let height = (measure.note)(note, RIGHT - LEFT);
        put(plain((LEFT, y, RIGHT, y + height), Look::Note, note));
        y += height + 4.0;
    }
    y += 10.0;
    let (columns, high) = match row.setting {
        Setting::Accent => (6, 64.0),
        Setting::Theme => (5, 92.0),
        Setting::Kind | Setting::EyeStyle => (4, 104.0),
        _ => (3, 96.0),
    };
    const GAP: f32 = 12.0;
    let wide = (RIGHT - LEFT - GAP * (columns - 1) as f32) / columns as f32;
    for (index, label) in row.labels.iter().enumerate() {
        let (left, top) = (LEFT + (index % columns) as f32 * (wide + GAP), y + (index / columns) as f32 * (high + GAP));
        let (right, bottom) = (left + wide, top + high);
        let mut card = button(
            (left, top, right, bottom),
            Look::Option(index == row.chosen),
            "",
            Action::Choose(row.setting, index),
        );
        // For screen readers.
        card.text = tr(label).into();
        put(card);
        let middle = (left + right) / 2.0;
        let area = match row.setting {
            Setting::Accent => (middle - 13.0, top + 10.0, middle + 13.0, top + 36.0),
            Setting::Theme => (left + 8.0, top + 8.0, right - 8.0, bottom - 30.0),
            Setting::Kind => (middle - 40.0, top + 9.0, middle + 40.0, bottom - 29.0),
            Setting::EyeStyle => (middle - 42.0, top + 18.0, middle + 42.0, bottom - 38.0),
            _ => (left + 22.0, top + 22.0, right - 22.0, bottom - 34.0),
        };
        put(plain(area, picture(row.setting, index).unwrap_or(Look::Muted), ""));
        put(plain((left + 6.0, bottom - 27.0, right - 6.0, bottom - 5.0), Look::Caption, tr(label)));
    }
    y + row.labels.len().div_ceil(columns) as f32 * (high + GAP) + 22.0
}

fn control(row: &Row, window: &Window, middle: f32, put: &mut impl FnMut(Item), measure: &Measure) {
    if row.is_switch() {
        let area = (CONTROL, middle - 12.0, CONTROL + 44.0, middle + 12.0);
        return put(button(area, Look::Toggle(row.chosen == 1), &row.name, Action::Change(row.setting)));
    }
    let (top, bottom) = (middle - 18.0, middle + 18.0);
    if row.setting == Setting::Name {
        let caret = (window.typing == Typing::Name).then(|| window.name.caret());
        let text = window.name.text();
        let look = Look::Field { lines: false, caret };
        return put(button((CONTROL, top, CONTROL + 220.0, bottom), look, text, Action::Type));
    }
    if row.labels.is_empty() {
        let text = row.text.as_deref().unwrap_or(&row.name);
        let wide = ((measure.width)(text) + 36.0).clamp(96.0, RIGHT - CONTROL);
        return put(button((CONTROL, top, CONTROL + wide, bottom), Look::Button, text, Action::Change(row.setting)));
    }
    let widths: Vec<f32> = row.labels.iter().map(|label| (measure.width)(tr(label)) + 28.0).collect();
    let all = widths.iter().sum::<f32>() + 8.0;
    if row.labels.len() > 4 || all > RIGHT - CONTROL {
        let area = (CONTROL, top, CONTROL + 220.0, bottom);
        return put(button(area, Look::Drop, &row.value(), Action::Change(row.setting)));
    }
    put(plain((CONTROL, top - 1.0, CONTROL + all, bottom + 1.0), Look::Groove, ""));
    let mut left = CONTROL + 4.0;
    for (index, (label, wide)) in row.labels.iter().zip(widths).enumerate() {
        let area = (left, top + 3.0, left + wide, bottom - 3.0);
        put(button(area, Look::Segment(index == row.chosen), tr(label), Action::Choose(row.setting, index)));
        left += wide;
    }
}

/// The list of pages, and the buttons of the window.
fn side(window: &Window, put: &mut impl FnMut(Item)) {
    put(plain((0.0, 0.0, SIDE, window.height), Look::Pane, ""));
    put(plain((18.0, 21.0, 68.0, 43.0), Look::Eyes(EyeStyle::Robot), ""));
    put(plain((78.0, 14.0, SIDE - 10.0, 34.0), Look::Label, "WinNotch"));
    put(plain((78.0, 33.0, SIDE - 10.0, 52.0), Look::Note, "Free"));
    let searching = window.typing == Typing::Search;
    let (left, right) = (16.0, SIDE - 16.0);
    let field = (left, 66.0, right, 102.0);
    if window.query.text().is_empty() {
        put(button(field, Look::Hint { lines: false, caret: searching }, tr("Search"), Action::Find));
        put(plain((right - 50.0, 73.0, right - 4.0, 93.0), Look::Note, "Ctrl K"));
    } else {
        let caret = searching.then(|| window.query.caret());
        put(button(field, Look::Field { lines: false, caret }, window.query.text(), Action::Find));
    }
    let mut top = 118.0;
    for (index, (page, icon, name, _)) in PAGES.into_iter().enumerate() {
        // Groups of pages.
        if matches!(page, Page::Alerts | Page::Backup) {
            put(plain((left + 8.0, top + 5.5, right - 8.0, top + 6.5), Look::Divider, ""));
            top += 12.0;
        }
        let chosen = page == window.page && window.query.text().is_empty();
        let look = if chosen { Look::Chosen } else { Look::Plain };
        put(button((left, top, right, top + 38.0), look, tr(name), Action::Page(page)));
        put(plain((left + 7.0, top + 7.0, left + 31.0, top + 31.0), Look::Badge(index), icon));
        top += 40.0;
    }
    if top + 60.0 < window.height {
        let y = window.height - 32.0;
        let version = concat!("v", env!("CARGO_PKG_VERSION"));
        put(button((left, y - 8.0, left + 104.0, y + 20.0), Look::Link, tr("Source code"), Action::Visit(SOURCE)));
        put(plain((right - 60.0, y - 3.0, right, y + 17.0), Look::Small, version));
    }
    let right = SIZE.0;
    put(button((right - 92.0, 0.0, right - 46.0, 32.0), Look::Corner, "\u{E921}", Action::Minimize));
    put(button((right - 46.0, 0.0, right, 32.0), Look::Corner, "\u{E8BB}", Action::Close));
}

fn act(index: usize) {
    let Some(Some((handle, item, scale))) =
        with_window(|window| Some((window.handle, window.items.get(index)?.clone(), window.scale)))
    else {
        return;
    };
    with_window(|window| window.typing = Typing::Nothing);
    match item.action {
        Some(Action::Page(page)) => {
            with_window(|window| {
                window.page = page;
                (window.scroll, window.target) = (0.0, 0.0);
                window.query.clear();
            });
        }
        Some(Action::Find) => {
            with_window(|window| window.typing = Typing::Search);
        }
        Some(Action::Type) => {
            with_window(|window| window.typing = Typing::Name);
        }
        Some(Action::Visit(link)) => system::open(link),
        Some(Action::Choose(setting, index)) => choose(setting, index),
        Some(Action::Change(setting)) => change(handle, setting, item.area, scale),
        Some(Action::Minimize) => unsafe {
            let _ = ShowWindow(handle, SW_MINIMIZE);
        },
        Some(Action::Close) => unsafe {
            let _ = DestroyWindow(handle);
        },
        _ => {}
    }
    refresh();
}

fn choose(setting: Setting, index: usize) {
    with_app(|app| {
        app.choose(setting, index);
        app.wake();
    });
}

/// Switches change at once; the others offer a list.
fn change(handle: HWND, setting: Setting, area: panel::Area, scale: f32) {
    let mut found = None;
    with_app(|app| found = app.row(setting));
    let Some(row) = found else { return };
    let chosen = if row.labels.len() <= 2 {
        Some(row.next())
    } else {
        let mut corner = POINT { x: (area.0 * scale) as i32, y: (area.3 * scale) as i32 };
        unsafe {
            let _ = ClientToScreen(handle, &mut corner);
            let Ok(menu) = CreatePopupMenu() else { return };
            for (index, label) in row.labels.iter().enumerate() {
                let checked = if index == row.chosen { MF_CHECKED } else { MF_UNCHECKED };
                let _ = AppendMenuW(menu, MF_STRING | checked, index + 1, &HSTRING::from(tr(label)));
            }
            let choice = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY, corner.x, corner.y, None, handle, None);
            let _ = DestroyMenu(menu);
            (choice.0 as usize).checked_sub(1)
        }
    };
    if let Some(chosen) = chosen {
        choose(setting, chosen);
    }
}

/// Moves the page, smoothly.
fn scroll(by: f32) {
    with_window(|window| {
        window.target = (window.target + by).clamp(0.0, (window.length - window.height).max(0.0));
        unsafe { SetTimer(Some(window.handle), SLIDE, 15, None) };
    });
}

fn slide() {
    with_window(|window| {
        let left = window.target - window.scroll;
        window.scroll = if left.abs() < 0.7 { window.target } else { window.scroll + left * 0.28 };
        if window.scroll == window.target {
            let _ = unsafe { KillTimer(Some(window.handle), SLIDE) };
        }
        lay_out(window);
        let _ = unsafe { InvalidateRect(Some(window.handle), None, false) };
    });
}

/// What is typed goes into the field with the caret.
fn edit(action: impl FnOnce(&mut Editor)) {
    let name = with_window(|window| match window.typing {
        Typing::Nothing => None,
        Typing::Search => {
            action(&mut window.query);
            (window.scroll, window.target) = (0.0, 0.0);
            None
        }
        Typing::Name => {
            action(&mut window.name);
            Some(window.name.text().to_owned())
        }
    });
    if let Some(Some(name)) = name {
        with_app(|app| app.call_me(&name));
    }
    refresh();
}

fn key(key: VIRTUAL_KEY) {
    let back = unsafe { GetKeyState(VK_SHIFT.0.into()) } < 0;
    let handle = with_window(|window| {
        window.typing = Typing::Nothing;
        window.focus = panel::next_item(&window.items, window.focus, key, back).or(window.focus);
        let item = window.focus.and_then(|index| window.items.get(index));
        // Screen readers say the title of the window in front when it changes.
        let title = match item {
            Some(item) => match item.look {
                Look::Toggle(on) => format!("{}: {}", item.text, tr(if on { "On" } else { "Off" })),
                _ if item.action == Some(Action::Close) => "Close".into(),
                _ if item.action == Some(Action::Minimize) => "Minimize".into(),
                _ => item.text.clone(),
            },
            None => "WinNotch".into(),
        };
        // Bring it into view.
        if let Some(item) = item.filter(|item| item.area.0 >= LEFT && item.area.1 > 34.0 - window.scroll) {
            let (above, below) = (item.area.1 - 48.0, item.area.3 + 24.0 - window.height);
            let by = if above < 0.0 { above } else { below.max(0.0) };
            window.target = (window.scroll + by).clamp(0.0, (window.length - window.height).max(0.0));
            unsafe { SetTimer(Some(window.handle), SLIDE, 15, None) };
        }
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
                let (renderer, settings) = (&window.renderer, &window.settings);
                let _ = renderer.paint(screen, settings, window.glass, &window.items, hover, window.focus);
            });
            let _ = EndPaint(handle, &paint);
        },
        WM_ERASEBKGND => return LRESULT(1),
        // No frame of its own: the window draws up to its edges.
        WM_NCCALCSIZE if wparam.0 != 0 => {}
        WM_NCHITTEST => {
            let mut at = POINT { x: i32::from(lparam.0 as i16), y: i32::from((lparam.0 >> 16) as i16) };
            let _ = unsafe { ScreenToClient(handle, &mut at) };
            // The top moves the window, except for its buttons.
            let moves = with_window(|window| {
                let at = (at.x as f32 / window.scale, at.y as f32 / window.scale);
                at.1 < if at.0 < SIDE { 60.0 } else { 36.0 } && panel::hit(&window.items, at).is_none()
            });
            return LRESULT(if moves == Some(true) { HTCAPTION } else { HTCLIENT } as isize);
        }
        WM_TIMER => slide(),
        WM_CHAR if wparam.0 >= 32 && wparam.0 != 127 => edit(|editor| editor.typed(wparam.0 as u16)),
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
            scroll(-f32::from((wparam.0 >> 16) as i16) * 0.75);
        }
        WM_KEYDOWN => match VIRTUAL_KEY(wparam.0 as u16) {
            VK_K if unsafe { GetKeyState(VK_CONTROL.0.into()) } < 0 => {
                with_window(|window| (window.typing, window.focus) = (Typing::Search, None));
                refresh();
            }
            pressed if with_window(|window| window.typing != Typing::Nothing) == Some(true) => match pressed {
                VK_BACK => edit(Editor::backspace),
                VK_DELETE => edit(Editor::delete),
                VK_LEFT => edit(|editor| editor.step(Step::Left)),
                VK_RIGHT => edit(|editor| editor.step(Step::Right)),
                VK_HOME => edit(|editor| editor.step(Step::Home)),
                VK_END => edit(|editor| editor.step(Step::End)),
                VK_ESCAPE | VK_RETURN => {
                    with_window(|window| {
                        if window.typing == Typing::Search && pressed == VK_ESCAPE {
                            window.query.clear();
                        }
                        window.typing = Typing::Nothing;
                    });
                    refresh();
                }
                VK_TAB => key(VK_TAB),
                _ => {}
            },
            VK_ESCAPE => unsafe {
                let _ = DestroyWindow(handle);
            },
            VK_NEXT => scroll(320.0),
            VK_PRIOR => scroll(-320.0),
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
                if let Ok(renderer) = Renderer::new(scale, (SIZE.0, window.height)) {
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
    fn controls_stay_on_their_side_and_apart() {
        let row = |setting, labels: &[&'static str]| Row {
            setting,
            name: "Name".into(),
            labels: labels.to_vec(),
            chosen: 0,
            text: None,
        };
        let labels = |labels: Vec<&'static str>| labels;
        let rows = vec![
            row(Setting::Outline, &["Off", "On"]),
            row(Setting::Rest, &["Corners", "Center"]),
            row(Setting::Language, &["a", "b", "c", "d", "e", "f"]),
            row(Setting::Theme, &labels(Theme::ALL.iter().map(|(.., label)| *label).collect())),
            row(Setting::Kind, &labels(Kind::ALL.iter().map(|(.., label)| *label).collect())),
            row(Setting::Name, &[]),
            row(Setting::Hello, &[]),
        ];
        let window = Window {
            handle: HWND::default(),
            renderer: Renderer::new(1.0, (SIZE.0, LOWEST)).unwrap(),
            scale: 1.0,
            height: LOWEST,
            glass: false,
            page: Page::Notch,
            scroll: 0.0,
            target: 0.0,
            length: 0.0,
            settings: Settings::default(),
            rows,
            query: Editor::default(),
            name: Editor::default(),
            typing: Typing::Nothing,
            items: Vec::new(),
            pointer: None,
            focus: None,
        };
        let measure = Measure { note: &|_, _| 36.0, width: &|text| text.len() as f32 * 7.0 };
        let (items, length) = items(&window, &measure);
        let buttons: Vec<_> = items.iter().filter(|item| item.action.is_some()).collect();
        assert!(buttons.len() > 30 && length > LOWEST);
        for (index, one) in buttons.iter().enumerate() {
            let (left, top, right, bottom) = one.area;
            assert!(left >= 0.0 && right <= SIZE.0 && top >= 0.0 && (right <= SIDE || left >= LEFT), "{one:?}");
            for other in &buttons[index + 1..] {
                let (l, t, r, b) = other.area;
                assert!(right <= l || r <= left || bottom <= t || b <= top, "{one:?} {other:?}");
            }
        }
        // The side fits on the smallest window.
        assert!(buttons.iter().filter(|item| item.area.2 <= SIDE).all(|item| item.area.3 <= LOWEST));
    }

    #[test]
    fn every_setting_that_needs_it_is_explained() {
        for (setting, name, ..) in crate::settings::FIELDS {
            let text = about(*setting);
            assert!(text.is_empty() || text.ends_with('.'), "{name}");
        }
    }
}
