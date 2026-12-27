//! The lyrics of one song while somebody works on them.
//!
//! What came from the library or from a file stays as it was, beside the new version.

use std::path::{Path, PathBuf};

use mochi_music::{Sheet, Track};

/// So many rows are on the page at once.
pub const ROWS: usize = 10;

pub struct Desk {
    /// The song they belong to. Another one may play meanwhile.
    pub track: Track,
    pub sheet: Sheet,
    file: PathBuf,
    /// The text that the desk was opened with.
    opened: String,
    /// The first row on the page.
    pub first: usize,
    /// What happened last, in words for the person.
    pub note: String,
}

/// Beside the lyrics lies the version before.
fn earlier(file: &Path) -> PathBuf {
    file.with_extension("lrc.before")
}

impl Desk {
    /// `later` is how the person corrected this song so far, in seconds. It is worked into
    /// the times, so that they are what is seen and heard.
    pub fn open(file: PathBuf, track: Track, source: &str, later: f64) -> Self {
        let mut sheet = Sheet::read(source);
        if later != 0.0 {
            sheet.shift(later);
        }
        sheet.begin();
        let mut desk = Self { track, file, opened: sheet.write(), sheet, first: 0, note: String::new() };
        desk.follow();
        desk
    }

    pub fn is_for(&self, track: &Track) -> bool {
        (&self.track.title, &self.track.artist) == (&track.title, &track.artist)
    }

    /// Other lyrics for the same song. They are not saved yet.
    pub fn replace(&mut self, source: &str) -> bool {
        let sheet = Sheet::read(source);
        if sheet.rows().is_empty() {
            return false;
        }
        (self.sheet, self.first) = (sheet.unsaved(), 0);
        self.follow();
        true
    }

    /// As it was when the desk was opened.
    pub fn discard(&mut self) {
        let source = self.opened.clone();
        self.sheet = Sheet::read(&source);
        self.follow();
    }

    pub fn save(&mut self) -> std::io::Result<()> {
        if let Some(folder) = self.file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        if self.file.exists() {
            std::fs::copy(&self.file, earlier(&self.file))?;
        } else {
            // What the library had is the version before the first own one.
            std::fs::write(earlier(&self.file), &self.opened)?;
        }
        std::fs::write(&self.file, self.sheet.write())?;
        self.sheet.keep();
        Ok(())
    }

    pub fn has_earlier(&self) -> bool {
        earlier(&self.file).exists()
    }

    /// Puts the version before on the desk. It has to be saved to count.
    pub fn restore(&mut self) -> std::io::Result<bool> {
        let text = std::fs::read(earlier(&self.file))?;
        Ok(self.replace(&String::from_utf8_lossy(&text)))
    }

    /// Turns the page so that the chosen row can be seen, with some rows after it.
    pub fn follow(&mut self) {
        let at = self.sheet.at();
        if at < self.first + 1 || at + 4 > self.first + ROWS {
            self.first = at.saturating_sub(3);
        }
        self.scroll(0);
    }

    pub fn scroll(&mut self, by: isize) {
        let last = self.sheet.rows().len().saturating_sub(ROWS);
        self.first = self.first.saturating_add_signed(by).min(last);
    }
}

#[cfg(test)]
mod tests {
    use mochi_music::Lyrics;

    use super::*;

    fn song() -> Track {
        Track { title: "Rain".into(), artist: "Clouds".into(), ..Default::default() }
    }

    #[test]
    fn saving_keeps_the_version_before_and_it_can_come_back() {
        let folder = std::env::temp_dir().join(format!("mochi-desk-{}", std::process::id()));
        let file = folder.join("Clouds - Rain.lrc");
        let mut desk = Desk::open(file.clone(), song(), "[00:01.00]One\n[00:02.00]Two", 0.0);
        assert!(!desk.has_earlier() && !desk.sheet.is_changed());
        desk.sheet.nudge(0, 0.5);
        desk.save().expect("saves");
        let start = |path: &Path| {
            let text = std::fs::read_to_string(path).expect("is there");
            Lyrics::parse(&text, 9.0).lines[0].start
        };
        // The one from the library is still there.
        assert_eq!((start(&file), start(&earlier(&file))), (1.5, 1.0));
        desk.sheet.nudge(0, 0.25);
        desk.save().expect("saves");
        assert_eq!((start(&file), start(&earlier(&file))), (1.75, 1.5));
        assert!(desk.restore().expect("reads") && desk.sheet.is_changed());
        assert_eq!((desk.sheet.rows()[0].time, start(&file)), (Some(1.5), 1.75));
        desk.discard();
        assert_eq!(desk.sheet.rows()[0].time, Some(1.0));
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_correction_is_worked_in_once_and_is_no_change() {
        let desk = Desk::open("x.lrc".into(), song(), "[00:01.00]One\nno time", 0.4);
        assert_eq!(desk.sheet.rows()[0].time, Some(1.4));
        assert!(!desk.sheet.is_changed() && !desk.sheet.can_undo());
        assert!(desk.is_for(&song()) && !desk.is_for(&Track::default()));
    }

    #[test]
    fn other_words_are_a_change_and_empty_ones_are_refused() {
        let mut desk = Desk::open("x.lrc".into(), song(), "[00:01.00]One", 0.0);
        assert!(!desk.replace("") && desk.sheet.rows().len() == 1);
        assert!(desk.replace("New\nwords") && desk.sheet.is_changed());
        assert_eq!((desk.sheet.missing(), desk.sheet.at()), (2, 0));
    }

    #[test]
    fn the_page_follows_the_row_and_stays_on_the_paper() {
        let text: String = (0..40).map(|i| format!("row {i}\n")).collect();
        let mut desk = Desk::open("x.lrc".into(), song(), &text, 0.0);
        for at in [0, 5, 20, 39, 12, 0] {
            desk.sheet.choose(at);
            desk.follow();
            assert!((desk.first..desk.first + ROWS).contains(&at), "{at} {}", desk.first);
            assert!(desk.first + ROWS <= 40);
        }
        desk.scroll(-9);
        assert_eq!(desk.first, 0);
        desk.scroll(999);
        assert_eq!(desk.first, 40 - ROWS);
    }
}
