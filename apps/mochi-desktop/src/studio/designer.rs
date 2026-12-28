//! The scene designer. It works on a draft: nothing on the desktop changes until the
//! person uses it, and every step can be taken back.

use mochi_design::ThemeId;
use mochi_design::tokens::{Sign, Text};
use mochi_paint::{Align, Rect};

use super::mini::size_label;
use super::{EDGE, MAIN, MAST, Options, SIZE, Stage, Studio, WIDE};
use crate::colors::Gradient;
use crate::dock::{Hiding, Place};
use crate::effects::Effect;
use crate::menu::Choice;
use crate::notch::{Form, Paint};
use crate::player::Next;
use crate::scenes::Scene;
use crate::settings::{Placed, SetupBar, Wall, WidgetSize};
use crate::setups::{Arrangement, DockLook, MusicLook, NotchLook, Setup, places};
use crate::skins::Skin;
use crate::touch::{Action, Touch};
use crate::verse::piece::Start;
use crate::verse::{Mix, Preset};
use crate::widgets::{self, Group, Widget};

/// Where a scene comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Subject {
    /// The desktop as it is now.
    #[default]
    Desktop,
    Setup(Setup),
    /// One of the person's own.
    Mine(usize),
}

/// What can be chosen in a scene.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layer {
    #[default]
    Wallpaper,
    Look,
    Notch,
    Music,
    Dock,
    Widget(Widget),
}

impl Layer {
    const ALL: [(Self, &'static str); 5] = [
        (Self::Wallpaper, "Wallpaper"),
        (Self::Look, "Colours and look"),
        (Self::Notch, "Notch"),
        (Self::Music, "MusicVerse"),
        (Self::Dock, "Taskbar and dock"),
    ];
}

/// One step in the designer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Open(Subject),
    Layer(Layer),
    Undo,
    Redo,
    Grid,
    Guides,
    /// Work on another screen.
    Screen(Option<u8>),
    /// Show the widgets that can be added, or stop.
    Adding,
    Add(Widget),
    Remove(Widget),
    Theme(ThemeId),
    Wallpaper(Option<Scene>),
    Skin(Skin),
    Effect(Effect),
    Size(WidgetSize),
    WidgetSkin(Option<Skin>),
    WidgetEffect(Option<Effect>),
    WidgetSize(Option<WidgetSize>),
    NotchOn,
    NotchForm(Form),
    NotchPaint(Paint),
    NotchColors(Gradient),
    /// Whether the scene says anything about music, and whether it shows it.
    MusicKeep,
    MusicOn,
    Music(Preset),
    Stage(Start),
    DockPlace(Place),
    DockHiding(Hiding),
    DockSize(WidgetSize),
}

/// Files and the desktop itself, which the designer cannot change alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Use,
    Save,
    SaveAs,
    Rename(usize),
    Copy,
    Forget(usize),
    Export,
    Bring,
    Folder,
}

/// More steps than this cannot be taken back.
const MOST: usize = 100;
/// The distance at which something snaps, and the grid, in DIPs of the screen.
const NEAR: f32 = 10.0;
const GRID: f32 = 24.0;

struct Held {
    kind: Widget,
    /// Where on it the pointer is, in DIPs of the screen.
    grip: (f32, f32),
    before: Arrangement,
    moved: bool,
}

pub struct Designer {
    pub draft: Option<Arrangement>,
    pub subject: Subject,
    pub layer: Layer,
    /// Something was changed that is not in the scene it came from.
    pub changed: bool,
    pub adding: bool,
    /// The number of the screen that is worked on, or `None` for the main one.
    pub on: Option<u8>,
    pub grid: bool,
    pub no_guides: bool,
    past: Vec<Arrangement>,
    future: Vec<Arrangement>,
    /// After how many steps it was as it was opened, used or saved.
    clean: Option<usize>,
    held: Option<Held>,
    /// Lines that say why something snapped: upright or not, and where.
    lines: Vec<(bool, f32)>,
    /// Where the small screen was drawn, and what it shows.
    board: Rect,
    screen: (f32, f32),
    free: Rect,
    taken: Vec<Rect>,
}

impl Default for Designer {
    fn default() -> Self {
        Self {
            draft: None,
            subject: Subject::default(),
            layer: Layer::default(),
            changed: false,
            adding: false,
            on: None,
            grid: false,
            no_guides: false,
            past: Vec::new(),
            future: Vec::new(),
            clean: Some(0),
            held: None,
            lines: Vec::new(),
            board: Rect::default(),
            screen: (1.0, 1.0),
            free: Rect::default(),
            taken: Vec::new(),
        }
    }
}

impl Designer {
    /// The desktop of this person as a scene that can be moved to other screens.
    fn desktop(stage: &Stage) -> Arrangement {
        let now = Arrangement::of(stage.settings);
        // Where MusicVerse is belongs to this PC, and must not get lost here.
        Arrangement { music: now.music.clone(), ..now.portable(&stage.outside.rooms()) }
    }

    /// An untouched view of the desktop shows what is there now.
    pub fn follow(&mut self, stage: &Stage) {
        (self.screen, self.free) = (stage.screen, stage.free);
        if let Subject::Mine(index) = self.subject
            && index >= stage.scenes.len()
        {
            (self.subject, self.changed, self.draft) = (Subject::Desktop, false, None);
        }
        // What is held is not a change yet, but it must not jump back either.
        let untouched = self.subject == Subject::Desktop && !self.changed && self.held.is_none();
        if self.draft.is_none() || untouched {
            self.draft = Some(match self.subject {
                Subject::Desktop => Self::desktop(stage),
                Subject::Setup(setup) => setup.scene(),
                Subject::Mine(index) => stage.scenes[index].scene.clone(),
            });
        }
        if let (Layer::Widget(kind), Some(draft)) = (self.layer, &self.draft)
            && !draft.widgets.iter().any(|widget| widget.kind == kind)
        {
            self.layer = Layer::default();
        }
    }

    /// Everything starts again with this scene.
    pub fn open(&mut self, subject: Subject) {
        let (grid, no_guides, layer, on) = (self.grid, self.no_guides, self.layer, self.on);
        *self = Self { subject, grid, no_guides, layer, on, ..Default::default() };
    }

    fn keep(&mut self, before: Arrangement) {
        // The steps that are thrown away may have led to what was used.
        self.clean = self.clean.filter(|clean| *clean <= self.past.len());
        self.past.push(before);
        if self.past.len() > MOST {
            self.past.remove(0);
            self.clean = self.clean.and_then(|clean| clean.checked_sub(1));
        }
        self.future.clear();
        self.compare();
    }

    fn compare(&mut self) {
        self.changed = self.clean != Some(self.past.len());
    }

    /// What is there now was used or saved.
    pub fn settle(&mut self) {
        self.clean = Some(self.past.len());
        self.changed = false;
    }

    pub fn undo(&mut self) {
        if let Some(before) = self.past.pop() {
            self.future.extend(self.draft.replace(before));
            self.compare();
        }
    }

    pub fn redo(&mut self) {
        if let Some(after) = self.future.pop() {
            self.past.extend(self.draft.replace(after));
            self.compare();
        }
    }

    /// Does one step. What changes the draft can be taken back.
    pub fn edit(&mut self, edit: Edit) {
        match edit {
            Edit::Open(subject) => return self.open(subject),
            Edit::Layer(layer) => {
                (self.layer, self.adding) = (layer, false);
                return;
            }
            Edit::Undo => return self.undo(),
            Edit::Redo => return self.redo(),
            Edit::Grid => {
                self.grid = !self.grid;
                return;
            }
            Edit::Guides => {
                self.no_guides = !self.no_guides;
                return;
            }
            Edit::Adding => {
                self.adding = !self.adding;
                return;
            }
            Edit::Screen(on) => {
                (self.on, self.layer) = (on, Layer::default());
                return;
            }
            _ => {}
        }
        let Some(draft) = &mut self.draft else { return };
        let before = draft.clone();
        let chosen = if let Layer::Widget(kind) = self.layer { Some(kind) } else { None };
        let mut one = draft.widgets.iter_mut().find(|widget| Some(widget.kind) == chosen);
        match edit {
            Edit::Add(kind) => {
                draft.widgets.retain(|widget| widget.kind != kind);
                draft.widgets.push(Placed { screen: self.on, ..Placed::new(kind) });
                self.layer = Layer::Widget(kind);
            }
            Edit::Remove(kind) => {
                draft.widgets.retain(|widget| widget.kind != kind);
                self.layer = Layer::default();
            }
            Edit::Theme(theme) => draft.theme = theme,
            Edit::Wallpaper(scene) => {
                let name = scene.map(Scene::slug).unwrap_or_default().to_owned();
                match self.on {
                    None => draft.wallpaper = name,
                    Some(screen) => {
                        let walls = draft.walls.get_or_insert_default();
                        walls.retain(|wall| wall.screen != screen);
                        // Nothing of its own: the same as on the main one.
                        if scene.is_some() {
                            walls.push(Wall { screen, wallpaper: name });
                        }
                    }
                }
            }
            Edit::Skin(skin) => {
                draft.skin = skin;
                draft.widgets.iter_mut().for_each(|widget| widget.skin = None);
            }
            Edit::Effect(effect) => {
                draft.effect = effect;
                draft.widgets.iter_mut().for_each(|widget| widget.effect = None);
            }
            Edit::Size(size) => {
                draft.size = Some(size);
                draft.widgets.iter_mut().for_each(|widget| widget.size = None);
            }
            Edit::WidgetSkin(skin) => one.iter_mut().for_each(|widget| widget.skin = skin),
            Edit::WidgetEffect(effect) => one.iter_mut().for_each(|widget| widget.effect = effect),
            Edit::WidgetSize(size) => one.iter_mut().for_each(|widget| widget.size = size),
            Edit::NotchOn | Edit::NotchForm(_) | Edit::NotchPaint(_) | Edit::NotchColors(_) => {
                let mut look = draft.notch.unwrap_or(NotchLook {
                    on: true,
                    form: Form::default(),
                    paint: Paint::default(),
                    colors: Gradient::default(),
                    glow: false,
                });
                match edit {
                    Edit::NotchForm(form) => (look.on, look.form) = (true, form),
                    Edit::NotchPaint(paint) => (look.on, look.paint) = (true, paint),
                    Edit::NotchColors(colors) => (look.on, look.colors) = (true, colors),
                    _ => look.on = !look.on,
                }
                draft.notch = Some(look);
            }
            Edit::MusicKeep | Edit::MusicOn | Edit::Music(_) | Edit::Stage(_) => {
                let mut look = draft.music.take().unwrap_or(MusicLook {
                    on: false,
                    player_moved: None,
                    lyrics_moved: None,
                    mix: Mix::default(),
                    stage: None,
                });
                match edit {
                    Edit::Music(preset) => (look.on, look.mix, look.stage) = (true, preset.mix(), None),
                    Edit::Stage(start) => (look.on, look.stage) = (true, Some(start.piece())),
                    Edit::MusicOn => look.on = !look.on,
                    _ => {}
                }
                draft.music = (edit != Edit::MusicKeep).then_some(look);
            }
            Edit::DockPlace(_) | Edit::DockHiding(_) | Edit::DockSize(_) => {
                let mut look = draft.dock.unwrap_or(DockLook {
                    place: Place::default(),
                    hiding: Hiding::default(),
                    size: WidgetSize::default(),
                });
                match edit {
                    Edit::DockPlace(place) => look.place = place,
                    Edit::DockHiding(hiding) => look.hiding = hiding,
                    Edit::DockSize(size) => look.size = size,
                    _ => {}
                }
                draft.dock = Some(look);
            }
            _ => {}
        }
        if *draft != before {
            self.keep(before);
        }
    }

    /// From the window to the screen that it shows.
    fn on_screen(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let scale = self.board.w.max(1.0) / self.screen.0.max(1.0);
        ((x - self.board.x) / scale, (y - self.board.y) / scale)
    }

    fn places(&self) -> Vec<(Placed, Rect, f32)> {
        self.draft.as_ref().map_or_else(Vec::new, |draft| places(draft, self.on, self.free, &self.taken))
    }

    /// Takes hold of a widget. Returns false if there is none.
    pub fn grab(&mut self, at: (f32, f32)) -> bool {
        if !self.board.contains(at.0, at.1) {
            return false;
        }
        let (x, y) = self.on_screen(at);
        let Some((placed, place, _)) = self.places().into_iter().find(|(_, r, _)| r.contains(x, y)) else {
            return false;
        };
        let Some(draft) = &mut self.draft else { return false };
        let before = draft.clone();
        // The last one makes room for all others, so they stay where they are.
        if let Some(index) = draft.widgets.iter().position(|widget| widget.kind == placed.kind) {
            let widget = draft.widgets.remove(index);
            draft.widgets.push(widget);
        }
        (self.layer, self.adding) = (Layer::Widget(placed.kind), false);
        self.held = Some(Held { kind: placed.kind, grip: (x - place.x, y - place.y), before, moved: false });
        true
    }

    /// Moves what is held. Returns whether something changed.
    pub fn drag(&mut self, at: (f32, f32)) -> bool {
        let (x, y) = self.on_screen(at);
        let Some(held) = &self.held else { return false };
        let (kind, grip) = (held.kind, held.grip);
        let Some((_, place, _)) = self.places().into_iter().find(|(w, ..)| w.kind == kind) else {
            return false;
        };
        let wanted = Rect { x: x - grip.0, y: y - grip.1, ..place };
        // A click is not a move.
        if !held.moved && (wanted.x - place.x).hypot(wanted.y - place.y) < 6.0 {
            return false;
        }
        let to = self.snapped(kind, wanted);
        self.put(kind, to);
        if let Some(held) = &mut self.held {
            held.moved = true;
        }
        true
    }

    pub fn drop(&mut self) -> bool {
        self.lines.clear();
        let Some(held) = self.held.take() else { return false };
        if held.moved {
            self.keep(held.before);
        } else {
            self.draft = Some(held.before);
        }
        true
    }

    /// With the keyboard, in DIPs of the screen.
    pub fn nudge(&mut self, (dx, dy): (f32, f32)) -> bool {
        let Layer::Widget(kind) = self.layer else { return false };
        let Some((_, place, _)) = self.places().into_iter().find(|(w, ..)| w.kind == kind) else {
            return false;
        };
        let Some(before) = self.draft.clone() else { return false };
        self.put(kind, (place.x + dx, place.y + dy));
        if self.draft.as_ref() != Some(&before) {
            self.keep(before);
        }
        true
    }

    fn put(&mut self, kind: Widget, (x, y): (f32, f32)) {
        let free = self.free;
        let Some(draft) = &mut self.draft else { return };
        let all = draft.size.unwrap_or_default();
        if let Some(widget) = draft.widgets.iter_mut().find(|widget| widget.kind == kind) {
            let (w, h) = (kind.size().0 * widget.scale(all), kind.size().1 * widget.scale(all));
            let part = |at: f32, room: f32| ((at / room.max(1.0)).clamp(0.0, 1.0) * 10_000.0).round() as u16;
            widget.spot = Some((part(x - free.x, free.w - w), part(y - free.y, free.h - h)));
        }
    }

    /// The nearest edge or middle of something else, or a line of the grid.
    fn snapped(&mut self, kind: Widget, card: Rect) -> (f32, f32) {
        let free = self.free;
        let others: Vec<Rect> =
            self.places().into_iter().filter(|(w, ..)| w.kind != kind).map(|(_, r, _)| r).collect();
        self.lines.clear();
        let mut found = (card.x, card.y);
        let axes = [(true, card.x, card.w), (false, card.y, card.h)];
        for (upright, start, length) in axes {
            let span = |r: &Rect| if upright { (r.x, r.w) } else { (r.y, r.h) };
            let mut best: Option<(f32, f32, f32)> = None;
            let mut offer = |line: f32, to: f32| {
                let far = (to - start).abs();
                if far <= NEAR && best.is_none_or(|(least, ..)| far < least) {
                    best = Some((far, to, line));
                }
            };
            if !self.no_guides {
                let (from, room) = span(&free);
                let gap = widgets::GAP;
                offer(from + gap, from + gap);
                offer(from + room - gap, from + room - gap - length);
                offer(from + room / 2.0, from + (room - length) / 2.0);
                for other in &others {
                    let (from, long) = span(other);
                    offer(from, from);
                    offer(from + long, from + long - length);
                    offer(from + long / 2.0, from + (long - length) / 2.0);
                    offer(from + long, from + long + gap);
                    offer(from, from - gap - length);
                }
            }
            let to = if let Some((_, to, line)) = best {
                self.lines.push((upright, line));
                to
            } else if self.grid {
                let from = span(&free).0;
                from + ((start - from) / GRID).round() * GRID
            } else {
                start
            };
            if upright { found.0 = to } else { found.1 = to }
        }
        found
    }
}

/// A scene in a few words.
pub fn contents(stage: &Stage, scene: &Arrangement) -> Vec<(&'static str, String)> {
    let wallpaper = match Scene::from_slug(&scene.wallpaper) {
        Some(known) => known.label().to_owned(),
        None if scene.wallpaper.is_empty() => "Your Windows wallpaper".to_owned(),
        None => "Your film or picture".to_owned(),
    };
    let count = scene.widgets.len();
    let mut names: Vec<_> = scene.widgets.iter().take(3).map(|widget| widget.kind.label()).collect();
    let more = format!("{} more", count.saturating_sub(3));
    if count > 3 {
        names.push(&more);
    }
    let notch = match scene.notch.unwrap_or_else(|| NotchLook::of(stage.settings)) {
        NotchLook { on: false, .. } => "Off",
        look => look.form.label(),
    };
    let music = match &scene.music {
        None => "Stays as it is",
        Some(MusicLook { on: false, .. }) => "Off",
        Some(MusicLook { stage: Some(piece), .. }) => piece.from.label(),
        Some(look) => {
            Preset::ALL.iter().find(|preset| preset.mix() == look.mix).map_or("Your own", |p| p.label())
        }
    };
    vec![
        ("Wallpaper", wallpaper),
        ("Colours", scene.theme.label().to_owned()),
        ("Look", scene.skin.label().to_owned()),
        ("Widgets", if names.is_empty() { "None".to_owned() } else { names.join(", ") }),
        ("Notch", notch.to_owned()),
        ("MusicVerse", music.to_owned()),
    ]
}

impl Studio {
    /// What the scene is called.
    pub(super) fn scene_name(&self, stage: &Stage) -> String {
        match self.desk.subject {
            Subject::Desktop => "Your desktop".to_owned(),
            Subject::Setup(setup) => setup.label().to_owned(),
            Subject::Mine(index) => stage.scenes.get(index).map(|s| s.name.clone()).unwrap_or_default(),
        }
    }

    pub(super) fn designer(&mut self, stage: &Stage, touch: &mut Touch) -> Next {
        // A screen that was taken away cannot be worked on.
        let screen = stage.outside.numbered(self.desk.on).filter(|_| self.desk.on.is_some());
        let there = screen.map(|screen| stage.on(screen));
        self.desk.on = there.as_ref().and_then(|there| there.number);
        let stage = there.as_ref().unwrap_or(stage);
        self.desk.follow(stage);
        let (canvas, color) = (stage.canvas, &stage.design.theme.color);
        self.scene_list(stage, touch);
        let Some(draft) = self.desk.draft.clone() else { return Next::Never };

        // What it is called, and the tools.
        let top = MAST + 20.0;
        let name = self.scene_name(stage);
        let shown = if self.desk.changed { format!("{name}, changed") } else { name };
        let aspect = stage.screen.0 / stage.screen.1.max(1.0);
        let width = (430.0 * aspect).min(676.0);
        let board = Rect::new(MAIN, top + 42.0, width, width / aspect);
        canvas.text(Rect::new(MAIN, top, 250.0, 30.0), &shown, Text::Heading, color.text, Align::Left);
        let tools = [
            ("Add a widget", self.desk.adding, Edit::Adding),
            ("Guides", !self.desk.no_guides, Edit::Guides),
            ("Grid", self.desk.grid, Edit::Grid),
        ];
        let mut x = board.right();
        for (label, on, edit) in tools {
            x -= stage.wide(label);
            stage.option(touch, (x, top), label, on, Action::Draft(edit));
            x -= 6.0;
        }
        for (label, free, edit) in [
            ("Redo", !self.desk.future.is_empty(), Edit::Redo),
            ("Undo", !self.desk.past.is_empty(), Edit::Undo),
        ] {
            x -= stage.wide(label);
            if free {
                stage.option(touch, (x, top), label, false, Action::Draft(edit));
            } else {
                let rect = Rect::new(x, top, stage.wide(label), 30.0);
                canvas.text(rect, label, Text::Label, color.text.fade(0.35), Align::Center);
            }
            x -= 6.0;
        }

        self.mini.draw(stage, board, &draft);
        stage.frame(board, false, false);
        self.board_targets(stage, board, &draft, touch);
        self.files(stage, touch, board.right() + 24.0, board.y);

        // The layers, and what can be changed about the chosen one.
        let mut y = board.bottom() + 16.0;
        let mut layers: Options = Layer::ALL
            .iter()
            .map(|(layer, label)| {
                let on = *layer == self.desk.layer && !self.desk.adding;
                (*label, on, Action::Draft(Edit::Layer(*layer)))
            })
            .collect();
        if let Layer::Widget(kind) = self.desk.layer {
            layers.push((kind.label(), !self.desk.adding, Action::Draft(Edit::Layer(self.desk.layer))));
        }
        y = stage.options(touch, Rect::new(MAIN, y, WIDE, 0.0), layers) + 6.0;
        stage.rule(MAIN, y, WIDE);
        y += 12.0;
        if stage.outside.screens.len() > 1 {
            let screens = stage.outside.screens.iter().map(|screen| {
                let number = (!screen.main).then(|| screen.number());
                let label = if screen.main {
                    "Main screen".to_owned()
                } else {
                    format!("Screen {}", screen.number())
                };
                (label, number)
            });
            let screens: Vec<_> = screens.collect();
            let all = screens.iter().map(|(label, number)| {
                (label.as_str(), *number == self.desk.on, Action::Draft(Edit::Screen(*number)))
            });
            y = stage.options(touch, Rect::new(MAIN, y, WIDE, 0.0), all.collect()) + 4.0;
        }
        if self.desk.adding {
            self.additions(stage, touch, y, &draft);
        } else {
            self.inspector(stage, touch, y, &draft);
        }
        Next::Never
    }

    fn scene_list(&mut self, stage: &Stage, touch: &mut Touch) {
        let mut y = stage.page("Scenes", "") - 26.0 - self.scroll;
        let (canvas, color) = (stage.canvas, &stage.design.theme.color);
        let top = MAST + 88.0;
        let subject = self.desk.subject;
        canvas.clipped(Rect::new(0.0, top, MAIN - 16.0, SIZE.1 - top), || {
            let mut row = |y: &mut f32, label: &str, to: Subject| {
                let rect = Rect::new(EDGE, *y, super::COLUMN, 28.0);
                let on = to == subject;
                // Rows that are scrolled away must not take clicks from the title.
                let hover = if rect.y >= top - 4.0 {
                    stage.reach(touch, rect, Action::Draft(Edit::Open(to)))
                } else {
                    0.0
                };
                if on {
                    canvas.fill(Rect::new(EDGE, *y + 5.0, 4.0, 18.0), 0.0, color.text);
                }
                let shift = if on { 16.0 } else { 0.0 };
                let style = if on { Text::Heading } else { Text::Body };
                let ink = color.text.fade(if on { 1.0 } else { 0.62 + 0.38 * hover });
                canvas.text(
                    Rect { x: rect.x + shift, w: rect.w - shift, ..rect },
                    label,
                    style,
                    ink,
                    Align::Left,
                );
                *y += 28.0;
            };
            row(&mut y, "Your desktop", Subject::Desktop);
            y += 10.0;
            for setup in Setup::ALL {
                row(&mut y, setup.label(), Subject::Setup(setup));
            }
            y += 14.0;
            let words = Rect::new(EDGE, y, super::COLUMN, 24.0);
            canvas.text(words, "Your own scenes", Text::Label, color.text, Align::Left);
            y += 28.0;
            for (index, scene) in stage.scenes.iter().enumerate() {
                row(&mut y, &scene.name, Subject::Mine(index));
            }
            if stage.scenes.is_empty() {
                let text = "None yet. Change something and choose \"Save as\".";
                y += canvas.paragraph(EDGE, y, super::COLUMN, text, Text::Body, color.text_secondary);
            }
        });
        self.length = y + self.scroll - MAST + 24.0;
    }

    /// Each widget can be taken, and shows whether it is chosen.
    fn board_targets(&mut self, stage: &Stage, board: Rect, draft: &Arrangement, touch: &mut Touch) {
        let desk = &mut self.desk;
        let notch = draft.notch.map_or(stage.settings.notch, |notch| notch.on);
        let notch = notch && stage.settings.notch_screen == stage.number;
        desk.board = board;
        desk.taken = if notch { vec![widgets::notch_area(stage.screen, 1.0)] } else { Vec::new() };
        let (canvas, color) = (stage.canvas, &stage.design.theme.color);
        let scale = board.w / stage.screen.0;
        let small =
            |r: Rect| Rect::new(board.x + r.x * scale, board.y + r.y * scale, r.w * scale, r.h * scale);
        let line = color.accent;
        canvas.clipped(board, || {
            if desk.grid && desk.held.is_some() {
                let free = small(stage.free);
                let step = GRID * scale;
                for index in 1..(free.w / step) as usize {
                    let x = free.x + step * index as f32;
                    canvas.fill(Rect::new(x, free.y, 0.6, free.h), 0.0, line.fade(0.35));
                }
                for index in 1..(free.h / step) as usize {
                    let y = free.y + step * index as f32;
                    canvas.fill(Rect::new(free.x, y, free.w, 0.6), 0.0, line.fade(0.35));
                }
            }
            for (upright, at) in &desk.lines {
                let rect = if *upright {
                    Rect::new(board.x + at * scale - 0.75, board.y, 1.5, board.h)
                } else {
                    Rect::new(board.x, board.y + at * scale - 0.75, board.w, 1.5)
                };
                canvas.fill(rect, 0.0, line);
            }
            for (placed, place, _) in desk.places() {
                let rect = small(place);
                let layer = Layer::Widget(placed.kind);
                let state = touch.target(rect, Action::Draft(Edit::Layer(layer)));
                if desk.layer == layer {
                    canvas.outline(rect.inset(-3.0), 2.0, 2.0, line);
                    for (x, y) in [
                        (rect.x, rect.y),
                        (rect.right(), rect.y),
                        (rect.x, rect.bottom()),
                        (rect.right(), rect.bottom()),
                    ] {
                        let (dx, dy) =
                            (if x > rect.x { 3.0 } else { -3.0 }, if y > rect.y { 3.0 } else { -3.0 });
                        canvas.fill(Rect::new(x + dx - 3.0, y + dy - 3.0, 6.0, 6.0), 0.0, line);
                    }
                } else if state.hover > 0.0 {
                    canvas.outline(rect.inset(-2.0), 2.0, 1.5, line.fade(0.8));
                }
            }
        });
    }

    /// Everything about files, beside the small screen.
    fn files(&self, stage: &Stage, touch: &mut Touch, x: f32, y: f32) {
        let color = &stage.design.theme.color;
        let choose = |step: Step| Action::Choose(Choice::Scene(step));
        let mut y = y;
        let used = self.desk.subject == Subject::Desktop && !self.desk.changed;
        if used {
            let words = Rect::new(x, y, 124.0, 40.0);
            stage.canvas.text(words, "In use", Text::Label, color.text_secondary, Align::Left);
        } else {
            stage.button(touch, (x, y), "Use it", true, choose(Step::Use));
        }
        y += 54.0;
        let mine = if let Subject::Mine(index) = self.desk.subject { Some(index) } else { None };
        let mut list: Vec<(&str, Action)> = Vec::new();
        if mine.is_some() && self.desk.changed {
            list.push(("Save", choose(Step::Save)));
        }
        list.push(("Save as…", choose(Step::SaveAs)));
        if let Some(index) = mine {
            list.push(("Rename…", choose(Step::Rename(index))));
            list.push(("Duplicate", choose(Step::Copy)));
            list.push(("Delete…", choose(Step::Forget(index))));
        }
        list.push(("Export…", choose(Step::Export)));
        list.push(("Import…", choose(Step::Bring)));
        if !stage.scenes.is_empty() {
            list.push(("Folder…", choose(Step::Folder)));
        }
        if stage.settings.before.is_some() {
            list.push(("Go back", Action::Choose(Choice::Undo)));
        }
        for (label, action) in list {
            stage.button(touch, (x, y), label, false, action);
            y += 38.0;
        }
    }

    fn additions(&mut self, stage: &Stage, touch: &mut Touch, y: f32, draft: &Arrangement) {
        let area = Rect::new(MAIN, y, WIDE, 0.0);
        let groups = Group::ALL.map(|group| (group.label(), group == self.group, Action::Group(group)));
        let y = stage.options(touch, area, groups.into()) + 8.0;
        let free = self.group.widgets().filter(|kind| !draft.widgets.iter().any(|w| w.kind == *kind));
        let mut x = area.x;
        let mut line = y;
        for kind in free {
            let w = stage.canvas.measure(kind.label(), Text::Label).ceil();
            if x + w > area.right() {
                (x, line) = (area.x, line + 34.0);
            }
            stage.button(touch, (x, line - 5.0), kind.label(), false, Action::Draft(Edit::Add(kind)));
            x += w + 24.0;
        }
    }

    fn inspector(&mut self, stage: &Stage, touch: &mut Touch, mut y: f32, draft: &Arrangement) {
        let color = &stage.design.theme.color;
        let edit = Action::Draft;
        let row = |touch: &mut Touch, y: &mut f32, name: &str, options: Options| {
            let words = Rect::new(MAIN, *y, 96.0, 30.0);
            stage.canvas.text(words, name, Text::Body, color.text_secondary, Align::Left);
            *y = stage.options(touch, Rect::new(MAIN + 96.0, *y, WIDE - 96.0, 0.0), options);
        };
        let note = |y: f32, text: &str| {
            stage.canvas.paragraph(MAIN, y, WIDE, text, Text::Body, color.text_secondary);
        };
        match self.desk.layer {
            Layer::Wallpaper => {
                let wall = draft.wall(self.desk.on);
                let now = Scene::from_slug(wall);
                let own = draft.walls.iter().flatten().any(|wall| Some(wall.screen) == self.desk.on);
                let (label, on) = match self.desk.on {
                    None => ("Yours from Windows", wall.is_empty()),
                    Some(_) => ("The same as on the main screen", !own),
                };
                let now = now.filter(|_| self.desk.on.is_none() || own);
                let mut all: Options = vec![(label, on, edit(Edit::Wallpaper(None)))];
                all.extend(
                    Scene::ALL.map(|one| (one.label(), now == Some(one), edit(Edit::Wallpaper(Some(one))))),
                );
                y = stage.options(touch, Rect::new(MAIN, y, WIDE, 0.0), all);
                if draft.has_own_wallpaper() {
                    note(
                        y,
                        "This scene uses your own film or picture. An exported scene does not contain it.",
                    );
                }
            }
            Layer::Look => {
                let themes = ThemeId::ALL.map(|t| (t.label(), t == draft.theme, edit(Edit::Theme(t))));
                row(touch, &mut y, "Colours", themes.into());
                let skins = Skin::ALL.map(|s| (s.label(), s == draft.skin, edit(Edit::Skin(s))));
                row(touch, &mut y, "Look", skins.into());
                let effects = Effect::ALL.map(|e| (e.label(), e == draft.effect, edit(Edit::Effect(e))));
                row(touch, &mut y, "Made of", effects.into());
                let size = draft.size.unwrap_or_default();
                let sizes = WidgetSize::ALL.map(|s| (s.label(), s == size, edit(Edit::Size(s))));
                row(touch, &mut y, "Widgets", sizes.into());
            }
            Layer::Notch => {
                let look = draft.notch.unwrap_or_else(|| NotchLook::of(stage.settings));
                row(
                    touch,
                    &mut y,
                    "Notch",
                    vec![(if look.on { "Shown" } else { "Hidden" }, look.on, edit(Edit::NotchOn))],
                );
                let forms =
                    Form::ALL.map(|f| (f.label(), look.on && f == look.form, edit(Edit::NotchForm(f))));
                row(touch, &mut y, "Shape", forms.into());
                let paints =
                    Paint::ALL.map(|p| (p.label(), look.on && p == look.paint, edit(Edit::NotchPaint(p))));
                row(touch, &mut y, "Filled with", paints.into());
                if look.paint != Paint::Black {
                    let colors = Gradient::ALL
                        .map(|c| (c.label(), look.on && c == look.colors, edit(Edit::NotchColors(c))));
                    row(touch, &mut y, "Colours", colors.into());
                }
            }
            Layer::Music => {
                let look = draft.music.as_ref();
                let on = look.is_some_and(|look| look.on);
                let states = vec![
                    ("Leave as it is", look.is_none(), edit(Edit::MusicKeep)),
                    (if on { "Shown" } else { "Show it" }, on, edit(Edit::MusicOn)),
                ];
                row(touch, &mut y, "MusicVerse", states);
                let presets = Preset::ALL.iter().map(|p| {
                    let on = look.is_some_and(|l| l.on && l.stage.is_none() && l.mix == p.mix());
                    (p.label(), on, edit(Edit::Music(*p)))
                });
                let starts = Start::READY.iter().map(|start| {
                    let own = look.and_then(|l| l.stage.as_ref()).filter(|_| on);
                    (start.label(), own.is_some_and(|piece| piece.from == *start), edit(Edit::Stage(*start)))
                });
                row(touch, &mut y, "Composition", starts.collect());
                row(touch, &mut y, "Or a theme", presets.collect());
            }
            Layer::Dock => {
                let bar = stage.settings.setup_bar;
                let bars = SetupBar::ALL.map(|b| (b.label(), b == bar, Action::Choose(Choice::SetupBar(b))));
                row(touch, &mut y, "Scenes may", bars.into());
                if bar == SetupBar::Dock {
                    let look = draft.dock.unwrap_or_else(|| DockLook::of(stage.settings));
                    let places = Place::ALL.iter().filter(|p| **p != Place::Custom);
                    let places = places.map(|p| (p.label(), *p == look.place, edit(Edit::DockPlace(*p))));
                    row(touch, &mut y, "Place", places.collect());
                    let hidings = Hiding::ALL
                        .iter()
                        .map(|h| (h.label(), *h == look.hiding, edit(Edit::DockHiding(*h))));
                    row(touch, &mut y, "Goes away", hidings.collect());
                    let sizes = WidgetSize::ALL.map(|s| (s.label(), s == look.size, edit(Edit::DockSize(s))));
                    row(touch, &mut y, "Size", sizes.into());
                } else {
                    note(
                        y + 4.0,
                        "This is your permission, and it counts for all scenes. The Windows taskbar itself always stays as it is.",
                    );
                }
            }
            Layer::Widget(kind) => {
                let Some(placed) = draft.widgets.iter().find(|widget| widget.kind == kind) else { return };
                let mut sizes: Options =
                    vec![(size_label(None), placed.size.is_none(), edit(Edit::WidgetSize(None)))];
                sizes.extend(
                    WidgetSize::ALL
                        .map(|s| (s.label(), placed.size == Some(s), edit(Edit::WidgetSize(Some(s))))),
                );
                sizes.push(("Take it out", false, edit(Edit::Remove(kind))));
                if kind.editable() {
                    sizes.push(("Change what it shows…", false, Action::Choose(Choice::Edit(kind))));
                }
                row(touch, &mut y, "Size", sizes);
                let mut skins: Options =
                    vec![("As the scene", placed.skin.is_none(), edit(Edit::WidgetSkin(None)))];
                skins.extend(
                    Skin::ALL.map(|s| (s.label(), placed.skin == Some(s), edit(Edit::WidgetSkin(Some(s))))),
                );
                row(touch, &mut y, "Look", skins);
                let mut effects: Options =
                    vec![("As the scene", placed.effect.is_none(), edit(Edit::WidgetEffect(None)))];
                effects.extend(
                    Effect::ALL
                        .map(|e| (e.label(), placed.effect == Some(e), edit(Edit::WidgetEffect(Some(e))))),
                );
                row(touch, &mut y, "Made of", effects);
                note(y + 2.0, "Drag it, or move it with the arrow keys. With Shift it moves in small steps.");
            }
        }
    }
}

/// The large name of a scene.
pub const TITLE: Sign = Sign::Section;

#[cfg(test)]
mod tests {
    use super::*;

    fn desk() -> Designer {
        let free = Rect::new(0.0, 0.0, 1920.0, 1152.0);
        Designer {
            draft: Some(Setup::Midnight.scene()),
            subject: Subject::Setup(Setup::Midnight),
            board: Rect::new(100.0, 100.0, 960.0, 600.0),
            screen: (1920.0, 1200.0),
            free,
            ..Default::default()
        }
    }

    #[test]
    fn every_change_can_be_taken_back_and_done_again() {
        let mut desk = desk();
        let first = desk.draft.clone();
        let edits = [
            Edit::Theme(ThemeId::CottonCandy),
            Edit::Wallpaper(Some(Scene::Court)),
            Edit::Skin(Skin::Glass),
            Edit::Add(Widget::Tasks),
            Edit::WidgetSize(Some(WidgetSize::Large)),
            Edit::NotchOn,
            Edit::Music(Preset::CosmicDrift),
            Edit::DockPlace(Place::Left),
            Edit::Remove(Widget::Tasks),
        ];
        for edit in edits {
            desk.edit(edit);
        }
        assert!(desk.changed);
        let last = desk.draft.clone();
        // The same again changes nothing, so there is nothing more to take back.
        desk.edit(Edit::Theme(ThemeId::CottonCandy));
        for _ in edits {
            desk.edit(Edit::Undo);
        }
        assert_eq!(desk.draft, first);
        assert!(!desk.changed);
        desk.edit(Edit::Undo);
        assert_eq!(desk.draft, first, "there is nothing more to take back");
        for _ in edits {
            desk.edit(Edit::Redo);
        }
        assert_eq!(desk.draft, last);
        // Once it is used, going back is a change.
        desk.settle();
        desk.edit(Edit::Undo);
        assert!(desk.changed);
        desk.edit(Edit::Redo);
        assert!(!desk.changed);
    }

    #[test]
    fn dragging_moves_one_widget_snaps_and_is_one_step() {
        let mut desk = desk();
        // Its left edge is almost the same as that of the large day.
        desk.edit(Edit::Remove(Widget::Words));
        desk.settle();
        let place = |desk: &Designer, kind: Widget| {
            desk.places().into_iter().find(|(w, ..)| w.kind == kind).map(|(_, r, _)| r).expect("is there")
        };
        let at = |r: Rect| (100.0 + (r.x + 20.0) / 2.0, 100.0 + (r.y + 20.0) / 2.0);
        let (day, moon) = (place(&desk, Widget::BigDay), place(&desk, Widget::Moon));
        assert!(!desk.grab((5.0, 5.0)), "outside of the small screen");
        assert!(desk.grab(at(moon)));
        assert!(!desk.drag(at(moon)), "a click is not a move");
        assert!(desk.drop() && !desk.changed);
        assert!(desk.grab(at(moon)));
        // Almost at the left edge of the large day, well below it.
        let goal = Rect { x: day.x + 6.0, y: 560.0, ..moon };
        assert!(desk.drag(at(goal)));
        assert!(desk.lines.iter().any(|(upright, _)| *upright));
        assert!(desk.drop());
        assert!((place(&desk, Widget::Moon).x - day.x).abs() < 1.0);
        assert_eq!(place(&desk, Widget::BigDay), day, "the others stay");
        assert!(desk.changed);
        desk.edit(Edit::Undo);
        assert_eq!(place(&desk, Widget::Moon), moon);
        // Far outside, it stays on the screen.
        assert!(desk.grab(at(moon)) && desk.drag((9000.0, -9000.0)) && desk.drop());
        assert!(crate::layout::inside(place(&desk, Widget::Moon), desk.free));
        desk.layer = Layer::Widget(Widget::BigDay);
        assert!(desk.nudge((8.0, 0.0)));
        assert!((place(&desk, Widget::BigDay).x - day.x - 8.0).abs() < 1.0);
    }
}
