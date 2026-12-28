//! The first page: one desktop, large, with the name of MOCHI standing on it. Below it is
//! everything that people can put on theirs.

use mochi_design::mascot::Expression;
use mochi_design::tokens::{Sign, Text};
use mochi_design::{Color, ThemeId};
use mochi_paint::{Align, Rect};

use super::designer::{Edit, Subject, TITLE, contents};
use super::shelves::Shelf;
use super::{EDGE, MAST, Page, SIZE, Stage, Studio, ink_on};
use crate::history::{Kind, Thing};
use crate::menu::Choice;
use crate::player::Next;
use crate::scenes::{Collection, Scene};
use crate::setups::{Arrangement, Setup};
use crate::skins::Skin;
use crate::touch::{Action, Touch};
use crate::verse::{Change, Preset};
use crate::widgets::Group;

const ALL: f32 = SIZE.0 - EDGE * 2.0;
/// The large desktop.
const HERO: f32 = 752.0;
/// How high the letters stand on it.
const LETTERS: f32 = HERO * 100.0 / 478.0;
/// The words below a picture.
const CAPTION: f32 = 48.0;

/// The number of a scene among the small pictures.
fn number(subject: Subject) -> u32 {
    match subject {
        Subject::Desktop => 0,
        Subject::Setup(setup) => 1 + setup as u32,
        Subject::Mine(index) => 100 + index as u32,
    }
}

impl Studio {
    pub(super) fn home(&mut self, stage: &Stage, touch: &mut Touch) -> Next {
        self.desk.follow(stage);
        let mut y = MAST + 26.0 - self.scroll;
        let start = y;
        self.hero(stage, touch, &mut y);
        y += 56.0;
        self.featured(stage, touch, &mut y);
        y += 40.0;
        self.collections(stage, touch, &mut y);
        y += 56.0;
        self.widget_words(stage, touch, &mut y);
        y += 56.0;
        self.music_band(stage, touch, &mut y);
        y += 56.0;
        self.lately(stage, touch, &mut y);
        y += 40.0;
        stage.rule(EDGE, y, ALL);
        let text = "Everything here is also in the menu of the small cloud near the clock.";
        let row = Rect::new(EDGE, y + 10.0, ALL, 30.0);
        let color = stage.design.theme.color.text_secondary;
        stage.canvas.text(row, text, Text::Body, color, Align::Left);
        let version = concat!("MOCHI ", env!("CARGO_PKG_VERSION"));
        stage.canvas.text(row, version, Text::Body, color, Align::Right);
        self.length = y + 60.0 - start + 26.0;
        Next::Never
    }

    /// The desktop that is looked at, and what can be done with it.
    fn hero(&mut self, stage: &Stage, touch: &mut Touch, y: &mut f32) {
        let (canvas, design) = (stage.canvas, stage.design);
        let color = &design.theme.color;
        let aspect = stage.screen.0 / stage.screen.1.max(1.0);
        let board = Rect::new(EDGE, *y + LETTERS, HERO, HERO / aspect);
        let Some(draft) = self.desk.draft.clone() else { return };
        if stage.is_seen(Rect { y: *y, h: LETTERS + board.h, ..board }) {
            canvas.wordmark(
                (EDGE, *y),
                LETTERS,
                color.text,
                Some((&design.theme.mascot, Expression::Calm, 0.0)),
            );
            self.mini.draw(stage, board, &draft);
        }
        let x = board.right() + 40.0;
        let width = SIZE.0 - EDGE - x;
        let mut at = *y + LETTERS;
        let desktop = self.desk.subject == Subject::Desktop;
        let state = match (desktop, self.desk.changed) {
            (true, false) => "On your screen now",
            (_, true) => "Tried on, not in use",
            (false, false) => "A scene",
        };
        canvas.text(Rect::new(x, at, width, 20.0), state, Text::Label, color.text_secondary, Align::Left);
        at += 24.0;
        // A name in two lines rather than in small letters.
        let name = self.scene_name(stage);
        let lines = match name.split_once(' ') {
            Some((first, rest)) if canvas.measure(&name, Text::Title) * 1.5 > width => vec![first, rest],
            _ => vec![name.as_str()],
        };
        for line in lines {
            at += canvas.sign(line, TITLE, (x - 1.0, at), width, color.text).h.min(36.0);
        }
        at += 8.0;
        let about = match self.desk.subject {
            Subject::Setup(setup) => setup.about(),
            Subject::Mine(_) => "One of your own.",
            Subject::Desktop => "Choose a scene below to see it here first.",
        };
        at += canvas.paragraph(x, at, width, about, Text::Body, color.text_secondary) + 14.0;
        for (name, value) in contents(stage, &draft) {
            stage.rule(x, at, width);
            let row = Rect::new(x, at, width, 30.0);
            canvas.text(row, name, Text::Caption, color.text_secondary, Align::Left);
            let rest = Rect { x: x + 84.0, w: width - 84.0, ..row };
            canvas.text(rest, &value, Text::Body, color.text, Align::Left);
            at += 30.0;
        }
        stage.rule(x, at, width);
        at += 18.0;
        let use_it = Action::Choose(Choice::Scene(super::designer::Step::Use));
        if desktop && !self.desk.changed {
            let w = stage.button(touch, (x, at), "Change my desktop", true, Action::Page(Page::Scenes));
            if stage.settings.before.is_some() {
                stage.button(touch, (x + w + 20.0, at), "Go back", false, Action::Choose(Choice::Undo));
            }
        } else {
            let w = stage.button(touch, (x, at), "Use this", true, use_it);
            let w = w
                + 20.0
                + stage.button(touch, (x + w + 20.0, at), "Edit it", false, Action::Page(Page::Scenes));
            stage.button(
                touch,
                (x + w + 20.0, at),
                "Mine",
                false,
                Action::Draft(Edit::Open(Subject::Desktop)),
            );
        }

        // Things to try on. They change the picture above and nothing else.
        let mut at = board.bottom() + 22.0;
        canvas.text(Rect::new(EDGE, at, 200.0, 24.0), "Try it on", Text::Heading, color.text, Align::Left);
        let words = Rect::new(EDGE, at + 24.0, 170.0, 60.0);
        let text = "Only the picture changes, until you use it.";
        canvas.paragraph(words.x, words.y, words.w, text, Text::Body, color.text_secondary);
        let area = Rect::new(EDGE + 200.0, at, ALL - 200.0, 0.0);
        let edit = Action::Draft;
        let themes = ThemeId::ALL.map(|t| (t.label(), t == draft.theme, edit(Edit::Theme(t))));
        at = stage.options(touch, area, themes.into());
        let skins = Skin::ALL.map(|s| (s.label(), s == draft.skin, edit(Edit::Skin(s))));
        at = stage.options(touch, Rect { y: at, ..area }, skins.into()) + 6.0;
        let now = Scene::from_slug(&draft.wallpaper);
        let gap = 6.0;
        let w = (area.w + gap) / Scene::ALL.len() as f32 - gap;
        for (index, scene) in Scene::ALL.into_iter().enumerate() {
            let tile = Rect::new(area.x + (w + gap) * index as f32, at, w, 40.0);
            let hover = stage.reach(touch, tile, edit(Edit::Wallpaper(Some(scene))));
            if stage.is_seen(tile) {
                self.mini.wallpaper(stage, tile, scene, draft.theme, None);
                stage.frame(
                    tile,
                    hover > 0.0 || self.focus == Some(touch.targets.len() - 1),
                    now == Some(scene),
                );
            }
        }
        *y = at + 40.0;
    }

    /// A row of one large and two small desktops. The large one changes sides.
    fn featured(&mut self, stage: &Stage, touch: &mut Touch, y: &mut f32) {
        let color = &stage.design.theme.color;
        stage.canvas.sign("Whole desktops", Sign::Page, (EDGE - 2.0, *y), ALL, color.text);
        let row = Rect::new(EDGE, *y + 20.0, ALL, 24.0);
        let text = "Each one is made of your own widgets, on your own screen";
        stage.canvas.text(row, text, Text::Body, color.text_secondary, Align::Right);
        *y += 76.0;
        let aspect = stage.screen.0 / stage.screen.1.max(1.0);
        let gap = 20.0;
        // Two small ones with their words are as high as the large one with its words.
        let large = (ALL - gap + CAPTION * aspect / 2.0) / 1.5;
        let small = ALL - gap - large;
        let height = large / aspect + CAPTION;
        let mut all: Vec<Subject> = Setup::ALL.into_iter().map(Subject::Setup).collect();
        all.extend((0..stage.scenes.len().min(5)).map(Subject::Mine));
        for (index, group) in all.chunks(3).enumerate() {
            let left = index % 2 == 0;
            let big_x = if left { EDGE } else { EDGE + small + gap };
            let small_x = if left { EDGE + large + gap } else { EDGE };
            for (place, subject) in group.iter().enumerate() {
                let (x, w, dy) = match place {
                    0 => (big_x, large, 0.0),
                    1 => (small_x, small, 0.0),
                    _ => (small_x, small, height / 2.0),
                };
                self.one_desktop(stage, touch, Rect::new(x, *y + dy, w, w / aspect), *subject);
            }
            if group.len() == 1 {
                self.make_your_own(stage, touch, Rect::new(small_x, *y, small, height - CAPTION));
            }
            *y += height + 14.0;
        }
    }

    fn one_desktop(&mut self, stage: &Stage, touch: &mut Touch, picture: Rect, subject: Subject) {
        let color = &stage.design.theme.color;
        let whole = Rect { h: picture.h + CAPTION - 8.0, ..picture };
        let hover = stage.reach(touch, whole, Action::Draft(Edit::Open(subject)));
        if !stage.is_seen(whole) {
            return;
        }
        let lit = hover > 0.0 || self.focus == Some(touch.targets.len() - 1);
        let (scene, label, about, on) = match subject {
            Subject::Setup(setup) => {
                (setup.scene(), setup.label(), setup.about(), setup.is_used(stage.settings))
            }
            Subject::Mine(index) => {
                let Some(file) = stage.scenes.get(index) else { return };
                let used = file.scene.resembles(&Arrangement::of(stage.settings));
                (file.scene.clone(), file.name.as_str(), "One of your own", used)
            }
            Subject::Desktop => return,
        };
        self.mini.thumb(stage, picture, number(subject), &scene);
        stage.frame(picture, lit, on);
        let row = Rect::new(picture.x, picture.bottom() + 6.0, picture.w, 20.0);
        stage.canvas.text(row, label, Text::Heading, color.text, Align::Left);
        let row = Rect { y: row.y + 19.0, ..row };
        stage.canvas.text(row, about, Text::Caption, color.text_secondary, Align::Left);
    }

    fn make_your_own(&mut self, stage: &Stage, touch: &mut Touch, area: Rect) {
        let color = &stage.design.theme.color;
        let mut y = area.y;
        stage.rule(area.x, y, area.w);
        y += 14.0;
        for line in ["Or make", "your own"] {
            y += stage.canvas.sign(line, Sign::Page, (area.x - 2.0, y), area.w, color.text).h.min(52.0);
        }
        y += 14.0;
        let text =
            "Start from your desktop as it is. Drag things around, take steps back, and give it a name.";
        y += stage.canvas.paragraph(area.x, y, area.w - 20.0, text, Text::Body, color.text_secondary) + 18.0;
        stage.button(touch, (area.x, y), "Open the designer", true, Action::Page(Page::Scenes));
    }

    fn collections(&mut self, stage: &Stage, touch: &mut Touch, y: &mut f32) {
        let (canvas, color) = (stage.canvas, &stage.design.theme.color);
        let gap = 20.0;
        // Of different heights, standing on one line.
        let widths = [330.0, 226.0, 296.0, 232.0];
        let heights = [250.0, 330.0, 200.0, 290.0];
        let foot = *y + 330.0;
        canvas.sign("Walls", Sign::Page, (EDGE - 2.0, *y), 320.0, color.text);
        let mut x = EDGE;
        let theme = stage.settings.theme;
        for (index, collection) in Collection::ALL.into_iter().enumerate() {
            let picture = Rect::new(x, foot - heights[index], widths[index], heights[index]);
            let whole = Rect { h: picture.h + CAPTION, ..picture };
            let hover = stage.reach(touch, whole, Action::Shelf(Shelf::Collection(collection)));
            if stage.is_seen(whole) {
                if let Some(scene) = collection.scenes().next() {
                    self.mini.wallpaper(stage, picture, scene, theme, None);
                }
                stage.frame(picture, hover > 0.0 || self.focus == Some(touch.targets.len() - 1), false);
                let row = Rect::new(x, foot + 6.0, picture.w, 20.0);
                canvas.text(row, collection.label(), Text::Heading, color.text, Align::Left);
                let row = Rect { y: row.y + 19.0, ..row };
                canvas.text(row, collection.about(), Text::Caption, color.text_secondary, Align::Left);
            }
            x += widths[index] + gap;
        }
        *y = foot + CAPTION;
    }

    /// The groups of widgets as words. Beside them is what the pointer is on.
    fn widget_words(&mut self, stage: &Stage, touch: &mut Touch, y: &mut f32) {
        let (canvas, color) = (stage.canvas, &stage.design.theme.color);
        let row = 58.0;
        let list = 520.0;
        let top = *y;
        let mut shown = self.group;
        for (index, group) in Group::ALL.into_iter().enumerate() {
            let rect = Rect::new(EDGE, top + row * index as f32, list, row);
            stage.rule(EDGE, rect.y, list);
            let hover = stage.reach(touch, rect, Action::Widgets(group));
            let on = hover > 0.0 || self.focus == Some(touch.targets.len() - 1);
            if on {
                shown = group;
            }
            let shift = if on { 14.0 } else { 0.0 };
            canvas.sign(group.label(), Sign::Section, (EDGE - 1.0 + shift, rect.y + 11.0), 400.0, color.text);
            let count = format!("{} widgets", group.widgets().count());
            canvas.text(rect, &count, Text::Body, color.text_secondary, Align::Right);
        }
        stage.rule(EDGE, top + row * 5.0, list);
        let field = Rect::new(EDGE + list + 40.0, top, ALL - list - 40.0, row * 5.0 + 1.0);
        if stage.is_seen(field) {
            self.widget_field(stage, field, shown);
        }
        *y = top + row * 5.0;
    }

    /// MusicVerse names its themes in their own letters.
    fn music_band(&mut self, stage: &Stage, touch: &mut Touch, y: &mut f32) {
        let canvas = stage.canvas;
        let band = Rect::new(0.0, *y, SIZE.0, 336.0);
        *y = band.bottom();
        let ground = Color::rgb(16, 17, 24);
        let ink = ink_on(ground);
        canvas.fill(band, 0.0, ground);
        let mut at = band.y + 30.0;
        for line in ["Words,", "in time"] {
            at += canvas.sign(line, Sign::Poster, (EDGE - 3.0, at), 420.0, ink).h.min(88.0);
        }
        at += 14.0;
        let says = match stage.view.playing {
            Some(playing) => format!("Playing now: {}", playing.track.title),
            None => "Lyrics on your desktop, exactly when they are sung.".to_owned(),
        };
        canvas.text(Rect::new(EDGE, at, 400.0, 22.0), &says, Text::Body, ink.fade(0.75), Align::Left);
        at += 34.0;
        let open = Rect::new(EDGE, at, 156.0, 40.0);
        let hover = stage.reach(touch, open, Action::Page(Page::Music));
        canvas.fill(open, 3.0, ink.fade(1.0 - 0.12 * hover));
        canvas.text(open, "Open MusicVerse", Text::Label, ground, Align::Center);
        let on = stage.settings.verse.on;
        let label = if on { "Switch it off" } else { "Switch it on" };
        let rest = Rect::new(open.right() + 24.0, at, canvas.measure(label, Text::Label), 40.0);
        let hover = stage.reach(touch, rest, Action::Choose(Choice::Music(Change::On)));
        canvas.text(rest, label, Text::Label, ink, Align::Left);
        canvas.fill(Rect::new(rest.x, at + 31.0, rest.w, 1.0 + hover), 0.0, ink.fade(0.6));

        let (left, wide) = (EDGE + 460.0, (ALL - 460.0) / Preset::ALL.len().div_ceil(6) as f32);
        for (index, preset) in Preset::ALL.iter().enumerate() {
            let (column, line) = ((index / 6) as f32, (index % 6) as f32);
            let rect = Rect::new(left + wide * column, band.y + 30.0 + 46.0 * line, wide - 20.0, 46.0);
            let mix = preset.mix();
            let hover = stage.reach(touch, rect, Action::Choose(Choice::Music(Change::Preset(*preset))));
            let used = stage.settings.verse.uses(&mix, None);
            if used {
                canvas.fill(Rect::new(rect.x - 2.0, rect.y + 10.0, 4.0, 26.0), 0.0, ink);
            }
            stage.specimen(
                rect,
                preset.label(),
                &mix,
                ink.fade(if used { 1.0 } else { 0.62 + 0.38 * hover }),
            );
        }
    }

    /// What was used last, and when something was changed.
    fn lately(&mut self, stage: &Stage, touch: &mut Touch, y: &mut f32) {
        let (canvas, color) = (stage.canvas, &stage.design.theme.color);
        let (left, right, half) = (EDGE, EDGE + 612.0, 532.0);
        canvas.sign("Again", Sign::Section, (left - 1.0, *y), half, color.text);
        canvas.sign("Lately", Sign::Section, (right - 1.0, *y), half, color.text);
        let top = *y + 50.0;
        let recent = stage.history.recent();
        let mut a = top;
        for entry in recent.iter().take(6) {
            // Own scenes are found by their name, if they still exist.
            let (action, picture) = match entry.thing() {
                Some(Thing::Setup(setup)) => {
                    let subject = Subject::Setup(setup);
                    (Action::Draft(Edit::Open(subject)), Some((number(subject), setup.scene())))
                }
                Some(Thing::Wallpaper(scene)) => (Action::Choose(Choice::Wallpaper(Some(scene))), None),
                Some(Thing::Widget(widget)) => (Action::Widgets(widget.group()), None),
                Some(Thing::Look(skin)) => (Action::Choose(Choice::Skin(skin)), None),
                Some(Thing::Music(preset)) => (Action::Choose(Choice::Music(Change::Preset(preset))), None),
                None => {
                    let index = stage.scenes.iter().position(|scene| scene.name == entry.value);
                    let Some(index) = index.filter(|_| entry.kind == Kind::Mine) else { continue };
                    let subject = Subject::Mine(index);
                    (
                        Action::Draft(Edit::Open(subject)),
                        Some((number(subject), stage.scenes[index].scene.clone())),
                    )
                }
            };
            let row = Rect::new(left, a, half, 58.0);
            stage.rule(left, a, half);
            let hover = stage.reach(touch, row, action);
            if stage.is_seen(row) {
                let tile = Rect::new(left, a + 8.0, 70.0, 42.0);
                match (entry.thing(), picture) {
                    (_, Some((id, scene))) => self.mini.thumb(stage, tile, id, &scene),
                    (Some(Thing::Wallpaper(scene)), _) => {
                        self.mini.wallpaper(stage, tile, scene, stage.settings.theme, None);
                    }
                    _ => {
                        canvas.fill(tile, 0.0, color.surface_sunken);
                        let first: String = entry.label().chars().take(2).collect();
                        canvas.text(tile, &first, Text::Title, color.text, Align::Center);
                    }
                }
                let words = Rect::new(left + 86.0, a + 8.0, half - 170.0, 22.0);
                canvas.text(words, entry.label(), Text::Heading, color.text, Align::Left);
                let below = Rect { y: words.y + 21.0, h: 18.0, ..words };
                canvas.text(below, entry.about(), Text::Caption, color.text_secondary, Align::Left);
                canvas.text(row, "Open", Text::Label, color.text.fade(hover), Align::Right);
            }
            a += 58.0;
        }
        if recent.is_empty() {
            let text = if stage.settings.remember {
                "Nothing yet. What you use will be here, to find it again."
            } else {
                "MOCHI does not remember what you use. You can change that in Settings, Privacy."
            };
            a += canvas.paragraph(left, a, half - 60.0, text, Text::Body, color.text_secondary);
        }

        let mut b = top;
        stage.rule(right, b, half);
        // Two weeks, one column for each day, as high as there were changes.
        let days = stage.history.days::<14>(stage.view.now);
        let most = days.iter().copied().max().unwrap_or(0).max(4) as f32;
        let sum: usize = days.iter().sum();
        let step = half / 14.0;
        for (index, count) in days.iter().enumerate() {
            let x = right + step * index as f32;
            let h = (44.0 * *count as f32 / most).max(1.5);
            let ink =
                if index == 13 { color.accent } else { color.text.fade(if *count > 0 { 0.8 } else { 0.25 }) };
            canvas.fill(Rect::new(x, b + 62.0 - h, step - 6.0, h), 0.0, ink);
        }
        let row = Rect::new(right, b + 66.0, half, 20.0);
        let changes = if sum == 1 { "change" } else { "changes" };
        canvas.text(row, "Two weeks ago", Text::Caption, color.text_secondary, Align::Left);
        canvas.text(
            row,
            &format!("{sum} {changes} in 14 days"),
            Text::Caption,
            color.text_secondary,
            Align::Center,
        );
        canvas.text(row, "Today", Text::Caption, color.text_secondary, Align::Right);
        b += 96.0;
        for entry in stage.history.entries.iter().take(7) {
            stage.rule(right, b, half);
            let row = Rect::new(right, b, half, 30.0);
            canvas.text(row, &entry.when(stage.view.now), Text::Caption, color.text_secondary, Align::Left);
            let words = Rect { x: right + 130.0, w: half - 230.0, ..row };
            canvas.text(words, entry.label(), Text::Body, color.text, Align::Left);
            canvas.text(row, entry.about(), Text::Caption, color.text_secondary, Align::Right);
            b += 30.0;
        }
        if !stage.history.entries.is_empty() {
            b += 6.0;
            stage.button(touch, (right, b), "Clear this list", false, Action::Choose(Choice::ClearHistory));
            b += 40.0;
        }
        *y = a.max(b);
    }
}
