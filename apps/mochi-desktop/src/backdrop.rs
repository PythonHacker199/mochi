//! What lies behind the widgets and the taskbar, softly blurred.
//!
//! A live blur would redraw all the time. But behind the widgets there is only the
//! wallpaper, so MOCHI reads it once, makes it very small, blurs that, and uses it
//! until the wallpaper changes. It takes about 0.2 MB and no work at all while
//! nothing changes.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use mochi_design::Color;
use mochi_design::prefs::Design;
use mochi_paint::{Canvas, Gpu, Picture, PngWriter, Rect, Resources, read_picture};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_THUMBNAILONLY};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result};

use crate::media::Bell;
use crate::scenes::{Painter, Scene};
use crate::wallpaper::Source;

/// The longer side of the slightly blurred picture, and of the strongly blurred one.
const LIGHT: u32 = 256;
const DEEP: u32 = 72;

/// Rows of opaque BGRA.
#[derive(Clone, Debug, PartialEq)]
struct Pixels {
    w: usize,
    h: usize,
    data: Vec<u8>,
}

/// The wallpaper twice, blurred a little and a lot. Both have the shape of the screen.
pub struct Soft {
    light: Pixels,
    deep: Pixels,
}

impl Pixels {
    /// Averages a picture into another size, cropped like a wallpaper that fills the screen.
    fn fit(&self, w: usize, h: usize) -> Self {
        let scale = (self.w as f32 / w as f32).min(self.h as f32 / h as f32);
        let left = (self.w as f32 - w as f32 * scale) / 2.0;
        let top = (self.h as f32 - h as f32 * scale) / 2.0;
        let span = |from: f32, at: usize, most: usize| {
            let first = (from + at as f32 * scale) as usize;
            let last = (from + (at + 1) as f32 * scale).ceil() as usize;
            let first = first.min(most - 1);
            first..last.clamp(first + 1, most)
        };
        let mut data = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                let (mut sum, mut count) = ([0u32; 3], 0);
                for row in span(top, y, self.h) {
                    for column in span(left, x, self.w) {
                        let at = (row * self.w + column) * 4;
                        for (total, value) in sum.iter_mut().zip(&self.data[at..at + 3]) {
                            *total += u32::from(*value);
                        }
                        count += 1;
                    }
                }
                data.extend(sum.map(|total| (total / count.max(1)) as u8));
                data.push(255);
            }
        }
        Self { w, h, data }
    }

    /// Three passes of a simple average look like a real blur.
    fn blur(mut self, reach: usize) -> Self {
        for _ in 0..3 {
            self.smear(self.w, self.h, 4, self.w * 4, reach);
            self.smear(self.h, self.w, self.w * 4, 4, reach);
        }
        self
    }

    /// Averages along lines of `length` pixels that are `step` bytes apart.
    fn smear(&mut self, length: usize, lines: usize, step: usize, next: usize, reach: usize) {
        let mut line = vec![0u32; length];
        for start in 0..lines {
            for channel in 0..3 {
                let place = |i: usize| start * next + i * step + channel;
                for (i, value) in line.iter_mut().enumerate() {
                    *value = u32::from(self.data[place(i)]);
                }
                // Outside the picture its edge goes on.
                let at = |i: isize| line[i.clamp(0, length as isize - 1) as usize];
                let reach = reach as isize;
                let mut sum: u32 = (-reach..=reach).map(at).sum();
                for i in 0..length {
                    self.data[place(i)] = (sum / (reach as u32 * 2 + 1)) as u8;
                    sum = sum + at(i as isize + reach + 1) - at(i as isize - reach);
                }
            }
        }
    }

    /// The darkest and the lightest colour in a part, given from 0 to 1.
    fn range(&self, part: Rect) -> (Color, Color) {
        let cells = |from: f32, to: f32, most: usize| {
            let first = ((from * most as f32) as usize).min(most - 1);
            first..((to * most as f32).ceil() as usize).clamp(first + 1, most)
        };
        let (mut dark, mut light) = ((f32::MAX, Color::BLACK), (f32::MIN, Color::WHITE));
        for y in cells(part.y, part.bottom(), self.h) {
            for x in cells(part.x, part.right(), self.w) {
                let at = (y * self.w + x) * 4;
                let color = Color::rgb(self.data[at + 2], self.data[at + 1], self.data[at]);
                let l = color.luminance();
                if l < dark.0 {
                    dark = (l, color);
                }
                if l > light.0 {
                    light = (l, color);
                }
            }
        }
        (dark.1, light.1)
    }
}

impl Soft {
    fn new(raw: (u32, u32, Vec<u8>), screen: (i32, i32)) -> Self {
        let raw = Pixels { w: raw.0 as usize, h: raw.1 as usize, data: raw.2 };
        let (w, h) = small(screen, LIGHT);
        let light = raw.fit(w as usize, h as usize).blur(2);
        let (w, h) = small(screen, DEEP);
        let deep = light.fit(w as usize, h as usize).blur(3);
        Self { light, deep }
    }
}

/// The shape of the screen with the longer side `longest`.
fn small((w, h): (i32, i32), longest: u32) -> (u32, u32) {
    let (w, h) = (w.max(1) as f32, h.max(1) as f32);
    let scale = longest as f32 / w.max(h);
    (((w * scale) as u32).max(1), ((h * scale) as u32).max(1))
}

/// How light and dark it is behind a panel.
#[derive(Clone, Copy)]
pub enum Ground<'a> {
    Soft(&'a Soft),
    /// The same everywhere, for samples.
    Between(Color, Color),
}

/// The blurred wallpaper on the graphics card, and where it lies on a canvas.
#[derive(Clone, Copy)]
pub struct Behind<'a> {
    pub light: &'a Picture,
    pub deep: &'a Picture,
    pub ground: Ground<'a>,
    /// The whole screen in the units of the canvas.
    pub whole: Rect,
}

impl Behind<'_> {
    /// The darkest and the lightest colour behind a panel.
    pub fn range(&self, rect: Rect, deep: bool) -> (Color, Color) {
        let soft = match self.ground {
            Ground::Soft(soft) => soft,
            Ground::Between(dark, light) => return (dark, light),
        };
        let part = Rect::new(
            (rect.x - self.whole.x) / self.whole.w,
            (rect.y - self.whole.y) / self.whole.h,
            rect.w / self.whole.w,
            rect.h / self.whole.h,
        );
        if deep { soft.deep.range(part) } else { soft.light.range(part) }
    }
}

/// What the wallpaper is made from. The same key means the same picture.
#[derive(Clone, PartialEq)]
pub enum Key {
    Scene(Scene, Box<Design>),
    /// The time tells apart files that Windows writes under the same name.
    File(PathBuf, Option<SystemTime>),
    Film(PathBuf),
    Plain(Color),
}

impl Key {
    pub fn of(source: Option<&Source>, design: &Design) -> Self {
        let file = |path: PathBuf| {
            let changed = std::fs::metadata(&path).and_then(|facts| facts.modified()).ok();
            Self::File(path, changed)
        };
        match source {
            Some(Source::Scene(scene)) => Self::Scene(*scene, Box::new(design.clone())),
            Some(Source::Picture(path)) => file(path.clone()),
            Some(Source::Video(path)) => Self::Film(path.clone()),
            None => match windows_wallpaper() {
                Some(path) => file(path),
                None => {
                    // SAFETY: plain query.
                    let color = unsafe { GetSysColor(COLOR_DESKTOP) };
                    let [r, g, b, _] = color.to_le_bytes();
                    Self::Plain(Color::rgb(r, g, b))
                }
            },
        }
    }

    fn read(&self, screen: (i32, i32)) -> Result<(u32, u32, Vec<u8>)> {
        match self {
            Self::Scene(scene, design) => paint(*scene, design, screen),
            Self::File(path, _) => read_picture(path, LIGHT * 2),
            Self::Film(path) => thumbnail(path),
            Self::Plain(color) => Ok((1, 1, vec![color.b, color.g, color.r, 255])),
        }
    }
}

fn windows_wallpaper() -> Option<PathBuf> {
    let mut text = [0u16; 520];
    // SAFETY: the buffer is valid for the length that is given.
    unsafe {
        let out = Some(text.as_mut_ptr().cast());
        let none = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
        SystemParametersInfoW(SPI_GETDESKWALLPAPER, text.len() as u32, out, none).ok()?;
    }
    let length = text.iter().position(|c| *c == 0)?;
    (length > 0).then(|| String::from_utf16_lossy(&text[..length]).into())
}

/// One moment of a moving scene. It keeps moving, but blurred it hardly changes.
fn paint(scene: Scene, design: &Design, screen: (i32, i32)) -> Result<(u32, u32, Vec<u8>)> {
    let res = Resources::new()?;
    let size = small(screen, LIGHT);
    let scale = size.0 as f32 / screen.0.max(1) as f32;
    PngWriter::new()?.pixels(&res, size, |target| {
        let canvas = Canvas::begin(target, &res, design)?;
        canvas.placed(0.0, 0.0, scale, || {
            let full = (screen.0 as f32, screen.1 as f32);
            Painter::default().draw(scene, &canvas, &res, design, full, 48.4, &[0.2; crate::sound::BANDS]);
        });
        canvas.finish()
    })
}

/// The picture that the Explorer shows for a film.
fn thumbnail(path: &Path) -> Result<(u32, u32, Vec<u8>)> {
    // SAFETY: the bitmap is freed here; the buffer has the size that Windows is told.
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let side = LIGHT as i32;
        let bitmap = item.GetImage(SIZE { cx: side, cy: side }, SIIGBF_THUMBNAILONLY)?;
        let mut facts = BITMAP::default();
        GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some((&raw mut facts).cast()));
        let (w, h) = (facts.bmWidth.clamp(1, 1024), facts.bmHeight.clamp(1, 1024));
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut data = vec![0u8; w as usize * h as usize * 4];
        let dc = GetDC(None);
        let lines =
            GetDIBits(dc, bitmap, 0, h as u32, Some(data.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        let _ = DeleteObject(bitmap.into());
        if lines == 0 { Err(windows::core::Error::from_thread()) } else { Ok((w as u32, h as u32, data)) }
    }
}

/// Both pictures, ready to be drawn.
pub struct Shown {
    soft: Arc<Soft>,
    light: Picture,
    deep: Picture,
}

impl Shown {
    fn new(soft: Arc<Soft>, picture: impl Fn(u32, u32, &[u8]) -> Option<Picture>) -> Option<Self> {
        let make = |p: &Pixels| picture(p.w as u32, p.h as u32, &p.data);
        let (light, deep) = (make(&soft.light)?, make(&soft.deep)?);
        Some(Self { soft, light, deep })
    }

    /// A scene behind sample widgets, on a screen in the units of the canvas.
    pub fn sample(canvas: &Canvas, scene: Scene, design: &Design, screen: (f32, f32)) -> Option<Self> {
        let screen = (screen.0 as i32, screen.1 as i32);
        let soft = Soft::new(paint(scene, design, screen).ok()?, screen);
        Self::new(Arc::new(soft), |w, h, data| canvas.make_picture(w, h, data))
    }

    /// `whole` is where the screen lies on the canvas that is drawn on.
    pub fn behind(&self, whole: Rect) -> Behind<'_> {
        Behind { light: &self.light, deep: &self.deep, ground: Ground::Soft(&self.soft), whole }
    }
}

pub struct Backdrop {
    key: Option<(Key, (i32, i32))>,
    made: Arc<Mutex<Option<Arc<Soft>>>>,
    /// Only the newest request may answer.
    turn: Arc<AtomicU32>,
    bell: Bell,
    shown: Option<Shown>,
}

impl Backdrop {
    pub fn new(bell: Bell) -> Self {
        Self { key: None, made: Arc::default(), turn: Arc::default(), bell, shown: None }
    }

    /// Reads the wallpaper if it is another one than before. The bell rings when it is ready.
    pub fn follow(&mut self, key: Key, screen: (i32, i32)) {
        let wanted = Some((key, screen));
        if self.key == wanted {
            return;
        }
        self.key = wanted;
        let Some((key, screen)) = self.key.clone() else { return };
        let turn = self.turn.fetch_add(1, Ordering::AcqRel) + 1;
        let (made, newest, bell) = (self.made.clone(), self.turn.clone(), self.bell);
        std::thread::spawn(move || {
            // SAFETY: first COM call on this thread.
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let soft = key.read(screen).ok().map(|raw| Arc::new(Soft::new(raw, screen)));
            if newest.load(Ordering::Acquire) == turn {
                *made.lock().unwrap_or_else(PoisonError::into_inner) = soft;
                bell.ring();
            }
        });
    }

    /// Nothing needs it, so it does not have to stay in memory.
    pub fn rest(&mut self) {
        self.turn.fetch_add(1, Ordering::AcqRel);
        *self.made.lock().unwrap_or_else(PoisonError::into_inner) = None;
        (self.key, self.shown) = (None, None);
    }

    /// The graphics device is gone, and the pictures on it.
    pub fn forget(&mut self) {
        self.shown = None;
    }

    /// Puts a new picture on the graphics card.
    pub fn refresh(&mut self, gpu: &Gpu) {
        let made = self.made.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let same = match (&made, &self.shown) {
            (Some(new), Some(old)) => Arc::ptr_eq(new, &old.soft),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.shown = made.and_then(|soft| {
                let target = gpu.target().ok()?;
                Shown::new(soft, |w, h, data| Picture::new(&target, w, h, data).ok())
            });
        }
    }

    /// `whole` is where the screen lies on the canvas that is drawn on.
    pub fn behind(&self, whole: Rect) -> Option<Behind<'_>> {
        self.shown.as_ref().map(|shown| shown.behind(whole))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn halves() -> Pixels {
        // Left half red, right half white.
        let data = (0..64 * 32)
            .flat_map(|i| if i % 64 < 32 { [0, 0, 200, 255] } else { [255, 255, 255, 255] })
            .collect();
        Pixels { w: 64, h: 32, data }
    }

    #[test]
    fn a_blur_keeps_plain_parts_and_softens_the_edge() {
        let soft = halves().fit(32, 16).blur(2);
        let row = &soft.data[8 * 32 * 4..9 * 32 * 4];
        assert_eq!(&row[..4], [0, 0, 200, 255]);
        assert!(row[31 * 4] >= 250);
        let greens: Vec<u8> = row.as_chunks::<4>().0.iter().map(|p| p[1]).collect();
        assert!(greens.windows(2).all(|pair| pair[0] <= pair[1]), "{greens:?}");
        assert!(greens[15] > 20 && greens[15] < 235);
    }

    #[test]
    fn the_picture_is_cropped_like_a_wallpaper() {
        // On a square screen only the middle is visible: half red, half white.
        let square = halves().fit(8, 8);
        assert_eq!((square.data[2], square.data[1]), (200, 0));
        assert_eq!(square.data[7 * 4 + 1], 255);
        assert_eq!(small((1920, 1200), 256), (256, 160));
        assert_eq!(small((1080, 1920), 256), (144, 256));
    }

    #[test]
    fn the_range_belongs_to_the_place() {
        let picture = halves();
        let (dark, light) = picture.range(Rect::new(0.0, 0.0, 0.4, 1.0));
        assert_eq!((dark, light), (Color::rgb(200, 0, 0), Color::rgb(200, 0, 0)));
        let (dark, light) = picture.range(Rect::new(0.3, 0.2, 0.5, 0.5));
        assert_eq!((dark, light), (Color::rgb(200, 0, 0), Color::WHITE));
        // A widget half outside the screen is no problem.
        picture.range(Rect::new(0.9, 0.9, 0.5, 0.5));
        picture.range(Rect::new(-0.5, -0.5, 0.2, 0.2));
    }

    #[test]
    fn every_scene_and_the_windows_wallpaper_give_a_picture() {
        let design = mochi_design::Preferences::default().resolve(true);
        for scene in Scene::ALL {
            let key = Key::of(Some(&Source::Scene(scene)), &design);
            let raw = key.read((1920, 1200)).expect("paints");
            assert_eq!((raw.0, raw.1), (256, 160));
            assert!(raw.2.as_chunks::<4>().0.iter().all(|p| p[3] == 255), "{scene:?} has holes");
        }
        let soft = Soft::new(Key::of(None, &design).read((1920, 1200)).expect("reads"), (1920, 1200));
        assert_eq!((soft.light.w, soft.deep.w), (256, 72));
    }
}
