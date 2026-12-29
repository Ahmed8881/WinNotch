#![windows_subsystem = "windows"]

mod eyes;
mod notch;
mod render;
mod settings;
mod system;

use std::cell::RefCell;

use windows::{
    core::{w, Result},
    Win32::{
        Foundation::*,
        Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY},
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{
            Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
            Controls::WM_MOUSELEAVE,
            HiDpi::*,
            Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT},
            WindowsAndMessaging::*,
        },
    },
};

use eyes::Eyes;
use notch::{Notch, Phase};
use render::{Frame, Renderer};
use settings::Settings;

const WAKE: usize = 1;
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
        self.notch.update(self.inside, !self.fullscreen, now);
        if self.notch.phase() == Phase::Hidden {
            unsafe {
                let _ = KillTimer(Some(self.window), WAKE);
                let _ = ShowWindow(self.window, SW_HIDE);
            }
            self.shown = None;
            return;
        }

        let (time, date, until_minute) = system::clock();
        let mut next = now + until_minute;
        if let Some(at) = self.notch.next_wake(now) {
            next = next.min(at);
        }
        let openness = self.notch.openness(now);
        let eyes = self.settings.eyes.then(|| {
            let pose = self.eyes.update(self.pointer_from_center(openness), now);
            next = next.min(self.eyes.next_wake(now));
            pose
        });

        let frame = Frame { openness, eyes, time, date };
        if self.shown.as_ref() != Some(&frame) {
            // A failed draw is tried again on the next wake.
            let drawn = self.renderer.draw(self.window, self.center_x, self.top, &frame).is_ok();
            if drawn && self.shown.is_none() {
                unsafe {
                    let _ = ShowWindow(self.window, SW_SHOWNOACTIVATE);
                }
            }
            self.shown = drawn.then_some(frame);
        }
        unsafe {
            SetTimer(Some(self.window), WAKE, next.saturating_sub(now).max(1) as u32, None);
        }
    }

    fn pointer_from_center(&self, openness: f32) -> (f32, f32) {
        let Some(point) = system::pointer() else { return (0.0, 0.0) };
        let middle = self.top + self.renderer.size(openness).cy / 2;
        ((point.x - self.center_x) as f32 / self.scale, (point.y - middle) as f32 / self.scale)
    }

    fn pointer_entered(&mut self) {
        if self.inside {
            return;
        }
        let mut request = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.window,
            dwHoverTime: 0,
        };
        self.inside = unsafe { TrackMouseEvent(&mut request).is_ok() };
        self.wake();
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

fn warn(message: &str) {
    let message = windows::core::HSTRING::from(message);
    unsafe {
        MessageBoxW(None, &message, w!("WinNotch"), MB_OK | MB_ICONWARNING);
    }
}

extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_TIMER => with_app(App::wake),
        WM_MOUSEMOVE => with_app(App::pointer_entered),
        WM_MOUSELEAVE => with_app(App::pointer_left),
        WM_DISPLAYCHANGE | WM_DPICHANGED => with_app(App::display_changed),
        WM_TIMECHANGE => with_app(App::wake),
        WM_RBUTTONUP => show_menu(window),
        WM_DESTROY => unsafe { PostQuitMessage(0) },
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
