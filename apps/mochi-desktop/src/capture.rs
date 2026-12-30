//! A picture of the whole screen, only when the person asks for it.

use std::path::PathBuf;

use mochi_paint::to_png;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{FOLDERID_Screenshots, KF_FLAG_CREATE, SHGetKnownFolderPath};
use windows::core::Result;

use crate::facts::Now;

/// Rows of BGRA from top to bottom.
pub struct Shot {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Copies what is on this part of the screen now.
pub fn take(place: RECT) -> Option<Shot> {
    let (width, height) = (place.right - place.left, place.bottom - place.top);
    if width <= 0 || height <= 0 {
        return None;
    }
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    // SAFETY: GDI objects are released on every path; the buffer matches the size given.
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let before = SelectObject(memory, bitmap.into());
        let copied = BitBlt(memory, 0, 0, width, height, Some(screen), place.left, place.top, SRCCOPY);
        SelectObject(memory, before);
        let mut header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let out = Some(pixels.as_mut_ptr().cast());
        let rows = GetDIBits(memory, bitmap, 0, height as u32, out, &mut header, DIB_RGB_COLORS);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        if copied.is_err() || rows == 0 {
            return None;
        }
    }
    pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel[3] = 255);
    Some(Shot { width: width as u32, height: height as u32, pixels })
}

/// Where Windows keeps its own pictures of the screen.
fn folder() -> Result<PathBuf> {
    // SAFETY: the text belongs to us and is freed once.
    unsafe {
        let text = SHGetKnownFolderPath(&FOLDERID_Screenshots, KF_FLAG_CREATE, None)?;
        let path = PathBuf::from(String::from_utf16_lossy(text.as_wide()));
        CoTaskMemFree(Some(text.0.cast()));
        Ok(path)
    }
}

/// A name that sorts by time.
fn name(now: &Now) -> String {
    let Now { year, month, day, hour, minute, second, .. } = now;
    format!("MOCHI {year}-{month:02}-{day:02} {hour:02}{minute:02}{second:02}")
}

/// Writes it as a new file and never over another one.
pub fn save(shot: &Shot, now: &Now) -> std::result::Result<PathBuf, Box<dyn std::error::Error>> {
    use std::io::Write;
    let png = to_png(shot.width, shot.height, &shot.pixels)?;
    let folder = folder()?;
    for number in 1..100 {
        let more = if number == 1 { String::new() } else { format!(" ({number})") };
        let file = folder.join(format!("{}{more}.png", name(now)));
        match std::fs::File::create_new(&file) {
            Ok(mut open) => {
                open.write_all(&png)?;
                return Ok(file);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
    }
    Err("there are too many pictures with this name".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_sort_by_time_and_empty_places_give_nothing() {
        let now = Now { year: 2026, month: 3, day: 9, hour: 8, minute: 5, second: 2, ..Default::default() };
        assert_eq!(name(&now), "MOCHI 2026-03-09 080502");
        assert!(take(RECT::default()).is_none());
    }

    /// Only in memory: nothing is written or put on the clipboard.
    #[test]
    fn a_part_of_the_screen_becomes_a_picture() {
        let shot = take(RECT { left: 0, top: 0, right: 40, bottom: 30 });
        // A PC without a screen has nothing to copy.
        let Some(shot) = shot else { return };
        assert_eq!((shot.width, shot.height, shot.pixels.len()), (40, 30, 40 * 30 * 4));
        let png = to_png(shot.width, shot.height, &shot.pixels).expect("a file");
        assert_eq!(mochi_paint::read_bytes(&png, 99).expect("a picture").2, shot.pixels);
    }
}
