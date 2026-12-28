//! The gallery: where people find, make and change their desktop.
//!
//! One word is large on each page and the rest is quiet. There are no cards: hairlines and
//! room make the order. Mochi sits on the word where the person is.
//!
//! The menu of the small icon offers the same choices for screen readers.

use std::time::Instant;

use mochi_design::Color;
use mochi_design::icons::Icon;
use mochi_design::mascot::Expression;
use mochi_design::prefs::{Design, IconStyle};
use mochi_design::tokens::{Motion, Sign, Text, approach};
use mochi_paint::{Align, Canvas, Rect, Resources};

use crate::backdrop::Backdrop;
use crate::history::History;
use crate::layout::{Outside, Screen};
use crate::menu::Choice;
use crate::player::Next;
use crate::settings::Settings;
use crate::setups::SceneFile;
use crate::touch::{Action, Touch};
use crate::widgets::{Group, View};

pub mod designer;
pub mod easel;
mod home;
pub mod mini;
pub mod music;
pub mod options;
pub mod shelves;
mod timing;

use designer::{Designer, Edit};
use easel::{Easel, Stroke};
use mini::Mini;
use music::Sample;
use options::Section;

/// The inside of the window, in DIPs.
pub const SIZE: (f32, f32) = (1240.0, 780.0);
/// Between the window and what is in it.
const EDGE: f32 = 48.0;
/// The height of the masthead.
const MAST: f32 = 72.0;
/// The narrow column with the name of the page, and where the wide one begins.
const COLUMN: f32 = 268.0;
const MAIN: f32 = EDGE + COLUMN + 40.0;
/// The room of the wide column.
const WIDE: f32 = SIZE.0 - EDGE - MAIN;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Home,
    Scenes,
    Wallpapers,
    Widgets,
    Music,
    Settings,
}

impl Page {
    pub const ALL: [(Self, &'static str); 6] = [
        (Self::Home, "Home"),
        (Self::Scenes, "Scenes"),
        (Self::Wallpapers, "Wallpapers"),
        (Self::Widgets, "Widgets"),
        (Self::Music, "MusicVerse"),
        (Self::Settings, "Settings"),
    ];
}

/// What a key press leads to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Tab {
        back: bool,
    },
    /// Arrow keys, as a direction.
    Arrow(f32, f32),
}

/// The target a key leads to. Arrows go to the nearest one in their direction.
pub fn step(targets: &[(Rect, Action)], from: Option<usize>, key: Step) -> Option<usize> {
    let count = targets.len();
    let Some(from) = from.filter(|from| *from < count) else { return (count > 0).then_some(0) };
    match key {
        Step::Tab { back } => Some((from + if back { count - 1 } else { 1 }) % count),
        Step::Arrow(dx, dy) => {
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
    pub section: Section,
    /// The widgets that are shown.
    pub group: Group,
    /// Which wallpapers are shown.
    pub shelf: shelves::Shelf,
    /// The wallpaper that is looked at.
    pub looked: Option<crate::scenes::Scene>,
    /// The target that has the keyboard.
    pub focus: Option<usize>,
    /// What was typed to search.
    pub query: String,
    /// The scene that is worked on. The home page shows the same one.
    pub desk: Designer,
    /// The wallpaper that is looked at fills the window.
    pub large: bool,
    pub mini: Mini,
    pub verse: Sample,
    /// The composition that is worked on.
    pub easel: Easel,
    /// How far the page is scrolled, and where it wants to be.
    scroll: f32,
    scroll_to: f32,
    /// How long the page is.
    length: f32,
    /// Where Mochi sits.
    seat: Option<f32>,
    started: Instant,
    last: Instant,
}

impl Default for Studio {
    fn default() -> Self {
        Self {
            page: Page::default(),
            section: Section::default(),
            group: Group::default(),
            shelf: shelves::Shelf::default(),
            looked: None,
            focus: None,
            query: String::new(),
            desk: Designer::default(),
            large: false,
            mini: Mini::default(),
            verse: Sample::default(),
            easel: Easel::default(),
            scroll: 0.0,
            scroll_to: 0.0,
            length: 0.0,
            seat: None,
            started: Instant::now(),
            last: Instant::now(),
        }
    }
}

/// What is needed to draw the window.
#[derive(Clone, Copy)]
pub struct Stage<'a> {
    pub canvas: &'a Canvas<'a>,
    pub res: &'a Resources,
    pub design: &'a Design,
    pub settings: &'a Settings,
    pub outside: &'a Outside,
    pub view: &'a View<'a>,
    pub music: &'a crate::menu::Music,
    /// What is measured for the canvas, if the person agreed.
    pub heard: Option<&'a crate::sound::Heard>,
    /// The lyrics that somebody works on.
    pub desk: Option<&'a crate::verse::desk::Desk>,
    pub history: &'a History,
    /// The person's own scenes.
    pub scenes: &'a [SceneFile],
    /// The screen and the room without the taskbar, in DIPs from its corner. `number` is
    /// `None` for the main one.
    pub number: Option<u8>,
    pub screen: (f32, f32),
    pub free: Rect,
    /// Whether Windows draws a dark taskbar, and starts MOCHI.
    pub dark: bool,
    pub startup: bool,
    /// The wallpaper of the person as a small picture.
    pub backdrop: Option<&'a Backdrop>,
}

impl Studio {
    /// The graphics device is gone.
    pub fn forget(&mut self) {
        self.mini.forget();
        self.verse.forget();
        self.easel.forget();
    }

    /// Whether somebody works on a composition.
    pub fn paints(&self) -> bool {
        self.page == Page::Music && self.verse.part == music::Part::Canvas
    }

    /// Whether new readings of this PC can be seen here.
    pub fn measures(&self) -> bool {
        match self.page {
            Page::Widgets => self.group == Group::Pc,
            Page::Home | Page::Scenes => {
                let mut widgets = self.desk.draft.iter().flat_map(|draft| &draft.widgets);
                widgets.any(|widget| widget.kind.measures())
            }
            _ => false,
        }
    }

    /// Something that is shown has changed, so pictures of it are out of date.
    pub fn refresh(&mut self) {
        self.mini.refresh();
    }

    pub fn turn(&mut self, page: Page) {
        if self.page != page {
            (self.scroll, self.scroll_to) = (0.0, 0.0);
            self.query.clear();
            self.large = false;
        }
        self.page = page;
    }

    /// Jumps there, for pictures.
    pub fn look_at(&mut self, y: f32) {
        (self.scroll, self.scroll_to) = (y, y);
    }

    /// Up and down the page, in DIPs. Returns false if there is nothing more.
    pub fn scroll_by(&mut self, by: f32) -> bool {
        let most = (self.length - (SIZE.1 - MAST)).max(0.0);
        let to = (self.scroll_to + by).clamp(0.0, most);
        std::mem::replace(&mut self.scroll_to, to) != to
    }

    /// Does what a click asks for, as far as only the gallery is concerned.
    pub fn act(&mut self, action: Action) {
        match action {
            Action::Group(group) => self.group = group,
            Action::Widgets(group) => {
                self.turn(Page::Widgets);
                self.group = group;
            }
            Action::Section(section) => {
                self.turn(Page::Settings);
                self.query.clear();
                (self.section, self.scroll, self.scroll_to) = (section, 0.0, 0.0);
            }
            Action::Shelf(shelf) => {
                self.turn(Page::Wallpapers);
                (self.shelf, self.query) = (shelf, String::new());
                self.looked = self.looked.filter(|_| self.page == Page::Wallpapers);
            }
            Action::Look(scene) => (self.looked, self.scroll_to) = (Some(scene), 0.0),
            Action::Large => self.large = !self.large,
            Action::Screen(on) => self.desk.edit(Edit::Screen(on)),
            Action::Arrange(on) => {
                self.turn(Page::Scenes);
                self.desk.open(designer::Subject::Desktop);
                self.desk.edit(Edit::Screen(on));
            }
            Action::Paint(stroke) => {
                self.easel.stroke(stroke);
                if matches!(stroke, Stroke::Open(_)) {
                    self.verse.part = music::Part::Canvas;
                    (self.scroll, self.scroll_to) = (0.0, 0.0);
                }
            }
            Action::Part(part) => {
                self.verse.part = part;
                (self.scroll, self.scroll_to) = (0.0, 0.0);
            }
            Action::Draft(edit) => {
                self.desk.edit(edit);
                // The picture that shows it is at the top.
                if matches!(edit, Edit::Open(_)) && self.page == Page::Home {
                    self.scroll_to = 0.0;
                }
            }
            _ => {}
        }
    }

    /// One step back, if there is one before the window closes.
    pub fn back(&mut self) -> bool {
        if self.large {
            self.large = false;
        } else if self.page == Page::Scenes && self.desk.adding {
            self.desk.adding = false;
        } else if self.paints() && (self.easel.adding || self.easel.chosen.is_some()) {
            (self.easel.adding, self.easel.chosen) = (false, None);
        } else if !self.query.is_empty() {
            self.query.clear();
        } else {
            return false;
        }
        true
    }

    /// Scrolls to where the keyboard is.
    pub fn reveal(&mut self, targets: &[(Rect, Action)]) {
        let Some((rect, _)) = self.focus.and_then(|focus| targets.get(focus)) else { return };
        let library = self.page == Page::Music && self.verse.part == music::Part::Stages;
        if matches!(self.page, Page::Scenes | Page::Music) && !library {
            return;
        }
        // Lists on the left do not move.
        let moves = rect.x >= MAIN || self.page == Page::Home;
        let mast = self.focus.is_some_and(|focus| focus + Page::ALL.len() >= targets.len());
        if mast {
            self.scroll_by(0.0);
        } else if moves && rect.y < MAST + 12.0 {
            // What is hidden behind the masthead was moved further up, away from the pointer.
            let y = if rect.bottom() <= 0.0 { rect.y + MAST * 2.0 } else { rect.y };
            self.scroll_by(y - MAST - 60.0);
        } else if moves && rect.bottom() > SIZE.1 - 20.0 {
            self.scroll_by((rect.bottom() - SIZE.1 + 120.0).min(rect.y - MAST - 40.0));
        }
    }

    /// A key that writes something. Only the pages with a search use it.
    pub fn typed(&mut self, letter: char) -> bool {
        if !matches!(self.page, Page::Settings | Page::Wallpapers) {
            return false;
        }
        match letter {
            '\u{8}' => self.query.pop().is_some(),
            letter if !letter.is_control() && self.query.chars().count() < 40 => {
                // A space at the beginning would mean "press this".
                if letter == ' ' && self.query.is_empty() {
                    return false;
                }
                self.query.push(letter);
                (self.scroll, self.scroll_to, self.focus) = (0.0, 0.0, None);
                true
            }
            _ => false,
        }
    }

    pub fn draw(&mut self, stage: &Stage, touch: &mut Touch) -> Next {
        touch.targets.clear();
        let elapsed = self.last.elapsed().as_secs_f32().min(0.05) * 1000.0;
        self.last = Instant::now();
        let quick = stage.design.duration(Motion::Settle);
        self.scroll = approach(self.scroll, self.scroll_to, elapsed, quick * 0.7);
        let (canvas, color) = (stage.canvas, &stage.design.theme.color);
        canvas.clear(color.background);
        self.length = SIZE.1 - MAST;
        let below = Rect::new(0.0, MAST, SIZE.0, SIZE.1 - MAST);
        let mut next = Next::Never;
        canvas.clipped(below, || {
            next = match self.page {
                Page::Home => self.home(stage, touch),
                Page::Scenes => self.designer(stage, touch),
                Page::Wallpapers => self.wallpapers(stage, touch),
                Page::Widgets => self.widgets(stage, touch),
                Page::Music => self.music_page(stage, touch),
                Page::Settings => self.options(stage, touch),
            };
        });
        let most = (self.length - below.h).max(0.0);
        (self.scroll, self.scroll_to) = (self.scroll.min(most), self.scroll_to.min(most));
        next = next.sooner(self.masthead(stage, touch, elapsed));
        if let Some((rect, _)) = self.focus.and_then(|focus| touch.targets.get(focus)).copied() {
            canvas.outline(rect.inset(-3.0), 3.0, 2.5, color.focus);
        }
        if self.scroll != self.scroll_to {
            next = Next::Frame;
        }
        // The window is drawn by a timer, so every picture means a short wait.
        if next == Next::Frame { Next::After(0.012) } else { next }
    }

    /// The name of MOCHI, and the pages as words. Mochi sits on the one that is open.
    fn masthead(&mut self, stage: &Stage, touch: &mut Touch, elapsed: f32) -> Next {
        let (canvas, design) = (stage.canvas, stage.design);
        let color = &design.theme.color;
        canvas.fill(Rect::new(0.0, 0.0, SIZE.0, MAST), 0.0, color.background);
        // The first page has it large already, until that is scrolled away.
        let home = self.page == Page::Home && self.scroll < 170.0;
        if !home {
            canvas.wordmark((EDGE, 26.0), 24.0, color.text, None);
        }
        let line = MAST - 1.0;
        canvas.fill(Rect::new(EDGE, line, SIZE.0 - EDGE * 2.0, 1.0), 0.0, color.text.fade(0.16));
        let gap = 34.0;
        let widths = Page::ALL.map(|(_, label)| canvas.measure(label, Text::Heading).ceil());
        let mut x = SIZE.0 - EDGE - widths.iter().sum::<f32>() - gap * (widths.len() - 1) as f32;
        let mut seat = x;
        for ((page, label), width) in Page::ALL.into_iter().zip(widths) {
            let word = Rect::new(x, 34.0, width, 34.0);
            let state = touch.target(Rect { x: x - 8.0, w: width + 16.0, ..word }, Action::Page(page));
            let on = page == self.page;
            let ink = color.text.fade(if on { 1.0 } else { 0.62 + 0.38 * state.hover });
            canvas.text(word, label, Text::Heading, ink, Align::Left);
            if on {
                canvas.fill(Rect::new(x, line - 3.0, width, 4.0), 0.0, color.text);
                seat = x + width / 2.0;
            }
            x += width + gap;
        }
        // It walks over once and sits down.
        let was = self.seat.unwrap_or(seat);
        let now = approach(was, seat, elapsed, design.duration(Motion::Settle) * 1.3);
        self.seat = Some(now);
        let hop = ((now - seat).abs() / 40.0).min(1.0) * 3.0;
        let face = if now == seat { Expression::Calm } else { Expression::Delighted };
        let width = 38.0;
        // There is one Mochi, and on the first page it is a letter.
        if !home {
            let y = 42.0 - width * 0.76 - hop;
            canvas.mascot(now - width / 2.0, y, width, face, 0.0, &design.theme.mascot);
        }
        if now == seat { Next::Never } else { Next::Frame }
    }

    /// Whether a target should show that it can be used now.
    fn is_lit(&self, touch: &Touch, rect: Rect) -> bool {
        touch.pointer.is_some_and(|(x, y)| rect.contains(x, y)) || self.focus == Some(touch.targets.len() - 1)
    }

    fn music_page(&mut self, stage: &Stage, touch: &mut Touch) -> Next {
        let y = stage.page(
            "Music Verse",
            "Lyrics that fill your screen, or a small player. For the music of any app.",
        );
        let parts =
            music::Part::ALL.map(|(part, label)| (label, part == self.verse.part, Action::Part(part)));
        stage.index(touch, y, &parts);
        match self.verse.part {
            music::Part::Stages => return self.stages(stage, touch),
            music::Part::Canvas => return self.canvas(stage, touch),
            _ => {}
        }
        self.music(stage, Rect::new(MAIN, MAST + 28.0, WIDE, SIZE.1 - MAST - 48.0), touch)
    }
}

/// Black or white, whatever can be read on a colour.
pub fn ink_on(color: Color) -> Color {
    if color.luminance() > 0.3 { Color::rgb(20, 22, 32) } else { Color::WHITE }
}

/// A row of things to choose from: a name, whether it is in use, and what a click does.
type Options<'a> = Vec<(&'a str, bool, Action)>;

impl<'a> Stage<'a> {
    /// The same for another screen.
    fn on(&self, screen: &Screen) -> Stage<'a> {
        let number = (!screen.main).then(|| screen.number());
        let (whole, free, scale) = (screen.whole, screen.free, screen.scale);
        let free =
            Rect::new((free.x - whole.x) / scale, (free.y - whole.y) / scale, free.w / scale, free.h / scale);
        Stage { number, screen: (whole.w / scale, whole.h / scale), free, ..*self }
    }
}

impl Stage<'_> {
    /// Only what can be seen takes clicks. The keyboard finds the rest too, and then the
    /// page moves.
    fn reach(&self, touch: &mut Touch, rect: Rect, action: Action) -> f32 {
        if rect.y < MAST && rect.bottom() > MAST {
            return touch.target(Rect { y: MAST, h: rect.bottom() - MAST, ..rect }, action).hover;
        }
        // The masthead lies on top of what is scrolled behind it.
        let seen = if rect.bottom() <= MAST { Rect { y: rect.y - MAST * 2.0, ..rect } } else { rect };
        touch.target(seen, action).hover
    }

    fn is_seen(&self, rect: Rect) -> bool {
        rect.bottom() > MAST && rect.y < SIZE.1
    }

    /// The name of a page in the narrow column. Returns where the column goes on.
    fn page(&self, name: &str, about: &str) -> f32 {
        let color = &self.design.theme.color;
        let mut y = MAST + 26.0;
        // Long names are broken into two lines, and never set small.
        for word in name.split(' ') {
            y += self.canvas.sign(word, Sign::Page, (EDGE - 2.0, y), COLUMN + 24.0, color.text).h.min(54.0);
        }
        y += 16.0;
        y + self.canvas.paragraph(EDGE, y, COLUMN - 20.0, about, Text::Body, color.text_secondary) + 26.0
    }

    /// The parts of a page as a list of words. The one that is open has a bar before it.
    fn index(&self, touch: &mut Touch, mut y: f32, parts: &[(&str, bool, Action)]) -> f32 {
        let (canvas, color) = (self.canvas, &self.design.theme.color);
        for (label, on, action) in parts {
            let row = Rect::new(EDGE, y, COLUMN, 32.0);
            let hover = self.reach(touch, row, *action);
            let ink = color.text.fade(if *on { 1.0 } else { 0.62 + 0.38 * hover });
            let shift = if *on { 16.0 } else { 0.0 };
            if *on {
                canvas.fill(Rect::new(EDGE, y + 6.0, 4.0, 20.0), 0.0, color.text);
            }
            let style = if *on { Text::Heading } else { Text::Body };
            canvas.text(Rect { x: row.x + shift, w: row.w - shift, ..row }, label, style, ink, Align::Left);
            y += 32.0;
        }
        y + 14.0
    }

    fn rule(&self, x: f32, y: f32, w: f32) {
        let color = self.design.theme.color.text.fade(0.16);
        self.canvas.fill(Rect::new(x, y, w, 1.0), 0.0, color);
    }

    fn heading(&self, x: f32, y: &mut f32, text: &str) {
        let color = self.design.theme.color.text;
        self.canvas.text(Rect::new(x, *y, 500.0, 22.0), text, Text::Heading, color, Align::Left);
        *y += 30.0;
    }

    /// The edge of a picture, and a tick if it is in use.
    fn frame(&self, picture: Rect, lit: bool, on: bool) {
        let color = &self.design.theme.color;
        if on {
            self.canvas.outline(picture.inset(-3.0), 3.0, 3.0, color.text);
            let tick = Rect::new(picture.right() - 22.0, picture.y, 22.0, 22.0);
            self.canvas.fill(tick, 0.0, color.text);
            let ink = color.background;
            self.canvas.icon(Icon::Check, tick.x + 11.0, tick.y + 11.0, 14.0, ink, ink, IconStyle::Line);
        } else if lit {
            self.canvas.outline(picture.inset(-2.0), 2.0, 2.0, color.text);
        } else {
            self.canvas.outline(picture, 0.0, 1.0, color.text.fade(0.12));
        }
    }

    /// The width of a button or an option with these words.
    fn wide(&self, label: &str) -> f32 {
        self.canvas.measure(label, Text::Label).ceil() + 24.0
    }

    /// Something to choose. What is in use is filled with ink. Returns its width.
    fn option(&self, touch: &mut Touch, (x, y): (f32, f32), label: &str, on: bool, action: Action) -> f32 {
        let color = &self.design.theme.color;
        let rect = Rect::new(x, y, self.wide(label), 30.0);
        let hover = self.reach(touch, rect, action);
        if on {
            self.canvas.fill(rect, 3.0, color.text);
            self.canvas.text(rect, label, Text::Label, color.background, Align::Center);
        } else {
            self.canvas.fill(rect, 3.0, color.text.fade(0.05 * hover));
            self.canvas.outline(rect.inset(0.5), 3.0, 1.0, color.text.fade(0.24 + 0.4 * hover));
            self.canvas.text(rect, label, Text::Label, color.text, Align::Center);
        }
        rect.w
    }

    /// Options in as many rows as they need. Returns where the next row would be.
    fn options(&self, touch: &mut Touch, area: Rect, all: Options) -> f32 {
        let (mut x, mut y) = (area.x, area.y);
        for (label, on, action) in all {
            let w = self.wide(label);
            if x + w > area.right() && x > area.x {
                (x, y) = (area.x, y + 36.0);
            }
            x += self.option(touch, (x, y), label, on, action) + 6.0;
        }
        y + 36.0
    }

    /// A button. There is one strong one in view at most. Returns its width.
    fn button(
        &self,
        touch: &mut Touch,
        (x, y): (f32, f32),
        label: &str,
        strong: bool,
        action: Action,
    ) -> f32 {
        let color = &self.design.theme.color;
        let w = self.canvas.measure(label, Text::Label).ceil() + if strong { 44.0 } else { 0.0 };
        let rect = Rect::new(x, y, w, 40.0);
        let hover = self.reach(touch, rect, action);
        if strong {
            self.canvas.fill(rect, 3.0, color.text.mix(color.accent, 0.22 * hover));
            self.canvas.text(rect, label, Text::Label, color.background, Align::Center);
        } else {
            self.canvas.text(rect, label, Text::Label, color.text, Align::Left);
            let line = Rect::new(x, y + 31.0, w, 1.0 + hover);
            self.canvas.fill(line, 0.0, color.text.fade(0.45 + 0.55 * hover));
        }
        w
    }

    /// On or off, with words behind it. Returns its width.
    fn switch(&self, touch: &mut Touch, (x, y): (f32, f32), label: &str, on: bool, choice: Choice) -> f32 {
        let color = &self.design.theme.color;
        let rect = Rect::new(x, y, self.canvas.measure(label, Text::Label) + 56.0, 30.0);
        let hover = self.reach(touch, rect, Action::Choose(choice));
        let track = Rect::new(x, y + 6.0, 38.0, 18.0);
        let knob = |x: f32, fill: Color| {
            self.canvas.fill(Rect::new(x, track.y + 3.0, 14.0, 12.0), 1.0, fill);
        };
        if on {
            self.canvas.fill(track, 2.0, color.text);
            knob(track.right() - 17.0, color.background);
        } else {
            self.canvas.outline(track.inset(0.75), 2.0, 1.5, color.border_strong.mix(color.text, hover));
            knob(track.x + 3.0, color.border_strong);
        }
        let words = Rect { x: x + 50.0, w: rect.w - 48.0, ..rect };
        self.canvas.text(words, label, Text::Label, color.text, Align::Left);
        rect.w
    }

    /// A field for what is typed. It listens all the time, so there is nothing to click.
    fn search(&self, y: f32, query: &str, hint: &str) -> f32 {
        let (canvas, color) = (self.canvas, &self.design.theme.color);
        let row = Rect::new(EDGE, y, COLUMN, 34.0);
        let (text, ink) = if query.is_empty() { (hint, color.text_secondary) } else { (query, color.text) };
        canvas.text(row, text, Text::Body, ink, Align::Left);
        if !query.is_empty() {
            let w = canvas.measure(query, Text::Body);
            canvas.fill(Rect::new(EDGE + w + 2.0, y + 8.0, 1.5, 18.0), 0.0, color.text);
        }
        canvas.fill(Rect::new(EDGE, y + 33.0, COLUMN, 1.5), 0.0, color.text);
        y + 52.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_reach_every_target_and_arrows_go_where_they_point() {
        let at = |x: f32, y: f32| (Rect::new(x, y, 80.0, 40.0), Action::OpenNotch);
        let grid = [at(0.0, 0.0), at(100.0, 0.0), at(0.0, 60.0), at(100.0, 60.0)];
        assert_eq!(step(&grid, None, Step::Tab { back: false }), Some(0));
        assert_eq!(step(&grid, Some(3), Step::Tab { back: false }), Some(0));
        assert_eq!(step(&grid, Some(0), Step::Tab { back: true }), Some(3));
        assert_eq!(step(&grid, Some(0), Step::Arrow(1.0, 0.0)), Some(1));
        assert_eq!(step(&grid, Some(1), Step::Arrow(0.0, 1.0)), Some(3));
        assert_eq!(step(&grid, Some(3), Step::Arrow(-1.0, 0.0)), Some(2));
        assert_eq!(step(&grid, Some(2), Step::Arrow(0.0, 1.0)), Some(2), "nothing is further down");
        assert_eq!(step(&[], None, Step::Arrow(0.0, 1.0)), None);
    }

    #[test]
    fn typing_searches_only_where_there_is_something_to_search() {
        let mut studio = Studio::default();
        assert!(!studio.typed('a'));
        studio.turn(Page::Settings);
        assert!(!studio.typed(' ') && studio.typed('n') && studio.typed('o') && studio.typed(' '));
        assert_eq!(studio.query, "no ");
        assert!(studio.typed('\u{8}') && !studio.typed('\u{1b}'));
        studio.turn(Page::Home);
        assert!(studio.query.is_empty());
    }
}
