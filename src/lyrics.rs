//! Lines of the song that is playing, from lrclib.net. Only used when turned on.

use serde_json::Value;

use crate::{
    media::Track,
    net::{escape, Topic},
};

#[derive(Default)]
pub struct Lyrics {
    /// Title and artist.
    song: (String, String),
    /// When each line starts, in milliseconds.
    lines: Vec<(i64, String)>,
}

impl Lyrics {
    /// The download to make when another song starts.
    pub fn follow(&mut self, track: &Track) -> Option<(Topic, String)> {
        let song = (track.title.clone(), track.artist.clone());
        if song == self.song || track.artist.is_empty() {
            return None;
        }
        let (title, artist) = (escape(&song.0), escape(&song.1));
        let url = format!("https://lrclib.net/api/get?track_name={title}&artist_name={artist}");
        self.lines.clear();
        self.song = song.clone();
        Some((Topic::Lyrics(song.0, song.1), url))
    }

    pub fn received(&mut self, title: String, artist: String, text: Option<&str>) {
        // The answer may be for a song that was skipped.
        if (title, artist) == self.song {
            let answer = text.and_then(|text| serde_json::from_str::<Value>(text).ok()).unwrap_or_default();
            self.lines = parse(answer["syncedLyrics"].as_str().unwrap_or_default());
        }
    }

    pub fn forget(&mut self) {
        *self = Self::default();
    }

    /// The line being sung, and how long until the next one.
    pub fn at(&self, position: i64) -> (Option<&str>, Option<u64>) {
        let next = self.lines.partition_point(|(start, _)| *start <= position);
        let line = next.checked_sub(1).map(|line| self.lines[line].1.as_str()).filter(|line| !line.is_empty());
        (line, self.lines.get(next).map(|(start, _)| (start - position) as u64))
    }
}

/// Reads lines such as "[01:02.50] words".
fn parse(text: &str) -> Vec<(i64, String)> {
    let line = |line: &str| {
        let (time, words) = line.strip_prefix('[')?.split_once(']')?;
        let (minutes, seconds) = time.split_once(':')?;
        let seconds: f64 = seconds.parse().ok()?;
        Some((minutes.parse::<i64>().ok()? * 60_000 + (seconds * 1000.0) as i64, words.trim().to_owned()))
    };
    let mut lines: Vec<_> = text.lines().filter_map(line).collect();
    lines.sort_by_key(|(start, _)| *start);
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_line_being_sung() {
        let lines = parse("[ti:Name]\n[00:10.00] one\n[00:12.50]\nnoise\n[01:00.00] two\n");
        let lyrics = Lyrics { song: Default::default(), lines };
        assert_eq!(lyrics.at(0), (None, Some(10_000)));
        assert_eq!(lyrics.at(10_000), (Some("one"), Some(2500)));
        assert_eq!(lyrics.at(13_000), (None, Some(47_000)));
        assert_eq!(lyrics.at(99_000), (Some("two"), None));
    }

    #[test]
    fn late_answers_are_ignored() {
        let mut lyrics = Lyrics { song: ("b".into(), "x".into()), lines: Vec::new() };
        let answer = r#"{"syncedLyrics":"[00:01.00] la"}"#;
        lyrics.received("a".into(), "x".into(), Some(answer));
        assert!(lyrics.lines.is_empty());
        lyrics.received("b".into(), "x".into(), Some(answer));
        assert_eq!(lyrics.lines.len(), 1);
    }
}
