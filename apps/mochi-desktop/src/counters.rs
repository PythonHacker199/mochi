//! Readings that only the performance counters of Windows know: the graphics card, what
//! the drives do, and the temperature. They are opened when something shows them, and
//! closed when nothing does. No driver is installed, and nothing is guessed: what this PC
//! does not tell stays empty.

use windows::Win32::System::Performance::*;
use windows::core::{PCWSTR, w};

/// What somebody wants to see.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub graphics: bool,
    pub drives: bool,
    pub heat: bool,
}

/// One reading. `None` for what is not wanted, not known, or not ready yet.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    /// From 0 to 1.
    pub graphics: Option<f32>,
    /// Bytes each second, read and written.
    pub drives: Option<(f32, f32)>,
    /// Degrees Celsius.
    pub heat: Option<f32>,
}

struct Query {
    handle: PDH_HQUERY,
    graphics: Option<PDH_HCOUNTER>,
    drives: Option<(PDH_HCOUNTER, PDH_HCOUNTER)>,
    heat: Option<PDH_HCOUNTER>,
}

impl Drop for Query {
    fn drop(&mut self) {
        // SAFETY: opened once in `open`, closed once here, with all its counters.
        unsafe { PdhCloseQuery(self.handle) };
    }
}

impl Query {
    fn open(wanted: Wanted) -> Option<Self> {
        let mut handle = PDH_HQUERY::default();
        // SAFETY: the out pointer is to a local.
        if unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut handle) } != 0 {
            return None;
        }
        // The names are in English on every Windows with this function.
        let add = |name: PCWSTR| {
            let mut counter = PDH_HCOUNTER::default();
            // SAFETY: the query is open, the name is static and the out pointer is to a local.
            (unsafe { PdhAddEnglishCounterW(handle, name, 0, &mut counter) } == 0).then_some(counter)
        };
        let graphics = wanted.graphics.then(|| add(w!(r"\GPU Engine(*)\Utilization Percentage")));
        let drives = wanted.drives.then(|| {
            let read = add(w!(r"\PhysicalDisk(_Total)\Disk Read Bytes/sec"))?;
            Some((read, add(w!(r"\PhysicalDisk(_Total)\Disk Write Bytes/sec"))?))
        });
        let heat = wanted.heat.then(|| add(w!(r"\Thermal Zone Information(*)\Temperature")));
        Some(Self { handle, graphics: graphics.flatten(), drives: drives.flatten(), heat: heat.flatten() })
    }

    fn one(counter: PDH_HCOUNTER) -> Option<f32> {
        let mut value = PDH_FMT_COUNTERVALUE::default();
        // SAFETY: the out pointer is to a local; the number is only read if it is valid.
        unsafe {
            let read = PdhGetFormattedCounterValue(counter, PDH_FMT_DOUBLE, None, &mut value);
            (read == 0 && value.CStatus == 0).then_some(value.Anonymous.doubleValue as f32)
        }
    }

    /// All instances of a counter with their names.
    fn all(counter: PDH_HCOUNTER) -> Vec<(String, f64)> {
        let (mut size, mut count) = (0u32, 0u32);
        // SAFETY: the first call only asks for the size. The buffer of the second is as
        // large as that and aligned for the structs; names point into the same buffer.
        unsafe {
            PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, None);
            if size == 0 {
                return Vec::new();
            }
            let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
            let first = buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, Some(first)) != 0
            {
                return Vec::new();
            }
            std::slice::from_raw_parts(first, count as usize)
                .iter()
                .filter(|item| item.FmtValue.CStatus == 0)
                .map(|item| {
                    (item.szName.to_string().unwrap_or_default(), item.FmtValue.Anonymous.doubleValue)
                })
                .collect()
        }
    }

    fn read(&self) -> Reading {
        // SAFETY: the query is open.
        if unsafe { PdhCollectQueryData(self.handle) } != 0 {
            return Reading::default();
        }
        Reading {
            graphics: self.graphics.and_then(|counter| busiest(&Self::all(counter))),
            drives: self.drives.and_then(|(read, write)| Some((Self::one(read)?, Self::one(write)?))),
            heat: self.heat.and_then(|counter| warmest(&Self::all(counter))),
        }
    }
}

/// A graphics card has several engines, and each program has a share of each. As in the
/// task manager, the busiest engine counts.
fn busiest(shares: &[(String, f64)]) -> Option<f32> {
    let mut engines: Vec<(&str, f64)> = Vec::new();
    for (name, share) in shares {
        // "pid_812_luid_0x0_0xC6A7_phys_0_eng_3_engtype_VideoDecode"
        let engine = name.split_once("_luid_").map_or(name.as_str(), |(_, engine)| engine);
        match engines.iter_mut().find(|(known, _)| *known == engine) {
            Some((_, sum)) => *sum += share,
            None => engines.push((engine, *share)),
        }
    }
    let most = engines.into_iter().map(|(_, sum)| sum).reduce(f64::max)?;
    Some((most / 100.0).clamp(0.0, 1.0) as f32)
}

/// Windows says it in kelvin, and some PCs always say the same senseless number.
fn warmest(zones: &[(String, f64)]) -> Option<f32> {
    let zones = zones.iter().map(|(_, kelvin)| (kelvin - 273.15) as f32);
    zones.filter(|celsius| (5.0..125.0).contains(celsius)).reduce(f32::max)
}

#[derive(Default)]
pub struct Counters {
    wanted: Wanted,
    query: Option<Query>,
}

impl Counters {
    /// Opens or closes what is needed. Returns true if that changed.
    pub fn want(&mut self, wanted: Wanted) -> bool {
        if self.wanted == wanted {
            return false;
        }
        self.wanted = wanted;
        self.query = None;
        if wanted != Wanted::default() {
            self.query = Query::open(wanted);
            // Most readings are the difference to the one before.
            self.read();
        }
        true
    }

    pub fn read(&self) -> Reading {
        self.query.as_ref().map_or(Reading::default(), Query::read)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_busiest_engine_counts_and_senseless_heat_does_not() {
        let share = |name: &str, share: f64| (name.to_owned(), share);
        let shares = [
            share("pid_1_luid_0x0_0xA_phys_0_eng_0_engtype_3D", 20.0),
            share("pid_2_luid_0x0_0xA_phys_0_eng_0_engtype_3D", 15.0),
            share("pid_2_luid_0x0_0xA_phys_0_eng_1_engtype_Copy", 30.0),
        ];
        assert_eq!(busiest(&shares), Some(0.35));
        assert_eq!(busiest(&[]), None);
        assert_eq!(warmest(&[share("a", 0.0), share("b", 273.15)]), None);
        assert_eq!(warmest(&[share("a", 313.15), share("b", 323.15)]), Some(50.0));
    }

    #[test]
    fn counters_open_only_when_wanted_and_say_nothing_false() {
        let mut counters = Counters::default();
        assert_eq!(counters.read(), Reading::default());
        assert!(counters.want(Wanted { graphics: true, drives: true, heat: true }));
        assert!(!counters.want(Wanted { graphics: true, drives: true, heat: true }));
        std::thread::sleep(std::time::Duration::from_millis(120));
        let reading = counters.read();
        assert!(reading.graphics.is_none_or(|part| (0.0..=1.0).contains(&part)), "{reading:?}");
        assert!(reading.drives.is_none_or(|(read, write)| read >= 0.0 && write >= 0.0), "{reading:?}");
        assert!(counters.want(Wanted::default()));
        assert!(counters.query.is_none());
    }
}
