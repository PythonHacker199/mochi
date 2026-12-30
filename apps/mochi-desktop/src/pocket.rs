//! Things the notch keeps for a while: files that were dropped on it, and what was
//! copied.
//!
//! Both stay in memory only and are gone when MOCHI ends, apart from texts that the
//! person pins. Files are never moved, copied or deleted: the notch just remembers
//! where they are.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use mochi_design::icons::Icon;
use mochi_paint::{read_bytes, to_png};
use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{BI_BITFIELDS, BITMAPINFOHEADER};
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::Win32::UI::Shell::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

use crate::apps::Pixels;
use crate::brain::{self, Kind};
use crate::media::Bell;
use crate::wallpaper::{PICTURES, VIDEOS};

/// As many as the notch has room for.
pub const FILES: usize = 8;
/// Texts that are not pinned.
pub const TEXTS: usize = 30;
/// Pictures need much more memory than texts.
pub const SHOTS: usize = 3;
/// More pinned texts than this are a document.
pub const PINS: usize = 20;
/// Longer texts are not kept, so a copied book does not fill the memory.
const LONGEST: usize = 4000;
/// Larger pictures are left alone, in bytes before they are packed.
const LARGEST: usize = 140 << 20;

/// A copied picture, packed as a PNG, and a small one to look at.
pub struct Shot {
    pub width: u32,
    pub height: u32,
    png: Vec<u8>,
    pub small: Pixels,
}

#[derive(Clone)]
pub enum Body {
    Text(String),
    Picture(Arc<Shot>),
}

#[derive(Clone)]
pub struct Clip {
    pub body: Body,
    pub kind: Kind,
    pub pinned: bool,
}

impl Clip {
    pub fn text(text: String, pinned: bool) -> Self {
        Self { kind: brain::kind(&text), body: Body::Text(text), pinned }
    }

    pub fn words(&self) -> Option<&str> {
        if let Body::Text(text) = &self.body { Some(text) } else { None }
    }
}

options!(
    /// What the list of copied things is narrowed to.
    Filter {
        #[default]
        All = "All",
        Pinned = "Pinned",
        Links = "Links",
        Colours = "Colours",
        Pictures = "Pictures",
    }
);

impl Filter {
    fn takes(self, clip: &Clip) -> bool {
        match self {
            Self::All => true,
            Self::Pinned => clip.pinned,
            Self::Links => matches!(clip.kind, Kind::Link | Kind::Mail),
            Self::Colours => matches!(clip.kind, Kind::Colour(_)),
            Self::Pictures => matches!(clip.body, Body::Picture(_)),
        }
    }
}

#[derive(Default)]
pub struct Pocket {
    pub files: Vec<PathBuf>,
    /// Pinned ones first, and then the newest first.
    pub clips: Vec<Clip>,
}

impl Pocket {
    pub fn with_pins(pins: &[String]) -> Self {
        Self { clips: pins.iter().map(|pin| Clip::text(pin.clone(), true)).collect(), ..Self::default() }
    }

    /// Takes over dropped files, the newest first. Returns how many were new.
    pub fn add_files(&mut self, files: Vec<PathBuf>) -> usize {
        let before = self.files.len();
        let new: Vec<_> = files.into_iter().filter(|file| file.is_absolute()).collect();
        self.files.retain(|file| !new.contains(file));
        let known = before - self.files.len();
        let count = new.len() - known.min(new.len());
        self.files.splice(0..0, new);
        self.files.truncate(FILES);
        count
    }

    /// Where the ones begin that are not pinned.
    fn loose(&self) -> usize {
        self.clips.iter().take_while(|clip| clip.pinned).count()
    }

    pub fn add_text(&mut self, text: String) {
        if text.trim().is_empty() || text.chars().count() > LONGEST {
            return;
        }
        let same = |clip: &Clip| clip.words() == Some(&text);
        // A pinned one stays where it is.
        if self.clips.iter().any(|clip| clip.pinned && same(clip)) {
            return;
        }
        self.clips.retain(|clip| !same(clip));
        self.add(Clip::text(text, false));
    }

    pub fn add_picture(&mut self, shot: Shot) {
        let same = |clip: &Clip| matches!(&clip.body, Body::Picture(old) if old.png == shot.png);
        self.clips.retain(|clip| !same(clip));
        self.add(Clip { body: Body::Picture(Arc::new(shot)), kind: Kind::Plain, pinned: false });
    }

    fn add(&mut self, clip: Clip) {
        self.clips.insert(self.loose(), clip);
        let (mut texts, mut shots) = (0, 0);
        self.clips.retain(|clip| {
            let (count, most) = match clip.body {
                _ if clip.pinned => return true,
                Body::Text(_) => (&mut texts, TEXTS),
                Body::Picture(_) => (&mut shots, SHOTS),
            };
            *count += 1;
            *count <= most
        });
    }

    /// Pins a text or lets go of it. Pictures cannot be pinned: they are not written down.
    pub fn pin(&mut self, index: usize) {
        if self.clips.get(index).is_none_or(|clip| clip.words().is_none()) {
            return;
        }
        let mut clip = self.clips.remove(index);
        clip.pinned = !clip.pinned && self.loose() < PINS;
        self.clips.insert(self.loose(), clip);
    }

    /// The pinned texts, to write them down.
    pub fn pins(&self) -> Vec<String> {
        let pinned = self.clips.iter().filter(|clip| clip.pinned);
        pinned.filter_map(|clip| clip.words().map(str::to_owned)).collect()
    }

    /// Everything apart from what is pinned.
    pub fn forget_clips(&mut self) {
        self.clips.retain(|clip| clip.pinned);
    }

    /// The places of those that suit the filter and what was typed, the best first.
    pub fn found(&self, filter: Filter, typed: &str) -> Vec<usize> {
        let mut all: Vec<_> = self
            .clips
            .iter()
            .enumerate()
            .filter(|(_, clip)| filter.takes(clip))
            .map(|(index, clip)| {
                let score = match clip.words() {
                    _ if typed.trim().is_empty() => 1,
                    Some(text) => brain::suits(text, typed),
                    None => 0,
                };
                (score, index)
            })
            .filter(|(score, _)| *score > 0)
            .collect();
        // Equal ones keep their order.
        all.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        all.into_iter().map(|(_, index)| index).collect()
    }
}

pub fn icon(file: &Path) -> Icon {
    let Some(kind) = file.extension().map(|kind| kind.to_string_lossy().to_lowercase()) else {
        return Icon::Folder;
    };
    match kind.as_str() {
        kind if PICTURES.contains(&kind) => Icon::Image,
        kind if VIDEOS.contains(&kind) => Icon::Play,
        "mp3" | "wav" | "flac" | "m4a" | "ogg" | "opus" => Icon::Music,
        "zip" | "7z" | "rar" => Icon::Grid,
        "xlsx" | "xls" | "csv" => Icon::Chart,
        _ => Icon::Note,
    }
}

/// Reads the files of a drop and tells Windows that it is done.
pub fn dropped(drop: HDROP) -> Vec<PathBuf> {
    // SAFETY: Windows gave this handle with the message; it is finished exactly once.
    unsafe {
        let count = DragQueryFileW(drop, u32::MAX, None);
        let list = (0..count.min(FILES as u32))
            .map(|index| {
                let mut name = vec![0u16; DragQueryFileW(drop, index, None) as usize + 1];
                let length = DragQueryFileW(drop, index, Some(&mut name)) as usize;
                PathBuf::from(String::from_utf16_lossy(&name[..length]))
            })
            .collect();
        DragFinish(drop);
        list
    }
}

/// Lets the person drag a file out of the notch. Returns when it is let go.
/// Only copies and shortcuts are offered, so the original always stays.
pub fn drag_out(owner: HWND, file: &Path) -> Result<()> {
    // SAFETY: called on the window thread, which has an apartment of its own. The
    // objects are gone before `OleUninitialize`.
    unsafe {
        OleInitialize(None)?;
        let dragged = (|| {
            let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(file), None)?;
            let data: IDataObject = item.BindToHandler(None, &BHID_DataObject)?;
            SHDoDragDrop(Some(owner), &data, None, DROPEFFECT_COPY | DROPEFFECT_LINK).map(|_| ())
        })();
        OleUninitialize();
        dragged
    }
}

pub fn open(file: &Path) {
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    // SAFETY: the string outlives the call. The person dropped this file and clicked on it.
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(file), None, None, SW_SHOWNORMAL) };
}

/// The clipboard is open as long as this lives.
struct Open;

impl Open {
    fn new(owner: HWND) -> Option<Self> {
        // SAFETY: closed in `drop`.
        unsafe { OpenClipboard(Some(owner)) }.ok().map(|()| Self)
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: it was opened by this thread.
        let _ = unsafe { CloseClipboard() };
    }
}

/// Password managers mark what nobody should keep.
fn is_private() -> bool {
    let has = |name: PCWSTR| {
        // SAFETY: the name is static.
        unsafe { IsClipboardFormatAvailable(RegisterClipboardFormatW(name)).is_ok() }
    };
    has(w!("ExcludeClipboardContentFromMonitorProcessing"))
        || has(w!("Clipboard Viewer Ignore"))
        || has(w!("CanIncludeInClipboardHistory"))
}

/// What was copied, as Windows keeps it.
pub enum Copied {
    Text(String),
    /// A picture as it would be in a BMP file.
    Picture(Vec<u8>),
}

/// The bytes of one format. The clipboard has to be open.
fn bytes(format: u16, most: usize) -> Option<Vec<u8>> {
    // SAFETY: the clipboard is open, so the memory stays valid. Its size bounds the copy.
    unsafe {
        let memory = HGLOBAL(GetClipboardData(u32::from(format)).ok()?.0);
        let size = GlobalSize(memory);
        if size == 0 || size > most {
            return None;
        }
        let start = GlobalLock(memory).cast::<u8>();
        if start.is_null() {
            return None;
        }
        let data = std::slice::from_raw_parts(start, size).to_vec();
        let _ = GlobalUnlock(memory);
        Some(data)
    }
}

/// The copied text or picture, unless it is marked as private.
pub fn copied(owner: HWND) -> Option<Copied> {
    let _open = Open::new(owner)?;
    if is_private() {
        return None;
    }
    // Many programs offer a picture of the text too, so the text counts first.
    if let Some(data) = bytes(CF_UNICODETEXT.0, 16 << 20) {
        let units: Vec<_> = data.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
        let end = units.iter().position(|unit| *unit == 0).unwrap_or(units.len());
        return (end <= LONGEST * 2).then(|| Copied::Text(String::from_utf16_lossy(&units[..end])));
    }
    bytes(CF_DIB.0, LARGEST).and_then(|data| bitmap_file(&data)).map(Copied::Picture)
}

/// Puts the head of a BMP file before the picture of the clipboard.
fn bitmap_file(picture: &[u8]) -> Option<Vec<u8>> {
    let long = |at: usize| Some(u32::from_le_bytes(picture.get(at..at + 4)?.try_into().ok()?));
    let (size, kind, used) = (long(0)?, long(16)?, long(32)?);
    let depth = u16::from_le_bytes(picture.get(14..16)?.try_into().ok()?);
    if (size as usize) < size_of::<BITMAPINFOHEADER>() || size as usize > picture.len() {
        return None;
    }
    // Between the head and the pixels lie masks for the colours, or a list of colours.
    let masks = if kind == BI_BITFIELDS.0 && size as usize == size_of::<BITMAPINFOHEADER>() { 12 } else { 0 };
    let list = if depth <= 8 && used == 0 { 1 << depth } else { used.min(256) };
    let pixels = 14 + size + masks + list * 4;
    let mut file = Vec::with_capacity(14 + picture.len());
    file.extend(b"BM");
    file.extend((14 + picture.len() as u32).to_le_bytes());
    file.extend([0; 4]);
    file.extend(pixels.to_le_bytes());
    file.extend(picture);
    Some(file)
}

/// Pictures that are being packed on a thread of their own.
#[derive(Clone)]
pub struct Packer {
    done: Arc<Mutex<Vec<Shot>>>,
    bell: Bell,
}

impl Packer {
    pub fn new(bell: Bell) -> Self {
        Self { done: Arc::default(), bell }
    }

    pub fn pack(&self, file: Vec<u8>) {
        let packer = self.clone();
        std::thread::spawn(move || match Shot::new(&file) {
            Ok(shot) => {
                packer.done.lock().unwrap_or_else(PoisonError::into_inner).push(shot);
                packer.bell.ring();
            }
            Err(error) => eprintln!("mochi-desktop: a copied picture could not be read: {error}"),
        });
    }

    pub fn take(&self) -> Vec<Shot> {
        std::mem::take(&mut self.done.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl Shot {
    /// From the bytes of any picture file.
    pub fn new(file: &[u8]) -> Result<Self> {
        let (width, height, pixels) = read_bytes(file, u32::MAX)?;
        let png = to_png(width, height, &pixels)?;
        drop(pixels);
        let (w, h, data) = read_bytes(&png, 160)?;
        Ok(Self { width, height, png, small: Pixels { width: w, height: h, data } })
    }
}

/// Puts one format on the clipboard.
///
/// # Safety
/// The clipboard has to be open and empty, and `data` has to be what `format` means.
unsafe fn put(format: u16, data: &[u8]) -> Result<()> {
    // SAFETY: the memory has room for the data, and Windows owns it once it is set.
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, data.len())?;
        let start = GlobalLock(memory).cast::<u8>();
        if start.is_null() {
            return Err(windows::core::Error::from_thread());
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), start, data.len());
        let _ = GlobalUnlock(memory);
        SetClipboardData(u32::from(format), Some(HANDLE(memory.0)))?;
    }
    Ok(())
}

/// Puts a picture on the clipboard: rows of BGRA from top to bottom.
pub fn copy_pixels(owner: HWND, width: u32, height: u32, pixels: &[u8]) -> Result<()> {
    let header = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: width as i32,
        biHeight: height as i32,
        biPlanes: 1,
        biBitCount: 32,
        biSizeImage: pixels.len() as u32,
        ..Default::default()
    };
    let mut data = Vec::with_capacity(size_of::<BITMAPINFOHEADER>() + pixels.len());
    // SAFETY: a plain struct without gaps, read as its bytes.
    data.extend(unsafe {
        std::slice::from_raw_parts((&raw const header).cast::<u8>(), size_of::<BITMAPINFOHEADER>())
    });
    // This format begins with the lowest row.
    pixels.chunks_exact(width.max(1) as usize * 4).rev().for_each(|row| data.extend(row));
    let _open = Open::new(owner).ok_or_else(windows::core::Error::from_thread)?;
    // SAFETY: opened above; the data is a head with its rows.
    unsafe {
        EmptyClipboard()?;
        put(CF_DIB.0, &data)
    }
}

/// Puts something that was copied before on the clipboard once more.
pub fn copy_again(owner: HWND, clip: &Clip) -> Result<()> {
    match &clip.body {
        Body::Text(text) => copy(owner, text),
        Body::Picture(shot) => {
            let (width, height, pixels) = read_bytes(&shot.png, u32::MAX)?;
            copy_pixels(owner, width, height, &pixels)
        }
    }
}

/// Puts a text on the clipboard.
pub fn copy(owner: HWND, text: &str) -> Result<()> {
    let wide: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    let _open = Open::new(owner).ok_or_else(windows::core::Error::from_thread)?;
    // SAFETY: opened above; the text ends with a zero.
    unsafe {
        EmptyClipboard()?;
        put(CF_UNICODETEXT.0, &wide)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_kept_once_and_the_newest_first() {
        let mut pocket = Pocket::default();
        let file = |name: &str| PathBuf::from(format!(r"C:\a\{name}"));
        assert_eq!(pocket.add_files(vec![file("1"), file("2")]), 2);
        assert_eq!(pocket.add_files(vec![file("2"), file("3")]), 1);
        assert_eq!(pocket.files, [file("2"), file("3"), file("1")]);
        assert_eq!(pocket.add_files(vec![PathBuf::from("not-a-full-path.txt")]), 0);
        pocket.add_files((0..20).map(|i| file(&format!("x{i}"))).collect());
        assert_eq!(pocket.files.len(), FILES);
    }

    fn words(pocket: &Pocket) -> Vec<&str> {
        pocket.clips.iter().filter_map(Clip::words).collect()
    }

    fn shot(colour: u8) -> Shot {
        let pixels = [colour, 20, 30, 255].repeat(400 * 100);
        Shot::new(&to_png(400, 100, &pixels).expect("a file")).expect("a picture")
    }

    #[test]
    fn texts_are_kept_once_and_long_ones_not_at_all() {
        let mut pocket = Pocket::default();
        for text in ["one", "two", "one", "  ", &"x".repeat(LONGEST + 1)] {
            pocket.add_text(text.into());
        }
        assert_eq!(words(&pocket), ["one", "two"]);
        (0..99).for_each(|i| pocket.add_text(i.to_string()));
        assert_eq!(pocket.clips.len(), TEXTS);
    }

    #[test]
    fn pins_stay_in_front_and_are_the_only_ones_to_be_written_down() {
        let mut pocket = Pocket::with_pins(&["home".into()]);
        for text in ["a", "b", "home"] {
            pocket.add_text(text.into());
        }
        assert_eq!(words(&pocket), ["home", "b", "a"]);
        pocket.pin(2);
        assert_eq!(
            (words(&pocket), pocket.pins()),
            (vec!["home", "a", "b"], vec!["home".into(), "a".into()])
        );
        pocket.pin(0);
        assert_eq!((words(&pocket), pocket.pins()), (vec!["a", "home", "b"], vec!["a".into()]));
        (0..99).for_each(|i| pocket.add_text(i.to_string()));
        assert_eq!((words(&pocket)[0], pocket.clips.len()), ("a", TEXTS + 1));
        pocket.pin(999);
        pocket.forget_clips();
        assert_eq!(words(&pocket), ["a"]);
        for i in 0..PINS + 5 {
            pocket.add_text(format!("pin {i}"));
            let new = pocket.clips.len() - 1;
            pocket.pin(new);
        }
        assert_eq!(pocket.pins().len(), PINS);
    }

    #[test]
    fn few_pictures_are_kept_and_none_is_pinned() {
        let mut pocket = Pocket::default();
        pocket.add_text("words".into());
        for colour in [1, 2, 3, 4, 4] {
            pocket.add_picture(shot(colour));
        }
        let pictures = pocket.found(Filter::Pictures, "");
        assert_eq!(pictures, [0, 1, 2]);
        assert_eq!(pictures.len(), SHOTS);
        let Body::Picture(first) = &pocket.clips[0].body else { panic!("a picture") };
        assert_eq!((first.width, first.height, first.small.width, first.small.data[0]), (400, 100, 160, 4));
        pocket.pin(0);
        assert!(!pocket.clips[0].pinned && words(&pocket) == ["words"]);
        // A search is for words.
        assert!(pocket.found(Filter::Pictures, "words").is_empty());
    }

    #[test]
    fn the_list_can_be_narrowed_and_searched() {
        let mut pocket = Pocket::with_pins(&["https://example.com/flour".into()]);
        for text in ["#A8D8F0", "wildflour", "Two cups of flour", "flour first"] {
            pocket.add_text(text.into());
        }
        assert_eq!(pocket.found(Filter::All, " "), [0, 1, 2, 3, 4]);
        assert_eq!(pocket.found(Filter::Pinned, ""), [0]);
        assert!(pocket.found(Filter::All, "sugar").is_empty());
        if brain::is_there() {
            assert_eq!(
                (pocket.found(Filter::Links, ""), pocket.found(Filter::Colours, "")),
                (vec![0], vec![4])
            );
            // At the start, at a word, and inside one.
            assert_eq!(pocket.found(Filter::All, "FLOUR"), [1, 2, 0, 3]);
        }
    }

    #[test]
    fn a_picture_of_the_clipboard_becomes_a_file() {
        // Two pixels beside each other: the rows of this format begin at the bottom.
        let mut dib = Vec::new();
        for value in [40u32, 2, 1, 1 | 32 << 16, 0, 8, 0, 0, 0, 0] {
            dib.extend(value.to_le_bytes());
        }
        dib.extend([10, 20, 30, 0, 40, 50, 60, 0]);
        let file = bitmap_file(&dib).expect("a file");
        let (w, h, data) = read_bytes(&file, 99).expect("a picture");
        assert_eq!((w, h, data), (2, 1, vec![10, 20, 30, 255, 40, 50, 60, 255]));
        for broken in [&dib[..0], &dib[..10], &dib[..39]] {
            assert!(bitmap_file(broken).is_none());
        }
        let mut huge = dib.clone();
        huge[..4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(bitmap_file(&huge).is_none());
    }

    #[test]
    #[ignore = "changes the clipboard"]
    fn a_text_survives_the_clipboard() {
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, HWND_MESSAGE, WINDOW_STYLE};
        // SAFETY: a plain window of a class that Windows has, without a screen.
        let owner = unsafe {
            let (class, none) = (windows::core::w!("STATIC"), WINDOW_STYLE(0));
            CreateWindowExW(
                Default::default(),
                class,
                None,
                none,
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        }
        .expect("a window");
        for text in ["soft ☁ words", "", "two\r\nlines"] {
            copy(owner, text).expect("copies");
            let Some(Copied::Text(back)) = copied(owner) else { panic!("a text") };
            assert_eq!(back, text);
        }
        let shot = shot(9);
        let clip = Clip { body: Body::Picture(Arc::new(shot)), kind: Kind::Plain, pinned: false };
        copy_again(owner, &clip).expect("copies");
        let Some(Copied::Picture(file)) = copied(owner) else { panic!("a picture") };
        let (w, h, data) = read_bytes(&file, 999).expect("a picture");
        assert_eq!((w, h, &data[..4]), (400, 100, &[9, 20, 30, 255][..]));
    }
}
