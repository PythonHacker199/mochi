//! Making lyrics that fit a song: from plain text, from taps, and moved in time.

use std::fmt::Write;

use crate::lrc::{Line, Lyrics};

/// When a player does not tell how long the song is, in seconds.
const USUAL_SONG: f64 = 210.0;
/// Nobody sings before this part of the song, and nobody after the other.
const SUNG: (f64, f64) = (0.06, 0.94);

/// `mm:ss.xx`, as in LRC files.
fn stamp(seconds: f64) -> String {
    let hundredths = (seconds.max(0.0) * 100.0).round() as u64;
    format!("{:02}:{:02}.{:02}", hundredths / 6000, hundredths / 100 % 60, hundredths % 100)
}

fn sung_lines(text: &str) -> impl Iterator<Item = &str> {
    // Lines like "[Chorus]" are notes for the reader.
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !(l.starts_with('[') && l.ends_with(']')))
}

/// Turns any text into LRC. Lyrics with times stay as they are. Plain ones are
/// spread over the song by the length of the lines, which is only a start.
/// `None` if there is nothing to sing.
pub fn to_lrc(text: &str, duration: f64) -> Option<String> {
    if !Lyrics::parse(text, duration).lines.is_empty() {
        return Some(text.to_owned());
    }
    let lines: Vec<&str> = sung_lines(text).collect();
    let weight = |line: &str| line.chars().count() as f64 + 12.0;
    let total: f64 = lines.iter().map(|line| weight(line)).sum();
    let duration = if duration > 1.0 { duration } else { USUAL_SONG };
    let (from, room) = (duration * SUNG.0, duration * (SUNG.1 - SUNG.0));
    let mut at = from;
    let mut lrc = String::from("[re:MOCHI, spread evenly]\n");
    for line in &lines {
        let _ = writeln!(lrc, "[{}]{line}", stamp(at));
        at += room * weight(line) / total;
    }
    (!lines.is_empty()).then_some(lrc)
}

impl Lyrics {
    /// The same lyrics, later by `by` seconds, or sooner if it is negative.
    pub fn shifted(&self, by: f64) -> Self {
        let mut lyrics = self.clone();
        for line in &mut lyrics.lines {
            line.start += by;
            line.end += by;
            for word in &mut line.words {
                word.start += by;
                word.end += by;
            }
        }
        lyrics
    }

    /// Writes them down with the times of all words.
    pub fn write(&self) -> String {
        let mut lrc = String::new();
        for (index, line) in self.lines.iter().enumerate() {
            let _ = write!(lrc, "[{}]", stamp(line.start));
            if line.words.iter().any(|word| word.text.contains('<')) {
                // Such a line never had times for its words: "<" would start one.
                let _ = writeln!(lrc, "{}", line.text());
            } else {
                for word in &line.words {
                    let _ = write!(lrc, "<{}>{}", stamp(word.start), word.text);
                }
                let end = line.words.last().map_or(line.end, |word| word.end);
                let _ = writeln!(lrc, "<{}>", stamp(end));
            }
            // An empty line ends the one before, if a break follows.
            if self.lines.get(index + 1).is_none_or(|next| next.start > line.end + 0.05) {
                let _ = writeln!(lrc, "[{}]", stamp(line.end));
            }
        }
        lrc
    }
}

/// Lines that get their times from a person who taps along with the song.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tapping {
    pub lines: Vec<String>,
    times: Vec<f64>,
}

impl Tapping {
    pub fn new(lyrics: &Lyrics) -> Self {
        Self { lines: lyrics.lines.iter().map(Line::text).collect(), times: Vec::new() }
    }

    /// The line that starts with the next tap.
    pub fn next(&self) -> Option<&str> {
        self.lines.get(self.times.len()).map(String::as_str)
    }

    pub fn done(&self) -> usize {
        self.times.len()
    }

    /// The next line starts now. A tap before the last one means that the person
    /// went back in the song, so later taps are forgotten.
    pub fn tap(&mut self, now: f64) {
        self.times.retain(|time| *time < now - 0.05);
        if self.times.len() < self.lines.len() {
            self.times.push(now.max(0.0));
        }
    }

    pub fn back(&mut self) {
        self.times.pop();
    }

    /// The lyrics once every line has its time.
    pub fn finish(&self) -> Option<String> {
        if self.lines.is_empty() || self.times.len() < self.lines.len() {
            return None;
        }
        let mut lrc = String::from("[re:MOCHI, tapped along]\n");
        for (time, line) in self.times.iter().zip(&self.lines) {
            let _ = writeln!(lrc, "[{}]{line}", stamp(*time));
        }
        Some(lrc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIMED: &str = "[00:05.00]Soft <3\n[00:09.00]and slow\n[00:12.00]\n[00:30.00]again";

    #[test]
    fn timed_lyrics_stay_and_plain_ones_fill_the_song_in_order() {
        assert_eq!(to_lrc(TIMED, 60.0).as_deref(), Some(TIMED));
        for duration in [0.0, f64::NAN, 3.0, 240.0] {
            let lrc = to_lrc("[Verse 1]\nOne line\n\nand a much longer second line\nend", duration);
            let lyrics = Lyrics::parse(&lrc.expect("has lines"), duration.max(1.0));
            let texts: Vec<_> = lyrics.lines.iter().map(Line::text).collect();
            assert_eq!(texts, ["One line", "and a much longer second line", "end"], "{duration}");
            let length = if duration > 1.0 { duration } else { USUAL_SONG };
            assert!(lyrics.lines.iter().all(|l| l.start >= 0.0 && l.start < length));
        }
        assert_eq!((to_lrc("", 9.0), to_lrc("[Chorus]\n \n", 9.0)), (None, None));
    }

    #[test]
    fn moving_and_writing_keep_every_word() {
        let lyrics = Lyrics::parse(TIMED, 60.0);
        let later = lyrics.shifted(1.5);
        assert_eq!((later.lines[0].start, later.lines[0].words[0].start), (6.5, 6.5));
        let back = later.shifted(-1.5);
        let words = |l: &Lyrics| l.lines.iter().flat_map(|l| l.words.clone()).collect::<Vec<_>>();
        for (a, b) in words(&back).iter().zip(&words(&lyrics)) {
            assert!(a.text == b.text && (a.start - b.start).abs() < 1e-9 && (a.end - b.end).abs() < 1e-9);
        }
        let again = Lyrics::parse(&lyrics.write(), 60.0);
        assert_eq!(again.lines.len(), lyrics.lines.len());
        for (a, b) in again.lines.iter().zip(&lyrics.lines) {
            assert_eq!(a.text(), b.text());
            assert!((a.start - b.start).abs() < 0.011 && (a.end - b.end).abs() < 0.011, "{a:?} {b:?}");
            for (a, b) in a.words.iter().zip(&b.words) {
                assert!((a.start - b.start).abs() < 0.011, "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn taps_time_each_line_and_going_back_forgets_what_came_later() {
        let mut taps = Tapping::new(&Lyrics::parse(TIMED, 60.0));
        assert_eq!(taps.next(), Some("Soft <3"));
        taps.tap(2.0);
        taps.tap(4.0);
        taps.tap(3.0);
        assert_eq!((taps.done(), taps.finish()), (2, None));
        taps.back();
        taps.tap(4.5);
        taps.tap(7.25);
        taps.tap(9.0);
        assert_eq!((taps.done(), taps.next()), (3, None));
        let lyrics = Lyrics::parse(&taps.finish().expect("complete"), 20.0);
        assert_eq!(lyrics.lines.iter().map(|l| l.start).collect::<Vec<_>>(), [2.0, 4.5, 7.25]);
        assert_eq!(Tapping::default().finish(), None);
    }
}
