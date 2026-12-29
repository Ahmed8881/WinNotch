//! Focus rounds, a stopwatch and water reminders.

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

#[derive(Default)]
pub struct Water {
    /// Minutes between reminders; 0 is off.
    every: u64,
    next: u64,
}

impl Water {
    pub fn change(&mut self, now: u64) {
        self.every = match self.every {
            0 => 30,
            30 => 60,
            60 => 90,
            _ => 0,
        };
        self.next = now + self.every * MINUTE;
    }

    pub fn label(&self) -> String {
        if self.every == 0 {
            "Water: off".into()
        } else {
            format!("Water: {} min", self.every)
        }
    }

    /// True once each time a reminder is due.
    pub fn due(&mut self, now: u64) -> bool {
        let due = self.every > 0 && now >= self.next;
        if due {
            self.next = now + self.every * MINUTE;
        }
        due
    }

    pub fn next_wake(&self) -> Option<u64> {
        (self.every > 0).then_some(self.next)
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
    fn water_reminds_once_each_time() {
        let mut water = Water::default();
        assert!(!water.due(u64::MAX));
        water.change(0);
        assert!(!water.due(30 * MINUTE - 1));
        assert!(water.due(30 * MINUTE));
        assert!(!water.due(30 * MINUTE + 1));
    }
}
