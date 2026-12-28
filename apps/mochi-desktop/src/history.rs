//! What was changed, and when. It stays in a file beside the settings, holds the names of
//! MOCHI's own things only, and can be emptied.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::facts::{Now, days_since_1970};
use crate::scenes::Scene;
use crate::setups::Setup;
use crate::skins::Skin;
use crate::verse::Preset;
use crate::widgets::Widget;

/// Older changes than this many are forgotten.
const MOST: usize = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Scene,
    /// One of the person's own scenes, by name.
    Mine,
    Wallpaper,
    Widget,
    Look,
    Music,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Entry {
    /// Days since 1970 and minutes of the day, as the clock on the wall showed them.
    pub day: i64,
    pub minute: u16,
    pub kind: Kind,
    /// The name in files, or what the person called it.
    pub value: String,
}

/// What an entry leads to, if it still exists.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Thing {
    Setup(Setup),
    Wallpaper(Scene),
    Widget(Widget),
    Look(Skin),
    Music(Preset),
}

fn named<T: Serialize>(value: T) -> String {
    toml::Value::try_from(value).ok().and_then(|value| value.as_str().map(str::to_owned)).unwrap_or_default()
}

impl Thing {
    pub fn kind(self) -> Kind {
        match self {
            Self::Setup(_) => Kind::Scene,
            Self::Wallpaper(_) => Kind::Wallpaper,
            Self::Widget(_) => Kind::Widget,
            Self::Look(_) => Kind::Look,
            Self::Music(_) => Kind::Music,
        }
    }

    pub fn value(self) -> String {
        match self {
            Self::Setup(setup) => setup.slug().to_owned(),
            Self::Wallpaper(scene) => scene.slug().to_owned(),
            Self::Widget(widget) => named(widget),
            Self::Look(skin) => named(skin),
            Self::Music(preset) => named(preset),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Setup(setup) => setup.label(),
            Self::Wallpaper(scene) => scene.label(),
            Self::Widget(widget) => widget.label(),
            Self::Look(skin) => skin.label(),
            Self::Music(preset) => preset.label(),
        }
    }
}

impl Entry {
    pub fn thing(&self) -> Option<Thing> {
        let is = |thing: &Thing| thing.value() == self.value;
        match self.kind {
            Kind::Scene => Setup::from_slug(&self.value).map(Thing::Setup),
            Kind::Mine => None,
            Kind::Wallpaper => Scene::from_slug(&self.value).map(Thing::Wallpaper),
            Kind::Widget => Widget::ALL.into_iter().map(Thing::Widget).find(is),
            Kind::Look => Skin::ALL.into_iter().map(Thing::Look).find(is),
            Kind::Music => Preset::ALL.iter().copied().map(Thing::Music).find(is),
        }
    }

    pub fn label(&self) -> &str {
        match self.thing() {
            Some(thing) => thing.label(),
            None => &self.value,
        }
    }

    pub const fn about(&self) -> &'static str {
        match self.kind {
            Kind::Scene | Kind::Mine => "Scene",
            Kind::Wallpaper => "Wallpaper",
            Kind::Widget => "Widget",
            Kind::Look => "Look",
            Kind::Music => "MusicVerse",
        }
    }

    /// "Today 9:05", "Yesterday 23:40" or "4 days ago".
    pub fn when(&self, now: &Now) -> String {
        let time = format!("{}:{:02}", self.minute / 60, self.minute % 60);
        match today(now) - self.day {
            i64::MIN..=0 => format!("Today {time}"),
            1 => format!("Yesterday {time}"),
            days => format!("{days} days ago"),
        }
    }
}

pub fn today(now: &Now) -> i64 {
    days_since_1970(now.year, now.month, now.day)
}

#[derive(Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct History {
    /// Newest first.
    #[serde(default)]
    pub entries: Vec<Entry>,
    #[serde(skip)]
    file: PathBuf,
}

impl History {
    /// A missing or broken file is an empty history: nothing depends on it.
    pub fn load(file: PathBuf) -> Self {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let mut history: Self = toml::from_str(&text).unwrap_or_default();
        history.entries.truncate(MOST);
        history.file = file;
        history
    }

    pub fn add(&mut self, kind: Kind, value: String, now: &Now) {
        let entry = Entry { day: today(now), minute: now.hour * 60 + now.minute, kind, value };
        // Trying the same thing again and again is one change.
        if self.entries.first().is_some_and(|last| (last.kind, &last.value) == (entry.kind, &entry.value)) {
            self.entries.remove(0);
        }
        self.entries.insert(0, entry);
        self.entries.truncate(MOST);
        self.save();
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.save();
    }

    fn save(&self) {
        if self.file.as_os_str().is_empty() {
            return;
        }
        let text = toml::to_string(self).unwrap_or_default();
        if let Err(error) = write(&self.file, &text) {
            eprintln!("mochi-desktop: the list of changes could not be saved: {error}");
        }
    }

    /// Each thing once, the last used first.
    pub fn recent(&self) -> Vec<&Entry> {
        let mut seen: Vec<&Entry> = Vec::new();
        for entry in &self.entries {
            if !seen.iter().any(|other| (other.kind, &other.value) == (entry.kind, &entry.value)) {
                seen.push(entry);
            }
        }
        seen
    }

    /// How many changes there were on each of the last `N` days, today last.
    pub fn days<const N: usize>(&self, now: &Now) -> [usize; N] {
        let today = today(now);
        std::array::from_fn(|index| {
            let day = today - (N - 1 - index) as i64;
            self.entries.iter().filter(|entry| entry.day == day).count()
        })
    }
}

fn write(file: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(file, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(day: u16, hour: u16) -> Now {
        Now { year: 2026, month: 12, day, hour, minute: 5, ..Default::default() }
    }

    #[test]
    fn changes_are_kept_in_order_and_survive_a_file() {
        let file = std::env::temp_dir().join(format!("mochi-history-{}.toml", std::process::id()));
        let mut history = History::load(file.clone());
        let things = [
            Thing::Setup(Setup::Neon),
            Thing::Wallpaper(Scene::Court),
            Thing::Widget(Widget::BigDay),
            Thing::Look(Skin::Page),
            Thing::Music(Preset::CosmicDrift),
        ];
        for (index, thing) in things.into_iter().enumerate() {
            history.add(thing.kind(), thing.value(), &at(20 + index as u16, 9));
            history.add(thing.kind(), thing.value(), &at(20 + index as u16, 9));
        }
        history.add(Kind::Mine, "My desk".into(), &at(24, 23));
        let read = History::load(file.clone());
        assert_eq!(read, history);
        assert_eq!(read.entries.len(), 6);
        for thing in things {
            assert!(read.entries.iter().any(|entry| entry.thing() == Some(thing)), "{thing:?}");
        }
        assert_eq!(read.days::<3>(&at(24, 23)), [1, 1, 2]);
        assert_eq!(read.entries[0].when(&at(24, 23)), "Today 23:05");
        assert_eq!(read.entries[1].when(&at(25, 1)), "Yesterday 9:05");
        assert_eq!(read.entries[5].when(&at(24, 1)), "4 days ago");
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn nothing_grows_without_end_and_each_thing_is_recent_once() {
        let mut history = History::default();
        for index in 0..400 {
            let thing = Thing::Wallpaper(Scene::ALL[index % 7]);
            history.add(thing.kind(), thing.value(), &at(1, 1));
        }
        assert_eq!((history.entries.len(), history.recent().len()), (MOST, 7));
        history.clear();
        assert!(history.recent().is_empty());
    }
}
