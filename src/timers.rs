//! Focus rounds, a stopwatch and water reminders.

use std::io;

use crate::store;

const GLASSES: &str = "water.txt";
pub const WORK: u64 = 25;
pub const REST: u64 = 5;
const MINUTE: u64 = 60_000;

#[derive(Default)]
pub struct Stopwatch {
    since: Option<u64>,
    kept: u64,
}

impl Stopwatch {
    pub fn toggle(&mut self, now: u64) {
        match self.since.take() {
            Some(since) => self.kept += now - since,
            None => self.since = Some(now),
        }
    }

    pub fn running(&self) -> bool {
        self.since.is_some()
    }

    fn elapsed(&self, now: u64) -> u64 {
        self.kept + self.since.map_or(0, |since| now - since)
    }

    /// `None` when it has not been used.
    pub fn text(&self, now: u64) -> Option<String> {
        let seconds = self.elapsed(now) / 1000;
        let (hours, minutes, seconds_left) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
        let used = self.running() || self.kept > 0;
        used.then(|| match hours {
            0 => format!("{minutes}:{seconds_left:02}"),
            _ => format!("{hours}:{minutes:02}:{seconds_left:02}"),
        })
    }

    pub fn next_wake(&self, now: u64) -> Option<u64> {
        self.running().then(|| now + 1000 - self.elapsed(now) % 1000)
    }
}

/// Comes round again and again.
#[derive(Default)]
pub struct Reminder {
    /// Minutes in between; 0 is off.
    every: u64,
    next: u64,
}

impl Reminder {
    /// Starts counting again only when the time between has changed.
    pub fn set(&mut self, every: u64, now: u64) {
        if self.every != every {
            self.every = every;
            self.restart(now);
        }
    }

    pub fn restart(&mut self, now: u64) {
        self.next = now + self.every * MINUTE;
    }

    /// True once each time it is due.
    pub fn due(&mut self, now: u64) -> bool {
        let due = self.every > 0 && now >= self.next;
        if due {
            self.restart(now);
        }
        due
    }

    pub fn next_wake(&self) -> Option<u64> {
        (self.every > 0).then_some(self.next)
    }
}

/// Glasses of water today.
#[derive(Default)]
pub struct Glasses {
    day: i64,
    count: u32,
}

impl Glasses {
    pub fn load() -> Self {
        let text = store::load(GLASSES);
        let mut parts = text.split_whitespace();
        let mut next = || parts.next()?.parse::<i64>().ok();
        Self { day: next().unwrap_or(0), count: next().map_or(0, |count| count.clamp(0, 99) as u32) }
    }

    pub fn add(&mut self, today: i64) -> io::Result<()> {
        *self = Self { day: today, count: (self.today(today) + 1).min(99) };
        store::save(GLASSES, &format!("{} {}\n", self.day, self.count))
    }

    pub fn today(&self, today: i64) -> u32 {
        if self.day == today {
            self.count
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopwatch_keeps_time_across_pauses() {
        let mut watch = Stopwatch::default();
        assert_eq!(watch.text(5), None);
        watch.toggle(1000);
        assert_eq!(watch.next_wake(1300), Some(2000));
        watch.toggle(62_000);
        assert_eq!((watch.text(99_000).as_deref(), watch.next_wake(99_000)), (Some("1:01"), None));
        watch.toggle(100_000);
        assert_eq!(watch.text(100_000 + 3_600_000).as_deref(), Some("1:01:01"));
    }

    #[test]
    fn reminds_once_each_time() {
        let mut water = Reminder::default();
        assert!(!water.due(u64::MAX));
        water.set(120, 0);
        water.set(120, 5 * MINUTE);
        assert!(!water.due(120 * MINUTE - 1));
        assert!(water.due(120 * MINUTE));
        assert!(!water.due(120 * MINUTE + 1));
        assert_eq!(water.next_wake(), Some(240 * MINUTE));
    }

    #[test]
    fn glasses_start_again_each_day() {
        let glasses = Glasses { day: 5, count: 3 };
        assert_eq!((glasses.today(5), glasses.today(6)), (3, 0));
    }
}
