//! Things the notch keeps for a while: files that were dropped on it, and texts
//! that were copied.
//!
//! Both stay in memory only and are gone when MOCHI ends. Files are never moved,
//! copied or deleted: the notch just remembers where they are.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use mochi_design::icons::Icon;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::Win32::UI::Shell::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

use crate::wallpaper::{PICTURES, VIDEOS};

/// As many as the notch has room for.
pub const FILES: usize = 8;
pub const TEXTS: usize = 5;
/// Longer texts are not kept, so a copied book does not fill the memory.
const LONGEST: usize = 4000;

#[derive(Default)]
pub struct Pocket {
    pub files: Vec<PathBuf>,
    /// The newest first.
    pub texts: VecDeque<String>,
}

impl Pocket {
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

    pub fn add_text(&mut self, text: String) {
        if text.trim().is_empty() || text.chars().count() > LONGEST {
            return;
        }
        self.texts.retain(|old| *old != text);
        self.texts.push_front(text);
        self.texts.truncate(TEXTS);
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

/// The copied text, unless it is marked as private.
pub fn copied(owner: HWND) -> Option<String> {
    let _open = Open::new(owner)?;
    if is_private() {
        return None;
    }
    // SAFETY: the clipboard is open, so the memory stays valid. Its size bounds the text.
    unsafe {
        let memory = HGLOBAL(GetClipboardData(u32::from(CF_UNICODETEXT.0)).ok()?.0);
        let most = (GlobalSize(memory) / 2).min(LONGEST * 2 + 2);
        let start = GlobalLock(memory).cast::<u16>();
        if start.is_null() {
            return None;
        }
        let text = std::slice::from_raw_parts(start, most);
        let end = text.iter().position(|c| *c == 0);
        let text = end.map(|end| String::from_utf16_lossy(&text[..end]));
        let _ = GlobalUnlock(memory);
        text
    }
}

/// Puts a text on the clipboard.
pub fn copy(owner: HWND, text: &str) -> Result<()> {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let _open = Open::new(owner).ok_or_else(windows::core::Error::from_thread)?;
    // SAFETY: the memory has room for the text, and Windows owns it once it is set.
    unsafe {
        EmptyClipboard()?;
        let memory = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2)?;
        let start = GlobalLock(memory).cast::<u16>();
        if start.is_null() {
            return Err(windows::core::Error::from_thread());
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), start, wide.len());
        let _ = GlobalUnlock(memory);
        SetClipboardData(u32::from(CF_UNICODETEXT.0), Some(HANDLE(memory.0)))?;
    }
    Ok(())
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

    #[test]
    fn texts_are_kept_once_and_long_ones_not_at_all() {
        let mut pocket = Pocket::default();
        for text in ["one", "two", "one", "  ", &"x".repeat(LONGEST + 1)] {
            pocket.add_text(text.into());
        }
        assert_eq!(pocket.texts, ["one", "two"]);
        (0..9).for_each(|i| pocket.add_text(i.to_string()));
        assert_eq!(pocket.texts.len(), TEXTS);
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
            assert_eq!(copied(owner).as_deref(), Some(text));
        }
    }
}
