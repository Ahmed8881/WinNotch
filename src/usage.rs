//! Tokens used by coding assistants, counted from the logs they keep on this PC.
//!
//! Nothing is sent anywhere, and only numbers and model names are read out of the logs.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::File,
    hash::{DefaultHasher, Hash, Hasher},
    io::{BufRead, BufReader, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use serde_json::Value;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST};

use crate::{
    dates::{from_civil, Day},
    panel::{self, label, Item, Look, TALL_ROWS},
};

/// Logs that have not changed for this long are left alone.
const KEEP_DAYS: i64 = 31;
const LONGEST_LINE: u64 = 8 << 20;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tokens {
    pub input: u64,
    pub output: u64,
    pub cached: u64,
}

impl Tokens {
    fn add(&mut self, other: Self) {
        self.input += other.input;
        self.output += other.output;
        self.cached += other.cached;
    }
    fn total(self) -> u64 {
        self.input + self.output + self.cached
    }
}

#[derive(Default)]
struct Log {
    /// How far it has been read.
    read: u64,
    model: String,
    /// Codex reports running totals.
    before: Tokens,
}

#[derive(Default)]
pub struct Usage {
    logs: HashMap<PathBuf, Log>,
    /// Fingerprints of the answers already counted.
    seen: HashSet<u64>,
    /// By day in universal time, and model.
    days: BTreeMap<(Day, String), Tokens>,
}

/// What the page shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    today: Tokens,
    month: Tokens,
    /// Most used first.
    models: Vec<(String, u64)>,
}

impl Usage {
    /// Reads what is new since the last time. Can take a while the first time.
    pub fn update(&mut self, home: &Path) -> Summary {
        // Reading much at once must not slow down what the user is doing.
        unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST);
        }
        let mut files = Vec::new();
        for folder in [".claude/projects", ".codex/sessions"] {
            find_logs(&home.join(folder), 0, &mut files);
        }
        for path in files {
            let codex = path.components().any(|part| part.as_os_str() == ".codex");
            // A log that cannot be read now is tried again next time.
            let _ = self.read(&path, codex);
        }
        self.summary(today())
    }

    fn read(&mut self, path: &Path, codex: bool) -> std::io::Result<()> {
        let mut file = File::open(path)?;
        let length = file.metadata()?.len();
        let mut log = self.logs.remove(path).unwrap_or_default();
        if length < log.read {
            log = Log::default();
        }
        file.seek(SeekFrom::Start(log.read))?;
        let mut reader = BufReader::with_capacity(256 * 1024, file);
        let mut line = Vec::new();
        loop {
            line.clear();
            let count = reader.take_line(&mut line)?;
            // The last line may still be being written.
            if count == 0 || !line.ends_with(b"\n") && line.len() < LONGEST_LINE as usize {
                break;
            }
            log.read += count;
            if codex {
                self.codex(&line, &mut log);
            } else {
                self.claude(&line);
            }
        }
        self.logs.insert(path.into(), log);
        Ok(())
    }

    fn claude(&mut self, line: &[u8]) {
        // Most lines have no usage, and parsing them all would be slow.
        if !contains(line, "\"usage\"") {
            return;
        }
        let Ok(entry) = serde_json::from_slice::<Value>(line) else { return };
        let message = &entry["message"];
        let (Some(day), Some(model)) = (day(&entry["timestamp"]), message["model"].as_str()) else { return };
        // The same answer is logged once for each of its parts.
        let id = (message["id"].as_str(), entry["requestId"].as_str());
        if model.starts_with('<') || id.0.is_some() && !self.seen.insert(fingerprint(id)) {
            return;
        }
        let count = |name: &str| message["usage"][name].as_u64().unwrap_or(0);
        let tokens = Tokens {
            input: count("input_tokens") + count("cache_creation_input_tokens"),
            output: count("output_tokens"),
            cached: count("cache_read_input_tokens"),
        };
        self.days.entry((day, model.into())).or_default().add(tokens);
    }

    fn codex(&mut self, line: &[u8], log: &mut Log) {
        if !contains(line, "\"turn_context\"") && !contains(line, "\"token_count\"") {
            return;
        }
        let Ok(entry) = serde_json::from_slice::<Value>(line) else { return };
        let payload = &entry["payload"];
        if entry["type"] == "turn_context" {
            log.model = payload["model"].as_str().unwrap_or("Codex").into();
            return;
        }
        let total = &payload["info"]["total_token_usage"];
        let (Some(day), Some(all_input)) = (day(&entry["timestamp"]), total["input_tokens"].as_u64()) else { return };
        let cached = total["cached_input_tokens"].as_u64().unwrap_or(0);
        let output = total["output_tokens"].as_u64().unwrap_or(0);
        let now = Tokens { input: all_input.saturating_sub(cached), output, cached };
        let before = std::mem::replace(&mut log.before, now);
        let added = Tokens {
            input: now.input.saturating_sub(before.input),
            output: now.output.saturating_sub(before.output),
            cached: now.cached.saturating_sub(before.cached),
        };
        let model = if log.model.is_empty() { "Codex".into() } else { log.model.clone() };
        self.days.entry((day, model)).or_default().add(added);
    }

    fn summary(&self, today: Day) -> Summary {
        let mut summary = Summary::default();
        let mut models = BTreeMap::<&str, u64>::new();
        for ((day, model), tokens) in self.days.iter().filter(|((day, _), _)| *day > today - 30) {
            summary.month.add(*tokens);
            if *day == today {
                summary.today.add(*tokens);
            }
            *models.entry(model).or_default() += tokens.total();
        }
        summary.models = models.into_iter().map(|(model, total)| (model.into(), total)).collect();
        summary.models.sort_by_key(|(_, total)| std::cmp::Reverse(*total));
        summary
    }
}

fn fingerprint(id: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    id.hash(&mut hasher);
    hasher.finish()
}

trait TakeLine {
    fn take_line(&mut self, line: &mut Vec<u8>) -> std::io::Result<u64>;
}

impl<R: BufRead> TakeLine for R {
    /// A very long line comes in pieces, which then fail to parse and are skipped.
    fn take_line(&mut self, line: &mut Vec<u8>) -> std::io::Result<u64> {
        use std::io::Read;
        Ok(self.take(LONGEST_LINE).read_until(b'\n', line)? as u64)
    }
}

fn contains(line: &[u8], words: &str) -> bool {
    // Searching text is many times faster than comparing at every byte, and the logs can be gigabytes.
    std::str::from_utf8(line).is_ok_and(|line| line.contains(words))
}

fn find_logs(folder: &Path, depth: usize, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    let oldest = SystemTime::now() - Duration::from_secs(KEEP_DAYS as u64 * 86_400);
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        let path = entry.path();
        if kind.is_dir() && depth < 8 {
            find_logs(&path, depth + 1, files);
        } else if kind.is_file() && path.extension().is_some_and(|extension| extension == "jsonl") {
            let recent = entry.metadata().and_then(|data| data.modified()).is_ok_and(|changed| changed > oldest);
            if recent {
                files.push(path);
            }
        }
    }
}

fn today() -> Day {
    SystemTime::UNIX_EPOCH.elapsed().map_or(0, |time| time.as_secs() as i64 / 86_400)
}

/// From a time such as "2026-12-29T14:00:00Z".
fn day(timestamp: &Value) -> Option<Day> {
    let mut date = timestamp.as_str()?.get(..10)?.split('-').map(str::parse);
    Some(from_civil(date.next()?.ok()?, date.next()?.ok()?, date.next()?.ok()?))
}

impl Summary {
    pub fn items(&self) -> Vec<Item> {
        if self.month.total() == 0 {
            return vec![label(110.0, 40.0, Look::Muted, "No Claude Code or Codex use in the last 30 days")];
        }
        let line = |tokens: Tokens| {
            format!("{} in   {} out   {} cached", short(tokens.input), short(tokens.output), short(tokens.cached))
        };
        let mut rows = vec![("Today".to_owned(), line(self.today), 0.0), ("30 days".to_owned(), line(self.month), 0.0)];
        let most = self.models.first().map_or(1, |(_, total)| (*total).max(1)) as f32;
        rows.extend(self.models.iter().map(|(model, total)| (model.clone(), short(*total), *total as f32 / most)));
        let rows =
            rows.into_iter().take(TALL_ROWS).enumerate().flat_map(|(row, (name, value, level))| {
                let area = panel::row_area(row);
                [(Look::Meter(level), String::new()), (Look::Name, name), (Look::Value, value)]
                    .map(|(look, text)| Item { area, look, text, action: None })
            });
        rows.collect()
    }
}

fn short(count: u64) -> String {
    match count {
        0..=999 => count.to_string(),
        1000..=999_999 => format!("{:.1}K", count as f64 / 1e3),
        1_000_000..=999_999_999 => format!("{:.1}M", count as f64 / 1e6),
        _ => format!("{:.1}B", count as f64 / 1e9),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn counts_each_answer_once_and_continues_where_it_stopped() {
        let home = std::env::temp_dir().join(format!("winnotch-usage-{}", std::process::id()));
        let (claude, codex) = (home.join(".claude/projects/p"), home.join(".codex/sessions/2026"));
        std::fs::create_dir_all(&claude).unwrap();
        std::fs::create_dir_all(&codex).unwrap();
        let (year, month, date) = crate::dates::to_civil(today());
        let at = format!("{year}-{month:02}-{date:02}T01:00:00Z");
        let answer = |id: &str| {
            format!(
                r#"{{"timestamp":"{at}","requestId":"r","message":{{"id":"{id}","model":"m","usage":{{"input_tokens":10,"cache_creation_input_tokens":5,"cache_read_input_tokens":100,"output_tokens":1}}}}}}"#
            )
        };
        let log = claude.join("a.jsonl");
        std::fs::write(&log, format!("{0}\n{0}\nnot json \"usage\"\n{1}", answer("1"), answer("2"))).unwrap();
        let total = |input| {
            format!(
                r#"{{"timestamp":"{at}","type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":{input},"cached_input_tokens":4,"output_tokens":2}}}}}}}}"#
            )
        };
        std::fs::write(codex.join("b.jsonl"), format!("{}\n{}\n", total(10), total(30))).unwrap();

        let mut usage = Usage::default();
        let summary = usage.update(&home);
        let codex_total = Tokens { input: 26, output: 2, cached: 4 };
        assert_eq!(summary.today, Tokens { input: 15 + codex_total.input, output: 3, cached: 104 });
        assert_eq!(summary.models, [("m".into(), 116), ("Codex".into(), 32)]);
        // The unfinished line counts once it is finished.
        std::fs::OpenOptions::new().append(true).open(&log).unwrap().write_all(b"\n").unwrap();
        assert_eq!(usage.update(&home).models[0], ("m".into(), 232));
        assert_eq!(usage.update(&home).models[0], ("m".into(), 232));
        std::fs::remove_dir_all(home).unwrap();
    }
}
