//! Timed lyrics in the LRC format: `[01:02.50]Words of the line`.
//!
//! Most files only say when a line starts. Then that is all MOCHI knows, and it does
//! not guess when each word is sung. Files with a time for each word, as
//! `<01:02.90>word` or `[01:02.90]word`, are used word by word.

/// A line without a known end leaves after this many seconds, if a break follows.
const LONGEST_LINE: f64 = 10.0;
/// A line whose words have times stays this long after the last one.
const LINGER: f64 = 2.5;
/// Shorter pauses between lines are not shown as a break.
const SHORTEST_BREAK: f64 = 3.0;
/// Older versions of MOCHI spread plain lyrics over the song and wrote this into the
/// file. Those times were invented, so they do not count.
const INVENTED: &str = "MOCHI, spread evenly";

/// What is known about the times.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sync {
    /// Nothing. The words can be read, and turned over by hand.
    #[default]
    None,
    /// When each line starts.
    Lines,
    /// When each word is sung, for most of the lines.
    Words,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    /// Seconds from the start of the song. In a line without word times, all words
    /// start and end with the start of the line.
    pub start: f64,
    pub end: f64,
    /// Includes the space that follows, so joining the words gives the line.
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub start: f64,
    /// When the next line starts, or this one is known to end.
    pub end: f64,
    pub words: Vec<Word>,
    /// Whether the words have times of their own that somebody measured.
    pub timed: bool,
}

impl Line {
    fn plain(text: &str, start: f64, end: f64) -> Self {
        let rows = text.split('\n').map(|row| row.split_whitespace().collect::<Vec<_>>());
        let rows: Vec<_> = rows.filter(|row| !row.is_empty()).collect();
        let mut words = Vec::new();
        for (number, row) in rows.iter().enumerate() {
            for (at, word) in row.iter().enumerate() {
                let gap = match (at + 1 < row.len(), number + 1 < rows.len()) {
                    (true, _) => " ",
                    (false, true) => "\n",
                    _ => "",
                };
                words.push(Word { start, end: start, text: format!("{word}{gap}") });
            }
        }
        Self { start, end, words, timed: false }
    }

    /// When the line should be gone from the screen.
    pub fn leave(&self) -> f64 {
        let last = self.words.last().filter(|_| self.timed).map(|word| word.end + LINGER);
        last.unwrap_or(self.start + LONGEST_LINE).min(self.end)
    }

    /// Two voices that start together are two rows.
    pub fn text(&self) -> String {
        self.words.iter().map(|w| w.text.as_str()).collect::<String>().trim_end().to_owned()
    }

    /// In one row, for places with little room.
    pub fn row(&self) -> String {
        self.text().replace('\n', " / ")
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lyrics {
    pub lines: Vec<Line>,
    pub sync: Sync,
    /// Names, album and so on, as they are in the file.
    pub tags: Vec<(String, String)>,
    /// The file as it was, so that it can be edited and never has to be guessed again.
    pub source: String,
    /// By how many seconds the recording they were written for is longer than this one
    /// (or shorter). 0 if that is not known.
    pub gap: f32,
}

/// One row of a file: its times, and its text with everything in it.
pub(crate) enum Row<'a> {
    Tag(&'a str, &'a str),
    /// Without any time if it has none.
    Text(Vec<f64>, &'a str),
}

pub(crate) fn rows(source: &str) -> impl Iterator<Item = Row<'_>> {
    source.trim_start_matches('\u{feff}').lines().map(|raw| {
        let mut rest = raw.trim();
        let mut times = Vec::new();
        while let Some((inside, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let alone = times.is_empty() && after.trim().is_empty();
            if let Some(time) = clock(inside) {
                times.push(time);
            } else if let Some((name, value)) = tag(inside).filter(|_| alone) {
                return Row::Tag(name, value);
            } else if !times.is_empty() || !looks_like_time(inside) {
                break;
            }
            // A broken time is no time, and no part of the words either.
            rest = after.trim_start();
        }
        Row::Text(times, rest)
    })
}

impl Lyrics {
    /// Reads LRC, or plain text. Never fails: what is not understood is left out.
    pub fn parse(source: &str, duration: f64) -> Self {
        let mut lyrics = Self { source: source.to_owned(), ..Self::default() };
        let mut stamped: Vec<(f64, &str)> = Vec::new();
        let mut all = Vec::new();
        for row in rows(source) {
            match row {
                Row::Tag(name, value) => lyrics.tags.push((name.to_lowercase(), value.trim().to_owned())),
                Row::Text(times, text) => {
                    all.push(text);
                    stamped.extend(times.into_iter().map(|time| (time, text)));
                }
            }
        }
        if stamped.is_empty() || lyrics.tag("re") == Some(INVENTED) {
            // Rows like "[Chorus]" are notes for the reader.
            let sung = |row: &&str| !row.is_empty() && !(row.starts_with('[') && row.ends_with(']'));
            lyrics.lines = all.into_iter().filter(sung).map(|row| Line::plain(row, 0.0, 0.0)).collect();
            return lyrics;
        }
        lyrics.sync = Sync::Lines;
        let offset = lyrics.offset();
        stamped.sort_by(|a, b| a.0.total_cmp(&b.0));

        let mut index = 0;
        while index < stamped.len() {
            let time = stamped[index].0;
            // Rows with the same time belong together: two voices, or a translation.
            let same = stamped[index..].iter().take_while(|(t, _)| *t == time).count();
            let mut texts: Vec<&str> = Vec::new();
            for (_, text) in &stamped[index..index + same] {
                if !text.trim().is_empty() && !texts.contains(text) {
                    texts.push(text);
                }
            }
            index += same;
            // A row without words marks the start of a break; it only ends the one before.
            if texts.is_empty() {
                continue;
            }
            let next = stamped.get(index).map(|(t, _)| *t);
            let end = next.unwrap_or(duration.max(time + LONGEST_LINE));
            let (start, end) = ((time - offset).max(0.0), end - offset);
            let end = end.max(start + 0.05);
            let line = if let [one] = texts[..] { timed(one, start, end, offset) } else { None };
            let line = line.unwrap_or_else(|| {
                let rows: Vec<_> = texts.iter().map(|text| bare(text)).collect();
                Line::plain(&rows.join("\n"), start, end)
            });
            if !line.words.is_empty() {
                lyrics.lines.push(line);
            }
        }
        if lyrics.lines.iter().filter(|line| line.timed).count() * 2 > lyrics.lines.len() {
            lyrics.sync = Sync::Words;
        }
        lyrics
    }

    pub fn tag(&self, name: &str) -> Option<&str> {
        self.tags.iter().find(|(known, _)| known == name).map(|(_, value)| value.as_str())
    }

    /// By how many seconds the file wants its own times to come sooner.
    pub(crate) fn offset(&self) -> f64 {
        let ms = self.tag("offset").and_then(|ms| ms.parse::<f64>().ok());
        ms.filter(|ms| ms.is_finite()).unwrap_or(0.0) / 1000.0
    }

    /// The line being sung at `time`. `None` before the first line, and if the
    /// times are not known.
    pub fn line_at(&self, time: f64) -> Option<usize> {
        if self.sync == Sync::None {
            return None;
        }
        self.lines.partition_point(|line| line.start <= time).checked_sub(1)
    }

    /// How much of a break without words has passed, 0 to 1. `None` outside breaks.
    pub fn break_at(&self, time: f64) -> Option<f32> {
        if self.sync == Sync::None {
            return None;
        }
        let current = self.line_at(time);
        let from = current.map_or(0.0, |index| self.lines[index].leave());
        let to = self.lines.get(current.map_or(0, |index| index + 1))?.start;
        (time >= from && to - from >= SHORTEST_BREAK)
            .then(|| ((time - from) / (to - from)).clamp(0.0, 1.0) as f32)
    }
}

/// `mm:ss`, `mm:ss.xx` or `mm:ss:xx` in seconds. Strict, so that no other text in
/// brackets is taken for a time.
pub(crate) fn clock(text: &str) -> Option<f64> {
    let (minutes, rest) = text.trim().split_once(':')?;
    let (seconds, part) = rest.split_once(['.', ':', ',']).map_or((rest, None), |(s, p)| (s, Some(p)));
    let digits =
        |text: &str, most| (1..=most).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit());
    if !digits(minutes, 3) || !digits(seconds, 2) || part.is_some_and(|part| !digits(part, 6)) {
        return None;
    }
    let seconds: f64 = seconds.parse().ok().filter(|seconds| *seconds < 60.0)?;
    let part = part.map_or(Some(0.0), |part| format!("0.{part}").parse().ok())?;
    Some(minutes.parse::<f64>().ok()? * 60.0 + seconds + part)
}

/// Meant as a time, but not one: digits and signs only.
fn looks_like_time(text: &str) -> bool {
    text.contains(':') && text.chars().all(|c| c.is_ascii_digit() || " .:,-".contains(c))
}

/// `name:value` as in `[ar:Somebody]`.
fn tag(text: &str) -> Option<(&str, &str)> {
    let (name, value) = text.split_once(':')?;
    let good = name.chars().all(|c| c.is_ascii_alphanumeric() || "#_-".contains(c));
    let good = good && (1..=12).contains(&name.len()) && !name.starts_with(|c: char| c.is_ascii_digit());
    good.then_some((name, value))
}

/// The next time inside a row: the text before it, the time, and what follows.
fn next_stamp(text: &str) -> Option<(&str, f64, &str)> {
    text.char_indices().find_map(|(at, open)| {
        let close = match open {
            '<' => '>',
            '[' => ']',
            _ => return None,
        };
        let (inside, after) = text[at + 1..].split_once(close)?;
        Some((&text[..at], clock(inside)?, after))
    })
}

/// The words of a row without the times in it.
pub(crate) fn bare(text: &str) -> String {
    let (mut out, mut rest) = (String::new(), text);
    while let Some((before, _, after)) = next_stamp(rest) {
        out.push_str(before);
        rest = after;
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A line with a time for each word, if the row has them and they make sense.
fn timed(text: &str, start: f64, end: f64, offset: f64) -> Option<Line> {
    let (lead, first, mut rest) = next_stamp(text)?;
    let mut words: Vec<Word> = Vec::new();
    if !lead.trim().is_empty() {
        words.push(Word { start, end, text: lead.trim_start().to_owned() });
    }
    let mut time = first - offset;
    let mut closed = None;
    loop {
        // Before the line, far behind it, or backwards: these times are not for this line.
        let least = words.last().map_or(start, |word| word.start);
        if time < least - 0.3 || time > end + 1.0 {
            return None;
        }
        let here = time.max(least);
        if let Some(last) = words.last_mut() {
            last.end = closed.unwrap_or(here).max(last.start);
        }
        let (word, next) =
            next_stamp(rest).map_or((rest, None), |(word, time, after)| (word, Some((time, after))));
        if word.trim().is_empty() {
            // A time without a word says when the one before ends.
            closed = closed.or(Some(here));
        } else {
            if word.starts_with(char::is_whitespace)
                && let Some(last) = words.last_mut().filter(|last| !last.text.ends_with(char::is_whitespace))
            {
                last.text.push(' ');
            }
            words.push(Word { start: here, end, text: word.trim_start().to_owned() });
            closed = None;
        }
        match next {
            Some((next, after)) => (time, rest) = (next - offset, after),
            None => break,
        }
    }
    let last = words.last_mut()?;
    last.end = closed.unwrap_or(end).max(last.start);
    last.text = last.text.trim_end().to_owned();
    // One time in front of a whole sentence tells nothing about its words.
    (words.len() > 1 || !words[0].text.contains(char::is_whitespace)).then_some(Line {
        start,
        end,
        words,
        timed: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn starts(lyrics: &Lyrics) -> Vec<(f64, String)> {
        lyrics.lines.iter().map(|l| (l.start, l.row())).collect()
    }

    fn texts(lyrics: &Lyrics) -> Vec<String> {
        lyrics.lines.iter().map(Line::row).collect()
    }

    #[test]
    fn reads_lines_in_order_and_keeps_the_tags() {
        let source =
            "\u{feff}[ar:Someone]\n[ti: A song: part 2 ]\n[00:10.50]Second\nnot timed\n[00:05]First one\n";
        let lyrics = Lyrics::parse(source, 20.0);
        assert_eq!(starts(&lyrics), [(5.0, "First one".to_owned()), (10.5, "Second".to_owned())]);
        assert_eq!((lyrics.lines[0].end, lyrics.sync), (10.5, Sync::Lines));
        assert_eq!((lyrics.tag("ar"), lyrics.tag("ti")), (Some("Someone"), Some("A song: part 2")));
    }

    /// The most important rule: without word times nothing is said about words.
    #[test]
    fn no_times_are_invented_for_words() {
        let lyrics = Lyrics::parse("[00:01.00]a much longer line of words\n[00:09.00]next", 100.0);
        let line = &lyrics.lines[0];
        assert!(!line.timed && line.words.len() == 6);
        assert!(line.words.iter().all(|word| (word.start, word.end) == (1.0, 1.0)));
        assert_eq!((line.leave(), lyrics.lines[1].leave()), (9.0, 19.0));
    }

    #[test]
    fn a_line_starts_exactly_at_its_time() {
        let lyrics = Lyrics::parse("[00:42.500]now\n[00:43.120]then\n[01:00.00]later", 90.0);
        let at = [42.499, 42.5, 43.119, 43.12, 59.999, 60.0, 9e9].map(|time| lyrics.line_at(time));
        assert_eq!(at, [None, Some(0), Some(0), Some(1), Some(1), Some(2), Some(2)]);
    }

    #[test]
    fn repeated_times_repeat_the_line() {
        let lyrics = Lyrics::parse("[00:01.00][00:09.00] Chorus\n[00:05.00]Verse", 12.0);
        assert_eq!(texts(&lyrics), ["Chorus", "Verse", "Chorus"]);
    }

    #[test]
    fn rows_with_the_same_time_are_shown_together() {
        let lyrics = Lyrics::parse("[00:01]Hola\n[00:01]Hello\n[00:01]Hola\n[00:04]Adios", 9.0);
        assert_eq!(texts(&lyrics), ["Hola / Hello", "Adios"]);
        assert_eq!(lyrics.lines[0].text(), "Hola\nHello");
        assert_eq!(lyrics.line_at(2.0), Some(0));
    }

    #[test]
    fn empty_lines_end_the_one_before_and_are_not_shown() {
        let lyrics = Lyrics::parse("[00:01.00]Sing\n[00:04.00]\n[00:30.00]Again", 40.0);
        assert_eq!((lyrics.lines.len(), lyrics.lines[0].end, lyrics.lines[0].leave()), (2, 4.0, 4.0));
    }

    #[test]
    fn real_word_times_are_kept_with_their_pauses() {
        for source in [
            "[00:01.00]<00:01.00>Soft <00:01.80>little <00:02.20><00:03.00>cloud<00:04.00>",
            "[00:01.00]<00:01.00> Soft<00:01.80> little<00:02.20> <00:03.00> cloud<00:04.00>",
            "[00:01.00]Soft [00:01.80]little [00:02.20][00:03.00]cloud[00:04.00]",
        ] {
            let lyrics = Lyrics::parse(source, 9.0);
            let line = &lyrics.lines[0];
            let times: Vec<_> = line.words.iter().map(|w| (w.start, w.end)).collect();
            assert_eq!(times, [(1.0, 1.8), (1.8, 2.2), (3.0, 4.0)], "{source}");
            assert_eq!((line.text().as_str(), line.timed), ("Soft little cloud", true), "{source}");
            assert_eq!(lyrics.sync, Sync::Words);
        }
    }

    #[test]
    fn word_times_that_make_no_sense_are_not_used() {
        for source in [
            "[00:10]<00:10>One <00:09>back <00:11>and forth",
            "[00:10]<00:30>Far <00:31>away\n[00:14]next",
            "[00:10]<00:10.00>One time for the whole line",
        ] {
            let line = Lyrics::parse(source, 60.0).lines.remove(0);
            assert!(!line.timed && !line.text().contains('<'), "{line:?}");
        }
        assert!(Lyrics::parse("[00:10]<00:10.00>Hey", 60.0).lines[0].timed);
    }

    #[test]
    fn offset_moves_everything_and_says_where_it_came_from() {
        let source = "[offset:+500]\n[00:02.00]Hi\n[00:04.00]<00:04.00>you <00:05.00>there";
        let lyrics = Lyrics::parse(source, 9.0);
        assert_eq!((lyrics.lines[0].start, lyrics.lines[0].end), (1.5, 3.5));
        assert_eq!((lyrics.lines[1].words[1].start, lyrics.tag("offset")), (4.5, Some("+500")));
        assert_eq!(Lyrics::parse("[00:02]Hi\n[offset:-250]", 9.0).lines[0].start, 2.25);
        for odd in ["[offset:]", "[offset:nan]", "[offset:soon]"] {
            assert_eq!(Lyrics::parse(&format!("{odd}\n[00:02]Hi"), 9.0).lines[0].start, 2.0);
        }
    }

    #[test]
    fn plain_text_has_no_times_and_nobody_pretends() {
        let lyrics = Lyrics::parse("[Verse 1]\nOne line\n\nand another", 200.0);
        assert_eq!((texts(&lyrics).join("|").as_str(), lyrics.sync), ("One line|and another", Sync::None));
        assert_eq!([0.0, 100.0].map(|t| (lyrics.line_at(t), lyrics.break_at(t))), [(None, None); 2]);
        // Older versions wrote invented times into files.
        let old = Lyrics::parse("[re:MOCHI, spread evenly]\n[00:12.00]One\n[00:50.00]Two", 200.0);
        assert_eq!((texts(&old).join("|").as_str(), old.sync), ("One|Two", Sync::None));
        let tapped = Lyrics::parse("[re:MOCHI, tapped along]\n[00:12.00]One", 200.0);
        assert_eq!(tapped.sync, Sync::Lines);
        assert!(Lyrics::parse("", 9.0).lines.is_empty() && Lyrics::parse("[ar:x]", 9.0).lines.is_empty());
    }

    #[test]
    fn breaks_are_found_and_short_pauses_are_not() {
        let lyrics = Lyrics::parse("[00:10.00]Sing\n[00:30.00]on\n[00:32.00]and on", 60.0);
        assert_eq!(lyrics.break_at(5.0), Some(0.5));
        assert_eq!(lyrics.break_at(10.5), None);
        assert_eq!(lyrics.break_at(25.0), Some(0.5));
        assert_eq!((lyrics.break_at(31.9), lyrics.break_at(59.0)), (None, None));
    }

    #[test]
    fn only_real_times_are_times() {
        for (text, seconds) in [
            ("1:02", 62.0),
            ("01:02.5", 62.5),
            ("01:02.50", 62.5),
            ("01:02:50", 62.5),
            (" 00:00,125 ", 0.125),
        ] {
            assert_eq!(clock(text), Some(seconds), "{text}");
        }
        for text in [
            "", ":", "1", "00:", "00:60", "00:nan", "-1:00", "1e2:00", "00:01.", "00:0x", "9999:00", "a:b",
            "1:2:3:4",
        ] {
            assert_eq!(clock(text), None, "{text}");
        }
    }

    #[test]
    fn odd_input_does_not_break_it() {
        let shows = |source: &str| texts(&Lyrics::parse(source, f64::NAN)).join("|");
        assert_eq!(shows("[00:01]I <3 you [live]"), "I <3 you [live]");
        assert_eq!(shows("[00:01][Chorus: both] la"), "[Chorus: both] la");
        assert_eq!(shows("[00:99.00]broken\n[00:02]fine"), "fine");
        let many = "\u{1f3b5} \u{926}\u{941}\u{928}\u{93f}\u{92f}\u{93e} \u{4e16}\u{754c}";
        assert_eq!(shows(&format!("[00:01]{many}")), many);
        for source in [
            "[",
            "[]",
            "[00:]x",
            "[00:01]<x",
            "[00:01]a<b>c",
            "[aa:bb][00:01]ok",
            "[00:01]<00:01>",
            "<00:01>",
        ] {
            let lyrics = Lyrics::parse(source, f64::NAN);
            assert!(lyrics.lines.iter().all(|l| l.start.is_finite() && l.end >= l.start), "{source}");
        }
    }
}
