#![windows_subsystem = "windows"]

mod activity;
mod clipboard;
mod countdown;
mod eyes;
mod led;
mod media;
mod notch;
mod panel;
mod render;
mod settings;
mod system;

use std::{cell::RefCell, time::Duration};

use windows::{
    core::{w, Result},
    Win32::{
        Foundation::*,
        Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY},
        System::{
            DataExchange::{AddClipboardFormatListener, RemoveClipboardFormatListener},
            Diagnostics::Debug::MessageBeep,
            LibraryLoader::GetModuleHandleW,
            Threading::CreateMutexW,
        },
        UI::{
            Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
            Controls::WM_MOUSELEAVE,
            HiDpi::*,
            Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT},
            WindowsAndMessaging::*,
        },
    },
};

use activity::{Activities, Activity, Priority};
use countdown::Countdown;
use eyes::Eyes;
use media::{Media, Track};
use notch::{Notch, Phase};
use panel::{icon, Action, Tab, View};
use render::{Frame, Renderer};
use settings::Settings;

const WAKE: usize = 1;
const WM_MEDIA_CHANGED: u32 = WM_APP + 1;
const NOTICE: Duration = Duration::from_secs(2);
const ALERT: Duration = Duration::from_secs(10);
const MENU_EYES: usize = 1;
const MENU_QUIT: usize = 2;

struct App {
    window: HWND,
    renderer: Renderer,
    scale: f32,
    center_x: i32,
    top: i32,
    notch: Notch,
    eyes: Eyes,
    settings: Settings,
    activities: Activities,
    countdown: Countdown,
    media: Media,
    track: Option<Track>,
    clips: clipboard::History,
    tab: Tab,
    scroll: usize,
    pointer: (f32, f32),
    inside: bool,
    fullscreen: bool,
    shown: Option<Frame>,
    front_hook: HWINEVENTHOOK,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Does nothing if the app is already in use, which only happens for messages sent while drawing.
fn with_app(action: impl FnOnce(&mut App)) {
    APP.with(|app| {
        if let Some(app) = app.try_borrow_mut().ok().as_mut().and_then(|app| app.as_mut()) {
            action(app);
        }
    });
}

impl App {
    fn new(window: HWND) -> Result<Self> {
        let now = system::now();
        let (scale, center_x, top) = place();
        let mut app = Self {
            window,
            renderer: Renderer::new(scale)?,
            scale,
            center_x,
            top,
            notch: Notch::new(now),
            eyes: Eyes::new(now),
            settings: Settings::load(),
            activities: Activities::default(),
            countdown: Countdown::default(),
            media: Media::start(notify_media(window)),
            track: None,
            clips: clipboard::History::default(),
            tab: Tab::Home,
            scroll: 0,
            pointer: (0.0, 0.0),
            inside: false,
            fullscreen: false,
            shown: None,
            front_hook: HWINEVENTHOOK::default(),
        };
        app.front_changed();
        Ok(app)
    }

    /// Brings everything up to date, draws if it looks different, and sleeps until the next change.
    fn wake(&mut self) {
        let now = system::now();
        if self.countdown.finish(now) {
            self.show("timer-done", icon::TIMER, "Timer done", Priority::Alert, Some(ALERT));
            unsafe {
                let _ = MessageBeep(MB_ICONEXCLAMATION);
            }
        }
        self.notch.update(self.inside, !self.fullscreen, now);
        if self.notch.phase() == Phase::Hidden {
            if self.shown.take().is_some() {
                unsafe {
                    let _ = ShowWindow(self.window, SW_HIDE);
                }
            }
            // A timer still has to go off while the notch is out of sight.
            self.sleep_until(self.countdown.ends_at(), now);
            return;
        }

        if self.countdown.ends_at().is_some() {
            self.show("timer", icon::TIMER, &self.countdown.text(now), Priority::Timer, None);
        } else {
            self.activities.clear("timer");
        }
        let (time, date, until_minute) = system::clock();
        let (icon, text) = match self.activities.current(now) {
            Some(activity) => (activity.icon, activity.text.clone()),
            None => ("", time.clone()),
        };
        let openness = self.notch.openness(now);
        let mut wakes = vec![self.notch.next_wake(now), self.countdown.next_wake(now), self.activities.next_wake()];
        wakes.push(Some(now + until_minute));
        let eyes = self.settings.eyes.then(|| {
            let pose = self.eyes.update(self.pointer_from_center(openness), now);
            wakes.push(Some(self.eyes.next_wake(now)));
            pose
        });
        let items = if openness > 0.0 {
            panel::items(&View {
                tab: self.tab,
                eyes: self.settings.eyes,
                time: &time,
                date: &date,
                track: self.track.as_ref(),
                countdown: &self.countdown.text(now),
                clips: self.clips.items(),
                scroll: self.scroll,
            })
        } else {
            Vec::new()
        };
        let hover = if self.inside { panel::hit(&items, self.pointer) } else { None };

        let frame = Frame { openness, eyes, big_eyes: self.tab == Tab::Home, icon, text, items, hover };
        if self.shown.as_ref() != Some(&frame) {
            // A failed draw is tried again on the next wake.
            let drawn = self.renderer.draw(self.window, self.center_x, self.top, &frame, self.shown.as_ref()).is_ok();
            if drawn && self.shown.is_none() {
                unsafe {
                    let _ = ShowWindow(self.window, SW_SHOWNOACTIVATE);
                }
            }
            self.shown = drawn.then_some(frame);
        }
        self.sleep_until(wakes.into_iter().flatten().min(), now);
    }

    fn sleep_until(&self, at: Option<u64>, now: u64) {
        unsafe {
            match at {
                Some(at) => {
                    SetTimer(Some(self.window), WAKE, at.saturating_sub(now).max(1) as u32, None);
                }
                None => {
                    let _ = KillTimer(Some(self.window), WAKE);
                }
            }
        }
    }

    fn show(&mut self, id: &'static str, icon: &'static str, text: &str, priority: Priority, lasts: Option<Duration>) {
        let expires = lasts.map(|time| system::now() + time.as_millis() as u64);
        self.activities.show(Activity { id, icon, text: text.into(), priority, expires });
    }

    fn click(&mut self, at: (f32, f32)) {
        let action = self.shown.as_ref().and_then(|frame| {
            let ready = frame.openness == 1.0;
            panel::hit(&frame.items, at).filter(|_| ready).and_then(|index| frame.items[index].action)
        });
        let Some(action) = action else { return };
        match action {
            Action::Open(tab) => (self.tab, self.scroll) = (tab, 0),
            Action::StartTimer(minutes) => self.countdown.start(minutes, system::now()),
            Action::CancelTimer => self.countdown.cancel(),
            Action::Media(command) => self.media.send(command),
            Action::ClearClipboard => {
                self.clips.clear();
                self.scroll = 0;
            }
            Action::Copy(index) => {
                let copied =
                    self.clips.items().get(index).is_some_and(|text| clipboard::write(self.window, text).is_ok());
                if !copied {
                    self.show("copied", icon::COPY, "Clipboard is busy", Priority::Notice, Some(NOTICE));
                }
            }
        }
        self.wake();
    }

    fn wheel(&mut self, up: bool) {
        let last = self.clips.items().len().saturating_sub(panel::ROWS);
        self.scroll = if up { self.scroll.saturating_sub(1) } else { (self.scroll + 1).min(last) };
        self.wake();
    }

    fn clipboard_changed(&mut self) {
        if let Some(text) = clipboard::read(self.window) {
            self.clips.add(text);
            self.scroll = 0;
            self.show("copied", icon::COPY, "Copied", Priority::Notice, Some(NOTICE));
            self.wake();
        }
    }

    fn media_changed(&mut self) {
        let Some(track) = self.media.latest() else { return };
        self.track = track;
        match self.track.as_ref().filter(|track| track.playing).map(|track| track.title.clone()) {
            Some(title) => self.show("media", icon::MEDIA, &title, Priority::Media, None),
            None => self.activities.clear("media"),
        }
        self.wake();
    }

    fn pointer_from_center(&self, openness: f32) -> (f32, f32) {
        let Some(point) = system::pointer() else { return (0.0, 0.0) };
        let middle = self.top + self.renderer.size(openness).cy / 2;
        ((point.x - self.center_x) as f32 / self.scale, (point.y - middle) as f32 / self.scale)
    }

    fn pointer_moved(&mut self, at: (f32, f32)) {
        self.pointer = at;
        if !self.inside {
            let mut request = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.window,
                dwHoverTime: 0,
            };
            self.inside = unsafe { TrackMouseEvent(&mut request).is_ok() };
            self.wake();
        } else if self.shown.as_ref().is_some_and(|frame| panel::hit(&frame.items, at) != frame.hover) {
            self.wake();
        }
    }

    fn point(&self, lparam: LPARAM) -> (f32, f32) {
        let (x, y) = (lparam.0 as i16, (lparam.0 >> 16) as i16);
        (f32::from(x) / self.scale, f32::from(y) / self.scale)
    }

    fn pointer_left(&mut self) {
        self.inside = false;
        self.wake();
    }

    fn front_changed(&mut self) {
        self.fullscreen = system::fullscreen_app_over(self.window);
        // Follow only the front app's own thread, so other apps moving about do not wake us.
        unsafe {
            if !self.front_hook.is_invalid() {
                let _ = UnhookWinEvent(self.front_hook);
            }
            let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
            self.front_hook = if thread == 0 {
                HWINEVENTHOOK::default()
            } else {
                SetWinEventHook(
                    EVENT_OBJECT_LOCATIONCHANGE,
                    EVENT_OBJECT_LOCATIONCHANGE,
                    None,
                    Some(on_window_event),
                    0,
                    thread,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                )
            };
        }
        self.wake();
    }

    fn front_moved(&mut self) {
        let fullscreen = system::fullscreen_app_over(self.window);
        if fullscreen != self.fullscreen {
            self.fullscreen = fullscreen;
            self.wake();
        }
    }

    fn display_changed(&mut self) {
        let (scale, center_x, top) = place();
        if scale != self.scale {
            if let Ok(renderer) = Renderer::new(scale) {
                self.renderer = renderer;
                self.scale = scale;
            }
        }
        (self.center_x, self.top) = (center_x, top);
        self.shown = None;
        self.wake();
    }

    fn toggle_eyes(&mut self) {
        self.settings.eyes = !self.settings.eyes;
        self.eyes = Eyes::new(system::now());
        if let Err(error) = self.settings.save() {
            warn(&format!("The change works now but could not be saved: {error}"));
        }
        self.wake();
    }
}

/// Scale, middle and top edge of the main display.
fn place() -> (f32, i32, i32) {
    unsafe {
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dpi, mut dpi_y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        (dpi as f32 / 96.0, (info.rcMonitor.left + info.rcMonitor.right) / 2, info.rcMonitor.top)
    }
}

/// Runs its own message loop, so the app must not be borrowed here.
fn show_menu(window: HWND) {
    let mut eyes = false;
    with_app(|app| eyes = app.settings.eyes);
    let choice = unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let checked = if eyes { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING | checked, MENU_EYES, w!("Robotic eyes"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT, w!("Quit WinNotch"));
        let point = system::pointer().unwrap_or_default();
        // Without this the menu stays open when the user clicks elsewhere.
        let _ = SetForegroundWindow(window);
        let choice = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY, point.x, point.y, None, window, None);
        let _ = DestroyMenu(menu);
        choice.0 as usize
    };
    match choice {
        MENU_EYES => with_app(App::toggle_eyes),
        MENU_QUIT => unsafe {
            let _ = DestroyWindow(window);
        },
        _ => {}
    }
}

/// Wakes the window from the media thread.
fn notify_media(window: HWND) -> impl Fn() + Send + 'static {
    let window = window.0 as usize;
    move || unsafe {
        let _ = PostMessageW(Some(HWND(window as *mut _)), WM_MEDIA_CHANGED, WPARAM(0), LPARAM(0));
    }
}

fn warn(message: &str) {
    let message = windows::core::HSTRING::from(message);
    unsafe {
        MessageBoxW(None, &message, w!("WinNotch"), MB_OK | MB_ICONWARNING);
    }
}

extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_TIMER => with_app(App::wake),
        WM_MOUSEMOVE => with_app(|app| app.pointer_moved(app.point(lparam))),
        WM_LBUTTONUP => with_app(|app| app.click(app.point(lparam))),
        WM_MOUSEWHEEL => with_app(|app| app.wheel((wparam.0 >> 16) as i16 > 0)),
        WM_CLIPBOARDUPDATE => with_app(App::clipboard_changed),
        WM_MEDIA_CHANGED => with_app(App::media_changed),
        WM_MOUSELEAVE => with_app(App::pointer_left),
        WM_DISPLAYCHANGE | WM_DPICHANGED => with_app(App::display_changed),
        WM_TIMECHANGE => with_app(App::wake),
        WM_RBUTTONUP => show_menu(window),
        WM_DESTROY => unsafe {
            let _ = RemoveClipboardFormatListener(window);
            PostQuitMessage(0);
        },
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

extern "system" fn on_window_event(_: HWINEVENTHOOK, event: u32, window: HWND, object: i32, _: i32, _: u32, _: u32) {
    let moved = event == EVENT_OBJECT_LOCATIONCHANGE;
    unsafe {
        // Carets and controls also report moves; only the front window itself matters.
        if moved && (object != OBJID_WINDOW.0 || window != GetForegroundWindow()) {
            return;
        }
    }
    with_app(|app| if moved { app.front_moved() } else { app.front_changed() });
}

fn run() -> Result<()> {
    unsafe {
        let _single = CreateMutexW(None, true, w!("WinNotch.SingleInstance"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("WinNotch"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let window = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.lpszClassName,
            w!("WinNotch"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )?;
        let app = App::new(window)?;
        APP.with(|slot| *slot.borrow_mut() = Some(app));
        AddClipboardFormatListener(window)?;
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_window_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        APP.with(|slot| slot.borrow_mut().take());
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        warn(&format!("WinNotch could not start: {}", error.message()));
    }
}
