//! Preferences, saved as `name=value` lines.

use std::{collections::BTreeMap, io};

use crate::store;

const FILE: &str = "settings.txt";

/// A setting with a fixed list of values: how each is saved, and what the user reads.
pub trait Choice: Copy + PartialEq + 'static {
    const ALL: &'static [(Self, &'static str, &'static str)];

    fn index(self) -> usize {
        Self::ALL.iter().position(|(value, ..)| *value == self).unwrap_or(0)
    }
    fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()].0
    }
    fn saved(self) -> &'static str {
        Self::ALL[self.index()].1
    }
    fn label(self) -> &'static str {
        Self::ALL[self.index()].2
    }
    fn parse(text: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, saved, _)| *saved == text).map(|(value, ..)| *value)
    }
}

/// Any setting, whatever its type.
pub trait Pick {
    fn labels(&self) -> Vec<&'static str>;
    fn chosen(&self) -> usize;
    fn choose(&mut self, index: usize);
    fn stored(&self) -> &'static str;
    fn read(&mut self, text: &str);
}

impl<T: Choice> Pick for T {
    fn labels(&self) -> Vec<&'static str> {
        T::ALL.iter().map(|(.., label)| *label).collect()
    }
    fn chosen(&self) -> usize {
        Choice::index(*self)
    }
    fn choose(&mut self, index: usize) {
        *self = T::ALL.get(index).map_or(*self, |(value, ..)| *value);
    }
    fn stored(&self) -> &'static str {
        Choice::saved(*self)
    }
    fn read(&mut self, text: &str) {
        *self = T::parse(text).unwrap_or(*self);
    }
}

impl Choice for bool {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[(false, "false", "Off"), (true, "true", "On")];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Visibility {
    Smart,
    Always,
    Desktop,
    Minimal,
    Hidden,
}

impl Choice for Visibility {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Self::Smart, "smart", "Small over maximized apps"),
        (Self::Always, "always", "Always"),
        (Self::Desktop, "desktop", "Only on the desktop"),
        (Self::Minimal, "minimal", "Always small"),
        (Self::Hidden, "hidden", "Hidden"),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AppRule {
    Default,
    Always,
    Events,
    Hide,
}

impl Choice for AppRule {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Self::Default, "default", "As above"),
        (Self::Always, "always", "Always show"),
        (Self::Events, "events", "Alerts only"),
        (Self::Hide, "hide", "Hide"),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hover {
    Instant,
    Normal,
    Slow,
    Click,
}

impl Choice for Hover {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Self::Instant, "instant", "Point at it"),
        (Self::Normal, "normal", "Point briefly"),
        (Self::Slow, "slow", "Point and wait"),
        (Self::Click, "click", "Click"),
    ];
}

impl Hover {
    /// `None` when only a click opens the notch.
    pub fn delay(self) -> Option<u64> {
        match self {
            Self::Instant => Some(0),
            Self::Normal => Some(120),
            Self::Slow => Some(300),
            Self::Click => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Accent {
    Cyan,
    Green,
    Orange,
    Pink,
    Violet,
    White,
}

impl Choice for Accent {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Self::Cyan, "cyan", "Cyan"),
        (Self::Green, "green", "Green"),
        (Self::Orange, "orange", "Orange"),
        (Self::Pink, "pink", "Pink"),
        (Self::Violet, "violet", "Violet"),
        (Self::White, "white", "White"),
    ];
}

impl Accent {
    pub fn rgb(self) -> [f32; 3] {
        match self {
            Self::Cyan => [90.0, 220.0, 255.0],
            Self::Green => [110.0, 235.0, 150.0],
            Self::Orange => [255.0, 170.0, 80.0],
            Self::Pink => [255.0, 130.0, 185.0],
            Self::Violet => [180.0, 150.0, 255.0],
            Self::White => [240.0, 244.0, 250.0],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Theme {
    Black,
    Midnight,
    Ember,
    Forest,
    Violet,
    Rose,
    Light,
    Silver,
    Ivory,
    Glass,
}

impl Choice for Theme {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Self::Black, "black", "Black"),
        (Self::Midnight, "midnight", "Midnight blue"),
        (Self::Ember, "ember", "Ember"),
        (Self::Forest, "forest", "Forest"),
        (Self::Violet, "violet", "Violet"),
        (Self::Rose, "rose", "Rose"),
        (Self::Light, "light", "Light"),
        (Self::Silver, "silver", "Silver"),
        (Self::Ivory, "ivory", "Ivory"),
        (Self::Glass, "glass", "Liquid glass"),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Notch,
    Bar,
    Pill,
}

impl Choice for Shape {
    const ALL: &'static [(Self, &'static str, &'static str)] =
        &[(Self::Notch, "notch", "Notch"), (Self::Bar, "bar", "Line"), (Self::Pill, "pill", "Island")];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edge {
    Off,
    On,
    Moving,
    Two,
    Breathing,
    Charging,
}

impl Choice for Edge {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Self::Off, "off", "Off"),
        (Self::On, "on", "On"),
        (Self::Moving, "moving", "Moving"),
        (Self::Two, "two", "Two lights"),
        (Self::Breathing, "breathing", "Breathing"),
        (Self::Charging, "charging", "While charging"),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    Small,
    Normal,
    Large,
}

impl Choice for Size {
    const ALL: &'static [(Self, &'static str, &'static str)] =
        &[(Self::Small, "small", "Small"), (Self::Normal, "normal", "Normal"), (Self::Large, "large", "Large")];
}

impl Size {
    pub fn factor(self) -> f32 {
        match self {
            Self::Small => 0.85,
            Self::Normal => 1.0,
            Self::Large => 1.2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Display {
    Main,
    Second,
    Third,
}

impl Choice for Display {
    const ALL: &'static [(Self, &'static str, &'static str)] =
        &[(Self::Main, "main", "Main"), (Self::Second, "second", "Second"), (Self::Third, "third", "Third")];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Corners {
    Square,
    Normal,
    Round,
}

impl Choice for Corners {
    const ALL: &'static [(Self, &'static str, &'static str)] =
        &[(Self::Square, "square", "Square"), (Self::Normal, "normal", "Normal"), (Self::Round, "round", "Round")];
}

impl Corners {
    pub fn radius(self) -> f32 {
        match self {
            Self::Square => 5.0,
            Self::Normal => 14.0,
            Self::Round => 24.0,
        }
    }
}

/// How much of the background covers what is behind it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Opacity {
    Solid,
    High,
    Medium,
    Low,
}

impl Choice for Opacity {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Self::Solid, "solid", "Solid"),
        (Self::High, "high", "90%"),
        (Self::Medium, "medium", "75%"),
        (Self::Low, "low", "60%"),
    ];
}

impl Opacity {
    pub fn alpha(self) -> f32 {
        match self {
            Self::Solid => 1.0,
            Self::High => 0.9,
            Self::Medium => 0.75,
            Self::Low => 0.6,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EyeStyle {
    Pill,
    Round,
    Square,
    Wide,
    Toy,
    Amber,
    Cat,
}

impl Choice for EyeStyle {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Self::Pill, "pill", "Classic"),
        (Self::Toy, "toy", "Toy"),
        (Self::Amber, "amber", "Amber"),
        (Self::Cat, "cat", "Cat"),
        (Self::Round, "round", "Round"),
        (Self::Square, "square", "Square"),
        (Self::Wide, "wide", "Wide"),
    ];
}

/// When copied text is dropped from the history.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Forget {
    Never,
    Hour,
    Soon,
    Off,
}

impl Choice for Forget {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Self::Never, "never", "When WinNotch closes"),
        (Self::Hour, "hour", "After an hour"),
        (Self::Soon, "soon", "After 10 minutes"),
        (Self::Off, "off", "Keep no history"),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Clock {
    Windows,
    Twelve,
    Day,
}

impl Choice for Clock {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Self::Windows, "windows", "As Windows shows it"),
        (Self::Twelve, "12", "12 hours"),
        (Self::Day, "24", "24 hours"),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Language {
    Windows,
    English,
    German,
    Spanish,
    French,
    Italian,
    Portuguese,
    Dutch,
    Polish,
    Turkish,
    Russian,
    Ukrainian,
    Japanese,
    Korean,
    Chinese,
    Hindi,
}

impl Choice for Language {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Self::Windows, "auto", "As Windows"),
        (Self::English, "en", "English"),
        (Self::German, "de", "Deutsch"),
        (Self::Spanish, "es", "Español"),
        (Self::French, "fr", "Français"),
        (Self::Italian, "it", "Italiano"),
        (Self::Portuguese, "pt", "Português"),
        (Self::Dutch, "nl", "Nederlands"),
        (Self::Polish, "pl", "Polski"),
        (Self::Turkish, "tr", "Türkçe"),
        (Self::Russian, "ru", "Русский"),
        (Self::Ukrainian, "uk", "Українська"),
        (Self::Japanese, "ja", "日本語"),
        (Self::Korean, "ko", "한국어"),
        (Self::Chinese, "zh", "简体中文"),
        (Self::Hindi, "hi", "हिन्दी"),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EdgeSpeed {
    Slow,
    Normal,
    Fast,
}

impl Choice for EdgeSpeed {
    const ALL: &'static [(Self, &'static str, &'static str)] =
        &[(Self::Slow, "slow", "Slow"), (Self::Normal, "normal", "Normal"), (Self::Fast, "fast", "Fast")];
}

impl EdgeSpeed {
    /// Milliseconds to go round once.
    pub fn lap(self) -> u64 {
        match self {
            Self::Slow => 8000,
            Self::Normal => 4000,
            Self::Fast => 2000,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Bear,
    Cat,
    Dog,
    Bunny,
    Fox,
    Panda,
    Penguin,
}

impl Choice for Kind {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Self::Bear, "bear", "Bear"),
        (Self::Cat, "cat", "Cat"),
        (Self::Dog, "dog", "Dog"),
        (Self::Bunny, "bunny", "Bunny"),
        (Self::Fox, "fox", "Fox"),
        (Self::Panda, "panda", "Panda"),
        (Self::Penguin, "penguin", "Penguin"),
    ];
}

/// How often the pet says something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Talk {
    Never,
    Calm,
    Playful,
}

impl Choice for Talk {
    const ALL: &'static [(Self, &'static str, &'static str)] =
        &[(Self::Never, "never", "Never"), (Self::Calm, "calm", "Now and then"), (Self::Playful, "playful", "Often")];
}

impl Talk {
    pub fn minutes(self) -> u64 {
        match self {
            Self::Never => 0,
            Self::Calm => 60,
            Self::Playful => 15,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Every {
    Never,
    Half,
    Hour,
    Long,
    TwoHours,
}

impl Choice for Every {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Self::Never, "never", "Never"),
        (Self::Half, "30", "30 minutes"),
        (Self::Hour, "60", "Hour"),
        (Self::Long, "90", "90 minutes"),
        (Self::TwoHours, "120", "2 hours"),
    ];
}

impl Every {
    pub fn minutes(self) -> u64 {
        match self {
            Self::Never => 0,
            Self::Half => 30,
            Self::Hour => 60,
            Self::Long => 90,
            Self::TwoHours => 120,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Face {
    Digital,
    Analog,
}

impl Choice for Face {
    const ALL: &'static [(Self, &'static str, &'static str)] =
        &[(Self::Digital, "digital", "Digital"), (Self::Analog, "analog", "Analog")];
}

/// How the notch opens and closes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    Smooth,
    Bouncy,
    Quick,
    Still,
}

impl Choice for Motion {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Self::Smooth, "smooth", "Smooth"),
        (Self::Bouncy, "bouncy", "Bouncy"),
        (Self::Quick, "quick", "Quick"),
        (Self::Still, "still", "None"),
    ];
}

/// How wide the resting notch is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Width {
    Compact,
    Wide,
    Narrow,
    Fit,
}

impl Choice for Width {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Self::Compact, "compact", "Compact"),
        (Self::Wide, "wide", "Wide"),
        (Self::Narrow, "narrow", "Narrow"),
        (Self::Fit, "fit", "Automatic"),
    ];
}

/// Where the time and battery are on the resting notch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rest {
    Corners,
    Center,
}

impl Choice for Rest {
    const ALL: &'static [(Self, &'static str, &'static str)] =
        &[(Self::Corners, "corners", "Corners"), (Self::Center, "center", "Center")];
}

/// Opens the notch from anywhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Keys {
    WinAltN,
    CtrlAltN,
    CtrlShiftSpace,
    Off,
}

impl Choice for Keys {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Self::WinAltN, "win_alt_n", "Win+Alt+N"),
        (Self::CtrlAltN, "ctrl_alt_n", "Ctrl+Alt+N"),
        (Self::CtrlShiftSpace, "ctrl_shift_space", "Ctrl+Shift+Space"),
        (Self::Off, "off", "Off"),
    ];
}

/// A page of the settings window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    General,
    Look,
    Companion,
    Notch,
    Tools,
    Alerts,
    Privacy,
    Backup,
    About,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Setting {
    Visibility,
    Eyes,
    EyeStyle,
    Pet,
    Kind,
    OwnColours,
    Talk,
    Accent,
    Theme,
    Opacity,
    Outline,
    Corners,
    Shape,
    Edge,
    EdgeSpeed,
    Size,
    Display,
    Hover,
    Fullscreen,
    Events,
    GameStats,
    Music,
    Lyrics,
    Timers,
    ShowTime,
    ShowDate,
    Seconds,
    Face,
    Clock,
    Greetings,
    Festivals,
    Motion,
    TabMotion,
    Width,
    Rest,
    Keys,
    ShowBattery,
    Beside,
    Water,
    Breaks,
    ShowCopied,
    Language,
    ScreenTime,
    Forget,
    WeeklyBackup,
    Alert(Alert),
    /// Any text, unlike the others.
    Name,
    /// Whether a tool, by its place in the list, is on the tools page.
    Tool(usize),
    /// Eyes, a pet or neither.
    Friend,
    /// These are not saved in the settings file.
    Autostart,
    Degrees,
    Hello,
    /// The rule for the program in front.
    App,
    BackUp,
    Restore,
}

/// Every saved setting: its name in the file, its page, and what the user reads.
pub const FIELDS: &[(Setting, &str, Page, &str)] = &[
    (Setting::Language, "language", Page::General, "Language"),
    (Setting::Clock, "clock", Page::General, "Clock"),
    (Setting::Face, "face", Page::General, "Clock face"),
    (Setting::Keys, "keys", Page::General, "Shortcut"),
    (Setting::Theme, "theme", Page::Look, "Theme"),
    (Setting::Accent, "accent", Page::Look, "Colour"),
    (Setting::Eyes, "eyes", Page::Companion, "Eyes"),
    (Setting::EyeStyle, "eye_style", Page::Companion, "Eye style"),
    (Setting::Beside, "beside", Page::Companion, "Time next to the eyes"),
    (Setting::Pet, "pet", Page::Companion, "Pet instead of eyes"),
    (Setting::Kind, "kind", Page::Companion, "Which pet"),
    (Setting::OwnColours, "own_colours", Page::Companion, "Pet in its own colours"),
    (Setting::Talk, "talk", Page::Companion, "Pet talks"),
    (Setting::Opacity, "opacity", Page::Look, "Background"),
    (Setting::Outline, "outline", Page::Look, "Outline"),
    (Setting::Edge, "edge", Page::Look, "Edge light"),
    (Setting::EdgeSpeed, "edge_speed", Page::Look, "Edge light speed"),
    (Setting::Visibility, "visibility", Page::Notch, "Show the notch"),
    (Setting::Shape, "shape", Page::Notch, "Style"),
    (Setting::Corners, "corners", Page::Notch, "Corners"),
    (Setting::Width, "width", Page::Notch, "Width"),
    (Setting::Size, "size", Page::Notch, "Size"),
    (Setting::Rest, "rest", Page::Notch, "Resting layout"),
    (Setting::Hover, "hover", Page::Notch, "Open with"),
    (Setting::Motion, "motion", Page::Notch, "Opening animation"),
    (Setting::TabMotion, "tab_motion", Page::Notch, "Tab animations"),
    (Setting::Display, "display", Page::Notch, "Display"),
    (Setting::Fullscreen, "hide_in_fullscreen", Page::Notch, "Hide in fullscreen"),
    (Setting::Events, "events_when_hidden", Page::Notch, "Alerts while hidden"),
    (Setting::GameStats, "game_stats", Page::Notch, "Stats over fullscreen apps"),
    (Setting::Music, "music", Page::Notch, "Music on the notch"),
    (Setting::Lyrics, "lyrics", Page::Notch, "Lyrics from lrclib.net"),
    (Setting::Timers, "timers", Page::Notch, "Timers on the notch"),
    (Setting::ShowTime, "show_time", Page::Notch, "Time on the notch"),
    (Setting::ShowBattery, "show_battery", Page::Notch, "Battery on the notch"),
    (Setting::ShowDate, "show_date", Page::Notch, "Date on the notch"),
    (Setting::Seconds, "seconds", Page::Notch, "Seconds on the notch"),
    (Setting::Greetings, "greetings", Page::Notch, "Greet me"),
    (Setting::Festivals, "festivals", Page::Notch, "Festival greetings"),
    (Setting::Alert(Alert::Volume), "alert:volume", Page::Alerts, "Volume alerts"),
    (Setting::Alert(Alert::Brightness), "alert:brightness", Page::Alerts, "Brightness alerts"),
    (Setting::Alert(Alert::Battery), "alert:battery", Page::Alerts, "Battery alerts"),
    (Setting::Alert(Alert::Network), "alert:network", Page::Alerts, "Internet alerts"),
    (Setting::Alert(Alert::Bluetooth), "alert:bluetooth", Page::Alerts, "Bluetooth alerts"),
    (Setting::Alert(Alert::Copied), "alert:copied", Page::Alerts, "Copy alerts"),
    (Setting::ShowCopied, "preview_copied", Page::Alerts, "Show copied text"),
    (Setting::Alert(Alert::Screenshot), "alert:screenshot", Page::Alerts, "Screenshot alerts"),
    (Setting::Water, "water", Page::Alerts, "Drink water every"),
    (Setting::Breaks, "breaks", Page::Alerts, "Take a break every"),
    (Setting::Forget, "forget", Page::Privacy, "Forget copied text"),
    (Setting::ScreenTime, "screen_time", Page::Privacy, "Count screen time"),
    (Setting::WeeklyBackup, "weekly_backup", Page::Backup, "Back up every week"),
];

/// A sentence about a setting, or nothing when its name says it all.
pub fn about(setting: Setting) -> &'static str {
    match setting {
        Setting::Autostart => "WinNotch is ready each time you sign in.",
        Setting::Language => "Menus, settings and messages.",
        Setting::Keys => "Opens or closes the notch from anywhere. Arrow keys work inside.",
        Setting::Clock => "On the notch, on the home page and in the world clocks.",
        Setting::Face => "How the time looks on the home page.",
        Setting::Degrees => "Temperature and wind in the forecast.",
        Setting::Tool(index) => crate::panel::TOOLS.get(index).map_or("", |(.., about)| about),
        Setting::Name => "Used in greetings, such as when you sign in. It stays on this PC.",
        Setting::Hello => "Shows it on the notch now.",
        Setting::Greetings => "A short hello when you sign in and in each part of the day.",
        Setting::Festivals => "Something nicer on special days.",
        Setting::Theme => "Colours of the notch and of this window.",
        Setting::Accent => "Eyes, switches on the notch, and the edge light.",
        Setting::Opacity => "How much of what is behind the notch shows through.",
        Setting::Outline => "A thin line around the notch.",
        Setting::Edge => "Light along the edge of the notch.",
        Setting::EdgeSpeed => "For lights that move or breathe.",
        Setting::Friend => "Who lives on the notch.",
        Setting::EyeStyle => "They all follow your pointer, blink and look around.",
        Setting::Beside => "Otherwise the eyes have the notch to themselves until something happens.",
        Setting::Kind => "It watches your pointer and dozes off when you leave.",
        Setting::OwnColours => "Turn this off to dye it in your colour.",
        Setting::Talk => "A few kind words now and then.",
        Setting::Visibility => "When the notch is on screen.",
        Setting::Shape => "The outline of the notch.",
        Setting::Corners => "How round the lower corners are.",
        Setting::Size => "Everything on the notch grows or shrinks.",
        Setting::Width => "How far the resting notch reaches. Longer messages still get the room they need.",
        Setting::Rest => "Where the time and battery are.",
        Setting::Hover => "Point at the notch to open it, or click it on purpose.",
        Setting::Motion => "How the notch opens and closes.",
        Setting::TabMotion => "Pages slide in when you change tabs.",
        Setting::Display => "Which screen the notch is on.",
        Setting::Fullscreen => "Out of the way of films and games.",
        Setting::Events => "When the notch is hidden, it comes out briefly for alerts.",
        Setting::GameStats => "Processor and memory while something fills the screen.",
        Setting::Music => "The song that is playing.",
        Setting::Lyrics => "Sends the song and artist to lrclib.net to find the words.",
        Setting::Timers => "Time left while a timer runs.",
        Setting::ShowBattery => "Green while charging, red when low.",
        Setting::Alert(Alert::Volume) => "A level when you change the volume.",
        Setting::Alert(Alert::Brightness) => "A level when you change the brightness of a laptop screen.",
        Setting::Alert(Alert::Battery) => "Charger in or out, and a low battery.",
        Setting::Alert(Alert::Network) => "When the internet goes or comes back.",
        Setting::Alert(Alert::Bluetooth) => "When a device connects or leaves.",
        Setting::Alert(Alert::Copied) => "Each time you copy text.",
        Setting::ShowCopied => "Shows the start of the text. Off, it only says that text was copied.",
        Setting::Alert(Alert::Screenshot) => "Each time you take one or copy a picture.",
        Setting::Water => "A glass on the notch. Count them on the timer page.",
        Setting::Breaks => "Being away from the PC counts as a break.",
        Setting::Forget => "Copied text is kept in memory only, never on disk.",
        Setting::ScreenTime => "Counted on this PC and never sent.",
        Setting::WeeklyBackup => "Settings and notes, in Documents.",
        Setting::BackUp => "Saves settings and notes in Documents.",
        Setting::Restore => "Puts back the newest one.",
        Setting::App => "A rule for the program you used last.",
        Setting::Eyes | Setting::Pet | Setting::ShowTime | Setting::ShowDate | Setting::Seconds => "",
    }
}

/// Things that may take over the notch for a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Alert {
    Volume,
    Brightness,
    Battery,
    Network,
    Bluetooth,
    Copied,
    Screenshot,
}

impl Alert {
    /// Identifies what is on the notch, so a new alert replaces the old one.
    pub fn id(self) -> &'static str {
        match self {
            Self::Volume => "volume",
            Self::Brightness => "brightness",
            Self::Battery => "battery",
            Self::Network => "network",
            Self::Bluetooth => "bluetooth",
            Self::Copied => "copied",
            Self::Screenshot => "screenshot",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub eyes: bool,
    pub eye_style: EyeStyle,
    pub pet: bool,
    pub kind: Kind,
    pub own_colours: bool,
    pub talk: Talk,
    pub water: Every,
    pub breaks: Every,
    pub show_copied: bool,
    pub face: Face,
    pub show_time: bool,
    pub edge_speed: EdgeSpeed,
    pub visibility: Visibility,
    pub hide_in_fullscreen: bool,
    pub events_when_hidden: bool,
    /// Show processor and memory use over fullscreen apps.
    pub game_stats: bool,
    pub music: bool,
    pub lyrics: bool,
    pub timers: bool,
    pub show_date: bool,
    pub seconds: bool,
    pub clock: Clock,
    pub greetings: bool,
    pub festivals: bool,
    /// What to call the user; may be empty.
    pub name: String,
    pub motion: Motion,
    pub tab_motion: bool,
    pub width: Width,
    pub rest: Rest,
    pub keys: Keys,
    pub show_battery: bool,
    /// Time and battery stay when there are eyes or a pet.
    pub beside: bool,
    pub language: Language,
    pub screen_time: bool,
    pub forget: Forget,
    pub weekly_backup: bool,
    pub hover: Hover,
    pub accent: Accent,
    pub theme: Theme,
    pub opacity: Opacity,
    pub outline: bool,
    pub corners: Corners,
    pub shape: Shape,
    pub edge: Edge,
    pub size: Size,
    pub display: Display,
    /// Which alerts are shown, in the order of `Alert`.
    pub alerts: [bool; 7],
    /// By program file name, in lower case.
    pub apps: BTreeMap<String, AppRule>,
    /// Names of the tools that are not wanted.
    pub hidden: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            eyes: true,
            eye_style: EyeStyle::Pill,
            pet: false,
            kind: Kind::Cat,
            own_colours: true,
            talk: Talk::Calm,
            water: Every::TwoHours,
            breaks: Every::Never,
            show_copied: false,
            face: Face::Digital,
            show_time: true,
            edge_speed: EdgeSpeed::Normal,
            visibility: Visibility::Smart,
            hide_in_fullscreen: true,
            events_when_hidden: true,
            game_stats: false,
            music: true,
            lyrics: false,
            timers: true,
            show_date: false,
            seconds: false,
            clock: Clock::Windows,
            greetings: true,
            festivals: true,
            name: String::new(),
            motion: Motion::Smooth,
            tab_motion: true,
            width: Width::Compact,
            rest: Rest::Corners,
            keys: Keys::WinAltN,
            show_battery: true,
            beside: false,
            language: Language::Windows,
            screen_time: true,
            forget: Forget::Never,
            weekly_backup: false,
            hover: Hover::Normal,
            accent: Accent::Cyan,
            theme: Theme::Black,
            opacity: Opacity::Solid,
            outline: false,
            corners: Corners::Normal,
            shape: Shape::Notch,
            edge: Edge::Off,
            size: Size::Normal,
            display: Display::Main,
            alerts: [true; 7],
            apps: BTreeMap::new(),
            hidden: Vec::new(),
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        Self::parse(&store::load(FILE))
    }

    /// Nothing has been saved yet.
    pub fn is_new() -> bool {
        store::folder().is_ok_and(|folder| !folder.join(FILE).exists())
    }

    pub fn save(&self) -> io::Result<()> {
        store::save(FILE, &self.format())
    }

    pub fn rule(&self, app: &str) -> AppRule {
        self.apps.get(app).copied().unwrap_or(AppRule::Default)
    }

    pub fn set_rule(&mut self, app: &str, rule: AppRule) {
        if rule == AppRule::Default {
            self.apps.remove(app);
        } else {
            self.apps.insert(app.into(), rule);
        }
    }

    pub fn is_light(&self) -> bool {
        matches!(self.theme, Theme::Light | Theme::Silver | Theme::Ivory)
    }

    /// `None` for the few that are kept elsewhere.
    pub fn field(&mut self, setting: Setting) -> Option<&mut dyn Pick> {
        Some(match setting {
            Setting::Language => &mut self.language,
            Setting::Hover => &mut self.hover,
            Setting::Clock => &mut self.clock,
            Setting::Greetings => &mut self.greetings,
            Setting::Festivals => &mut self.festivals,
            Setting::Motion => &mut self.motion,
            Setting::TabMotion => &mut self.tab_motion,
            Setting::Width => &mut self.width,
            Setting::Rest => &mut self.rest,
            Setting::Keys => &mut self.keys,
            Setting::ShowBattery => &mut self.show_battery,
            Setting::Beside => &mut self.beside,
            Setting::Theme => &mut self.theme,
            Setting::Accent => &mut self.accent,
            Setting::Eyes => &mut self.eyes,
            Setting::EyeStyle => &mut self.eye_style,
            Setting::Pet => &mut self.pet,
            Setting::Kind => &mut self.kind,
            Setting::OwnColours => &mut self.own_colours,
            Setting::Talk => &mut self.talk,
            Setting::Water => &mut self.water,
            Setting::Breaks => &mut self.breaks,
            Setting::ShowCopied => &mut self.show_copied,
            Setting::Face => &mut self.face,
            Setting::ShowTime => &mut self.show_time,
            Setting::EdgeSpeed => &mut self.edge_speed,
            Setting::Opacity => &mut self.opacity,
            Setting::Outline => &mut self.outline,
            Setting::Edge => &mut self.edge,
            Setting::Corners => &mut self.corners,
            Setting::Size => &mut self.size,
            Setting::Visibility => &mut self.visibility,
            Setting::Shape => &mut self.shape,
            Setting::Display => &mut self.display,
            Setting::Fullscreen => &mut self.hide_in_fullscreen,
            Setting::Events => &mut self.events_when_hidden,
            Setting::GameStats => &mut self.game_stats,
            Setting::Music => &mut self.music,
            Setting::Lyrics => &mut self.lyrics,
            Setting::Timers => &mut self.timers,
            Setting::ShowDate => &mut self.show_date,
            Setting::Seconds => &mut self.seconds,
            Setting::Forget => &mut self.forget,
            Setting::ScreenTime => &mut self.screen_time,
            Setting::WeeklyBackup => &mut self.weekly_backup,
            Setting::Alert(alert) => &mut self.alerts[alert as usize],
            Setting::Name
            | Setting::Tool(_)
            | Setting::Friend
            | Setting::Degrees
            | Setting::Hello
            | Setting::Autostart
            | Setting::App
            | Setting::BackUp
            | Setting::Restore => return None,
        })
    }

    pub fn shows(&self, alert: Alert) -> bool {
        self.alerts[alert as usize]
    }

    fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for (name, value) in text.lines().filter_map(|line| line.split_once('=')) {
            let (name, value) = (name.trim(), value.trim());
            if let (Some(app), Some(rule)) = (name.strip_prefix("app:"), AppRule::parse(value)) {
                settings.set_rule(app, rule);
            }
            if name == "name" {
                settings.name = value.into();
            }
            if name == "hidden" {
                settings.hidden = value.split(',').map(String::from).collect();
            }
            let known = FIELDS.iter().find(|(_, saved, ..)| *saved == name);
            if let Some(field) = known.and_then(|(setting, ..)| settings.field(*setting)) {
                field.read(value);
            }
        }
        settings
    }

    fn format(&self) -> String {
        let mut copy = self.clone();
        let line = |(setting, name, ..): &(Setting, &str, Page, &str)| {
            copy.field(*setting).map(|field| format!("{name}={}\n", field.stored()))
        };
        let mut text: String = FIELDS.iter().filter_map(line).collect();
        if !self.name.trim().is_empty() {
            text += &format!("name={}\n", self.name.trim());
        }
        if !self.hidden.is_empty() {
            text += &format!("hidden={}\n", self.hidden.join(","));
        }
        for (app, rule) in &self.apps {
            text += &format!("app:{app}={}\n", Choice::saved(*rule));
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_round_trips() {
        let mut settings = Settings::default();
        for (setting, name, ..) in FIELDS {
            let field = settings.field(*setting).unwrap();
            let (before, count) = (field.chosen(), field.labels().len());
            field.choose((before + 1) % count);
            assert_ne!(field.chosen(), before, "{name}");
        }
        settings.set_rule("game.exe", AppRule::Hide);
        settings.name = "Zoë = me".into();
        settings.hidden = vec!["AI usage".into(), "Sales".into()];
        assert_eq!(Settings::parse(&settings.format()), settings);
        assert_eq!(settings.format().lines().count(), FIELDS.len() + 3);
    }

    #[test]
    fn damaged_file_falls_back_to_defaults() {
        assert_eq!(Settings::parse("eyes=maybe\nnonsense\n=\nhover=\napp:x=?\n"), Settings::default());
    }

    #[test]
    fn next_visits_every_value() {
        let mut value = Visibility::Smart;
        for _ in Visibility::ALL {
            value = value.next();
        }
        assert_eq!(value, Visibility::Smart);
    }
}
