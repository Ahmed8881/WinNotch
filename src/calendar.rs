//! Events, a month view, and reminders when they are due.

use std::io;

use crate::{
    dates::{from_civil, month_length, to_civil, weekday, Day},
    editor::Editor,
    panel::{self, button, icon, Action, Item, Look, WIDTH},
    settings::Choice,
    store,
};

const FILE: &str = "calendar.txt";
const ROWS: usize = 3;
const DAY: i64 = 24 * 60;
/// Where the right half starts.
const SIDE: f32 = 232.0;
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Repeat {
    Never,
    Daily,
    Weekdays,
    Weekly,
    Monthly,
    Yearly,
}

impl Choice for Repeat {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Self::Never, "never", "Does not repeat"),
        (Self::Daily, "daily", "Every day"),
        (Self::Weekdays, "weekdays", "Every weekday"),
        (Self::Weekly, "weekly", "Every week"),
        (Self::Monthly, "monthly", "Every month"),
        (Self::Yearly, "yearly", "Every year"),
    ];
}

/// Minutes before the event, or `None` for no reminder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Remind(Option<i64>);

impl Choice for Remind {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Self(Some(0)), "0", "Remind at the time"),
        (Self(Some(5)), "5", "5 minutes before"),
        (Self(Some(10)), "10", "10 minutes before"),
        (Self(Some(30)), "30", "30 minutes before"),
        (Self(Some(DAY)), "1440", "A day before"),
        (Self(None), "none", "No reminder"),
    ];
}

#[derive(Clone, Debug, PartialEq)]
struct Event {
    day: Day,
    /// Minute of the day. `None` is the whole day.
    minute: Option<i64>,
    repeat: Repeat,
    remind: Remind,
    title: String,
}

impl Event {
    fn occurs(&self, day: Day) -> bool {
        if day < self.day {
            return false;
        }
        let ((_, month, date), (year_now, month_now, date_now)) = (to_civil(self.day), to_civil(day));
        // The 31st falls on the last day of shorter months.
        let same_date = date_now == date.min(month_length(year_now, month_now));
        match self.repeat {
            Repeat::Never => day == self.day,
            Repeat::Daily => true,
            Repeat::Weekdays => weekday(day) < 5,
            Repeat::Weekly => (day - self.day) % 7 == 0,
            Repeat::Monthly => same_date,
            Repeat::Yearly => same_date && month == month_now,
        }
    }

    /// The first reminder after this minute. Whole-day events remind at nine.
    fn reminder_after(&self, now: i64) -> Option<i64> {
        let before = self.remind.0?;
        let first = (now + before).div_euclid(DAY).max(self.day);
        (first..first + 367)
            .filter(|day| self.occurs(*day))
            .map(|day| day * DAY + self.minute.unwrap_or(9 * 60) - before)
            .find(|at| *at > now)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Day(Day),
    Month(i64),
    Add,
    Open(usize),
    Close,
    Repeat,
    Remind,
    Delete,
}

pub struct Calendar {
    events: Vec<Event>,
    pub editor: Editor,
    selected: Day,
    /// Any day of the month on show.
    month: (i64, i64),
    open: Option<usize>,
    /// Reminders up to this minute have been given.
    checked: i64,
    next: Option<i64>,
}

impl Calendar {
    /// `now` is local time in minutes since 1970.
    pub fn load(now: i64) -> Self {
        let mut calendar = Self {
            events: store::load(FILE).lines().filter_map(parse).collect(),
            editor: Editor::default(),
            selected: 0,
            month: (0, 0),
            open: None,
            checked: now,
            next: None,
        };
        calendar.show_today(now);
        calendar.plan();
        calendar
    }

    pub fn show_today(&mut self, now: i64) {
        self.selected = now.div_euclid(DAY);
        let (year, month, _) = to_civil(self.selected);
        self.month = (year, month);
        self.open = None;
    }

    fn plan(&mut self) {
        self.next = self.events.iter().filter_map(|event| event.reminder_after(self.checked)).min();
    }

    /// Titles of events that became due since the last call.
    pub fn due(&mut self, now: i64) -> Vec<String> {
        // The clock was set back, so start again from there.
        if now < self.checked {
            self.checked = now;
            self.plan();
        }
        if self.next.is_none_or(|at| at > now) {
            return Vec::new();
        }
        let checked = std::mem::replace(&mut self.checked, now);
        let due = self.events.iter().filter(|event| event.reminder_after(checked).is_some_and(|at| at <= now));
        let titles = due.map(|event| event.title.clone()).collect();
        self.plan();
        titles
    }

    pub fn next_reminder(&self) -> Option<i64> {
        self.next
    }

    pub fn act(&mut self, act: Act) -> io::Result<()> {
        match act {
            Act::Day(day) => {
                self.selected = day;
                self.open = None;
                return Ok(());
            }
            Act::Month(by) => {
                let months = self.month.0 * 12 + self.month.1 - 1 + by;
                self.month = (months.div_euclid(12), months.rem_euclid(12) + 1);
                return Ok(());
            }
            Act::Open(index) => {
                self.open = Some(index).filter(|index| *index < self.events.len());
                return Ok(());
            }
            Act::Close => {
                self.open = None;
                return Ok(());
            }
            Act::Add => {
                let (minute, title) = split_time(self.editor.text());
                if title.is_empty() {
                    return Ok(());
                }
                let remind = Remind(Some(0));
                self.events.push(Event {
                    day: self.selected,
                    minute,
                    repeat: Repeat::Never,
                    remind,
                    title: title.into(),
                });
                self.events.sort_by_key(|event| (event.minute, event.day));
                self.editor.clear();
            }
            Act::Repeat | Act::Remind | Act::Delete => {
                let Some(index) = self.open else { return Ok(()) };
                let event = &mut self.events[index];
                match act {
                    Act::Repeat => event.repeat = event.repeat.next(),
                    Act::Remind => event.remind = event.remind.next(),
                    _ => {
                        self.events.remove(index);
                        self.open = None;
                    }
                }
            }
        }
        self.plan();
        store::save(FILE, &self.events.iter().map(format).collect::<String>())
    }

    pub fn items(&self, today: Day, typing: bool) -> Vec<Item> {
        let (year, month) = self.month;
        let mut items = vec![
            side(16.0, 48.0, 180.0, 26.0, Look::Row, &format!("{} {year}", MONTHS[month as usize - 1])),
            button((16.0 + 148.0, 48.0, 16.0 + 174.0, 72.0), Look::Icon, icon::BACK, Action::Calendar(Act::Month(-1))),
            button(
                (16.0 + 178.0, 48.0, 16.0 + 204.0, 72.0),
                Look::Icon,
                icon::FORWARD,
                Action::Calendar(Act::Month(1)),
            ),
        ];
        items[0].look = Look::Name;
        for (column, name) in ["M", "T", "W", "T", "F", "S", "S"].into_iter().enumerate() {
            items.push(side(16.0 + column as f32 * 29.0, 76.0, 27.0, 16.0, Look::Small, name));
        }
        let first = from_civil(year, month, 1);
        for date in 0..month_length(year, month) {
            let day = first + date;
            let cell = date + weekday(first);
            let (left, top) = (16.0 + (cell % 7) as f32 * 29.0, 94.0 + (cell / 7) as f32 * 23.0);
            let look = Look::Day {
                selected: day == self.selected,
                today: day == today,
                marked: self.events.iter().any(|event| event.occurs(day)),
            };
            let area = (left, top, left + 27.0, top + 21.0);
            items.push(button(area, look, &(date + 1).to_string(), Action::Calendar(Act::Day(day))));
        }
        items.extend(self.side_items(typing));
        items
    }

    fn side_items(&self, typing: bool) -> Vec<Item> {
        let right = WIDTH - 16.0;
        let row = |index: usize| {
            let top = 48.0 + index as f32 * 36.0;
            (SIDE, top, right, top + 32.0)
        };
        if let Some(event) = self.open.map(|index| &self.events[index]) {
            let mut items = vec![side(SIDE, 48.0, right - SIDE, 32.0, Look::Name, &event.title)];
            let choices = [(event.repeat.label(), Act::Repeat), (event.remind.label(), Act::Remind)];
            for (index, (text, act)) in choices.into_iter().enumerate() {
                items.push(button(row(index + 1), Look::Row, text, Action::Calendar(act)));
            }
            items.push(button((SIDE, 196.0, SIDE + 92.0, 226.0), Look::Button, "Done", Action::Calendar(Act::Close)));
            items.push(button(
                (right - 92.0, 196.0, right, 226.0),
                Look::Button,
                "Delete",
                Action::Calendar(Act::Delete),
            ));
            return items;
        }
        let mut field = panel::field(48.0, 80.0, &self.editor, typing, "18:00 Dinner");
        field.area.0 = SIDE;
        let mut items = vec![field];
        let on_day: Vec<_> = self.events.iter().enumerate().filter(|(_, event)| event.occurs(self.selected)).collect();
        for (row_index, (index, event)) in on_day.iter().take(ROWS).enumerate() {
            let text = match event.minute {
                Some(minute) => format!("{:02}:{:02}  {}", minute / 60, minute % 60, event.title),
                None => event.title.clone(),
            };
            items.push(button(row(row_index + 1), Look::Row, &text, Action::Calendar(Act::Open(*index))));
        }
        let note = match on_day.len() {
            0 => "Nothing planned".into(),
            count if count > ROWS => format!("and {} more", count - ROWS),
            _ => String::new(),
        };
        let top = if on_day.is_empty() { 100.0 } else { 196.0 };
        items.push(side(SIDE, top, right - SIDE, 26.0, Look::Small, &note));
        items
    }
}

fn side(left: f32, top: f32, width: f32, height: f32, look: Look, text: &str) -> Item {
    Item { area: (left, top, left + width, top + height), look, text: text.into(), action: None }
}

/// Splits "18:30 Dinner", "6pm Dinner" or "6:30 pm Dinner". Anything else is a title.
fn split_time(text: &str) -> (Option<i64>, &str) {
    let text = text.trim();
    let Some((word, rest)) = text.split_once(' ') else { return (None, text) };
    let word = word.to_lowercase();
    let rest = rest.trim_start();
    let (after, half) = match rest.split_once(' ') {
        Some((next, title)) if matches!(next.to_lowercase().as_str(), "am" | "pm") => {
            (title.trim_start(), Some(next.to_lowercase() == "pm"))
        }
        _ => (rest, None),
    };
    let (clock, half) = match (word.strip_suffix("pm"), word.strip_suffix("am")) {
        (Some(clock), _) => (clock, Some(true)),
        (_, Some(clock)) => (clock, Some(false)),
        _ => (word.as_str(), half),
    };
    let title = if word.ends_with("am") || word.ends_with("pm") { rest } else { after };
    // "3 friends" is not a time.
    if half.is_none() && !clock.contains(':') {
        return (None, text);
    }
    let (hour, minute) = clock.split_once(':').unwrap_or((clock, "0"));
    match (hour.parse::<i64>(), minute.parse::<i64>(), half) {
        (Ok(hour @ 0..=23), Ok(minute @ 0..=59), None) => (Some(hour * 60 + minute), title),
        (Ok(hour @ 1..=12), Ok(minute @ 0..=59), Some(pm)) => {
            (Some((hour % 12 + if pm { 12 } else { 0 }) * 60 + minute), title)
        }
        _ => (None, text),
    }
}

fn parse(line: &str) -> Option<Event> {
    match store::fields(line).as_slice() {
        [day, minute, repeat, remind, title] => Some(Event {
            day: day.parse().ok()?,
            minute: minute.parse().ok().filter(|minute| (0..DAY).contains(minute)),
            repeat: Repeat::parse(repeat)?,
            remind: Remind::parse(remind)?,
            title: title.clone(),
        }),
        _ => None,
    }
}

fn format(event: &Event) -> String {
    let minute = event.minute.map_or_else(|| "-".into(), |minute| minute.to_string());
    store::line(&[&event.day.to_string(), &minute, event.repeat.saved(), event.remind.saved(), &event.title])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(day: Day, repeat: Repeat) -> Event {
        Event { day, minute: Some(600), repeat, remind: Remind(Some(10)), title: "x".into() }
    }

    #[test]
    fn reads_times() {
        assert_eq!(split_time("18:30 Dinner"), (Some(1110), "Dinner"));
        assert_eq!(split_time("6pm Dinner out"), (Some(1080), "Dinner out"));
        assert_eq!(split_time("12:05 AM Late"), (Some(5), "Late"));
        for text in ["3 friends", "25:00 x", "13pm x", "Dinner", "am I late"] {
            assert_eq!(split_time(text), (None, text));
        }
    }

    #[test]
    fn month_ends_do_not_disappear() {
        let e = event(from_civil(2027, 1, 31), Repeat::Monthly);
        assert!(e.occurs(from_civil(2027, 2, 28)));
        assert!(!e.occurs(from_civil(2027, 3, 30)) && e.occurs(from_civil(2027, 3, 31)));
        let leap = event(from_civil(2024, 2, 29), Repeat::Yearly);
        assert!(leap.occurs(from_civil(2025, 2, 28)) && !leap.occurs(from_civil(2025, 3, 28)));
        assert!(!event(5, Repeat::Daily).occurs(4));
    }

    #[test]
    fn reminds_once_and_again_next_time() {
        let day = from_civil(2026, 12, 29);
        let mut calendar = Calendar {
            events: vec![event(day, Repeat::Weekly)],
            editor: Editor::default(),
            selected: day,
            month: (2026, 12),
            open: None,
            checked: day * DAY,
            next: None,
        };
        calendar.plan();
        let at = day * DAY + 590;
        assert_eq!(calendar.next_reminder(), Some(at));
        assert!(calendar.due(at - 1).is_empty());
        assert_eq!(calendar.due(at), ["x"]);
        assert!(calendar.due(at + 1).is_empty());
        assert_eq!(calendar.next_reminder(), Some(at + 7 * DAY));
    }

    #[test]
    fn events_survive_saving() {
        let mut e = event(20_000, Repeat::Yearly);
        assert_eq!(parse(format(&e).trim_end()), Some(e.clone()));
        e.minute = None;
        e.remind = Remind(None);
        assert_eq!(parse(format(&e).trim_end()), Some(e));
    }
}
