//! Recent copied text, newest first. Kept in memory only.

use windows::{
    core::{w, Result, PCWSTR},
    Win32::{
        Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND},
        System::{
            DataExchange::*,
            Memory::*,
            Ole::{CF_BITMAP, CF_HDROP, CF_UNICODETEXT},
            Threading::Sleep,
        },
    },
};

pub const LIMIT: usize = 20;
/// shortcut: longer text is not kept, so history cannot use much memory; store it on disk if people need it.
const MAX_BYTES: usize = 512 * 1024;

#[derive(Default)]
pub struct History {
    /// Pinned ones first.
    list: Vec<String>,
    pinned: usize,
}

impl History {
    pub fn add(&mut self, text: String) {
        if text.trim().is_empty() || self.list[..self.pinned].contains(&text) {
            return;
        }
        self.list.retain(|old| *old != text);
        self.list.insert(self.pinned, text);
        self.list.truncate(LIMIT);
    }

    pub fn items(&self) -> &[String] {
        &self.list
    }

    pub fn pinned(&self) -> usize {
        self.pinned
    }

    /// Pinned texts stay on top, and are not forgotten with the others.
    pub fn pin(&mut self, index: usize) {
        if index >= self.list.len() {
            return;
        }
        let text = self.list.remove(index);
        if index < self.pinned {
            self.pinned -= 1;
            self.list.insert(self.pinned, text);
        } else {
            self.list.insert(self.pinned, text);
            // One place always stays free for what is copied next.
            self.pinned = (self.pinned + 1).min(LIMIT - 1);
        }
    }

    /// Without the pinned ones, unless nothing else is left.
    pub fn clear(&mut self) {
        if self.list.len() == self.pinned {
            self.pinned = 0;
        }
        self.list.truncate(self.pinned);
    }

    pub fn clear_all(&mut self) {
        *self = Self::default();
    }
}

/// The copied text, or `None` when there is none, it is private, or the clipboard stayed busy.
pub fn read(window: HWND) -> Option<String> {
    let _open = Open::new(window).ok()?;
    unsafe {
        // Password managers mark what they copy with these.
        if has(w!("ExcludeClipboardContentFromMonitorProcessing")) {
            return None;
        }
        let allowed = bytes(RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")));
        if allowed.is_some_and(|flag| flag.first() == Some(&0)) {
            return None;
        }
        let units: Vec<u16> = bytes(CF_UNICODETEXT.0.into())?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| u16::from_ne_bytes(pair))
            .take_while(|&unit| unit != 0)
            .collect();
        Some(String::from_utf16_lossy(&units))
    }
}

/// A picture was copied: `Some(true)` for a screenshot, which unlike other pictures comes with nothing else.
pub fn picture() -> Option<bool> {
    unsafe {
        IsClipboardFormatAvailable(CF_BITMAP.0.into()).ok()?;
        if has(w!("ExcludeClipboardContentFromMonitorProcessing")) {
            return None;
        }
        Some(!has(w!("HTML Format")) && IsClipboardFormatAvailable(CF_HDROP.0.into()).is_err())
    }
}

pub fn write(window: HWND, text: &str) -> Result<()> {
    let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let _open = Open::new(window)?;
    unsafe {
        EmptyClipboard()?;
        let memory = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2)?;
        let place = GlobalLock(memory).cast::<u16>();
        if !place.is_null() {
            place.copy_from_nonoverlapping(units.as_ptr(), units.len());
            let _ = GlobalUnlock(memory);
        }
        // Windows owns the memory once this succeeds.
        if let Err(error) = SetClipboardData(CF_UNICODETEXT.0.into(), Some(HANDLE(memory.0))) {
            let _ = GlobalFree(Some(memory));
            return Err(error);
        }
    }
    Ok(())
}

unsafe fn has(name: PCWSTR) -> bool {
    IsClipboardFormatAvailable(RegisterClipboardFormatW(name)).is_ok()
}

unsafe fn bytes(format: u32) -> Option<Vec<u8>> {
    IsClipboardFormatAvailable(format).ok()?;
    let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
    let size = GlobalSize(memory);
    if size > MAX_BYTES {
        return None;
    }
    let place = GlobalLock(memory).cast::<u8>();
    if place.is_null() {
        return None;
    }
    let copy = std::slice::from_raw_parts(place, size).to_vec();
    let _ = GlobalUnlock(memory);
    Some(copy)
}

struct Open;

impl Open {
    /// The app that just copied may still hold the clipboard, so this tries a few times.
    fn new(window: HWND) -> Result<Self> {
        let mut tries = 0;
        loop {
            match unsafe { OpenClipboard(Some(window)) } {
                Ok(()) => return Ok(Self),
                Err(error) if tries == 4 => return Err(error),
                Err(_) => unsafe { Sleep(10) },
            }
            tries += 1;
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copying_again_moves_to_top_and_blank_is_ignored() {
        let mut history = History::default();
        for text in ["a", "b", "a", "  "] {
            history.add(text.into());
        }
        assert_eq!(history.items(), ["a", "b"]);
    }

    #[test]
    fn drops_the_oldest_past_the_limit() {
        let mut history = History::default();
        for i in 0..=LIMIT {
            history.add(i.to_string());
        }
        assert_eq!(history.items().len(), LIMIT);
        assert!(!history.items().contains(&"0".to_string()));
    }

    #[test]
    fn pinned_texts_stay() {
        let mut history = History::default();
        for text in ["a", "b", "c"] {
            history.add(text.into());
        }
        history.pin(2);
        history.add("d".into());
        history.add("a".into());
        assert_eq!((history.items(), history.pinned()), (&["a", "d", "c", "b"].map(String::from)[..], 1));
        history.clear();
        assert_eq!(history.items(), ["a"]);
        history.pin(0);
        assert_eq!(history.pinned(), 0);
        history.clear();
        assert!(history.items().is_empty());
    }
}
