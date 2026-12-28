//! The pages with wallpapers and with widgets.

use mochi_design::tokens::{Sign, Text};
use mochi_paint::{Align, Rect};

use super::{COLUMN, EDGE, MAIN, MAST, SIZE, Stage, Studio, WIDE};
use crate::history::Thing;
use crate::menu::Choice;
use crate::player::Next;
use crate::scenes::{Collection, Scene};
use crate::settings::WidgetSize;
use crate::touch::{Action, Touch};
use crate::wallpaper::Source;
use crate::widgets::{Group, Widget};

/// Which wallpapers are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shelf {
    #[default]
    All,
    Favourites,
    Recent,
    Collection(Collection),
}

impl Shelf {
    const ALL: [(Self, &'static str); 7] = [
        (Self::All, "All"),
        (Self::Favourites, "Favourites"),
        (Self::Recent, "Used lately"),
        (Self::Collection(Collection::Architecture), Collection::Architecture.label()),
        (Self::Collection(Collection::Nature), Collection::Nature.label()),
        (Self::Collection(Collection::Sky), Collection::Sky.label()),
        (Self::Collection(Collection::Graphic), Collection::Graphic.label()),
    ];

    /// What lies on it, and fits to what was typed.
    fn scenes(self, stage: &Stage, query: &str) -> Vec<Scene> {
        let query = query.trim().to_lowercase();
        let fits = |scene: &Scene| {
            let words = format!("{} {}", scene.label(), scene.collection().label()).to_lowercase();
            query.split_whitespace().all(|word| words.contains(word))
        };
        let all: Vec<Scene> = match self {
            Self::All => Scene::ALL.into(),
            Self::Favourites => {
                Scene::ALL.into_iter().filter(|scene| stage.settings.is_favourite(*scene)).collect()
            }
            Self::Recent => {
                let recent = stage.history.recent().into_iter();
                let scenes = recent.filter_map(|entry| match entry.thing() {
                    Some(Thing::Wallpaper(scene)) => Some(scene),
                    _ => None,
                });
                scenes.collect()
            }
            Self::Collection(collection) => collection.scenes().collect(),
        };
        all.into_iter().filter(fits).collect()
    }
}

impl Studio {
    pub(super) fn wallpapers(&mut self, stage: &Stage, touch: &mut Touch) -> Next {
        let (canvas, settings, color) = (stage.canvas, stage.settings, &stage.design.theme.color);
        let source = Source::read(&settings.wallpaper);
        let used = if let Some(Source::Scene(scene)) = source { Some(scene) } else { None };
        let aspect = stage.screen.0 / stage.screen.1.max(1.0);
        let looked = self.looked.or(used);

        if self.large
            && let Some(scene) = looked
        {
            // As large as the window allows, and nothing else.
            let whole = Rect::new(0.0, MAST, SIZE.0, SIZE.1 - MAST);
            let picture = {
                let h = whole.h.min(whole.w / aspect);
                let w = h * aspect;
                Rect::new((SIZE.0 - w) / 2.0, whole.y + (whole.h - h) / 2.0, w, h)
            };
            let still = stage.design.animation == 0.0;
            let time = self.started.elapsed().as_secs_f32();
            self.mini.wallpaper(
                stage,
                picture,
                scene,
                settings.theme,
                (!still).then_some(super::mini::STILL + time),
            );
            touch.target(whole, Action::Large);
            let label = "Back";
            let back = Rect::new(picture.right() - 100.0, picture.bottom() - 58.0, 76.0, 36.0);
            touch.target(back, Action::Large);
            canvas.fill(back, 3.0, color.text);
            canvas.text(back, label, Text::Label, color.background, Align::Center);
            return if still { Next::Never } else { Next::After(scene.pace() as f32 / 1000.0) };
        }

        let mut y = stage.page("Wallpapers", "Drawn by MOCHI while you look at them, so they need no space.");
        y = stage.search(y - 8.0, &self.query, "Type to search");
        let shelves = Shelf::ALL.map(|(shelf, label)| (label, shelf == self.shelf, Action::Shelf(shelf)));
        y = stage.index(touch, y, &shelves);
        stage.button(touch, (EDGE, y), "Your film or picture…", false, Action::Choose(Choice::WallpaperFile));
        stage.button(
            touch,
            (EDGE, y + 40.0),
            "Yours from Windows",
            false,
            Action::Choose(Choice::Wallpaper(None)),
        );

        let mut y = MAST + 28.0 - self.scroll;
        let start = y;
        let mut next = Next::Never;
        let picture = Rect::new(MAIN, y, WIDE, (WIDE / aspect).min(440.0));
        if let Some(scene) = looked {
            let still = stage.design.animation == 0.0 || !stage.is_seen(picture);
            let time = self.started.elapsed().as_secs_f32();
            let moving = (!still).then_some(super::mini::STILL + time);
            if stage.is_seen(picture) {
                self.mini.wallpaper(stage, picture, scene, settings.theme, moving);
            }
            if !still {
                next = Next::After(scene.pace() as f32 / 1000.0);
            }
        } else if let Some(own) = stage.backdrop.and_then(|backdrop| backdrop.behind(picture)) {
            canvas.part(own.light, picture, picture, 0.0, 1.0);
        } else {
            canvas.fill(picture, 0.0, color.surface_sunken);
            let text = "Your Windows wallpaper is on. Choose one below to look at it here.";
            canvas.text(picture, text, Text::Body, color.text_secondary, Align::Center);
        }
        y = picture.bottom() + 16.0;
        let name = match (looked, &source) {
            (Some(scene), _) => scene.label(),
            (None, Some(_)) => "Your film or picture",
            (None, None) => "Yours from Windows",
        };
        canvas.sign(name, Sign::Section, (MAIN - 1.0, y), 380.0, color.text);
        if let Some(scene) = looked {
            let mut x = SIZE.0 - EDGE;
            let mut right = |touch: &mut Touch, label: &str, strong: bool, action: Action| {
                let w = canvas.measure(label, Text::Label).ceil() + if strong { 44.0 } else { 0.0 };
                x -= w;
                stage.button(touch, (x, y), label, strong, action);
                x -= 22.0;
            };
            if used == Some(scene) {
                right(touch, "In use", false, Action::Choose(Choice::Wallpaper(Some(scene))));
            } else {
                right(touch, "Use it", true, Action::Choose(Choice::Wallpaper(Some(scene))));
            }
            right(touch, "Larger", false, Action::Large);
            let label = if settings.is_favourite(scene) { "Not a favourite" } else { "Favourite" };
            right(touch, label, false, Action::Choose(Choice::Favourite(scene)));
        }
        y += 60.0;
        stage.rule(MAIN, y, WIDE);
        y += 20.0;
        let scenes = self.shelf.scenes(stage, &self.query);
        let gap = 16.0;
        let w = (WIDE - gap * 2.0) / 3.0;
        let h = w / aspect;
        for (index, scene) in scenes.iter().enumerate() {
            let x = MAIN + (w + gap) * (index % 3) as f32;
            let tile = Rect::new(x, y + (h + 40.0) * (index / 3) as f32, w, h);
            let hover = stage.reach(touch, Rect { h: h + 28.0, ..tile }, Action::Look(*scene));
            if stage.is_seen(tile) {
                self.mini.wallpaper(stage, tile, *scene, settings.theme, None);
                let lit =
                    hover > 0.0 || self.focus == Some(touch.targets.len() - 1) || looked == Some(*scene);
                stage.frame(tile, lit, used == Some(*scene));
                let row = Rect::new(x, tile.bottom() + 5.0, w, 22.0);
                canvas.text(row, scene.label(), Text::Label, color.text, Align::Left);
                if settings.is_favourite(*scene) {
                    canvas.text(row, "Favourite", Text::Caption, color.text_secondary, Align::Right);
                }
            }
        }
        if scenes.is_empty() {
            let text = match self.shelf {
                _ if !self.query.is_empty() => "Nothing here has this name.",
                Shelf::Favourites => "No favourites yet. Look at a wallpaper and choose \"Favourite\".",
                _ => "Nothing used yet.",
            };
            canvas.text(Rect::new(MAIN, y, WIDE, 24.0), text, Text::Body, color.text_secondary, Align::Left);
        }
        y += (h + 40.0) * scenes.len().div_ceil(3).max(1) as f32;
        self.length = y - start + 56.0;
        next
    }

    pub(super) fn widgets(&mut self, stage: &Stage, touch: &mut Touch) -> Next {
        let (canvas, settings) = (stage.canvas, stage.settings);
        let mut y = stage.page("Widgets", "Click one to put it on your desktop, or to take it away.");
        let groups = Group::ALL.map(|group| (group.label(), group == self.group, Action::Group(group)));
        y = stage.index(touch, y, &groups);
        stage.heading(EDGE, &mut y, "All of them");
        let sizes = WidgetSize::ALL
            .map(|size| (size.label(), size == settings.widget_size, Action::Choose(Choice::Size(size))));
        y = stage.options(touch, Rect::new(EDGE, y, COLUMN, 0.0), sizes.into()) + 6.0;
        stage.switch(touch, (EDGE, y), "Lock them in place", settings.widgets_locked, Choice::Lock);
        y += 40.0;
        stage.button(touch, (EDGE, y), "Tidy up", false, Action::Choose(Choice::Tidy));
        stage.button(
            touch,
            (EDGE + 90.0, y),
            "Change the look",
            false,
            Action::Section(super::Section::Widgets),
        );

        // They lie on the wallpaper, all at the same scale, so their real sizes can be seen.
        let mut kinds: Vec<Widget> = self.group.widgets().collect();
        kinds.sort_by_key(|kind| -(kind.size().1 as i32));
        let scale = 0.76;
        let gap = 18.0;
        let mut places = Vec::new();
        let (mut x, mut row, mut high) = (gap, gap, 0.0f32);
        for kind in kinds {
            let (w, h) = (kind.size().0 * scale, kind.size().1 * scale);
            if x + w > WIDE - gap && x > gap {
                (x, row, high) = (gap, row + high + 34.0, 0.0);
            }
            places.push((kind, x, row));
            (x, high) = (x + w + gap, high.max(h));
        }
        let height = (row + high + 40.0).max(SIZE.1 - MAST - 56.0);
        let top = MAST + 28.0 - self.scroll;
        let field = Rect::new(MAIN, top, WIDE, height);
        self.ground(stage, field);
        for (kind, x, dy) in places {
            let (w, h) = (kind.size().0 * scale, kind.size().1 * scale);
            let place = Rect::new(field.x + x, field.y + dy, w, h);
            let hover =
                stage.reach(touch, Rect { h: h + 26.0, ..place }, Action::Choose(Choice::Widget(kind)));
            if !stage.is_seen(Rect { h: h + 26.0, ..place }) {
                continue;
            }
            let placed = settings.widgets.iter().find(|widget| widget.kind == kind);
            self.sample(stage, field, kind, (place.x, place.y), scale);
            let lit = hover > 0.0 || self.focus == Some(touch.targets.len() - 1);
            let ink = self.field_ink(stage);
            if placed.is_some() {
                canvas.fill(Rect::new(place.x, place.bottom() + 5.0, 4.0, 16.0), 0.0, ink);
            }
            let shift = if placed.is_some() { 12.0 } else { 0.0 };
            let words = Rect::new(place.x + shift, place.bottom() + 3.0, w - shift + 10.0, 20.0);
            let label = match (lit, placed.is_some()) {
                (true, true) => "Take it away",
                (true, false) => "Put it on the desktop",
                _ => kind.label(),
            };
            canvas.text(words, label, Text::Label, ink, Align::Left);
        }
        self.length = height + 56.0;
        Next::Never
    }

    /// The wallpaper of this person, or a calm one, as the ground for samples.
    fn ground(&mut self, stage: &Stage, field: Rect) {
        let scene = self.field_scene(stage);
        // The part that can be seen is enough, however long the page is.
        let seen = Rect::new(field.x, MAST, field.w, SIZE.1 - MAST).intersect(field);
        stage.canvas.clipped(seen, || {
            let whole = Rect::new(field.x, MAST, field.w, SIZE.1 - MAST);
            self.mini.wallpaper(stage, whole, scene, stage.settings.theme, None);
        });
    }

    pub(super) fn field_scene(&self, stage: &Stage) -> Scene {
        match Source::read(&stage.settings.wallpaper) {
            Some(Source::Scene(scene)) => scene,
            _ => Scene::Room,
        }
    }

    /// Words on that ground.
    fn field_ink(&self, stage: &Stage) -> mochi_design::Color {
        let (dark, light) = self.field_scene(stage).tones(stage.design.theme.is_dark());
        super::ink_on(dark.mix(light, 0.5))
    }

    /// One widget as it looks on the desktop now. `field` is the wallpaper around it.
    pub(super) fn sample(&mut self, stage: &Stage, field: Rect, kind: Widget, at: (f32, f32), scale: f32) {
        let settings = stage.settings;
        let placed = settings.widgets.iter().find(|widget| widget.kind == kind);
        let skin = placed.and_then(|placed| placed.skin).unwrap_or(settings.skin);
        let effect = placed.and_then(|placed| placed.effect).unwrap_or(settings.effect);
        let whole = Rect::new(field.x, MAST, field.w, SIZE.1 - MAST);
        self.mini.one(stage, (kind, skin, effect), self.field_scene(stage), whole, at, scale);
    }

    /// Two or three widgets of a group on the wallpaper, for the home page.
    pub(super) fn widget_field(&mut self, stage: &Stage, field: Rect, group: Group) {
        let scene = self.field_scene(stage);
        self.mini.wallpaper(stage, field, scene, stage.settings.theme, None);
        let (scale, gap) = (0.76, 16.0);
        let (mut x, mut y, mut high) = (gap, gap, 0.0f32);
        for kind in group.widgets() {
            let (w, h) = (kind.size().0 * scale, kind.size().1 * scale);
            if x + w > field.w - gap + 1.0 {
                (x, y, high) = (gap, y + high + gap, 0.0);
            }
            // What is too high for the rest has its place on the page with all of them.
            if y + h > field.h - gap + 8.0 || x + w > field.w - gap + 1.0 {
                continue;
            }
            let (skin, effect) = (stage.settings.skin, stage.settings.effect);
            let at = (field.x + x, field.y + y);
            self.mini.one(stage, (kind, skin, effect), scene, field, at, scale);
            (x, high) = (x + w + gap, high.max(h));
        }
    }
}
