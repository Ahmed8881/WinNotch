//! The time in other cities, from the time zones Windows knows.

use std::io;

use windows::Win32::{
    Foundation::SYSTEMTIME,
    System::{SystemInformation::GetSystemTime, Time::*},
};

use crate::{
    panel::{self, button, icon, label, Action, Item, Look, ROWS, TALL_ROWS, WIDTH},
    store, system,
};

const FILE: &str = "clocks.txt";

/// City, and its zone as Windows names it.
const CITIES: &[(&str, &str)] = &[
    ("Auckland", "New Zealand Standard Time"),
    ("Bangkok", "SE Asia Standard Time"),
    ("Beijing", "China Standard Time"),
    ("Berlin", "W. Europe Standard Time"),
    ("Cairo", "Egypt Standard Time"),
    ("Chicago", "Central Standard Time"),
    ("Delhi", "India Standard Time"),
    ("Denver", "Mountain Standard Time"),
    ("Dhaka", "Bangladesh Standard Time"),
    ("Dubai", "Arabian Standard Time"),
    ("Istanbul", "Turkey Standard Time"),
    ("Johannesburg", "South Africa Standard Time"),
    ("Karachi", "Pakistan Standard Time"),
    ("Kathmandu", "Nepal Standard Time"),
    ("Lagos", "W. Central Africa Standard Time"),
    ("London", "GMT Standard Time"),
    ("Los Angeles", "Pacific Standard Time"),
    ("Moscow", "Russian Standard Time"),
    ("Nairobi", "E. Africa Standard Time"),
    ("New York", "Eastern Standard Time"),
    ("Paris", "Romance Standard Time"),
    ("Riyadh", "Arab Standard Time"),
    ("São Paulo", "E. South America Standard Time"),
    ("Seoul", "Korea Standard Time"),
    ("Singapore", "Singapore Standard Time"),
    ("Sydney", "AUS Eastern Standard Time"),
    ("Tokyo", "Tokyo Standard Time"),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Choose,
    Done,
    /// Adds the city, or removes it.
    Toggle(usize),
}

pub struct Clocks {
    /// Indexes into `CITIES`, with the zone once it has been looked up.
    chosen: Vec<(usize, Option<DYNAMIC_TIME_ZONE_INFORMATION>)>,
    choosing: bool,
}

impl Clocks {
    pub fn load() -> Self {
        let saved = store::load(FILE);
        let names = if saved.is_empty() { "New York\nLondon\nTokyo" } else { &saved };
        let index = |name| CITIES.iter().position(|(city, _)| *city == name);
        Self { chosen: names.lines().filter_map(index).map(|index| (index, None)).collect(), choosing: false }
    }

    pub fn act(&mut self, act: Act) -> io::Result<()> {
        match act {
            Act::Choose => self.choosing = true,
            Act::Done => self.choosing = false,
            Act::Toggle(city) => {
                let count = self.chosen.len();
                self.chosen.retain(|(index, _)| *index != city);
                if self.chosen.len() == count {
                    self.chosen.push((city, None));
                }
                // One line even when empty, so the first cities do not come back.
                let names: String = self.chosen.iter().map(|(index, _)| format!("{}\n", CITIES[*index].0)).collect();
                return store::save(FILE, if names.is_empty() { "\n" } else { &names });
            }
        }
        Ok(())
    }

    pub fn last_scroll(&self) -> usize {
        if self.choosing {
            (CITIES.len() + 1).saturating_sub(TALL_ROWS)
        } else {
            self.chosen.len().saturating_sub(ROWS)
        }
    }

    pub fn items(&mut self, scroll: usize) -> Vec<Item> {
        let mut items = Vec::new();
        if self.choosing {
            for (row, index) in (scroll..=CITIES.len()).take(TALL_ROWS).enumerate() {
                let area = panel::row_area(row);
                // The way back is the first row, and stays reachable from the dock.
                let Some(city) = index.checked_sub(1) else {
                    items.push(button(area, Look::Row, "Done", Action::Clock(Act::Done)));
                    continue;
                };
                items.push(button(area, Look::Row, CITIES[city].0, Action::Clock(Act::Toggle(city))));
                if self.chosen.iter().any(|(index, _)| *index == city) {
                    items.push(Item { area, look: Look::RowIcon, text: icon::CHECK.into(), action: None });
                }
            }
            return items;
        }
        if self.chosen.is_empty() {
            items.push(label(110.0, 40.0, Look::Muted, "No cities yet"));
        }
        let now = unsafe { GetSystemTime() };
        for (row, (index, zone)) in self.chosen.iter_mut().skip(scroll).take(ROWS).enumerate() {
            let (city, name) = CITIES[*index];
            let zone = zone.get_or_insert_with(|| find_zone(name).unwrap_or_default());
            let area = panel::row_area(row);
            items.push(Item { area, look: Look::Line, text: city.into(), action: None });
            let time = local_time(zone, &now).map_or("-".into(), |time| system::day_and_time(&time));
            items.push(Item { area, look: Look::Value, text: time, action: None });
        }
        let area = (WIDTH - 96.0, 196.0, WIDTH - 16.0, 226.0);
        items.push(button(area, Look::Button, "Cities", Action::Clock(Act::Choose)));
        items
    }
}

fn find_zone(name: &str) -> Option<DYNAMIC_TIME_ZONE_INFORMATION> {
    let wanted: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // Far more than Windows has.
    (0..1000).find_map(|index| {
        let mut zone = DYNAMIC_TIME_ZONE_INFORMATION::default();
        let found = unsafe { EnumDynamicTimeZoneInformation(index, &mut zone) } == 0;
        (found && zone.TimeZoneKeyName.starts_with(&wanted)).then_some(zone)
    })
}

fn local_time(zone: &DYNAMIC_TIME_ZONE_INFORMATION, utc: &SYSTEMTIME) -> Option<SYSTEMTIME> {
    let mut local = SYSTEMTIME::default();
    // An empty name means the zone was not found.
    let known = zone.TimeZoneKeyName[0] != 0;
    unsafe { (known && SystemTimeToTzSpecificLocalTimeEx(Some(zone), utc, &mut local).is_ok()).then_some(local) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_knows_every_city() {
        for (city, name) in CITIES {
            assert!(find_zone(name).is_some(), "{city}");
        }
    }

    #[test]
    fn summer_time_is_applied() {
        let noon = |month| SYSTEMTIME { wYear: 2026, wMonth: month, wDay: 15, wHour: 12, ..Default::default() };
        let london = find_zone("GMT Standard Time").unwrap();
        assert_eq!(local_time(&london, &noon(1)).unwrap().wHour, 12);
        assert_eq!(local_time(&london, &noon(7)).unwrap().wHour, 13);
    }
}
