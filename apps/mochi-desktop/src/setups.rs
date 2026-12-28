//! Scenes: everything that makes a desktop, changed together.
//!
//! A scene is real settings and nothing else. It never holds what people wrote, which
//! apps they use, or a path on their PC, and it never touches the taskbar without
//! permission. What was there before can always come back.

use std::path::{Path, PathBuf};

use mochi_design::ThemeId;
use mochi_paint::Rect;
use serde::{Deserialize, Serialize};

use crate::colors::Gradient;
use crate::dock::{Hiding, Place};
use crate::effects::Effect;
use crate::layout::nearest_free;
use crate::notch::{Form, Paint};
use crate::scenes::Scene;
use crate::settings::{Placed, Settings, TaskbarMode, Wall, WidgetSize};
use crate::skins::Skin;
use crate::verse::Mix;
use crate::verse::piece::Piece;
use crate::widgets::{GAP, Widget, free_spot_in};

/// How the notch looks in a scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct NotchLook {
    pub on: bool,
    pub form: Form,
    pub paint: Paint,
    pub colors: Gradient,
    pub glow: bool,
}

impl NotchLook {
    pub fn of(settings: &Settings) -> Self {
        Self {
            on: settings.notch,
            form: settings.notch_form,
            paint: settings.notch_paint,
            colors: settings.notch_colors,
            glow: settings.notch_glow,
        }
    }
}

/// MusicVerse in a scene. Whether MOCHI may listen is never part of it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct MusicLook {
    pub on: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub player_moved: Option<(i32, i32)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lyrics_moved: Option<(i32, i32)>,
    pub mix: Mix,
    /// A composition instead of the mix.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<Piece>,
}

/// The dock in a scene, without what is in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct DockLook {
    pub place: Place,
    pub hiding: Hiding,
    pub size: WidgetSize,
}

impl DockLook {
    pub fn of(settings: &Settings) -> Self {
        let dock = &settings.dock;
        Self { place: dock.place, hiding: dock.hiding, size: dock.size }
    }
}

/// Everything a scene changes. What is missing stays as it is.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Arrangement {
    pub theme: ThemeId,
    /// Missing if the scene left the taskbar alone, and then going back does too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taskbar: Option<TaskbarMode>,
    pub wallpaper: String,
    pub skin: Skin,
    /// Not known before version 0.4.
    #[serde(default)]
    pub effect: Effect,
    #[serde(default)]
    pub bar_effect: Effect,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<WidgetSize>,
    // Tables come after plain values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notch: Option<NotchLook>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub music: Option<MusicLook>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dock: Option<DockLook>,
    pub widgets: Vec<Placed>,
    /// Wallpapers of other screens. Missing if the scene says nothing about them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub walls: Option<Vec<Wall>>,
}

/// The room for widgets on one screen, in pixels, and the pixels for each DIP.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    /// `None` for the main one.
    pub screen: Option<u8>,
    pub free: Rect,
    pub scale: f32,
}

impl Arrangement {
    pub fn of(settings: &Settings) -> Self {
        let verse = &settings.verse;
        Self {
            theme: settings.theme,
            taskbar: Some(settings.taskbar),
            wallpaper: settings.wallpaper.clone(),
            skin: settings.skin,
            effect: settings.effect,
            bar_effect: settings.bar_effect,
            size: Some(settings.widget_size),
            notch: Some(NotchLook::of(settings)),
            music: Some(MusicLook {
                on: verse.on,
                player_moved: verse.player_moved,
                lyrics_moved: verse.lyrics_moved,
                mix: verse.mix,
                stage: verse.piece().cloned(),
            }),
            dock: Some(DockLook::of(settings)),
            widgets: settings.widgets.clone(),
            walls: Some(settings.walls.clone()),
        }
    }

    /// Writes it into the settings. Nothing else decides what a scene changes.
    fn put(self, settings: &mut Settings) {
        settings.theme = self.theme;
        // The taskbar and the dock beside it are only touched if the person allows it.
        if let Some(mode) = self.taskbar {
            (settings.taskbar, settings.bar_effect) = (mode, self.bar_effect);
            if let Some(dock) = self.dock {
                (settings.dock.place, settings.dock.hiding, settings.dock.size) =
                    (dock.place, dock.hiding, dock.size);
            }
        }
        settings.wallpaper = self.wallpaper;
        settings.skin = self.skin;
        settings.effect = self.effect;
        settings.widget_size = self.size.unwrap_or(settings.widget_size);
        if let Some(notch) = self.notch {
            settings.notch = notch.on;
            (settings.notch_form, settings.notch_paint) = (notch.form, notch.paint);
            (settings.notch_colors, settings.notch_glow) = (notch.colors, notch.glow);
        }
        if let Some(music) = self.music {
            let verse = &mut settings.verse;
            (verse.on, verse.mix) = (music.on, music.mix);
            // One that is not in the scene is only put aside.
            verse.staged = music.stage.is_some();
            verse.stage = music.stage.or(verse.stage.take());
            (verse.player_moved, verse.lyrics_moved) = (music.player_moved, music.lyrics_moved);
        }
        settings.widgets = self.widgets;
        if let Some(walls) = self.walls {
            settings.walls = walls;
        }
    }

    /// The same desktop, apart from where the widgets are and what is at the taskbar.
    pub fn resembles(&self, other: &Self) -> bool {
        let widgets = |a: &Self| {
            let mut all: Vec<_> =
                a.widgets.iter().map(|w| (w.kind as u8, w.skin, w.effect, w.size)).collect();
            all.sort_by_key(|one| one.0);
            all
        };
        let look = |a: &Self| (a.theme, a.skin, a.effect);
        look(self) == look(other) && self.wallpaper == other.wallpaper && widgets(self) == widgets(other)
    }

    /// Uses this scene. What the person had made is kept for later, unless it was only
    /// another one of the `known` scenes.
    pub fn apply(&self, settings: &mut Settings, known: &[Self]) {
        let now = Self::of(settings);
        let preset = Setup::ALL.iter().any(|setup| setup.scene().resembles(&now));
        if !preset && !known.iter().any(|scene| scene.resembles(&now)) {
            settings.before = Some(now);
        }
        let wanted = settings.setup_bar.mode();
        if let Some(before) = &mut settings.before
            && wanted.is_none()
            && settings.taskbar == before.taskbar.unwrap_or(settings.taskbar)
        {
            before.taskbar = None;
        }
        Self { taskbar: wanted, ..self.clone() }.put(settings);
    }

    /// With places that fit on any screen, and without anything that belongs to this PC.
    /// Widgets on a screen that is not among the `rooms` keep the place they have.
    pub fn portable(&self, rooms: &[Room]) -> Self {
        let mut scene = self.clone();
        let all = scene.size.unwrap_or_default();
        for widget in &mut scene.widgets {
            let room = rooms.iter().find(|room| room.screen == widget.screen);
            if let Some((room, (x, y))) = room.zip(widget.at) {
                widget.at = None;
                let (free, (w, h)) = (room.free, widget.kind.size());
                let scale = room.scale * widget.scale(all);
                let part = |at: i32, from: f32, room: f32| {
                    (((at as f32 - from) / room.max(1.0)).clamp(0.0, 1.0) * 10_000.0).round() as u16
                };
                widget.spot =
                    Some((part(x, free.x, free.w - w * scale), part(y, free.y, free.h - h * scale)));
            }
        }
        if let Some(music) = &mut scene.music {
            (music.player_moved, music.lyrics_moved) = (None, None);
        }
        scene.taskbar = None;
        scene
    }

    /// The wallpaper of one screen, or of the main one for `None`.
    pub fn wall(&self, screen: Option<u8>) -> &str {
        let own = self.walls.iter().flatten().find(|wall| Some(wall.screen) == screen);
        own.map_or(&self.wallpaper, |wall| &wall.wallpaper)
    }

    /// Whether the wallpaper is a film or picture from this PC.
    pub fn has_own_wallpaper(&self) -> bool {
        !self.wallpaper.is_empty() && Scene::from_slug(&self.wallpaper).is_none()
    }

    /// A file can hold anything.
    fn tame(&mut self) {
        let mut seen = Vec::new();
        self.widgets.retain(|widget| {
            let new = !seen.contains(&widget.kind);
            seen.push(widget.kind);
            new
        });
        for widget in &mut self.widgets {
            widget.at = None;
            widget.spot = widget.spot.map(|(x, y)| (x.min(10_000), y.min(10_000)));
        }
        if let Some(music) = &mut self.music {
            music.mix.tame();
            music.stage.iter_mut().for_each(Piece::tame);
        }
        self.taskbar = None;
    }
}

/// Where the widgets of a scene are in `free`, in its units, and how large. Anything that
/// has no room is left out. The desktop follows the same rules.
pub fn places(
    scene: &Arrangement,
    screen: Option<u8>,
    free: Rect,
    taken: &[Rect],
) -> Vec<(Placed, Rect, f32)> {
    let mut taken = taken.to_vec();
    let mut found = Vec::new();
    for widget in scene.widgets.iter().filter(|widget| widget.screen == screen) {
        let scale = widget.scale(scene.size.unwrap_or_default());
        let (w, h) = widget.kind.size();
        let card = Rect::new(0.0, 0.0, w * scale, h * scale);
        let spot = match widget.spot {
            Some((x, y)) => {
                let part = |v: u16, room: f32| room * f32::from(v) / 10_000.0;
                let (x, y) = (free.x + part(x, free.w - card.w), free.y + part(y, free.h - card.h));
                nearest_free(Rect { x, y, ..card }, &taken, free, GAP)
            }
            None => free_spot_in((card.w, card.h), &taken, free),
        };
        if let Some((x, y)) = spot {
            taken.push(Rect { x, y, ..card });
            found.push((*widget, Rect { x, y, ..card }, scale));
        }
    }
    found
}

/// Goes back to what the person had made before the first scene.
pub fn undo(settings: &mut Settings) {
    if let Some(before) = settings.before.take() {
        before.put(settings);
    }
}

/// The scenes that come with MOCHI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setup {
    Architect,
    Clouds,
    Midnight,
    Studio,
    Mono,
    Analog,
    Neon,
    Nature,
    Data,
    Type,
}

impl Setup {
    pub const ALL: [Self; 10] = [
        Self::Architect,
        Self::Midnight,
        Self::Clouds,
        Self::Studio,
        Self::Type,
        Self::Mono,
        Self::Nature,
        Self::Analog,
        Self::Neon,
        Self::Data,
    ];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Architect => "architectural-minimal",
            Self::Clouds => "soft-clouds",
            Self::Midnight => "midnight-editorial",
            Self::Studio => "creative-studio",
            Self::Mono => "monochrome-desk",
            Self::Analog => "analog-workspace",
            Self::Neon => "neon-city",
            Self::Nature => "nature-immersion",
            Self::Data => "data-observatory",
            Self::Type => "typography-first",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Architect => "Architectural Minimal",
            Self::Clouds => "Soft Clouds",
            Self::Midnight => "Midnight Editorial",
            Self::Studio => "Creative Studio",
            Self::Mono => "Monochrome Desk",
            Self::Analog => "Analog Workspace",
            Self::Neon => "Neon City",
            Self::Nature => "Nature Immersion",
            Self::Data => "Data Observatory",
            Self::Type => "Typography First",
        }
    }

    pub const fn about(self) -> &'static str {
        match self {
            Self::Architect => "White walls, one clock, and a lot of nothing.",
            Self::Clouds => "Slow clouds, the weather, and Mochi in the corner.",
            Self::Midnight => "A late page: the day in large type under the stars.",
            Self::Studio => "Tasks, a cover and your folders on a poster grid.",
            Self::Mono => "Greys only. Time, month and focus.",
            Self::Analog => "Paper, ink and a clock with hands.",
            Self::Neon => "Lit signs over a city at dusk.",
            Self::Nature => "Northern lights, the moon, and a clock to read from afar.",
            Self::Data => "Every reading of this PC in one place.",
            Self::Type => "Letters as large as the screen allows.",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|setup| setup.slug() == slug)
    }

    pub fn scene(self) -> Arrangement {
        use Widget::*;
        use WidgetSize::{Large, Medium, Small};
        type Spot = (Widget, u16, u16, WidgetSize);
        // Places in hundredths of the free room.
        let (theme, wallpaper, skin, effect, widgets): (_, _, _, _, &[Spot]) = match self {
            Self::Architect => (
                ThemeId::CloudLight,
                Scene::Court,
                Skin::Bare,
                Effect::Auto,
                &[(Slim, 3, 96, Large), (Week, 97, 4, Small)],
            ),
            Self::Clouds => (
                ThemeId::CloudLight,
                Scene::Clouds,
                Skin::Card,
                Effect::Auto,
                &[
                    (Today, 98, 3, Medium),
                    (Weather, 98, 27, Medium),
                    (Music, 98, 51, Medium),
                    (Mochi, 98, 96, Medium),
                    (Month, 73, 3, Medium),
                ],
            ),
            Self::Midnight => (
                ThemeId::Noir,
                Scene::Stars,
                Skin::Page,
                Effect::Auto,
                &[
                    (BigDay, 3, 6, Large),
                    (Words, 3, 94, Medium),
                    (Moon, 97, 94, Medium),
                    (Kind, 97, 6, Medium),
                ],
            ),
            Self::Studio => (
                ThemeId::CottonCandy,
                Scene::Grid,
                Skin::Page,
                Effect::Auto,
                &[
                    (Tasks, 97, 4, Medium),
                    (Album, 97, 78, Medium),
                    (Colour, 3, 4, Medium),
                    (Links, 3, 94, Medium),
                    (Progress, 72, 4, Medium),
                ],
            ),
            Self::Mono => (
                ThemeId::Noir,
                Scene::Room,
                Skin::Card,
                Effect::Opaque,
                &[
                    (Clock, 97, 4, Large),
                    (Month, 97, 62, Medium),
                    (Focus, 72, 98, Medium),
                    (System, 97, 98, Small),
                ],
            ),
            Self::Analog => (
                ThemeId::CloudLight,
                Scene::Petals,
                Skin::Paper,
                Effect::Auto,
                &[
                    (Tasks, 97, 5, Medium),
                    (Clock, 72, 5, Medium),
                    (Calendar, 72, 32, Medium),
                    (Note, 97, 96, Medium),
                    (Flip, 97, 68, Medium),
                ],
            ),
            Self::Neon => (
                ThemeId::CloudDark,
                Scene::Dusk,
                Skin::Neon,
                Effect::Auto,
                &[
                    (Today, 97, 4, Medium),
                    (Sound, 97, 28, Medium),
                    (Music, 97, 52, Medium),
                    (System, 3, 4, Medium),
                    (Network, 3, 28, Medium),
                ],
            ),
            Self::Nature => (
                ThemeId::CloudDark,
                Scene::Aurora,
                Skin::Bare,
                Effect::Auto,
                &[(Slim, 97, 5, Medium), (Weather, 97, 33, Medium), (Moon, 97, 60, Medium)],
            ),
            Self::Data => (
                ThemeId::Noir,
                Scene::Code,
                Skin::Terminal,
                Effect::Auto,
                &[
                    (Today, 98, 3, Medium),
                    (Processor, 98, 27, Medium),
                    (Network, 98, 51, Medium),
                    (Drives, 98, 76, Medium),
                    (ThisPc, 73, 3, Medium),
                    (System, 73, 27, Medium),
                    (World, 73, 51, Medium),
                ],
            ),
            Self::Type => (
                ThemeId::CloudLight,
                Scene::Letters,
                Skin::Bare,
                Effect::Auto,
                &[(Stack, 97, 5, Medium), (Spaced, 4, 6, Large), (Words, 97, 60, Medium)],
            ),
        };
        let notch = NotchLook {
            on: true,
            form: if matches!(self, Self::Architect | Self::Mono) { Form::Island } else { Form::Notch },
            paint: Paint::Black,
            colors: match self {
                Self::Neon => Gradient::Candy,
                Self::Nature => Gradient::Aurora,
                Self::Midnight | Self::Mono | Self::Data => Gradient::Moonlight,
                _ => Gradient::Theme,
            },
            glow: self == Self::Neon,
        };
        Arrangement {
            theme,
            taskbar: None,
            wallpaper: wallpaper.slug().to_owned(),
            skin,
            effect,
            bar_effect: Effect::Auto,
            size: Some(Medium),
            notch: Some(notch),
            // Whoever has set up the music wants to keep it. The designer can add it.
            music: None,
            dock: None,
            walls: None,
            widgets: widgets
                .iter()
                .map(|(kind, x, y, size)| Placed {
                    spot: Some((x * 100, y * 100)),
                    size: (*size != Medium).then_some(*size),
                    ..Placed::new(*kind)
                })
                .collect(),
        }
    }

    pub fn is_used(self, settings: &Settings) -> bool {
        self.scene().resembles(&Arrangement::of(settings))
    }
}

/// A scene in a file, to keep it or to give it to somebody.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct SceneFile {
    pub name: String,
    pub scene: Arrangement,
}

/// Larger files are something else.
const LARGEST: u64 = 64 * 1024;
const LONGEST_NAME: usize = 40;
/// So many own scenes are listed.
const MOST: usize = 40;

/// A name that can be shown in one row.
pub fn tidy_name(name: &str) -> String {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    name.chars().filter(|c| !c.is_control()).take(LONGEST_NAME).collect()
}

impl SceneFile {
    pub fn read(file: &Path) -> Result<Self, String> {
        let size = std::fs::metadata(file).map_err(|error| error.to_string())?.len();
        if size > LARGEST {
            return Err("It is too large for a scene.".into());
        }
        let text = std::fs::read_to_string(file).map_err(|error| error.to_string())?;
        let mut found: Self = toml::from_str(&text).map_err(|error| error.message().to_owned())?;
        found.scene.tame();
        found.name = tidy_name(&found.name);
        if found.name.is_empty() { Err("It has no name.".into()) } else { Ok(found) }
    }

    pub fn text(&self) -> std::io::Result<String> {
        toml::to_string(self).map_err(std::io::Error::other)
    }

    /// For somebody else: a path on this PC says something about its owner, and would lead
    /// nowhere on another one.
    pub fn for_others(&self) -> Self {
        let mut file = self.clone();
        if file.scene.has_own_wallpaper() {
            file.scene.wallpaper = String::new();
        }
        // Other people have other screens.
        file.scene.walls = None;
        file.scene.widgets.iter_mut().for_each(|widget| (widget.screen, widget.at) = (None, None));
        file
    }

    /// Writes it into `folder`. One with the same name is replaced.
    pub fn write(&self, folder: &Path) -> std::io::Result<PathBuf> {
        std::fs::create_dir_all(folder)?;
        let name: String = self.name.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
        let file = folder.join(format!("scene-{name}.toml"));
        std::fs::write(&file, self.text()?)?;
        Ok(file)
    }
}

/// The person's own scenes, by name.
pub fn mine(folder: &Path) -> Vec<(PathBuf, SceneFile)> {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
    let files = files.filter(|file| file.extension().is_some_and(|kind| kind == "toml"));
    let mut found: Vec<_> =
        files.filter_map(|file| Some((file.clone(), SceneFile::read(&file).ok()?))).collect();
    found.sort_by_key(|(_, scene)| scene.name.to_lowercase());
    found.truncate(MOST);
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SetupBar;
    use crate::verse::Preset;

    #[test]
    fn going_back_returns_the_own_arrangement_even_after_several_scenes() {
        for (bar, mode) in [
            (SetupBar::Keep, TaskbarMode::Native),
            (SetupBar::Enhance, TaskbarMode::Enhanced),
            (SetupBar::Dock, TaskbarMode::WithDock),
        ] {
            let mut settings = Settings { setup_bar: bar, bar_effect: Effect::Opaque, ..Default::default() };
            settings.widgets[0].at = Some((7, 9));
            settings.own.note = "mine".into();
            settings.verse.use_mix(Preset::CosmicDrift.mix());
            settings.verse.lyrics_moved = Some((3, 4));
            let mine = settings.clone();
            for setup in Setup::ALL {
                setup.scene().apply(&mut settings, &[]);
                assert!(setup.is_used(&settings));
                assert_eq!(settings.taskbar, mode, "{bar:?}");
                assert_eq!(settings.verse, mine.verse, "music is not touched");
                // Places are filled in when the widgets are shown.
                settings.widgets.iter_mut().for_each(|w| w.at = Some((1, 2)));
            }
            assert_eq!(settings.own.note, "mine");
            undo(&mut settings);
            assert_eq!(settings, mine);
            undo(&mut settings);
            assert_eq!(settings, mine, "a second time changes nothing");
        }
    }

    #[test]
    fn a_scene_and_the_way_back_leave_the_taskbar_alone_unless_allowed() {
        let mut settings = Settings { taskbar: TaskbarMode::WithDock, ..Default::default() };
        let place = settings.dock.place;
        let mut scene = Setup::Neon.scene();
        scene.taskbar = Some(TaskbarMode::Native);
        scene.dock = Some(DockLook { place: Place::Left, hiding: Hiding::Always, size: WidgetSize::Large });
        scene.apply(&mut settings, &[]);
        assert_eq!((settings.taskbar, settings.dock.place), (TaskbarMode::WithDock, place));
        // Chosen by hand later, so going back must not undo it.
        settings.taskbar = TaskbarMode::Enhanced;
        undo(&mut settings);
        assert_eq!(settings.taskbar, TaskbarMode::Enhanced);
        // With permission it counts, and the apps in the dock stay.
        settings.setup_bar = SetupBar::Dock;
        let items = settings.dock.items.clone();
        scene.apply(&mut settings, &[]);
        assert_eq!((settings.taskbar, settings.dock.place), (TaskbarMode::WithDock, Place::Left));
        assert_eq!(settings.dock.items, items);
    }

    #[test]
    fn own_scenes_survive_a_file_and_tell_nothing_about_this_pc() {
        let folder = std::env::temp_dir().join(format!("mochi-scenes-{}", std::process::id()));
        let mut settings = Settings { wallpaper: r"C:\Users\somebody\film.mp4".into(), ..Default::default() };
        settings.dock.items = vec!["C:\\secret.exe".into()];
        settings.widgets[1].at = Some((1400, 40));
        settings.widgets[1].size = Some(WidgetSize::Large);
        settings.widgets[2].screen = Some(2);
        settings.widgets[2].at = Some((-900, 40));
        settings.walls = vec![Wall { screen: 2, wallpaper: r"D:\somebody\else.png".into() }];
        let free = Rect::new(0.0, 0.0, 1920.0, 1140.0);
        let left = Rect::new(-1920.0, 0.0, 1920.0, 1080.0);
        let rooms =
            [Room { screen: None, free, scale: 1.25 }, Room { screen: Some(2), free: left, scale: 1.0 }];
        let scene = Arrangement::of(&settings).portable(&rooms);
        assert!(scene.widgets[2].spot.is_some_and(|(x, _)| (5000..7000).contains(&x)), "on its own screen");
        let file = SceneFile { name: "My / desk".into(), scene };
        let place = file.write(&folder).expect("writes");
        let read = SceneFile::read(&place).expect("reads");
        assert_eq!(read, file);
        assert_eq!(read.scene.widgets[1].at, None);
        assert!(read.scene.widgets[1].spot.is_some_and(|(x, y)| x > 8000 && y < 600));
        assert_eq!(mine(&folder).len(), 1);
        let text = file.for_others().text().expect("text");
        assert!(!text.contains("somebody") && !text.contains("secret"), "{text}");
        for (index, setup) in Setup::ALL.into_iter().enumerate() {
            let file = SceneFile { name: format!("{index}"), scene: setup.scene() };
            assert_eq!(SceneFile::read(&file.write(&folder).expect("writes")), Ok(file));
            assert_eq!(Setup::from_slug(setup.slug()), Some(setup));
        }
        let odd = folder.join("odd.toml");
        for text in ["", "name = \"x\"", "name = \"\"\n[scene]", "\u{0}"] {
            std::fs::write(&odd, text).expect("writes");
            assert!(SceneFile::read(&odd).is_err(), "{text:?}");
        }
        let _ = std::fs::remove_dir_all(folder);
    }

    /// The places are kept on common screens, and nothing lies on anything else.
    #[test]
    fn every_scene_fits_on_small_and_large_screens_without_overlap() {
        for (w, h) in [(1280.0, 672.0), (1536.0, 912.0), (1920.0, 1032.0), (2560.0, 1392.0)] {
            let free = Rect::new(0.0, 0.0, w, h);
            for setup in Setup::ALL {
                let scene = setup.scene();
                let mut taken = vec![crate::widgets::notch_area((w, h), 1.0)];
                for widget in &scene.widgets {
                    let scale = widget.scale(WidgetSize::Medium);
                    let (cw, ch) = (widget.kind.size().0 * scale, widget.kind.size().1 * scale);
                    let (sx, sy) = widget.spot.expect("has a place");
                    let x = (w - cw) * f32::from(sx) / 10_000.0;
                    let y = (h - ch) * f32::from(sy) / 10_000.0;
                    let place = nearest_free(Rect::new(x, y, cw, ch), &taken, free, 16.0);
                    let (px, py) = place.unwrap_or_else(|| panic!("{setup:?} {:?} on {w}", widget.kind));
                    if w > 1500.0 {
                        let far = (px - x).hypot(py - y);
                        assert!(far < 60.0, "{setup:?} {:?} on {w}: moved by {far}", widget.kind);
                    }
                    taken.push(Rect::new(px, py, cw, ch));
                }
            }
        }
    }
}
