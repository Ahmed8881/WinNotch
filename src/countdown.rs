#[derive(Default)]
pub struct Countdown {
    ends_at: Option<u64>,
}

impl Countdown {
    pub fn start(&mut self, minutes: u64, now: u64) {
        self.ends_at = Some(now + minutes * 60_000);
    }

    pub fn cancel(&mut self) {
        self.ends_at = None;
    }

    pub fn ends_at(&self) -> Option<u64> {
        self.ends_at
    }

    /// True once, on the first call after the time is up.
    pub fn finish(&mut self, now: u64) -> bool {
        let done = self.ends_at.is_some_and(|at| at <= now);
        if done {
            self.ends_at = None;
        }
        done
    }

    /// Rounds up, so a new one-minute timer reads 1:00 and 0:00 means done.
    pub fn text(&self, now: u64) -> String {
        let seconds = self.left(now).div_ceil(1000);
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }

    /// When `text` next changes.
    pub fn next_wake(&self, now: u64) -> Option<u64> {
        self.ends_at.map(|_| now + self.left(now).saturating_sub(1) % 1000 + 1)
    }

    fn left(&self, now: u64) -> u64 {
        self.ends_at.unwrap_or(now).saturating_sub(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finishes_once() {
        let mut timer = Countdown::default();
        timer.start(1, 500);
        assert!(!timer.finish(60_499));
        assert!(timer.finish(60_500));
        assert!(!timer.finish(60_501));
    }

    #[test]
    fn wakes_exactly_when_the_text_changes() {
        let mut timer = Countdown::default();
        timer.start(1, 0);
        for (now, text, next) in
            [(0, "1:00", 1000), (500, "1:00", 1000), (1000, "0:59", 2000), (59_999, "0:01", 60_000)]
        {
            assert_eq!((timer.text(now).as_str(), timer.next_wake(now)), (text, Some(next)));
        }
        timer.cancel();
        assert_eq!((timer.text(0).as_str(), timer.next_wake(0)), ("0:00", None));
    }
}
