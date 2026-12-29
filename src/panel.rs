//! What the open notch contains, as a flat list the renderer draws and clicks are matched against.

use windows::Win32::UI::Input::KeyboardAndMouse::*;

use crate::{
    business, calendar, clocks, convert,
    editor::Editor,
    lang::tr,
    links,
    media::{Command, Track},
    notes,
    settings::{Accent, EyeStyle, Kind, Page, Setting, Shape, Theme, Visibility},
    shelf, units, weather,
};

/// Left, top, right, bottom, at 100% scale.
pub type Area = (f32, f32, f32, f32);

pub const WIDTH: f32 = 440.0;
pub const HEIGHT: f32 = 240.0;
/// Rows that fit above a button, and without one.
pub const ROWS: usize = 4;
pub const TALL_ROWS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tab {
    Home,
    Media,
    Timer,
    Clipboard,
    Tools,
    Settings,
    Notes,
    Links,
    Shelf,
    Calendar,
    Clocks,
    Units,
    ScreenTime,
    Monitor,
    Sounds,
    Message,
    Weather,
    Transfer,
    Convert,
    Usage,
    Visitors,
    Revenue,
    Welcome,
}

const TABS: [(Tab, &str); 6] = [
    (Tab::Home, "\u{E80F}"),
    (Tab::Media, icon::MEDIA),
    (Tab::Timer, icon::TIMER),
    (Tab::Clipboard, icon::CLIPBOARD),
    (Tab::Tools, "\u{E71D}"),
    (Tab::Settings, "\u{E713}"),
];

/// Everything reached from the tools page, and what it is for.
pub const TOOLS: &[(Tab, &str, &str, &str)] = &[
    (Tab::Notes, "\u{E70B}", "Notes", "Short notes, saved on this PC."),
    (Tab::Calendar, icon::CALENDAR, "Calendar", "Your own events, with reminders."),
    (Tab::Shelf, "\u{E8B7}", "Shelf", "Files you dropped on the notch."),
    (Tab::Links, "\u{E71B}", "Links", "Pages you open often."),
    (Tab::Clocks, "\u{E909}", "Clocks", "The time in other places."),
    (Tab::Units, "\u{E8EF}", "Units", "Lengths, weights, currencies and more."),
    (Tab::ScreenTime, "\u{E7F4}", "Screen time", "How long you used each program today."),
    (Tab::Monitor, icon::MONITOR, "System", "Processor, memory, disk and network."),
    (Tab::Sounds, "\u{EC4F}", "Sounds", "Rain, waves and noise to work with."),
    (Tab::Message, icon::MESSAGE, "Message", "A line of your own on the notch."),
    (Tab::Weather, "\u{E706}", "Weather", "Now and the next days, from open-meteo.com."),
    (Tab::Transfer, "\u{E8EA}", "Phone", "Send files to and from a phone nearby."),
    (Tab::Convert, "\u{E91B}", "Pictures", "Change the format or size of pictures."),
    (Tab::Usage, "\u{E943}", "AI usage", "Tokens used by Claude Code and Codex."),
    (Tab::Visitors, "\u{E774}", "Visitors", "Numbers from your Plausible account."),
    (Tab::Revenue, "\u{E8C7}", "Sales", "Numbers from your Stripe account."),
];

/// Glyphs in the Segoe MDL2 Assets font.
pub mod icon {
    pub const MEDIA: &str = "\u{E8D6}";
    pub const TIMER: &str = "\u{E916}";
    // In colour, for short messages.
    pub const COPY: &str = "\u{1F4CB}";
    pub const SOUND: &str = "\u{1F50A}";
    pub const SILENT: &str = "\u{1F507}";
    pub const LIGHT: &str = "\u{1F506}";
    pub const CHARGING: &str = "\u{1F50B}";
    pub const CLIPBOARD: &str = "\u{E8C8}";
    pub const LYRICS: &str = "\u{E90B}";
    pub const BRIGHTNESS: &str = "\u{E706}";
    pub const PREVIOUS: &str = "\u{E892}";
    pub const PLAY: &str = "\u{E768}";
    pub const PAUSE: &str = "\u{E769}";
    pub const NEXT: &str = "\u{E893}";
    pub const CALENDAR: &str = "\u{E787}";
    pub const BACK: &str = "\u{E76B}";
    pub const FORWARD: &str = "\u{E76C}";
    pub const CHECK: &str = "\u{E73E}";
    pub const MONITOR: &str = "\u{E9D9}";
    pub const MESSAGE: &str = "\u{E8BD}";
    pub const WATER: &str = "\u{EB42}";
    pub const PIN: &str = "\u{E718}";
    pub const CLOSE: &str = "\u{E711}";
    pub const ALERT: &str = "\u{E7BA}";
    pub const VOLUME: &str = "\u{E767}";
    pub const MUTED: &str = "\u{E74F}";
    pub const BATTERY: &str = "\u{E83F}";
    pub const LOW: &str = "\u{E851}";
    pub const ONLINE: &str = "\u{E774}";
    pub const OFFLINE: &str = "\u{F384}";
    pub const HELLO: &str = "\u{E76E}";
    pub const BLUETOOTH: &str = "\u{E702}";
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Open(Tab),
    StartTimer(u64),
    CancelTimer,
    Focus,
    Stopwatch,
    Water,
    ScreenLimit,
    Sound(usize),
    StopSounds,
    ShowMessage,
    Lyrics,
    Weather(weather::Act),
    /// Start or stop.
    Transfer,
    Convert(convert::Act),
    Visitors(business::Act),
    Revenue(business::Act),
    Copy(usize),
    PinCopy(usize),
    ClearClipboard,
    Media(Command),
    /// Sliders: where they were touched is the new level.
    Volume,
    Brightness,
    Mute,
    Change(Setting),
    AllSettings,
    /// In the settings window.
    Page(Page),
    /// One of the values of a setting.
    Choose(Setting, usize),
    Find,
    Minimize,
    Close,
    Visit(&'static str),
    /// Start typing in the field.
    Type,
    Note(notes::Act),
    Link(links::Act),
    Shelf(shelf::Act),
    Calendar(calendar::Act),
    Clock(clocks::Act),
    Unit(units::Act),
}

/// One setting, as the user sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub setting: Setting,
    pub name: String,
    pub labels: Vec<&'static str>,
    pub chosen: usize,
    /// Shown instead of the chosen label.
    pub text: Option<String>,
}

/// The tabs in a row, for which way to slide.
pub fn place(tab: Tab) -> usize {
    TABS.iter().position(|(other, _)| *other == tab).unwrap_or(4)
}

/// Where the cover of a song is.
pub const COVER: Area = (24.0, 50.0, 80.0, 106.0);

/// Where the tabs end and a page begins.
pub const HEADER: f32 = 44.0;

impl Row {
    pub fn value(&self) -> String {
        let label = || self.labels.get(self.chosen).map(|label| tr(label).to_owned());
        self.text.clone().or_else(label).unwrap_or_default()
    }

    pub fn next(&self) -> usize {
        (self.chosen + 1) % self.labels.len().max(1)
    }

    pub fn is_switch(&self) -> bool {
        self.labels == ["Off", "On"]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    Heading,
    Body,
    Muted,
    Button,
    Icon,
    /// The icon of the tab being shown.
    IconOn,
    Row,
    /// The current value, at the right of a row.
    Value,
    /// An icon at the right of a row.
    RowIcon,
    /// A row that is not a button.
    Line,
    /// Plain text at the left.
    Name,
    /// The name of a page of the settings window.
    Big,
    /// Smaller text that explains, over several lines.
    Note,
    /// The name of a setting, or a title next to a picture.
    Label,
    /// Less important, below a `Label`.
    Under,
    Toggle(bool),
    /// The name of a group of settings.
    Section,
    /// Behind the list of pages.
    Pane,
    /// Words that open something.
    Link,
    /// A button in the corner of the window.
    Corner,
    /// A coloured tile with a glyph.
    Badge(usize),
    /// Behind a set of choices, one of the choices, and a choice that opens a list.
    Groove,
    Segment(bool),
    Drop,
    /// Something to choose by its picture, and whether it is chosen.
    Option(bool),
    /// The name under such a picture.
    Caption,
    Divider,
    /// Pictures of what a choice looks like.
    Eyes(EyeStyle),
    Portrait(Kind),
    Outline(Shape),
    Shown(Visibility),
    Paint(Theme),
    Swatch(Accent),
    /// The notch as it is set up now.
    Stage,
    /// A page in the list of pages, and the one being shown.
    Plain,
    Chosen,
    /// At the right of a row.
    Switch(bool),
    Small,
    /// A date in the month view.
    Day {
        selected: bool,
        today: bool,
        marked: bool,
    },
    /// A large button with room for a glyph above its name.
    Tile,
    Glyph,
    GlyphOff,
    Emoji,
    EmojiSmall,
    /// A clock with hands: hours and minutes, each a part of a full turn.
    Dial(f32, f32),
    /// A square of cells for a camera to read, 1 for dark.
    Code,
    /// A plain background.
    Card,
    /// A row filled up to this level, from 0 to 1.
    Meter(f32),
    /// The same, standing up.
    Column(f32),
    /// A line with a knob, from 0 to 1.
    Slider(f32),
    /// Text being edited, with the caret before this unit while typing.
    Field {
        lines: bool,
        caret: Option<u32>,
    },
    /// What a field is for, until something is typed.
    Hint {
        lines: bool,
        caret: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub area: Area,
    pub look: Look,
    pub text: String,
    pub action: Option<Action>,
}

pub struct View<'a> {
    pub tab: Tab,
    pub eyes: bool,
    pub time: &'a str,
    pub date: &'a str,
    /// Hands instead of digits.
    pub dial: Option<(f32, f32)>,
    pub track: Option<&'a Track>,
    /// The line being sung, when lyrics are on.
    pub lyrics: Option<&'a str>,
    /// From 0 to 1, and whether it is muted.
    pub volume: Option<(f32, bool)>,
    pub brightness: Option<f32>,
    pub countdown: &'a str,
    pub focus: bool,
    pub stopwatch: Option<&'a str>,
    pub stopwatch_runs: bool,
    pub water: &'a str,
    pub clips: &'a [String],
    /// How many of them are pinned; those come first.
    pub pinned: usize,
    /// Names of the tools that are not wanted.
    pub hidden: &'a [String],
    pub settings: &'a [Row],
    /// Index of the first row shown.
    pub scroll: usize,
}

pub fn items(view: &View) -> Vec<Item> {
    let mut list = Vec::new();
    for (area, (tab, icon)) in row(TABS.len(), 36.0, 8.0, 30.0).zip(TABS) {
        let inside = tab == Tab::Tools && TOOLS.iter().any(|(tool, ..)| *tool == view.tab);
        let look = if tab == view.tab || inside { Look::IconOn } else { Look::Icon };
        list.push(button(area, look, icon, Action::Open(tab)));
    }
    match view.tab {
        Tab::Home => {
            let top = if view.eyes { 144.0 } else { 90.0 };
            match view.dial {
                Some((hours, minutes)) => {
                    let area = (WIDTH / 2.0 - 24.0, top, WIDTH / 2.0 + 24.0, top + 48.0);
                    list.push(Item { area, look: Look::Dial(hours, minutes), text: String::new(), action: None });
                }
                None => list.push(label(top, 48.0, Look::Heading, view.time)),
            }
            list.push(label(top + 48.0, 26.0, Look::Muted, view.date));
        }
        Tab::Media => {
            match view.track {
                None => list.push(label(72.0, 40.0, Look::Muted, "Nothing playing")),
                Some(track) => {
                    // Next to the cover, when there is one.
                    let left = if track.cover.is_some() { COVER.2 + 4.0 } else { 8.0 };
                    let beside = |top: f32, height: f32, look, text: &str| {
                        let area = (left + 8.0, top, WIDTH - 62.0, top + height);
                        Item { area, look, text: text.into(), action: None }
                    };
                    list.push(beside(54.0, 26.0, Look::Label, &track.title));
                    list.push(beside(78.0, 24.0, Look::Under, view.lyrics.unwrap_or(&track.artist)));
                    let look = if view.lyrics.is_some() { Look::IconOn } else { Look::Icon };
                    list.push(button((WIDTH - 52.0, 60.0, WIDTH - 16.0, 94.0), look, icon::LYRICS, Action::Lyrics));
                    let toggle = if track.playing { icon::PAUSE } else { icon::PLAY };
                    let buttons = [
                        (icon::PREVIOUS, Command::Previous),
                        (toggle, Command::PlayPause),
                        (icon::NEXT, Command::Next),
                    ];
                    for (area, (icon, command)) in row(3, 48.0, 114.0, 34.0).zip(buttons) {
                        list.push(button(area, Look::Icon, icon, Action::Media(command)));
                    }
                }
            }
            let mut slider = |top: f32, level: f32, action| {
                list.push(button((60.0, top, WIDTH - 72.0, top + 30.0), Look::Slider(level), "", action));
                let area = (WIDTH - 72.0, top, WIDTH - 8.0, top + 30.0);
                list.push(Item { area, look: Look::Value, text: format!("{:.0}%", level * 100.0), action: None });
            };
            if let Some((level, muted)) = view.volume {
                slider(160.0, if muted { 0.0 } else { level }, Action::Volume);
            }
            if let Some(level) = view.brightness {
                slider(196.0, level, Action::Brightness);
                let area = (16.0, 196.0, 52.0, 226.0);
                list.push(Item { area, look: Look::Glyph, text: icon::BRIGHTNESS.into(), action: None });
            }
            if let Some((_, muted)) = view.volume {
                let (look, icon) = if muted { (Look::IconOn, icon::MUTED) } else { (Look::Icon, icon::VOLUME) };
                list.push(button((16.0, 160.0, 52.0, 190.0), look, icon, Action::Mute));
            }
        }
        Tab::Timer => {
            list.push(label(72.0, 60.0, Look::Heading, view.stopwatch.unwrap_or(view.countdown)));
            for (area, minutes) in row(5, 70.0, 152.0, 34.0).zip([1, 5, 10, 25]) {
                list.push(button(area, Look::Button, &format!("{minutes} min"), Action::StartTimer(minutes)));
            }
            if let Some(area) = row(5, 70.0, 152.0, 34.0).last() {
                list.push(button(area, Look::Button, "Cancel", Action::CancelTimer));
            }
            let focus = if view.focus { "Focus: on" } else { "Focus" };
            let stopwatch = match view.stopwatch {
                Some(_) if view.stopwatch_runs => "Pause",
                Some(_) => "Continue",
                None => "Stopwatch",
            };
            let more = [(focus, Action::Focus), (stopwatch, Action::Stopwatch), (view.water, Action::Water)];
            for (area, (text, action)) in row(3, 122.0, 194.0, 34.0).zip(more) {
                list.push(button(area, Look::Button, text, action));
            }
        }
        Tab::Clipboard if view.clips.is_empty() => {
            list.push(label(110.0, 40.0, Look::Muted, "Text you copy shows up here"));
        }
        Tab::Clipboard => {
            for (row, (index, text)) in view.clips.iter().enumerate().skip(view.scroll).take(ROWS).enumerate() {
                let (left, top, right, bottom) = row_area(row);
                let look = if index < view.pinned { Look::IconOn } else { Look::Icon };
                list.push(button((left, top, right - 42.0, bottom), Look::Row, &first_line(text), Action::Copy(index)));
                list.push(button((right - 36.0, top, right, bottom), look, icon::PIN, Action::PinCopy(index)));
            }
            list.push(button(
                (WIDTH - 86.0, 196.0, WIDTH - 16.0, 226.0),
                Look::Button,
                "Clear",
                Action::ClearClipboard,
            ));
        }
        Tab::Settings => {
            for (index, row) in view.settings.iter().take(ROWS).enumerate() {
                let area = row_area(index);
                let look = if row.is_switch() { Look::Switch(row.chosen == 1) } else { Look::Value };
                list.push(button(area, Look::Row, &row.name, Action::Change(row.setting)));
                list.push(Item { area, look, text: row.value(), action: None });
            }
            list.push(button(row_area(ROWS), Look::Button, "All settings", Action::AllSettings));
        }
        Tab::Welcome => {
            list.push(label(92.0, 30.0, Look::Body, "Welcome to WinNotch"));
            for (row, line) in [
                "Point at the top of the screen to open it.",
                "Win+Alt+N opens it from the keyboard.",
                "Drop files on it to keep them at hand.",
            ]
            .into_iter()
            .enumerate()
            {
                list.push(label(120.0 + row as f32 * 22.0, 22.0, Look::Small, line));
            }
            for (area, (text, action)) in row(2, 130.0, 196.0, 32.0)
                .zip([("All settings", Action::AllSettings), ("Start", Action::Open(Tab::Home))])
            {
                list.push(button(area, Look::Button, text, action));
            }
        }
        Tab::Tools => {
            let shown = TOOLS.iter().filter(|(.., name, _)| !view.hidden.iter().any(|hidden| hidden == name));
            for (index, (tab, icon, name, _)) in shown.enumerate() {
                let (left, top) = (16.0 + (index % 5) as f32 * 83.0, 48.0 + (index / 5) as f32 * 47.0);
                list.push(button((left, top, left + 76.0, top + 43.0), Look::Tile, name, Action::Open(*tab)));
                let area = (left, top + 3.0, left + 76.0, top + 25.0);
                list.push(Item { area, look: Look::Glyph, text: (*icon).into(), action: None });
            }
        }
        // Drawn by the tool itself.
        _ => {}
    }
    list
}

pub fn field(top: f32, bottom: f32, editor: &Editor, typing: bool, hint: &str) -> Item {
    let lines = editor.has_lines();
    let (look, text) = if editor.text().is_empty() {
        (Look::Hint { lines, caret: typing }, hint)
    } else {
        (Look::Field { lines, caret: typing.then(|| editor.caret()) }, editor.text())
    };
    button((16.0, top, WIDTH - 16.0, bottom), look, text, Action::Type)
}

/// Enough of the text to fill a row.
pub fn first_line(text: &str) -> String {
    let words = text.split_whitespace().flat_map(|word| [word, " "]);
    let line: String = words.flat_map(str::chars).take(80).collect();
    line.trim_end().into()
}

pub fn row_area(row: usize) -> Area {
    let top = 48.0 + row as f32 * 36.0;
    (16.0, top, WIDTH - 16.0, top + 32.0)
}

/// The knob stays inside the slider, so it does not reach the ends.
const KNOB: f32 = 7.0;

/// Where the knob is on a slider.
pub fn knob((left, _, right, _): Area, level: f32) -> f32 {
    left + KNOB + (right - left - 2.0 * KNOB) * level.clamp(0.0, 1.0)
}

/// The level at this place on a slider.
pub fn level_at((left, _, right, _): Area, x: f32) -> f32 {
    ((x - left - KNOB) / (right - left - 2.0 * KNOB)).clamp(0.0, 1.0)
}

/// Index of the clickable item at this point.
pub fn hit(items: &[Item], (x, y): (f32, f32)) -> Option<usize> {
    items.iter().position(|item| {
        let (left, top, right, bottom) = item.area;
        item.action.is_some() && x >= left && x < right && y >= top && y < bottom
    })
}

/// Where a key takes the keyboard from `current`, among what can be pressed.
pub fn next_item(items: &[Item], current: Option<usize>, key: VIRTUAL_KEY, back: bool) -> Option<usize> {
    let all: Vec<usize> = (0..items.len()).filter(|&index| items[index].action.is_some()).collect();
    let at = current.and_then(|current| all.iter().position(|&index| index == current));
    let Some(at) = at else { return all.first().copied() };
    let step = |forward| {
        let count = all.len();
        Some(all[(at + if forward { 1 } else { count - 1 }) % count])
    };
    let from = items[all[at]].area;
    let nearest = |inside: fn(f32) -> bool| {
        let distance = |index: &usize| {
            let to = items[*index].area;
            (to.1 - from.1).abs() * 4.0 + ((to.0 + to.2) - (from.0 + from.2)).abs()
        };
        let there = all.iter().copied().filter(|&index| inside(items[index].area.1 - from.1));
        there.min_by(|a, b| distance(a).total_cmp(&distance(b)))
    };
    match key {
        VK_TAB => step(!back),
        VK_RIGHT => step(true),
        VK_LEFT => step(false),
        VK_DOWN => nearest(|down| down > 1.0),
        VK_UP => nearest(|down| down < -1.0),
        _ => None,
    }
}

/// What to call an item that only shows a glyph.
pub fn spoken(item: &Item) -> &str {
    match item.action {
        Some(Action::Open(Tab::Home)) => "Home",
        Some(Action::Open(Tab::Media)) => "Media",
        Some(Action::Open(Tab::Timer)) => "Timer",
        Some(Action::Open(Tab::Clipboard)) => "Clipboard",
        Some(Action::Open(Tab::Tools)) => "Tools",
        Some(Action::Open(Tab::Settings)) => "Settings",
        Some(Action::PinCopy(_)) => "Pin",
        Some(Action::Volume) => "Volume",
        Some(Action::Brightness) => "Brightness",
        Some(Action::Mute) => "Mute",
        Some(Action::Lyrics) => "Lyrics",
        Some(Action::Media(Command::Previous)) => "Previous",
        Some(Action::Media(Command::PlayPause)) => "Play or pause",
        Some(Action::Media(Command::Next)) => "Next",
        _ => &item.text,
    }
}

/// Evenly spaced areas, centred.
fn row(count: usize, width: f32, top: f32, height: f32) -> impl Iterator<Item = Area> {
    const GAP: f32 = 6.0;
    let start = (WIDTH - count as f32 * (width + GAP) + GAP) / 2.0;
    (0..count).map(move |i| {
        let left = start + i as f32 * (width + GAP);
        (left, top, left + width, top + height)
    })
}

pub fn label(top: f32, height: f32, look: Look, text: &str) -> Item {
    Item { area: (20.0, top, WIDTH - 20.0, top + height), look, text: text.into(), action: None }
}

pub fn button(area: Area, look: Look, text: &str, action: Action) -> Item {
    Item { area, look, text: text.into(), action: Some(action) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view<'a>(tab: Tab, clips: &'a [String], track: Option<&'a Track>) -> View<'a> {
        View {
            tab,
            eyes: true,
            time: "1:00",
            date: "today",
            dial: None,
            track,
            lyrics: Some("la"),
            volume: Some((0.5, false)),
            brightness: Some(0.5),
            countdown: "0:00",
            focus: false,
            stopwatch: None,
            stopwatch_runs: false,
            water: "",
            clips,
            pinned: 1,
            hidden: &[],
            settings: &[],
            scroll: 0,
        }
    }

    #[test]
    fn everything_fits_and_no_two_buttons_overlap() {
        let clips: Vec<String> = (0..20).map(|i| format!("clip {i}")).collect();
        let track = Track { title: "t".into(), artist: "a".into(), playing: true, started: 0, cover: None };
        for (tab, _) in TABS {
            let items = items(&view(tab, &clips, Some(&track)));
            let buttons: Vec<Area> = items.iter().filter(|i| i.action.is_some()).map(|i| i.area).collect();
            for (n, a) in buttons.iter().enumerate() {
                assert!(a.0 >= 0.0 && a.1 >= 0.0 && a.2 <= WIDTH && a.3 <= HEIGHT, "{tab:?} {a:?}");
                for b in &buttons[n + 1..] {
                    assert!(a.2 <= b.0 || b.2 <= a.0 || a.3 <= b.1 || b.3 <= a.1, "{tab:?} {a:?} {b:?}");
                }
            }
        }
    }

    #[test]
    fn scrolled_rows_copy_the_clip_they_show() {
        let clips: Vec<String> = (0..20).map(|i| format!("clip {i}")).collect();
        let mut view = view(Tab::Clipboard, &clips, None);
        view.scroll = 7;
        let items = items(&view);
        let first = &items[hit(&items, (100.0, 60.0)).unwrap()];
        assert_eq!((first.text.as_str(), first.action), ("clip 7", Some(Action::Copy(7))));
    }

    #[test]
    fn keys_reach_every_button_and_move_by_place() {
        let items = items(&view(Tab::Tools, &[], None));
        let buttons = items.iter().filter(|item| item.action.is_some()).count();
        let mut at = next_item(&items, None, VK_TAB, false);
        let first = at;
        for _ in 1..buttons {
            at = next_item(&items, at, VK_TAB, false);
            assert_ne!(at, first);
        }
        assert_eq!(next_item(&items, at, VK_TAB, false), first);
        assert_eq!(next_item(&items, first, VK_TAB, true), at);
        let named = |name| items.iter().position(|item| item.text == name);
        assert_eq!(next_item(&items, named("Calendar"), VK_DOWN, false), named("Screen time"));
        assert_eq!(next_item(&items, named("Screen time"), VK_UP, false), named("Calendar"));
        assert_eq!(next_item(&items, named("Sales"), VK_DOWN, false), None);
    }

    #[test]
    fn a_slider_takes_the_level_where_it_is_touched() {
        let area = (60.0, 0.0, 388.0, 30.0);
        for level in [0.0, 0.3, 1.0] {
            assert!((level_at(area, knob(area, level)) - level).abs() < 0.001);
        }
        assert_eq!((level_at(area, 0.0), level_at(area, 999.0)), (0.0, 1.0));
    }

    #[test]
    fn labels_are_not_clickable() {
        let items = items(&view(Tab::Home, &[], None));
        assert_eq!(hit(&items, (WIDTH / 2.0, 170.0)), None);
    }
}
