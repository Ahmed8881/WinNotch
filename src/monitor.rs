//! Processor, memory, disk and network use. Only measured while someone is looking.

use windows::{
    core::w,
    Win32::{
        Foundation::FILETIME,
        NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp},
        Storage::FileSystem::GetDiskFreeSpaceExW,
        System::{SystemInformation::*, Threading::GetSystemTimes},
    },
};

use crate::{
    panel::{row_area, Item, Look},
    shelf::size,
};

pub const EVERY: u64 = 1000;

#[derive(Default)]
struct Counters {
    at: u64,
    idle: u64,
    total: u64,
    received: u64,
    sent: u64,
}

#[derive(Default)]
pub struct Monitor {
    last: Option<Counters>,
    pub cpu: f32,
    pub memory: f32,
    down: u64,
    up: u64,
}

impl Monitor {
    /// Measures if it is time to, and says when to come back.
    pub fn update(&mut self, now: u64) -> u64 {
        // Old counters would average over the time nobody was looking.
        self.last.take_if(|last| now - last.at > 5 * EVERY);
        if self.last.as_ref().is_none_or(|last| now - last.at >= EVERY) {
            let counters = read(now);
            if let Some(last) = &self.last {
                let total = counters.total.saturating_sub(last.total).max(1);
                let idle = counters.idle.saturating_sub(last.idle);
                self.cpu = (1.0 - idle as f32 / total as f32).clamp(0.0, 1.0);
                let rate = |now_bytes: u64, before: u64| now_bytes.saturating_sub(before) * 1000 / (now - last.at);
                (self.down, self.up) = (rate(counters.received, last.received), rate(counters.sent, last.sent));
            }
            self.memory = memory();
            self.last = Some(counters);
        }
        self.last.as_ref().map_or(now, |last| last.at) + EVERY
    }

    pub fn items(&self) -> Vec<Item> {
        let (disk, free) = disk();
        let percent = |level: f32| format!("{:.0}%", level * 100.0);
        let rows = [
            ("Processor", Some(self.cpu), percent(self.cpu)),
            ("Memory", Some(self.memory), percent(self.memory)),
            ("Disk", Some(disk), format!("{} free", size(free))),
            ("Download", None, format!("{}/s", size(self.down))),
            ("Upload", None, format!("{}/s", size(self.up))),
        ];
        let rows = rows.into_iter().enumerate().flat_map(|(row, (name, level, value))| {
            let area = row_area(row);
            [(Look::Meter(level.unwrap_or(0.0)), String::new()), (Look::Name, name.into()), (Look::Value, value)]
                .map(|(look, text)| Item { area, look, text, action: None })
        });
        rows.collect()
    }
}

fn read(at: u64) -> Counters {
    let ticks = |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    let (mut idle, mut kernel, mut user) = Default::default();
    let _ = unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) };
    let (received, sent) = network();
    // Kernel time includes idle time.
    Counters { at, idle: ticks(idle), total: ticks(kernel) + ticks(user), received, sent }
}

/// Bytes in and out over the real network adapters.
fn network() -> (u64, u64) {
    let mut table = std::ptr::null_mut();
    unsafe {
        if GetIfTable2(&mut table).is_err() || table.is_null() {
            return (0, 0);
        }
        let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
        const HARDWARE: u8 = 1;
        let real = rows.iter().filter(|row| {
            row.InterfaceAndOperStatusFlags._bitfield & HARDWARE != 0 && row.OperStatus == IfOperStatusUp
        });
        let sums = real.fold((0, 0), |(down, up), row| (down + row.InOctets, up + row.OutOctets));
        FreeMibTable(table.cast());
        sums
    }
}

fn memory() -> f32 {
    let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    let _ = unsafe { GlobalMemoryStatusEx(&mut status) };
    status.dwMemoryLoad as f32 / 100.0
}

/// How full the system drive is, and how many bytes are free.
fn disk() -> (f32, u64) {
    let (mut free, mut total) = (0, 0);
    let _ = unsafe { GetDiskFreeSpaceExW(w!("C:\\"), Some(&mut free), Some(&mut total), None) };
    (1.0 - free as f32 / total.max(1) as f32, free)
}
