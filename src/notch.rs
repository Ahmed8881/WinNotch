//! Decides when the notch opens and closes, from pointer position and time only.

pub const LEAVE_GRACE_MS: u64 = 150;
pub const ANIMATION_MS: u64 = 200;
pub const FRAME_MS: u64 = 16;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Hidden,
    Resting,
    Opening,
    Open,
    Closing,
}

pub struct Notch {
    /// How long to point at the notch before it opens. `None` leaves it closed.
    pub hover_delay: Option<u64>,
    phase: Phase,
    phase_since: u64,
    /// How open the notch was when the phase began, so reversing does not jump.
    opened_from: f32,
    inside: bool,
    inside_since: u64,
}

impl Notch {
    pub fn new(now: u64) -> Self {
        Self {
            hover_delay: Some(120),
            phase: Phase::Resting,
            phase_since: now,
            opened_from: 0.0,
            inside: false,
            inside_since: now,
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn update(&mut self, inside: bool, can_show: bool, now: u64) {
        if inside != self.inside {
            self.inside = inside;
            self.inside_since = now;
        }
        let held = now - self.inside_since;
        let elapsed = now - self.phase_since;
        let next = match self.phase {
            _ if !can_show => Phase::Hidden,
            Phase::Hidden => Phase::Resting,
            Phase::Resting if inside && self.hover_delay.is_some_and(|delay| held >= delay) => Phase::Opening,
            Phase::Opening | Phase::Open if !inside && held >= LEAVE_GRACE_MS => Phase::Closing,
            Phase::Opening if elapsed >= ANIMATION_MS => Phase::Open,
            Phase::Closing if inside => Phase::Opening,
            Phase::Closing if elapsed >= ANIMATION_MS => Phase::Resting,
            same => same,
        };
        if next != self.phase {
            self.opened_from = self.openness(now);
            self.phase = next;
            self.phase_since = now;
        }
    }

    /// 0 is resting, 1 is fully open.
    pub fn openness(&self, now: u64) -> f32 {
        let t = ((now - self.phase_since) as f32 / ANIMATION_MS as f32).min(1.0);
        let eased = 1.0 - (1.0 - t).powi(3);
        match self.phase {
            Phase::Hidden | Phase::Resting => 0.0,
            Phase::Open => 1.0,
            Phase::Opening => self.opened_from + (1.0 - self.opened_from) * eased,
            Phase::Closing => self.opened_from * (1.0 - eased),
        }
    }

    /// When `update` next has something to do without new input. `None` means never.
    pub fn next_wake(&self, now: u64) -> Option<u64> {
        match self.phase {
            Phase::Opening | Phase::Closing => Some(now + FRAME_MS),
            Phase::Resting if self.inside => self.hover_delay.map(|delay| self.inside_since + delay),
            Phase::Open if !self.inside => Some(self.inside_since + LEAVE_GRACE_MS),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(notch: &mut Notch, now: u64, inside: bool) -> Phase {
        notch.update(inside, true, now);
        notch.phase()
    }

    #[test]
    fn opens_after_hover_and_closes_after_grace() {
        let mut n = Notch::new(0);
        assert_eq!(at(&mut n, 0, true), Phase::Resting);
        assert_eq!(at(&mut n, 119, true), Phase::Resting);
        assert_eq!(at(&mut n, 120, true), Phase::Opening);
        assert_eq!(at(&mut n, 320, true), Phase::Open);
        assert_eq!(at(&mut n, 400, false), Phase::Open);
        assert_eq!(at(&mut n, 550, false), Phase::Closing);
        assert_eq!(at(&mut n, 750, false), Phase::Resting);
    }

    #[test]
    fn brief_exit_keeps_it_open() {
        let mut n = Notch::new(0);
        for (now, inside) in [(0, true), (120, true), (320, true), (400, false), (500, true)] {
            at(&mut n, now, inside);
        }
        assert_eq!(at(&mut n, 700, true), Phase::Open);
    }

    #[test]
    fn reversing_does_not_jump() {
        let mut n = Notch::new(0);
        for (now, inside) in [(0, true), (120, true), (320, true), (400, false), (550, false)] {
            at(&mut n, now, inside);
        }
        let before = n.openness(600);
        assert!(before > 0.0 && before < 1.0);
        assert_eq!(at(&mut n, 600, true), Phase::Opening);
        assert!((n.openness(600) - before).abs() < 0.001);
    }

    #[test]
    fn sleeps_when_nothing_is_pending() {
        let mut n = Notch::new(0);
        assert_eq!(n.next_wake(0), None);
        at(&mut n, 10, true);
        assert_eq!(n.next_wake(10), Some(130));
        at(&mut n, 130, true);
        at(&mut n, 330, true);
        assert_eq!(n.next_wake(330), None);
    }

    #[test]
    fn without_a_delay_hovering_does_nothing() {
        let mut n = Notch::new(0);
        n.hover_delay = None;
        assert_eq!(at(&mut n, 0, true), Phase::Resting);
        assert_eq!(at(&mut n, 9000, true), Phase::Resting);
        assert_eq!(n.next_wake(9000), None);
    }

    #[test]
    fn hides_from_any_phase() {
        let mut n = Notch::new(0);
        at(&mut n, 0, true);
        at(&mut n, 120, true);
        n.update(true, false, 200);
        assert_eq!(n.phase(), Phase::Hidden);
        assert_eq!(n.openness(200), 0.0);
        assert_eq!(at(&mut n, 210, false), Phase::Resting);
    }
}
