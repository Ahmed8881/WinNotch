//! Files parked on the notch. Only their places are kept; the files are never moved or copied.

use std::{
    io,
    path::{Path, PathBuf},
};

use windows::{
    core::{Result, HSTRING},
    Win32::{
        Foundation::HWND,
        System::{Com::IDataObject, Ole::*},
        UI::Shell::*,
    },
};

use crate::{
    panel::{self, button, icon, label, Action, Item, Look, ROWS, WIDTH},
    store,
};

const FILE: &str = "shelf.txt";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Open(usize),
    Remove(usize),
    Clear,
}

/// Each file with its size, which is looked up once: a network drive can be slow.
pub struct Shelf(Vec<(PathBuf, String)>);

impl Shelf {
    pub fn load() -> Self {
        Self(store::load(FILE).lines().map(|path| (path.into(), String::new())).collect())
    }

    pub fn refresh(&mut self) {
        for (path, details) in &mut self.0 {
            *details = describe(path);
        }
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn path(&self, index: usize) -> Option<&Path> {
        self.0.get(index).map(|(path, _)| path.as_path())
    }

    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.0.iter().map(|(path, _)| path.as_path())
    }

    pub fn add(&mut self, paths: Vec<PathBuf>) -> io::Result<()> {
        self.0.retain(|(path, _)| !paths.contains(path));
        self.0.splice(0..0, paths.into_iter().map(|path| (path, String::new())));
        self.refresh();
        self.save()
    }

    pub fn act(&mut self, act: Act) -> io::Result<()> {
        match act {
            Act::Open(_) => return Ok(()),
            Act::Remove(index) if index < self.0.len() => {
                self.0.remove(index);
            }
            Act::Remove(_) => {}
            Act::Clear => self.0.clear(),
        }
        self.save()
    }

    fn save(&self) -> io::Result<()> {
        store::save(FILE, &self.0.iter().map(|(path, _)| format!("{}\n", path.display())).collect::<String>())
    }

    pub fn items(&self, scroll: usize) -> Vec<Item> {
        if self.0.is_empty() {
            return vec![label(110.0, 40.0, Look::Muted, "Drop files on the notch to keep them here")];
        }
        let mut items = Vec::new();
        for (row, (index, (path, details))) in self.0.iter().enumerate().skip(scroll).take(ROWS).enumerate() {
            let (left, top, right, bottom) = panel::row_area(row);
            let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
            let area = (left, top, right - 38.0, bottom);
            items.push(button(area, Look::Row, &name, Action::Shelf(Act::Open(index))));
            items.push(Item { area, look: Look::Value, text: details.clone(), action: None });
            let remove = Action::Shelf(Act::Remove(index));
            items.push(button((right - 32.0, top, right, bottom), Look::Icon, icon::CLOSE, remove));
        }
        let area = (WIDTH - 96.0, 196.0, WIDTH - 16.0, 226.0);
        items.push(button(area, Look::Button, "Clear", Action::Shelf(Act::Clear)));
        items
    }
}

fn describe(path: &Path) -> String {
    match path.metadata() {
        Err(_) => "Missing".into(),
        Ok(data) if data.is_dir() => "Folder".into(),
        Ok(data) => size(data.len()),
    }
}

pub fn size(bytes: u64) -> String {
    let mut value = bytes as f64;
    for unit in ["B", "KB", "MB", "GB"] {
        if value < 1000.0 {
            return if value < 10.0 && unit != "B" {
                format!("{value:.1} {unit}")
            } else {
                format!("{value:.0} {unit}")
            };
        }
        value /= 1024.0;
    }
    format!("{value:.1} TB")
}

/// The files in a drop, which this call also ends.
pub fn dropped(drop: HDROP) -> Vec<PathBuf> {
    unsafe {
        let count = DragQueryFileW(drop, u32::MAX, None);
        let paths = (0..count)
            .map(|index| {
                let mut buffer = vec![0; DragQueryFileW(drop, index, None) as usize + 1];
                let length = DragQueryFileW(drop, index, Some(&mut buffer)) as usize;
                PathBuf::from(String::from_utf16_lossy(&buffer[..length]))
            })
            .collect();
        DragFinish(drop);
        paths
    }
}

/// Lets the user drop the file somewhere else. Returns when they let go.
pub fn drag(window: HWND, path: &Path) -> Result<()> {
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let data: IDataObject = item.BindToHandler(None, &BHID_DataObject)?;
        SHDoDragDrop(Some(window), &data, None, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_well() {
        assert_eq!(
            [0, 999, 1000, 1536, 20_480, 5 << 30].map(size),
            ["0 B", "999 B", "1.0 KB", "1.5 KB", "20 KB", "5.0 GB"]
        );
    }
}
