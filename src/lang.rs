//! Texts in the user's language. Anything without a translation stays in English.

use std::{cell::RefCell, collections::HashMap};

use windows::Win32::Globalization::GetUserDefaultLocaleName;

use crate::settings::{Choice, Language};

/// The first line names the languages; each other line is one text in all of them.
const TEXTS: &str = include_str!("lang.txt");

thread_local! {
    static CURRENT: RefCell<HashMap<&'static str, &'static str>> = RefCell::default();
}

pub fn set(language: Language) {
    let code = match language {
        Language::Windows => windows_language(),
        language => language.saved().into(),
    };
    CURRENT.set(table(&code));
}

pub fn tr(text: &str) -> &str {
    CURRENT.with_borrow(|table| table.get(text).copied()).unwrap_or(text)
}

fn table(code: &str) -> HashMap<&'static str, &'static str> {
    let mut lines = TEXTS.lines();
    let column = lines.next().and_then(|names| names.split('|').position(|name| name == code));
    let Some(column) = column.filter(|column| *column > 0) else { return HashMap::new() };
    lines.filter_map(|line| Some((line.split('|').next()?, line.split('|').nth(column)?))).collect()
}

fn windows_language() -> String {
    let mut name = [0u16; 85];
    let length = unsafe { GetUserDefaultLocaleName(&mut name) }.max(1) as usize - 1;
    String::from_utf16_lossy(&name[..length]).split('-').next().unwrap_or_default().into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::FIELDS;

    #[test]
    fn every_line_has_every_language() {
        let count = TEXTS.lines().next().unwrap().split('|').count();
        for line in TEXTS.lines() {
            assert!(line.split('|').count() == count && line.split('|').all(|text| !text.is_empty()), "{line}");
        }
        for (language, code, _) in Language::ALL.iter().filter(|(language, ..)| *language != Language::Windows) {
            assert!(*language == Language::English || !table(code).is_empty(), "{code}");
        }
    }

    #[test]
    fn settings_are_translated() {
        let german = table("de");
        for (.., name) in FIELDS {
            assert!(german.contains_key(name), "{name}");
        }
        assert!(table("en").is_empty() && table("xx").is_empty());
    }
}
