//! Bookmarks, and a box that opens an address or searches the web.

use std::io;

use crate::{
    editor::Editor,
    panel::{self, button, icon, Action, Item, Look, WIDTH},
    store,
};

const FILE: &str = "links.txt";
pub const ROWS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Go,
    Save,
    Open(usize),
    Remove(usize),
}

pub struct Links {
    list: Vec<String>,
    pub editor: Editor,
}

impl Links {
    pub fn load() -> Self {
        let list = store::load(FILE).lines().filter_map(address).collect();
        Self { list, editor: Editor::default() }
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// Returns the address to open, if any.
    pub fn act(&mut self, act: Act) -> io::Result<Option<String>> {
        match act {
            Act::Go => {
                let text = self.editor.text().trim().to_owned();
                self.editor.clear();
                return Ok((!text.is_empty()).then(|| address(&text).unwrap_or_else(|| search(&text))));
            }
            Act::Open(index) => return Ok(self.list.get(index).cloned()),
            Act::Save => {
                let Some(address) = address(self.editor.text()) else { return Ok(None) };
                self.list.retain(|link| *link != address);
                self.list.insert(0, address);
                self.editor.clear();
            }
            Act::Remove(index) if index < self.list.len() => {
                self.list.remove(index);
            }
            Act::Remove(_) => {}
        }
        store::save(FILE, &self.list.iter().map(|link| format!("{link}\n")).collect::<String>())?;
        Ok(None)
    }

    pub fn items(&self, scroll: usize, typing: bool) -> Vec<Item> {
        let mut items = vec![panel::field(48.0, 80.0, &self.editor, typing, "Search, or type an address")];
        // Only an address can be kept.
        if address(self.editor.text()).is_some() {
            items[0].area.2 = WIDTH - 98.0;
            items.push(button((WIDTH - 92.0, 48.0, WIDTH - 16.0, 80.0), Look::Button, "Save", Action::Link(Act::Save)));
        }
        for (row, (index, link)) in self.list.iter().enumerate().skip(scroll).take(ROWS).enumerate() {
            let (left, top, right, bottom) = panel::row_area(row + 1);
            let name = link.split_once("://").map_or(link.as_str(), |(_, rest)| rest).trim_end_matches('/');
            items.push(button((left, top, right - 38.0, bottom), Look::Row, name, Action::Link(Act::Open(index))));
            let remove = Action::Link(Act::Remove(index));
            items.push(button((right - 32.0, top, right, bottom), Look::Icon, icon::CLOSE, remove));
        }
        items
    }
}

/// The full web address, or `None` when the text is not one.
fn address(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() || text.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let (scheme, rest) = text.split_once("://").unwrap_or(("https", text));
    let host = rest.split(['/', '?', '#']).next()?;
    // Never a file, a program or another app's own scheme.
    let web = matches!(scheme.to_lowercase().as_str(), "http" | "https");
    let named = host.split(':').next().is_some_and(|name| {
        name == "localhost" || name.split('.').count() > 1 && name.split('.').all(|part| !part.is_empty())
    });
    (web && named).then(|| format!("{}://{rest}", scheme.to_lowercase()))
}

fn search(text: &str) -> String {
    let mut url = String::from("https://www.google.com/search?q=");
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() {
            url.push(byte as char);
        } else {
            url += &format!("%{byte:02X}");
        }
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_addresses_from_searches() {
        assert_eq!(address(" github.com/a?b "), Some("https://github.com/a?b".into()));
        assert_eq!(address("HTTP://localhost:80/x"), Some("http://localhost:80/x".into()));
        for text in ["", "rust", "what is 3.5", "file://c.d/x", "C:\\a.exe", "javascript:a.b", "a..b", "ms-settings:x"]
        {
            assert_eq!(address(text), None, "{text}");
        }
    }

    #[test]
    fn searches_are_escaped() {
        assert_eq!(search("a&b é"), "https://www.google.com/search?q=a%26b%20%C3%A9");
    }
}
