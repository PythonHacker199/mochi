//! What is playing, from any app: Spotify, YouTube Music in a browser, and so on.
//!
//! Windows collects this from every player, so MOCHI needs no account, password
//! or key. Two threads do the waiting; the window thread only reads results.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mochi_music::{Clock, Found, Lyrics, Report, Track};
use windows::Foundation::{TypedEventHandler, Uri};
use windows::Graphics::Imaging::*;
use windows::Media::Control::*;
use windows::Media::MediaPlaybackAutoRepeatMode;
use windows::Web::Http::HttpClient;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{HSTRING, Result};

use crate::apps::Pixels;

/// A free lyrics library that needs no account.
pub const LIBRARY: &str = "lrclib.net";
/// Cover art is shown at most this large, in pixels.
const ART_SIZE: u32 = 256;
/// The same for a whole screen, if the player gives a picture that is larger than that.
const POSTER_SIZE: u32 = 720;

/// While music plays, MOCHI looks this often whether the player said something new.
const LOOK: Duration = Duration::from_secs(2);
/// The names are asked for only every so many looks, because that takes longer.
const NAMES: u32 = 5;

/// Seconds on a clock that never jumps. Everything about the song is counted on it.
pub fn mono() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    // Not 0, so that a time that was never set can be told from the first one.
    START.get_or_init(Instant::now).elapsed().as_secs_f64() + 1000.0
}

#[derive(Clone)]
pub struct Playing {
    pub track: Track,
    /// Not paused. While it loads this stays true, but [`Playing::runs`] is false.
    pub playing: bool,
    pub can_seek: bool,
    /// In any order, and whether songs come again. `None` if the player has no such switch.
    pub shuffle: Option<bool>,
    pub repeat: Option<Repeat>,
    pub art: Option<Arc<Pixels>>,
    /// The artwork as large as the player gives it, for the immersive screen.
    pub poster: Option<Arc<Pixels>>,
    pub clock: Clock,
    /// How much later the person wants the lyrics, in seconds.
    pub later: f64,
    /// The first line that is shown of lyrics without times. The person turns them.
    pub page: usize,
    /// Counts the songs, so that late answers are not taken for this one.
    pub song: u64,
}

impl Playing {
    pub fn new(track: Track, playing: bool, position: f64) -> Self {
        let mut clock = Clock::default();
        let now = mono();
        let report =
            Report { position, at: Some(now), mark: 0, playing, rate: 1.0, duration: track.duration };
        clock.new_song(&report, now);
        Self {
            track,
            playing,
            can_seek: true,
            shuffle: None,
            repeat: None,
            art: None,
            poster: None,
            clock,
            later: 0.0,
            page: 0,
            song: 0,
        }
    }

    /// Seconds into the song, right now. The only place where this is worked out.
    pub fn position(&self) -> f64 {
        self.clock.position(mono())
    }

    /// The time on which the lyrics are looked up.
    pub fn sung(&self) -> f64 {
        self.position() - self.later
    }

    /// Whether the song moves on by itself.
    pub fn runs(&self) -> bool {
        self.playing && self.clock.runs()
    }

    /// Real seconds until the lyrics reach `time`. `None` if they never do by themselves.
    pub fn until(&self, time: f64) -> Option<f32> {
        let left = time - self.sung();
        (self.runs() && time.is_finite()).then(|| (left / self.clock.speed()).max(0.0) as f32)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeat {
    Off,
    One,
    All,
}

impl Repeat {
    pub const fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

#[derive(Clone, Default)]
pub enum Words {
    /// The person has not agreed to look lyrics up.
    #[default]
    Off,
    Searching,
    Found(Arc<Lyrics>),
    Missing,
    Instrumental,
    Offline,
}

#[derive(Clone, Copy, Debug)]
pub enum Command {
    PlayPause,
    Next,
    Previous,
    Seek(f64),
    Shuffle(bool),
    Repeat(Repeat),
}

enum Signal {
    Changed,
    /// Names or cover.
    Names,
    Do(Command),
    Online(bool),
    Retry,
}

#[derive(Default)]
struct Shared {
    playing: Option<Playing>,
    words: Words,
    /// The search whose answer is wanted. Older ones are thrown away.
    search: u64,
}

impl Shared {
    /// Takes an answer of the library, unless another song or search came meanwhile.
    fn answer(&mut self, search: u64, words: Words) -> bool {
        let wanted = search == self.search && matches!(self.words, Words::Searching);
        if wanted {
            self.words = words;
        }
        wanted
    }
}

pub struct Media {
    shared: Arc<Mutex<Shared>>,
    signal: Sender<Signal>,
}

/// Tells the window thread to look again.
#[derive(Clone, Copy)]
pub struct Bell {
    hwnd: isize,
    message: u32,
}

impl Bell {
    pub fn new(hwnd: HWND, message: u32) -> Self {
        Self { hwnd: hwnd.0 as isize, message }
    }

    pub fn ring(self) {
        // SAFETY: posting to a window that is gone only fails.
        let _ = unsafe { PostMessageW(Some(HWND(self.hwnd as *mut _)), self.message, WPARAM(0), LPARAM(0)) };
    }
}

impl Media {
    /// `hwnd` gets `message` each time something changed.
    pub fn start(hwnd: HWND, message: u32, online: bool, folder: PathBuf) -> Self {
        let shared = Arc::<Mutex<Shared>>::default();
        let (signal, signals) = channel();
        let bell = Bell::new(hwnd, message);
        let (worker_shared, worker_signal) = (shared.clone(), signal.clone());
        std::thread::spawn(move || {
            if let Err(error) = watch(&worker_shared, &worker_signal, &signals, bell, online, &folder) {
                eprintln!("mochi-desktop: cannot follow what is playing: {error}");
            }
        });
        Self { shared, signal }
    }

    pub fn now(&self) -> (Option<Playing>, Words) {
        let shared = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
        (shared.playing.clone(), shared.words.clone())
    }

    pub fn command(&self, command: Command) {
        let _ = self.signal.send(Signal::Do(command));
    }

    pub fn set_online(&self, online: bool) {
        let _ = self.signal.send(Signal::Online(online));
    }

    pub fn retry(&self) {
        let _ = self.signal.send(Signal::Retry);
    }
}

type Session = GlobalSystemMediaTransportControlsSession;

fn watch(
    shared: &Arc<Mutex<Shared>>,
    signal: &Sender<Signal>,
    signals: &Receiver<Signal>,
    bell: Bell,
    mut online: bool,
    folder: &Path,
) -> Result<()> {
    // SAFETY: first COM call on this thread.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.join()?;
    let notify = signal.clone();
    manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        let _ = notify.send(Signal::Changed);
        Ok(())
    }))?;
    let finder = start_finder(shared.clone(), bell);
    let mut followed: Option<Session> = None;
    let mut song = Track::default();
    let (mut clock, mut count, mut looks) = (Clock::default(), 0u64, 0u32);
    let _ = signal.send(Signal::Names);

    loop {
        // Nothing to look for while nothing plays: then only an event wakes this thread.
        let runs = clock.runs();
        let first = if runs {
            match signals.recv_timeout(LOOK) {
                Ok(first) => Some(first),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match signals.recv() {
                Ok(first) => Some(first),
                Err(_) => break,
            }
        };
        looks += 1;
        // Several events arrive for one change; handle them together.
        let (mut search, mut names, mut sought) = (false, looks % NAMES == 0, None);
        let quiet = first.is_none();
        for signal_now in first.into_iter().chain(signals.try_iter()) {
            match signal_now {
                Signal::Changed => {}
                Signal::Names => names = true,
                Signal::Do(command) => match followed.as_ref().map(|s| carry_out(s, command)) {
                    Some(Ok(true)) => {
                        if let Command::Seek(to) = command {
                            sought = Some(to);
                        }
                    }
                    Some(Err(error)) => eprintln!("mochi-desktop: the player did not respond: {error}"),
                    _ => {}
                },
                Signal::Online(on) => (online, search) = (on, true),
                Signal::Retry => search = true,
            }
        }
        let current = manager.GetCurrentSession().ok();
        let other = current != followed;
        if other {
            if let Some(session) = &current {
                follow(session, signal)?;
            }
            // Dropping the old session also ends its events.
            (followed, clock) = (current, Clock::default());
        }
        // A player can close between two calls; that is the same as nothing playing.
        let known = (!names && !other && !song.title.is_empty()).then_some(&song);
        let said = followed.as_ref().and_then(|s| read(s, known).ok());
        let said = said.filter(|(playing, _)| !playing.track.title.is_empty());
        let track = said.as_ref().map(|(playing, _)| playing.track.clone()).unwrap_or_default();
        let new_song = (&track.title, &track.artist) != (&song.title, &song.artist);
        // Browsers often report the length a moment after the title.
        let new_length = (track.duration - song.duration).abs() > 2.0;
        let now = mono();
        let before = clock;
        let mut playing = said.map(|(mut playing, report)| {
            if new_song || other {
                count += u64::from(new_song);
                clock.new_song(&report, now);
            } else {
                clock.report(&report, now);
            }
            // It goes there now, and the player says so a little later, or never.
            if let Some(to) = sought.filter(|_| !new_song) {
                clock.report(&Report { position: to, at: Some(now), mark: today(), ..report }, now);
            }
            (playing.clock, playing.song) = (clock, count);
            playing
        });
        if playing.is_none() {
            clock = Clock::default();
        }
        let mut changed = !quiet || new_song || new_length || other;
        // Looking without news must not draw anything again.
        changed |= before.runs() != clock.runs() || (before.position(now) - clock.position(now)).abs() > 0.02;
        {
            let mut shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
            if let (Some(new), Some(old)) = (&mut playing, &shared.playing)
                && !new_song
            {
                changed |= (new.playing, new.shuffle, new.repeat) != (old.playing, old.shuffle, old.repeat);
                new.art.clone_from(&old.art);
                new.poster.clone_from(&old.poster);
            }
            if new_song || new_length || search {
                shared.search += 1;
                let own = own_lyrics(folder, &track);
                let look = own.is_none() && online && !track.title.is_empty();
                shared.words = match own {
                    Some(lyrics) => Words::Found(Arc::new(lyrics)),
                    None if look => Words::Searching,
                    None => Words::Off,
                };
                let _ = finder.send(look.then(|| (shared.search, track.clone())));
            }
            shared.playing.clone_from(&playing);
        }
        song = track;
        if changed {
            bell.ring();
        }

        // The cover takes longest, so it comes after the names are on screen. Players
        // often send it after the names, so it is asked for again when they do.
        if let (Some(session), Some(now)) = (&followed, &playing)
            && (now.art.is_none() || (names && !quiet))
            && let Ok((title, art, poster)) = cover(session)
            // It can be the cover of the next song already.
            && title == song.title
        {
            let mut shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(playing) = &mut shared.playing
                && playing.art.as_ref().is_none_or(|old| old.data != art.data)
            {
                playing.poster = poster.map(Arc::new);
                playing.art = Some(Arc::new(art));
                drop(shared);
                bell.ring();
            }
        }
    }
    Ok(())
}

fn follow(session: &Session, signal: &Sender<Signal>) -> Result<()> {
    let (a, b, c) = (signal.clone(), signal.clone(), signal.clone());
    session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
        let _ = a.send(Signal::Names);
        Ok(())
    }))?;
    session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
        let _ = b.send(Signal::Changed);
        Ok(())
    }))?;
    session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
        let _ = c.send(Signal::Changed);
        Ok(())
    }))?;
    Ok(())
}

/// Windows counts time in steps of 100 nanoseconds.
const TICKS: f64 = 10_000_000.0;

/// What the player says now. The names are only asked for if they are not `known`.
fn read(session: &Session, known: Option<&Track>) -> Result<(Playing, Report)> {
    // The times first: asking for the names can take a while.
    let info = session.GetPlaybackInfo()?;
    let timeline = session.GetTimelineProperties()?;
    let now = mono();
    let playing = info.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    // While it loads, Chrome says "playing" with a speed of 0. Many do not say anything.
    let rate = info.PlaybackRate().and_then(|rate| rate.Value()).unwrap_or(1.0);
    let mark = timeline.LastUpdatedTime()?.universal_time;
    let age = (today() - mark) as f64 / TICKS;
    let start = timeline.StartTime()?.duration as f64 / TICKS;
    let duration = (timeline.EndTime()?.duration as f64 / TICKS - start).max(0.0);
    let report = Report {
        position: (timeline.Position()?.duration as f64 / TICKS - start).max(0.0),
        at: (0.0..30.0 * 86_400.0).contains(&age).then_some(now - age),
        mark,
        playing,
        rate,
        duration,
    };
    let track = match known {
        Some(known) => Track { duration, ..known.clone() },
        None => {
            let names = session.TryGetMediaPropertiesAsync()?.join()?;
            Track {
                title: names.Title()?.to_string_lossy(),
                artist: names.Artist()?.to_string_lossy(),
                album: names.AlbumTitle()?.to_string_lossy(),
                duration,
            }
        }
    };
    let controls = info.Controls()?;
    // Many players do not say; then there is no button for it.
    let shuffle = info.IsShuffleActive().and_then(|on| on.Value()).ok();
    let repeat = info.AutoRepeatMode().and_then(|mode| mode.Value()).ok().map(|mode| match mode {
        MediaPlaybackAutoRepeatMode::Track => Repeat::One,
        MediaPlaybackAutoRepeatMode::List => Repeat::All,
        _ => Repeat::Off,
    });
    let playing = Playing {
        can_seek: controls.IsPlaybackPositionEnabled()?,
        shuffle: shuffle.filter(|_| controls.IsShuffleEnabled().unwrap_or(false)),
        repeat: repeat.filter(|_| controls.IsRepeatEnabled().unwrap_or(false)),
        ..Playing::new(track, playing, 0.0)
    };
    Ok((playing, report))
}

/// Now, as Windows writes it into time stamps: in ticks since 1601.
fn today() -> i64 {
    const FROM_1601_TO_1970: i64 = 11_644_473_600 * 10_000_000;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() / 100);
    i64::try_from(now).unwrap_or(0) + FROM_1601_TO_1970
}

fn carry_out(session: &Session, command: Command) -> Result<bool> {
    match command {
        Command::PlayPause => session.TryTogglePlayPauseAsync()?,
        Command::Next => session.TrySkipNextAsync()?,
        Command::Previous => session.TrySkipPreviousAsync()?,
        Command::Shuffle(on) => session.TryChangeShuffleActiveAsync(on)?,
        Command::Repeat(how) => session.TryChangeAutoRepeatModeAsync(match how {
            Repeat::Off => MediaPlaybackAutoRepeatMode::None,
            Repeat::One => MediaPlaybackAutoRepeatMode::Track,
            Repeat::All => MediaPlaybackAutoRepeatMode::List,
        })?,
        Command::Seek(to) => session.TryChangePlaybackPositionAsync((to * TICKS) as i64)?,
    }
    .join()
}

/// Loads the cover, scaled down, and says to which title it belongs. The second picture is
/// a larger one, if there is more to see in it.
fn cover(session: &Session) -> Result<(String, Pixels, Option<Pixels>)> {
    let names = session.TryGetMediaPropertiesAsync()?.join()?;
    let stream = names.Thumbnail()?.OpenReadAsync()?.join()?;
    let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
    let (w, h) = (decoder.PixelWidth()?.max(1), decoder.PixelHeight()?.max(1));
    let small = scaled(&decoder, (w, h), ART_SIZE)?;
    let large = if w.min(h) > ART_SIZE + 40 { scaled(&decoder, (w, h), POSTER_SIZE).ok() } else { None };
    Ok((names.Title()?.to_string_lossy(), small, large))
}

fn scaled(decoder: &BitmapDecoder, (w, h): (u32, u32), size: u32) -> Result<Pixels> {
    let scale = (f64::from(size) / f64::from(w.min(h))).min(1.0);
    let fit = |v: u32| ((f64::from(v) * scale).round() as u32).max(1);
    let (width, height) = (fit(w), fit(h));
    let transform = BitmapTransform::new()?;
    transform.SetScaledWidth(width)?;
    transform.SetScaledHeight(height)?;
    transform.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    let data = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Premultiplied,
            &transform,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .join()?
        .DetachPixelData()?
        .to_vec();
    if data.len() != width as usize * height as usize * 4 {
        return Err(windows::core::Error::empty());
    }
    Ok(Pixels { width, height, data })
}

/// Where a person's own lyrics for a song are: `Artist - Title.lrc`.
pub fn lyrics_file(folder: &Path, track: &Track) -> PathBuf {
    // Names come from outside, so nothing in them may lead to another folder.
    let name: String = format!("{} - {}.lrc", track.artist, track.title)
        .chars()
        .map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c })
        .collect();
    folder.join(name)
}

/// They come first and need no connection.
fn own_lyrics(folder: &Path, track: &Track) -> Option<Lyrics> {
    let text = std::fs::read_to_string(lyrics_file(folder, track)).ok()?;
    let lyrics = Lyrics::parse(&text, track.duration);
    (!lyrics.lines.is_empty()).then_some(lyrics)
}

/// Looks lyrics up on its own thread, so a slow connection never blocks the buttons.
fn start_finder(shared: Arc<Mutex<Shared>>, bell: Bell) -> Sender<Option<(u64, Track)>> {
    let (send, wanted) = channel::<Option<(u64, Track)>>();
    std::thread::spawn(move || {
        // SAFETY: first COM call on this thread.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        while let Ok(mut next) = wanted.recv() {
            // Skipping through songs: only the last one matters.
            while let Ok(newer) = wanted.try_recv() {
                next = newer;
            }
            let Some((search, track)) = next else { continue };
            let words = look_up(&track).unwrap_or_else(|error| {
                eprintln!("mochi-desktop: lyrics library not reached: {error}");
                Words::Offline
            });
            let mut shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
            if shared.answer(search, words) {
                drop(shared);
                bell.ring();
            }
        }
    });
    send
}

pub fn look_up(track: &Track) -> Result<Words> {
    let client = HttpClient::new()?;
    // A generic name: the library does not need to know more.
    client.DefaultRequestHeaders()?.UserAgent()?.TryParseAdd(&HSTRING::from("lyrics-client/1.0"))?;
    for guess in track.guesses() {
        let address = format!(
            "https://{LIBRARY}/api/search?track_name={}&artist_name={}",
            escape(&guess.title),
            escape(&guess.artist)
        );
        let answer = client.GetAsync(&Uri::CreateUri(&HSTRING::from(address))?)?.join()?;
        answer.EnsureSuccessStatusCode()?;
        let text = answer.Content()?.ReadAsStringAsync()?.join()?.to_string_lossy();
        let found: Vec<Found> = serde_json::from_str(&text).unwrap_or_default();
        if let Some(best) = guess.choose(found) {
            if best.instrumental {
                return Ok(Words::Instrumental);
            }
            let lyrics = best.lyrics(track);
            if !lyrics.lines.is_empty() {
                return Ok(Words::Found(Arc::new(lyrics)));
            }
        }
    }
    Ok(Words::Missing)
}

/// Percent-encoding for one value in a web address.
pub fn escape(text: &str) -> String {
    use std::fmt::Write;
    text.bytes().fold(String::with_capacity(text.len() * 2), |mut out, byte| {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cannot_change_the_address() {
        assert_eq!(escape("a b&c=d?/#é"), "a%20b%26c%3Dd%3F%2F%23%C3%A9");
    }

    #[test]
    fn own_lyrics_are_found_and_names_stay_in_their_folder() {
        let folder = std::env::temp_dir().join(format!("mochi-lyrics-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("makes a folder");
        std::fs::write(folder.join("A_B - Rain_.lrc"), "[00:01.00]Drip drop").expect("writes");
        let track = |artist: &str, title: &str| Track {
            title: title.into(),
            artist: artist.into(),
            duration: 60.0,
            ..Default::default()
        };
        assert_eq!(own_lyrics(&folder, &track("A/B", "Rain?")).map(|l| l.lines.len()), Some(1));
        assert!(own_lyrics(&folder, &track("..\\A_B", "Rain_")).is_none());
        std::fs::remove_dir_all(folder).expect("cleans up");
    }

    /// Needs the internet: `cargo test -- --ignored lyrics_library`
    #[test]
    #[ignore = "asks lrclib.net"]
    fn the_lyrics_library_answers() {
        // SAFETY: first COM call on this test thread.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok() }.expect("starts COM");
        let look = |title: &str, artist: &str, duration| {
            let track = Track { title: title.into(), artist: artist.into(), duration, ..Default::default() };
            look_up(&track).expect("is online")
        };
        // As a browser reports it, with extra words in the title.
        let Words::Found(lyrics) =
            look("Bohemian Rhapsody (Official Video Remastered)", "Queen Official", 355.0)
        else {
            panic!("a very well known song was not found")
        };
        println!("{} lines, {:?}", lyrics.lines.len(), lyrics.sync);
        assert!(lyrics.lines.len() > 20);
        assert!(matches!(look("zzqx no such song 8841", "nobody at all", 100.0), Words::Missing));
    }

    #[test]
    fn answers_for_another_song_are_thrown_away() {
        let found = || Words::Found(Arc::new(Lyrics::parse("[00:01]old", 9.0)));
        let mut shared = Shared { words: Words::Searching, search: 2, ..Default::default() };
        // The song changed while the library was looking for the one before.
        assert!(!shared.answer(1, found()) && matches!(shared.words, Words::Searching));
        assert!(shared.answer(2, found()) && matches!(shared.words, Words::Found(_)));
        // Lyrics from the person's own file came first.
        assert!(!shared.answer(2, Words::Missing) && matches!(shared.words, Words::Found(_)));
    }

    #[test]
    fn the_song_moves_only_while_it_plays_and_lyrics_follow_the_correction() {
        let track = Track { title: "Rain".into(), duration: 10.0, ..Default::default() };
        let (paused, mut playing) =
            (Playing::new(track.clone(), false, 4.0), Playing::new(track.clone(), true, 4.5));
        let ending = Playing::new(track, true, 9.999);
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!((paused.sung(), paused.until(6.0)), (paused.position(), None));
        assert!(playing.position() >= 4.52 && playing.position() < 5.5);
        assert_eq!(ending.position(), 10.0);
        // Later means that a line comes after its time in the file.
        playing.later = 0.5;
        assert!((playing.position() - playing.sung() - 0.5).abs() < 0.01);
        assert!(playing.until(6.0).is_some_and(|wait| wait > 1.4 && wait < 2.0));
    }
}
