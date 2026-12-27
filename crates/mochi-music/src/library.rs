//! Finding the right lyrics for what a player says it is playing.
//!
//! Music apps give clean names. Video sites give "Artist - Song (Official
//! Video) [4K]" with a channel as the artist, so names are tidied first.

use serde::Deserialize;

use crate::lrc::{Lyrics, Sync};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Seconds; 0 if the player did not say.
    pub duration: f64,
}

/// One answer from the lyrics library.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Found {
    pub track_name: String,
    pub artist_name: String,
    pub duration: f64,
    pub instrumental: bool,
    pub plain_lyrics: Option<String>,
    pub synced_lyrics: Option<String>,
}

impl Found {
    /// The words with the best times there are. Plain ones stay plain.
    pub fn lyrics(&self, track: &Track) -> Lyrics {
        let read = |text: &Option<String>| Lyrics::parse(text.as_deref().unwrap_or_default(), self.duration);
        let mut lyrics = read(&self.synced_lyrics);
        if lyrics.sync == Sync::None {
            let plain = read(&self.plain_lyrics);
            lyrics = if plain.lines.is_empty() { lyrics } else { plain };
        }
        if track.duration > 0.0 && self.duration > 0.0 {
            lyrics.gap = (self.duration - track.duration) as f32;
        }
        lyrics
    }
}

/// Words in brackets that describe the upload, not the song.
const NOISE: [&str; 17] = [
    "official",
    "video",
    "audio",
    "lyric",
    "lyrics",
    "visualizer",
    "visualiser",
    "hd",
    "hq",
    "4k",
    "mv",
    "m/v",
    "remaster",
    "remastered",
    "explicit",
    "feat",
    "ft",
];

impl Track {
    /// What to search for, best guess first.
    pub fn guesses(&self) -> Vec<Self> {
        let artist = tidy_artist(&self.artist);
        let title = tidy_title(&self.title);
        let tidy = Self { title: title.clone(), artist: artist.clone(), ..self.clone() };
        let Some((left, right)) = title.split_once(" - ").or_else(|| title.split_once(" – ")) else {
            return vec![tidy];
        };
        let split = Self { title: right.trim().to_owned(), artist: left.trim().to_owned(), ..self.clone() };
        // "Artist - Song" uploaded by the artist: the split version is right.
        if plain(&artist).contains(&plain(left)) || plain(left).contains(&plain(&artist)) {
            vec![Self { artist, ..split }]
        } else {
            vec![split, tidy]
        }
    }

    /// Picks the answer that is this song, preferring timed lyrics.
    ///
    /// Lyrics for another recording run out of step, so a known length has to
    /// match within a few seconds.
    pub fn choose(&self, found: Vec<Found>) -> Option<Found> {
        let title = plain(&self.title);
        found
            .into_iter()
            .filter(|f| {
                let theirs = plain(&tidy_title(&f.track_name));
                !title.is_empty()
                    && !theirs.is_empty()
                    && (theirs.contains(&title) || title.contains(&theirs))
            })
            .filter(|f| self.duration <= 0.0 || (f.duration - self.duration).abs() <= 4.0)
            .max_by(|a, b| self.score(a).total_cmp(&self.score(b)))
    }

    fn score(&self, found: &Found) -> f64 {
        let timed = f64::from(u8::from(found.synced_lyrics.is_some())) * 10.0;
        let (ours, theirs) = (plain(&self.artist), plain(&found.artist_name));
        let artist =
            if !ours.is_empty() && (theirs.contains(&ours) || ours.contains(&theirs)) { 20.0 } else { 0.0 };
        let gap = if self.duration > 0.0 { (found.duration - self.duration).abs() } else { 0.0 };
        // Another recording starts somewhere else, so a matching length counts a lot.
        timed + artist - gap * 3.0
    }
}

/// Lower case letters and digits only, in any script.
fn plain(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn tidy_artist(artist: &str) -> String {
    let artist = artist.trim();
    let artist = artist.strip_suffix(" - Topic").unwrap_or(artist);
    artist.strip_suffix("VEVO").unwrap_or(artist).trim().to_owned()
}

fn is_noise(text: &str) -> bool {
    text.to_lowercase().split(|c: char| c.is_whitespace() || c == '.').any(|word| NOISE.contains(&word))
}

fn tidy_title(title: &str) -> String {
    let title = title.split(" | ").next().unwrap_or(title);
    let mut out = String::with_capacity(title.len());
    let mut rest = title;
    while let Some(open) = rest.find(['(', '[']) {
        let close = if rest[open..].starts_with('(') { ')' } else { ']' };
        let Some(end) = rest[open..].find(close).map(|end| open + end + 1) else { break };
        out.push_str(&rest[..open]);
        if !is_noise(&rest[open + 1..end - 1]) {
            out.push_str(&rest[open..end]);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    // "Song ft. Someone" without brackets. ASCII lower-casing keeps byte positions.
    let lower = out.to_ascii_lowercase();
    if let Some(cut) = [" feat. ", " ft. ", " feat ", " ft "].iter().filter_map(|mark| lower.find(mark)).min()
    {
        // Keep "Artist ft. Someone - Song" whole enough to split later.
        match out[cut..].find(" - ") {
            Some(dash) => out.replace_range(cut..cut + dash, ""),
            None => out.truncate(cut),
        }
    }
    let tidy = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if tidy.is_empty() { title.trim().to_owned() } else { tidy }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(artist: &str, title: &str) -> Track {
        Track { artist: artist.into(), title: title.into(), ..Default::default() }
    }

    fn names(track: &Track) -> Vec<(String, String)> {
        track.guesses().into_iter().map(|t| (t.artist, t.title)).collect()
    }

    fn pair(artist: &str, title: &str) -> (String, String) {
        (artist.into(), title.into())
    }

    #[test]
    fn plain_words_are_used_when_there_are_no_times_and_the_gap_is_known() {
        let song = Track { duration: 200.0, ..track("Queen", "Song") };
        let found = |synced: Option<&str>| Found {
            duration: 203.0,
            synced_lyrics: synced.map(str::to_owned),
            plain_lyrics: Some("One\nTwo".to_owned()),
            ..Default::default()
        };
        let plain = found(None).lyrics(&song);
        assert_eq!((plain.lines.len(), plain.sync, plain.gap), (2, Sync::None, 3.0));
        assert_eq!(found(Some("[00:01]One")).lyrics(&song).sync, Sync::Lines);
        // The recording with the same length wins over a slightly better kind of file.
        let near = Found { track_name: "Song".into(), duration: 200.0, ..found(None) };
        let far = Found { track_name: "Song".into(), duration: 204.0, ..found(Some("[00:01]One")) };
        assert_eq!(song.choose(vec![far, near]).map(|f| f.duration), Some(200.0));
    }

    #[test]
    fn clean_names_are_left_alone() {
        assert_eq!(names(&track("The Clouds", "Rain (Live)")), [pair("The Clouds", "Rain (Live)")]);
    }

    #[test]
    fn upload_noise_is_removed() {
        for title in [
            "Rain (Official Video)",
            "Rain [4K] (Lyrics)",
            "Rain ft. Sun",
            "Rain | New Album",
            "Rain (feat. Sun)",
        ] {
            assert_eq!(names(&track("The Clouds - Topic", title)), [pair("The Clouds", "Rain")], "{title}");
        }
    }

    #[test]
    fn artist_in_the_title_is_split_off() {
        assert_eq!(
            names(&track("TheCloudsVEVO", "The Clouds - Rain (Official Video)")),
            [pair("TheClouds", "Rain")]
        );
        // A label's channel: try the split first, then the names as given.
        assert_eq!(
            names(&track("Big Label", "The Clouds ft. Sun - Rain")),
            [pair("The Clouds", "Rain"), pair("Big Label", "The Clouds - Rain")]
        );
    }

    #[test]
    fn other_scripts_survive() {
        assert_eq!(names(&track("মেঘ", "বৃষ্টি (Official Audio)")), [pair("মেঘ", "বৃষ্টি")]);
    }

    #[test]
    fn choosing_needs_the_same_song_and_length() {
        let found = |title: &str, artist: &str, duration, timed: bool| Found {
            track_name: title.into(),
            artist_name: artist.into(),
            duration,
            synced_lyrics: timed.then(|| "[00:01]x".into()),
            ..Default::default()
        };
        let wanted = Track { duration: 200.0, ..track("The Clouds", "Rain") };
        let answers = vec![
            found("Rain", "Someone Else", 200.0, true),
            found("Rain", "The Clouds", 260.0, true),
            found("Rain", "The Clouds", 201.0, false),
            found("Rain (Remastered)", "The Clouds", 202.0, true),
            found("Snow", "The Clouds", 200.0, true),
        ];
        assert_eq!(wanted.choose(answers).expect("a match").duration, 202.0);
        assert_eq!(wanted.choose(vec![found("Snow", "The Clouds", 200.0, true)]), None);
        assert_eq!(track("", "").choose(vec![found("Rain", "x", 1.0, true)]), None);
    }

    #[test]
    fn library_answers_are_read() {
        let json = r#"[{"id":1,"trackName":"Rain","artistName":"The Clouds","duration":200,"instrumental":false,
            "plainLyrics":"a","syncedLyrics":null}]"#;
        let found: Vec<Found> = serde_json::from_str(json).expect("valid");
        assert_eq!((found[0].duration, found[0].synced_lyrics.as_deref()), (200.0, None));
    }
}
