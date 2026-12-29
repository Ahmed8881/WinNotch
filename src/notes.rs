//! Notes that stay with the notch.

use std::io;

use crate::{
    editor::Editor,
    panel::{self, button, icon, label, Action, Item, Look, ROWS, WIDTH},
    store,
};

const FILE: &str = "notes.txt";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    New,
    Open(usize),
    Close,
    Pin,
    Delete,
}

#[derive(Debug, PartialEq)]
struct Note {
    pinned: bool,
    text: String,
}

pub struct Notes {
    /// Pinned ones first.
    list: Vec<Note>,
    open: Option<usize>,
    pub editor: Editor,
    /// Delete was pressed once.
    sure: bool,
}

impl Notes {
    pub fn load() -> Self {
        let list = parse(&store::load(FILE));
        Self { list, open: None, editor: Editor::default(), sure: false }
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn act(&mut self, act: Act) -> io::Result<()> {
        let sure = std::mem::take(&mut self.sure);
        match act {
            Act::New => {
                let at = self.list.iter().filter(|note| note.pinned).count();
                self.list.insert(at, Note { pinned: false, text: String::new() });
                self.edit(at);
                Ok(())
            }
            Act::Open(index) if index < self.list.len() => {
                self.edit(index);
                Ok(())
            }
            Act::Open(_) => Ok(()),
            Act::Close => {
                let saved = self.save();
                self.open = None;
                self.list.retain(|note| !note.text.trim().is_empty());
                saved
            }
            Act::Pin => {
                let Some(index) = self.open else { return Ok(()) };
                let mut note = self.list.remove(index);
                note.pinned = !note.pinned;
                let at = if note.pinned { 0 } else { self.list.iter().filter(|note| note.pinned).count() };
                self.list.insert(at, note);
                self.open = Some(at);
                self.save()
            }
            Act::Delete if !sure => {
                self.sure = true;
                Ok(())
            }
            Act::Delete => {
                if let Some(index) = self.open.take() {
                    self.list.remove(index);
                }
                self.save()
            }
        }
    }

    fn edit(&mut self, index: usize) {
        self.open = Some(index);
        self.editor = Editor::new(&self.list[index].text, true);
    }

    pub fn save(&mut self) -> io::Result<()> {
        if let Some(index) = self.open {
            self.list[index].text = self.editor.text().into();
        }
        store::save(FILE, &format(&self.list))
    }

    pub fn items(&self, scroll: usize, typing: bool) -> Vec<Item> {
        let mut items = Vec::new();
        if let Some(index) = self.open {
            items.push(panel::field(48.0, 192.0, &self.editor, typing, "Write something"));
            let pin = if self.list[index].pinned { "Unpin" } else { "Pin" };
            let delete = if self.sure { "Really?" } else { "Delete" };
            for (left, text, act) in [(16.0, "Done", Act::Close), (264.0, pin, Act::Pin), (348.0, delete, Act::Delete)]
            {
                items.push(button((left, 200.0, left + 76.0, 230.0), Look::Button, text, Action::Note(act)));
            }
            return items;
        }
        if self.list.is_empty() {
            items.push(label(110.0, 40.0, Look::Muted, "No notes yet"));
        }
        for (row, (index, note)) in self.list.iter().enumerate().skip(scroll).take(ROWS).enumerate() {
            let area = panel::row_area(row);
            items.push(button(area, Look::Row, &panel::first_line(&note.text), Action::Note(Act::Open(index))));
            if note.pinned {
                items.push(Item { area, look: Look::RowIcon, text: icon::PIN.into(), action: None });
            }
        }
        items.push(button((WIDTH - 96.0, 196.0, WIDTH - 16.0, 226.0), Look::Button, "New", Action::Note(Act::New)));
        items
    }
}

fn parse(text: &str) -> Vec<Note> {
    text.lines()
        .filter_map(|line| match store::fields(line).as_slice() {
            [pinned, text] => Some(Note { pinned: pinned == "1", text: text.clone() }),
            _ => None,
        })
        .collect()
}

fn format(list: &[Note]) -> String {
    let filled = list.iter().filter(|note| !note.text.trim().is_empty());
    filled.map(|note| store::line(&[if note.pinned { "1" } else { "0" }, &note.text])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_survive_saving() {
        let notes = [("1", "a\nb\tc"), ("0", "two")].map(|(p, t)| Note { pinned: p == "1", text: t.into() });
        assert_eq!(parse(&format(&notes)), notes);
    }

    #[test]
    fn delete_asks_first() {
        let list = vec![Note { pinned: false, text: "keep".into() }];
        let mut notes = Notes { list, open: Some(0), editor: Editor::new("keep", true), sure: false };
        notes.act(Act::Delete).unwrap();
        assert_eq!(notes.len(), 1);
        // Doing anything else takes the question back.
        notes.act(Act::Open(0)).unwrap();
        notes.act(Act::Delete).unwrap();
        assert_eq!(notes.len(), 1);
    }
}
