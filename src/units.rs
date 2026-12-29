//! Unit conversion.

use crate::{
    editor::Editor,
    panel::{self, button, label, Action, Item, Look, WIDTH},
};

/// Name, how many of the first unit it is worth, and where its zero sits.
type Unit = (&'static str, f64, f64);

const KINDS: &[(&str, &[Unit])] = &[
    (
        "Length",
        &[
            ("m", 1.0, 0.0),
            ("ft", 0.3048, 0.0),
            ("in", 0.0254, 0.0),
            ("cm", 0.01, 0.0),
            ("mm", 0.001, 0.0),
            ("km", 1000.0, 0.0),
            ("mi", 1609.344, 0.0),
            ("yd", 0.9144, 0.0),
            ("nmi", 1852.0, 0.0),
            ("µm", 1e-6, 0.0),
        ],
    ),
    (
        "Weight",
        &[
            ("kg", 1.0, 0.0),
            ("lb", 0.453_592_37, 0.0),
            ("g", 0.001, 0.0),
            ("oz", 0.028_349_523_125, 0.0),
            ("st", 6.350_293_18, 0.0),
            ("mg", 1e-6, 0.0),
            ("t", 1000.0, 0.0),
        ],
    ),
    ("Temperature", &[("°C", 1.0, 0.0), ("°F", 5.0 / 9.0, -32.0), ("K", 1.0, -273.15)]),
    (
        "Volume",
        &[
            ("L", 1.0, 0.0),
            ("ml", 0.001, 0.0),
            ("gal", 3.785_411_784, 0.0),
            ("cup", 0.236_588_236_5, 0.0),
            ("fl oz", 0.029_573_529_562_5, 0.0),
            ("tbsp", 0.014_786_764_781_25, 0.0),
            ("tsp", 0.004_928_921_593_75, 0.0),
            ("m³", 1000.0, 0.0),
        ],
    ),
    (
        "Speed",
        &[("km/h", 1.0, 0.0), ("mph", 1.609_344, 0.0), ("m/s", 3.6, 0.0), ("kn", 1.852, 0.0), ("ft/s", 1.097_28, 0.0)],
    ),
    (
        "Data",
        &[
            ("MB", 1.0, 0.0),
            ("GB", 1024.0, 0.0),
            ("KB", 1.0 / 1024.0, 0.0),
            ("TB", 1_048_576.0, 0.0),
            ("B", 1.0 / 1_048_576.0, 0.0),
            ("Mbit", 0.125, 0.0),
            ("Gbit", 128.0, 0.0),
            ("Kbit", 0.125 / 1024.0, 0.0),
        ],
    ),
    (
        "Time",
        &[
            ("min", 1.0, 0.0),
            ("h", 60.0, 0.0),
            ("s", 1.0 / 60.0, 0.0),
            ("ms", 1.0 / 60_000.0, 0.0),
            ("days", 1440.0, 0.0),
            ("weeks", 10_080.0, 0.0),
            ("years", 525_960.0, 0.0),
        ],
    ),
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Pick {
    Kind,
    From,
    To,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    PickKind,
    PickFrom,
    PickTo,
    Choose(usize),
    Swap,
}

pub struct Units {
    kind: usize,
    from: usize,
    to: usize,
    pick: Option<Pick>,
    pub editor: Editor,
}

impl Default for Units {
    fn default() -> Self {
        Self { kind: 0, from: 0, to: 1, pick: None, editor: Editor::new("1", false) }
    }
}

impl Units {
    pub fn act(&mut self, act: Act) {
        match act {
            Act::PickKind => self.pick = Some(Pick::Kind),
            Act::PickFrom => self.pick = Some(Pick::From),
            Act::PickTo => self.pick = Some(Pick::To),
            Act::Swap => std::mem::swap(&mut self.from, &mut self.to),
            Act::Choose(index) => match self.pick.take() {
                Some(Pick::Kind) => (self.kind, self.from, self.to) = (index, 0, 1),
                Some(Pick::From) => self.from = index,
                Some(Pick::To) => self.to = index,
                None => {}
            },
        }
    }

    pub fn items(&self, typing: bool) -> Vec<Item> {
        let (kind, units) = KINDS[self.kind];
        if let Some(pick) = self.pick {
            let names: Vec<&str> = match pick {
                Pick::Kind => KINDS.iter().map(|(name, _)| *name).collect(),
                _ => units.iter().map(|(name, ..)| *name).collect(),
            };
            let grid = names.iter().enumerate().map(|(index, name)| {
                let (left, top) = (16.0 + (index % 4) as f32 * 103.0, 48.0 + (index / 4) as f32 * 40.0);
                button((left, top, left + 97.0, top + 34.0), Look::Button, name, Action::Unit(Act::Choose(index)))
            });
            return grid.collect();
        }
        let mut field = panel::field(92.0, 124.0, &self.editor, typing, "Number");
        field.area.2 = 164.0;
        let result = number(self.editor.text()).map(|value| show(convert(value, units[self.from], units[self.to])));
        vec![
            button((16.0, 48.0, WIDTH - 16.0, 80.0), Look::Button, kind, Action::Unit(Act::PickKind)),
            field,
            button((170.0, 92.0, 258.0, 124.0), Look::Button, units[self.from].0, Action::Unit(Act::PickFrom)),
            button((264.0, 92.0, 330.0, 124.0), Look::Button, "to", Action::Unit(Act::Swap)),
            button((336.0, 92.0, WIDTH - 16.0, 124.0), Look::Button, units[self.to].0, Action::Unit(Act::PickTo)),
            label(148.0, 56.0, Look::Heading, &result.unwrap_or_else(|| "-".into())),
        ]
    }
}

fn convert(value: f64, from: Unit, to: Unit) -> f64 {
    (value + from.2) * from.1 / to.1 - to.2
}

/// Accepts a comma as the decimal mark.
fn number(text: &str) -> Option<f64> {
    text.trim().replace(',', ".").parse().ok().filter(|value: &f64| value.is_finite())
}

/// Up to seven meaningful digits, without trailing zeros.
fn show(value: f64) -> String {
    if value != 0.0 && !(1e-6..1e12).contains(&value.abs()) {
        return format!("{value:.4e}");
    }
    let whole = value.abs().max(1.0).log10().floor() as usize + 1;
    let text = format!("{value:.*}", 7usize.saturating_sub(whole).max(if value.abs() < 0.01 { 9 } else { 0 }));
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').into()
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(kind: &str, value: f64, from: &str, to: &str) -> String {
        let units = KINDS.iter().find(|(name, _)| *name == kind).unwrap().1;
        let unit = |name| *units.iter().find(|(unit, ..)| *unit == name).unwrap();
        show(convert(value, unit(from), unit(to)))
    }

    #[test]
    fn converts() {
        assert_eq!(ask("Temperature", 100.0, "°C", "°F"), "212");
        assert_eq!(ask("Temperature", -40.0, "°F", "°C"), "-40");
        assert_eq!(ask("Temperature", 0.0, "K", "°C"), "-273.15");
        assert_eq!(ask("Length", 1.0, "mi", "km"), "1.609344");
        assert_eq!(ask("Length", 1.0, "mm", "m"), "0.001");
        assert_eq!(ask("Weight", 10.0, "kg", "lb"), "22.04623");
        assert_eq!(ask("Data", 1.0, "TB", "B"), "1.0995e12");
        assert_eq!(ask("Speed", 1000.0, "km/h", "km/h"), "1000");
    }

    #[test]
    fn only_numbers_are_numbers() {
        assert_eq!(number(" 1,5 "), Some(1.5));
        for text in ["", "abc", "inf", "NaN", "1 2"] {
            assert_eq!(number(text), None);
        }
    }
}
