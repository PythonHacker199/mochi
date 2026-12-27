//! What is playing, from any app: Spotify, YouTube Music in a browser, and so on.
//!
//! Windows collects this from every player, so MOCHI needs no account, password
//! or key. Two threads do the waiting; the window thread only reads results.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use mochi_music::{Found, Lyrics, Track};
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

#[derive(Clone)]
pub struct Playing {
    pub track: Track,
    pub playing: bool,
    pub can_seek: bool,
    /// In any order, and whether songs come again. `None` if the player has no such switch.
    pub shuffle: Option<bool>,
    pub repeat: Option<Repeat>,
    pub art: Option<Arc<Pixels>>,
    position: f64,
    measured: Instant,
}

impl Playing {
    pub fn new(track: Track, playing: bool, position: f64) -> Self {
        Self {
            track,
            playing,
            can_seek: true,
            shuffle: None,
            repeat: None,
            art: None,
            position,
            measured: Instant::now(),
        }
    }

    /// Seconds into the song, right now.
    pub fn position(&self) -> f64 {
        let moved = if self.playing { self.measured.elapsed().as_secs_f64() } else { 0.0 };
        let position = self.position + moved;
        if self.track.duration > 0.0 { position.min(self.track.duration) } else { position }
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
    Do(Command),
    Online(bool),
    Retry,
}

#[derive(Default)]
struct Shared {
    playing: Option<Playing>,
    words: Words,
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
    let _ = signal.send(Signal::Changed);

    while let Ok(first) = signals.recv() {
        // Several events arrive for one change; handle them together.
        let mut search = false;
        for signal_now in std::iter::once(first).chain(signals.try_iter()) {
            match signal_now {
                Signal::Changed => {}
                Signal::Do(command) => {
                    if let Some(Err(error)) = followed.as_ref().map(|s| carry_out(s, command)) {
                        eprintln!("mochi-desktop: the player did not respond: {error}");
                    }
                }
                Signal::Online(on) => (online, search) = (on, true),
                Signal::Retry => search = true,
            }
        }
        let current = manager.GetCurrentSession().ok();
        if current != followed {
            if let Some(session) = &current {
                follow(session, signal)?;
            }
            // Dropping the old session also ends its events.
            followed = current;
        }
        // A player can close between two calls; that is the same as nothing playing.
        let mut playing = followed.as_ref().and_then(|s| read(s).ok()).filter(|p| !p.track.title.is_empty());
        let track = playing.as_ref().map(|p| p.track.clone()).unwrap_or_default();
        let new_song = (&track.title, &track.artist) != (&song.title, &song.artist);
        // Browsers often report the length a moment after the title.
        let new_length = (track.duration - song.duration).abs() > 2.0;
        {
            let mut shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
            if let (Some(new), Some(old)) = (&mut playing, &shared.playing)
                && !new_song
            {
                // Small corrections would make the lyrics twitch.
                if new.playing && old.playing && (new.position() - old.position()).abs() < 0.12 {
                    (new.position, new.measured) = (old.position, old.measured);
                }
                new.art.clone_from(&old.art);
            }
            if new_song || new_length || search {
                let own = own_lyrics(folder, &track);
                let look = own.is_none() && online && !track.title.is_empty();
                shared.words = match own {
                    Some(lyrics) => Words::Found(Arc::new(lyrics)),
                    None if look => Words::Searching,
                    None => Words::Off,
                };
                let _ = finder.send(look.then(|| track.clone()));
            }
            shared.playing.clone_from(&playing);
        }
        song = track;
        bell.ring();

        // The cover takes longest, so it comes after the names are on screen.
        if let (Some(session), Some(now)) = (&followed, &playing)
            && now.art.is_none()
            && let Ok(art) = cover(session)
        {
            let mut shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(playing) = &mut shared.playing {
                playing.art = Some(Arc::new(art));
            }
            drop(shared);
            bell.ring();
        }
    }
    Ok(())
}

fn follow(session: &Session, signal: &Sender<Signal>) -> Result<()> {
    let sender = || {
        let signal = signal.clone();
        move || {
            let _ = signal.send(Signal::Changed);
            Ok(())
        }
    };
    let (a, b, c) = (sender(), sender(), sender());
    session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| a()))?;
    session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| b()))?;
    session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| c()))?;
    Ok(())
}

/// Windows counts time in steps of 100 nanoseconds.
const TICKS: f64 = 10_000_000.0;

fn read(session: &Session) -> Result<Playing> {
    let names = session.TryGetMediaPropertiesAsync()?.join()?;
    let info = session.GetPlaybackInfo()?;
    let timeline = session.GetTimelineProperties()?;
    let playing = info.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let mut position = timeline.Position()?.duration as f64 / TICKS;
    if playing {
        // The position was true when the player last reported it.
        let age = age(timeline.LastUpdatedTime()?.universal_time);
        if (0.0..6.0 * 3600.0).contains(&age) {
            position += age;
        }
    }
    let track = Track {
        title: names.Title()?.to_string_lossy(),
        artist: names.Artist()?.to_string_lossy(),
        album: names.AlbumTitle()?.to_string_lossy(),
        duration: timeline.EndTime()?.duration as f64 / TICKS,
    };
    let controls = info.Controls()?;
    let can_seek = controls.IsPlaybackPositionEnabled()?;
    // Many players do not say; then there is no button for it.
    let shuffle = info.IsShuffleActive().and_then(|on| on.Value()).ok();
    let repeat = info.AutoRepeatMode().and_then(|mode| mode.Value()).ok().map(|mode| match mode {
        MediaPlaybackAutoRepeatMode::Track => Repeat::One,
        MediaPlaybackAutoRepeatMode::List => Repeat::All,
        _ => Repeat::Off,
    });
    Ok(Playing {
        can_seek,
        shuffle: shuffle.filter(|_| controls.IsShuffleEnabled().unwrap_or(false)),
        repeat: repeat.filter(|_| controls.IsRepeatEnabled().unwrap_or(false)),
        ..Playing::new(track, playing, position)
    })
}

/// Seconds since a Windows time stamp, which counts from 1601.
fn age(stamp: i64) -> f64 {
    const FROM_1601_TO_1970: f64 = 11_644_473_600.0;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    now + FROM_1601_TO_1970 - stamp as f64 / TICKS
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

/// Loads the cover, scaled down.
fn cover(session: &Session) -> Result<Pixels> {
    let stream = session.TryGetMediaPropertiesAsync()?.join()?.Thumbnail()?.OpenReadAsync()?.join()?;
    let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
    let (w, h) = (decoder.PixelWidth()?.max(1), decoder.PixelHeight()?.max(1));
    let scale = (f64::from(ART_SIZE) / f64::from(w.min(h))).min(1.0);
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
fn start_finder(shared: Arc<Mutex<Shared>>, bell: Bell) -> Sender<Option<Track>> {
    let (send, wanted) = channel::<Option<Track>>();
    std::thread::spawn(move || {
        // SAFETY: first COM call on this thread.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        while let Ok(mut track) = wanted.recv() {
            // Skipping through songs: only the last one matters.
            while let Ok(newer) = wanted.try_recv() {
                track = newer;
            }
            let Some(track) = track else { continue };
            let words = look_up(&track).unwrap_or_else(|error| {
                eprintln!("mochi-desktop: lyrics library not reached: {error}");
                Words::Offline
            });
            let mut shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
            let same = shared.playing.as_ref().is_some_and(|p| p.track.title == track.title);
            if same && matches!(shared.words, Words::Searching) {
                shared.words = words;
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
            let lyrics = Lyrics::parse(best.synced_lyrics.as_deref().unwrap_or_default(), best.duration);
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
        println!(
            "{} lines, {} words",
            lyrics.lines.len(),
            lyrics.lines.iter().map(|l| l.words.len()).sum::<usize>()
        );
        assert!(lyrics.lines.len() > 20);
        assert!(matches!(look("zzqx no such song 8841", "nobody at all", 100.0), Words::Missing));
    }

    #[test]
    fn the_clock_runs_only_while_playing_and_stops_at_the_end() {
        let track = Track { title: "Rain".into(), duration: 10.0, ..Default::default() };
        let wait = std::time::Duration::from_millis(20);
        let (paused, playing) =
            (Playing::new(track.clone(), false, 4.0), Playing::new(track.clone(), true, 4.0));
        let ending = Playing::new(track, true, 9.999);
        std::thread::sleep(wait);
        assert_eq!(paused.position(), 4.0);
        assert!(playing.position() >= 4.02);
        assert_eq!(ending.position(), 10.0);
    }
}
