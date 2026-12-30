//! A whole desktop at a small size. It is drawn by the same code as the real one, with
//! the widgets, words and songs of this person, so it cannot promise anything else.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use mochi_design::prefs::Design;
use mochi_design::tokens::Text;
use mochi_design::{Color, Preferences, ThemeId};
use mochi_music::Lyrics;
use mochi_paint::{Align, Canvas, Picture, Rect};

use super::Stage;
use crate::backdrop::{Behind, Ground};
use crate::dock::{self, Dock};
use crate::effects::Effect;
use crate::media::Words;
use crate::notch::{self, Mode, Notch, Tab};
use crate::pocket::Pocket;
use crate::scenes::{Painter, Scene};
use crate::settings::{Settings, TaskbarMode, WidgetSize};
use crate::setups::{Arrangement, places};
use crate::skins::Skin;
use crate::taskbar;
use crate::touch::Touch;
use crate::verse::players::Keep as MusicKeep;
use crate::verse::stage::Why;
use crate::verse::visuals::SILENCE;
use crate::verse::words::Words as Lines;
use crate::verse::{self, Quality, Show};
use crate::widgets::{self, Keep, Panel, Widget};

/// A moment at which every scene looks good.
pub const STILL: f32 = 48.4;
/// More pictures than this are thrown away together.
const MOST: usize = 60;

pub struct Mini {
    painter: Painter,
    /// Wallpapers by scene, theme and width.
    stills: HashMap<(u8, u8, u32), Picture>,
    /// Whole desktops by number and width.
    thumbs: HashMap<(u32, u32), Picture>,
    designs: HashMap<(u8, u8), Rc<Design>>,
    pub keeps: Vec<Keep>,
    pub notch: Notch,
    /// The dock of the pictures, with its icons.
    pub icons: Option<Dock>,
    music: MusicKeep,
    lines: Lines,
    lyrics: Arc<Lyrics>,
}

impl Default for Mini {
    fn default() -> Self {
        Self {
            painter: Painter::default(),
            stills: HashMap::new(),
            thumbs: HashMap::new(),
            designs: HashMap::new(),
            keeps: Widget::ALL.map(|_| Keep::default()).into(),
            notch: Notch::settled(Mode::Closed, Tab::Home),
            icons: None,
            music: MusicKeep::default(),
            lines: Lines::default(),
            lyrics: Arc::new(verse::sample()),
        }
    }
}

impl Mini {
    pub fn forget(&mut self) {
        self.stills.clear();
        self.thumbs.clear();
        self.keeps.iter_mut().for_each(Keep::forget);
        self.notch.player.forget();
        self.icons.iter_mut().for_each(Dock::forget);
        self.music.forget();
        self.lines.forget();
        self.painter = Painter::default();
    }

    /// What was drawn small may look different now.
    pub fn refresh(&mut self) {
        self.thumbs.clear();
        self.designs.clear();
    }

    /// The colours of a theme in a look.
    pub fn design(&mut self, theme: ThemeId, skin: Skin) -> Rc<Design> {
        let made = self.designs.entry((theme as u8, skin as u8)).or_insert_with(|| {
            Rc::new(skin.design(&Preferences { theme, ..Default::default() }.resolve(true)))
        });
        made.clone()
    }

    /// A moving wallpaper that stands still, or moves if it has a `time`.
    pub fn wallpaper(&mut self, stage: &Stage, rect: Rect, scene: Scene, theme: ThemeId, time: Option<f32>) {
        let design = self.design(theme, Skin::Card);
        // Drawn as on a real screen, so that details have the right size.
        let scale = rect.w / stage.screen.0;
        let painter = &self.painter;
        let draw = |canvas: &Canvas, x: f32, y: f32, time: f32| {
            canvas.placed(x, y, scale, || {
                let size = (rect.w / scale, rect.h / scale);
                painter.draw(scene, canvas, stage.res, &design, size, time, &SILENCE);
            });
        };
        if let Some(time) = time {
            stage.canvas.clipped(rect, || draw(stage.canvas, rect.x, rect.y, time));
            return;
        }
        if self.stills.len() > MOST {
            self.stills.clear();
        }
        let key = still_key(scene, theme, rect);
        if !self.stills.contains_key(&key)
            && let Some(made) =
                stage.canvas.snapshot((rect.w, rect.h), |canvas| draw(canvas, 0.0, 0.0, STILL))
        {
            self.stills.insert(key, made);
        }
        if let Some(still) = self.stills.get(&key) {
            stage.canvas.picture(still, rect, 0.0, 1.0);
        }
    }

    /// A wallpaper that was drawn with [`Mini::wallpaper`].
    pub fn still(&self, scene: Scene, theme: ThemeId, rect: Rect) -> Option<&Picture> {
        self.stills.get(&still_key(scene, theme, rect))
    }

    /// The same as [`Mini::draw`], kept as a picture. `id` names what it shows.
    pub fn thumb(&mut self, stage: &Stage, rect: Rect, id: u32, scene: &Arrangement) {
        let key = (id, (rect.w * 4.0) as u32);
        if self.thumbs.len() > MOST {
            self.thumbs.clear();
        }
        if !self.thumbs.contains_key(&key) {
            let made = stage.canvas.snapshot((rect.w, rect.h), |canvas| {
                self.draw(&Stage { canvas, ..*stage }, Rect::new(0.0, 0.0, rect.w, rect.h), scene);
            });
            if let Some(made) = made {
                self.thumbs.insert(key, made);
            }
        }
        if let Some(thumb) = self.thumbs.get(&key) {
            stage.canvas.picture(thumb, rect, 0.0, 1.0);
        }
    }

    /// A scene as it will be on this person's screen.
    pub fn draw(&mut self, stage: &Stage, rect: Rect, scene: &Arrangement) {
        let canvas = stage.canvas;
        let wall = scene.wall(stage.number);
        let known = Scene::from_slug(wall);
        let dark = self.design(scene.theme, Skin::Card).theme.is_dark();
        let mut ground = known.map(|known| known.tones(dark));
        // The person's own film or picture is only known if it is on the desktop now.
        let own = stage.backdrop.filter(|_| known.is_none() && wall == stage.settings.wallpaper);
        let own = own.and_then(|backdrop| backdrop.behind(rect));
        if let Some(known) = known {
            self.wallpaper(stage, rect, known, scene.theme, None);
        } else if let Some(own) = &own {
            canvas.part(own.light, rect, rect, 0.0, 1.0);
        } else {
            ground = Some((Color::rgb(70, 74, 92), Color::rgb(96, 100, 120)));
            canvas.fill(rect, 0.0, Color::rgb(82, 86, 106));
            let text = if wall.is_empty() { "Your Windows wallpaper" } else { "Your film or picture" };
            canvas.text(rect, text, Text::Caption, Color::WHITE.fade(0.8), Align::Center);
        }
        let scale = rect.w / stage.screen.0;
        let free = stage.free;
        let notch = scene.notch.map_or(stage.settings.notch, |notch| notch.on);
        let notch = notch && stage.settings.notch_screen == stage.number;
        let mut taken = Vec::new();
        if notch {
            taken.push(widgets::notch_area(stage.screen, 1.0));
        }
        canvas.clipped(rect, || {
            canvas.placed(rect.x, rect.y, scale, || {
                for (placed, place, size) in places(scene, stage.number, free, &taken) {
                    self.widget(stage, scene, placed.kind, place, size, ground, own.is_some());
                    taken.push(place);
                }
                if notch {
                    self.small_notch(stage, scene);
                }
                self.overlay(stage, scene, free, &taken);
                bar(stage, free);
            });
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn widget(
        &mut self,
        stage: &Stage,
        scene: &Arrangement,
        kind: Widget,
        place: Rect,
        size: f32,
        ground: Option<(Color, Color)>,
        own: bool,
    ) {
        let placed = scene.widgets.iter().find(|widget| widget.kind == kind);
        let skin = placed.and_then(|placed| placed.skin).unwrap_or(scene.skin);
        let effect = placed.and_then(|placed| placed.effect).unwrap_or(scene.effect);
        let design = self.design(scene.theme, skin);
        let margin = widgets::MARGIN;
        // The whole screen, seen from the card.
        let whole = Rect::new(
            -place.x / size + margin,
            -place.y / size + margin,
            stage.screen.0 / size,
            stage.screen.1 / size,
        );
        let index = Widget::ALL.iter().position(|other| *other == kind).unwrap_or(0);
        let still = self.stills.iter().find(|(key, _)| {
            Scene::from_slug(scene.wall(stage.number))
                .is_some_and(|one| (key.0, key.1) == (one as u8, scene.theme as u8))
        });
        let behind = match (own, still, ground) {
            (true, ..) => stage.backdrop.and_then(|backdrop| backdrop.behind(whole)),
            (_, Some((_, still)), Some((dark, light))) => {
                Some(Behind { light: still, deep: still, ground: Ground::Between(dark, light), whole })
            }
            _ => None,
        };
        let panel = Panel { skin, effect, behind: behind.as_ref() };
        stage.canvas.placed(place.x - margin * size, place.y - margin * size, size, || {
            let touch = &mut Touch::default();
            let keep = &mut self.keeps[index];
            widgets::draw(kind, &panel, stage.canvas, stage.res, &design, stage.view, keep, touch);
        });
    }

    fn small_notch(&mut self, stage: &Stage, scene: &Arrangement) {
        let mut settings = Settings { notch_tall: false, ..stage.settings.clone() };
        if let Some(look) = scene.notch {
            (settings.notch_form, settings.notch_paint) = (look.form, look.paint);
            (settings.notch_colors, settings.notch_glow) = (look.colors, look.glow);
        }
        let x = (stage.screen.0 - notch::SIZE.0) / 2.0;
        let design = self.design(scene.theme, Skin::Card);
        self.notch.mode = Mode::Closed;
        stage.canvas.placed(x, 0.0, 1.0, || {
            let view = seen(stage, &settings);
            self.notch.draw(stage.canvas, stage.res, &design, &view, &mut Touch::default());
        });
    }

    /// One widget with its card at `at`. `whole` is the wallpaper `scene` around it.
    pub fn one(
        &mut self,
        stage: &Stage,
        (kind, skin, effect): (Widget, Skin, Effect),
        scene: Scene,
        whole: Rect,
        at: (f32, f32),
        scale: f32,
    ) {
        let theme = stage.settings.theme;
        let night = self.design(theme, Skin::Card).theme.is_dark();
        let design = self.design(theme, skin);
        let (dark, light) = scene.tones(night);
        let margin = widgets::MARGIN;
        let around = Rect::new(
            (whole.x - at.0) / scale + margin,
            (whole.y - at.1) / scale + margin,
            whole.w / scale,
            whole.h / scale,
        );
        let still = self.stills.get(&still_key(scene, theme, whole));
        let ground = Ground::Between(dark, light);
        let behind = still.map(|still| Behind { light: still, deep: still, ground, whole: around });
        let panel = Panel { skin, effect, behind: behind.as_ref() };
        let index = Widget::ALL.iter().position(|other| *other == kind).unwrap_or(0);
        let keep = &mut self.keeps[index];
        stage.canvas.placed(at.0 - margin * scale, at.1 - margin * scale, scale, || {
            let touch = &mut Touch::default();
            widgets::draw(kind, &panel, stage.canvas, stage.res, &design, stage.view, keep, touch);
        });
    }

    /// The closed and the open notch side by side.
    pub fn two_notches(&mut self, stage: &Stage, field: Rect) {
        let settings = Settings { notch_tall: false, ..stage.settings.clone() };
        let scale = 0.74;
        stage.canvas.clipped(field, || {
            for (middle, mode) in [(0.2, Mode::Closed), (0.69, Mode::Open)] {
                let x = field.x + field.w * middle - notch::SIZE.0 * scale / 2.0;
                let mut notch = Notch::settled(mode, Tab::Home);
                std::mem::swap(&mut notch.player, &mut self.notch.player);
                stage.canvas.placed(x, field.y, scale, || {
                    let view = seen(stage, &settings);
                    notch.draw(stage.canvas, stage.res, stage.design, &view, &mut Touch::default());
                });
                std::mem::swap(&mut notch.player, &mut self.notch.player);
            }
        });
    }

    /// The lower part of the screen, as `mode` leaves it.
    pub fn foot(&mut self, stage: &Stage, picture: Rect, mode: TaskbarMode) {
        let settings = stage.settings;
        let scene = scene_of(settings);
        self.wallpaper(stage, picture, scene, settings.theme, None);
        let canvas = stage.canvas;
        let scale = 0.5;
        canvas.clipped(picture, || {
            canvas.placed(picture.x, picture.y, scale, || {
                let (w, h) = (picture.w / scale, picture.h / scale);
                let bar = Rect::new(0.0, h - 48.0, w, 48.0);
                let whole = Rect::new(0.0, 0.0, w, h);
                let still = self.stills.get(&still_key(scene, settings.theme, picture));
                let (dark, light) = scene.tones(stage.design.theme.is_dark());
                let ground = Ground::Between(dark, light);
                let behind = still.map(|still| Behind { light: still, deep: still, ground, whole });
                if mode == TaskbarMode::Enhanced {
                    let style = taskbar::Style {
                        look: settings.bar_look(),
                        color: settings.bar_color,
                        solid: settings.bar_solid,
                    };
                    taskbar::draw(canvas, stage.design, bar, stage.dark, style, behind.as_ref());
                } else {
                    let own = if stage.dark { Color::rgb(28, 30, 40) } else { Color::rgb(238, 240, 246) };
                    canvas.fill(bar, 0.0, own.fade(0.86));
                }
                let ink = if stage.dark { Color::WHITE } else { Color::rgb(30, 32, 40) };
                for index in 0..6 {
                    let x = w / 2.0 - 130.0 + 44.0 * index as f32;
                    canvas.outline(Rect::new(x, bar.y + 14.0, 20.0, 20.0), 3.0, 1.5, ink.fade(0.75));
                }
                let place = Rect::new(w - 74.0, bar.y + 13.0, 62.0, 22.0);
                canvas.text(place, &stage.view.now.time, Text::Label, ink.fade(0.9), Align::Right);
                if mode == TaskbarMode::WithDock {
                    let free = Rect { h: h - 48.0, ..whole };
                    dock_on(&mut self.icons, stage, free, behind.as_ref(), dock::Place::Bottom);
                }
            });
        });
    }

    /// The dock with its own icons, on the wallpaper.
    pub fn dock(&mut self, stage: &Stage, picture: Rect) {
        let settings = stage.settings;
        let scene = scene_of(settings);
        self.wallpaper(stage, picture, scene, settings.theme, None);
        let whole = Rect::new(0.0, 0.0, picture.w, picture.h);
        let (dark, light) = scene.tones(stage.design.theme.is_dark());
        stage.canvas.placed(picture.x, picture.y, 1.0, || {
            let still = self.stills.get(&still_key(scene, settings.theme, picture));
            let ground = Ground::Between(dark, light);
            let behind = still.map(|still| Behind { light: still, deep: still, ground, whole });
            // An upright dock would not fit, so it lies down here.
            dock_on(&mut self.icons, stage, whole, behind.as_ref(), dock::Place::Floating);
        });
    }

    /// The player and the lyrics, with the song that plays or a sample.
    fn overlay(&mut self, stage: &Stage, scene: &Arrangement, free: Rect, taken: &[Rect]) {
        let options = &stage.settings.verse;
        let (on, mix, piece) = scene.music.as_ref().map_or_else(
            || (options.on, options.mix, options.piece()),
            |music| (music.on, music.mix, music.stage.as_ref()),
        );
        // Nothing would be there either while nothing plays.
        let show = on && (scene.music.is_some() || stage.view.playing.is_some());
        if !show {
            return;
        }
        let sample = verse::sample_song(9.0);
        let (playing, lyrics) = match (stage.view.playing, stage.view.words) {
            (Some(playing), Words::Found(lyrics)) => (playing, lyrics.clone()),
            (Some(playing), _) => (playing, self.lyrics.clone()),
            _ => (&sample, self.lyrics.clone()),
        };
        let design = self.design(scene.theme, Skin::Card);
        let show = Show {
            res: stage.res,
            design: &design,
            mix: &mix,
            piece,
            heard: None,
            safe: None,
            why: Why::Missing,
            wall: None,
            playing: Some(playing),
            lyrics: Some(&lyrics),
            now: playing.sung(),
            page: playing.page,
            keys: "",
            time: 0.0,
            volume: Some(crate::mixer::Volume { level: 0.6, muted: false }),
            bands: &SILENCE,
            listens: false,
            still: true,
            quality: Quality::Balanced,
            elapsed: 16.0,
        };
        show.small(stage.canvas, None, free, taken, &mut self.music, &mut self.lines);
    }
}

/// The dock with the person's own icons, somewhere in `free`.
fn dock_on(icons: &mut Option<Dock>, stage: &Stage, free: Rect, behind: Option<&Behind>, place: dock::Place) {
    let Some(dock) = icons else { return };
    let options = dock::Options { place, at: None, ..stage.settings.dock.clone() };
    let Some(spot) = dock::arrange(free, None, &options, options.items.len() + 1, 1.0) else { return };
    let window = spot.window(1.0);
    let around = behind.map(|b| Behind {
        whole: Rect { x: b.whole.x - window.x, y: b.whole.y - window.y, ..b.whole },
        ..*b
    });
    dock.stand(spot, &options);
    stage.canvas.placed(window.x, window.y, 1.0, || {
        let touch = &mut Touch::default();
        let effect = stage.settings.bar_effect;
        dock.draw(stage.canvas, stage.design, &options, effect, around.as_ref(), 1.0, touch);
    });
}

/// Names a wallpaper that is kept as a picture.
fn still_key(scene: Scene, theme: ThemeId, rect: Rect) -> (u8, u8, u32) {
    (scene as u8, theme as u8, (rect.w * 4.0) as u32 ^ ((rect.h * 4.0) as u32) << 13)
}

/// The wallpaper of the person, or a calm one if MOCHI does not know theirs.
fn scene_of(settings: &Settings) -> Scene {
    Scene::from_slug(&settings.wallpaper).unwrap_or(Scene::Room)
}

/// What the notch shows in a picture.
pub fn seen<'a>(stage: &Stage<'a>, settings: &'a Settings) -> notch::View<'a> {
    static NOTHING: std::sync::OnceLock<Pocket> = std::sync::OnceLock::new();
    static FOCUS: std::sync::OnceLock<crate::facts::Focus> = std::sync::OnceLock::new();
    let view = stage.view;
    notch::View {
        settings,
        now: view.now,
        battery: view.battery,
        focus: FOCUS.get_or_init(Default::default),
        song: view.playing.map(|playing| playing.track.title.as_str()),
        playing: view.playing,
        words: view.words,
        loudness: 0.4,
        elapsed: 0.0,
        notice: None,
        volume: None,
        apps: &[],
        pocket: NOTHING.get_or_init(Pocket::default),
        load: view.load,
        pc: view.pc,
        weather: &view.weather,
        extra: notch::Extra::default(),
    }
}

/// The taskbar of Windows. It is only there to show where it is, so it has no icons.
fn bar(stage: &Stage, free: Rect) {
    let (w, h) = stage.screen;
    let color = Color::rgb(28, 30, 40).fade(0.86);
    for part in [
        Rect::new(0.0, free.bottom(), w, h - free.bottom()),
        Rect::new(0.0, 0.0, w, free.y),
        Rect::new(0.0, free.y, free.x, free.h),
        Rect::new(free.right(), free.y, w - free.right(), free.h),
    ] {
        if part.w > 1.0 && part.h > 1.0 {
            stage.canvas.fill(part, 0.0, color);
        }
    }
}

/// The size of a widget that has one of its own, in words.
pub fn size_label(size: Option<WidgetSize>) -> &'static str {
    size.map_or("As the scene", WidgetSize::label)
}
