//! Small text files in the user's own app data folder.

use std::{fs, io, path::PathBuf};

pub fn folder() -> io::Result<PathBuf> {
    let folder = std::env::var_os("APPDATA").ok_or(io::ErrorKind::NotFound)?;
    Ok(PathBuf::from(folder).join("WinNotch"))
}

fn path(name: &str) -> io::Result<PathBuf> {
    Ok(folder()?.join(name))
}

/// Empty when there is no file yet.
pub fn load(name: &str) -> String {
    let Ok(path) = path(name) else { return String::new() };
    match fs::read(&path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(error) => {
            if error.kind() != io::ErrorKind::NotFound {
                // The next save would replace a file nobody could read, so keep a copy.
                let _ = fs::copy(&path, path.with_extension("bad"));
            }
            String::new()
        }
    }
}

pub fn save(name: &str, text: &str) -> io::Result<()> {
    let path = path(name)?;
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    // Written beside the real file first, so a crash cannot leave half a file.
    let draft = path.with_extension("tmp");
    fs::write(&draft, text)?;
    fs::rename(draft, path)
}

pub fn remove(name: &str) -> io::Result<()> {
    match fs::remove_file(path(name)?) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Fields separated by tabs on one line.
pub fn line(fields: &[&str]) -> String {
    let escaped: Vec<String> =
        fields.iter().map(|f| f.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n")).collect();
    escaped.join("\t") + "\n"
}

pub fn fields(line: &str) -> Vec<String> {
    line.split('\t').map(unescape).collect()
}

fn unescape(field: &str) -> String {
    let mut text = String::with_capacity(field.len());
    let mut chars = field.chars();
    while let Some(c) = chars.next() {
        text.push(match c {
            '\\' => match chars.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some(other) => other,
                None => '\\',
            },
            c => c,
        });
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_survive_tabs_newlines_and_backslashes() {
        let original = ["a\tb", "C:\\new\\table", "one\ntwo", ""];
        let line = line(&original);
        assert_eq!(line.lines().count(), 1);
        assert_eq!(fields(line.trim_end_matches('\n')), original);
    }
}
