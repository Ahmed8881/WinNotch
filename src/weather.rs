//! The weather in one city, from open-meteo.com. Nothing is sent until a city is searched for.

use std::io;

use serde_json::Value;

use crate::{
    dates::{from_civil, weekday},
    editor::Editor,
    net::{escape, Topic},
    panel::{self, button, label, Action, Item, Look, WIDTH},
    store,
};

const FILE: &str = "weather.txt";
const FRESH: u64 = 30 * 60_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Search,
    Choose(usize),
    Unit,
    /// Pick another city.
    Change,
}

#[derive(Clone, Debug, PartialEq)]
struct Place {
    name: String,
    latitude: f64,
    longitude: f64,
}

#[derive(Debug, PartialEq)]
struct Report {
    temperature: f64,
    feels: f64,
    humidity: f64,
    wind: f64,
    code: i64,
    day: bool,
    /// Hour, temperature, code.
    hours: Vec<(String, f64, i64)>,
    /// Weekday from Monday, highest, lowest, code.
    days: Vec<(i64, f64, f64, i64)>,
}

pub struct Weather {
    place: Option<Place>,
    pub fahrenheit: bool,
    pub editor: Editor,
    found: Vec<Place>,
    report: Option<Report>,
    fetched: u64,
    note: &'static str,
}

const WHERE: &str = "City names and forecasts come from open-meteo.com";

impl Weather {
    pub fn load() -> Self {
        let fields = store::fields(store::load(FILE).trim_end_matches('\n'));
        let place = match fields.as_slice() {
            [_, name, latitude, longitude] => latitude
                .parse()
                .ok()
                .zip(longitude.parse().ok())
                .map(|(latitude, longitude)| Place { name: name.clone(), latitude, longitude }),
            _ => None,
        };
        Self {
            place,
            fahrenheit: fields[0] == "F",
            editor: Editor::default(),
            found: Vec::new(),
            report: None,
            fetched: 0,
            note: WHERE,
        }
    }

    pub fn choosing(&self) -> bool {
        self.place.is_none()
    }

    fn save(&self) -> io::Result<()> {
        let unit = if self.fahrenheit { "F" } else { "C" };
        let Some(place) = &self.place else { return Ok(()) };
        let (latitude, longitude) = (place.latitude.to_string(), place.longitude.to_string());
        store::save(FILE, &store::line(&[unit, &place.name, &latitude, &longitude]))
    }

    pub fn act(&mut self, act: Act) -> io::Result<()> {
        match act {
            Act::Choose(index) if index < self.found.len() => {
                self.place = Some(self.found.swap_remove(index));
                self.found.clear();
                self.editor.clear();
                (self.report, self.fetched, self.note) = (None, 0, "Loading");
            }
            Act::Unit => self.fahrenheit = !self.fahrenheit,
            Act::Change => {
                (self.place, self.note) = (None, WHERE);
                return Ok(());
            }
            Act::Choose(_) | Act::Search => return Ok(()),
        }
        self.save()
    }

    pub fn set_fahrenheit(&mut self, on: bool) -> io::Result<()> {
        self.fahrenheit = on;
        self.save()
    }

    pub fn search(&mut self) -> Option<(Topic, String)> {
        let name = self.editor.text().trim();
        if name.is_empty() {
            return None;
        }
        self.note = "Searching";
        let url = format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count=4", escape(name));
        Some((Topic::Cities, url))
    }

    /// The download to make when the forecast is missing or old.
    pub fn refresh(&mut self, now: u64) -> Option<(Topic, String)> {
        let place = self.place.as_ref()?;
        if self.fetched != 0 && now - self.fetched < FRESH {
            return None;
        }
        self.fetched = now;
        let url = format!(
            "https://api.open-meteo.com/v1/forecast?latitude={:.2}&longitude={:.2}\
             &current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code,is_day\
             &hourly=temperature_2m,weather_code&daily=weather_code,temperature_2m_max,temperature_2m_min\
             &timezone=auto&forecast_days=5&forecast_hours=6",
            place.latitude, place.longitude
        );
        Some((Topic::Weather, url))
    }

    pub fn cities(&mut self, text: Option<&str>) {
        self.found = text.and_then(parse_places).unwrap_or_default();
        self.note = match text {
            None => "Could not reach open-meteo.com",
            Some(_) if self.found.is_empty() => "No city with that name",
            Some(_) => "",
        };
    }

    pub fn forecast(&mut self, text: Option<&str>) {
        match text.and_then(parse_report) {
            Some(report) => self.report = Some(report),
            None => {
                self.note = "Could not get the forecast";
                // Tries again next time.
                self.fetched = 0;
            }
        }
    }

    fn degrees(&self, celsius: f64) -> String {
        let value = if self.fahrenheit { celsius * 1.8 + 32.0 } else { celsius };
        // Without a minus sign on zero.
        format!("{:.0}°", value.round() + 0.0)
    }

    pub fn items(&self, typing: bool) -> Vec<Item> {
        let plain = |area, look, text: &str| Item { area, look, text: text.into(), action: None };
        let Some(place) = &self.place else {
            let mut field = panel::field(48.0, 80.0, &self.editor, typing, "Your city");
            field.area.2 = WIDTH - 98.0;
            let area = (WIDTH - 92.0, 48.0, WIDTH - 16.0, 80.0);
            let mut items = vec![field, button(area, Look::Button, "Search", Action::Weather(Act::Search))];
            for (row, place) in self.found.iter().enumerate() {
                items.push(button(panel::row_area(row + 1), Look::Row, &place.name, Action::Weather(Act::Choose(row))));
            }
            if self.found.is_empty() {
                items.push(label(110.0, 40.0, Look::Muted, self.note));
            }
            return items;
        };
        let city = place.name.split(',').next().unwrap_or_default();
        let unit = if self.fahrenheit { "°F" } else { "°C" };
        let mut items = vec![
            button((WIDTH - 136.0, 48.0, WIDTH - 60.0, 76.0), Look::Button, "Change", Action::Weather(Act::Change)),
            button((WIDTH - 54.0, 48.0, WIDTH - 16.0, 76.0), Look::Button, unit, Action::Weather(Act::Unit)),
        ];
        let Some(report) = &self.report else {
            items.push(label(110.0, 40.0, Look::Muted, self.note));
            return items;
        };
        let (symbol, words) = sky(report.code, report.day);
        items.push(plain((12.0, 46.0, 60.0, 94.0), Look::Emoji, symbol));
        items.push(plain((56.0, 46.0, 146.0, 94.0), Look::Heading, &self.degrees(report.temperature)));
        items.push(plain((146.0, 46.0, 304.0, 70.0), Look::Name, city));
        items.push(plain((146.0, 68.0, 304.0, 92.0), Look::Name, words));
        let details = format!(
            "Feels like {}   Humidity {:.0}%   Wind {}",
            self.degrees(report.feels),
            report.humidity,
            if self.fahrenheit {
                format!("{:.0} mph", report.wind / 1.609)
            } else {
                format!("{:.0} km/h", report.wind)
            }
        );
        items.push(plain((16.0, 94.0, WIDTH - 16.0, 116.0), Look::Small, &details));
        for (column, (hour, temperature, code)) in report.hours.iter().take(6).enumerate() {
            let left = 16.0 + column as f32 * 68.5;
            let text = format!("{hour}  {}", self.degrees(*temperature));
            items.push(plain((left, 120.0, left + 65.0, 140.0), Look::Small, &text));
            items.push(plain((left, 138.0, left + 65.0, 160.0), Look::EmojiSmall, sky(*code, true).0));
        }
        for (column, (day, high, low, code)) in report.days.iter().take(5).enumerate() {
            let left = 16.0 + column as f32 * 82.4;
            let area = (left, 166.0, left + 78.0, 230.0);
            items.push(plain(area, Look::Card, ""));
            let name = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][*day as usize];
            items.push(plain((left, 168.0, area.2, 186.0), Look::Small, name));
            items.push(plain((left, 186.0, area.2, 208.0), Look::EmojiSmall, sky(*code, true).0));
            let range = format!("{} / {}", self.degrees(*high), self.degrees(*low));
            items.push(plain((left, 208.0, area.2, 226.0), Look::Small, &range));
        }
        items
    }
}

/// A symbol and words for the weather codes of the World Meteorological Organization.
fn sky(code: i64, day: bool) -> (&'static str, &'static str) {
    match code {
        0 if day => ("☀", "Clear"),
        0 => ("🌙", "Clear"),
        1 | 2 => ("⛅", "Partly cloudy"),
        3 => ("☁", "Cloudy"),
        45 | 48 => ("🌫", "Fog"),
        51..=57 => ("🌦", "Drizzle"),
        61..=67 | 80..=82 => ("🌧", "Rain"),
        71..=77 | 85 | 86 => ("❄", "Snow"),
        95..=99 => ("⛈", "Thunderstorm"),
        _ => ("☁", ""),
    }
}

fn parse_places(text: &str) -> Option<Vec<Place>> {
    let answer: Value = serde_json::from_str(text).ok()?;
    let place = |found: &Value| {
        let parts = ["name", "admin1", "country"].map(|key| found[key].as_str().unwrap_or_default());
        let parts: Vec<&str> = parts.into_iter().filter(|part| !part.is_empty()).collect();
        Some(Place {
            name: parts.join(", "),
            latitude: found["latitude"].as_f64()?,
            longitude: found["longitude"].as_f64()?,
        })
    };
    Some(answer["results"].as_array()?.iter().filter_map(place).take(4).collect())
}

fn parse_report(text: &str) -> Option<Report> {
    let answer: Value = serde_json::from_str(text).ok()?;
    let now = &answer["current"];
    let hours = (0..answer["hourly"]["time"].as_array()?.len()).filter_map(|at| {
        let hourly = &answer["hourly"];
        let hour = hourly["time"][at].as_str()?.get(11..13)?.into();
        Some((hour, hourly["temperature_2m"][at].as_f64()?, hourly["weather_code"][at].as_i64()?))
    });
    let days = (0..answer["daily"]["time"].as_array()?.len()).filter_map(|at| {
        let daily = &answer["daily"];
        let mut date = daily["time"][at].as_str()?.split('-').map(str::parse);
        let day = from_civil(date.next()?.ok()?, date.next()?.ok()?, date.next()?.ok()?);
        let (high, low) = (daily["temperature_2m_max"][at].as_f64()?, daily["temperature_2m_min"][at].as_f64()?);
        Some((weekday(day), high, low, daily["weather_code"][at].as_i64()?))
    });
    Some(Report {
        temperature: now["temperature_2m"].as_f64()?,
        feels: now["apparent_temperature"].as_f64()?,
        humidity: now["relative_humidity_2m"].as_f64()?,
        wind: now["wind_speed_10m"].as_f64()?,
        code: now["weather_code"].as_i64()?,
        day: now["is_day"].as_i64()? == 1,
        hours: hours.collect(),
        days: days.collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_forecast_and_skips_gaps() {
        let text = r#"{"current":{"temperature_2m":11.3,"apparent_temperature":-0.2,"relative_humidity_2m":75,
            "wind_speed_10m":15.5,"weather_code":3,"is_day":1},
            "hourly":{"time":["2026-12-29T14:00","2026-12-29T15:00"],"temperature_2m":[11.3,null],"weather_code":[3,3]},
            "daily":{"time":["2026-12-29"],"weather_code":[61],"temperature_2m_max":[12],"temperature_2m_min":[4.4]}}"#;
        let report = parse_report(text).unwrap();
        assert_eq!(report.hours, [("14".into(), 11.3, 3)]);
        assert_eq!(report.days, [(1, 12.0, 4.4, 61)]);
        for damaged in ["", "[]", "{}", r#"{"hourly":{"time":[1]},"daily":{"time":["x"]}}"#] {
            assert_eq!(parse_report(damaged), None);
        }
    }

    #[test]
    fn names_cities_in_full() {
        let text = r#"{"results":[{"name":"London","admin1":"Ontario","country":"Canada","latitude":43,"longitude":-81.2},
            {"name":"Broken"}]}"#;
        let places = parse_places(text).unwrap();
        assert_eq!((places.len(), places[0].name.as_str()), (1, "London, Ontario, Canada"));
    }
}
