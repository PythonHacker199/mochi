//! What people choose, kept in `%APPDATA%\MOCHI\desktop.toml`.

use std::path::{Path, PathBuf};

use mochi_design::ThemeId;
use mochi_music::Style;
use serde::{Deserialize, Serialize};

use crate::colors::Gradient;
use crate::dock;
use crate::effects::Effect;
use crate::native::Changed;
use crate::notch::{Form, Layout, Paint};
use crate::pc::CITIES;
use crate::pocket::PINS;
use crate::scenes::Scene;
use crate::setups::Arrangement;
use crate::skins::Skin;
use crate::taskbar::{BarColor, BarLook};
use crate::verse;
use crate::widgets::Widget;

/// What MOCHI adds to the Windows taskbar. The taskbar itself always stays as it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TaskbarMode {
    #[default]
    #[serde(alias = "windows")]
    Native,
    /// A coloured panel behind it. The looks of version 0.2 to 0.4 come here: they
    /// cut the taskbar, which MOCHI does not do any more.
    #[serde(alias = "islands", alias = "dock", alias = "bar")]
    Enhanced,
    /// MOCHI's dock beside it.
    WithDock,
}

impl TaskbarMode {
    pub const ALL: [Self; 3] = [Self::Native, Self::Enhanced, Self::WithDock];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Native => "Native taskbar only",
            Self::Enhanced => "Native taskbar, enhanced",
            Self::WithDock => "Native taskbar + MOCHI dock",
        }
    }
}

/// What a setup may do to the taskbar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SetupBar {
    #[default]
    Keep,
    Enhance,
    Dock,
}

impl SetupBar {
    pub const ALL: [Self; 3] = [Self::Keep, Self::Enhance, Self::Dock];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Keep => "Leave it as it is",
            Self::Enhance => "Put a matching panel behind it",
            Self::Dock => "Show the MOCHI dock",
        }
    }

    pub const fn mode(self) -> Option<TaskbarMode> {
        match self {
            Self::Keep => None,
            Self::Enhance => Some(TaskbarMode::Enhanced),
            Self::Dock => Some(TaskbarMode::WithDock),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum WidgetSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl WidgetSize {
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Small => "Small",
            Self::Medium => "Medium",
            Self::Large => "Large",
        }
    }

    pub const fn scale(self) -> f32 {
        match self {
            Self::Small => 0.8,
            Self::Medium => 1.0,
            Self::Large => 1.3,
        }
    }
}

options!(
    /// For a film or picture that has another shape than the screen.
    Fit {
        #[default]
        Fill = "Fill the screen",
        Whole = "Show all of it",
    }
);

options!(
    /// Which part stays when something is cut off.
    Keep {
        Start = "The left or upper part",
        #[default]
        Middle = "The middle",
        End = "The right or lower part",
    }
);

impl Keep {
    /// Where the visible part begins, from 0 to 1.
    pub const fn part(self) -> f32 {
        match self {
            Self::Start => 0.0,
            Self::Middle => 0.5,
            Self::End => 1.0,
        }
    }
}

options!(
    /// How many pictures of a wallpaper are drawn in each second.
    Smooth {
        High = "Smooth",
        #[default]
        Balanced = "Balanced",
        Saver = "Saves energy",
    }
);

impl Smooth {
    /// How long one picture stays, for something that wants `pace` milliseconds.
    pub const fn pace(self, pace: u32) -> u32 {
        match self {
            // Nothing is smoother than the screen, and slow scenes have no more to show.
            Self::High => {
                if pace <= 33 {
                    16
                } else {
                    pace
                }
            }
            Self::Balanced => pace,
            Self::Saver => pace * 2,
        }
    }
}

options!(
    /// How often numbers about this PC are read.
    Every {
        Second = "Every second",
        #[default]
        Two = "Every 2 seconds",
        Five = "Every 5 seconds",
    }
);

impl Every {
    pub const fn milliseconds(self) -> u32 {
        match self {
            Self::Second => 1000,
            Self::Two => 2000,
            Self::Five => 5000,
        }
    }
}

/// Settings that go back to the first day together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Appearance,
    Theme,
    Widgets,
    Wallpaper,
    Notch,
    Taskbar,
    Dock,
    Performance,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Placed {
    pub kind: Widget,
    /// Top-left corner in pixels. `None` lets MOCHI find a free spot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<(i32, i32)>,
    /// Where a scene wants it, in ten-thousandths of the free room: 0 is at the left or
    /// upper edge and 10 000 at the other one. So it fits on every screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spot: Option<(u16, u16)>,
    /// The number of the screen, if it is not the main one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<u8>,
    /// A size of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<WidgetSize>,
    /// A look of its own. `None` follows the one for all widgets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin: Option<Skin>,
    /// The same for what it is made of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect: Option<Effect>,
}

impl Placed {
    pub const fn new(kind: Widget) -> Self {
        Self { kind, at: None, spot: None, screen: None, size: None, skin: None, effect: None }
    }

    /// `all` is the size of those without one of their own.
    pub fn scale(&self, all: WidgetSize) -> f32 {
        self.size.unwrap_or(all).scale()
    }
}

/// Another wallpaper for one screen. It stays here while that screen is not connected.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Wall {
    pub screen: u8,
    /// As in [`Settings::wallpaper`].
    pub wallpaper: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Task {
    pub text: String,
    #[serde(default)]
    pub done: bool,
}

/// What the person typed or chose for single widgets. It stays on this PC; only
/// the name of the city is sent, to ask for the weather there.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Own {
    pub note: String,
    pub city: String,
    pub event: String,
    /// Year, month, day.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event_day: Option<(u16, u16, u16)>,
    /// A folder.
    pub photos: String,
    /// For the world clock.
    pub cities: Vec<String>,
    /// Copied texts that were pinned.
    pub pins: Vec<String>,
    pub tasks: Vec<Task>,
}

impl Default for Own {
    fn default() -> Self {
        Self {
            note: String::new(),
            city: String::new(),
            event: String::new(),
            event_day: None,
            photos: String::new(),
            cities: ["New York", "London", "Tokyo"].map(str::to_owned).into(),
            pins: Vec::new(),
            tasks: Vec::new(),
        }
    }
}

impl Own {
    /// A file edited by hand cannot hold days that do not exist.
    fn tame(&mut self) {
        self.event_day = self.event_day.filter(|(year, month, day)| {
            (1..=12).contains(month) && (1..=31).contains(day) && *year < 10_000
        });
        self.cities.retain(|name| CITIES.iter().any(|(city, _)| city == name));
        self.cities.truncate(3);
        self.tasks.retain(|task| !task.text.trim().is_empty());
        self.pins.retain(|pin| !pin.trim().is_empty());
        self.pins.truncate(PINS);
    }

    /// Adds or removes a city of the world clock. There is room for three.
    pub fn toggle_city(&mut self, index: usize) {
        let Some((name, _)) = CITIES.get(index) else { return };
        let before = self.cities.len();
        self.cities.retain(|city| city != name);
        if self.cities.len() == before {
            self.cities.truncate(3);
            if before >= 3 {
                self.cities.remove(0);
            }
            self.cities.push((*name).to_owned());
            // From west to east, as on a map.
            self.cities.sort_by_key(|name| CITIES.iter().position(|(city, _)| city == name));
        } else if self.cities.is_empty() {
            self.cities.push((*name).to_owned());
        }
    }

    /// Takes over a new list, one task on each line. Known ones keep their tick.
    pub fn set_tasks(&mut self, lines: &str) {
        self.tasks = lines
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| Task {
                text: line.to_owned(),
                done: self.tasks.iter().any(|task| task.done && task.text == line),
            })
            .collect();
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeId,
    /// The name of a scene, or the full path of a film or picture. Empty for none.
    pub wallpaper: String,
    /// Keep it moving when the PC runs on its battery.
    pub wallpaper_on_battery: bool,
    /// For films and pictures of the person.
    pub wallpaper_fit: Fit,
    pub wallpaper_keep: Keep,
    pub smooth: Smooth,
    /// The names of wallpapers.
    pub favourites: Vec<String>,
    pub measure: Every,
    /// Keep a list of what was used, on this PC.
    pub remember: bool,
    pub taskbar: TaskbarMode,
    /// What the panel behind the taskbar and the dock are made of.
    pub bar_effect: Effect,
    /// How the panel behind the taskbar looks. Missing in files from before version 0.7.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_look: Option<BarLook>,
    pub bar_color: BarColor,
    /// How solid it is, in percent. 0 leaves it to the look.
    pub bar_solid: u8,
    pub setup_bar: SetupBar,
    /// No notch, no dock and no moving wallpaper.
    pub gaming: bool,
    pub notch: bool,
    /// The number of its screen, if it is not the main one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notch_screen: Option<u8>,
    pub notch_form: Form,
    pub notch_layout: Layout,
    pub notch_paint: Paint,
    pub notch_colors: Gradient,
    /// Light in the same colours around its edge.
    pub notch_glow: bool,
    /// Tell for a moment when the volume, the charger or the clipboard changes.
    pub notch_notices: bool,
    /// Remember what was copied last. Off until the person wants it.
    pub notch_texts: bool,
    /// Show when an app uses the camera or the microphone.
    pub notch_signs: bool,
    /// The last lengths that were chosen for the timer.
    pub focus_minutes: u16,
    pub break_minutes: u16,
    /// Stay visible over maximised windows.
    pub notch_always: bool,
    /// Open the notch with the whole list of lyrics.
    pub notch_tall: bool,
    pub lyrics_style: String,
    /// Off until the person agrees: it sends song names to a lyrics library.
    pub lyrics_online: bool,
    pub widget_size: WidgetSize,
    pub widgets_locked: bool,
    /// How all widgets look.
    pub skin: Skin,
    /// What all widgets are made of.
    pub effect: Effect,
    /// The gallery opened by itself once.
    pub welcomed: bool,
    // Last, because TOML wants tables after plain values.
    pub own: Own,
    pub dock: dock::Options,
    pub verse: verse::Options,
    pub widgets: Vec<Placed>,
    pub walls: Vec<Wall>,
    /// The switches of Windows that MOCHI changed, to put them back.
    pub windows_changed: Vec<Changed>,
    /// What the person had before using a setup.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<Arrangement>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeId::default(),
            wallpaper: String::new(),
            wallpaper_on_battery: true,
            wallpaper_fit: Fit::default(),
            wallpaper_keep: Keep::default(),
            smooth: Smooth::default(),
            favourites: Vec::new(),
            measure: Every::default(),
            remember: true,
            taskbar: TaskbarMode::default(),
            bar_effect: Effect::default(),
            bar_look: None,
            bar_color: BarColor::default(),
            bar_solid: 0,
            setup_bar: SetupBar::default(),
            gaming: false,
            notch: true,
            notch_screen: None,
            notch_form: Form::default(),
            notch_layout: Layout::default(),
            notch_paint: Paint::default(),
            notch_colors: Gradient::default(),
            notch_glow: false,
            notch_notices: true,
            notch_texts: false,
            notch_signs: true,
            focus_minutes: 25,
            break_minutes: 5,
            notch_always: false,
            notch_tall: false,
            lyrics_style: Style::default().name().to_lowercase(),
            lyrics_online: false,
            widget_size: WidgetSize::default(),
            widgets_locked: false,
            skin: Skin::default(),
            effect: Effect::default(),
            welcomed: false,
            own: Own::default(),
            dock: dock::Options::default(),
            verse: verse::Options::default(),
            widgets: [Widget::Today, Widget::Clock, Widget::Calendar, Widget::System, Widget::Mochi]
                .map(Placed::new)
                .into(),
            walls: Vec::new(),
            windows_changed: Vec::new(),
            before: None,
        }
    }
}

impl Settings {
    pub fn style(&self) -> Style {
        Style::from_name(&self.lyrics_style).unwrap_or_default()
    }

    /// Files from before version 0.7 had one material for the panel and the dock.
    pub fn bar_look(&self) -> BarLook {
        self.bar_look.unwrap_or(match self.bar_effect {
            Effect::Clear => BarLook::Clear,
            Effect::Glass | Effect::Acrylic => BarLook::Acrylic,
            Effect::Auto | Effect::Opaque => BarLook::Theme,
        })
    }

    pub fn is_favourite(&self, scene: Scene) -> bool {
        self.favourites.iter().any(|name| name == scene.slug())
    }

    pub fn toggle_favourite(&mut self, scene: Scene) {
        let before = self.favourites.len();
        self.favourites.retain(|name| name != scene.slug());
        if self.favourites.len() == before {
            self.favourites.push(scene.slug().to_owned());
        }
    }

    /// Puts some of them back to the first day. What people wrote or collected stays.
    pub fn reset(&mut self, part: Part) {
        let first = Self::default();
        match part {
            Part::Appearance => {
                (self.skin, self.effect) = (first.skin, first.effect);
                self.widgets.iter_mut().for_each(|w| (w.skin, w.effect) = (None, None));
            }
            Part::Theme => self.theme = first.theme,
            Part::Widgets => {
                (self.widget_size, self.widgets_locked) = (first.widget_size, first.widgets_locked);
                self.widgets.iter_mut().for_each(|w| w.size = None);
            }
            Part::Wallpaper => {
                self.wallpaper_on_battery = first.wallpaper_on_battery;
                (self.wallpaper_fit, self.wallpaper_keep) = (first.wallpaper_fit, first.wallpaper_keep);
            }
            Part::Notch => {
                (self.notch, self.notch_form, self.notch_layout) =
                    (first.notch, first.notch_form, first.notch_layout);
                (self.notch_paint, self.notch_colors) = (first.notch_paint, first.notch_colors);
                (self.notch_glow, self.notch_notices) = (first.notch_glow, first.notch_notices);
                (self.notch_always, self.notch_tall) = (first.notch_always, first.notch_tall);
                self.notch_signs = first.notch_signs;
            }
            Part::Taskbar => {
                (self.bar_look, self.bar_color, self.bar_solid) =
                    (Some(BarLook::default()), first.bar_color, first.bar_solid);
                self.taskbar = first.taskbar;
            }
            Part::Dock => {
                let items = std::mem::take(&mut self.dock.items);
                self.dock = dock::Options { items, ..first.dock };
                // The panel behind the taskbar must not change with the dock.
                self.bar_look = Some(self.bar_look());
                self.bar_effect = first.bar_effect;
            }
            Part::Performance => {
                (self.smooth, self.measure, self.gaming) = (first.smooth, first.measure, first.gaming);
                self.wallpaper_on_battery = first.wallpaper_on_battery;
                (self.verse.quality, self.verse.calm) = (first.verse.quality, first.verse.calm);
            }
            Part::All => {
                let old = std::mem::take(self);
                *self = Self {
                    own: old.own,
                    dock: dock::Options { items: old.dock.items, ..first.dock },
                    favourites: old.favourites,
                    windows_changed: old.windows_changed,
                    welcomed: old.welcomed,
                    ..first
                };
            }
        }
    }

    /// Reads the file. A missing file gives the defaults; a broken one is kept
    /// next to the new one, so nothing a person wrote by hand is lost.
    pub fn load(file: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(file) else { return Self::default() };
        let mut settings: Self = toml::from_str(&text).unwrap_or_else(|error| {
            eprintln!("mochi-desktop: {} is not valid, using the defaults: {error}", file.display());
            let _ = std::fs::copy(file, file.with_extension("toml.broken"));
            Self::default()
        });
        // Black was the only plain one before version 0.10. Who chose colours keeps them.
        if !text.contains("notch_signs") && settings.notch_paint == Paint::Black {
            settings.notch_paint = Paint::Glass;
        }
        settings.tame();
        settings
    }

    /// A file edited by hand can hold anything.
    pub fn tame(&mut self) {
        let settings = self;
        settings.own.tame();
        settings.dock.items.truncate(dock::MOST);
        settings.verse.tame();
        settings.bar_solid = settings.bar_solid.min(100);
        settings.focus_minutes = settings.focus_minutes.clamp(1, 180);
        settings.break_minutes = settings.break_minutes.clamp(1, 60);
        settings.favourites.retain(|name| Scene::from_slug(name).is_some());
        // Each widget exists once.
        let mut seen = Vec::new();
        settings.widgets.retain(|w| {
            !seen.contains(&w.kind) && {
                seen.push(w.kind);
                true
            }
        });
        let mut seen = Vec::new();
        settings.walls.retain(|wall| {
            !seen.contains(&wall.screen) && {
                seen.push(wall.screen);
                true
            }
        });
    }

    /// Writes to a second file first, so a crash cannot leave half a file.
    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        let text = toml::to_string(self).map_err(std::io::Error::other)?;
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let new = file.with_extension("toml.new");
        std::fs::write(&new, text)?;
        std::fs::rename(new, file)
    }
}

/// `MOCHI_CONFIG` names another file, for trying things out.
pub fn file() -> PathBuf {
    std::env::var_os("MOCHI_CONFIG").map_or_else(
        || PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("MOCHI").join("desktop.toml"),
        PathBuf::from,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::Switch;

    #[test]
    fn settings_survive_a_round_trip_and_a_broken_file_is_kept() {
        let folder = std::env::temp_dir().join(format!("mochi-settings-{}", std::process::id()));
        let file = folder.join("desktop.toml");
        let settings = Settings {
            theme: ThemeId::Noir,
            taskbar: TaskbarMode::WithDock,
            bar_effect: Effect::Glass,
            setup_bar: SetupBar::Enhance,
            dock: dock::Options {
                place: dock::Place::Custom,
                at: Some((-300, 12)),
                items: vec![r"C:\Tools\it's odd.lnk".into()],
                ..Default::default()
            },
            windows_changed: vec![
                Changed { switch: Switch::Centred, before: None, now: 0 },
                Changed { switch: Switch::Dark, before: Some(1), now: 0 },
            ],
            notch_form: Form::Island,
            notch_paint: Paint::Vivid,
            notch_colors: Gradient::Aurora,
            widgets: vec![
                Placed {
                    at: Some((-20, 40)),
                    skin: Some(Skin::Neon),
                    effect: Some(Effect::Clear),
                    ..Placed::new(Widget::Music)
                },
                Placed::new(Widget::Tasks),
            ],
            own: Own {
                note: "Line one\n\"two\" = [x]".into(),
                event_day: Some((2027, 2, 3)),
                tasks: vec![Task { text: "Water the plants".into(), done: true }],
                ..Default::default()
            },
            ..Default::default()
        };
        settings.save(&file).expect("saves");
        assert_eq!(Settings::load(&file), settings);
        // Version 0.1 had other options; they are ignored.
        std::fs::write(&file, "theme = \"noir\"\ndock_shape = \"shelf\"\nplayer_at = [1, 2]")
            .expect("writes");
        assert_eq!(Settings::load(&file), Settings { theme: ThemeId::Noir, ..Default::default() });
        let twice = "widgets = [{ kind = \"clock\" }, { kind = \"clock\", at = [1, 2] }]";
        std::fs::write(&file, twice).expect("writes");
        assert_eq!(Settings::load(&file).widgets.len(), 1);
        let mut changed = settings.clone();
        crate::setups::Setup::Neon.scene().apply(&mut changed, &[]);
        changed.save(&file).expect("saves");
        assert_eq!(Settings::load(&file), changed);
        // Version 0.3 knew nothing of effects.
        let old = "skin = \"neon\"\n[before]\ntheme = \"noir\"\ntaskbar = \"bar\"\nwallpaper = \"\"\n\
                   skin = \"card\"\nwidgets = [{ kind = \"clock\" }]";
        std::fs::write(&file, old).expect("writes");
        let old = Settings::load(&file);
        assert_eq!(
            (old.skin, old.before.map(|b| (b.theme, b.effect))),
            (Skin::Neon, Some((ThemeId::Noir, Effect::Auto)))
        );
        // Versions 0.2 to 0.4 cut the taskbar. Their looks become the panel behind it.
        for (look, mode) in [
            ("islands", TaskbarMode::Enhanced),
            ("dock", TaskbarMode::Enhanced),
            ("bar", TaskbarMode::Enhanced),
            ("windows", TaskbarMode::Native),
        ] {
            std::fs::write(&file, format!("taskbar = \"{look}\"")).expect("writes");
            assert_eq!(Settings::load(&file).taskbar, mode, "{look}");
        }
        let odd = "[own]\nevent_day = [2027, 13, 1]\ncities = [\"Atlantis\", \"Tokyo\"]";
        std::fs::write(&file, odd).expect("writes");
        let own = Settings::load(&file).own;
        assert_eq!((own.event_day, own.cities), (None, vec!["Tokyo".to_owned()]));
        std::fs::write(&file, "theme = 5").expect("writes");
        assert_eq!(Settings::load(&file), Settings::default());
        assert!(folder.join("desktop.toml.broken").exists());
        std::fs::remove_dir_all(folder).expect("cleans up");
    }

    #[test]
    fn a_new_list_keeps_the_ticks_of_known_tasks() {
        let mut own = Own::default();
        own.set_tasks("Read\n\n  Cook ");
        own.tasks[1].done = true;
        own.set_tasks("Cook\nSing");
        let list: Vec<_> = own.tasks.iter().map(|task| (task.text.as_str(), task.done)).collect();
        assert_eq!(list, [("Cook", true), ("Sing", false)]);
    }

    #[test]
    fn nothing_is_asked_online_until_someone_agrees() {
        assert!(Settings::default().own.city.is_empty());
    }

    #[test]
    fn the_dock_is_off_and_the_taskbar_untouched_until_someone_wants_it() {
        let fresh = Settings::default();
        assert_eq!((fresh.taskbar, fresh.setup_bar), (TaskbarMode::Native, SetupBar::Keep));
        assert!(!fresh.gaming && fresh.windows_changed.is_empty());
    }

    #[test]
    fn copied_texts_are_not_kept_until_someone_wants_it() {
        assert!(!Settings::default().notch_texts);
    }

    #[test]
    fn lyrics_stay_offline_until_someone_agrees() {
        assert!(!Settings::default().lyrics_online);
    }
}
