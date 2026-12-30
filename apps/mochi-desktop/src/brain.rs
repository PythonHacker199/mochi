//! The bridge to `mochi-brain.dll`: the rules of the notch, written in Blood.
//!
//! The source is in the folder `brain` and is built by `scripts/brain.ps1`. The file
//! lies beside MOCHI. Without it everything still runs, only plainer: copied texts have
//! no kinds, and a search looks for exactly what was typed.

use std::sync::OnceLock;

use mochi_design::Color;
use windows::Win32::Foundation::{FARPROC, HMODULE};
use windows::Win32::System::LibraryLoader::*;
use windows::core::{HSTRING, PCSTR, s};

/// Counts up together with `mochi_brain` in `brain.blood`.
const VERSION: u32 = 1;
const FILE: &str = "mochi-brain.dll";

/// What a copied text is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Plain,
    Link,
    Mail,
    Colour(Color),
}

/// Where a focus round is. `count` are the rounds since the last long break.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Round {
    pub resting: u32,
    pub count: u32,
    pub focus: u32,
    pub pause: u32,
}

impl Default for Round {
    fn default() -> Self {
        Self { resting: 0, count: 0, focus: 25, pause: 5 }
    }
}

impl Round {
    /// So many rounds, then a longer break.
    pub const ROUNDS: u32 = 4;

    pub const fn resting(self) -> bool {
        self.resting != 0
    }

    /// The same work, at the break or at the focus part.
    pub const fn at(self, resting: bool) -> Self {
        Self { resting: resting as u32, ..self }
    }

    /// How long this part is.
    pub fn minutes(self) -> u16 {
        let plain = if self.resting() { self.pause } else { self.focus };
        // SAFETY: the function reads the struct, which has the same layout there.
        let told = brain().map(|brain| unsafe { (brain.minutes)(&self) });
        told.filter(|minutes| *minutes > 0).unwrap_or(plain).clamp(1, 180) as u16
    }

    /// Goes on to what comes after the time is up.
    pub fn next(&mut self) {
        // SAFETY: as in `minutes`; the function writes the struct back.
        let told = brain().map(|brain| unsafe { (brain.after)(&mut *self) });
        if told.unwrap_or(0) == 0 {
            self.resting = u32::from(self.resting == 0);
        }
    }
}

/// What the closed notch could tell. The numbers are the same in `brain.blood`.
pub mod wish {
    pub const SONG: u32 = 1;
    pub const TIMER: u32 = 2;
    pub const WATCH: u32 = 4;
    pub const FILES: u32 = 8;
    pub const BATTERY: u32 = 16;
    pub const MICROPHONE: u32 = 32;
    pub const CAMERA: u32 = 64;
    pub const CLOCK: u32 = 128;
}

type Out<T> = unsafe extern "C" fn(*const u8, usize, *mut u8, usize) -> T;

struct Brain {
    kind: unsafe extern "C" fn(*const u8, usize, *mut u32) -> u32,
    suits: unsafe extern "C" fn(*const u8, usize, *const u8, usize) -> u32,
    after: unsafe extern "C" fn(*mut Round) -> u32,
    minutes: unsafe extern "C" fn(*const Round) -> u32,
    shown: unsafe extern "C" fn(u32) -> u32,
    tidy: Out<u64>,
}

fn brain() -> Option<&'static Brain> {
    static BRAIN: OnceLock<Option<Brain>> = OnceLock::new();
    BRAIN.get_or_init(Brain::load).as_ref()
}

/// Whether the file is there and fits.
pub fn is_there() -> bool {
    brain().is_some()
}

impl Brain {
    fn load() -> Option<Self> {
        let own = std::env::current_exe().ok()?;
        let mut file = own.with_file_name(FILE);
        // Tests run some folders deeper.
        if cfg!(test) {
            file = own.ancestors().map(|folder| folder.join(FILE)).find(|file| file.is_file())?;
        }
        // Only this one file, by its full path. What it needs comes from Windows alone.
        let how = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32;
        // SAFETY: the file belongs to MOCHI and stays loaded until the program ends.
        let module = unsafe { LoadLibraryExW(&HSTRING::from(file.as_path()), None, how) };
        let module = module.map_err(|error| eprintln!("mochi-desktop: {FILE} is missing: {error}")).ok()?;
        // SAFETY: each name has the signature that is written in `brain.blood`, and the
        // version says that both were made for each other.
        unsafe {
            let version: unsafe extern "C" fn() -> u32 = function(module, s!("mochi_brain"))?;
            if version() != VERSION {
                eprintln!("mochi-desktop: {FILE} belongs to another version");
                return None;
            }
            Some(Self {
                kind: function(module, s!("mochi_kind"))?,
                suits: function(module, s!("mochi_suits"))?,
                after: function(module, s!("mochi_after"))?,
                minutes: function(module, s!("mochi_minutes"))?,
                shown: function(module, s!("mochi_shown"))?,
                tidy: function(module, s!("mochi_tidy"))?,
            })
        }
    }
}

/// # Safety
/// `T` has to be the type of the function with this name.
unsafe fn function<T: Copy>(module: HMODULE, name: PCSTR) -> Option<T> {
    // SAFETY: the module is loaded; a function pointer is as large as any other.
    unsafe {
        let found: FARPROC = GetProcAddress(module, name);
        const { assert!(size_of::<T>() == size_of::<usize>()) };
        found.map(|found| std::mem::transmute_copy::<_, T>(&found))
    }
}

pub fn kind(text: &str) -> Kind {
    let Some(brain) = brain() else { return Kind::Plain };
    let mut rgb = 0;
    // SAFETY: the pointer and length belong to a live text, the other one to a local.
    match unsafe { (brain.kind)(text.as_ptr(), text.len(), &mut rgb) } {
        2 => Kind::Link,
        3 => Kind::Mail,
        4 => Kind::Colour(Color::rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)),
        _ => Kind::Plain,
    }
}

/// How well a text suits what was typed. 0 is not at all.
pub fn suits(text: &str, typed: &str) -> u32 {
    let Some(brain) = brain() else { return u32::from(text.contains(typed.trim())) };
    // SAFETY: both pointers and lengths belong to live texts.
    unsafe { (brain.suits)(text.as_ptr(), text.len(), typed.as_ptr(), typed.len()) }
}

/// Which of the wishes the closed notch shows.
pub fn shown(wishes: u32) -> u32 {
    // SAFETY: only numbers.
    let told = brain().map_or(0, |brain| unsafe { (brain.shown)(wishes) });
    if told != 0 { told } else { wishes | if wishes & wish::SONG == 0 { wish::CLOCK } else { 0 } }
}

/// One clean line of what was typed as a task.
pub fn tidy(typed: &str) -> String {
    /// Longer ones do not fit into a list.
    const MOST: usize = 160;
    let mut out = [0u8; MOST];
    let used = brain().map(|brain| {
        // SAFETY: a live text, and a buffer of the length that is given.
        unsafe { (brain.tidy)(typed.as_ptr(), typed.len(), out.as_mut_ptr(), MOST) as usize }
    });
    match used.and_then(|used| std::str::from_utf8(out.get(..used)?).ok()) {
        Some(line) => line.to_owned(),
        None => typed.trim().chars().take(MOST / 4).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rules themselves are tested in Blood. This is about the way there and back.
    #[test]
    fn rust_and_blood_understand_each_other() {
        if !is_there() {
            eprintln!("not tested: run scripts/brain.ps1 first");
            return;
        }
        assert_eq!(kind("#A8D8F0"), Kind::Colour(Color::rgb(0xA8, 0xD8, 0xF0)));
        assert_eq!(kind("https://example.com"), Kind::Link);
        assert_eq!(
            (kind("a@example.com"), kind(""), kind("Süße Grüße ☁")),
            (Kind::Mail, Kind::Plain, Kind::Plain)
        );
        assert!(
            suits("Two cups of flour", "FLOUR") > 0 && suits("Two cups", "sugar") == 0 && suits("", "") > 0
        );
        assert_eq!(tidy("  Water \n the ☁ "), "Water the ☁");
        assert_eq!(tidy(&"ü".repeat(500)).chars().count(), 80);
        assert_eq!(shown(wish::SONG | wish::CAMERA), wish::SONG | wish::CAMERA);
        assert_eq!(shown(0), wish::CLOCK);

        let mut round = Round { focus: 50, ..Round::default() };
        assert_eq!((round.resting(), round.minutes()), (false, 50));
        round.next();
        assert_eq!((round.resting(), round.minutes(), round.count, round.focus), (true, 5, 1, 50));
        round.next();
        assert_eq!((round.resting(), round.minutes(), round.count), (false, 50, 1));
        assert_eq!(round.at(true).minutes(), 5);
    }

    #[test]
    fn many_threads_may_ask_at_once() {
        std::thread::scope(|scope| {
            for thread in 0..8 {
                scope.spawn(move || {
                    for i in 0..2000 {
                        assert!(suits(&format!("note {i} of {thread}"), &i.to_string()) > 0);
                    }
                });
            }
        });
    }
}
