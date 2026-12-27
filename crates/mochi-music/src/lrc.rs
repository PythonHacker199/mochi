//! Timed lyrics in the LRC format: `[01:02.50]Words of the line`.
//!
//! Most files time whole lines only. Words are then spread over the line by
//! length, which looks right but is an estimate. Files in the enhanced format
//! (`<01:02.90>word`) carry real word times, and those are used as they are.

/// Longer than any line is sung. After an instrumental break the highlight must
/// not crawl through the last line.
const LONGEST_LINE: f64 = 8.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    /// Seconds from the start of the song.
    pub start: f64,
    pub end: f64,
    /// Includes the space that follows, so joining the words gives the line.
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub start: f64,
    /// When the next line starts, or the words end if a break follows.
    pub end: f64,
    pub words: Vec<Word>,
}

/// A line stays on screen this long after its last word, if nothing follows.
const LINGER: f64 = 2.5;
/// Shorter pauses between lines are not shown as a break.
const SHORTEST_BREAK: f64 = 3.0;

impl Line {
    /// When the line should be gone from the screen.
    pub fn leave(&self) -> f64 {
        self.words.last().map_or(self.end, |word| (word.end + LINGER).min(self.end))
    }

    pub fn text(&self) -> String {
        self.words.iter().map(|w| w.text.as_str()).collect::<String>().trim_end().to_owned()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lyrics {
    pub lines: Vec<Line>,
}

impl Lyrics {
    /// Reads LRC text. Lines that are not timed are ignored.
    pub fn parse(source: &str, duration: f64) -> Self {
        let mut offset = 0.0;
        let mut stamped: Vec<(f64, &str)> = Vec::new();
        for raw in source.lines() {
            let mut rest = raw.trim();
            let mut times = Vec::new();
            while let Some((tag, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
                match clock(tag) {
                    Some(time) => times.push(time),
                    None => match tag.split_once(':') {
                        // A positive offset means the lyrics should appear sooner.
                        Some(("offset", ms)) => {
                            let ms = ms.trim().parse::<f64>().ok().filter(|ms| ms.is_finite());
                            offset = ms.unwrap_or(0.0) / 1000.0;
                        }
                        _ if times.is_empty() => {}
                        // Not a tag: the line itself starts with a bracket.
                        _ => break,
                    },
                }
                rest = after.trim_start();
            }
            stamped.extend(times.into_iter().map(|time| (time, rest)));
        }
        stamped.sort_by(|a, b| a.0.total_cmp(&b.0));

        let mut lines = Vec::with_capacity(stamped.len());
        for (index, (time, text)) in stamped.iter().enumerate() {
            // An empty line marks the start of a break; it only ends the one before.
            if text.trim().is_empty() {
                continue;
            }
            let next = stamped[index + 1..].iter().map(|(t, _)| *t).find(|t| t > time);
            let start = (time - offset).max(0.0);
            let end = next.unwrap_or(duration.max(time + 4.0)).max(time + 0.2) - offset;
            let end = end.max(start + 0.2);
            lines.push(Line { start, end, words: words(text, start, end, offset) });
        }
        Self { lines }
    }

    /// The line being sung at `time`. `None` before the first line.
    pub fn line_at(&self, time: f64) -> Option<usize> {
        self.lines.partition_point(|line| line.start <= time).checked_sub(1)
    }

    /// How much of an instrumental break has passed, 0 to 1. `None` outside breaks.
    pub fn break_at(&self, time: f64) -> Option<f32> {
        let current = self.line_at(time);
        let from = current.map_or(0.0, |index| self.lines[index].leave());
        let to = self.lines.get(current.map_or(0, |index| index + 1))?.start;
        (time >= from && to - from >= SHORTEST_BREAK)
            .then(|| ((time - from) / (to - from)).clamp(0.0, 1.0) as f32)
    }
}

/// `mm:ss`, `mm:ss.xx` or `mm:ss:xx` in seconds.
fn clock(text: &str) -> Option<f64> {
    let (minutes, seconds) = text.trim().split_once(':')?;
    let seconds = seconds.replace(':', ".");
    if !seconds.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let total = f64::from(minutes.parse::<u16>().ok()?) * 60.0 + seconds.parse::<f64>().ok()?;
    total.is_finite().then_some(total)
}

fn words(text: &str, start: f64, end: f64, offset: f64) -> Vec<Word> {
    timed_words(text, start, end, offset).unwrap_or_else(|| spread_words(text, start, end))
}

/// Words with their own `<mm:ss.xx>` times, if the line has them.
fn timed_words(text: &str, start: f64, end: f64, offset: f64) -> Option<Vec<Word>> {
    let mut words: Vec<Word> = Vec::new();
    let mut pieces = text.split('<');
    let lead = pieces.next()?.trim_start();
    if !lead.is_empty() {
        words.push(Word { start, end, text: lead.to_owned() });
    }
    let mut closed = end;
    for piece in pieces {
        let (tag, word) = piece.split_once('>')?;
        let time = (clock(tag)? - offset).clamp(start, end);
        if let Some(last) = words.last_mut() {
            last.end = time.max(last.start);
        }
        if word.trim().is_empty() {
            // A last stamp without a word says when the line stops.
            closed = time;
        } else {
            words.push(Word { start: time, end, text: word.to_owned() });
        }
    }
    let last = words.last_mut()?;
    last.end = closed.max(last.start);
    (words.len() > 1 || text.contains('<')).then_some(words)
}

/// Spreads words over the line by length.
fn spread_words(text: &str, start: f64, end: f64) -> Vec<Word> {
    let words: Vec<&str> = text.split_whitespace().collect();
    // One extra unit per word, for the gap and so that "I" is not instant.
    let weight = |word: &str| word.chars().count() as f64 + 1.5;
    let total: f64 = words.iter().map(|w| weight(w)).sum();
    // Singers leave a breath at the end, and a short line before a break is
    // not stretched over the whole break.
    let sung = ((end - start) * 0.9).min(total * 0.16 + 0.8).min(LONGEST_LINE);
    let mut at = start;
    let count = words.len();
    words
        .into_iter()
        .enumerate()
        .map(|(index, word)| {
            let from = at;
            at += sung * weight(word) / total;
            let gap = if index + 1 < count { " " } else { "" };
            Word { start: from, end: at, text: format!("{word}{gap}") }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_lines_in_order_and_skips_what_is_not_timed() {
        let lyrics = Lyrics::parse("[ar:Someone]\n[00:10.50]Second\nnot timed\n[00:05]First one\n", 20.0);
        let lines: Vec<_> = lyrics.lines.iter().map(|l| (l.start, l.text())).collect();
        assert_eq!(lines, [(5.0, "First one".to_owned()), (10.5, "Second".to_owned())]);
        assert_eq!(lyrics.lines[0].end, 10.5);
    }

    #[test]
    fn repeated_stamps_repeat_the_line() {
        let lyrics = Lyrics::parse("[00:01.00][00:09.00]Chorus\n[00:05.00]Verse", 12.0);
        assert_eq!(lyrics.lines.iter().map(Line::text).collect::<Vec<_>>(), ["Chorus", "Verse", "Chorus"]);
    }

    #[test]
    fn empty_lines_end_the_one_before_and_are_not_shown() {
        let lyrics = Lyrics::parse("[00:01.00]Sing\n[00:04.00]\n[00:30.00]Again", 40.0);
        assert_eq!((lyrics.lines.len(), lyrics.lines[0].end), (2, 4.0));
    }

    #[test]
    fn words_cover_the_line_without_gaps_and_never_outlast_it() {
        for end in [1.2, 5.0, 90.0] {
            let source = format!("[00:01.00]a much longer line of words\n[00:{end:05.2}]next");
            let line = Lyrics::parse(&source, 100.0).lines.remove(0);
            assert_eq!(line.words[0].start, line.start);
            assert!(line.words.windows(2).all(|w| w[0].end == w[1].start && w[0].end > w[0].start));
            let last = line.words.last().expect("has words").end;
            assert!(last <= line.end && last - line.start <= LONGEST_LINE, "{last}");
        }
    }

    #[test]
    fn real_word_times_are_kept() {
        let line = Lyrics::parse("[00:01.00]<00:01.00>Soft <00:01.80>little <00:03.00>cloud<00:04.00>", 9.0)
            .lines
            .remove(0);
        let times: Vec<_> = line.words.iter().map(|w| (w.start, w.end)).collect();
        assert_eq!(times, [(1.0, 1.8), (1.8, 3.0), (3.0, 4.0)]);
        assert_eq!(line.text(), "Soft little cloud");
    }

    #[test]
    fn offset_moves_everything_earlier() {
        let lyrics = Lyrics::parse("[offset:500]\n[00:02.00]Hi\n[00:04.00]there", 9.0);
        assert_eq!((lyrics.lines[0].start, lyrics.lines[0].end), (1.5, 3.5));
    }

    #[test]
    fn finds_the_current_line() {
        let lyrics = Lyrics::parse("[00:02.00]a\n[00:04.00]b", 9.0);
        assert_eq!(
            [0.0, 2.0, 3.9, 4.0, 99.0].map(|t| lyrics.line_at(t)),
            [None, Some(0), Some(0), Some(1), Some(1)]
        );
    }

    #[test]
    fn breaks_are_found_and_short_pauses_are_not() {
        let lyrics = Lyrics::parse("[00:10.00]Sing\n[00:30.00]on\n[00:32.00]and on", 60.0);
        assert_eq!(lyrics.break_at(5.0), Some(0.5));
        assert_eq!(lyrics.break_at(10.5), None);
        assert!(lyrics.break_at(20.0).is_some_and(|b| b > 0.3 && b < 0.6));
        assert_eq!((lyrics.break_at(31.9), lyrics.break_at(59.0)), (None, None));
    }

    #[test]
    fn odd_input_does_not_break_it() {
        for source in [
            "",
            "[",
            "[]",
            "[00:]x",
            "[99999:00]x",
            "[00:nan]x",
            "[00:01]<x",
            "[00:01]a<b>c",
            "[aa:bb][00:01]ok",
        ] {
            let lyrics = Lyrics::parse(source, f64::NAN);
            assert!(lyrics.lines.iter().all(|l| l.start.is_finite() && l.end > l.start), "{source}");
        }
        let heart = Lyrics::parse("[00:01]I <3 you", 9.0).lines.remove(0);
        assert_eq!(heart.text(), "I <3 you");
    }
}
