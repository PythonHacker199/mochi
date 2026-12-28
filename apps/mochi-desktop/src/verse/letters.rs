//! Setting words: as large as a place allows, in rows that look deliberate, in any script.

use mochi_music::Line;
use mochi_paint::{Align, Block, Canvas, Lettering, Rect, Resources};

use super::piece::{Font, Layer, Side};

/// A piece of text that must not be broken, with the space behind it.
#[derive(Clone, Debug, PartialEq)]
pub struct Bit {
    pub text: String,
    /// When it is sung, if somebody measured that.
    pub start: Option<f64>,
    /// A space follows, so a row can end here without being torn.
    pub space: bool,
}

/// Scripts that are written without spaces and can be broken after any sign.
fn breaks_anywhere(letter: char) -> bool {
    matches!(u32::from(letter), 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x2_0000..=0x3_FFFF)
}

/// Signs that must not stand at the beginning of a row.
fn clings(letter: char) -> bool {
    "、。，．・：；？！」』】）〉》ー々ぁぃぅぇぉっゃゅょァィゥェォッャュョ".contains(letter)
}

pub fn from_right(text: &str) -> bool {
    let strong = text.chars().find(|c| c.is_alphabetic());
    strong.is_some_and(|c| matches!(u32::from(c), 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF))
}

pub fn bits(text: &str) -> Vec<Bit> {
    let words = text.split_whitespace().map(|word| (word.to_owned(), None));
    split(words.collect())
}

/// The bits of a line. Times are only there if the line has times for its words.
pub fn bits_of(line: &Line) -> Vec<Bit> {
    let words = line.words.iter().flat_map(|word| {
        let start = line.timed.then_some(word.start);
        word.text.split_whitespace().map(move |text| (text.to_owned(), start)).collect::<Vec<_>>()
    });
    split(words.collect())
}

fn split(words: Vec<(String, Option<f64>)>) -> Vec<Bit> {
    /// A longer word would make all other words tiny, so it may be broken.
    const LONGEST: usize = 22;
    let mut bits: Vec<Bit> = Vec::new();
    for (word, start) in words {
        let long = word.chars().count() > LONGEST;
        if word.chars().any(breaks_anywhere) || long {
            let size = if long && !word.chars().any(breaks_anywhere) { LONGEST / 2 } else { 1 };
            let letters: Vec<char> = word.chars().collect();
            let mut part = String::new();
            for (index, letter) in letters.iter().enumerate() {
                part.push(*letter);
                let next = letters.get(index + 1);
                if part.chars().count() >= size && next.is_none_or(|next| !clings(*next)) {
                    bits.push(Bit { text: std::mem::take(&mut part), start, space: next.is_none() });
                }
            }
            if !part.is_empty() {
                bits.push(Bit { text: part, start, space: true });
            }
        } else {
            bits.push(Bit { text: word, start, space: true });
        }
    }
    bits
}

/// How badly a row ends after this part. A comma is where a singer breathes; after "a" or
/// "the" nobody does.
fn stop(bit: &Bit) -> f32 {
    // Words of a file can end with the blank that follows them.
    let text = bit.text.trim_end();
    let last = text.chars().next_back().unwrap_or(' ');
    if last.is_alphanumeric() || matches!(last, '\'' | '’') {
        let short = bit.space && text.chars().count() <= 3 && text.is_ascii();
        if short { 1.36 } else { 1.10 }
    } else {
        1.0
    }
}

/// Splits widths into `count` rows whose longest is as short as possible, but rather where
/// `stops` are low. Returns where each row ends.
fn rows(widths: &[f32], stops: &[f32], count: usize) -> Vec<usize> {
    let n = widths.len();
    let count = count.clamp(1, n.max(1));
    let mut sums = vec![0.0; n + 1];
    for (index, width) in widths.iter().enumerate() {
        sums[index + 1] = sums[index] + width;
    }
    // The longest row for the first `i` bits in `k` rows, and where the last row begins.
    // Then the one whose rows differ the least, so that no short one is left over.
    let even = sums[n] / count as f32;
    let mut best = vec![vec![(f32::MAX, 0usize, 0.0f32); n + 1]; count + 1];
    best[0][0].0 = 0.0;
    for k in 1..=count {
        for i in k..=n {
            for j in k - 1..i {
                let stop = if i == n { 1.0 } else { stops[i - 1] };
                let longest = best[k - 1][j].0.max((sums[i] - sums[j]) * stop);
                let uneven = best[k - 1][j].2 + ((sums[i] - sums[j]) / even.max(1e-3) - 1.0).powi(2);
                let (old, _, rest) = best[k][i];
                if longest < old * 0.999 || (longest <= old * 1.001 && uneven < rest) {
                    best[k][i] = (longest, j, uneven);
                }
            }
        }
    }
    let mut ends = vec![n];
    let mut at = n;
    for k in (2..=count).rev() {
        at = best[k][at].1;
        ends.push(at);
    }
    ends.reverse();
    ends
}

/// A row that is ready to be drawn.
pub struct Row {
    pub block: Block,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub parts: Vec<Part>,
}

/// A part of a row that has a time of its own, and where it stands in the row.
pub struct Part {
    pub text: String,
    pub start: f64,
    pub at: Rect,
}

/// Words in their place. Everything counts from the upper left corner of the place.
pub struct Set {
    pub rows: Vec<Row>,
    pub w: f32,
    pub h: f32,
    pub timed: bool,
}

/// How something is set.
#[derive(Clone, Debug, PartialEq)]
pub struct How {
    pub family: String,
    pub narrow: bool,
    pub weight: i32,
    /// In parts of the size.
    pub air: f32,
    pub leading: f32,
    pub side: Side,
    pub capitals: bool,
    /// Every row as wide as the place.
    pub wide: bool,
    /// The largest size, in DIPs.
    pub most: f32,
    pub least: f32,
}

/// The font for how fast a song is sung, in words for each second. Slow songs get a face
/// with fine lines, fast ones a narrow and strong one.
pub fn by_song(pace: Option<f32>) -> (Font, i32) {
    match pace {
        Some(pace) if pace < 1.25 => (Font::Didone, 400),
        Some(pace) if pace > 2.4 => (Font::Narrow, 700),
        _ => (Font::Grotesk, 700),
    }
}

impl How {
    /// `theme` is the font of the person, `high` the height of the stage.
    pub fn of(layer: &Layer, wide: bool, pace: Option<f32>, theme: &str, high: f32) -> Self {
        let (font, usual) = match layer.font {
            Font::Song => by_song(pace),
            Font::Didone | Font::Book | Font::Typed => (layer.font, 400),
            Font::Heavy => (layer.font, 900),
            Font::Poster => (layer.font, 400),
            other => (other, 700),
        };
        let (family, narrow) = font.family();
        let family = if family == mochi_design::prefs::DEFAULT_FONT { theme } else { family };
        // Letters without tails can stand closer.
        let base = match (font, layer.capitals) {
            (Font::Poster, _) => 1.02,
            (Font::Heavy, true) => 0.90,
            (_, true) => 0.98,
            (Font::Heavy, false) => 1.0,
            (Font::Narrow, false) => 1.0,
            (Font::Didone, false) => 1.08,
            _ => 1.10,
        };
        Self {
            family: family.to_owned(),
            narrow,
            weight: if layer.weight == 0 { usual } else { i32::from(layer.weight) },
            air: f32::from(layer.air) / 1000.0,
            // Closer than this, the tails of small letters touch the row below.
            leading: (base * layer.room.factor()).max(if layer.capitals { 0.8 } else { 0.95 }),
            side: layer.side,
            capitals: layer.capitals,
            wide,
            most: if layer.most == 0 { f32::MAX } else { (f32::from(layer.most) / 1000.0 * high).max(10.5) },
            least: 9.0,
        }
    }

    pub fn lettering(&self, size: f32) -> Lettering<'_> {
        Lettering {
            font: &self.family,
            size,
            weight: self.weight,
            narrow: self.narrow,
            spacing: self.air * size,
        }
    }
}

/// The size at which widths are measured first.
const TRIAL: f32 = 100.0;

/// Sets words into a place, as large as they fit. `None` if there is nothing to set, or if
/// it could not be read any more.
pub fn set(canvas: &Canvas, res: &Resources, bits: &[Bit], how: &How, (w, h): (f32, f32)) -> Option<Set> {
    if bits.is_empty() || w < 4.0 || h < 4.0 {
        return None;
    }
    let shown: Vec<Bit> = bits
        .iter()
        .map(|bit| Bit {
            text: if how.capitals { bit.text.to_uppercase() } else { bit.text.clone() },
            ..bit.clone()
        })
        .collect();
    // Scripts with signs above and below the letters need more room between the rows, and
    // the fonts that stand in for a heavy Latin one have to be told to be heavy.
    let taller = |c: char| match c {
        '\u{0590}'..='\u{0eff}' | '\u{1780}'..='\u{17ff}' | '\u{fb50}'..='\u{fdff}' => 1.34,
        '\u{1100}'..='\u{11ff}' | '\u{2e80}'..='\u{d7ff}' | '\u{f900}'..='\u{faff}' => 1.16,
        _ => 0.0,
    };
    let needs = shown.iter().flat_map(|bit| bit.text.chars()).map(taller).fold(0.0, f32::max);
    let mut how = how.clone();
    how.leading = how.leading.max(needs);
    if needs > 0.0 && how.family == Font::Poster.family().0 {
        how.weight = 900;
    }
    let trial = how.lettering(TRIAL);
    let measure = |text: &str| canvas.try_make(|| res.letters(text, &trial)).map_or(0.0, |b| b.width);
    // A space has no width at the end of a text, so it is measured between two letters.
    let gap = (measure("n n") - measure("nn")).max(0.0);
    let widths: Vec<f32> =
        shown.iter().map(|bit| measure(&bit.text) + if bit.space { gap } else { 0.0 }).collect();
    let row_width = |from: usize, to: usize| {
        let sum: f32 = widths[from..to].iter().sum();
        (sum - if shown[to - 1].space { gap } else { 0.0 }).max(1.0)
    };
    let stops: Vec<f32> = shown.iter().map(stop).collect();
    let mut best: Option<(f32, Vec<usize>, Vec<f32>)> = None;
    for count in 1..=shown.len().min(9) {
        let ends = rows(&widths, &stops, count);
        let starts = std::iter::once(0).chain(ends.iter().copied());
        let spans: Vec<(usize, usize)> = starts.zip(ends.iter().copied()).collect();
        let long: Vec<f32> = spans.iter().map(|(from, to)| row_width(*from, *to)).collect();
        let longest = long.iter().copied().fold(1.0, f32::max);
        let (sizes, worth) = if how.wide {
            let mut sizes: Vec<f32> = long.iter().map(|long| (w / long * TRIAL).min(how.most)).collect();
            // One short word among long ones must not become a monster.
            let least = sizes.iter().copied().fold(f32::MAX, f32::min);
            sizes.iter_mut().for_each(|size| *size = size.min(least * 2.6));
            let all: f32 = sizes.iter().map(|size| size * how.leading).sum();
            let fit = (h / all).min(1.0);
            sizes.iter_mut().for_each(|size| *size *= fit);
            // As much of the place as possible is covered.
            (sizes, fit * fit * all)
        } else {
            let size = (w / longest * TRIAL).min(h / (count as f32 * how.leading)).min(how.most);
            // Fewer rows are calmer, so another row has to be worth it.
            (vec![size; count], size * (1.0 - 0.012 * count as f32))
        };
        // Larger type is worth a break in the wrong place, but not for a little more size.
        let inner = &ends[..ends.len() - 1];
        let bad: f32 = inner.iter().map(|end| stops[end - 1] - 1.0).sum::<f32>() / inner.len().max(1) as f32;
        let worth = worth * (1.0 - bad * 1.15);
        if best.as_ref().is_none_or(|(old, ..)| worth > *old) {
            best = Some((worth, ends, sizes));
        }
    }
    let (_, ends, sizes) = best?;
    let size = sizes.iter().copied().fold(0.0, f32::max);
    if size < how.least {
        return None;
    }
    let right = from_right(&shown.iter().map(|bit| bit.text.as_str()).collect::<String>());
    let side = match (how.side, right) {
        // The beginning of a row is on the other side in these scripts.
        (Side::Left, true) => Side::Right,
        (Side::Right, true) => Side::Left,
        (side, _) => side,
    };
    let (mut made, mut y, mut from, mut widest) = (Vec::new(), 0.0, 0, 0.0f32);
    for (to, size) in ends.into_iter().zip(sizes) {
        let mut text = String::new();
        let mut places: Vec<(&Bit, f64, u32, u32)> = Vec::new();
        for (index, bit) in shown[from..to].iter().enumerate() {
            let at = text.encode_utf16().count() as u32;
            text.push_str(&bit.text);
            if let Some(start) = bit.start {
                places.push((bit, start, at, bit.text.encode_utf16().count() as u32));
            }
            if bit.space && from + index + 1 < to {
                text.push(' ');
            }
        }
        from = to;
        let mut size = size;
        let make = |size: f32| {
            canvas.try_make(|| res.wrapped(&text, 1e6, Align::Left, &how.lettering(size), how.leading))
        };
        let mut block = make(size)?;
        // Letters influence each other, so the sum can be a little off.
        if block.width - how.air * size > w {
            size *= w / (block.width - how.air * size) * 0.998;
            block = make(size)?;
        }
        block.width -= how.air * size;
        let x = match side {
            Side::Left => 0.0,
            Side::Middle => (w - block.width) / 2.0,
            Side::Right => w - block.width,
        };
        let parts = places
            .into_iter()
            .filter_map(|(bit, start, at, length)| {
                let at = canvas.try_make(|| block.part(at, length))?;
                Some(Part { text: bit.text.clone(), start, at })
            })
            .collect();
        widest = widest.max(block.width);
        let high = size * how.leading;
        made.push(Row { block, x, y, size, parts });
        y += high;
    }
    let timed = made.iter().any(|row| !row.parts.is_empty());
    Some(Set { rows: made, w: widest, h: y, timed })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_balanced_and_hold_everything() {
        assert_eq!(rows(&[1.0, 1.0, 1.0, 1.0], &[1.0; 4], 2), [2, 4]);
        assert_eq!(rows(&[5.0, 1.0, 1.0, 1.0], &[1.0; 4], 2), [1, 4]);
        assert_eq!(rows(&[1.0], &[1.0; 1], 5), [1]);
        for count in 1..7 {
            let ends = rows(&[3.0, 1.0, 4.0, 1.0, 5.0, 9.0], &[1.0; 6], count);
            assert_eq!((ends.len(), *ends.last().expect("a row")), (count, 6));
            assert!(ends.windows(2).all(|pair| pair[0] < pair[1]));
        }
        // "Stay a while, / the day is new", and not "Stay a while, the / day is new".
        let words = bits("Stay a while, the day is new");
        let stops: Vec<f32> = words.iter().map(stop).collect();
        assert_eq!(rows(&[4.0, 1.0, 6.0, 3.0, 3.0, 2.0, 3.0], &stops, 2), [3, 7]);
    }

    #[test]
    fn scripts_break_where_they_may() {
        let texts = |text: &str| bits(text).into_iter().map(|bit| bit.text).collect::<Vec<_>>();
        assert_eq!(texts("little clouds"), ["little", "clouds"]);
        // No row begins with a comma.
        assert_eq!(texts("\u{4f60}\u{597d}\u{ff0c}\u{4e16}"), ["\u{4f60}", "\u{597d}\u{ff0c}", "\u{4e16}"]);
        assert!(texts(&"la".repeat(70)).len() > 5);
        assert!(from_right("\u{0633}\u{0644}\u{0627}\u{0645}") && !from_right("(12) hello"));
    }

    #[test]
    fn the_font_follows_the_pace_and_nothing_is_guessed_without_it() {
        assert_eq!(by_song(Some(0.8)).0, Font::Didone);
        assert_eq!(by_song(Some(3.0)).0, Font::Narrow);
        assert_eq!(by_song(None).0, Font::Grotesk);
    }
}
