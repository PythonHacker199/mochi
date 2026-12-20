//! The gallery: a window to choose setups, wallpapers, widgets and looks.
//!
//! The menu of the small icon offers the same choices for screen readers.

use std::rc::Rc;
use std::time::Instant;

use mochi_design::icons::Icon;
use mochi_design::mascot::Expression;
use mochi_design::prefs::{Design, IconStyle};
use mochi_design::tokens::{Elevation, Text};
use mochi_design::{Color, Preferences, ThemeId};
use mochi_paint::{Align, Canvas, Picture, Rect, Resources};

use crate::menu::Choice;
use crate::player::Next;
use crate::scenes::{Painter, Scene};
use crate::settings::{Settings, TaskbarLook, WidgetSize};
use crate::setups::Setup;
use crate::skins::Skin;
use crate::touch::{Action, Touch};
use crate::wallpaper::Source;
use crate::widgets::{self, Keep, View, Widget};

/// The inside of the window, in DIPs.
pub const SIZE: (f32, f32) = (1000.0, 690.0);

const SIDE: f32 = 196.0;
const EDGE: f32 = 28.0;
/// A moment at which every scene looks good.
const STILL: f32 = 48.4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Setups,
    Wallpapers,
    Widgets,
    Look,
}

impl Page {
    const ALL: [(Self, &'static str, Icon); 4] = [
        (Self::Setups, "Setups", Icon::Grid),
        (Self::Wallpapers, "Wallpapers", Icon::Image),
        (Self::Widgets, "Widgets", Icon::Controls),
        (Self::Look, "Look", Icon::Palette),
    ];
}

/// What a key press leads to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Tab {
        back: bool,
    },
    /// Arrow keys, as a direction.
    Arrow(f32, f32),
}

/// The target a key leads to. Arrows go to the nearest one in their direction.
pub fn step(targets: &[(Rect, Action)], from: Option<usize>, key: Key) -> Option<usize> {
    let count = targets.len();
    let Some(from) = from.filter(|from| *from < count) else { return (count > 0).then_some(0) };
    match key {
        Key::Tab { back } => Some((from + if back { count - 1 } else { 1 }) % count),
        Key::Arrow(dx, dy) => {
            let middle = |rect: Rect| (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
            let (x, y) = middle(targets[from].0);
            let distance = |index: usize| {
                let (tx, ty) = middle(targets[index].0);
                let (along, across) = ((tx - x) * dx + (ty - y) * dy, (tx - x) * dy + (ty - y) * dx);
                (along > 4.0).then(|| along + across.abs() * 2.5)
            };
            let best = (0..count).filter_map(|index| Some((index, distance(index)?)));
            best.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(index, _)| index).or(Some(from))
        }
    }
}

pub struct Studio {
    pub page: Page,
    /// The target that has the keyboard.
    pub focus: Option<usize>,
    keeps: Vec<Keep>,
    /// Colours for the picture of each setup.
    designs: Vec<Design>,
    painter: Painter,
    /// Scenes that stand still now, and the widgets of each setup.
    stills: [Option<Picture>; Scene::ALL.len()],
    desktops: [Option<Picture>; Setup::ALL.len()],
    started: Instant,
}

impl Default for Studio {
    fn default() -> Self {
        let design = |setup: &Setup| {
            let arrangement = setup.arrangement();
            let base = Preferences { theme: arrangement.theme, ..Default::default() }.resolve(true);
            arrangement.skin.design(&base)
        };
        Self {
            page: Page::default(),
            focus: None,
            keeps: Widget::ALL.map(|_| Keep::default()).into(),
            designs: Setup::ALL.iter().map(design).collect(),
            painter: Painter::default(),
            stills: Default::default(),
            desktops: Default::default(),
            started: Instant::now(),
        }
    }
}

/// What is needed to draw the window.
pub struct Stage<'a> {
    pub canvas: &'a Canvas<'a>,
    pub res: &'a Resources,
    pub design: &'a Design,
    pub looks: &'a [Rc<Design>],
    pub settings: &'a Settings,
    pub view: &'a View<'a>,
}

impl Studio {
    /// The graphics device is gone.
    pub fn forget(&mut self) {
        self.keeps.iter_mut().for_each(Keep::forget);
        self.painter = Painter::default();
        self.refresh();
    }

    /// Something that is shown has changed, so pictures of it are out of date.
    pub fn refresh(&mut self) {
        (self.stills, self.desktops) = Default::default();
    }

    pub fn draw(&mut self, stage: &Stage, touch: &mut Touch) -> Next {
        touch.targets.clear();
        let (canvas, color) = (stage.canvas, &stage.design.theme.color);
        canvas.clear(color.background);
        stage.side(self.page, touch);
        let area = Rect::new(SIDE + EDGE, 84.0, SIZE.0 - SIDE - EDGE * 2.0, SIZE.1 - 84.0 - 20.0);
        let mut moving = false;
        match self.page {
            Page::Setups => {
                stage.title("Setups", "One click changes everything. Your notes and lists stay.");
                moving = self.setups(stage, area, touch);
            }
            Page::Wallpapers => {
                stage.title("Live wallpapers", "They rest while a window covers them or the screen is off.");
                moving = self.wallpapers(stage, area, touch);
            }
            Page::Widgets => {
                stage.title(
                    "Widgets",
                    "Click to add or remove. Drag them on the desktop; right-click for more.",
                );
                self.widgets(stage, area, touch);
            }
            Page::Look => {
                stage.title("Look", "One look for all widgets. Right-click a widget to give it its own.");
                self.look(stage, area, touch);
            }
        }
        if let Some((rect, _)) = self.focus.and_then(|focus| touch.targets.get(focus)) {
            canvas.outline(rect.inset(-4.0), 16.0, 2.5, color.focus);
        }
        if moving && stage.design.animation > 0.0 { Next::After(0.033) } else { Next::Never }
    }

    /// Whether a target should show that it can be used now.
    fn is_lit(&self, touch: &Touch, rect: Rect) -> bool {
        touch.pointer.is_some_and(|(x, y)| rect.contains(x, y)) || self.focus == Some(touch.targets.len() - 1)
    }

    fn setups(&mut self, stage: &Stage, area: Rect, touch: &mut Touch) -> bool {
        let mut moving = false;
        let (w, h) = ((area.w - 36.0) / 3.0, 180.0);
        for (index, setup) in Setup::ALL.into_iter().enumerate() {
            let x = area.x + (w + 18.0) * (index % 3) as f32;
            let tile = Rect::new(x, area.y + (h + 22.0) * (index / 3) as f32, w, h);
            touch.target(tile, Action::Choose(Choice::Setup(setup)));
            let lit = self.is_lit(touch, tile);
            let picture = Rect { h: w * 0.5625, ..tile };
            let time = if lit { STILL + self.started.elapsed().as_secs_f32() } else { STILL };
            moving |= lit;
            let design = &self.designs[index];
            if let Some(scene) = Scene::from_slug(&setup.arrangement().wallpaper) {
                let still = &mut self.stills[index];
                scenery(&self.painter, stage, scene, design, picture, lit.then_some(time), still);
            }
            let widgets = &mut self.desktops[index];
            if widgets.is_none() {
                *widgets = stage.canvas.snapshot((picture.w, picture.h), |canvas| {
                    desktop(&Stage { canvas, ..*stage }, setup, design, picture.w);
                });
            }
            if let Some(widgets) = widgets {
                stage.canvas.picture(widgets, picture, 12.0, 1.0);
            }
            stage.frame(picture, lit, setup.is_used(stage.settings));
            stage.caption(tile, picture, setup.label(), setup.about());
        }
        if stage.settings.before.is_some() {
            let y = area.y + (h + 22.0) * 2.0 + 6.0;
            stage.chip(touch, (area.x, y), "Back to my own setup", false, Choice::Undo);
        }
        moving
    }

    fn wallpapers(&mut self, stage: &Stage, area: Rect, touch: &mut Touch) -> bool {
        let source = Source::read(&stage.settings.wallpaper);
        let mut moving = false;
        let (w, h) = ((area.w - 48.0) / 4.0, 132.0);
        let mut tiles: Vec<(Option<Scene>, &str, bool, Choice)> = Scene::ALL
            .into_iter()
            .map(|scene| {
                let on = source == Some(Source::Scene(scene));
                (Some(scene), scene.label(), on, Choice::Wallpaper(Some(scene)))
            })
            .collect();
        let file = matches!(source, Some(Source::Video(_) | Source::Picture(_)));
        tiles.push((None, "Your film or picture…", file, Choice::WallpaperFile));
        tiles.push((None, "Your Windows wallpaper", source.is_none(), Choice::Wallpaper(None)));
        for (index, (scene, label, on, choice)) in tiles.into_iter().enumerate() {
            let x = area.x + (w + 16.0) * (index % 4) as f32;
            let tile = Rect::new(x, area.y + (h + 14.0) * (index / 4) as f32, w, h);
            touch.target(tile, Action::Choose(choice));
            let lit = self.is_lit(touch, tile);
            let picture = Rect { h: w * 0.5625, ..tile };
            if let Some(scene) = scene {
                let time = if lit { STILL + self.started.elapsed().as_secs_f32() } else { STILL };
                moving |= lit;
                let still = &mut self.stills[index];
                scenery(&self.painter, stage, scene, stage.design, picture, lit.then_some(time), still);
            } else {
                let (color, icon) = (&stage.design.theme.color, [Icon::Plus, Icon::Image][index % 2]);
                stage.canvas.fill(picture, 12.0, color.surface_sunken);
                let (x, y) = (picture.x + picture.w / 2.0, picture.y + picture.h / 2.0);
                stage.canvas.icon(icon, x, y, 28.0, color.text_secondary, color.accent, stage.design.icons);
            }
            stage.frame(picture, lit, on);
            stage.caption(tile, picture, label, "");
        }
        let y = area.y + (h + 14.0) * 3.0 + 10.0;
        let on = stage.settings.wallpaper_on_battery;
        stage.switch(touch, (area.x, y), "Keep moving on battery", on, Choice::OnBattery);
        moving
    }

    fn widgets(&mut self, stage: &Stage, area: Rect, touch: &mut Touch) {
        let (w, h) = ((area.w - 48.0) / 5.0, 108.0);
        for (index, kind) in Widget::ALL.into_iter().enumerate() {
            let x = area.x + (w + 12.0) * (index % 5) as f32;
            let tile = Rect::new(x, area.y + (h + 7.0) * (index / 5) as f32, w, h);
            let placed = stage.settings.widgets.iter().find(|placed| placed.kind == kind);
            touch.target(tile, Action::Choose(Choice::Widget(kind)));
            let lit = self.is_lit(touch, tile);
            let picture = Rect { h: 84.0, ..tile };
            let skin = placed.and_then(|placed| placed.skin).unwrap_or(stage.settings.skin);
            self.sample(stage, picture, kind, skin);
            stage.frame(picture, lit, placed.is_some());
            stage.caption(tile, picture, kind.label(), "");
        }
    }

    /// A widget in the middle of a small coloured field.
    fn sample(&mut self, stage: &Stage, picture: Rect, kind: Widget, skin: Skin) {
        // Both light and dark panels stand out from this.
        let stops = [(0.0, Color::rgb(112, 136, 196)), (1.0, Color::rgb(150, 122, 186))];
        stage.canvas.gradient(
            picture,
            12.0,
            &stops,
            (picture.x, picture.y),
            (picture.right(), picture.bottom()),
        );
        let (w, h) = kind.size();
        let scale = ((picture.w - 16.0) / w).min((picture.h - 14.0) / h);
        let at = (picture.x + (picture.w - w * scale) / 2.0, picture.y + (picture.h - h * scale) / 2.0);
        let look = Skin::ALL.iter().position(|other| *other == skin).unwrap_or(0);
        let keep = Widget::ALL.iter().position(|other| *other == kind).unwrap_or(0);
        small(stage, kind, skin, &stage.looks[look], at, scale, &mut self.keeps[keep]);
    }

    fn look(&mut self, stage: &Stage, area: Rect, touch: &mut Touch) {
        let settings = stage.settings;
        let mut y = area.y;
        stage.heading(area.x, &mut y, "Widgets");
        let (w, h) = ((area.w - 32.0) / 3.0, 118.0);
        for (index, skin) in Skin::ALL.into_iter().enumerate() {
            let x = area.x + (w + 16.0) * (index % 3) as f32;
            let tile = Rect::new(x, y + (h + 8.0) * (index / 3) as f32, w, h);
            touch.target(tile, Action::Choose(Choice::Skin(skin)));
            let lit = self.is_lit(touch, tile);
            let picture = Rect { h: 92.0, ..tile };
            self.sample(stage, picture, Widget::Today, skin);
            stage.frame(picture, lit, skin == settings.skin);
            stage.caption(tile, picture, skin.label(), "");
        }
        y += (h + 8.0) * 2.0 + 6.0;
        let row = |touch: &mut Touch, y: &mut f32, title: &str, chips: Vec<(&str, bool, Choice)>| {
            stage.heading(area.x, y, title);
            let mut x = area.x;
            for (label, on, choice) in chips {
                x += stage.chip(touch, (x, *y), label, on, choice) + 10.0;
            }
            *y += 48.0;
        };
        let themes = ThemeId::ALL.map(|theme| (theme.label(), theme == settings.theme, Choice::Theme(theme)));
        row(touch, &mut y, "Theme", themes.into());
        let bars = TaskbarLook::ALL.map(|look| (look.label(), look == settings.taskbar, Choice::Look(look)));
        row(touch, &mut y, "Taskbar", bars.into());
        let sizes =
            WidgetSize::ALL.map(|size| (size.label(), size == settings.widget_size, Choice::Size(size)));
        row(touch, &mut y, "Widget size", sizes.into());
        let wide = stage.switch(touch, (area.x, y), "Show the notch", settings.notch, Choice::Notch);
        let place = (area.x + wide + 30.0, y);
        stage.switch(touch, place, "Lock widgets in place", settings.widgets_locked, Choice::Lock);
    }
}

fn ink_on(color: Color) -> Color {
    if color.luminance() > 0.3 { Color::BLACK } else { Color::WHITE }
}

/// A scene, moving if it has a `time`.
fn scenery(
    painter: &Painter,
    stage: &Stage,
    scene: Scene,
    design: &Design,
    picture: Rect,
    time: Option<f32>,
    still: &mut Option<Picture>,
) {
    // Drawn as on a screen that is 540 high, so details are not too fine.
    let scale = picture.h / 540.0;
    let draw = |canvas: &Canvas, x: f32, y: f32, time: f32| {
        let bands = std::array::from_fn(|i| {
            let wave = (time * 2.2 + i as f32 * 0.55).sin() * (time * 1.3 + i as f32 * 0.21).cos();
            0.15 + 0.6 * wave.abs() / (1.0 + i as f32 * 0.03)
        });
        canvas.placed(x, y, scale, || {
            painter.draw(scene, canvas, stage.res, design, (picture.w / scale, 540.0), time, &bands);
        });
    };
    if let Some(time) = time {
        stage.canvas.masked(picture, 12.0, || draw(stage.canvas, picture.x, picture.y, time));
        return;
    }
    if still.is_none() {
        *still = stage.canvas.snapshot((picture.w, picture.h), |canvas| draw(canvas, 0.0, 0.0, STILL));
    }
    if let Some(still) = still {
        stage.canvas.picture(still, picture, 12.0, 1.0);
    }
}

/// The notch and the widgets of a setup on a small screen.
fn desktop(stage: &Stage, setup: Setup, design: &Design, width: f32) {
    let arrangement = setup.arrangement();
    let screen = (1440.0, 810.0);
    let scale = width / screen.0;
    let mut taken = vec![widgets::notch_area(screen, 1.0)];
    for placed in arrangement.widgets {
        let size = placed.kind.size();
        let (x, y) = widgets::free_spot(size, &taken, screen);
        taken.push(Rect::new(x, y, size.0, size.1));
        let at = (x * scale, y * scale);
        small(stage, placed.kind, arrangement.skin, design, at, scale, &mut Keep::default());
    }
    stage.canvas.fill(Rect::new(width / 2.0 - 16.0, -3.0, 32.0, 8.0), 3.0, Color::BLACK);
}

/// Draws a widget with its top-left corner at `at`. It cannot be clicked.
fn small(
    stage: &Stage,
    kind: Widget,
    skin: Skin,
    design: &Design,
    at: (f32, f32),
    scale: f32,
    keep: &mut Keep,
) {
    let margin = widgets::MARGIN * scale;
    stage.canvas.placed(at.0 - margin, at.1 - margin, scale, || {
        let touch = &mut Touch::default();
        widgets::draw(kind, skin, stage.canvas, stage.res, design, stage.view, keep, touch);
    });
}

impl Stage<'_> {
    fn side(&self, page: Page, touch: &mut Touch) {
        let (canvas, color) = (self.canvas, &self.design.theme.color);
        canvas.fill(Rect::new(0.0, 0.0, SIDE, SIZE.1), 0.0, color.surface);
        canvas.mascot(20.0, 20.0, 46.0, Expression::Calm, 0.0, &self.design.theme.mascot);
        canvas.text(Rect::new(76.0, 24.0, 110.0, 30.0), "MOCHI", Text::Title, color.text, Align::Left);
        for (index, (to, label, icon)) in Page::ALL.into_iter().enumerate() {
            let row = Rect::new(12.0, 84.0 + 46.0 * index as f32, SIDE - 24.0, 40.0);
            let state = touch.target(row, Action::Page(to));
            let fill = if to == page { color.accent.fade(0.45) } else { color.text.fade(0.07 * state.hover) };
            canvas.fill(row, 12.0, fill);
            let y = row.y + row.h / 2.0;
            canvas.icon(icon, row.x + 22.0, y, 20.0, color.text, color.accent, self.design.icons);
            let words = Rect { x: row.x + 44.0, w: row.w - 50.0, ..row };
            canvas.text(words, label, Text::Label, color.text, Align::Left);
        }
        let note = "All of this is also in the menu of the small cloud near the clock.";
        let (x, width) = (20.0, SIDE - 36.0);
        let height = canvas.text_height(note, Text::Caption, width);
        canvas.paragraph(x, SIZE.1 - height - 20.0, width, note, Text::Caption, color.text_secondary);
    }

    fn title(&self, title: &str, about: &str) {
        let (x, w) = (SIDE + EDGE, SIZE.0 - SIDE - EDGE * 2.0);
        let color = &self.design.theme.color;
        self.canvas.text(Rect::new(x, 18.0, w, 30.0), title, Text::Title, color.text, Align::Left);
        self.canvas.text(Rect::new(x, 48.0, w, 20.0), about, Text::Body, color.text_secondary, Align::Left);
    }

    fn heading(&self, x: f32, y: &mut f32, text: &str) {
        let color = self.design.theme.color.text;
        self.canvas.text(Rect::new(x, *y, 400.0, 20.0), text, Text::Label, color, Align::Left);
        *y += 26.0;
    }

    /// The edge of a picture, and a tick if it is in use.
    fn frame(&self, picture: Rect, lit: bool, on: bool) {
        let color = &self.design.theme.color;
        let strong = self.design.accent_ink;
        if on {
            self.canvas.outline(picture.inset(-2.0), 14.0, 3.0, strong);
            let (x, y) = (picture.right() - 13.0, picture.y + 13.0);
            self.canvas.circle(x, y, 10.0, strong);
            let ink = ink_on(strong);
            self.canvas.icon(Icon::Check, x, y, 14.0, ink, ink, IconStyle::Line);
        } else {
            let (width, ink) = if lit { (2.0, strong) } else { (1.0, color.border) };
            self.canvas.outline(picture, 12.0, width, ink);
        }
    }

    fn caption(&self, tile: Rect, picture: Rect, label: &str, about: &str) {
        let color = &self.design.theme.color;
        let row = Rect { y: picture.bottom() + 5.0, h: 18.0, ..tile };
        self.canvas.text(row, label, Text::Label, color.text, Align::Left);
        let below = Rect { y: row.y + 19.0, ..row };
        self.canvas.text(below, about, Text::Caption, color.text_secondary, Align::Left);
    }

    /// A rounded button with words. Returns its width.
    fn chip(&self, touch: &mut Touch, (x, y): (f32, f32), label: &str, on: bool, choice: Choice) -> f32 {
        let color = &self.design.theme.color;
        let rect = Rect::new(x, y, self.canvas.measure(label, Text::Label) + 30.0, 34.0);
        let state = touch.target(rect, Action::Choose(choice));
        if on {
            self.canvas.fill(rect, 17.0, color.accent);
            self.canvas.text(rect, label, Text::Label, self.design.on_accent, Align::Center);
        } else {
            self.canvas.shadow(rect, 17.0, Elevation::Resting, color.shadow);
            self.canvas.fill(rect, 17.0, color.surface_raised.mix(color.text, 0.06 * state.hover));
            self.canvas.outline(rect, 17.0, 1.0, color.border_strong);
            self.canvas.text(rect, label, Text::Label, color.text, Align::Center);
        }
        rect.w
    }

    /// An on/off switch with words behind it. Returns its width.
    fn switch(&self, touch: &mut Touch, (x, y): (f32, f32), label: &str, on: bool, choice: Choice) -> f32 {
        let color = &self.design.theme.color;
        let rect = Rect::new(x, y, self.canvas.measure(label, Text::Label) + 60.0, 30.0);
        touch.target(rect, Action::Choose(choice));
        let track = Rect::new(x, y + 4.0, 40.0, 22.0);
        let (fill, knob, at) = if on {
            (self.design.accent_ink, ink_on(self.design.accent_ink), track.right() - 11.0)
        } else {
            (color.surface_sunken, color.border_strong, track.x + 11.0)
        };
        self.canvas.fill(track, 11.0, fill);
        if !on {
            self.canvas.outline(track, 11.0, 1.2, color.border_strong);
        }
        self.canvas.circle(at, track.y + 11.0, 7.5, knob);
        let words = Rect { x: x + 52.0, w: rect.w - 50.0, ..rect };
        self.canvas.text(words, label, Text::Label, color.text, Align::Left);
        rect.w
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_reach_every_target_and_arrows_go_where_they_point() {
        let at = |x: f32, y: f32| (Rect::new(x, y, 80.0, 40.0), Action::OpenNotch);
        let grid = [at(0.0, 0.0), at(100.0, 0.0), at(0.0, 60.0), at(100.0, 60.0)];
        assert_eq!(step(&grid, None, Key::Tab { back: false }), Some(0));
        assert_eq!(step(&grid, Some(3), Key::Tab { back: false }), Some(0));
        assert_eq!(step(&grid, Some(0), Key::Tab { back: true }), Some(3));
        assert_eq!(step(&grid, Some(0), Key::Arrow(1.0, 0.0)), Some(1));
        assert_eq!(step(&grid, Some(1), Key::Arrow(0.0, 1.0)), Some(3));
        assert_eq!(step(&grid, Some(3), Key::Arrow(-1.0, 0.0)), Some(2));
        assert_eq!(step(&grid, Some(2), Key::Arrow(0.0, 1.0)), Some(2), "nothing is further down");
        assert_eq!(step(&[], None, Key::Arrow(0.0, 1.0)), None);
    }
}
