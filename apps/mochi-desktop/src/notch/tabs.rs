//! The pages of the open notch.

use mochi_paint::Lettering;

use super::home::on_for;
use super::*;
use crate::brain::Kind;
use crate::pc::bytes;
use crate::pocket::{Body, Clip, Filter, icon};

/// The row of signs at the top.
pub const STRIP: f32 = 46.0;
/// How many copied things and tasks are seen at once.
pub const CLIPS: usize = 5;
pub const TASKS: usize = 4;
const CLIP: f32 = 40.0;
const TASK: f32 = 28.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    /// Everything at once.
    #[default]
    Home,
    Music,
    Focus,
    Copied,
    Shelf,
    Sound,
    Pc,
}

impl Tab {
    pub const ALL: [Self; 7] =
        [Self::Home, Self::Music, Self::Focus, Self::Copied, Self::Shelf, Self::Sound, Self::Pc];

    /// Among all of them, from the left.
    pub fn place(self) -> usize {
        Self::ALL.iter().position(|tab| *tab == self).unwrap_or(0)
    }

    const fn icon(self) -> Icon {
        match self {
            Self::Home => Icon::Grid,
            Self::Music => Icon::Music,
            Self::Sound => Icon::Speaker,
            Self::Shelf => Icon::Folder,
            Self::Copied => Icon::Copy,
            Self::Focus => Icon::Clock,
            Self::Pc => Icon::Chart,
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Home => "Now",
            Self::Music => "Music",
            Self::Sound => "Sound",
            Self::Shelf => "Shelf",
            Self::Copied => "Copied",
            Self::Focus => "Focus",
            Self::Pc => "This PC",
        }
    }

    /// Below the row of signs.
    pub fn height(self, view: &View, pages: &Pages) -> f32 {
        match self {
            Self::Home => home::HEIGHT,
            Self::Music if view.playing.is_none() => 132.0,
            Self::Music if view.settings.notch_tall => 416.0,
            Self::Music => 224.0,
            Self::Sound => 88.0 + 36.0 * view.apps.len().max(1) as f32,
            Self::Shelf => match view.pocket.files.len() {
                0 => 136.0,
                1..=4 => 122.0,
                _ => 200.0,
            },
            Self::Copied if asks(view) => 156.0,
            Self::Copied => {
                let rows = view.pocket.found(pages.filter, &pages.query).len().clamp(2, CLIPS);
                84.0 + CLIP * rows as f32
            }
            Self::Focus => 214.0,
            Self::Pc => 194.0,
        }
    }
}

/// Nothing is kept until the person agrees.
fn asks(view: &View) -> bool {
    !view.settings.notch_texts && view.pocket.clips.is_empty()
}

/// Where the keyboard goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Task,
    Search,
}

/// What the page with the timer shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Part {
    #[default]
    Focus,
    Rest,
    Watch,
}

/// What the person does on the pages.
#[derive(Default)]
pub struct Pages {
    pub typing: Option<Field>,
    /// A new task, and what is looked for.
    pub draft: String,
    pub query: String,
    pub filter: Filter,
    pub part: Part,
    /// The first row that is seen in a list.
    pub scroll: usize,
    /// The row that Enter takes.
    pub chosen: usize,
}

impl Pages {
    /// The text that is being typed.
    pub fn text(&mut self) -> Option<&mut String> {
        match self.typing? {
            Field::Task => Some(&mut self.draft),
            Field::Search => Some(&mut self.query),
        }
    }

    /// Takes a letter from the keyboard. Returns whether something changed.
    pub fn typed(&mut self, letter: char) -> bool {
        /// More than this is not a task any more.
        const MOST: usize = 120;
        let Some(text) = self.text() else { return false };
        match letter {
            '\u{8}' => {
                if text.pop().is_none() {
                    return false;
                }
            }
            // Ctrl and Backspace: the last word.
            '\u{7f}' => {
                let keep = text.trim_end().rfind(char::is_whitespace).map_or(0, |at| at + 1);
                *text = text[..keep].to_owned();
            }
            letter if letter.is_control() || text.chars().count() >= MOST => return false,
            letter => text.push(letter),
        }
        (self.scroll, self.chosen) = (0, 0);
        true
    }

    /// Moves through a list of `count` rows, of which `seen` are seen.
    pub fn scroll_by(&mut self, rows: isize, count: usize, seen: usize) {
        self.scroll = self.scroll.saturating_add_signed(rows).min(count.saturating_sub(seen));
    }

    /// Chooses the next or the last row, and keeps it in sight.
    pub fn choose(&mut self, by: isize, count: usize, seen: usize) {
        self.chosen = self.chosen.saturating_add_signed(by).min(count.saturating_sub(1));
        self.scroll = self.scroll.clamp((self.chosen + 1).saturating_sub(seen), self.chosen);
    }
}

#[derive(Clone, Copy)]
pub struct Board<'a> {
    pub canvas: &'a Canvas<'a>,
    pub res: &'a Resources,
    pub design: &'a Design,
    pub view: &'a View<'a>,
    pub rect: Rect,
    /// White, see-through while the notch opens.
    pub ink: Color,
    /// The colours of the gradient, as far as they can be seen here.
    pub marks: Trio,
    pub pages: &'a Pages,
    /// 1 when the notch is open and the page has come in.
    pub large: f32,
}

impl Board<'_> {
    pub fn alpha(&self) -> f32 {
        self.ink.opacity()
    }

    /// The whole page.
    pub fn field(&self) -> Rect {
        let Rect { x, y, w, h } = self.rect;
        Rect::new(x + 14.0, y + STRIP, w - 28.0, (h - STRIP - 14.0).max(1.0))
    }

    /// Where things begin and end that lie on a tile as wide as the page.
    fn sides(&self) -> (f32, f32) {
        (self.rect.x + 28.0, self.rect.right() - 28.0)
    }

    /// A pane of glass that things lie on.
    pub fn tile(&self, rect: Rect, lit: f32) {
        self.canvas.fill(rect, RADIUS, self.ink.fade(0.055 + 0.05 * lit));
        self.canvas.outline(rect, RADIUS, 1.0, self.ink.fade(0.075 + 0.06 * lit));
    }

    /// The name of a tile, small and at its top.
    pub fn head(&self, tile: Rect, name: &str) {
        let place = Rect::new(tile.x + 12.0, tile.y + 9.0, tile.w - 24.0, 18.0);
        self.canvas.text(place, name, Text::Caption, self.ink.fade(0.72), Align::Left);
    }

    /// A number that is read at a glance. Returns the room it took.
    pub fn number(&self, text: &str, size: f32, x: f32, middle: f32) -> Rect {
        let how =
            Lettering { font: &self.design.font, size, weight: 650, narrow: false, spacing: size * -0.025 };
        let Some(block) = self.canvas.try_make(|| self.res.letters(text, &how)) else {
            return Rect::new(x, middle, 0.0, 0.0);
        };
        let y = middle - block.height / 2.0;
        self.canvas.block(&block, x, y, self.ink);
        Rect::new(x, y, block.width, block.height)
    }

    pub fn bar(&self, rect: Rect, part: f32, color: Color) {
        let r = rect.h / 2.0;
        self.canvas.fill(rect, r, self.ink.fade(0.16));
        let part = part.clamp(0.0, 1.0);
        if part > 0.0 {
            self.canvas.fill(Rect { w: (rect.w * part).max(rect.h), ..rect }, r, color.fade(self.alpha()));
        }
    }

    fn centred(&self, y: f32, text: &str, style: Text, part: f32) {
        let line = Rect::new(self.rect.x + 16.0, y, self.rect.w - 32.0, 20.0);
        self.canvas.text(line, text, style, self.ink.fade(part), Align::Center);
    }

    /// A word that can be clicked. `x` is its right end. Returns its left end.
    fn button(&self, touch: &mut Touch, x: f32, middle: f32, text: &str, action: Action) -> f32 {
        let w = self.canvas.measure(text, Text::Caption).ceil() + 24.0;
        let rect = Rect::new(x - w, middle - 13.0, w, 26.0);
        let state = touch.target(rect, action);
        self.canvas.fill(rect, 13.0, self.ink.fade(0.10 + 0.10 * state.hover + 0.08 * state.press));
        self.canvas.text(rect, text, Text::Caption, self.ink, Align::Center);
        rect.x
    }

    /// One of several words, of which one is on.
    fn chip(&self, touch: &mut Touch, rect: Rect, text: &str, on: bool, action: Action) {
        let state = touch.target(rect, action);
        let fill = if on { self.ink } else { self.ink.fade(0.07 + 0.08 * state.hover + 0.06 * state.press) };
        self.canvas.fill(rect, rect.h / 2.0, fill);
        let words = if on { Color::rgb(12, 12, 18).fade(self.alpha()) } else { self.ink };
        self.canvas.text(rect, text, Text::Caption, words, Align::Center);
    }

    /// `main` is the one button of a page that stands out.
    pub fn round(
        &self,
        touch: &mut Touch,
        icon: Icon,
        (x, y): (f32, f32),
        r: f32,
        action: Action,
        main: bool,
    ) {
        let state = touch.target(Rect::new(x - r, y - r, r * 2.0, r * 2.0), action);
        let (fill, ink) = if main {
            (self.ink, Color::rgb(20, 20, 28).fade(self.alpha()))
        } else {
            (self.ink.fade(0.12 + 0.10 * state.hover), self.ink)
        };
        self.canvas.circle(x, y, r * (1.0 + 0.06 * state.hover - 0.08 * state.press), fill);
        self.canvas.icon(icon, x, y, r * 1.05, ink, ink.fade(0.0), IconStyle::Duotone);
    }

    /// A small sign without anything around it until the pointer is there.
    fn small(&self, touch: &mut Touch, icon: Icon, (x, y): (f32, f32), action: Action, on: bool) {
        let state = touch.target(Rect::new(x - 13.0, y - 13.0, 26.0, 26.0), action);
        self.canvas.circle(x, y, 13.0, self.ink.fade(0.14 * state.hover + 0.06 * state.press));
        let ink = if on { self.marks[0].fade(self.alpha()) } else { self.ink.fade(0.7 + 0.3 * state.hover) };
        self.canvas.icon(icon, x, y, 14.0, ink, ink.fade(f32::from(u8::from(on))), IconStyle::Duotone);
    }

    /// A field for typing. `hint` is there while it is empty.
    fn entry(&self, touch: &mut Touch, rect: Rect, field: Field, icon: Icon, text: &str, hint: &str) {
        let Self { canvas, ink, .. } = *self;
        let on = self.pages.typing == Some(field);
        let state = touch.target(rect, Action::Type(field));
        canvas.fill(rect, rect.h / 2.0, ink.fade(0.07 + 0.05 * state.hover));
        if on {
            canvas.outline(rect, rect.h / 2.0, 1.4, self.marks[0].fade(self.alpha()));
        }
        let middle = rect.y + rect.h / 2.0;
        canvas.icon(icon, rect.x + 17.0, middle, 14.0, ink.fade(0.75), ink.fade(0.0), IconStyle::Duotone);
        let room = Rect::new(rect.x + 31.0, middle - 10.0, rect.w - 62.0, 20.0);
        if text.is_empty() {
            canvas.text(room, hint, Text::Body, ink.fade(0.66), Align::Left);
        }
        // The end is what is being typed, so a long text moves out to the left. A space at
        // the end has no width of its own.
        let wide = canvas.measure(&format!("{text}."), Text::Body) - canvas.measure(".", Text::Body);
        let shift = (wide - room.w + 4.0).max(0.0);
        canvas.clipped(Rect { w: room.w + 2.0, ..room }, || {
            let whole = Rect { x: room.x - shift, w: wide + 40.0, ..room };
            canvas.text(whole, text, Text::Body, ink, Align::Left);
        });
        if on {
            let x = room.x + wide - shift + 1.0;
            canvas.fill(Rect::new(x, middle - 8.0, 1.6, 16.0), 0.0, self.marks[0].fade(self.alpha()));
        }
        if !text.is_empty() {
            self.small(touch, Icon::Close, (rect.right() - 16.0, middle), Action::Untype(field), false);
        }
    }

    /// A bar that can be dragged. The whole of `rect` takes the pointer.
    fn slider(&self, touch: &mut Touch, rect: Rect, part: f32, action: Action) {
        let state = touch.target(rect, action);
        let thick = 6.0 + 2.0 * state.hover.max(state.press);
        let middle = rect.y + rect.h / 2.0;
        self.bar(Rect::new(rect.x, middle - thick / 2.0, rect.w, thick), part, self.marks[0]);
        let x = rect.x + rect.w * part.clamp(0.0, 1.0);
        let x = x.clamp(rect.x + 7.0, (rect.right() - 7.0).max(rect.x + 7.0));
        self.canvas.circle(x, middle, 7.0 + state.hover, self.ink);
    }

    /// The signs of all pages. The one that is open shows its name, too. On the right is
    /// what is useful on every page.
    pub fn strip(&self, now: Tab, grow: &[f32; Tab::ALL.len()], held: bool, touch: &mut Touch) {
        let Self { canvas, ink, view, .. } = *self;
        let middle = self.rect.y + 24.0;
        let mut x = self.rect.x + 14.0;
        for (tab, grown) in Tab::ALL.into_iter().zip(grow) {
            let label = canvas.measure(tab.label(), Text::Label).ceil();
            let place = Rect::new(x, middle - 14.0, 32.0 + (label + 9.0) * grown, 28.0);
            let state = touch.target(place, Action::Tab(tab));
            canvas.fill(place, 14.0, ink.fade((0.13 * grown).max(0.09 * state.hover)));
            let bright = ink.fade(if tab == now { 1.0 } else { 0.66 + 0.34 * state.hover });
            canvas.icon(tab.icon(), x + 16.0, middle, 16.0, bright, bright.fade(0.0), IconStyle::Duotone);
            if *grown > 0.05 {
                canvas.clipped(place, || {
                    let text = Rect::new(x + 29.0, middle - 10.0, label + 2.0, 20.0);
                    canvas.text(text, tab.label(), Text::Label, ink.fade(*grown), Align::Left);
                });
            }
            x += place.w + 2.0;
        }
        let right = self.rect.right() - 14.0;
        self.small(touch, Icon::Gear, (right - 13.0, middle), Action::NotchSettings, false);
        self.small(touch, Icon::Pin, (right - 41.0, middle), Action::Hold, held);
        let mut end = right - 62.0;
        if let Some(battery) = view.battery {
            let text = format!("{}%", battery.percent);
            let w = canvas.measure(&text, Text::Caption).ceil() + 1.0;
            let color = match battery.percent {
                _ if battery.charging => live::CAMERA,
                0..=20 => live::LOW,
                _ => Color::WHITE,
            };
            canvas.ring(end - 5.0, middle, 5.5, 2.2, 1.0, ink.fade(0.2));
            let part = f32::from(battery.percent) / 100.0;
            canvas.ring(end - 5.0, middle, 5.5, 2.2, part.max(0.01), color.fade(self.alpha()));
            let place = Rect::new(end - 16.0 - w, middle - 9.0, w, 18.0);
            canvas.text(place, &text, Text::Caption, ink.fade(0.9), Align::Right);
            end -= 30.0 + w;
        }
        // On the first page the time is large when nothing plays.
        if now != Tab::Home || view.playing.is_some() {
            let w = canvas.measure(&view.now.time, Text::Label).ceil() + 1.0;
            let place = Rect::new(end - w, middle - 10.0, w, 20.0);
            canvas.text(place, &view.now.time, Text::Label, ink, Align::Right);
            end -= w + 12.0;
        }
        live::signs(canvas, view, (end, middle), self.alpha());
    }

    pub fn page(&self, tab: Tab, touch: &mut Touch) -> Next {
        match tab {
            // The notch draws this one itself, because it needs the player.
            Tab::Home => {}
            Tab::Music => self.silence(),
            Tab::Sound => self.sound(touch),
            Tab::Shelf => self.shelf(touch),
            Tab::Copied => self.copied(touch),
            Tab::Focus => return self.focus(touch),
            Tab::Pc => self.pc(),
        }
        Next::Never
    }

    fn silence(&self) {
        let field = self.field();
        self.tile(field, 0.0);
        let (x, y) = (field.x + field.w / 2.0, field.y);
        let tint = self.marks[0].fade(self.alpha());
        self.canvas.icon(Icon::Music, x, y + 34.0, 30.0, self.ink, tint, IconStyle::Duotone);
        self.centred(y + 58.0, "Nothing is playing", Text::Label, 1.0);
        self.centred(y + 80.0, "Start a song in any app and it shows up here.", Text::Caption, 0.8);
    }

    fn sound(&self, touch: &mut Touch) {
        let Self { canvas, view, ink, .. } = *self;
        let (left, right) = self.sides();
        let field = self.field();
        self.tile(field, 0.0);
        let row = field.y + 30.0;
        let Some(volume) = view.volume else {
            return self.centred(field.y + 44.0, "No speakers or headphones found", Text::Body, 0.85);
        };
        let percent = |y: f32, level: f32, style| {
            let place = Rect::new(right - 50.0, y - 10.0, 50.0, 20.0);
            canvas.text(place, &format!("{:.0}%", level * 100.0), style, ink, Align::Right);
        };
        let icon = if volume.muted { Icon::Quiet } else { Icon::Speaker };
        self.round(touch, icon, (left + 16.0, row), 16.0, Action::Mute, false);
        let level = if volume.muted { 0.0 } else { volume.level };
        let bar = Rect::new(left + 46.0, row - 14.0, right - left - 104.0, 28.0);
        self.slider(touch, bar, level, Action::Volume);
        percent(row, level, Text::Label);
        if view.apps.is_empty() {
            self.centred(row + 30.0, "Apps that play something show up here", Text::Caption, 0.75);
        }
        for (index, app) in view.apps.iter().enumerate() {
            let y = row + 40.0 + 36.0 * index as f32;
            let name = Rect::new(left + 4.0, y - 10.0, 150.0, 20.0);
            canvas.text(name, &app.name, Text::Label, ink.fade(0.9), Align::Left);
            let bar = Rect::new(left + 164.0, y - 13.0, right - left - 222.0, 26.0);
            let level = if app.volume.muted { 0.0 } else { app.volume.level };
            self.slider(touch, bar, level, Action::AppVolume(index));
            percent(y, level, Text::Caption);
        }
    }

    fn shelf(&self, touch: &mut Touch) {
        let Self { canvas, ink, .. } = *self;
        let field = self.field();
        let files = &self.view.pocket.files;
        if files.is_empty() {
            self.tile(field, 0.0);
            let tint = self.marks[0].fade(self.alpha());
            let x = field.x + field.w / 2.0;
            canvas.icon(Icon::Folder, x, field.y + 34.0, 32.0, ink, tint, IconStyle::Duotone);
            self.centred(field.y + 60.0, "Drop files on the notch to keep them at hand", Text::Label, 1.0);
            self.centred(field.y + 82.0, "Drag them out anywhere. The originals stay.", Text::Caption, 0.8);
            return;
        }
        let w = (field.w - 24.0) / 4.0;
        for (index, file) in files.iter().enumerate() {
            let x = field.x + (w + 8.0) * (index % 4) as f32;
            let tile = Rect::new(x, field.y + 78.0 * (index / 4) as f32, w, 70.0);
            let state = touch.target(tile, Action::File(index));
            self.tile(tile, state.hover + 0.6 * state.press);
            let tint = self.marks[index % 3].fade(self.alpha());
            canvas.icon(icon(file), x + w / 2.0, tile.y + 26.0, 26.0, ink, tint, IconStyle::Duotone);
            let name = file.file_name().unwrap_or(file.as_os_str()).to_string_lossy();
            let below = Rect::new(x + 8.0, tile.bottom() - 25.0, w - 16.0, 18.0);
            canvas.text(below, &name, Text::Caption, ink, Align::Center);
            if state.hover > 0.0 {
                let corner = (tile.right() - 15.0, tile.y + 15.0);
                self.round(touch, Icon::Close, corner, 10.0, Action::ForgetFile(index), false);
            }
        }
        let foot = field.bottom() - 13.0;
        let end = self.button(touch, field.right(), foot, "Clear all", Action::ClearFiles);
        let note = Rect::new(field.x + 4.0, foot - 10.0, end - field.x - 16.0, 20.0);
        let words = "Click to open, or drag a file to where you need it";
        canvas.text(note, words, Text::Caption, ink.fade(0.75), Align::Left);
    }

    fn copied(&self, touch: &mut Touch) {
        let Self { canvas, view, pages, .. } = *self;
        let field = self.field();
        let y = field.y;
        if asks(view) {
            self.tile(field, 0.0);
            self.centred(y + 16.0, "Keep what you copy?", Text::Label, 1.0);
            let about = "The last 30 texts and 3 pictures, in memory only, until MOCHI ends.";
            self.centred(y + 41.0, about, Text::Caption, 0.85);
            let about = "What password managers mark as private is left out.";
            self.centred(y + 60.0, about, Text::Caption, 0.85);
            let label = "Keep them";
            let half = (canvas.measure(label, Text::Caption).ceil() + 24.0) / 2.0;
            let x = self.rect.x + self.rect.w / 2.0 + half;
            self.button(touch, x, y + 106.0, label, Action::KeepTexts);
            return;
        }
        let word = if view.settings.notch_texts { "Turn off" } else { "Turn on" };
        let end = self.button(touch, field.right(), y + 16.0, word, Action::KeepTexts);
        let search = Rect::new(field.x, y, end - 8.0 - field.x, 32.0);
        let hint = if brain::is_there() {
            "Search what you copied"
        } else {
            "Search (mochi-brain.dll is missing, so it is a plain one)"
        };
        self.entry(touch, search, Field::Search, Icon::Search, &pages.query, hint);
        let mut x = field.x;
        for filter in Filter::ALL.iter().copied() {
            let count = view.pocket.found(filter, "").len();
            let label = filter.label();
            let text = if count == 0 { label.to_owned() } else { format!("{label} {count}") };
            let w = canvas.measure(&text, Text::Caption).ceil() + 22.0;
            let chip = Rect::new(x, y + 40.0, w, 24.0);
            self.chip(touch, chip, &text, filter == pages.filter, Action::Filter(filter));
            x += w + 6.0;
        }
        let found = view.pocket.found(pages.filter, &pages.query);
        if found.is_empty() {
            let (first, second) = if view.pocket.clips.is_empty() {
                ("Copy something and it shows up here", "Click it to copy it once more.")
            } else {
                ("Nothing like that was copied", "Try another word, or All.")
            };
            self.centred(y + 88.0, first, Text::Label, 1.0);
            return self.centred(y + 110.0, second, Text::Caption, 0.8);
        }
        let first = pages.scroll.min(found.len().saturating_sub(CLIPS));
        let wide = if found.len() > CLIPS { field.w - 10.0 } else { field.w };
        for (row, index) in found.iter().copied().skip(first).take(CLIPS).enumerate() {
            let place = Rect::new(field.x, y + 72.0 + CLIP * row as f32, wide, CLIP - 4.0);
            let chosen = pages.typing == Some(Field::Search) && first + row == pages.chosen;
            self.clip(touch, place, index, &view.pocket.clips[index], chosen);
        }
        let rail = Rect::new(field.right() - 4.0, y + 72.0, 4.0, CLIP * CLIPS as f32 - 4.0);
        self.rail(rail, first, found.len(), CLIPS);
    }

    /// Where the list is, if there is more than is seen.
    fn rail(&self, rail: Rect, first: usize, count: usize, seen: usize) {
        if count > seen {
            let h = rail.h * seen as f32 / count as f32;
            let y = rail.y + (rail.h - h) * first as f32 / (count - seen) as f32;
            self.canvas.fill(rail, 2.0, self.ink.fade(0.07));
            self.canvas.fill(Rect { y, h, ..rail }, 2.0, self.ink.fade(0.4));
        }
    }

    fn clip(&self, touch: &mut Touch, row: Rect, index: usize, clip: &Clip, chosen: bool) {
        let Self { canvas, ink, .. } = *self;
        let over = touch.pointer.is_some_and(|(x, y)| row.contains(x, y));
        let state = touch.target(row, Action::CopyAgain(index));
        let lit = state.hover.max(f32::from(u8::from(chosen)));
        canvas.fill(row, 10.0, ink.fade(0.055 + 0.07 * lit + 0.05 * state.press));
        let middle = row.y + row.h / 2.0;
        let sign = |icon: Icon| {
            canvas.icon(icon, row.x + 19.0, middle, 15.0, ink.fade(0.8), ink.fade(0.0), IconStyle::Duotone);
        };
        let mut x = row.x + 38.0;
        let text = match (&clip.body, clip.kind) {
            (Body::Picture(shot), _) => {
                let small = &shot.small;
                let place = Rect::new(row.x + 8.0, row.y + 4.0, 46.0, row.h - 8.0);
                if let Some(picture) = canvas.make_picture(small.width, small.height, &small.data) {
                    canvas.picture(&picture, place, 5.0, self.alpha());
                }
                canvas.outline(place, 5.0, 1.0, ink.fade(0.2));
                x = place.right() + 10.0;
                format!("Picture · {} × {}", shot.width, shot.height)
            }
            (Body::Text(text), kind) => {
                match kind {
                    Kind::Link => sign(Icon::Link),
                    Kind::Mail => sign(Icon::Note),
                    Kind::Colour(color) => {
                        canvas.circle(row.x + 19.0, middle, 8.5, color.fade(self.alpha()));
                        canvas.ring(row.x + 19.0, middle, 8.0, 1.0, 1.0, ink.fade(0.35));
                    }
                    Kind::Plain => sign(Icon::Text),
                }
                let start: String = text.trim_start().chars().take(160).collect();
                start.split_whitespace().collect::<Vec<_>>().join(" ")
            }
        };
        let mut end = row.right() - 18.0;
        if over {
            self.small(touch, Icon::Trash, (end, middle), Action::ForgetClip(index), false);
            end -= 28.0;
        }
        if clip.words().is_some() && (over || clip.pinned) {
            self.small(touch, Icon::Pin, (end, middle), Action::PinClip(index), clip.pinned);
            end -= 28.0;
        }
        if over && matches!(clip.kind, Kind::Link | Kind::Mail) {
            self.small(touch, Icon::Globe, (end, middle), Action::OpenClip(index), false);
            end -= 28.0;
        }
        canvas.text(Rect::new(x, middle - 10.0, end + 8.0 - x, 20.0), &text, Text::Body, ink, Align::Left);
    }

    fn focus(&self, touch: &mut Touch) -> Next {
        let Self { canvas, ink, view, pages, .. } = *self;
        let field = self.field();
        let left = Rect { w: 264.0, ..field };
        let right = Rect { x: left.right() + 8.0, w: field.w - left.w - 8.0, ..field };
        self.tile(left, 0.0);
        self.tile(right, 0.0);
        self.tasks(right, touch);

        let (focus, watch, round) = (view.focus, &view.extra.watch, view.extra.round);
        let x = left.x + 14.0;
        let wide = left.w - 28.0;
        let w = (wide - 8.0) / 3.0;
        let names = [(Part::Focus, "Focus"), (Part::Rest, "Break"), (Part::Watch, "Stopwatch")];
        for (index, (part, name)) in names.into_iter().enumerate() {
            let chip = Rect::new(x + (w + 4.0) * index as f32, left.y + 14.0, w, 26.0);
            self.chip(touch, chip, name, part == pages.part, Action::Span(part));
        }
        let counts = pages.part == Part::Watch;
        let text = if counts { watch.text() } else { focus.text() };
        self.number(&text, if text.len() > 5 { 34.0 } else { 46.0 }, x - 2.0, left.y + 84.0);
        let (running, started) =
            if counts { (watch.running(), watch.started()) } else { (focus.running(), focus.started()) };
        let icon = if running { Icon::Pause } else { Icon::Play };
        let (toggle, reset) = if counts {
            (Action::WatchToggle, Action::WatchReset)
        } else {
            (Action::FocusToggle, Action::FocusReset)
        };
        self.round(touch, icon, (left.right() - 35.0, left.y + 84.0), 21.0, toggle, true);
        if started {
            self.round(touch, Icon::Undo, (left.right() - 77.0, left.y + 84.0), 15.0, reset, false);
        }
        let note = |x: f32, w: f32, text: &str, align| {
            let place = Rect::new(x, left.bottom() - 36.0, w, 20.0);
            canvas.text(place, text, Text::Caption, ink.fade(0.8), align);
        };
        if counts {
            let text =
                if started { "Runs on when the notch is closed" } else { "Counts up until you stop it" };
            note(x, wide, text, Align::Left);
            return if running { Next::After(1.02 - watch.seconds().fract()) } else { Next::Never };
        }
        self.bar(Rect::new(x, left.y + 118.0, wide, 4.0), focus.left() / focus.length(), self.marks[0]);
        if started {
            // Four rounds, and then a longer break.
            let done = round.count.min(Round::ROUNDS);
            for dot in 0..Round::ROUNDS {
                let color = if dot < done { self.marks[0].fade(self.alpha()) } else { ink.fade(0.2) };
                canvas.circle(x + 5.0 + 15.0 * dot as f32, left.bottom() - 26.0, 4.0, color);
            }
            let words = match (round.resting(), running) {
                (true, true) => "Look at something far away",
                (false, true) => "One thing at a time",
                (_, false) => "Paused",
            };
            note(x + 66.0, wide - 66.0, words, Align::Right);
        } else {
            let lengths = if round.resting() { Focus::BREAKS } else { Focus::LENGTHS };
            let w = (wide - 18.0) / 4.0;
            for (index, minutes) in lengths.into_iter().enumerate() {
                let chip = Rect::new(x + (w + 6.0) * index as f32, left.bottom() - 40.0, w, 28.0);
                let on = focus.length() == f32::from(minutes) * 60.0;
                self.chip(touch, chip, &format!("{minutes} min"), on, Action::FocusFor(minutes));
            }
        }
        if running { Next::After(focus.left().fract().max(0.02)) } else { Next::Never }
    }

    fn tasks(&self, tile: Rect, touch: &mut Touch) {
        let Self { canvas, ink, view, pages, .. } = *self;
        let tasks = &view.settings.own.tasks;
        let done = tasks.iter().filter(|task| task.done).count();
        let head = Rect::new(tile.x + 14.0, tile.y + 14.0, tile.w - 28.0, 20.0);
        canvas.text(head, "Tasks", Text::Label, ink, Align::Left);
        if done > 0 {
            let end = self.button(touch, head.right(), head.y + 10.0, "Clear done", Action::ClearTasks);
            let place = Rect::new(end - 90.0, head.y, 82.0, 20.0);
            let text = format!("{done} of {}", tasks.len());
            canvas.text(place, &text, Text::Caption, ink.fade(0.75), Align::Right);
        }
        let first = pages.scroll.min(tasks.len().saturating_sub(TASKS));
        for (row, (index, task)) in tasks.iter().enumerate().skip(first).take(TASKS).enumerate() {
            let place = Rect::new(tile.x + 8.0, tile.y + 41.0 + TASK * row as f32, tile.w - 22.0, TASK);
            let over = touch.pointer.is_some_and(|(x, y)| place.contains(x, y));
            let state = touch.target(place, Action::Task(index));
            canvas.fill(place, 8.0, ink.fade(0.08 * state.hover));
            let (x, y) = (place.x + 15.0, place.y + place.h / 2.0);
            if task.done {
                canvas.circle(x, y, 7.5, self.marks[0].fade(self.alpha()));
                let dark = FILL.fade(self.alpha());
                canvas.icon(Icon::Check, x, y, 11.0, dark, dark.fade(0.0), IconStyle::Duotone);
            } else {
                canvas.ring(x, y, 7.0, 1.5, 1.0, ink.fade(0.55 + 0.4 * state.hover));
            }
            if over {
                self.small(touch, Icon::Close, (place.right() - 14.0, y), Action::ForgetTask(index), false);
            }
            let words = Rect::new(x + 15.0, y - 10.0, place.right() - x - 40.0, 20.0);
            let part = if task.done { 0.6 } else { 1.0 };
            canvas.text(words, &task.text, Text::Body, ink.fade(part), Align::Left);
            if task.done {
                let w = canvas.measure(&task.text, Text::Body).min(words.w);
                canvas.fill(Rect::new(words.x, y + 0.5, w, 1.0), 0.0, ink.fade(0.55));
            }
        }
        let rail = Rect::new(tile.right() - 10.0, tile.y + 43.0, 4.0, TASK * TASKS as f32 - 4.0);
        self.rail(rail, first, tasks.len(), TASKS);
        if tasks.is_empty() {
            let place = Rect::new(tile.x + 14.0, tile.y + 80.0, tile.w - 28.0, 20.0);
            let words = "What do you want to get done?";
            canvas.text(place, words, Text::Body, ink.fade(0.8), Align::Center);
        }
        let entry = Rect::new(tile.x + 10.0, tile.bottom() - 40.0, tile.w - 20.0, 30.0);
        self.entry(touch, entry, Field::Task, Icon::Plus, &pages.draft, "Add a task and press Enter");
    }

    fn pc(&self) {
        let Self { canvas, view, ink, .. } = *self;
        let field = self.field();
        let gap = 8.0;
        let (w, h) = ((field.w - gap * 2.0) / 3.0, (field.h - gap) / 2.0);
        let place = |index: usize| {
            let (column, row) = ((index % 3) as f32, (index / 3) as f32);
            Rect::new(field.x + (w + gap) * column, field.y + (h + gap) * row, w, h)
        };
        // A large number, what belongs to it beside its name, and a line below.
        let tile = |index: usize, name: &str, value: &str, unit: &str, more: &str| {
            let tile = place(index);
            self.tile(tile, 0.0);
            self.head(tile, name);
            let number = self.number(value, 27.0, tile.x + 11.0, tile.y + 47.0);
            let beside = Rect::new(number.right() + 4.0, tile.y + 40.0, 60.0, 20.0);
            canvas.text(beside, unit, Text::Caption, ink.fade(0.8), Align::Left);
            let right = Rect::new(tile.x + 60.0, tile.y + 9.0, tile.w - 72.0, 18.0);
            canvas.text(right, more, Text::Caption, ink.fade(0.72), Align::Right);
            Rect::new(tile.x + 12.0, tile.bottom() - 14.0, tile.w - 24.0, 4.0)
        };
        let pc = view.pc;
        let percent = |part: f32| format!("{:.0}", part * 100.0);
        let line = tile(0, "CPU", &percent(view.load.cpu), "%", "");
        self.bar(line, view.load.cpu, self.marks[0]);
        let (used, all) = pc.memory;
        let memory =
            if all > 0 { format!("{} of {}", bytes(used as f64), bytes(all as f64)) } else { String::new() };
        let line = tile(1, "Memory", &percent(view.load.memory), "%", &memory);
        self.bar(line, view.load.memory, self.marks[1]);
        self.traffic(place(2));

        let (free, total) = pc.drives.first().map_or((0, 0), |drive| (drive.total - drive.used, drive.total));
        let amount = bytes(free as f64);
        let (number, unit) = amount.split_once(' ').unwrap_or((&amount, ""));
        let of = if total > 0 { format!("of {}", bytes(total as f64)) } else { String::new() };
        let line = tile(3, "Free space", number, unit, &of);
        self.bar(line, view.load.disk, if view.load.disk > 0.92 { live::LOW } else { self.marks[0] });

        if let Some(battery) = view.battery {
            let more = if battery.charging { "Charging" } else { "" };
            let line = tile(4, "Battery", &battery.percent.to_string(), "%", more);
            let color = match battery.percent {
                _ if battery.charging => live::CAMERA,
                0..=20 => live::LOW,
                _ => self.marks[0],
            };
            self.bar(line, f32::from(battery.percent) / 100.0, color);
        } else {
            tile(4, "Processors", &pc.cores.len().to_string(), "", "");
        }
        let last = place(5);
        self.tile(last, 0.0);
        let devices = view.extra.gadgets;
        if devices.is_empty() {
            self.head(last, "On since the last start");
            let below = Rect::new(last.x + 12.0, last.y + 36.0, last.w - 24.0, 24.0);
            return canvas.text(below, &on_for(pc.on_for), Text::Heading, ink, Align::Left);
        }
        self.head(last, "Bluetooth");
        for (row, gadget) in devices.iter().take(2).enumerate() {
            let line = Rect::new(last.x + 12.0, last.y + 31.0 + 21.0 * row as f32, last.w - 24.0, 20.0);
            canvas.text(Rect { w: line.w - 40.0, ..line }, &gadget.name, Text::Body, ink, Align::Left);
            if let Some(percent) = gadget.percent {
                canvas.text(line, &format!("{percent}%"), Text::Label, ink, Align::Right);
            }
        }
    }

    fn traffic(&self, tile: Rect) {
        let Self { canvas, view, ink, .. } = *self;
        self.tile(tile, 0.0);
        self.head(tile, "Network");
        let pc = view.pc;
        let graph = Rect::new(tile.x + 12.0, tile.y + 28.0, tile.w - 24.0, tile.h - 54.0);
        let most = pc.down.iter().chain(&pc.up).fold(20_000.0f32, |most, speed| most.max(*speed));
        self.graph(graph, &pc.up, most, self.marks[1]);
        self.graph(graph, &pc.down, most, self.marks[0]);
        for (index, (icon, list)) in [(Icon::Down, &pc.down), (Icon::Up, &pc.up)].into_iter().enumerate() {
            let x = tile.x + 12.0 + (tile.w - 24.0) / 2.0 * index as f32;
            let y = tile.bottom() - 14.0;
            let color = self.marks[index].fade(self.alpha());
            canvas.icon(icon, x + 5.0, y, 11.0, color, color, IconStyle::Line);
            let speed = format!("{}/s", bytes(f64::from(list.back().copied().unwrap_or(0.0))));
            canvas.text(Rect::new(x + 13.0, y - 9.0, 72.0, 18.0), &speed, Text::Caption, ink, Align::Left);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_goes_into_the_field_that_is_used() {
        let mut pages = Pages { scroll: 3, chosen: 2, ..Pages::default() };
        assert!(!pages.typed('a'));
        pages.typing = Some(Field::Task);
        "Buy ☁ milk".chars().for_each(|letter| assert!(pages.typed(letter)));
        assert_eq!((pages.draft.as_str(), pages.query.as_str()), ("Buy ☁ milk", ""));
        assert_eq!((pages.scroll, pages.chosen), (0, 0));
        assert!(!pages.typed('\r') && !pages.typed('\u{1b}') && pages.typed('\u{8}'));
        assert_eq!(pages.draft, "Buy ☁ mil");
        assert!(pages.typed('\u{7f}'));
        assert_eq!(pages.draft, "Buy ☁ ");
        pages.typing = Some(Field::Search);
        assert!(!pages.typed('\u{8}') && pages.typed('x'));
        assert_eq!(pages.query, "x");
        for _ in 0..500 {
            pages.typed('y');
        }
        assert_eq!(pages.query.chars().count(), 120);
    }

    #[test]
    fn lists_stop_at_their_ends_and_keep_the_chosen_row_in_sight() {
        let mut pages = Pages::default();
        pages.scroll_by(-3, 9, 5);
        assert_eq!(pages.scroll, 0);
        pages.scroll_by(99, 9, 5);
        assert_eq!(pages.scroll, 4);
        pages.scroll_by(1, 2, 5);
        assert_eq!(pages.scroll, 0);
        for by in [1, -1] {
            for _ in 0..20 {
                pages.choose(by, 9, 5);
                assert!((pages.scroll..pages.scroll + 5).contains(&pages.chosen));
            }
            assert_eq!((pages.chosen, pages.scroll), if by > 0 { (8, 4) } else { (0, 0) });
        }
        pages.choose(1, 0, 5);
        assert_eq!((pages.chosen, pages.scroll), (0, 0));
    }
}
