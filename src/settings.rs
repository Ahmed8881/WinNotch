//! Preferences, saved as `name=value` lines.

use std::{fs, io, path::PathBuf};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub eyes: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { eyes: true }
    }
}

impl Settings {
    pub fn load() -> Self {
        path().and_then(|p| fs::read_to_string(p).ok()).map_or_else(Self::default, |text| Self::parse(&text))
    }

    pub fn save(&self) -> io::Result<()> {
        let path = path().ok_or(io::ErrorKind::NotFound)?;
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        // Written beside the real file first, so a crash cannot leave half a file.
        let draft = path.with_extension("tmp");
        fs::write(&draft, self.format())?;
        fs::rename(draft, path)
    }

    fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for (name, value) in text.lines().filter_map(|line| line.split_once('=')) {
            if let ("eyes", Ok(on)) = (name.trim(), value.trim().parse()) {
                settings.eyes = on;
            }
        }
        settings
    }

    fn format(&self) -> String {
        format!("eyes={}\n", self.eyes)
    }
}

fn path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("WinNotch").join("settings.txt"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let off = Settings { eyes: false };
        assert_eq!(Settings::parse(&off.format()), off);
    }

    #[test]
    fn damaged_file_falls_back_to_defaults() {
        assert_eq!(Settings::parse("eyes=maybe\nnonsense\n=\n"), Settings::default());
    }
}
