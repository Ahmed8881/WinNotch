//! Text being typed.

const LIMIT: usize = 100_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
}

#[derive(Debug, Default)]
pub struct Editor {
    text: String,
    /// Byte offset, always between two characters.
    caret: usize,
    lines: bool,
    /// Characters beyond the first 65,536 arrive in two halves.
    half: Option<u16>,
}

impl Editor {
    pub fn new(text: &str, lines: bool) -> Self {
        Self { text: text.into(), caret: text.len(), lines, half: None }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn has_lines(&self) -> bool {
        self.lines
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.caret = 0;
    }

    /// Counted the way DirectWrite counts.
    pub fn caret(&self) -> u32 {
        self.text[..self.caret].encode_utf16().count() as u32
    }

    pub fn set_caret(&mut self, units: u32) {
        let mut seen = 0;
        self.caret = self
            .text
            .char_indices()
            .find(|(_, c)| {
                seen += c.len_utf16() as u32;
                seen > units
            })
            .map_or(self.text.len(), |(at, _)| at);
    }

    /// One unit from the keyboard. Control characters are the caller's business.
    pub fn typed(&mut self, unit: u16) {
        let units = [self.half.take().unwrap_or(unit), unit];
        if (0xD800..0xDC00).contains(&unit) {
            self.half = Some(unit);
            return;
        }
        let start = if units[0] == unit { 1 } else { 0 };
        if let Ok(text) = String::from_utf16(&units[start..]) {
            self.insert(&text);
        }
    }

    pub fn insert(&mut self, text: &str) {
        let text: String =
            text.replace("\r\n", "\n").chars().map(|c| if c == '\n' && !self.lines { ' ' } else { c }).collect();
        if self.text.len() + text.len() <= LIMIT {
            self.text.insert_str(self.caret, &text);
            self.caret += text.len();
        }
    }

    pub fn backspace(&mut self) {
        if let Some(c) = self.text[..self.caret].chars().next_back() {
            self.caret -= c.len_utf8();
            self.text.remove(self.caret);
        }
    }

    pub fn delete(&mut self) {
        if self.caret < self.text.len() {
            self.text.remove(self.caret);
        }
    }

    pub fn step(&mut self, step: Step) {
        let (before, after) = self.text.split_at(self.caret);
        let start = before.rfind('\n').map_or(0, |at| at + 1);
        let end = self.caret + after.find('\n').unwrap_or(after.len());
        let column = before[start..].chars().count();
        self.caret = match step {
            Step::Left => self.caret - before.chars().next_back().map_or(0, char::len_utf8),
            Step::Right => self.caret + after.chars().next().map_or(0, char::len_utf8),
            Step::Home => start,
            Step::End => end,
            Step::Up if start == 0 => 0,
            Step::Up => self.at_column(self.text[..start - 1].rfind('\n').map_or(0, |at| at + 1), column),
            Step::Down if end == self.text.len() => end,
            Step::Down => self.at_column(end + 1, column),
        };
    }

    fn at_column(&self, start: usize, column: usize) -> usize {
        let line = self.text[start..].split('\n').next().unwrap_or_default();
        start + line.char_indices().nth(column).map_or(line.len(), |(at, _)| at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_around_wide_characters() {
        let mut e = Editor::new("aé", false);
        for unit in "😀".encode_utf16() {
            e.typed(unit);
        }
        assert_eq!((e.text(), e.caret()), ("aé😀", 4));
        e.step(Step::Left);
        e.backspace();
        assert_eq!((e.text(), e.caret()), ("a😀", 1));
        e.delete();
        e.delete();
        assert_eq!(e.text(), "a");
        e.set_caret(99);
        e.typed(u16::from(b'z'));
        assert_eq!(e.text(), "az");
    }

    #[test]
    fn moves_between_lines() {
        let mut e = Editor::new("long line\nab\nthird", true);
        e.step(Step::Up);
        assert_eq!(e.caret(), 12);
        e.step(Step::Home);
        e.step(Step::Up);
        assert_eq!(e.caret(), 0);
        e.step(Step::End);
        e.step(Step::Down);
        assert_eq!(e.caret(), 12);
    }

    #[test]
    fn one_line_fields_stay_on_one_line() {
        let mut e = Editor::new("", false);
        e.insert("a\r\nb");
        assert_eq!(e.text(), "a b");
    }
}
