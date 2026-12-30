//! What the notch and the widgets show about this PC: time, battery, load,
//! loudness, and the focus timer.

use std::time::Instant;

use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::Globalization::*;
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GetLocalTime, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::core::{HSTRING, PCWSTR, w};

/// The date and time, also in the person's own format.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Now {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    /// 0 is Monday.
    pub weekday: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub time: String,
    /// "Sunday 20 December"
    pub date: String,
    /// "Sun 20 Dec"
    pub short_date: String,
    pub month_name: String,
    /// Short names, starting on Monday.
    pub days: [String; 7],
    /// The first day of the week, 0 for Monday.
    pub first_day: u16,
}

/// The time of day in the person's own format.
pub fn clock_text(time: &SYSTEMTIME) -> String {
    let none = PCWSTR::null();
    let mut text = [0u16; 80];
    // SAFETY: the buffer is valid for its length.
    let length = unsafe { GetTimeFormatEx(none, TIME_NOSECONDS, Some(time), none, Some(&mut text)) };
    String::from_utf16_lossy(&text[..(length - 1).max(0) as usize])
}

/// Days from 1 January 1970, for counting between dates.
pub fn days_since_1970(year: u16, month: u16, day: u16) -> i64 {
    // Years that start in March have the leap day at their end.
    let (year, month, day) = (i64::from(year), i64::from(month), i64::from(day));
    let (year, month) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let leaps = year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400);
    year * 365 + leaps + (month * 153 + 2) / 5 + day - 1 - 719_468
}

/// The year, month and day that [`days_since_1970`] was given.
pub fn date_of(days: i64) -> (u16, u16, u16) {
    // The same trick backwards: whole turns of 400 years, then years from March on.
    let days = days + 719_468;
    let (turn, day) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let date = day - (153 * month + 2) / 5 + 1;
    let (month, late) = if month < 10 { (month + 3, 0) } else { (month - 9, 1) };
    ((year + turn * 400 + late) as u16, month as u16, date as u16)
}

/// The United States measure temperature differently.
pub fn uses_fahrenheit() -> bool {
    locale(LOCALE_IMEASURE) == "1"
}

fn locale(what: u32) -> String {
    let mut text = [0u16; 80];
    // SAFETY: the buffer is valid for its length; a null name means the user's own format.
    let length = unsafe { GetLocaleInfoEx(PCWSTR::null(), what, Some(&mut text)) };
    String::from_utf16_lossy(&text[..(length - 1).max(0) as usize])
}

impl Now {
    pub fn read() -> Self {
        let none = PCWSTR::null();
        // SAFETY: plain query.
        let now = unsafe { GetLocalTime() };
        let date = |format: PCWSTR| {
            let mut text = [0u16; 80];
            let flags = ENUM_DATE_FORMATS_FLAGS(0);
            // SAFETY: the buffer is valid for its length.
            let length = unsafe { GetDateFormatEx(none, flags, Some(&now), format, Some(&mut text), none) };
            String::from_utf16_lossy(&text[..(length - 1).max(0) as usize])
        };
        Self {
            year: now.wYear,
            month: now.wMonth,
            day: now.wDay,
            weekday: (now.wDayOfWeek + 6) % 7,
            hour: now.wHour,
            minute: now.wMinute,
            second: now.wSecond,
            time: clock_text(&now),
            date: date(w!("dddd d MMMM")),
            short_date: date(w!("ddd d MMM")),
            month_name: date(w!("MMMM")),
            days: std::array::from_fn(|day| locale(LOCALE_SSHORTESTDAYNAME1 + day as u32)),
            first_day: locale(LOCALE_IFIRSTDAYOFWEEK).parse().unwrap_or(0) % 7,
        }
    }

    /// Hours and minutes as the person is used to, without "AM" or "PM".
    pub fn parts(&self) -> (String, String) {
        let mut numbers = self.time.split(|c: char| !c.is_ascii_digit()).filter(|part| !part.is_empty());
        match (numbers.next(), numbers.next()) {
            (Some(hour), Some(minute)) => (hour.to_owned(), minute.to_owned()),
            // Some languages have digits of their own.
            _ => (self.hour.to_string(), format!("{:02}", self.minute)),
        }
    }

    pub fn greeting(&self) -> &'static str {
        match self.hour {
            5..=11 => "Good morning",
            12..=16 => "Good afternoon",
            17..=21 => "Good evening",
            _ => "It is late",
        }
    }

    pub fn days_in_month(&self) -> u16 {
        match self.month {
            4 | 6 | 9 | 11 => 30,
            2 if self.year.is_multiple_of(4)
                && (!self.year.is_multiple_of(100) || self.year.is_multiple_of(400)) =>
            {
                29
            }
            2 => 28,
            _ => 31,
        }
    }

    /// This week: the weekday (0 is Monday), the day of the month, and whether it is today.
    pub fn week(&self) -> [(usize, u16, bool); 7] {
        let place = (self.weekday + 7 - self.first_day) % 7;
        let first = days_since_1970(self.year, self.month, self.day) - i64::from(place);
        std::array::from_fn(|i| {
            let weekday = (usize::from(self.first_day) + i) % 7;
            (weekday, date_of(first + i as i64).2, i == usize::from(place))
        })
    }

    /// How many empty places come before day 1 in a calendar.
    pub fn blanks(&self) -> u16 {
        (self.weekday + 35 - (self.day - 1) % 7 - self.first_day) % 7
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

/// `None` on a PC without one.
pub fn battery() -> Option<Battery> {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: the out pointer is to a local.
    unsafe { GetSystemPowerStatus(&mut status).ok()? };
    let missing = status.BatteryFlag & 128 != 0 || status.BatteryLifePercent > 100;
    (!missing).then_some(Battery { percent: status.BatteryLifePercent, charging: status.ACLineStatus == 1 })
}

/// Shares in use, from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Load {
    pub cpu: f32,
    pub memory: f32,
    pub disk: f32,
}

#[derive(Default)]
pub struct LoadMeter {
    /// Idle and total processor time at the last reading.
    last: Option<(u64, u64)>,
}

impl LoadMeter {
    pub fn read(&mut self) -> Load {
        let (mut idle, mut kernel, mut user) =
            (FILETIME::default(), FILETIME::default(), FILETIME::default());
        let mut memory =
            MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        let (mut free, mut total) = (0u64, 0u64);
        let drive = HSTRING::from(std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()) + "\\");
        // SAFETY: all out pointers are to locals.
        unsafe {
            let _ = GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user));
            let _ = GlobalMemoryStatusEx(&mut memory);
            let _ = GetDiskFreeSpaceExW(&drive, None, Some(&mut total), Some(&mut free));
        }
        let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
        // Kernel time includes idle time.
        let now = (ticks(idle), ticks(kernel) + ticks(user));
        let cpu = self.last.replace(now).map_or(0.0, |last| busy(last, now));
        let disk = if total == 0 { 0.0 } else { 1.0 - free as f32 / total as f32 };
        Load { cpu, memory: memory.dwMemoryLoad as f32 / 100.0, disk }
    }
}

fn busy(before: (u64, u64), now: (u64, u64)) -> f32 {
    let (idle, all) = (now.0.saturating_sub(before.0), now.1.saturating_sub(before.1));
    if all == 0 { 0.0 } else { (1.0 - idle as f32 / all as f32).clamp(0.0, 1.0) }
}

/// How loud the sound is right now. Only the level is read, never the sound itself.
#[derive(Default)]
pub struct Loudness {
    meter: Option<IAudioMeterInformation>,
}

impl Loudness {
    /// Look for the current speaker or headphones again.
    pub fn look_again(&mut self) {
        // SAFETY: COM is ready on this thread.
        self.meter = unsafe {
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .and_then(|list| list.GetDefaultAudioEndpoint(eRender, eConsole))
                .and_then(|device| device.Activate(CLSCTX_ALL, None))
                .ok()
        };
    }

    /// From 0 to 1.
    pub fn read(&mut self) -> f32 {
        // SAFETY: the meter is live; a removed device is an error.
        match self.meter.as_ref().map(|meter| unsafe { meter.GetPeakValue() }) {
            Some(Ok(level)) => level.clamp(0.0, 1.0),
            Some(Err(_)) => {
                self.look_again();
                0.0
            }
            None => 0.0,
        }
    }
}

/// A timer for quiet work.
#[derive(Clone, Copy, Debug)]
pub struct Focus {
    /// Both in seconds.
    length: f32,
    left: f32,
    since: Option<Instant>,
}

impl Default for Focus {
    fn default() -> Self {
        Self::of(25)
    }
}

impl Focus {
    /// In minutes.
    pub const LENGTHS: [u16; 4] = [15, 25, 50, 90];
    pub const BREAKS: [u16; 4] = [5, 10, 15, 30];

    pub fn of(minutes: u16) -> Self {
        let length = f32::from(minutes) * 60.0;
        Self { length, left: length, since: None }
    }

    /// The same length from the start.
    pub fn again(&self) -> Self {
        Self { left: self.length, since: None, ..*self }
    }

    /// In seconds.
    pub fn length(&self) -> f32 {
        self.length
    }

    pub fn running(&self) -> bool {
        self.since.is_some()
    }

    pub fn started(&self) -> bool {
        self.running() || self.left < self.length
    }

    pub fn left(&self) -> f32 {
        (self.left - self.since.map_or(0.0, |since| since.elapsed().as_secs_f32())).max(0.0)
    }

    pub fn done(&self) -> bool {
        self.left() <= 0.0
    }

    pub fn toggle(&mut self) {
        if self.done() {
            *self = self.again();
        }
        self.left = self.left();
        self.since = if self.running() { None } else { Some(Instant::now()) };
    }

    /// Ends a finished run. Returns true once, when the time is up.
    pub fn finish(&mut self) -> bool {
        let finished = self.running() && self.done();
        if finished {
            (self.left, self.since) = (0.0, None);
        }
        finished
    }

    pub fn text(&self) -> String {
        let seconds = self.left().ceil() as u32;
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

/// Counts up, for as long as somebody wants.
#[derive(Clone, Copy, Debug, Default)]
pub struct Watch {
    /// In seconds, up to the last pause.
    held: f32,
    since: Option<Instant>,
}

impl Watch {
    pub fn running(&self) -> bool {
        self.since.is_some()
    }

    pub fn started(&self) -> bool {
        self.running() || self.held > 0.0
    }

    pub fn seconds(&self) -> f32 {
        self.held + self.since.map_or(0.0, |since| since.elapsed().as_secs_f32())
    }

    pub fn toggle(&mut self) {
        (self.held, self.since) = (self.seconds(), if self.running() { None } else { Some(Instant::now()) });
    }

    pub fn text(&self) -> String {
        let seconds = self.seconds() as u32;
        let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
        if hours > 0 {
            format!("{hours}:{minutes:02}:{seconds:02}")
        } else {
            format!("{minutes}:{seconds:02}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendars_start_in_the_right_place() {
        // 20 December 2026 is a Sunday, so the 1st is a Tuesday.
        let mut now = Now { year: 2026, month: 12, day: 20, weekday: 6, ..Default::default() };
        assert_eq!((now.blanks(), now.days_in_month()), (1, 31));
        now.first_day = 6;
        assert_eq!(now.blanks(), 2, "weeks that start on Sunday");
        for (year, days) in [(2024, 29), (2026, 28), (2100, 28), (2000, 29)] {
            assert_eq!(Now { year, month: 2, ..Default::default() }.days_in_month(), days);
        }
    }

    #[test]
    fn the_time_has_two_parts_in_every_format() {
        let parts = |time: &str| Now { time: time.into(), hour: 9, minute: 5, ..Default::default() }.parts();
        for (time, hour) in [("10:24", "10"), ("9:05 PM", "9"), ("21.05", "21"), ("下午 9:05", "9")] {
            assert_eq!(parts(time).0, hour, "{time}");
        }
        assert_eq!(parts("٩:٠٥"), ("9".to_owned(), "05".to_owned()));
    }

    #[test]
    fn days_are_counted_across_leap_years() {
        assert_eq!(days_since_1970(1970, 1, 1), 0);
        assert_eq!(days_since_1970(2000, 1, 6), 10_962);
        assert_eq!(days_since_1970(2024, 3, 1) - days_since_1970(2024, 2, 28), 2);
        assert_eq!(days_since_1970(2027, 1, 1) - days_since_1970(2026, 12, 20), 12);
    }

    #[test]
    fn dates_come_back_and_weeks_cross_months() {
        for days in (0..60_000).step_by(17) {
            let (year, month, day) = date_of(days);
            assert_eq!(days_since_1970(year, month, day), days);
        }
        // Wednesday 2 December 2026; the week starts on Monday 30 November.
        let mut now = Now { year: 2026, month: 12, day: 2, weekday: 2, ..Default::default() };
        assert_eq!(now.week().map(|(_, day, _)| day), [30, 1, 2, 3, 4, 5, 6]);
        assert_eq!(now.week()[2], (2, 2, true));
        now.first_day = 6;
        assert_eq!(now.week().map(|(_, day, _)| day), [29, 30, 1, 2, 3, 4, 5]);
        assert_eq!(now.week()[3], (2, 2, true));
    }

    #[test]
    fn load_is_the_part_that_was_not_idle() {
        assert_eq!(busy((0, 0), (75, 100)), 0.25);
        assert_eq!(busy((5, 100), (5, 100)), 0.0);
    }

    #[test]
    fn focus_pauses_keeps_its_place_and_finishes_once() {
        let mut focus = Focus::default();
        assert_eq!((focus.text().as_str(), focus.started()), ("25:00", false));
        focus.toggle();
        assert!(focus.running());
        std::thread::sleep(std::time::Duration::from_millis(5));
        focus.toggle();
        assert!(!focus.running() && focus.started());
        focus = Focus { left: 0.0, since: Some(Instant::now()), ..focus };
        assert!(focus.finish() && !focus.finish());
        focus.toggle();
        assert!(focus.running() && focus.left() > 1490.0, "starts over");
    }

    #[test]
    fn this_pc_answers() {
        let now = Now::read();
        assert!(now.year >= 2024 && !now.time.is_empty() && !now.date.is_empty());
        assert!(now.days.iter().all(|day| !day.is_empty()) && now.weekday < 7);
        let load = LoadMeter::default().read();
        assert!(load.memory > 0.0 && load.disk > 0.0);
    }

    #[test]
    fn a_watch_keeps_what_it_has_counted() {
        let mut watch = Watch::default();
        assert_eq!((watch.text().as_str(), watch.started()), ("0:00", false));
        watch.toggle();
        assert!(watch.running() && watch.started());
        watch.toggle();
        assert!(!watch.running() && watch.started() && watch.seconds() < 1.0);
        let watch = Watch { held: 3725.9, since: None };
        assert_eq!(watch.text(), "1:02:05");
    }
}
