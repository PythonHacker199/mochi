//! More about this PC: network speed, processor cores, drives, and how long it
//! has been on. Everything is read from Windows and stays in memory.

use std::collections::VecDeque;
use std::sync::OnceLock;

use windows::Wdk::System::SystemInformation::{
    NtQuerySystemInformation, SystemProcessorPerformanceInformation,
};
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives};
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::{
    GetSystemTime, GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows::Win32::System::Time::*;
use windows::Win32::System::WindowsProgramming::SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION;
use windows::core::{HSTRING, PCWSTR, w};

use crate::counters::{Counters, Wanted};
use crate::facts::clock_text;

/// How many readings the graphs show.
pub const PAST: usize = 48;

#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    pub letter: char,
    pub used: u64,
    pub total: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Pc {
    /// Bytes each second, newest last.
    pub down: VecDeque<f32>,
    pub up: VecDeque<f32>,
    /// From 0 to 1, newest last.
    pub busy: VecDeque<f32>,
    /// The memory in use, from 0 to 1.
    pub held: VecDeque<f32>,
    /// How busy the graphics card is, and what the drives read and write. Empty while
    /// nobody wants to see it, or if Windows does not know.
    pub graphics: VecDeque<f32>,
    pub read: VecDeque<f32>,
    pub written: VecDeque<f32>,
    /// Degrees Celsius.
    pub heat: Option<f32>,
    /// Seconds between two readings.
    pub every: f32,
    pub cores: Vec<f32>,
    pub drives: Vec<Drive>,
    /// Used and total, in bytes.
    pub memory: (u64, u64),
    /// Seconds since Windows started.
    pub on_for: u64,
    pub processor: String,
    pub windows: String,
}

#[derive(Default)]
pub struct PcMeter {
    traffic: Option<(u64, u64, u64)>,
    cores: Vec<(i64, i64)>,
    counters: Counters,
}

fn push(list: &mut VecDeque<f32>, value: f32) {
    if list.len() >= PAST {
        list.pop_front();
    }
    list.push_back(value);
}

impl Pc {
    /// How much time the graphs show.
    pub fn window(&self) -> String {
        let seconds = self.every.max(0.1) * (PAST - 1) as f32;
        if seconds < 119.0 {
            format!("last {seconds:.0} s")
        } else {
            format!("last {:.0} min", seconds / 60.0)
        }
    }
}

impl PcMeter {
    /// `every` is the time between two readings in seconds, and `wanted` what somebody
    /// looks at besides the usual.
    pub fn read(&mut self, pc: &mut Pc, every: f32, wanted: Wanted) {
        if pc.every != every {
            // A line whose points are not equally far apart would be a wrong one.
            for list in [&mut pc.down, &mut pc.up, &mut pc.busy, &mut pc.held] {
                list.clear();
            }
        }
        if self.counters.want(wanted) || pc.every != every {
            for list in [&mut pc.graphics, &mut pc.read, &mut pc.written] {
                list.clear();
            }
            pc.heat = None;
        }
        pc.every = every;
        let counted = self.counters.read();
        if let Some(part) = counted.graphics {
            push(&mut pc.graphics, part);
        }
        if let Some((read, written)) = counted.drives {
            push(&mut pc.read, read);
            push(&mut pc.written, written);
        }
        pc.heat = counted.heat;
        // SAFETY: plain query.
        let now = unsafe { GetTickCount64() };
        pc.on_for = now / 1000;
        let (down, up) = traffic();
        if let Some((then, old_down, old_up)) = self.traffic.replace((now, down, up)) {
            let seconds = (now.saturating_sub(then) as f32 / 1000.0).max(0.1);
            push(&mut pc.down, down.saturating_sub(old_down) as f32 / seconds);
            push(&mut pc.up, up.saturating_sub(old_up) as f32 / seconds);
        }
        let cores = cores();
        if cores.len() == self.cores.len() && !cores.is_empty() {
            pc.cores = cores.iter().zip(&self.cores).map(|(now, then)| share(*then, *now)).collect();
            push(&mut pc.busy, pc.cores.iter().sum::<f32>() / pc.cores.len() as f32);
        }
        self.cores = cores;
        pc.drives = drives();
        let mut memory =
            MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        // SAFETY: the out pointer is to a local with its size filled in.
        if unsafe { GlobalMemoryStatusEx(&mut memory) }.is_ok() {
            pc.memory = (memory.ullTotalPhys - memory.ullAvailPhys, memory.ullTotalPhys);
            push(&mut pc.held, pc.memory.0 as f32 / pc.memory.1.max(1) as f32);
        }
        if pc.processor.is_empty() {
            let cpu = w!(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0");
            pc.processor = short_name(&text(cpu, w!("ProcessorNameString")));
            let about = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
            pc.windows = format!("Windows 11 {}", text(about, w!("DisplayVersion")));
        }
    }
}

/// The part of the time that was not idle.
fn share(then: (i64, i64), now: (i64, i64)) -> f32 {
    let (idle, all) = (now.0 - then.0, now.1 - then.1);
    if all <= 0 { 0.0 } else { (1.0 - idle as f32 / all as f32).clamp(0.0, 1.0) }
}

/// Drops the marketing signs, which make the name too long.
fn short_name(name: &str) -> String {
    let plain = name.replace("(R)", "").replace("(TM)", "").replace(" CPU", "").replace(" Processor", "");
    plain.split(" @ ").next().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn text(key: PCWSTR, name: PCWSTR) -> String {
    let mut buffer = [0u16; 128];
    let mut size = size_of_val(&buffer) as u32;
    // SAFETY: the buffer is valid for `size` bytes.
    let read = unsafe {
        let out = Some(buffer.as_mut_ptr().cast());
        RegGetValueW(HKEY_LOCAL_MACHINE, key, name, RRF_RT_REG_SZ, None, out, Some(&mut size))
    };
    let length = buffer.iter().position(|unit| *unit == 0).unwrap_or(0);
    if read.is_ok() { String::from_utf16_lossy(&buffer[..length]) } else { String::new() }
}

/// Bytes received and sent by the real network adapters since Windows started.
fn traffic() -> (u64, u64) {
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    // SAFETY: Windows fills in the table; it is read within its length and freed once.
    unsafe {
        if GetIfTable2(&mut table).is_err() || table.is_null() {
            return (0, 0);
        }
        let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
        let sum = rows
            .iter()
            // The first bit marks hardware; others count the same bytes again.
            .filter(|row| {
                row.OperStatus == IfOperStatusUp && row.InterfaceAndOperStatusFlags._bitfield & 1 != 0
            })
            .fold((0, 0), |sum, row| (sum.0 + row.InOctets, sum.1 + row.OutOctets));
        FreeMibTable(table.cast());
        sum
    }
}

/// Idle and total time of each core.
fn cores() -> Vec<(i64, i64)> {
    let mut list = [SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION::default(); 64];
    let mut size = 0;
    // SAFETY: the buffer is valid for the size given.
    let read = unsafe {
        NtQuerySystemInformation(
            SystemProcessorPerformanceInformation,
            list.as_mut_ptr().cast(),
            size_of_val(&list) as u32,
            &mut size,
        )
    };
    if read.is_err() {
        return Vec::new();
    }
    let count = size as usize / size_of::<SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION>();
    // Kernel time includes idle time.
    list.iter().take(count).map(|core| (core.IdleTime, core.KernelTime + core.UserTime)).collect()
}

fn drives() -> Vec<Drive> {
    const FIXED: u32 = 3;
    // SAFETY: plain query.
    let letters = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|bit| letters & (1 << bit) != 0)
        .filter_map(|bit| {
            let letter = char::from(b'A' + bit);
            let root = HSTRING::from(format!("{letter}:\\"));
            let (mut free, mut total) = (0, 0);
            // SAFETY: out pointers are to locals. Network drives are not asked, they can hang.
            unsafe {
                if GetDriveTypeW(&root) != FIXED {
                    return None;
                }
                GetDiskFreeSpaceExW(&root, None, Some(&mut total), Some(&mut free)).ok()?;
            }
            (total > 0).then_some(Drive { letter, used: total - free, total })
        })
        .collect()
}

/// "1.4 GB"
pub fn bytes(amount: f64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut value = amount.max(0.0);
    let mut unit = 0;
    while value >= 999.5 && unit + 1 < units.len() {
        (value, unit) = (value / 1024.0, unit + 1);
    }
    if unit < 2 || value >= 99.5 {
        format!("{value:.0} {}", units[unit])
    } else {
        format!("{value:.1} {}", units[unit])
    }
}

/// Cities for the world clock, with the names Windows has for their time zones.
pub const CITIES: [(&str, &str); 22] = [
    ("Los Angeles", "Pacific Standard Time"),
    ("Denver", "Mountain Standard Time"),
    ("Chicago", "Central Standard Time"),
    ("New York", "Eastern Standard Time"),
    ("São Paulo", "E. South America Standard Time"),
    ("London", "GMT Standard Time"),
    ("Paris", "Romance Standard Time"),
    ("Berlin", "W. Europe Standard Time"),
    ("Lagos", "W. Central Africa Standard Time"),
    ("Cairo", "Egypt Standard Time"),
    ("Istanbul", "Turkey Standard Time"),
    ("Dubai", "Arabian Standard Time"),
    ("Delhi", "India Standard Time"),
    ("Dhaka", "Bangladesh Standard Time"),
    ("Bangkok", "SE Asia Standard Time"),
    ("Singapore", "Singapore Standard Time"),
    ("Beijing", "China Standard Time"),
    ("Seoul", "Korea Standard Time"),
    ("Tokyo", "Tokyo Standard Time"),
    ("Sydney", "AUS Eastern Standard Time"),
    ("Auckland", "New Zealand Standard Time"),
    ("Honolulu", "Hawaiian Standard Time"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct CityTime {
    pub name: String,
    pub hour: u16,
    pub minute: u16,
    pub text: String,
}

pub fn city_times(names: &[String]) -> Vec<CityTime> {
    // Reading the list of time zones is slow, and it never changes.
    static ZONES: OnceLock<Vec<DYNAMIC_TIME_ZONE_INFORMATION>> = OnceLock::new();
    let zones = ZONES.get_or_init(|| {
        let mut list = Vec::new();
        let mut zone = DYNAMIC_TIME_ZONE_INFORMATION::default();
        // SAFETY: the out pointer is to a local.
        while unsafe { EnumDynamicTimeZoneInformation(list.len() as u32, &mut zone) } == 0 {
            list.push(zone);
        }
        list
    });
    // SAFETY: plain query.
    let utc = unsafe { GetSystemTime() };
    names
        .iter()
        .filter_map(|name| {
            let key = CITIES.iter().find(|(city, _)| city == name)?.1;
            let zone = zones.iter().find(|zone| {
                let length = zone.TimeZoneKeyName.iter().position(|unit| *unit == 0).unwrap_or(0);
                String::from_utf16_lossy(&zone.TimeZoneKeyName[..length]) == key
            })?;
            let mut there = Default::default();
            // SAFETY: the pointers are to locals.
            unsafe { SystemTimeToTzSpecificLocalTimeEx(Some(zone), &utc, &mut there).ok()? };
            let text = clock_text(&there);
            Some(CityTime { name: name.clone(), hour: there.wHour, minute: there.wMinute, text })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_pc_tells_about_itself() {
        let (mut meter, mut pc) = (PcMeter::default(), Pc::default());
        meter.read(&mut pc, 2.0, Wanted::default());
        std::thread::sleep(std::time::Duration::from_millis(60));
        meter.read(&mut pc, 2.0, Wanted::default());
        assert_eq!(pc.window(), "last 94 s");
        assert!(pc.graphics.is_empty() && pc.heat.is_none(), "nobody wants to see it");
        assert!(!pc.cores.is_empty() && pc.cores.iter().all(|core| (0.0..=1.0).contains(core)), "{pc:?}");
        assert!(pc.drives.iter().any(|drive| drive.used > 0 && drive.used < drive.total));
        assert!(pc.memory.0 > 0 && pc.memory.0 < pc.memory.1 && pc.on_for > 0 && pc.down.len() == 1);
        assert!(!pc.processor.is_empty() && pc.windows.len() > "Windows 11 ".len());
    }

    #[test]
    fn amounts_are_short() {
        let texts = [0.0, 512.0, 1536.0, 1_500_000.0, 250.0 * 1024.0 * 1024.0].map(bytes);
        assert_eq!(texts, ["0 B", "512 B", "2 KB", "1.4 MB", "250 MB"]);
        assert_eq!(short_name("Intel(R) Core(TM) i5-1235U CPU @ 1.30GHz"), "Intel Core i5-1235U");
        assert_eq!(share((0, 0), (75, 100)), 0.25);
    }

    #[test]
    fn every_city_has_a_time_zone_on_this_pc() {
        let names: Vec<String> = CITIES.iter().map(|(name, _)| (*name).to_owned()).collect();
        let times = city_times(&names);
        assert_eq!(times.len(), CITIES.len());
        let at = |name: &str| times.iter().find(|city| city.name == name).expect("is listed");
        // India is always five and a half hours ahead of the world time, Tokyo nine.
        let ahead = (i32::from(at("Tokyo").hour) * 60 + i32::from(at("Tokyo").minute))
            - (i32::from(at("Delhi").hour) * 60 + i32::from(at("Delhi").minute));
        assert_eq!(ahead.rem_euclid(24 * 60), 210);
        assert!(city_times(&["Atlantis".into()]).is_empty());
    }
}
