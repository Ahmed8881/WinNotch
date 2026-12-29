//! Copies what WinNotch saved into the user's documents, and back.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Taken automatically when the newest copy is older than this.
pub const WEEK: i64 = 7;
const KEPT: usize = 10;

/// Copies saved files into a new folder with this name. Access keys are left out: they only open on this PC.
pub fn save(data: &Path, backups: &Path, name: &str) -> io::Result<PathBuf> {
    let folder = backups.join(name);
    fs::create_dir_all(&folder)?;
    copy(data, &folder)?;
    Ok(folder)
}

/// The folder names are dates, so the last one is the newest.
pub fn newest(backups: &Path) -> Option<String> {
    list(backups).pop()
}

/// What is there now is saved first, so this can be undone by hand.
pub fn restore(data: &Path, backups: &Path, name: &str) -> io::Result<()> {
    let from = backups.join(name);
    if !from.join("settings.txt").is_file() {
        return Err(io::ErrorKind::NotFound.into());
    }
    save(data, backups, "Before restoring")?;
    copy(&from, data)
}

/// Deletes the oldest automatic copies.
pub fn tidy(backups: &Path) -> io::Result<()> {
    let names = list(backups);
    let automatic: Vec<_> = names.iter().filter(|name| name.ends_with("weekly")).collect();
    for name in automatic.iter().rev().skip(KEPT) {
        let folder = backups.join(name);
        for file in files(&folder)? {
            fs::remove_file(file)?;
        }
        // Fails, and rightly, when the user put something else in it.
        let _ = fs::remove_dir(folder);
    }
    Ok(())
}

fn list(backups: &Path) -> Vec<String> {
    let entries = fs::read_dir(backups).into_iter().flatten().flatten();
    let mut names: Vec<_> = entries.filter_map(|entry| entry.file_name().into_string().ok()).collect();
    names.retain(|name| name.starts_with(|first: char| first.is_ascii_digit()));
    names.sort();
    names
}

fn files(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let paths = fs::read_dir(folder)?.map(|entry| Ok(entry?.path())).collect::<io::Result<Vec<_>>>()?;
    Ok(paths.into_iter().filter(|path| path.is_file() && path.extension().is_some_and(|e| e == "txt")).collect())
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    for file in files(from)? {
        fs::copy(&file, to.join(file.file_name().unwrap_or_default()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_restores_and_tidies() {
        let root = std::env::temp_dir().join(format!("winnotch-backup-{}", std::process::id()));
        let (data, backups) = (root.join("data"), root.join("backups"));
        fs::create_dir_all(&data).unwrap();
        fs::write(data.join("settings.txt"), "old").unwrap();
        fs::write(data.join("stripe.key"), "secret").unwrap();
        for day in 10..22 {
            save(&data, &backups, &format!("2026-01-{day} weekly")).unwrap();
        }
        save(&data, &backups, "2026-01-01").unwrap();
        assert!(!backups.join("2026-01-01/stripe.key").exists());

        fs::write(data.join("settings.txt"), "new").unwrap();
        assert!(restore(&data, &backups, "missing").is_err());
        restore(&data, &backups, "2026-01-01").unwrap();
        assert_eq!(fs::read_to_string(data.join("settings.txt")).unwrap(), "old");
        assert_eq!(fs::read_to_string(backups.join("Before restoring/settings.txt")).unwrap(), "new");

        tidy(&backups).unwrap();
        assert_eq!(list(&backups).len(), KEPT + 1);
        assert_eq!(newest(&backups).unwrap(), "2026-01-21 weekly");
        assert!(backups.join("2026-01-01").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
