#![windows_subsystem = "windows"]

mod activity;
mod autostart;
mod backup;
mod battery;
mod business;
mod calendar;
mod clipboard;
mod clocks;
mod convert;
mod countdown;
mod dates;
mod editor;
mod eyes;
mod glass;
mod lang;
mod led;
mod levels;
mod links;
mod lyrics;
mod media;
mod monitor;
mod net;
mod notch;
mod notes;
mod panel;
mod pet;
mod render;
mod screentime;
mod secret;
mod settings;
mod setup;
mod shelf;
mod signals;
mod sounds;
mod store;
mod system;
mod timers;
mod transfer;
mod tray;
mod units;
mod usage;
mod visibility;
mod weather;
mod window;

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    sync::mpsc::{channel, Receiver, Sender},
    time::Duration,
};

use windows::{
    core::{w, Result},
    Win32::{
        Foundation::*,
        Graphics::Gdi::{
            EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, HDC, HMONITOR, MONITORINFO,
            MONITOR_DEFAULTTOPRIMARY,
        },
        System::{
            DataExchange::{AddClipboardFormatListener, RemoveClipboardFormatListener},
            Diagnostics::Debug::MessageBeep,
            LibraryLoader::GetModuleHandleW,
            Ole::OleInitialize,
            Power::{RegisterPowerSettingNotification, POWERBROADCAST_SETTING},
            SystemServices::*,
            Threading::{CreateMutexW, GetCurrentProcess, TerminateProcess, WaitForSingleObject},
        },
        UI::{
            Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
            Controls::WM_MOUSELEAVE,
            HiDpi::*,
            Input::KeyboardAndMouse::{
                GetKeyState, RegisterHotKey, TrackMouseEvent, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
                MOD_SHIFT, MOD_WIN, TME_LEAVE, TRACKMOUSEEVENT, VIRTUAL_KEY, VK_DELETE, VK_DOWN, VK_END, VK_HOME,
                VK_LEFT, VK_RIGHT, VK_SHIFT, VK_TAB, VK_UP,
            },
            Shell::{DragAcceptFiles, HDROP},
            WindowsAndMessaging::*,
        },
    },
};

use activity::{Activities, Activity, Priority};
use battery::{Battery, Change};
use business::{Account, Service};
use calendar::Calendar;
use clocks::Clocks;
use convert::Converter;
use countdown::Countdown;
use editor::{Editor, Step};
use eyes::Eyes;
use links::Links;
use lyrics::Lyrics;
use media::{Media, Track};
use monitor::Monitor;
use net::{Net, Topic};
use notch::{Notch, Phase};
use notes::Notes;
use panel::{icon, Action, Row, Tab, View};
use pet::Mood;
use render::{Frame, Glow, Renderer};
use screentime::ScreenTime;
use settings::{
    Alert, AppRule, Choice, Display, Edge, Face, Forget, Keys, Motion, Page, Pick, Setting, Settings, Shape, FIELDS,
};
use shelf::Shelf;
use signals::Signal;
use sounds::Sounds;
use timers::{Glasses, Reminder, Stopwatch};
use transfer::Transfer;
use units::Units;
use usage::{Summary, Usage};
use visibility::{presence, Front, Presence};
use weather::Weather;

const WAKE: usize = 1;
const WM_MEDIA_CHANGED: u32 = WM_APP + 1;
const WM_TRAY: u32 = WM_APP + 2;
const WM_SIGNAL: u32 = WM_APP + 3;
const WM_NET: u32 = WM_APP + 4;
const WM_WORK: u32 = WM_APP + 5;
const WM_SETTINGS: u32 = WM_APP + 6;
const HOTKEY: i32 = 1;
const NOTICE: Duration = Duration::from_secs(2);
const DEVICE: Duration = Duration::from_secs(4);
const ALERT: Duration = Duration::from_secs(10);
const MENU_EYES: usize = 1;
const MENU_QUIT: usize = 2;
const MENU_OPEN: usize = 3;
const MENU_SETTINGS: usize = 4;
const BACKUPS: &str = "WinNotch backups";

/// Finished on another thread.
enum Work {
    Converted(std::io::Result<PathBuf>),
    Counted(Box<Usage>, Summary),
}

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
    notes: Notes,
    links: Links,
    shelf: Shelf,
    calendar: Calendar,
    clocks: Clocks,
    units: Units,
    /// Focus rounds: `Some(true)` is work, `Some(false)` a break.
    focus: Option<bool>,
    stopwatch: Stopwatch,
    water: Reminder,
    breaks: Reminder,
    talk: Reminder,
    glasses: Glasses,
    /// How many things the pet has said.
    said: u64,
    screen_time: ScreenTime,
    /// When screen time was last written to disk.
    screen_time_saved: u64,
    monitor: Monitor,
    sounds: Sounds,
    message: Editor,
    net: Net,
    weather: Weather,
    lyrics: Lyrics,
    work: (Sender<Work>, Receiver<Work>),
    /// Files from the phone.
    received: (Sender<PathBuf>, Receiver<PathBuf>),
    transfer: Option<Transfer>,
    converter: Converter,
    /// Away on another thread while it counts.
    usage: Option<Box<Usage>>,
    used: Option<Summary>,
    visitors: Account,
    revenue: Account,
    /// The item the keyboard is on, when the notch was opened from the keyboard.
    keys: Option<usize>,
    /// Had the keyboard before that.
    keys_from: HWND,
    /// When something was last copied.
    copied_at: u64,
    /// Day and part of the day of the last greeting.
    greeted: Option<(i64, i64)>,
    /// The first words; the eyes wake up after them.
    hello: bool,
    /// Behind the notch, for the glass theme.
    glass: Option<glass::Glass>,
    /// What the resting notch showed last, since when, and its width before.
    said_last: (&'static str, u64, f32, f32),
    tab_last: (Tab, u64, f32),
    /// Restore was pressed once.
    sure: bool,
    /// The saved files were just replaced, so they must not be overwritten on the way out.
    restored: bool,
    /// Where the mouse button went down.
    pressed: Option<(f32, f32)>,
    /// The keyboard goes to the notch, which stays open meanwhile.
    typing: bool,
    /// Had the keyboard before.
    typed_from: HWND,
    /// When to save what was typed.
    save_at: Option<u64>,
    tab: Tab,
    scroll: usize,
    pointer: (f32, f32),
    inside: bool,
    /// Opened by a click, the shortcut or the tray, so it opens and stays without hovering.
    summoned: bool,
    front: Front,
    front_program: Option<String>,
    autostart: bool,
    signals: Receiver<Signal>,
    battery: Option<Battery>,
    /// From 0 to 1, and whether it is muted.
    volume: Option<(f32, bool)>,
    brightness: Option<f32>,
    screen_on: bool,
    shown: Option<Frame>,
    front_hook: HWINEVENTHOOK,
}

thread_local! {
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(u32::MAX) };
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
        let settings = Settings::load();
        let (scale, center_x, top) = place(&settings);
        let mut app = Self {
            window,
            renderer: Renderer::new(scale, render::ROOM)?,
            scale,
            center_x,
            top,
            notch: Notch::new(now),
            eyes: Eyes::new(now),
            settings,
            activities: Activities::default(),
            countdown: Countdown::default(),
            media: Media::start(notifier(window, WM_MEDIA_CHANGED)),
            track: None,
            clips: clipboard::History::default(),
            notes: Notes::load(),
            links: Links::load(),
            shelf: Shelf::load(),
            calendar: Calendar::load(system::local_minutes()),
            clocks: Clocks::load(),
            units: Units::default(),
            focus: None,
            stopwatch: Stopwatch::default(),
            water: Reminder::default(),
            breaks: Reminder::default(),
            talk: Reminder::default(),
            glasses: Glasses::load(),
            said: now / 1000,
            screen_time: ScreenTime::load(),
            screen_time_saved: now,
            monitor: Monitor::default(),
            sounds: Sounds::default(),
            message: Editor::default(),
            net: Net::new(notifier(window, WM_NET)),
            weather: Weather::load(),
            lyrics: Lyrics::default(),
            work: channel(),
            received: channel(),
            transfer: None,
            converter: Converter::default(),
            usage: Some(Box::default()),
            used: None,
            visitors: Account::load(Service::Plausible),
            revenue: Account::load(Service::Stripe),
            keys: None,
            keys_from: HWND::default(),
            copied_at: 0,
            greeted: None,
            hello: false,
            glass: None,
            said_last: ("", 0, 0.0, 0.0),
            tab_last: (Tab::Home, 0, 0.0),
            sure: false,
            restored: false,
            pressed: None,
            typing: false,
            typed_from: HWND::default(),
            save_at: None,
            tab: Tab::Home,
            scroll: 0,
            pointer: (0.0, 0.0),
            inside: false,
            summoned: false,
            front: Front::Window,
            front_program: None,
            autostart: autostart::is_on(),
            signals: signals::start(notifier(window, WM_SIGNAL)),
            battery: Battery::read(),
            volume: levels::volume(),
            brightness: None,
            screen_on: true,
            shown: None,
            front_hook: HWINEVENTHOOK::default(),
        };
        lang::set(app.settings.language);
        app.media.report_positions(app.settings.lyrics);
        app.back_up_weekly();
        app.front_changed();
        if Settings::is_new() {
            (app.tab, app.summoned) = (Tab::Welcome, true);
        } else {
            app.greet();
            app.say_hello();
        }
        app.wake();
        Ok(app)
    }

    /// Brings everything up to date, draws if it looks different, and sleeps until the next change.
    fn wake(&mut self) {
        let now = system::now();
        if self.countdown.finish(now) {
            let text = match self.focus {
                None => "Timer done",
                Some(true) => "Take a break",
                Some(false) => "Time to focus",
            };
            if let Some(working) = &mut self.focus {
                *working = !*working;
                self.countdown.start(if *working { timers::WORK } else { timers::REST }, now);
            }
            self.show("timer-done", icon::TIMER, text, Priority::Alert, Some(ALERT));
            unsafe {
                let _ = MessageBeep(MB_ICONEXCLAMATION);
            }
        }
        self.transfer.take_if(|transfer| transfer.idle_at() <= now);
        self.water.set(self.settings.water.minutes(), now);
        self.breaks.set(self.settings.breaks.minutes(), now);
        self.talk.set(if self.settings.pet { self.settings.talk.minutes() } else { 0 }, now);
        // Being away is a break too, and nobody is there to read the others.
        if system::idle() > 5 * 60_000 {
            for reminder in [&mut self.water, &mut self.breaks, &mut self.talk] {
                if reminder.next_wake().is_some_and(|at| at <= now) {
                    reminder.restart(now);
                }
            }
        }
        if self.breaks.due(now) {
            self.show("break", icon::HELLO, "Time for a break", Priority::Alert, Some(ALERT));
        }
        if self.talk.due(now) {
            self.said += 1;
            self.show("pet", "", pet::words(self.said), Priority::Notice, Some(DEVICE));
        }
        if self.water.due(now) {
            self.show("water", icon::WATER, "Drink water", Priority::Alert, Some(ALERT));
        }
        if self.screen_time.counted_at().is_some_and(|at| now - at >= 60_000) {
            self.count_screen_time();
        }
        let seconds = self.settings.seconds;
        let (time, date, until_minute) = system::clock(self.settings.clock, seconds);
        let minute = system::local_minutes();
        for title in self.calendar.due(minute) {
            self.show("calendar", icon::CALENDAR, &title, Priority::Alert, Some(ALERT));
            unsafe {
                let _ = MessageBeep(MB_ICONASTERISK);
            }
        }
        let stats = self.settings.game_stats && self.front == Front::Fullscreen && self.screen_on;
        let measured =
            (stats || self.tab == Tab::Monitor && self.notch.openness(now) > 0.0).then(|| self.monitor.update(now));
        if stats {
            let text = format!("CPU {:.0}%  RAM {:.0}%", self.monitor.cpu * 100.0, self.monitor.memory * 100.0);
            self.show("stats", icon::MONITOR, &text, Priority::Media, None);
        } else {
            self.activities.clear("stats");
        }
        let keep = match self.settings.forget {
            Forget::Hour => Some(3_600_000),
            Forget::Soon => Some(600_000),
            Forget::Never | Forget::Off => None,
        };
        let forget_at =
            keep.filter(|_| self.clips.items().len() > self.clips.pinned()).map(|keep| self.copied_at + keep);
        if forget_at.is_some_and(|at| at <= now) {
            self.clips.clear();
            self.scroll = 0;
        }
        let presence =
            if stats { Presence::Full } else { presence(&self.settings, self.front, self.front_program.as_deref()) };
        // Something short-lived, unlike a running timer or a playing song.
        let event = self.activities.current(now).is_some_and(|activity| activity.expires.is_some());
        let event = event && (presence == Presence::Small || self.settings.events_when_hidden);
        let small = presence != Presence::Full && !(event && presence != Presence::Gone);
        let visible = self.screen_on && (self.summoned || self.typing || !small || presence == Presence::Small);
        if self.save_at.is_some_and(|at| at <= now) {
            self.save_typed();
        }
        self.notch.motion = self.settings.motion;
        self.notch.hover_delay = if self.summoned { Some(0) } else { self.settings.hover.delay() };
        let inside = self.inside || self.summoned || self.typing;
        // Closes smoothly before it goes away.
        let busy = matches!(self.notch.phase(), Phase::Opening | Phase::Open | Phase::Closing);
        self.notch.update(inside, visible || busy && self.screen_on, now);
        if !visible && self.notch.phase() == Phase::Resting {
            self.notch.update(inside, false, now);
        }
        if self.notch.phase() == Phase::Hidden {
            if self.shown.take().is_some() {
                self.glass = None;
                unsafe {
                    let _ = ShowWindow(self.window, SW_HIDE);
                }
            }
            // A timer still has to go off while the notch is out of sight.
            // At most an hour, because the clock may be changed meanwhile.
            let reminder = self.calendar.next_reminder().map(|at| {
                let left = until_minute + (at - minute - 1).clamp(0, 60) as u64 * 60_000;
                now + left
            });
            let idle = self.transfer.as_ref().map(Transfer::idle_at);
            let wakes = [
                idle,
                self.countdown.ends_at(),
                self.water.next_wake(),
                self.breaks.next_wake(),
                self.talk.next_wake(),
                self.save_at,
                reminder,
                forget_at,
            ];
            self.sleep_until(wakes.into_iter().flatten().min(), now);
            return;
        }

        if self.countdown.ends_at().is_some() && self.settings.timers {
            self.show("timer", icon::TIMER, &self.countdown.text(now), Priority::Timer, None);
        } else {
            self.activities.clear("timer");
        }
        let playing = self.track.as_ref().filter(|track| track.playing && self.settings.lyrics);
        let (line, next_line) = playing.map_or((None, None), |track| self.lyrics.at(now as i64 - track.started));
        let line = line.map(str::to_owned);
        if let Some(track) = playing {
            let song =
                line.clone().map_or_else(|| (track.title.clone(), track.artist.clone()), |line| (line, String::new()));
            if self.settings.music {
                self.show_song(song);
            }
        }
        let current = self.activities.current(now);
        let hello = self.hello && current.is_some_and(|activity| activity.id == "hello");
        if self.hello && !hello {
            self.hello = false;
            self.eyes = Eyes::waking(now);
        }
        // Time and battery make room for the eyes, unless both are wanted.
        let face = (self.settings.eyes || self.settings.pet) && !hello;
        let facts = current.is_none() && (!face || self.settings.beside);
        // Messages take the place of the eyes. The open panel always has them.
        let face = face && (current.is_none() || self.notch.openness(now) > 0.5);
        let (id, icon, text, detail, level) = match current {
            Some(activity) => {
                (activity.id, activity.icon, activity.text.clone(), activity.detail.clone(), activity.level)
            }
            None if !facts => ("", "", String::new(), String::new(), None),
            None => {
                let date = self.settings.show_date.then(system::short_date);
                let parts = [self.settings.show_time.then(|| time.clone()), date];
                ("", "", parts.into_iter().flatten().collect::<Vec<_>>().join("   "), String::new(), None)
            }
        };
        let art = self.track.as_ref().filter(|_| id == "media").and_then(|track| track.cover.clone());
        let battery = self.battery.filter(|_| facts && self.settings.show_battery);
        let width = if small {
            render::SMALL.0
        } else if text.is_empty() && battery.is_none() {
            render::EYES_ONLY
        } else if !facts {
            let glyph = !icon.is_empty() || art.is_some();
            self.renderer.message_width(glyph, &text, &detail, level.is_some())
        } else {
            // Room for longer texts, up to a point.
            // Chinese, Japanese and Korean characters take about two places.
            let long = text.chars().map(|c| if c >= '\u{2E80}' { 2.0 } else { 1.0 }).sum::<f32>();
            let extra = (long - 11.0).max(0.0) * 8.0;
            let width = match self.settings.width {
                settings::Width::Compact => render::RESTING.0 + extra,
                settings::Width::Wide => 260.0 + extra,
                settings::Width::Narrow => 148.0 + (long - 8.0).max(0.0) * 7.5,
                settings::Width::Fit => 46.0 + long * 7.0 + if battery.is_some() { 48.0 } else { 0.0 },
            };
            (width + if face { 40.0 } else { 0.0 }).min(400.0)
        };
        // Something else to show fades in while the notch takes its new width.
        const FADE: u64 = 220;
        let ease = |since: u64, length: u64| 1.0 - (1.0 - (now - since).min(length) as f32 / length as f32).powi(3);
        let still = self.settings.motion == Motion::Still;
        let (last_id, since, from, to) = self.said_last;
        let shown_width = from + (to - from) * ease(since, FADE);
        if last_id != id || to != width {
            let since = if still || to == 0.0 { 0 } else { now };
            self.said_last = (id, since, if since == 0 { width } else { shown_width }, width);
        }
        let (_, since, from, to) = self.said_last;
        let fresh = ease(since, FADE);
        let rest = ((from + (to - from) * fresh).round(), if small { render::SMALL.1 } else { render::RESTING.1 });
        let openness = self.notch.openness(now);
        let mut wakes = vec![self.notch.next_wake(now), self.countdown.next_wake(now), self.activities.next_wake()];
        wakes.extend([
            Some(now + if seconds { (until_minute - 1) % 1000 + 1 } else { until_minute }),
            forget_at,
            self.save_at,
            self.water.next_wake(),
            self.breaks.next_wake(),
            self.talk.next_wake(),
            measured,
            next_line.map(|left| now + left),
            self.transfer.as_ref().map(Transfer::idle_at),
        ]);
        if self.tab == Tab::Timer && openness > 0.0 {
            wakes.push(self.stopwatch.next_wake(now));
        }
        // The thin bar has no room for them until it has grown.
        if fresh < 1.0 {
            wakes.push(Some(now + notch::FRAME_MS));
        }
        let (tab, ..) = self.tab_last;
        if tab != self.tab {
            let since = if self.settings.tab_motion && openness == 1.0 { now } else { 0 };
            let way = if panel::place(self.tab) >= panel::place(tab) { 1.0 } else { -1.0 };
            self.tab_last = (self.tab, since, way);
        }
        let (_, since, way) = self.tab_last;
        let there = ease(since, FADE);
        if there < 1.0 {
            wakes.push(Some(now + notch::FRAME_MS));
        }
        let eyes = (face && (!small || openness > 0.5)).then(|| {
            let pose = self.eyes.update(self.pointer_from_center(openness, rest), now);
            wakes.push(Some(self.eyes.next_wake(now)));
            pose
        });
        let settings = if self.tab == Tab::Settings { self.quick_rows() } else { Vec::new() };
        let items = if openness > 0.0 {
            let mut items = panel::items(&View {
                tab: self.tab,
                eyes: face,
                time: &time,
                date: &date,
                dial: (self.settings.face == Face::Analog).then(|| {
                    let minute = minute.rem_euclid(12 * 60) as f32;
                    (minute / 720.0, minute % 60.0 / 60.0)
                }),
                track: self.track.as_ref(),
                lyrics: self.settings.lyrics.then(|| line.as_deref().unwrap_or("...")),
                volume: self.volume,
                brightness: self.brightness,
                countdown: &self.countdown.text(now),
                focus: self.focus.is_some(),
                stopwatch: self.stopwatch.text(now).as_deref(),
                stopwatch_runs: self.stopwatch.running(),
                water: &format!("+1 water ({})", self.glasses.today(minute.div_euclid(24 * 60))),
                clips: self.clips.items(),
                pinned: self.clips.pinned(),
                hidden: &self.settings.hidden,
                settings: &settings,
                scroll: self.scroll,
            });
            items.extend(match self.tab {
                Tab::Notes => self.notes.items(self.scroll, self.typing),
                Tab::Links => self.links.items(self.scroll, self.typing),
                Tab::Shelf => self.shelf.items(self.scroll),
                Tab::Calendar => self.calendar.items(minute.div_euclid(24 * 60), self.typing),
                Tab::Clocks => self.clocks.items(self.scroll),
                Tab::Units => self.units.items(self.typing),
                Tab::ScreenTime => self.screen_time.items(minute.div_euclid(24 * 60)),
                Tab::Monitor => self.monitor.items(),
                Tab::Weather => self.weather.items(self.typing),
                Tab::Transfer => transfer::items(self.transfer.as_ref()),
                Tab::Convert => self.converter.items(),
                Tab::Usage => match &self.used {
                    Some(used) => used.items(),
                    None => vec![panel::label(110.0, 40.0, panel::Look::Muted, "Reading the logs")],
                },
                Tab::Visitors => self.visitors.items(self.typing),
                Tab::Revenue => self.revenue.items(self.typing),
                Tab::Sounds => self.sounds.items(),
                Tab::Message => vec![
                    panel::field(92.0, 124.0, &self.message, self.typing, "Something to show on the notch"),
                    panel::button((172.0, 140.0, 268.0, 172.0), panel::Look::Button, "Show", Action::ShowMessage),
                ],
                _ => Vec::new(),
            });
            // The user's own texts are never in these, except by chance.
            for item in &mut items {
                if matches!(
                    item.look,
                    panel::Look::Button
                        | panel::Look::Tile
                        | panel::Look::Small
                        | panel::Look::Muted
                        | panel::Look::Body
                        | panel::Look::Hint { .. }
                ) {
                    item.text = lang::tr(&item.text).into();
                }
            }
            items
        } else {
            Vec::new()
        };
        let hover = if self.inside { panel::hit(&items, self.pointer) } else { None };

        let charging = self.battery.is_some_and(|battery| battery.plugged_in);
        let lap = self.settings.edge_speed.lap();
        let place = (now % lap) as f32 / lap as f32;
        let edge = match self.settings.edge {
            Edge::Off => None,
            Edge::Charging if !charging => None,
            Edge::On | Edge::Charging => Some(Glow::All(1.0)),
            Edge::Moving => Some(Glow::At(place)),
            Edge::Two => Some(Glow::Two(place)),
            Edge::Breathing => Some(Glow::All(0.55 - 0.45 * (place * std::f32::consts::TAU).cos())),
        };
        if matches!(self.settings.edge, Edge::Moving | Edge::Two | Edge::Breathing) {
            wakes.push(Some(now + 50));
        }
        let mut frame = Frame {
            rest,
            accent: self.settings.accent.rgb(),
            theme: self.settings.theme,
            shape: self.settings.shape,
            opacity: self.settings.opacity.alpha(),
            outline: self.settings.outline,
            corners: self.settings.corners.radius(),
            eye_style: self.settings.eye_style,
            pet: self.settings.pet.then(|| (self.mood(openness, now), self.settings.kind)),
            dyed: !self.settings.own_colours,
            edge,
            openness,
            eyes,
            big_eyes: if self.tab == Tab::Home { 1.0 } else { 0.0 },
            battery,
            cover: self.track.as_ref().filter(|_| self.tab == Tab::Media).and_then(|track| track.cover.clone()),
            fact: facts,
            glass: self.glass.is_some(),
            layout: self.settings.rest,
            fresh,
            slide: ((1.0 - there) * 36.0 * way, there),
            icon,
            text,
            detail,
            level,
            art,
            items,
            hover,
            focus: self.keys.filter(|_| openness == 1.0),
        };
        if (self.settings.theme == settings::Theme::Glass) != self.glass.is_some() {
            // Before Windows 11 there is no blur, and the theme is a little darker instead.
            self.glass = match self.settings.theme {
                settings::Theme::Glass if self.shown.as_ref().is_none_or(|shown| shown.theme != frame.theme) => {
                    glass::Glass::new().ok()
                }
                _ => None,
            };
            frame.glass = self.glass.is_some();
        }
        if self.shown.as_ref() != Some(&frame) {
            // A failed draw is tried again on the next wake.
            let drawn = self.renderer.draw(self.window, self.center_x, self.top, &frame, self.shown.as_ref()).is_ok();
            if drawn && self.shown.is_none() {
                unsafe {
                    let _ = ShowWindow(self.window, SW_SHOWNOACTIVATE);
                }
            }
            if let Some(glass) = &self.glass {
                let (area, upper, lower) = self.renderer.body_area(&frame, self.center_x, self.top);
                let _ = glass.place(self.window, area, upper, lower);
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

    fn mood(&mut self, openness: f32, now: u64) -> Mood {
        const DOZE: u64 = 5 * 60_000;
        let alert = self.activities.current(now).is_some_and(|activity| activity.priority == Priority::Alert);
        if alert {
            Mood::Surprised
        } else if self.battery.is_some_and(|battery| !battery.plugged_in && battery.percent <= 20) {
            Mood::Worried
        } else if openness > 0.0 || self.track.as_ref().is_some_and(|track| track.playing) {
            Mood::Happy
        } else if system::idle() > DOZE {
            Mood::Sleepy
        } else {
            Mood::Normal
        }
    }

    /// Once in each part of the day.
    fn greet(&mut self) {
        let minute = system::local_minutes();
        let hour = minute.rem_euclid(24 * 60) / 60;
        let (part, text) = match hour {
            5..=11 => (0, "Good morning"),
            12..=17 => (1, "Good afternoon"),
            18..=22 => (2, "Good evening"),
            _ => return,
        };
        let (_, month, day) = dates::to_civil(minute.div_euclid(24 * 60));
        let text = match (month, day) {
            _ if !self.settings.festivals => text,
            (1, 1) => "Happy New Year",
            (2, 14) => "Happy Valentine's Day",
            (10, 31) => "Happy Halloween",
            (12, 25) => "Merry Christmas",
            _ => text,
        };
        let greeting = Some((minute.div_euclid(24 * 60), part));
        if self.settings.greetings && self.greeted != greeting {
            self.greeted = greeting;
            self.show("hello", icon::HELLO, &self.to_user(text), Priority::Notice, Some(DEVICE));
        }
    }

    /// The text in the user's language, with their name when they gave one.
    fn to_user(&self, text: &str) -> String {
        match self.settings.name.trim() {
            "" => lang::tr(text).into(),
            name => format!("{}, {name}", lang::tr(text)),
        }
    }

    /// Greets the user first, and then the eyes wake up.
    fn say_hello(&mut self) {
        if self.settings.greetings {
            self.hello = true;
            self.show("hello", "", &self.to_user("Hello"), Priority::Alert, Some(DEVICE));
        }
    }

    fn show(&mut self, id: &'static str, icon: &'static str, text: &str, priority: Priority, lasts: Option<Duration>) {
        let expires = lasts.map(|time| system::now() + time.as_millis() as u64);
        // These two show the user's own words.
        let text = if matches!(id, "calendar" | "message") { text } else { lang::tr(text) };
        self.activities.show(Activity {
            id,
            icon,
            text: text.into(),
            detail: String::new(),
            level: None,
            priority,
            expires,
        });
    }

    /// The title and the artist, or a line of the lyrics and nothing.
    fn show_song(&mut self, (text, artist): (String, String)) {
        let detail = if artist.is_empty() { artist } else { format!("· {artist}") };
        let (id, icon, priority) = ("media", icon::MEDIA, Priority::Media);
        self.activities.show(Activity { id, icon, text, detail, level: None, priority, expires: None });
    }

    fn alert(
        &mut self,
        alert: Alert,
        icon: &'static str,
        text: &str,
        detail: &str,
        level: Option<f32>,
        lasts: Duration,
    ) {
        if self.settings.shows(alert) {
            let priority = if lasts == ALERT { Priority::Alert } else { Priority::Notice };
            let expires = Some(system::now() + lasts.as_millis() as u64);
            let (text, detail) = (lang::tr(text).into(), detail.into());
            self.activities.show(Activity { id: alert.id(), icon, text, detail, level, priority, expires });
        }
    }

    fn signalled(&mut self) {
        while let Ok(signal) = self.signals.try_recv() {
            match signal {
                Signal::Volume { level, muted } => {
                    // Windows also reports changes that change nothing.
                    if self.volume.replace((level, muted)) != Some((level, muted)) {
                        let percent = if muted { String::new() } else { format!("{:.0}%", level * 100.0) };
                        let (icon, text) = if muted { (icon::SILENT, "Muted") } else { (icon::SOUND, "Volume") };
                        self.alert(Alert::Volume, icon, text, &percent, Some(level), NOTICE);
                    }
                }
                Signal::Online(true) => self.alert(Alert::Network, icon::ONLINE, "Online", "", None, NOTICE),
                Signal::Online(false) => self.alert(Alert::Network, icon::OFFLINE, "Offline", "", None, NOTICE),
                Signal::Device { name, connected } => {
                    let detail = lang::tr(if connected { "Connected" } else { "Disconnected" });
                    self.alert(Alert::Bluetooth, icon::BLUETOOTH, &name, detail, None, DEVICE);
                }
            }
        }
        self.wake();
    }

    fn power_changed(&mut self) {
        let before = std::mem::replace(&mut self.battery, Battery::read());
        let (Some(before), Some(battery)) = (before, self.battery) else { return };
        let Some(change) = battery.change_from(before) else { return };
        let percent = format!("{}%", battery.percent);
        match change {
            Change::PluggedIn => self.alert(Alert::Battery, icon::CHARGING, "Charging", &percent, None, DEVICE),
            Change::Unplugged => self.alert(Alert::Battery, icon::BATTERY, "On battery", &percent, None, DEVICE),
            Change::Full => self.alert(Alert::Battery, icon::CHARGING, "Charged", &percent, None, DEVICE),
            Change::Low => self.alert(Alert::Battery, icon::LOW, "Low battery", &percent, None, ALERT),
        }
        self.wake();
    }

    /// Nothing is drawn while the screen is off.
    fn screen_changed(&mut self, on: bool) {
        self.screen_on = on;
        if on {
            self.greet();
        }
        self.count_screen_time();
        self.wake();
    }

    fn click(&mut self, at: (f32, f32)) {
        if self.notch.phase() == Phase::Resting {
            return self.summon();
        }
        let action = self.shown.as_ref().and_then(|frame| {
            let ready = frame.openness == 1.0;
            panel::hit(&frame.items, at).filter(|_| ready).and_then(|index| frame.items[index].action)
        });
        let Some(action) = action else { return };
        match action {
            Action::Open(tab) => {
                self.stop_typing();
                if self.tab == Tab::Welcome {
                    // From now on there is a settings file, so this page does not come back.
                    let saved = self.settings.save();
                    self.report_save(saved);
                }
                (self.tab, self.scroll) = (tab, 0);
                match tab {
                    Tab::Calendar => self.calendar.show_today(system::local_minutes()),
                    Tab::Shelf => self.shelf.refresh(),
                    Tab::Usage => self.count_usage(),
                    Tab::Visitors | Tab::Revenue => self.ask_business(),
                    Tab::Media => (self.volume, self.brightness) = (levels::volume(), levels::brightness()),
                    Tab::ScreenTime => self.count_screen_time(),
                    Tab::Weather => self.download(|app| app.weather.refresh(system::now())),
                    _ => {}
                }
            }
            Action::Type => {
                self.start_typing();
                let at = self
                    .shown
                    .as_ref()
                    .and_then(|frame| self.renderer.caret_at(&frame.items[panel::hit(&frame.items, at)?], at));
                if let (Some(at), Some(editor)) = (at, self.editor()) {
                    editor.set_caret(at);
                }
            }
            Action::Note(act) => {
                let saved = self.notes.act(act);
                self.report_save(saved);
                match act {
                    notes::Act::New | notes::Act::Open(_) => self.start_typing(),
                    _ if !self.notes.is_open() => self.stop_typing(),
                    _ => {}
                }
            }
            Action::Link(act) => self.link(act),
            Action::Shelf(shelf::Act::Open(index)) => {
                if let Some(path) = self.shelf.path(index) {
                    system::open(&path.to_string_lossy());
                }
            }
            Action::Shelf(act) => {
                self.scroll = 0;
                let saved = self.shelf.act(act);
                self.report_save(saved);
            }
            Action::Calendar(act) => {
                let saved = self.calendar.act(act);
                self.report_save(saved);
            }
            Action::Clock(act) => {
                if !matches!(act, clocks::Act::Toggle(_)) {
                    self.scroll = 0;
                }
                let saved = self.clocks.act(act);
                self.report_save(saved);
            }
            Action::Unit(act) => {
                self.units.act(act);
                self.download(|app| app.units.refresh(system::now()));
            }
            Action::Transfer => self.toggle_transfer(),
            Action::Convert(act) => {
                let pictures: Vec<_> = self.shelf.paths().filter(|path| convert::is_picture(path)).collect();
                if let Some((picture, options)) = self.converter.act(act, &pictures) {
                    self.work(move || Work::Converted(convert::convert(&picture, options)));
                }
            }
            Action::Visitors(act) => {
                let saved = self.visitors.act(act);
                self.report_save(saved);
                self.ask_business();
            }
            Action::Revenue(act) => {
                let saved = self.revenue.act(act);
                self.report_save(saved);
                self.ask_business();
            }
            Action::Weather(weather::Act::Search) => self.download(|app| app.weather.search()),
            Action::Weather(act) => {
                self.stop_typing();
                let saved = self.weather.act(act);
                self.report_save(saved);
                self.download(|app| app.weather.refresh(system::now()));
            }
            Action::Lyrics => {
                self.settings.lyrics = !self.settings.lyrics;
                self.media.report_positions(self.settings.lyrics);
                self.lyrics.forget();
                let saved = self.settings.save();
                self.report_save(saved);
                self.follow_lyrics();
            }
            Action::StartTimer(minutes) => {
                (self.focus, self.stopwatch) = (None, Stopwatch::default());
                self.countdown.start(minutes, system::now());
            }
            Action::CancelTimer => {
                (self.focus, self.stopwatch) = (None, Stopwatch::default());
                self.countdown.cancel();
            }
            Action::Focus => {
                self.stopwatch = Stopwatch::default();
                if self.focus.take().is_some() {
                    self.countdown.cancel();
                } else {
                    self.focus = Some(true);
                    self.countdown.start(timers::WORK, system::now());
                }
            }
            Action::Stopwatch => self.stopwatch.toggle(system::now()),
            Action::Water => {
                let saved = self.glasses.add(system::local_minutes().div_euclid(24 * 60));
                self.water.restart(system::now());
                self.activities.clear("water");
                self.report_save(saved);
            }
            Action::ScreenLimit => {
                self.screen_time.change_limit();
                self.save_screen_time();
            }
            Action::Sound(sound) => self.sounds.change(sound),
            Action::StopSounds => self.sounds.stop(),
            Action::ShowMessage => self.show_message(),
            Action::Media(command) => self.media.send(command),
            // Already done when the button went down.
            Action::Volume | Action::Brightness => {}
            Action::Mute => {
                if let Some((level, muted)) = self.volume {
                    self.set_volume(level, !muted);
                }
            }
            Action::ClearClipboard => {
                self.clips.clear();
                self.scroll = 0;
            }
            Action::Change(setting) => self.change(setting),
            // Opened outside this call, because the window reads the app.
            Action::AllSettings => unsafe {
                self.summoned = false;
                let _ = PostMessageW(Some(self.window), WM_SETTINGS, WPARAM(0), LPARAM(0));
            },
            Action::Page(_)
            | Action::Choose(..)
            | Action::Find
            | Action::Minimize
            | Action::Close
            | Action::Visit(_) => {}
            Action::PinCopy(index) => self.clips.pin(index),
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

    fn set_volume(&mut self, level: f32, muted: bool) {
        let level = level.clamp(0.0, 1.0);
        self.volume = Some((level, muted));
        levels::set_volume(level, muted);
        self.wake();
    }

    fn set_brightness(&mut self, level: f32) {
        let level = level.clamp(0.01, 1.0);
        self.brightness = Some(level);
        levels::set_brightness(level);
        self.wake();
    }

    /// Windows reports it after every change, and once at the start.
    fn brightness_changed(&mut self, percent: u32) {
        let level = percent.min(100) as f32 / 100.0;
        let before = self.brightness.replace(level);
        // Screens that follow the light in the room change a little all the time.
        if before.is_some_and(|before| (before - level).abs() > 0.02) {
            let text = format!("{percent}%");
            self.alert(Alert::Brightness, icon::LIGHT, "Brightness", &text, Some(level), NOTICE);
        }
        self.wake();
    }

    /// The slider at this place, and the level there.
    fn slider(&self, from: (f32, f32), x: f32) -> Option<(Action, f32)> {
        let frame = self.shown.as_ref().filter(|frame| frame.openness == 1.0)?;
        let item = &frame.items[panel::hit(&frame.items, from)?];
        let action = item.action.filter(|action| matches!(action, Action::Volume | Action::Brightness))?;
        Some((action, panel::level_at(item.area, x)))
    }

    fn set_level(&mut self, action: Action, level: f32) {
        match action {
            Action::Volume => self.set_volume(level, false),
            _ => self.set_brightness(level),
        }
    }

    /// Follows the pointer while the button is down. Whether there is a slider where it went down.
    fn slide(&mut self, x: f32) -> bool {
        let Some((action, level)) = self.pressed.and_then(|from| self.slider(from, x)) else { return false };
        self.set_level(action, level);
        true
    }

    /// Changes the volume or brightness by a small step.
    fn nudge(&mut self, action: Action, up: bool) {
        let step = if up { 0.05 } else { -0.05 };
        let level = match action {
            Action::Volume => self.volume.map(|(level, _)| level),
            _ => self.brightness,
        };
        if let Some(level) = level {
            self.set_level(action, level + step);
        }
    }

    fn dropped(&mut self, files: Vec<PathBuf>) {
        self.stop_typing();
        if self.tab == Tab::Convert {
            self.converter.picture = files.into_iter().next();
            return self.wake();
        }
        let saved = self.shelf.add(files);
        (self.tab, self.scroll) = (Tab::Shelf, 0);
        self.show("shelf", icon::PIN, "Kept", Priority::Notice, Some(NOTICE));
        self.report_save(saved);
        self.wake();
    }

    /// The shelf file being pulled away, once the pointer has moved enough to mean it.
    fn dragged(&mut self, at: (f32, f32)) -> Option<PathBuf> {
        let from = self.pressed?;
        if (at.0 - from.0).hypot(at.1 - from.1) < 6.0 {
            return None;
        }
        self.pressed = None;
        let items = &self.shown.as_ref()?.items;
        match items[panel::hit(items, from)?].action {
            Some(Action::Shelf(shelf::Act::Open(index))) => self.shelf.path(index).map(Into::into),
            _ => None,
        }
    }

    fn wheel(&mut self, up: bool) {
        if self.tab == Tab::Media {
            let action = self.slider(self.pointer, 0.0).map_or(Action::Volume, |(action, _)| action);
            return self.nudge(action, up);
        }
        let last = match self.tab {
            Tab::Clipboard => self.clips.items().len().saturating_sub(panel::ROWS),
            Tab::Notes if !self.notes.is_open() => self.notes.len().saturating_sub(panel::ROWS),
            Tab::Links => self.links.len().saturating_sub(links::ROWS),
            Tab::Shelf => self.shelf.len().saturating_sub(panel::ROWS),
            Tab::Clocks => self.clocks.last_scroll(),
            _ => 0,
        };
        self.scroll = if up { self.scroll.saturating_sub(1) } else { (self.scroll + 1).min(last) };
        self.wake();
    }

    fn clipboard_changed(&mut self) {
        if let Some(text) = clipboard::read(self.window).filter(|text| !text.trim().is_empty()) {
            let link = text.trim().starts_with("http") && !text.trim().contains(char::is_whitespace);
            let shown = match self.settings.show_copied {
                true => panel::first_line(&text),
                false => lang::tr(if link { "Link" } else { "Text" }).into(),
            };
            if self.settings.forget != Forget::Off {
                self.clips.add(text);
                self.copied_at = system::now();
            }
            self.scroll = 0;
            self.alert(Alert::Copied, icon::COPY, "Copied", &format!("· {shown}"), None, DEVICE);
            self.wake();
        } else if clipboard::picture() {
            let detail = format!("· {}", lang::tr("Image"));
            self.alert(Alert::Screenshot, icon::COPY, "Copied", &detail, None, DEVICE);
            self.wake();
        }
    }

    fn media_changed(&mut self) {
        let Some(track) = self.media.latest() else { return };
        self.track = track;
        match self.track.as_ref().filter(|track| track.playing).map(|track| (track.title.clone(), track.artist.clone()))
        {
            Some(song) if self.settings.music => self.show_song(song),
            _ => self.activities.clear("media"),
        }
        self.follow_lyrics();
        self.wake();
    }

    fn follow_lyrics(&mut self) {
        if self.settings.lyrics {
            self.download(|app| app.track.as_ref().and_then(|track| app.lyrics.follow(track)));
        }
    }

    fn download(&mut self, wanted: impl FnOnce(&mut Self) -> Option<(Topic, String)>) {
        if let Some((topic, url)) = wanted(self) {
            self.net.get(topic, url, None);
        }
    }

    fn downloaded(&mut self) {
        while let Ok(reply) = self.net.replies.try_recv() {
            let text = reply.text.as_deref();
            match reply.topic {
                Topic::Cities => self.weather.cities(text),
                Topic::Weather => self.weather.forecast(text),
                Topic::Rates => self.units.received(text),
                Topic::Business(service, range) => {
                    let account = if service == Service::Plausible { &mut self.visitors } else { &mut self.revenue };
                    if let Some(next) = account.received(range, text, system::midnight()) {
                        self.net.get(next.topic, next.url, Some(next.key));
                    }
                }
                Topic::Lyrics(title, artist) => self.lyrics.received(title, artist, text),
            }
        }
        self.wake();
    }

    fn pointer_from_center(&self, openness: f32, rest: (f32, f32)) -> (f32, f32) {
        let Some(point) = system::pointer() else { return (0.0, 0.0) };
        let middle = self.top + self.renderer.size(openness, rest, self.settings.shape).cy / 2;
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
        (f32::from(x) / self.scale - render::shoulder(self.settings.shape), f32::from(y) / self.scale)
    }

    fn pointer_left(&mut self) {
        self.inside = false;
        self.summoned = false;
        self.wake();
    }

    fn front_changed(&mut self) {
        self.front = system::front(self.window).unwrap_or(self.front);
        self.front_program = system::front_program();
        self.count_screen_time();
        // Clicking into another app puts the notch away.
        self.summoned = false;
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
        let front = system::front(self.window).unwrap_or(self.front);
        if front != self.front {
            self.front = front;
            self.wake();
        }
    }

    fn display_changed(&mut self) {
        let (scale, center_x, top) = place(&self.settings);
        if scale != self.scale {
            if let Ok(renderer) = Renderer::new(scale, render::ROOM) {
                self.renderer = renderer;
                self.scale = scale;
            }
        }
        (self.center_x, self.top) = (center_x, top);
        self.shown = None;
        self.wake();
    }

    /// Opens the notch, or closes it when it was opened this way.
    fn summon(&mut self) {
        self.summoned = !self.summoned;
        self.wake();
    }

    /// The same, and lets the keyboard move about in it.
    fn summon_with_keys(&mut self) {
        if self.keys.is_some() {
            return self.leave_keys();
        }
        self.summoned = false;
        self.summon();
        unsafe {
            self.keys_from = GetForegroundWindow();
            if SetForegroundWindow(self.window).as_bool() {
                self.move_keys(VK_TAB);
            }
        }
    }

    fn leave_keys(&mut self) {
        self.keys = None;
        self.summoned = false;
        unsafe {
            let _ = SetWindowTextW(self.window, w!("WinNotch"));
            let _ = SetForegroundWindow(self.keys_from);
        }
        self.wake();
    }

    fn move_keys(&mut self, key: VIRTUAL_KEY) {
        // The first time, the notch is still opening and has not drawn its buttons yet.
        let items = self.shown.as_ref().map_or(&[][..], |frame| &frame.items);
        let back = unsafe { GetKeyState(VK_SHIFT.0.into()) } < 0;
        self.keys = panel::next_item(items, self.keys, key, back).or(self.keys).or(Some(0));
        // Screen readers say the title of the window in front when it changes.
        let name = self.keys.and_then(|index| items.get(index)).map_or("WinNotch", panel::spoken);
        unsafe {
            let _ = SetWindowTextW(self.window, &windows::core::HSTRING::from(lang::tr(name)));
        }
        self.wake();
    }

    fn press_keys(&mut self) {
        let items = self.shown.as_ref().map(|frame| &frame.items);
        let area = items.zip(self.keys).and_then(|(items, index)| Some(items.get(index)?.area));
        if let Some((left, top, right, bottom)) = area {
            self.click(((left + right) / 2.0, (top + bottom) / 2.0));
            let count = self.shown.as_ref().map_or(0, |frame| frame.items.len());
            self.keys = self.keys.filter(|&index| index < count).or(Some(0));
            self.wake();
        }
    }

    /// What the keyboard writes into on this page.
    fn editor(&mut self) -> Option<&mut Editor> {
        match self.tab {
            Tab::Notes if self.notes.is_open() => Some(&mut self.notes.editor),
            Tab::Links => Some(&mut self.links.editor),
            Tab::Calendar => Some(&mut self.calendar.editor),
            Tab::Units => Some(&mut self.units.editor),
            Tab::Message => Some(&mut self.message),
            Tab::Visitors if self.visitors.needs_login() => Some(&mut self.visitors.editor),
            Tab::Revenue if self.revenue.needs_login() => Some(&mut self.revenue.editor),
            Tab::Weather if self.weather.choosing() => Some(&mut self.weather.editor),
            _ => None,
        }
    }

    fn start_typing(&mut self) {
        if !self.typing {
            unsafe {
                self.typed_from = GetForegroundWindow();
                self.typing = SetForegroundWindow(self.window).as_bool();
            }
        }
    }

    fn stop_typing(&mut self) {
        if self.typing {
            self.typing = false;
            self.save_typed();
            // The keyboard goes back to where it was.
            unsafe {
                let _ = SetForegroundWindow(self.typed_from);
            }
        }
    }

    /// The user went to another window.
    fn focus_lost(&mut self) {
        if self.keys.take().is_some() {
            self.summoned = false;
            self.wake();
        }
        if self.typing {
            self.typing = false;
            self.save_typed();
            self.wake();
        }
    }

    fn save_typed(&mut self) {
        if self.save_at.take().is_some() && self.notes.is_open() {
            let saved = self.notes.save();
            self.report_save(saved);
        }
    }

    fn report_save(&mut self, saved: std::io::Result<()>) {
        if saved.is_err() {
            self.show("save", icon::ALERT, "Could not save", Priority::Alert, Some(ALERT));
        }
    }

    fn typed(&mut self, unit: u16) {
        const PASTE: u16 = 0x16;
        const COPY: u16 = 0x03;
        if self.keys.is_some() && !self.typing {
            return match unit {
                27 => self.leave_keys(),
                13 | 32 => self.press_keys(),
                _ => {}
            };
        }
        if unit == 27 {
            self.stop_typing();
            return self.wake();
        }
        let window = self.window;
        let Some(editor) = self.editor() else { return };
        match unit {
            8 => editor.backspace(),
            PASTE => editor.insert(&clipboard::read(window).unwrap_or_default()),
            COPY => {
                let _ = clipboard::write(window, editor.text());
            }
            13 if editor.has_lines() => editor.insert("\n"),
            13 => return self.enter(),
            0..=31 | 127 => return,
            unit => editor.typed(unit),
        }
        self.edited();
    }

    fn key(&mut self, key: VIRTUAL_KEY) {
        if self.keys.is_some() && (!self.typing || key == VK_TAB) {
            let items = self.shown.as_ref().map(|frame| &frame.items);
            let action = items.zip(self.keys).and_then(|(items, index)| items.get(index)?.action);
            if let (Some(action @ (Action::Volume | Action::Brightness)), VK_LEFT | VK_RIGHT) = (action, key) {
                return self.nudge(action, key == VK_RIGHT);
            }
            if matches!(key, VK_TAB | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN) {
                self.move_keys(key);
            }
            return;
        }
        let Some(editor) = self.editor() else { return };
        match key {
            VK_LEFT => editor.step(Step::Left),
            VK_RIGHT => editor.step(Step::Right),
            VK_UP => editor.step(Step::Up),
            VK_DOWN => editor.step(Step::Down),
            VK_HOME => editor.step(Step::Home),
            VK_END => editor.step(Step::End),
            VK_DELETE => editor.delete(),
            _ => return,
        }
        self.edited();
    }

    fn edited(&mut self) {
        if self.tab == Tab::Notes && self.save_at.is_none() {
            self.save_at = Some(system::now() + 1000);
        }
        self.wake();
    }

    fn enter(&mut self) {
        if self.tab == Tab::Links {
            self.link(links::Act::Go);
        }
        if matches!(self.tab, Tab::Visitors | Tab::Revenue) {
            let account = if self.tab == Tab::Visitors { &mut self.visitors } else { &mut self.revenue };
            let saved = account.submit();
            if !account.needs_login() {
                self.stop_typing();
            }
            self.report_save(saved);
            self.ask_business();
        }
        if self.tab == Tab::Weather {
            self.download(|app| app.weather.search());
        }
        if self.tab == Tab::Message {
            self.show_message();
        }
        if self.tab == Tab::Calendar {
            let saved = self.calendar.act(calendar::Act::Add);
            self.report_save(saved);
        }
        self.wake();
    }

    fn ask_business(&mut self) {
        let account = if self.tab == Tab::Visitors { &mut self.visitors } else { &mut self.revenue };
        if let Some(download) = account.refresh(system::now(), system::midnight()) {
            self.net.get(download.topic, download.url, Some(download.key));
        }
    }

    /// Runs something slow on another thread, and wakes the window when it is done.
    fn work(&self, job: impl FnOnce() -> Work + Send + 'static) {
        let (sender, notify) = (self.work.0.clone(), notifier(self.window, WM_WORK));
        std::thread::spawn(move || {
            if sender.send(job()).is_ok() {
                notify();
            }
        });
    }

    fn count_usage(&mut self) {
        let Some(home) = std::env::var_os("USERPROFILE") else { return };
        if let Some(mut usage) = self.usage.take() {
            self.work(move || {
                let summary = usage.update(home.as_ref());
                Work::Counted(usage, summary)
            });
        }
    }

    fn toggle_transfer(&mut self) {
        if self.transfer.take().is_some() {
            return;
        }
        let files = self.shelf.paths().map(Into::into).collect();
        let folder = system::downloads().ok_or(std::io::ErrorKind::NotFound.into());
        let started = folder
            .and_then(|folder| Transfer::start(files, folder, self.received.0.clone(), notifier(self.window, WM_WORK)));
        match started {
            Ok(transfer) => self.transfer = Some(transfer),
            Err(_) => self.show("transfer", icon::ALERT, "No network", Priority::Notice, Some(NOTICE)),
        }
    }

    fn worked(&mut self) {
        while let Ok(work) = self.work.1.try_recv() {
            match work {
                Work::Converted(made) => {
                    self.converter.finished(&made);
                    if let Ok(path) = made {
                        self.keep(path, "Converted");
                    }
                }
                Work::Counted(usage, summary) => (self.usage, self.used) = (Some(usage), Some(summary)),
            }
        }
        while let Ok(path) = self.received.1.try_recv() {
            self.keep(path, "From phone");
        }
        self.wake();
    }

    fn keep(&mut self, path: PathBuf, text: &str) {
        let saved = self.shelf.add(vec![path]);
        self.show("shelf", icon::PIN, text, Priority::Notice, Some(DEVICE));
        self.report_save(saved);
    }

    fn show_message(&mut self) {
        let text = self.message.text().trim().to_owned();
        if !text.is_empty() {
            self.stop_typing();
            self.show("message", icon::MESSAGE, &text, Priority::Alert, Some(ALERT));
        }
    }

    fn count_screen_time(&mut self) {
        let now = system::now();
        let today = system::local_minutes().div_euclid(24 * 60);
        // Watching a film leaves the keyboard alone.
        let playing = self.track.as_ref().is_some_and(|track| track.playing);
        let idle = if playing { 0 } else { system::idle() };
        let program = self.front_program.as_deref().filter(|_| self.screen_on && self.settings.screen_time);
        self.screen_time.follow(program, idle, today, now);
        if self.screen_time.over_limit(today) {
            let (icon, text) = self.screen_time.limit_text();
            self.show("limit", icon, &text, Priority::Alert, Some(ALERT));
        }
        if now - self.screen_time_saved >= 5 * 60_000 {
            self.save_screen_time();
        }
    }

    fn save_screen_time(&mut self) {
        self.screen_time_saved = system::now();
        let saved = self.screen_time.save(system::local_minutes().div_euclid(24 * 60));
        self.report_save(saved);
    }

    fn quit(&mut self) {
        if self.restored {
            return;
        }
        self.save_typed();
        self.count_screen_time();
        self.save_screen_time();
    }

    fn link(&mut self, act: links::Act) {
        match self.links.act(act) {
            Ok(None) => {}
            Ok(Some(address)) => {
                self.stop_typing();
                system::open(&address);
            }
            Err(error) => self.report_save(Err(error)),
        }
    }

    /// The settings on one page of the settings window.
    fn rows(&self, page: Page) -> Vec<Row> {
        let mut settings: Vec<_> =
            FIELDS.iter().filter(|(_, _, on, _)| *on == page).map(|(setting, ..)| *setting).collect();
        match page {
            Page::General => {
                settings.insert(0, Setting::Autostart);
                settings.push(Setting::Degrees);
            }
            Page::Notch => {
                settings.extend([Setting::Name, Setting::Hello]);
                if self.front_program.is_some() {
                    settings.push(Setting::App);
                }
            }
            Page::Tools => settings = (0..panel::TOOLS.len()).map(Setting::Tool).collect(),
            Page::Companion => {
                settings.retain(|setting| match setting {
                    Setting::Eyes | Setting::Pet => false,
                    Setting::EyeStyle => self.settings.eyes && !self.settings.pet,
                    Setting::Kind | Setting::OwnColours | Setting::Talk => self.settings.pet,
                    _ => true,
                });
                settings.insert(0, Setting::Friend);
            }
            Page::Backup => settings.extend([Setting::BackUp, Setting::Restore]),
            _ => {}
        }
        settings.into_iter().filter_map(|setting| self.row(setting)).collect()
    }

    /// The few on the notch itself.
    fn quick_rows(&self) -> Vec<Row> {
        let kind = if self.settings.pet { Setting::Kind } else { Setting::EyeStyle };
        let settings = [Setting::Friend, kind, Setting::Shape, Setting::Theme];
        settings.into_iter().filter_map(|setting| self.row(setting)).collect()
    }

    fn row(&self, setting: Setting) -> Option<Row> {
        let row = |name: &str, labels, chosen| Row { setting, name: lang::tr(name).into(), labels, chosen, text: None };
        Some(match setting {
            Setting::Autostart => row("Start with Windows", self.autostart.labels(), usize::from(self.autostart)),
            Setting::Friend => {
                let chosen = if self.settings.pet {
                    1
                } else if self.settings.eyes {
                    0
                } else {
                    2
                };
                row("Companion", vec!["Eyes", "Pet", "None"], chosen)
            }
            Setting::Degrees => row("Weather units", vec!["°C, km/h", "°F, mph"], usize::from(self.weather.fahrenheit)),
            Setting::Name => Row { text: Some(self.settings.name.clone()), ..row("Your name", Vec::new(), 0) },
            Setting::Hello => Row { text: Some(lang::tr("Preview").into()), ..row("Preview greeting", Vec::new(), 0) },
            Setting::Tool(index) => {
                let (_, _, name, _) = panel::TOOLS.get(index)?;
                let on = !self.settings.hidden.iter().any(|hidden| hidden == name);
                row(name, vec!["Off", "On"], usize::from(on))
            }
            Setting::App => {
                let program = self.front_program.as_ref()?;
                let rule = self.settings.rule(program);
                row(program, rule.labels(), rule.chosen())
            }
            Setting::BackUp => row("Back up now", Vec::new(), 0),
            Setting::Restore => {
                let newest = system::documents().and_then(|folder| backup::newest(&folder.join(BACKUPS)));
                let text =
                    if self.sure { "Click again to restore".into() } else { newest.unwrap_or("None yet".into()) };
                Row { text: Some(lang::tr(&text).into()), ..row("Restore the last backup", Vec::new(), 0) }
            }
            _ => {
                let name = FIELDS.iter().find(|(field, ..)| *field == setting)?.3;
                let mut settings = self.settings.clone();
                let field = settings.field(setting)?;
                row(name, field.labels(), field.chosen())
            }
        })
    }

    fn call_me(&mut self, name: &str) {
        // One line of the file, and short enough for the notch.
        self.settings.name = name.chars().filter(|c| !c.is_control()).take(30).collect();
        let saved = self.settings.save();
        self.report_save(saved);
    }

    fn change(&mut self, setting: Setting) {
        if let Some(row) = self.row(setting) {
            self.choose(setting, row.next());
        }
    }

    fn choose(&mut self, setting: Setting, index: usize) {
        let sure = std::mem::take(&mut self.sure);
        if let Some(field) = self.settings.field(setting) {
            field.choose(index);
        }
        match setting {
            Setting::Eyes | Setting::Pet => self.eyes = Eyes::new(system::now()),
            Setting::Friend => {
                (self.settings.eyes, self.settings.pet) = (index != 2, index == 1);
                self.eyes = Eyes::waking(system::now());
            }
            Setting::Degrees => {
                let saved = self.weather.set_fahrenheit(index == 1);
                return self.report_save(saved);
            }
            Setting::Hello => return self.say_hello(),
            Setting::Keys => set_keys(self.window, self.settings.keys),
            Setting::Shape | Setting::Size | Setting::Display => self.display_changed(),
            Setting::ScreenTime => self.count_screen_time(),
            Setting::Language => lang::set(self.settings.language),
            Setting::Lyrics => {
                self.media.report_positions(self.settings.lyrics);
                self.lyrics.forget();
                self.follow_lyrics();
            }
            Setting::Music if !self.settings.music => self.activities.clear("media"),
            Setting::Forget if self.settings.forget == Forget::Off => self.clips.clear_all(),
            Setting::Autostart => {
                if autostart::set(index == 1).is_err() {
                    self.show("settings", icon::ALERT, "Windows refused", Priority::Notice, Some(NOTICE));
                }
                self.autostart = autostart::is_on();
                return;
            }
            Setting::Tool(tool) => {
                if let Some((_, _, name, _)) = panel::TOOLS.get(tool) {
                    self.settings.hidden.retain(|hidden| hidden != name);
                    if index == 0 {
                        self.settings.hidden.push((*name).into());
                    }
                }
            }
            Setting::App => {
                if let (Some(program), Some((rule, ..))) = (&self.front_program, AppRule::ALL.get(index)) {
                    self.settings.set_rule(program, *rule);
                }
            }
            Setting::BackUp => {
                self.save_everything();
                let saved = self.back_up("");
                let text = if saved.is_ok() { "Saved in Documents" } else { "Could not save" };
                return self.show("backup", icon::CHECK, text, Priority::Notice, Some(DEVICE));
            }
            Setting::Restore if !sure => {
                self.sure = true;
                return;
            }
            Setting::Restore => return self.restore(),
            _ => {}
        }
        let saved = self.settings.save();
        self.report_save(saved);
    }

    fn save_everything(&mut self) {
        self.save_typed();
        self.count_screen_time();
        self.save_screen_time();
        let saved = self.settings.save();
        self.report_save(saved);
    }

    fn back_up(&self, kind: &str) -> std::io::Result<PathBuf> {
        let folder = system::documents().ok_or(std::io::ErrorKind::NotFound)?.join(BACKUPS);
        let minute = system::local_minutes().rem_euclid(24 * 60);
        let name = format!("{} {:02}{:02}{kind}", system::file_date(), minute / 60, minute % 60);
        backup::save(&store::folder()?, &folder, &name)
    }

    fn back_up_weekly(&mut self) {
        let Some(folder) = system::documents().filter(|_| self.settings.weekly_backup) else { return };
        let folder = folder.join(BACKUPS);
        let day = |name: String| {
            let mut date = name.get(..10)?.split('-').map(str::parse);
            Some(dates::from_civil(date.next()?.ok()?, date.next()?.ok()?, date.next()?.ok()?))
        };
        let today = system::local_minutes().div_euclid(24 * 60);
        if backup::newest(&folder).and_then(day).is_none_or(|last| today - last >= backup::WEEK) {
            let saved = self.back_up(" weekly").and_then(|_| backup::tidy(&folder));
            self.report_save(saved);
        }
    }

    /// Everything is read again by starting again.
    fn restore(&mut self) {
        self.save_everything();
        let restored = (|| {
            let folder = system::documents().ok_or(std::io::ErrorKind::NotFound)?.join(BACKUPS);
            let newest = backup::newest(&folder).ok_or(std::io::ErrorKind::NotFound)?;
            backup::restore(&store::folder()?, &folder, &newest)?;
            std::process::Command::new(std::env::current_exe()?).arg("--after").spawn()
        })();
        if restored.is_err() {
            return self.show("backup", icon::ALERT, "No backup to restore", Priority::Notice, Some(DEVICE));
        }
        self.restored = true;
        unsafe {
            let _ = PostMessageW(Some(self.window), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

extern "system" fn on_monitor(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> windows::core::BOOL {
    // SAFETY: `place` passes its own list, which outlives the call.
    unsafe { (*(list.0 as *mut Vec<HMONITOR>)).push(monitor) };
    TRUE
}

/// Scale, middle and top edge of the notch on the display it belongs on.
fn set_keys(window: HWND, keys: Keys) {
    let (with, key) = match keys {
        Keys::WinAltN => (MOD_WIN | MOD_ALT, u32::from(b'N')),
        Keys::CtrlAltN => (MOD_CONTROL | MOD_ALT, u32::from(b'N')),
        Keys::CtrlShiftSpace => (MOD_CONTROL | MOD_SHIFT, u32::from(b' ')),
        Keys::Off => Default::default(),
    };
    unsafe {
        let _ = UnregisterHotKey(Some(window), HOTKEY);
        if keys != Keys::Off {
            let _ = RegisterHotKey(Some(window), HOTKEY, with | MOD_NOREPEAT, key);
        }
    }
}

fn place(settings: &Settings) -> (f32, i32, i32) {
    unsafe {
        let main = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut others = Vec::<HMONITOR>::new();
        let _ = EnumDisplayMonitors(None, None, Some(on_monitor), LPARAM(&raw mut others as isize));
        others.retain(|monitor| *monitor != main);
        // A display that is not there now leaves the notch on the main one.
        let monitor = match settings.display {
            Display::Main => None,
            Display::Second => others.first(),
            Display::Third => others.get(1),
        };
        let monitor = *monitor.unwrap_or(&main);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dpi, mut dpi_y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        let scale = dpi as f32 / 96.0 * settings.size.factor();
        let gap = if settings.shape == Shape::Pill { render::FLOAT * scale } else { 0.0 };
        (scale, (info.rcMonitor.left + info.rcMonitor.right) / 2, info.rcMonitor.top + gap as i32)
    }
}

/// Runs its own message loop, so the app must not be borrowed here.
fn show_menu(window: HWND) {
    let mut eyes = false;
    with_app(|app| eyes = app.settings.eyes);
    let choice = unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let checked = if eyes { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING, MENU_OPEN, w!("Open the notch\tWin+Alt+N"));
        let _ = AppendMenuW(menu, MF_STRING | checked, MENU_EYES, w!("Eyes"));
        let _ = AppendMenuW(menu, MF_STRING, MENU_SETTINGS, w!("All settings"));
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
        MENU_OPEN => with_app(App::summon),
        MENU_EYES => with_app(|app| {
            app.change(Setting::Eyes);
            app.wake();
        }),
        MENU_SETTINGS => unsafe {
            let _ = PostMessageW(Some(window), WM_SETTINGS, WPARAM(0), LPARAM(0));
        },
        MENU_QUIT => unsafe {
            let _ = DestroyWindow(window);
        },
        _ => {}
    }
}

/// Sends the window a message from any thread.
fn notifier(window: HWND, message: u32) -> impl Fn() + Send + Sync + 'static {
    let window = window.0 as usize;
    move || unsafe {
        let _ = PostMessageW(Some(HWND(window as *mut _)), message, WPARAM(0), LPARAM(0));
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
        WM_MOUSEMOVE => {
            let mut file = None;
            with_app(|app| {
                app.pointer_moved(app.point(lparam));
                // The button may have been let go somewhere else.
                if wparam.0 as u32 & MK_LBUTTON.0 == 0 {
                    app.pressed = None;
                }
                if !app.slide(app.point(lparam).0) {
                    file = app.dragged(app.point(lparam));
                }
            });
            // Runs its own message loop until the file is let go.
            if let Some(file) = file {
                let _ = shelf::drag(window, &file);
            }
        }
        WM_LBUTTONDOWN => with_app(|app| {
            app.pressed = Some(app.point(lparam));
            app.slide(app.point(lparam).0);
        }),
        WM_LBUTTONUP => with_app(|app| {
            app.pressed = None;
            app.click(app.point(lparam));
        }),
        WM_DROPFILES => {
            let files = shelf::dropped(HDROP(wparam.0 as *mut _));
            with_app(|app| app.dropped(files));
        }
        WM_MOUSEWHEEL => with_app(|app| app.wheel((wparam.0 >> 16) as i16 > 0)),
        WM_CLIPBOARDUPDATE => with_app(App::clipboard_changed),
        WM_MEDIA_CHANGED => with_app(App::media_changed),
        WM_SIGNAL => with_app(App::signalled),
        WM_NET => with_app(App::downloaded),
        WM_WORK => with_app(App::worked),
        WM_SETTINGS => {
            if window::open().is_err() {
                warn("The settings window could not be opened.");
            }
        }
        WM_POWERBROADCAST => {
            power_broadcast(wparam, lparam);
            return LRESULT(1);
        }
        WM_MOUSELEAVE => with_app(App::pointer_left),
        WM_DISPLAYCHANGE | WM_DPICHANGED => with_app(App::display_changed),
        WM_TIMECHANGE => with_app(App::wake),
        WM_RBUTTONUP => show_menu(window),
        WM_CHAR => with_app(|app| app.typed(wparam.0 as u16)),
        WM_KEYDOWN => with_app(|app| app.key(VIRTUAL_KEY(wparam.0 as u16))),
        WM_ACTIVATE if wparam.0 as u16 == WA_INACTIVE as u16 => with_app(App::focus_lost),
        WM_HOTKEY => with_app(App::summon_with_keys),
        WM_TRAY => match lparam.0 as u32 {
            WM_LBUTTONUP => with_app(App::summon),
            WM_RBUTTONUP => show_menu(window),
            _ => {}
        },
        WM_DESTROY => unsafe {
            with_app(App::quit);
            let _ = RemoveClipboardFormatListener(window);
            tray::remove(window);
            PostQuitMessage(0);
        },
        // Explorer restarted, and forgot the icon.
        _ if message == TASKBAR_CREATED.get() => {
            let _ = tray::add(window, WM_TRAY);
        }
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

fn power_broadcast(wparam: WPARAM, lparam: LPARAM) {
    if wparam.0 as u32 == PBT_APMPOWERSTATUSCHANGE {
        with_app(App::power_changed);
    }
    if let sleeping @ (PBT_APMSUSPEND | PBT_APMRESUMESUSPEND) = wparam.0 as u32 {
        with_app(|app| app.screen_changed(sleeping == PBT_APMRESUMESUSPEND));
    }
    if wparam.0 as u32 == PBT_POWERSETTINGCHANGE {
        // SAFETY: Windows passes this structure with this message.
        let Some(setting) = (unsafe { (lparam.0 as *const POWERBROADCAST_SETTING).as_ref() }) else { return };
        if setting.PowerSetting == GUID_CONSOLE_DISPLAY_STATE {
            with_app(|app| app.screen_changed(setting.Data[0] != 0));
        }
        if setting.PowerSetting == GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS {
            with_app(|app| app.brightness_changed(setting.Data[0].into()));
        }
    }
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

fn run(after: bool) -> Result<()> {
    unsafe {
        let single = CreateMutexW(None, true, w!("WinNotch.SingleInstance"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // After restoring a backup, the old one is still closing.
            if !after || WaitForSingleObject(single, 5000) == WAIT_TIMEOUT {
                return Ok(());
            }
        }
        // Dragging files needs it.
        OleInitialize(None)?;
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
        DragAcceptFiles(window, true);
        AddClipboardFormatListener(window)?;
        TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        // Fails when signing in before the taskbar exists; TaskbarCreated tries again.
        let _ = tray::add(window, WM_TRAY);
        let _ =
            RegisterPowerSettingNotification(window.into(), &GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE);
        // The brightness keys are handled by the laptop, so this is how to hear about them.
        let _ = RegisterPowerSettingNotification(
            window.into(),
            &GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS,
            DEVICE_NOTIFY_WINDOW_HANDLE,
        );
        // Another app may own the shortcut; the tray icon still works.
        with_app(|app| set_keys(window, app.settings.keys));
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
        // Everything is saved. Windows may still be calling us on its own threads about music or
        // devices, and waiting for normal clean-up while it does sometimes ended in an error.
        let _ = TerminateProcess(GetCurrentProcess(), 0);
    }
    Ok(())
}

fn main() {
    let argument = std::env::args().nth(1).unwrap_or_default();
    // The download has this name, so opening it installs. Browsers may add a number to it.
    let program = std::env::current_exe().unwrap_or_default();
    let download = program.file_stem().is_some_and(|name| name.to_string_lossy().starts_with("WinNotch-Setup"));
    let argument = if download && argument.is_empty() { "--install".into() } else { argument };
    let (result, doing) = match argument.as_str() {
        "--install" => (setup::install(), "be installed"),
        "--uninstall" => (setup::uninstall(), "be removed"),
        argument => (run(argument == "--after"), "start"),
    };
    if let Err(error) = result {
        warn(&format!("WinNotch could not {doing}: {}", error.message()));
    }
}
