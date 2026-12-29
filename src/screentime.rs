//! How long each program was in front, per day. Kept on this PC only.

use std::{collections::BTreeMap, io};

use crate::{
    dates::{weekday, Day},
    panel::{button, icon, Action, Item, Look, WIDTH},
    store,
};

const FILE: &str = "screentime.txt";
const KEEP_DAYS: i64 = 30;
/// Without keyboard or mouse for this long, nobody is counted as watching.
const AWAY: u64 = 5 * 60_000;
const LIMITS: [u64; 7] = [0, 2, 3, 4, 6, 8, 10];

pub struct ScreenTime {
    /// Milliseconds by day and program.
    days: BTreeMap<Day, BTreeMap<String, u64>>,
    /// Hours a day; 0 is off.
    limit: u64,
    /// The day the limit was last announced.
    told: Day,
    since: Option<(String, u64)>,
}

impl ScreenTime {
    pub fn load() -> Self {
        Self::parse(&store::load(FILE))
    }

    fn parse(text: &str) -> Self {
        let mut time = Self { days: BTreeMap::new(), limit: 0, told: 0, since: None };
        for line in text.lines() {
            match store::fields(line).as_slice() {
                [limit] => time.limit = limit.parse().unwrap_or(0),
                [day, program, spent] => {
                    if let (Ok(day), Ok(spent)) = (day.parse(), spent.parse()) {
                        time.days.entry(day).or_default().insert(program.clone(), spent);
                    }
                }
                _ => {}
            }
        }
        time
    }

    fn format(&self) -> String {
        let mut text = store::line(&[&self.limit.to_string()]);
        for (day, programs) in &self.days {
            for (program, spent) in programs {
                text += &store::line(&[&day.to_string(), program, &spent.to_string()]);
            }
        }
        text
    }

    pub fn save(&mut self, today: Day) -> io::Result<()> {
        self.days.retain(|day, _| *day > today - KEEP_DAYS);
        store::save(FILE, &self.format())
    }

    /// Counts the time since the last call, and carries on with this program.
    /// `idle` is how long ago the keyboard or mouse was used; `None` as the program stops counting.
    pub fn follow(&mut self, program: Option<&str>, idle: u64, today: Day, now: u64) {
        if let Some((before, since)) = self.since.take() {
            let away = if idle >= AWAY { idle } else { 0 };
            let spent = (now - since).saturating_sub(away);
            if spent > 0 {
                *self.days.entry(today).or_default().entry(before).or_default() += spent;
            }
        }
        self.since = program.map(|program| (program.into(), now));
    }

    /// When the time was last counted.
    pub fn counted_at(&self) -> Option<u64> {
        self.since.as_ref().map(|(_, since)| *since)
    }

    fn total(&self, day: Day) -> u64 {
        self.days.get(&day).map_or(0, |programs| programs.values().sum())
    }

    pub fn change_limit(&mut self) {
        let at = LIMITS.iter().position(|limit| *limit == self.limit).unwrap_or(0);
        self.limit = LIMITS[(at + 1) % LIMITS.len()];
        self.told = 0;
    }

    /// True once on each day that passes the limit.
    pub fn over_limit(&mut self, today: Day) -> bool {
        let over = self.limit > 0 && self.told != today && self.total(today) >= self.limit * 3_600_000;
        if over {
            self.told = today;
        }
        over
    }

    pub fn items(&self, today: Day) -> Vec<Item> {
        let plain = |area, look, text: &str| Item { area, look, text: text.into(), action: None };
        let mut items =
            vec![plain((16.0, 48.0, 190.0, 78.0), Look::Body, &format!("Today {}", span(self.total(today))))];
        let most = (today - 6..=today).map(|day| self.total(day)).max().unwrap_or(0).max(1);
        for (column, day) in (today - 6..=today).enumerate() {
            let left = 16.0 + column as f32 * 25.0;
            let level = self.total(day) as f32 / most as f32;
            items.push(plain((left, 84.0, left + 19.0, 172.0), Look::Column(level), ""));
            let name = ["M", "T", "W", "T", "F", "S", "S"][weekday(day) as usize];
            items.push(plain((left, 174.0, left + 19.0, 190.0), Look::Small, name));
        }
        let limit = if self.limit == 0 { "Limit: off".into() } else { format!("Limit: {} h", self.limit) };
        items.push(button((16.0, 196.0, 185.0, 226.0), Look::Button, &limit, Action::ScreenLimit));

        let mut programs: Vec<_> = self.days.get(&today).into_iter().flatten().collect();
        programs.sort_by_key(|(_, spent)| std::cmp::Reverse(**spent));
        let longest = programs.first().map_or(1, |(_, spent)| (**spent).max(1));
        for (row, (program, spent)) in programs.into_iter().take(5).enumerate() {
            let top = 48.0 + row as f32 * 36.0;
            let area = (200.0, top, WIDTH - 16.0, top + 32.0);
            items.push(plain(area, Look::Meter(*spent as f32 / longest as f32), ""));
            items.push(plain((area.0, top, area.2 - 60.0, area.3), Look::Name, program.trim_end_matches(".exe")));
            items.push(plain(area, Look::Value, &span(*spent)));
        }
        items
    }

    pub fn limit_text(&self) -> (&'static str, String) {
        (icon::TIMER, format!("{} hours today", self.limit))
    }
}

fn span(spent: u64) -> String {
    let minutes = spent / 60_000;
    match minutes / 60 {
        0 => format!("{minutes} min"),
        hours => format!("{hours} h {} min", minutes % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: u64 = 60_000;

    #[test]
    fn counts_the_program_that_was_in_front() {
        let mut time = ScreenTime::parse("");
        time.follow(Some("a"), 0, 1, 0);
        time.follow(Some("b"), 0, 1, 10 * MINUTE);
        // Left after two minutes.
        time.follow(Some("b"), 8 * MINUTE, 1, 20 * MINUTE);
        time.follow(None, 0, 1, 21 * MINUTE);
        time.follow(Some("a"), 0, 1, 500 * MINUTE);
        assert_eq!(time.days[&1], BTreeMap::from([("a".into(), 10 * MINUTE), ("b".into(), 3 * MINUTE)]));
        assert_eq!(ScreenTime::parse(&time.format()).days, time.days);
    }

    #[test]
    fn the_limit_is_announced_once_a_day() {
        let mut time = ScreenTime::parse("2\n7\tx\t7200000\n");
        assert!(time.over_limit(7) && !time.over_limit(7) && !time.over_limit(8));
        time.change_limit();
        assert!(!time.over_limit(7));
    }
}
