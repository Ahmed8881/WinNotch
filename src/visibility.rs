//! Decides how much of the notch may show over whatever is in front.

use crate::settings::{AppRule, Settings, Visibility};

/// What is in front on the notch's display.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Front {
    Desktop,
    Window,
    Maximized,
    Fullscreen,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Presence {
    Full,
    /// A thin bar that grows for alerts.
    Small,
    /// Out of sight, except for alerts.
    Events,
    Gone,
}

pub fn presence(settings: &Settings, front: Front, app: Option<&str>) -> Presence {
    match app.map_or(AppRule::Default, |app| settings.rule(app)) {
        AppRule::Always => return Presence::Full,
        AppRule::Events => return Presence::Events,
        AppRule::Hide => return Presence::Gone,
        AppRule::Default => {}
    }
    if settings.hide_in_fullscreen && front == Front::Fullscreen {
        return Presence::Gone;
    }
    match settings.visibility {
        Visibility::Hidden => Presence::Gone,
        Visibility::Minimal => Presence::Small,
        Visibility::Always => Presence::Full,
        Visibility::Desktop if front == Front::Desktop => Presence::Full,
        Visibility::Desktop => Presence::Events,
        Visibility::Smart if matches!(front, Front::Maximized | Front::Fullscreen) => Presence::Small,
        Visibility::Smart => Presence::Full,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_mode() {
        let with = |visibility| Settings { visibility, ..Settings::default() };
        for (mode, front, expected) in [
            (Visibility::Smart, Front::Window, Presence::Full),
            (Visibility::Smart, Front::Maximized, Presence::Small),
            (Visibility::Smart, Front::Fullscreen, Presence::Gone),
            (Visibility::Always, Front::Maximized, Presence::Full),
            (Visibility::Desktop, Front::Desktop, Presence::Full),
            (Visibility::Desktop, Front::Window, Presence::Events),
            (Visibility::Hidden, Front::Desktop, Presence::Gone),
        ] {
            assert_eq!(presence(&with(mode), front, None), expected, "{mode:?} {front:?}");
        }
    }

    #[test]
    fn an_app_rule_beats_everything_else() {
        let mut settings = Settings { visibility: Visibility::Hidden, ..Settings::default() };
        settings.set_rule("a.exe", AppRule::Always);
        assert_eq!(presence(&settings, Front::Fullscreen, Some("a.exe")), Presence::Full);
        assert_eq!(presence(&settings, Front::Window, Some("b.exe")), Presence::Gone);
    }
}
