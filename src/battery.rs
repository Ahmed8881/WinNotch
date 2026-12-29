//! Turns battery readings into the few that are worth interrupting for.

use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Battery {
    pub plugged_in: bool,
    pub percent: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    PluggedIn,
    Unplugged,
    Low,
    Full,
}

const LOW: [u8; 2] = [20, 10];

impl Battery {
    /// `None` on a PC without a battery.
    pub fn read() -> Option<Self> {
        let mut status = SYSTEM_POWER_STATUS::default();
        unsafe { GetSystemPowerStatus(&mut status).ok()? };
        const NO_BATTERY: u8 = 128;
        // 255 stands for unknown in both fields.
        (status.BatteryFlag & NO_BATTERY == 0 && status.BatteryLifePercent <= 100)
            .then_some(Self { plugged_in: status.ACLineStatus == 1, percent: status.BatteryLifePercent })
    }

    pub fn change_from(self, before: Self) -> Option<Change> {
        let crossed = |limit| self.percent <= limit && before.percent > limit;
        if self.plugged_in != before.plugged_in {
            Some(if self.plugged_in { Change::PluggedIn } else { Change::Unplugged })
        } else if !self.plugged_in && LOW.into_iter().any(crossed) {
            Some(Change::Low)
        } else if self.plugged_in && self.percent == 100 && before.percent < 100 {
            Some(Change::Full)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_only_what_matters() {
        let at = |plugged_in, percent| Battery { plugged_in, percent };
        for (before, after, expected) in [
            (at(false, 50), at(false, 49), None),
            (at(false, 50), at(true, 50), Some(Change::PluggedIn)),
            (at(true, 50), at(false, 50), Some(Change::Unplugged)),
            (at(false, 21), at(false, 20), Some(Change::Low)),
            (at(false, 20), at(false, 19), None),
            (at(false, 12), at(false, 8), Some(Change::Low)),
            (at(true, 9), at(true, 10), None),
            (at(true, 99), at(true, 100), Some(Change::Full)),
            (at(true, 100), at(true, 100), None),
        ] {
            assert_eq!(after.change_from(before), expected, "{before:?} {after:?}");
        }
    }
}
