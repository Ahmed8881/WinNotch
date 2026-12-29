//! Preferences, saved as `name=value` lines.

use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};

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

/// Things that may take over the notch for a moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Alert {
    Volume,
    Battery,
    Network,
    Bluetooth,
    Copied,
}

impl Choice for Alert {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Self::Volume, "volume", "Volume alerts"),
        (Self::Battery, "battery", "Battery alerts"),
        (Self::Network, "network", "Internet alerts"),
        (Self::Bluetooth, "bluetooth", "Bluetooth alerts"),
        (Self::Copied, "copied", "Copy alerts"),
    ];
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub eyes: bool,
    pub visibility: Visibility,
    pub hide_in_fullscreen: bool,
    /// Show processor and memory use over fullscreen apps.
    pub game_stats: bool,
    pub screen_time: bool,
    pub lyrics: bool,
    pub hover: Hover,
    pub accent: Accent,
    /// By program file name, in lower case.
    pub apps: BTreeMap<String, AppRule>,
    /// Alerts the user turned off.
    pub muted: BTreeSet<Alert>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            eyes: true,
            visibility: Visibility::Smart,
            hide_in_fullscreen: true,
            game_stats: false,
            screen_time: true,
            lyrics: false,
            hover: Hover::Normal,
            accent: Accent::Cyan,
            apps: BTreeMap::new(),
            muted: BTreeSet::new(),
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        Self::parse(&store::load(FILE))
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

    pub fn toggle_alert(&mut self, alert: Alert) {
        if !self.muted.remove(&alert) {
            self.muted.insert(alert);
        }
    }

    fn parse(text: &str) -> Self {
        fn set<T: Choice>(setting: &mut T, value: &str) {
            *setting = T::parse(value).unwrap_or(*setting);
        }
        let mut settings = Self::default();
        for (name, value) in text.lines().filter_map(|line| line.split_once('=')) {
            let value = value.trim();
            match name.trim() {
                "eyes" => set(&mut settings.eyes, value),
                "visibility" => set(&mut settings.visibility, value),
                "hide_in_fullscreen" => set(&mut settings.hide_in_fullscreen, value),
                "game_stats" => set(&mut settings.game_stats, value),
                "screen_time" => set(&mut settings.screen_time, value),
                "lyrics" => set(&mut settings.lyrics, value),
                "hover" => set(&mut settings.hover, value),
                "accent" => set(&mut settings.accent, value),
                name => {
                    if let (Some(alert), "false") = (name.strip_prefix("alert:").and_then(Alert::parse), value) {
                        settings.muted.insert(alert);
                    }
                    if let (Some(app), Some(rule)) = (name.strip_prefix("app:"), AppRule::parse(value)) {
                        settings.set_rule(app, rule);
                    }
                }
            }
        }
        settings
    }

    fn format(&self) -> String {
        let mut text = format!(
            "eyes={}\nvisibility={}\nhide_in_fullscreen={}\ngame_stats={}\nscreen_time={}\nlyrics={}\nhover={}\naccent={}\n",
            self.eyes.saved(),
            self.visibility.saved(),
            self.hide_in_fullscreen.saved(),
            self.game_stats.saved(),
            self.screen_time.saved(),
            self.lyrics.saved(),
            self.hover.saved(),
            self.accent.saved()
        );
        for alert in &self.muted {
            text += &format!("alert:{}=false\n", alert.saved());
        }
        for (app, rule) in &self.apps {
            text += &format!("app:{app}={}\n", rule.saved());
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let mut settings = Settings {
            eyes: false,
            visibility: Visibility::Hidden,
            hide_in_fullscreen: false,
            game_stats: true,
            screen_time: false,
            lyrics: true,
            hover: Hover::Click,
            accent: Accent::Violet,
            ..Settings::default()
        };
        settings.set_rule("game.exe", AppRule::Hide);
        settings.toggle_alert(Alert::Volume);
        assert_eq!(Settings::parse(&settings.format()), settings);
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
