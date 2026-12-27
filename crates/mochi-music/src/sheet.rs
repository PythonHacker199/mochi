//! Lyrics on the desk: rows that can be changed, given times, and written down.
//!
//! A row without a known time keeps no time. Nothing is filled in.

use std::fmt::Write;

use crate::lrc::{Lyrics, Row, Sync, bare, clock, rows};

/// So many steps can be taken back.
const STEPS: usize = 200;
/// The latest time that can be written, in seconds.
const LATEST: f64 = 999.0 * 60.0;

/// `mm:ss.xx`, as in LRC files.
pub fn stamp(seconds: f64) -> String {
    let hundredths = (seconds.clamp(0.0, LATEST) * 100.0).round() as u64;
    format!("{:02}:{:02}.{:02}", hundredths / 6000, hundredths / 100 % 60, hundredths % 100)
}

/// Reads what a person typed: `1:02.5`, or only seconds as `62.5`.
pub fn read_stamp(text: &str) -> Option<f64> {
    let text = text.trim().replace(',', ".");
    let seconds = || text.parse::<f64>().ok().filter(|seconds| (0.0..=LATEST).contains(seconds));
    clock(&text).or_else(seconds)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    /// Seconds. `None` if nobody knows.
    pub time: Option<f64>,
    /// What people read.
    pub text: String,
    /// The words with their times, counted from the start of the row, if the file had
    /// them. They go when somebody changes the text.
    words: Option<Vec<(f64, String)>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Page {
    rows: Vec<Entry>,
    /// The row that gets the next time.
    at: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    page: Page,
    tags: Vec<(String, String)>,
    past: Vec<Page>,
    future: Vec<Page>,
    /// The rows as they were saved last.
    saved: Vec<Entry>,
}

impl Sheet {
    /// From LRC or plain text.
    pub fn read(source: &str) -> Self {
        let lyrics = Lyrics::parse(source, 0.0);
        let offset = lyrics.offset();
        let mut sheet = Self::default();
        let mut list = Vec::new();
        let mut last = 0.0;
        for row in rows(source) {
            let (times, text) = match row {
                Row::Tag(name, value) => {
                    // The offset is worked into the times, and "re" says who wrote the file.
                    if !["offset", "re"].contains(&name.to_lowercase().as_str()) {
                        sheet.tags.push((name.to_owned(), value.trim().to_owned()));
                    }
                    continue;
                }
                Row::Text(times, text) => (times, text),
            };
            let text = bare(text);
            if times.is_empty() || lyrics.sync == Sync::None {
                // It stays behind the row that it followed.
                if !text.is_empty() {
                    list.push((last, Entry { text, ..Entry::default() }));
                }
                continue;
            }
            for time in times {
                let time = (time - offset).max(0.0);
                let line = lyrics.lines.iter().find(|l| l.timed && l.start == time && l.text() == text);
                let words = line.map(|line| {
                    let mut words: Vec<_> =
                        line.words.iter().map(|w| (w.start - time, w.text.clone())).collect();
                    words.extend(line.words.last().map(|w| (w.end - time, String::new())));
                    words
                });
                last = time;
                list.push((time, Entry { time: Some(time), text: text.clone(), words }));
            }
        }
        // The rows of a chorus have several times and go where they are sung.
        list.sort_by(|a, b| a.0.total_cmp(&b.0));
        sheet.page.rows = list.into_iter().map(|(_, entry)| entry).collect();
        sheet.page.at = sheet.page.rows.iter().position(|row| row.time.is_none()).unwrap_or(0);
        sheet.keep();
        sheet
    }

    pub fn rows(&self) -> &[Entry] {
        &self.page.rows
    }

    /// The row that is worked on.
    pub fn at(&self) -> usize {
        self.page.at.min(self.page.rows.len().saturating_sub(1))
    }

    pub fn choose(&mut self, index: usize) {
        self.page.at = index.min(self.page.rows.len().saturating_sub(1));
    }

    /// Rows with words that still need a time.
    pub fn missing(&self) -> usize {
        self.page.rows.iter().filter(|row| row.time.is_none() && !row.text.is_empty()).count()
    }

    /// Whether a row starts before one above it, which must be a mistake.
    pub fn is_early(&self, index: usize) -> bool {
        let time = self.page.rows.get(index).and_then(|row| row.time);
        let before = self.page.rows.iter().take(index).filter_map(|row| row.time).fold(0.0, f64::max);
        time.is_some_and(|time| time < before)
    }

    pub fn is_changed(&self) -> bool {
        self.page.rows != self.saved
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    fn step(&mut self, change: impl FnOnce(&mut Page)) {
        let before = self.page.clone();
        change(&mut self.page);
        if self.page.rows != before.rows {
            if self.past.len() >= STEPS {
                self.past.remove(0);
            }
            self.past.push(before);
            self.future.clear();
        }
    }

    pub fn undo(&mut self) {
        if let Some(page) = self.past.pop() {
            self.future.push(std::mem::replace(&mut self.page, page));
        }
    }

    pub fn redo(&mut self) {
        if let Some(page) = self.future.pop() {
            self.past.push(std::mem::replace(&mut self.page, page));
        }
    }

    /// The chosen row starts now, and the next one waits for its turn.
    pub fn tap(&mut self, now: f64) {
        let at = self.at();
        self.step(|page| {
            if let Some(row) = page.rows.get_mut(at) {
                row.time = Some(now.clamp(0.0, LATEST));
                page.at = (at + 1).min(page.rows.len() - 1);
            }
        });
    }

    pub fn set_time(&mut self, index: usize, time: Option<f64>) {
        let time = time.filter(|time| time.is_finite()).map(|time| time.clamp(0.0, LATEST));
        self.step(|page| {
            if let Some(row) = page.rows.get_mut(index) {
                row.time = time;
            }
        });
    }

    /// One row a little later, or sooner. Rows without a time stay without.
    pub fn nudge(&mut self, index: usize, by: f64) {
        if let Some(time) = self.page.rows.get(index).and_then(|row| row.time) {
            self.set_time(index, Some(time + by));
        }
    }

    /// All rows later, or sooner.
    pub fn shift(&mut self, by: f64) {
        self.step(|page| {
            for time in page.rows.iter_mut().filter_map(|row| row.time.as_mut()) {
                *time = (*time + by).clamp(0.0, LATEST);
            }
        });
    }

    /// Several rows of text become several rows.
    pub fn set_text(&mut self, index: usize, text: &str) {
        self.step(|page| write_text(page, index, text));
    }

    /// New rows behind `index`. On an empty page they are the first.
    pub fn insert(&mut self, index: usize, text: &str) {
        self.step(|page| {
            let place = if page.rows.is_empty() { 0 } else { (index + 1).min(page.rows.len()) };
            page.rows.insert(place, Entry::default());
            page.at = place;
            write_text(page, place, text);
        });
    }

    pub fn remove(&mut self, index: usize) {
        self.step(|page| {
            if index < page.rows.len() {
                page.rows.remove(index);
                page.at = page.at.min(page.rows.len().saturating_sub(1));
            }
        });
    }

    /// Changes places with the row above or below. The times stay in their order.
    pub fn move_row(&mut self, index: usize, down: bool) {
        let other = if down { index + 1 } else { index.wrapping_sub(1) };
        self.step(|page| {
            if index < page.rows.len() && other < page.rows.len() {
                page.rows.swap(index, other);
                let time = page.rows[index].time;
                page.rows[index].time = page.rows[other].time;
                page.rows[other].time = time;
                page.at = other;
            }
        });
    }

    /// Writes LRC. Rows without a time are written without one.
    pub fn write(&self) -> String {
        let mut lrc = String::new();
        for (name, value) in &self.tags {
            let _ = writeln!(lrc, "[{name}:{value}]");
        }
        lrc.push_str("[re:MOCHI]\n");
        for row in &self.page.rows {
            if let Some(time) = row.time {
                let _ = write!(lrc, "[{}]", stamp(time));
            }
            match (&row.words, row.time) {
                (Some(words), Some(time)) => {
                    for (after, word) in words {
                        let _ = write!(lrc, "<{}>{word}", stamp(time + after));
                    }
                }
                _ => lrc.push_str(&row.text),
            }
            lrc.push('\n');
        }
        lrc
    }

    /// The page as it is now is where work begins: nothing before it can be taken back.
    pub fn begin(&mut self) {
        (self.past, self.future) = (Vec::new(), Vec::new());
        self.keep();
    }

    /// The same page, but nothing of it has been saved yet.
    pub fn unsaved(mut self) -> Self {
        self.saved = Vec::new();
        self
    }

    /// What is on the page is in the file now.
    pub fn keep(&mut self) {
        self.saved.clone_from(&self.page.rows);
    }
}

fn write_text(page: &mut Page, index: usize, text: &str) {
    let mut texts = text.lines().map(|row| row.split_whitespace().collect::<Vec<_>>().join(" "));
    let first = texts.next().unwrap_or_default();
    let more: Vec<_> = texts.filter(|row| !row.is_empty()).collect();
    let Some(row) = page.rows.get_mut(index) else { return };
    if row.text != first {
        (row.text, row.words) = (first, None);
    }
    let more = more.into_iter().map(|text| Entry { text, ..Entry::default() });
    page.rows.splice(index + 1..index + 1, more);
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIMED: &str = "[ar:Somebody]\n[00:05.00]Soft <3\n[00:09.00]and slow\n[00:12.00]\n[00:30.00]again";

    fn seen(sheet: &Sheet) -> Vec<(Option<f64>, &str)> {
        sheet.rows().iter().map(|row| (row.time, row.text.as_str())).collect()
    }

    #[test]
    fn reading_and_writing_keep_everything() {
        let sheet = Sheet::read(TIMED);
        let wanted =
            [(Some(5.0), "Soft <3"), (Some(9.0), "and slow"), (Some(12.0), ""), (Some(30.0), "again")];
        assert_eq!(seen(&sheet), wanted);
        let text = sheet.write();
        assert!(text.contains("[ar:Somebody]") && !sheet.is_changed());
        assert_eq!(Lyrics::parse(&text, 60.0).lines, Lyrics::parse(TIMED, 60.0).lines);
        // Rows of a chorus go where they are sung; an offset is worked in once.
        let sheet = Sheet::read("[offset:1000]\n[00:03][00:09]Chorus\n[00:06]Verse\nno time");
        let wanted = [(Some(2.0), "Chorus"), (Some(5.0), "Verse"), (None, "no time"), (Some(8.0), "Chorus")];
        assert_eq!(seen(&sheet), wanted);
        assert_eq!(Lyrics::parse(&sheet.write(), 20.0).lines[0].start, 2.0);
    }

    #[test]
    fn word_times_move_with_their_row_and_go_with_new_words() {
        let source = "[00:01.00]<00:01.00>Soft <00:01.80>little <00:03.00>cloud<00:04.00>\n[00:09]x";
        let mut sheet = Sheet::read(source);
        sheet.shift(2.0);
        let line = Lyrics::parse(&sheet.write(), 20.0).lines.remove(0);
        let starts: Vec<_> = line.words.iter().map(|word| word.start).collect();
        assert!(line.timed && starts == [3.0, 3.8, 5.0] && line.words[2].end == 6.0, "{line:?}");
        sheet.set_text(0, "Soft small cloud");
        assert!(!Lyrics::parse(&sheet.write(), 20.0).lines[0].timed);
    }

    #[test]
    fn plain_text_gets_times_only_from_a_person() {
        let mut sheet = Sheet::read("One\n\nTwo\nThree");
        assert_eq!((sheet.missing(), Lyrics::parse(&sheet.write(), 9.0).sync), (3, Sync::None));
        sheet.tap(4.0);
        sheet.tap(6.5);
        assert_eq!((sheet.at(), sheet.missing()), (2, 1));
        // Half of it done is half of it known.
        let lyrics = Lyrics::parse(&sheet.write(), 9.0);
        assert_eq!((lyrics.sync, lyrics.lines.len()), (Sync::Lines, 2));
        assert_eq!(Sheet::read(&sheet.write()).rows(), sheet.rows());
        // Tapping one again, and changing it afterwards.
        sheet.choose(1);
        sheet.tap(6.0);
        sheet.nudge(1, 0.25);
        sheet.tap(8.0);
        assert_eq!(seen(&sheet), [(Some(4.0), "One"), (Some(6.25), "Two"), (Some(8.0), "Three")]);
    }

    #[test]
    fn every_change_can_be_taken_back_and_made_again() {
        let mut sheet = Sheet::read(TIMED);
        let start = sheet.rows().to_vec();
        sheet.insert(1, "new row\nand one more");
        sheet.remove(0);
        sheet.move_row(0, true);
        sheet.set_time(0, None);
        sheet.shift(-3.0);
        let end = sheet.rows().to_vec();
        assert_eq!(sheet.past.len(), 5);
        (0..5).for_each(|_| sheet.undo());
        assert!(sheet.rows() == start && !sheet.can_undo() && !sheet.is_changed());
        (0..5).for_each(|_| sheet.redo());
        assert!(sheet.rows() == end && !sheet.can_redo() && sheet.is_changed());
        sheet.keep();
        assert!(!sheet.is_changed());
    }

    #[test]
    fn moving_a_row_keeps_the_times_in_order_and_mistakes_are_seen() {
        let mut sheet = Sheet::read("[00:01]a\n[00:02]b\n[00:03]c");
        sheet.move_row(0, true);
        assert_eq!(seen(&sheet), [(Some(1.0), "b"), (Some(2.0), "a"), (Some(3.0), "c")]);
        sheet.set_time(2, Some(1.5));
        assert!(sheet.is_early(2) && !sheet.is_early(1));
    }

    #[test]
    fn nothing_happens_on_an_empty_page_or_beyond_it() {
        let mut sheet = Sheet::default();
        sheet.tap(1.0);
        sheet.remove(0);
        sheet.move_row(0, false);
        sheet.nudge(7, 1.0);
        sheet.set_text(3, "x");
        assert!(sheet.rows().is_empty() && !sheet.can_undo());
        sheet.insert(0, "first");
        sheet.set_time(0, Some(f64::NAN));
        sheet.set_time(0, Some(-4.0));
        assert_eq!(seen(&sheet), [(Some(0.0), "first")]);
        assert_eq!((stamp(61.999), stamp(-1.0)), ("01:02.00".to_owned(), "00:00.00".to_owned()));
        assert_eq!(
            ["1:02.5", " 62,5 ", "-3", "soon", ""].map(read_stamp),
            [Some(62.5), Some(62.5), None, None, None]
        );
    }
}
