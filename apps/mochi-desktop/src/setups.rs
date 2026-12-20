//! Complete looks for the desktop: one click changes everything together.

use mochi_design::ThemeId;
use serde::{Deserialize, Serialize};

use crate::effects::Effect;
use crate::scenes::Scene;
use crate::settings::{Placed, Settings, TaskbarLook};
use crate::skins::Skin;
use crate::widgets::Widget;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setup {
    Mochi,
    Calm,
    Neon,
    Study,
    Control,
    Night,
    Glass,
    Poster,
    Dream,
}

/// Everything a setup changes. Notes, lists and other content are not part of it.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Arrangement {
    pub theme: ThemeId,
    pub taskbar: TaskbarLook,
    pub wallpaper: String,
    pub skin: Skin,
    /// Not known before version 0.4.
    #[serde(default)]
    pub effect: Effect,
    #[serde(default)]
    pub bar_effect: Effect,
    pub widgets: Vec<Placed>,
}

impl Arrangement {
    pub fn of(settings: &Settings) -> Self {
        Self {
            theme: settings.theme,
            taskbar: settings.taskbar,
            wallpaper: settings.wallpaper.clone(),
            skin: settings.skin,
            effect: settings.effect,
            bar_effect: settings.bar_effect,
            widgets: settings.widgets.clone(),
        }
    }

    fn apply(self, settings: &mut Settings) {
        settings.theme = self.theme;
        settings.taskbar = self.taskbar;
        settings.wallpaper = self.wallpaper;
        settings.skin = self.skin;
        (settings.effect, settings.bar_effect) = (self.effect, self.bar_effect);
        settings.widgets = self.widgets;
    }

    /// The same, apart from where the widgets are.
    fn resembles(&self, other: &Self) -> bool {
        let widgets = |a: &Self| a.widgets.iter().map(|w| (w.kind, w.skin, w.effect)).collect::<Vec<_>>();
        let look = |a: &Self| (a.theme, a.taskbar, a.skin, a.effect, a.bar_effect);
        look(self) == look(other) && self.wallpaper == other.wallpaper && widgets(self) == widgets(other)
    }
}

impl Setup {
    pub const ALL: [Self; 9] = [
        Self::Mochi,
        Self::Neon,
        Self::Night,
        Self::Glass,
        Self::Poster,
        Self::Dream,
        Self::Study,
        Self::Control,
        Self::Calm,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Mochi => "Soft clouds",
            Self::Calm => "Less is more",
            Self::Neon => "Neon rain",
            Self::Study => "Study desk",
            Self::Control => "Control room",
            Self::Night => "Northern night",
            Self::Glass => "Clear glass",
            Self::Poster => "Big letters",
            Self::Dream => "Candy evening",
        }
    }

    pub const fn about(self) -> &'static str {
        match self {
            Self::Mochi => "Slow clouds, weather and music",
            Self::Calm => "Only the time, over gentle waves",
            Self::Neon => "Glowing edges in a rainy city",
            Self::Study => "Tasks, timer and a note on paper",
            Self::Control => "Every reading of this PC",
            Self::Night => "Glass panels under an aurora",
            Self::Glass => "Everything shines through",
            Self::Poster => "Large type and nothing else",
            Self::Dream => "Music, colour and a sky of lights",
        }
    }

    pub fn arrangement(self) -> Arrangement {
        use Widget::*;
        let (theme, taskbar, scene, skin, widgets): (_, _, _, _, &[Widget]) = match self {
            Self::Mochi => (
                ThemeId::CloudLight,
                TaskbarLook::Islands,
                Scene::Clouds,
                Skin::Card,
                &[Today, Clock, Calendar, Weather, Music, Mochi],
            ),
            Self::Calm => (ThemeId::CottonCandy, TaskbarLook::Dock, Scene::Waves, Skin::Bare, &[Words, Kind]),
            Self::Neon => (
                ThemeId::CloudDark,
                TaskbarLook::Islands,
                Scene::Rain,
                Skin::Neon,
                &[Today, Music, Sound, System, Network, Battery, Clock],
            ),
            Self::Study => (
                ThemeId::CottonCandy,
                TaskbarLook::Islands,
                Scene::Petals,
                Skin::Paper,
                &[Tasks, Focus, Calendar, Note, Kind, Shortcuts],
            ),
            Self::Control => (
                ThemeId::Noir,
                TaskbarLook::Bar,
                Scene::Code,
                Skin::Terminal,
                &[Today, ThisPc, Processor, Network, Drives, System, World],
            ),
            Self::Night => (
                ThemeId::CloudDark,
                TaskbarLook::Islands,
                Scene::Aurora,
                Skin::Glass,
                &[Today, Moon, Countdown, Weather, Music, Progress],
            ),
            Self::Glass => (
                ThemeId::CloudLight,
                TaskbarLook::Islands,
                Scene::Waves,
                Skin::Card,
                &[Flip, Rings, Orbit, Week, Hive, Arch],
            ),
            Self::Poster => {
                (ThemeId::Noir, TaskbarLook::Dock, Scene::Snow, Skin::Bare, &[Slim, Stack, BigDay, Links])
            }
            Self::Dream => (
                ThemeId::CottonCandy,
                TaskbarLook::Islands,
                Scene::Fireflies,
                Skin::Glass,
                &[Colour, Album, YearDots, Sidebar, Ticks],
            ),
        };
        // What each look is made of suits most setups.
        let (effect, bar_effect) = match self {
            Self::Glass => (Effect::Glass, Effect::Glass),
            Self::Poster => (Effect::Auto, Effect::Clear),
            _ => (Effect::Auto, Effect::Auto),
        };
        Arrangement {
            effect,
            bar_effect,
            theme,
            taskbar,
            wallpaper: scene.slug().to_owned(),
            skin,
            widgets: widgets.iter().copied().map(Placed::new).collect(),
        }
    }

    /// Uses this setup. What the person had made before is kept for later.
    pub fn apply(self, settings: &mut Settings) {
        let now = Arrangement::of(settings);
        if !Self::ALL.iter().any(|setup| setup.arrangement().resembles(&now)) {
            settings.before = Some(now);
        }
        self.arrangement().apply(settings);
    }

    pub fn is_used(self, settings: &Settings) -> bool {
        self.arrangement().resembles(&Arrangement::of(settings))
    }
}

/// Goes back to what the person had made before the first setup.
pub fn undo(settings: &mut Settings) {
    if let Some(before) = settings.before.take() {
        before.apply(settings);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::{free_spot, notch_area};
    use mochi_paint::Rect;

    #[test]
    fn going_back_returns_the_own_arrangement_even_after_several_setups() {
        let mut settings = Settings::default();
        settings.widgets[0].at = Some((7, 9));
        settings.own.note = "mine".into();
        let mine = settings.clone();
        for setup in Setup::ALL {
            setup.apply(&mut settings);
            assert!(setup.is_used(&settings));
            // Places are filled in when the widgets are shown.
            settings.widgets.iter_mut().for_each(|w| w.at = Some((1, 2)));
        }
        assert_eq!(settings.own.note, "mine");
        undo(&mut settings);
        assert_eq!(settings, mine);
        undo(&mut settings);
        assert_eq!(settings, mine, "a second time changes nothing");
    }

    #[test]
    fn every_setup_fits_on_a_small_screen_without_overlap() {
        for setup in Setup::ALL {
            let screen = (1280.0, 720.0);
            let mut taken = vec![notch_area(screen, 1.0)];
            for widget in setup.arrangement().widgets {
                let (w, h) = widget.kind.size();
                let (x, y) = free_spot((w, h), &taken, screen);
                let spot = Rect::new(x, y, w, h);
                for other in &taken {
                    let both = spot.intersect(*other);
                    assert!(both.w <= 0.5 || both.h <= 0.5, "{setup:?} {:?}", widget.kind);
                }
                assert!(x >= 0.0 && spot.bottom() <= screen.1 - 48.0, "{setup:?} {:?}", widget.kind);
                taken.push(spot);
            }
        }
    }
}
