//! Pictures from a folder the person chose, one after the other.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use mochi_paint::read_picture;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

use crate::apps::Pixels;
use crate::media::Bell;
use crate::wallpaper::PICTURES;

/// More than this many are not listed, so a huge folder does not slow anything down.
const MOST: usize = 5000;
/// The longest side, in pixels.
const SIZE: u32 = 900;

pub struct Photos {
    folder: String,
    files: Vec<PathBuf>,
    at: usize,
    shown: Arc<Mutex<Option<Arc<Pixels>>>>,
    bell: Bell,
}

impl Photos {
    pub fn new(bell: Bell) -> Self {
        Self { folder: String::new(), files: Vec::new(), at: 0, shown: Arc::default(), bell }
    }

    /// Looks into a folder and shows one of its pictures. Returns false if it is
    /// the same folder as before.
    pub fn open(&mut self, folder: &str) -> bool {
        if self.folder == folder {
            return false;
        }
        folder.clone_into(&mut self.folder);
        self.files = if folder.is_empty() { Vec::new() } else { list(Path::new(folder)) };
        // Another one each time MOCHI starts.
        let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        self.at = clock.map_or(0, |now| now.as_secs() as usize);
        *self.shown.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.next();
        true
    }

    /// Loads the next picture. Large ones take a moment, so this has its own thread.
    pub fn next(&mut self) {
        if self.files.is_empty() {
            return;
        }
        self.at = (self.at + 1) % self.files.len();
        // Skip over files that cannot be read.
        let mut order: Vec<PathBuf> = (0..self.files.len().min(8))
            .map(|i| self.files[(self.at + i) % self.files.len()].clone())
            .collect();
        let (shown, bell) = (self.shown.clone(), self.bell);
        std::thread::spawn(move || {
            // SAFETY: first COM call on this thread.
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let found = order.drain(..).find_map(|file| read_picture(&file, SIZE).ok());
            if let Some((width, height, data)) = found {
                let picture = Arc::new(Pixels { width, height, data });
                *shown.lock().unwrap_or_else(PoisonError::into_inner) = Some(picture);
                bell.ring();
            }
        });
    }

    pub fn current(&self) -> Option<Arc<Pixels>> {
        self.shown.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

fn list(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    let mut files: Vec<_> = entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|kind| PICTURES.contains(&kind.to_string_lossy().to_lowercase().as_str()))
        })
        .take(MOST)
        .collect();
    files.sort();
    files
}
