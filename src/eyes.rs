//! Robotic eyes: they follow the pointer, blink, and glance around when idle.

const FRAME_MS: u64 = 33;
/// How often to look for pointer movement once the eyes have settled.
const IDLE_MS: u64 = 250;
const IDLE_AFTER_MS: u64 = 2500;
const BLINK_MS: u64 = 160;
const FOLLOW_MS: f32 = 110.0;
/// Pointer distance, in pixels at 100% scale, where the eyes are fully turned.
const REACH: f32 = 500.0;
/// Smaller turns than this are under a fifth of a pixel at rest.
const SETTLED: f32 = 0.03;

/// What to draw. `x` and `y` run from -1 to 1; `lid` from 0 (open) to 1 (shut).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    pub lid: f32,
}

pub struct Eyes {
    pose: Pose,
    target: (f32, f32),
    pointer: (f32, f32),
    moved_at: u64,
    updated_at: u64,
    blink_at: u64,
    blink_again: bool,
    glance_at: u64,
    seed: u64,
}

impl Eyes {
    pub fn new(now: u64) -> Self {
        let mut eyes = Self {
            pose: Pose::default(),
            target: (0.0, 0.0),
            pointer: (0.0, 0.0),
            moved_at: now,
            updated_at: now,
            blink_at: 0,
            blink_again: false,
            glance_at: 0,
            seed: now | 1,
        };
        eyes.blink_at = now + eyes.random(2000, 6000);
        eyes.glance_at = now + IDLE_AFTER_MS;
        eyes
    }

    /// Shut, and about to open.
    pub fn waking(now: u64) -> Self {
        Self { blink_at: now.saturating_sub(BLINK_MS / 2), ..Self::new(now) }
    }

    /// `pointer` is the offset from the eyes, in pixels at 100% scale.
    pub fn update(&mut self, pointer: (f32, f32), now: u64) -> Pose {
        if pointer != self.pointer {
            self.pointer = pointer;
            self.moved_at = now;
            self.glance_at = now + IDLE_AFTER_MS;
            self.target = (turn(pointer.0), turn(pointer.1));
        } else if now >= self.glance_at {
            self.target = (self.random(0, 200) as f32 / 100.0 - 1.0, self.random(0, 100) as f32 / 100.0 - 0.5);
            self.glance_at = now + self.random(2000, 5000);
        }

        let step = 1.0 - (-((now - self.updated_at) as f32) / FOLLOW_MS).exp();
        self.updated_at = now;
        self.pose.x = approach(self.pose.x, self.target.0, step);
        self.pose.y = approach(self.pose.y, self.target.1, step);

        if now >= self.blink_at + BLINK_MS {
            self.blink_again = !self.blink_again && self.random(0, 5) == 0;
            self.blink_at = now + if self.blink_again { 80 } else { self.random(2500, 7000) };
        }
        let blink = now.saturating_sub(self.blink_at) as f32 / BLINK_MS as f32;
        self.pose.lid = (blink * std::f32::consts::PI).sin().max(0.0);
        self.pose
    }

    pub fn next_wake(&self, now: u64) -> u64 {
        let turning = (self.pose.x, self.pose.y) != self.target;
        if turning || now >= self.blink_at || now < self.moved_at + FRAME_MS * 4 {
            return now + FRAME_MS;
        }
        (now + IDLE_MS).min(self.blink_at).min(self.glance_at.max(now + 1))
    }

    fn random(&mut self, low: u64, high: u64) -> u64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        low + self.seed % (high - low)
    }
}

fn turn(distance: f32) -> f32 {
    (distance / REACH).clamp(-1.0, 1.0)
}

/// Lands exactly on the target when close, so drawing can stop.
fn approach(from: f32, to: f32, step: f32) -> f32 {
    let next = from + (to - from) * step;
    if (to - next).abs() < SETTLED {
        to
    } else {
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_pointer_then_settles() {
        let mut eyes = Eyes::new(1000);
        let mut now = 1000;
        for _ in 0..40 {
            eyes.update((-900.0, 250.0), now);
            now += 33;
        }
        let pose = eyes.update((-900.0, 250.0), now);
        assert_eq!((pose.x, pose.y), (-1.0, 0.5));
    }

    #[test]
    fn blinks_shut_and_opens_again() {
        let mut eyes = Eyes::new(1000);
        eyes.blink_at = 2000;
        assert_eq!(eyes.update((0.0, 0.0), 1999).lid, 0.0);
        assert!(eyes.update((0.0, 0.0), 2080).lid > 0.99);
        assert_eq!(eyes.update((0.0, 0.0), 2160).lid, 0.0);
    }

    #[test]
    fn rests_at_a_slow_rate() {
        let mut eyes = Eyes::new(1000);
        eyes.blink_at = 9000;
        eyes.update((0.0, 0.0), 1500);
        assert_eq!(eyes.next_wake(1500), 1750);
        eyes.update((300.0, 0.0), 1750);
        assert_eq!(eyes.next_wake(1750), 1783);
    }

    #[test]
    fn long_run_wakes_rarely_and_stays_in_range() {
        let mut eyes = Eyes::new(1000);
        let (mut now, mut wakes) = (1000, 0);
        while now < 61_000 {
            let pose = eyes.update((0.0, 0.0), now);
            assert!(pose.x.abs() <= 1.0 && pose.y.abs() <= 1.0 && (0.0..=1.0).contains(&pose.lid));
            let next = eyes.next_wake(now);
            assert!(next > now);
            now = next;
            wakes += 1;
        }
        assert!(wakes < 60 * 15, "{wakes} wakes in a minute");
    }
}
