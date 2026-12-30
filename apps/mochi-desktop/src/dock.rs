//! MOCHI's dock: a few apps, folders and files that the person puts there.
//!
//! It is an extra beside the Windows taskbar and off until somebody wants it. It
//! has no Start button, no clock, no tray and no list of open windows, because the
//! taskbar has them. It always stays clear of the taskbar and of the notch.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use mochi_design::icons::Icon;
use mochi_design::prefs::Design;
use mochi_design::tokens::{Motion, Text, approach, size};
use mochi_paint::{Align, Canvas, Picture, Rect};
use serde::{Deserialize, Serialize};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};

use crate::apps::{self, Pixels, Running};
use crate::backdrop::Behind;
use crate::effects::Effect;
use crate::layout::{inside, nearest_free, overlap};
use crate::media::Bell;
use crate::settings::WidgetSize;
use crate::studio::ink_on;
use crate::touch::{Action, Touch};

const PAD: f32 = 8.0;
/// Between the dock and the edge of the free space.
pub const EDGE: f32 = 8.0;
/// The line that is left when the dock is tucked away.
const LIP: (f32, f32) = (120.0, 4.0);
/// Room for the name of an app.
const LABEL: f32 = 220.0;
/// More than this is a list, not a dock.
pub const MOST: usize = 24;

options!(Place {
    #[default]
    Bottom = "Bottom",
    Top = "Top",
    Left = "Left",
    Right = "Right",
    /// Higher than at the bottom, away from all edges.
    Floating = "Floating",
    /// Where the person dragged it.
    Custom = "Where I put it",
});

options!(
    /// When it goes out of the way.
    Hiding {
        /// When a window needs the place.
        #[default]
        Covered = "When a window is there",
        Always = "Always",
        Never = "Never",
    }
);

options!(
    /// How long the pointer has to rest on the line before the dock comes back.
    Reveal {
        Quick = "Quickly",
        #[default]
        Normal = "Normally",
        Slow = "After a moment",
    }
);

options!(
    /// How fast it slides.
    Pace {
        Off = "No movement",
        Fast = "Fast",
        #[default]
        Normal = "Normal",
        Slow = "Slow",
    }
);

options!(
    /// What it is.
    Shape {
        /// A panel that floats.
        #[default]
        Floating = "Floating panel",
        /// Icons that stand on a heavy line.
        Strip = "On a line",
        /// Small, close together, and without colour.
        Mono = "One colour",
        /// The wallpaper shines through.
        Soft = "Translucent",
        /// Large icons and nothing around them.
        Large = "Large icons",
    }
);

options!(
    /// Between the icons.
    Spacing {
        Tight = "Close",
        #[default]
        Normal = "Normal",
        Wide = "Wide",
    }
);

options!(
    /// What the icon under the pointer does.
    Hover {
        #[default]
        Field = "A field behind it",
        Line = "A line below it",
        Lift = "It rises a little",
    }
);

impl Shape {
    /// How large icons are, compared to the size that was chosen.
    const fn factor(self) -> f32 {
        match self {
            Self::Mono => 0.78,
            Self::Large => 1.45,
            _ => 1.0,
        }
    }

    /// Whether something lies behind the icons.
    const fn has_panel(self) -> bool {
        !matches!(self, Self::Strip | Self::Large)
    }

    /// What it is made of, unless the person chose something.
    pub fn effect(self, chosen: Effect) -> Effect {
        match (chosen, self) {
            (Effect::Auto, Self::Soft) => Effect::Acrylic,
            (Effect::Auto, _) => Effect::Opaque,
            _ => chosen,
        }
    }
}

impl Spacing {
    const fn gap(self) -> f32 {
        match self {
            Self::Tight => 2.0,
            Self::Normal => 6.0,
            Self::Wide => 16.0,
        }
    }
}

impl Reveal {
    pub const fn milliseconds(self) -> u32 {
        match self {
            Self::Quick => 120,
            Self::Normal => 300,
            Self::Slow => 700,
        }
    }
}

impl Pace {
    const fn factor(self) -> f32 {
        match self {
            Self::Off => 0.0,
            Self::Fast => 0.5,
            Self::Normal => 1.0,
            Self::Slow => 2.0,
        }
    }
}

impl Place {
    /// It lies at an edge that it can slide behind.
    pub const fn at_edge(self) -> bool {
        !matches!(self, Self::Floating | Self::Custom)
    }

    const fn upright(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Options {
    pub style: Shape,
    pub spacing: Spacing,
    pub hover: Hover,
    pub place: Place,
    /// The top-left corner in pixels, for [`Place::Custom`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<(i32, i32)>,
    pub hiding: Hiding,
    pub reveal: Reveal,
    pub pace: Pace,
    pub size: WidgetSize,
    /// The name of a screen. Empty for the main one.
    pub screen: String,
    /// Files, folders, programs and `shell:` names.
    pub items: Vec<String>,
    /// Pictures that the person chose for some of them. Last, because it is a table.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub icons: BTreeMap<String, String>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            style: Shape::default(),
            spacing: Spacing::default(),
            hover: Hover::default(),
            place: Place::default(),
            at: None,
            hiding: Hiding::default(),
            reveal: Reveal::default(),
            pace: Pace::default(),
            size: WidgetSize::default(),
            screen: String::new(),
            items: ["shell:Downloads", "shell:Personal", "shell:My Pictures"].map(str::to_owned).into(),
            icons: BTreeMap::new(),
        }
    }
}

impl Options {
    /// Adds what is not there yet. Returns how many were added.
    pub fn add(&mut self, files: impl IntoIterator<Item = String>) -> usize {
        let before = self.items.len();
        for file in files {
            if self.items.len() < MOST && !self.items.iter().any(|item| item.eq_ignore_ascii_case(&file)) {
                self.items.push(file);
            }
        }
        self.items.len() - before
    }
}

impl Spot {
    /// Beside a taskbar that hides, the line would hang in the middle of a window,
    /// and at the edge itself it would be in the way of the taskbar.
    pub fn mind(&mut self, hidden_bar: Option<Rect>) {
        let p = self.panel;
        let touches = hidden_bar.is_some_and(|bar| match self.place {
            Place::Bottom => bar.y >= p.bottom(),
            Place::Top => bar.bottom() <= p.y,
            Place::Left => bar.right() <= p.x,
            Place::Right => bar.x >= p.right(),
            Place::Floating | Place::Custom => false,
        });
        self.has_lip &= !touches;
    }

    /// Whether the dock wants to be out when nobody uses it.
    pub fn rests_out(&self, hiding: Hiding, covered: bool) -> bool {
        match hiding {
            Hiding::Never => true,
            Hiding::Covered => !covered,
            // Without the line there would be no way back to it.
            Hiding::Always => !self.has_lip && !covered,
        }
    }
}

/// Where the dock is, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub panel: Rect,
    /// One icon with its share of the gap, along the dock.
    step: f32,
    tile: f32,
    pub place: Place,
    upright: bool,
    /// Whether a line at the edge stays when it goes out of the way.
    pub has_lip: bool,
}

/// Finds the place for `count` icons. `free` is the screen without the taskbar and
/// `notch` the place of the notch, if it is on this screen. `None` if there is no room.
pub fn arrange(free: Rect, notch: Option<Rect>, options: &Options, count: usize, scale: f32) -> Option<Spot> {
    let px = |v: f32| (v * scale).round();
    let style = options.style;
    let pad = if style == Shape::Mono { PAD * 0.75 } else { PAD };
    let (gap, pad, edge) = (px(options.spacing.gap()), px(pad), px(EDGE));
    let place =
        if options.place == Place::Custom && options.at.is_none() { Place::Floating } else { options.place };
    let upright = place.upright();
    let room = Rect { x: free.x + edge, y: free.y + edge, w: free.w - edge * 2.0, h: free.h - edge * 2.0 };
    let (long, across) = if upright { (room.h, room.w) } else { (room.w, room.h) };
    let count = count.max(1) as f32;
    let fits = ((long - pad * 2.0 + gap) / count - gap).floor();
    let tile = px(size::DOCK_TILE * options.size.scale().clamp(0.8, 1.2) * style.factor()).min(fits);
    let (length, thick) = (count * (tile + gap) - gap + pad * 2.0, tile + pad * 2.0);
    if tile < px(size::MIN_TARGET) || thick > across / 2.0 {
        return None;
    }
    let (w, h) = if upright { (thick, length) } else { (length, thick) };
    let (middle, half) = ((room.x + (room.w - w) / 2.0).round(), (room.y + (room.h - h) / 2.0).round());
    let (x, y) = match place {
        Place::Bottom => (middle, room.bottom() - h),
        Place::Top => (middle, room.y),
        Place::Left => (room.x, half),
        Place::Right => (room.right() - w, half),
        Place::Floating => (middle, (room.bottom() - h - free.h * 0.12).round()),
        Place::Custom => options.at.map_or((middle, half), |(x, y)| (x as f32, y as f32)),
    };
    let taken: Vec<Rect> = notch.into_iter().collect();
    let (x, y) = nearest_free(Rect::new(x, y, w, h), &taken, room, edge)?;
    let panel = Rect::new(x.round(), y.round(), w, h);
    // The rules that matter most, once more and whatever the numbers were.
    let good = inside(panel, free) && !taken.iter().any(|other| overlap(panel, *other));
    good.then_some(Spot { panel, step: tile + gap, tile, place, upright, has_lip: place.at_edge() })
}

impl Spot {
    /// The window: the panel, the way out to the edge, and room for a name.
    pub fn window(&self, scale: f32) -> Rect {
        let px = |v: f32| (v * scale).round();
        let (side, name, edge) = (px(LABEL / 2.0), px(44.0), px(EDGE));
        let p = self.panel;
        let (left, top, right, bottom) = match self.place {
            Place::Top => (side, edge, side, name),
            Place::Left => (edge, 0.0, px(LABEL) + name, 0.0),
            Place::Right => (px(LABEL) + name, 0.0, edge, 0.0),
            _ => (side, name, side, edge),
        };
        Rect::new(p.x - left, p.y - top, p.w + left + right, p.h + top + bottom)
    }

    /// The line that brings a tucked dock back, on the edge of the free space.
    pub fn lip(&self, scale: f32) -> Option<Rect> {
        if !self.has_lip {
            return None;
        }
        let px = |v: f32| (v * scale).round();
        let (p, edge, thin) = (self.panel, px(EDGE), px(LIP.1));
        let long = px(LIP.0).min(if self.upright { p.h } else { p.w });
        let (x, y) = (p.x + (p.w - long) / 2.0, p.y + (p.h - long) / 2.0);
        Some(match self.place {
            Place::Top => Rect::new(x, p.y - edge, long, thin),
            Place::Left => Rect::new(p.x - edge, y, thin, long),
            Place::Right => Rect::new(p.right() + edge - thin, y, thin, long),
            _ => Rect::new(x, p.bottom() + edge - thin, long, thin),
        })
    }

    /// How far the panel is from its place when `open` goes from 1 to 0.
    fn slide(&self, open: f32, scale: f32) -> (f32, f32) {
        let away = (1.0 - open) * (if self.upright { self.panel.w } else { self.panel.h } + EDGE * scale);
        match self.place {
            Place::Top => (0.0, -away),
            Place::Left => (-away, 0.0),
            Place::Right => (away, 0.0),
            Place::Bottom => (0.0, away),
            Place::Floating | Place::Custom => (0.0, 0.0),
        }
    }

    fn tile(&self, index: usize) -> Rect {
        let pad = (if self.upright { self.panel.w } else { self.panel.h } - self.tile) / 2.0;
        let along = pad + self.step * index as f32;
        let (x, y) = if self.upright { (pad, along) } else { (along, pad) };
        Rect::new(self.panel.x + x, self.panel.y + y, self.tile, self.tile)
    }
}

/// What stands for one item.
pub struct Entry {
    pub source: String,
    pub name: String,
    pixels: Option<Pixels>,
    /// The program that it starts, if that is known.
    program: Option<String>,
}

/// Reads names and icons on a thread of its own, because files can be on slow drives.
struct Reader {
    /// The items with their own pictures, and the size.
    asked: (Vec<(String, Option<String>)>, i32),
    entries: Arc<Mutex<(u32, Vec<Arc<Entry>>)>>,
    turn: u32,
    bell: Bell,
}

/// A name for something that is not there any more.
fn plain_name(source: &str) -> String {
    let name = Path::new(source).file_stem().map(|name| name.to_string_lossy().into_owned());
    name.filter(|name| !name.is_empty()).unwrap_or_else(|| source.to_owned())
}

impl Reader {
    fn follow(&mut self, options: &Options, side: i32) {
        let items: Vec<_> =
            options.items.iter().map(|item| (item.clone(), options.icons.get(item).cloned())).collect();
        self.ask(items, side);
    }

    fn ask(&mut self, items: Vec<(String, Option<String>)>, side: i32) {
        if self.asked.1 == side && self.asked.0 == items {
            return;
        }
        self.asked = (items.clone(), side);
        self.turn += 1;
        let (turn, entries, bell) = (self.turn, self.entries.clone(), self.bell);
        if items.is_empty() {
            *entries.lock().unwrap_or_else(PoisonError::into_inner) = (turn, Vec::new());
            return;
        }
        std::thread::spawn(move || {
            // SAFETY: first and last COM call on this thread. Icons of the shell need this mode.
            let ready = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
            let read = items.into_iter().map(|(source, own)| {
                let name = apps::name(&source).unwrap_or_else(|| plain_name(&source));
                let own = own.and_then(|file| apps::picture(&file, side));
                let pixels = own.or_else(|| apps::icon(&source, side));
                let program = apps::program(&source);
                Arc::new(Entry { source, name, pixels, program })
            });
            let read: Vec<_> = read.collect();
            let mut shared = entries.lock().unwrap_or_else(PoisonError::into_inner);
            // Only the newest list counts.
            if shared.0 <= turn {
                *shared = (turn, read);
                bell.ring();
            }
            drop(shared);
            if ready {
                // SAFETY: belongs to the call above; nothing of COM is left on this thread.
                unsafe { CoUninitialize() };
            }
        });
    }

    fn now(&self) -> Vec<Arc<Entry>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner).1.clone()
    }
}

pub struct Dock {
    pub spot: Option<Spot>,
    /// 1 when it is out, 0 when only the line is left.
    open: f32,
    pub wanted: bool,
    /// The person brought it back over a window.
    pub called: bool,
    reader: Reader,
    pictures: Vec<(Arc<Entry>, Option<Picture>)>,
    /// They are drawn without colour.
    grey: bool,
    /// The programs that have a window now.
    pub running: Running,
    /// A sample with icons that stay.
    fixed: bool,
    /// The name that is shown, in pixels of the window.
    label: Option<Rect>,
}

impl Dock {
    pub fn new(bell: Bell) -> Self {
        let reader = Reader { asked: (Vec::new(), 0), entries: Arc::default(), turn: 0, bell };
        Self {
            spot: None,
            open: 0.0,
            wanted: false,
            called: false,
            reader,
            pictures: Vec::new(),
            grey: false,
            running: Running::default(),
            fixed: false,
            label: None,
        }
    }

    /// The name of an item, as Windows shows it.
    pub fn name(&self, source: &str) -> String {
        let entries = self.reader.now();
        let known = entries.iter().find(|entry| entry.source == source);
        known.map_or_else(|| plain_name(source), |entry| entry.name.clone())
    }

    /// Asks for the names and icons of these items.
    pub fn read(&mut self, options: &Options) {
        let side = self.spot.map_or(0, |spot| (spot.tile * 0.86) as i32);
        if side > 0 && !self.fixed {
            self.reader.follow(options, side);
        }
    }

    /// Whether it is worth to look which programs run.
    pub fn wants_running(&self) -> bool {
        self.spot.is_some() && self.pictures.iter().any(|(entry, _)| entry.program.is_some())
    }

    /// For the gallery: stands still at `spot`.
    pub fn stand(&mut self, spot: Spot, options: &Options) {
        (self.spot, self.open, self.wanted) = (Some(spot), 1.0, true);
        self.read(options);
    }

    /// The place among the items that is nearest to a point, in DIPs of the window.
    pub fn nearest(&self, (x, y): (f32, f32), scale: f32) -> Option<usize> {
        let spot = self.spot?;
        let window = spot.window(scale);
        let far = |index: usize| {
            let tile = spot.tile(index);
            let (tx, ty) = (tile.x + tile.w / 2.0 - window.x, tile.y + tile.h / 2.0 - window.y);
            (tx - x * scale).hypot(ty - y * scale)
        };
        (0..self.reader.asked.0.len()).min_by(|a, b| far(*a).total_cmp(&far(*b)))
    }

    /// It is switched off, so nothing of it has to stay.
    pub fn rest(&mut self) {
        self.reader.ask(Vec::new(), 0);
        self.pictures.clear();
        (self.spot, self.open, self.wanted, self.called, self.label) = (None, 0.0, false, false, None);
    }

    /// The graphics device is gone.
    pub fn forget(&mut self) {
        self.pictures.clear();
    }

    pub fn tucked(&self) -> bool {
        self.open <= 0.0
    }

    /// Moves on. Returns true while it slides.
    pub fn step(&mut self, design: &Design, pace: Pace, calm: bool, elapsed: f32) -> bool {
        let goal = f32::from(u8::from(self.wanted));
        let before = self.open;
        let time = design.duration(Motion::Gentle) * pace.factor();
        self.open = if calm || time <= 0.0 { goal } else { approach(before, goal, elapsed, time) };
        self.open != goal
    }

    /// The parts of the window that exist, in pixels of the screen. All of them
    /// are inside `free`, so the taskbar gets every click that is meant for it.
    pub fn reach(&self, free: Rect, scale: f32) -> Vec<Rect> {
        let Some(spot) = &self.spot else { return Vec::new() };
        let window = spot.window(scale);
        let mut parts: Vec<Rect> = Vec::new();
        if self.open > 0.0 {
            let (dx, dy) = spot.slide(self.open, scale);
            parts.push(Rect { x: spot.panel.x + dx, y: spot.panel.y + dy, ..spot.panel });
            parts.extend(self.label.map(|r| Rect { x: r.x + window.x, y: r.y + window.y, ..r }));
        }
        if self.open < 1.0 {
            parts.extend(spot.lip(scale));
        }
        parts
            .into_iter()
            .map(|part| part.intersect(free))
            .filter(|part| part.w > 0.0 && part.h > 0.0)
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        canvas: &Canvas,
        design: &Design,
        options: &Options,
        effect: Effect,
        behind: Option<&Behind>,
        scale: f32,
        touch: &mut Touch,
    ) {
        touch.targets.clear();
        self.label = None;
        let Some(spot) = self.spot else { return };
        let style = options.style;
        // Without a panel, everything has to be readable on the wallpaper itself.
        let effect = if style.has_panel() { style.effect(effect) } else { Effect::Clear };
        let window = spot.window(scale);
        let shift = spot.slide(self.open, scale);
        let dip =
            |r: Rect| Rect::new((r.x - window.x) / scale, (r.y - window.y) / scale, r.w / scale, r.h / scale);
        let moved = |r: Rect| dip(Rect { x: r.x + shift.0, y: r.y + shift.1, ..r });
        let panel = moved(spot.panel);
        let design = effect.design(design, behind, panel);
        let color = &design.theme.color;
        if self.open < 1.0
            && let Some(lip) = spot.lip(scale)
        {
            let part = 1.0 - self.open;
            canvas.fill(dip(lip), LIP.1 / 2.0, color.surface_raised.fade(0.85 * part));
            canvas.outline(dip(lip), LIP.1 / 2.0, 0.8, color.text.fade(0.45 * part));
        }
        if self.open <= 0.0 {
            return;
        }
        self.take_pictures(canvas, style == Shape::Mono);
        // At an edge it slides, elsewhere it fades.
        let fade = if spot.place.at_edge() { 1.0 } else { self.open };
        let items: Vec<String> = self.reader.asked.0.iter().map(|(item, _)| item.clone()).collect();
        let count = items.len();
        let radius = design.corners.min(1.0) * 10.0;
        if style.has_panel() {
            effect.panel(canvas, behind, panel, radius, color.surface_raised, color.text, fade);
            canvas.outline(panel.inset(0.5), radius, 1.0, color.text.fade(0.14 * fade));
        } else if style == Shape::Strip {
            // The shelf that they stand on, at the side of the screen's edge.
            let line = match spot.place {
                Place::Top => Rect { h: 4.0, ..panel },
                Place::Left => Rect { w: 4.0, ..panel },
                Place::Right => Rect { x: panel.right() - 4.0, w: 4.0, ..panel },
                _ => Rect { y: panel.bottom() - 4.0, h: 4.0, ..panel },
            };
            canvas.fill(line, 0.0, color.text.fade(fade));
        }
        let gap = options.spacing.gap();
        let mut named: Option<(Rect, String)> = None;
        for index in 0..=count {
            let tile = moved(spot.tile(index));
            let action = if index == count { Action::DockAdd } else { Action::Dock(index) };
            // Half of the gap belongs to each icon, so there is no dead place between them.
            let state = touch.target(tile.inset(-gap / 2.0), action);
            let source = items.get(index);
            let entry = source.and_then(|source| self.pictures.iter().find(|(e, _)| e.source == *source));
            let mut icon = tile.inset(tile.w * 0.07 + state.press * 2.0);
            match options.hover {
                Hover::Field => {
                    canvas.fill(tile, 4.0, color.text.fade(0.10 * state.hover + 0.06 * state.press));
                }
                Hover::Line => {
                    let line = Rect::new(tile.x + 4.0, tile.bottom() - 2.0, tile.w - 8.0, 2.0);
                    canvas.fill(line, 0.0, color.text.fade(state.hover));
                }
                // Away from the edge that the dock stands at.
                Hover::Lift => {
                    let by = 4.0 * state.hover;
                    match spot.place {
                        Place::Top => icon.y += by,
                        Place::Left => icon.x += by,
                        Place::Right => icon.x -= by,
                        _ => icon.y -= by,
                    }
                }
            }
            let (x, y) = (icon.x + icon.w / 2.0, icon.y + icon.h / 2.0);
            let (ink, accent) = (color.text.fade(fade), color.accent.fade(fade));
            match (source, entry) {
                (Some(_), Some((_, Some(picture)))) => canvas.picture(picture, icon, 0.0, fade),
                (Some(_), Some(_)) => {
                    canvas.icon(Icon::Folder, x, y, tile.w * 0.6, ink, accent, design.icons)
                }
                // Its icon is on the way.
                (Some(_), None) => {}
                (None, _) => {
                    let size = (tile.w * 0.42).min(20.0);
                    canvas.icon(Icon::Plus, x, y, size, ink.fade(0.7), accent, design.icons);
                }
            }
            if entry.is_some_and(|(e, _)| e.program.as_ref().is_some_and(|p| self.running.has(p))) {
                // It has a window: a short line at the side of the screen's edge.
                let mark = match spot.place {
                    Place::Left => Rect::new(panel.x + 2.0, y - 5.0, 2.0, 10.0),
                    Place::Right => Rect::new(panel.right() - 4.0, y - 5.0, 2.0, 10.0),
                    Place::Top => Rect::new(x - 5.0, panel.y + 2.0, 10.0, 2.0),
                    _ => Rect::new(x - 5.0, panel.bottom() - 4.0, 10.0, 2.0),
                };
                let ink = if style == Shape::Strip { color.background } else { color.accent };
                canvas.fill(mark, 0.0, ink.fade(fade));
            }
            if state.hover > 0.0 && self.open >= 1.0 {
                let known = entry.map(|(entry, _)| entry.name.clone());
                let name =
                    source.map_or_else(|| "Add an app…".to_owned(), |s| known.unwrap_or(plain_name(s)));
                named = Some((tile, name));
            }
        }
        if let Some((tile, name)) = named {
            let w = (canvas.measure(&name, Text::Caption) + 24.0).ceil().min(LABEL);
            let (x, y) = (tile.x + (tile.w - w) / 2.0, tile.y + (tile.h - 26.0) / 2.0);
            let tip = match spot.place {
                Place::Top => Rect::new(x, panel.bottom() + 8.0, w, 26.0),
                Place::Left => Rect::new(panel.right() + 8.0, y, w, 26.0),
                Place::Right => Rect::new(panel.x - 8.0 - w, y, w, 26.0),
                _ => Rect::new(x, panel.y - 34.0, w, 26.0),
            };
            canvas.fill(tip, 3.0, color.text);
            canvas.text(tip.inset(1.0), &name, Text::Caption, ink_on(color.text), Align::Center);
            self.label = Some(Rect::new(tip.x * scale, tip.y * scale, tip.w * scale, tip.h * scale));
        }
    }

    /// Puts new icons on the graphics card and keeps the known ones.
    fn take_pictures(&mut self, canvas: &Canvas, grey: bool) {
        if std::mem::replace(&mut self.grey, grey) != grey {
            self.pictures.clear();
        }
        let entries = self.reader.now();
        let same = entries.len() == self.pictures.len()
            && entries.iter().zip(&self.pictures).all(|(new, (old, _))| Arc::ptr_eq(new, old));
        if !same {
            let picture = |entry: &Entry| {
                let p = entry.pixels.as_ref()?;
                if grey {
                    canvas.make_picture(p.width, p.height, &without_color(&p.data))
                } else {
                    canvas.make_picture(p.width, p.height, &p.data)
                }
            };
            self.pictures = entries.into_iter().map(|entry| (entry.clone(), picture(&entry))).collect();
        }
    }

    /// For samples: stands at its place with these icons.
    pub fn sample(spot: Spot, entries: Vec<(&str, Pixels)>, bell: Bell) -> Self {
        let mut dock = Self::new(bell);
        dock.reader.asked.0 = entries.iter().map(|(name, _)| ((*name).to_owned(), None)).collect();
        let entry = |(name, pixels): (&str, Pixels)| {
            Arc::new(Entry {
                source: name.to_owned(),
                name: name.to_owned(),
                pixels: Some(pixels),
                program: None,
            })
        };
        *dock.reader.entries.lock().unwrap_or_else(PoisonError::into_inner) =
            (0, entries.into_iter().map(entry).collect());
        (dock.spot, dock.open, dock.wanted, dock.fixed) = (Some(spot), 1.0, true, true);
        dock
    }
}

/// The first apps of the dock, as a row in the notch. They are read when the notch opens
/// for the first time.
pub struct Quick {
    reader: Reader,
    /// Made while drawing, because the graphics card is there then.
    pictures: RefCell<Vec<(Arc<Entry>, Option<Picture>)>>,
}

impl Quick {
    pub fn new(bell: Bell) -> Self {
        let reader = Reader { asked: (Vec::new(), 0), entries: Arc::default(), turn: 0, bell };
        Self { reader, pictures: RefCell::default() }
    }

    /// `side` is the size of the icons in pixels.
    pub fn follow(&mut self, options: &Options, most: usize, side: i32) {
        let items = options.items.iter().take(most);
        let items = items.map(|item| (item.clone(), options.icons.get(item).cloned())).collect();
        self.reader.ask(items, side);
    }

    /// Puts new icons on the graphics card.
    fn take(&self, canvas: &Canvas) {
        let entries = self.reader.now();
        let mut pictures = self.pictures.borrow_mut();
        let same = entries.len() == pictures.len()
            && entries.iter().zip(pictures.iter()).all(|(new, (old, _))| Arc::ptr_eq(new, old));
        if !same {
            let picture = |entry: &Entry| {
                let p = entry.pixels.as_ref()?;
                canvas.make_picture(p.width, p.height, &p.data)
            };
            *pictures = entries.into_iter().map(|entry| (entry.clone(), picture(&entry))).collect();
        }
    }

    pub fn forget(&self) {
        self.pictures.borrow_mut().clear();
    }

    /// Shows each name and icon to `draw`, in the order of the dock.
    pub fn each(&self, canvas: &Canvas, mut draw: impl FnMut(usize, &str, Option<&Picture>)) {
        self.take(canvas);
        for (index, (entry, picture)) in self.pictures.borrow().iter().enumerate() {
            draw(index, &entry.name, picture.as_ref());
        }
    }

    /// For samples.
    pub fn sample(entries: Vec<(&str, Pixels)>, bell: Bell) -> Self {
        let quick = Self::new(bell);
        let entry = |(name, pixels): (&str, Pixels)| {
            let (source, name) = (name.to_owned(), name.to_owned());
            Arc::new(Entry { source, name, pixels: Some(pixels), program: None })
        };
        *quick.reader.entries.lock().unwrap_or_else(PoisonError::into_inner) =
            (0, entries.into_iter().map(entry).collect());
        quick
    }
}

/// The same picture in greys, as light as the eye sees it.
fn without_color(data: &[u8]) -> Vec<u8> {
    let mut data = data.to_vec();
    for pixel in data.as_chunks_mut::<4>().0 {
        let [b, g, r, _] = pixel.map(u32::from);
        let grey = ((r * 54 + g * 183 + b * 19) / 256) as u8;
        pixel[..3].fill(grey);
    }
    data
}

/// Files that were dropped on the dock, as items.
pub fn items(files: Vec<PathBuf>) -> impl Iterator<Item = String> {
    files.into_iter().map(|file| file.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Screens without their taskbar, for a taskbar on each edge.
    fn screens() -> Vec<(Rect, Rect, f32)> {
        let mut all = Vec::new();
        for (w, h, scale) in [
            (1280.0, 720.0, 1.0),
            (1366.0, 768.0, 1.0),
            (1920.0, 1080.0, 1.0),
            (1920.0, 1200.0, 1.25),
            (2560.0, 1440.0, 1.5),
            (3840.0, 2160.0, 2.0),
            (3840.0, 1080.0, 1.0),
            (1080.0, 1920.0, 1.0),
        ] {
            // The second one is a screen to the left of and above the main one.
            for (x, y) in [(0.0, 0.0), (-w, -300.0)] {
                let bar = 48.0 * scale;
                all.push((Rect::new(x, y, w, h - bar), Rect::new(x, y + h - bar, w, bar), scale));
                all.push((Rect::new(x, y + bar, w, h - bar), Rect::new(x, y, w, bar), scale));
                all.push((Rect::new(x + bar, y, w - bar, h), Rect::new(x, y, bar, h), scale));
                all.push((Rect::new(x, y, w - bar, h), Rect::new(x + w - bar, y, bar, h), scale));
            }
        }
        all
    }

    /// Every place, size and length, also with positions that make no sense.
    fn each(mut check: impl FnMut(&Dock, Rect, Rect, Rect, f32)) -> usize {
        let mut found = 0;
        for (free, bar, scale) in screens() {
            let notch = Rect::new(free.x + free.w / 2.0 - 230.0 * scale, free.y, 460.0 * scale, 40.0 * scale);
            for place in Place::ALL {
                for size in WidgetSize::ALL {
                    for count in [1, 4, 9, MOST + 1] {
                        for at in [None, Some((0, 0)), Some((99_999, 99_999)), Some((-99_999, 400))] {
                            let options = Options { place: *place, at, size, ..Default::default() };
                            let Some(spot) = arrange(free, Some(notch), &options, count, scale) else {
                                assert!(count > MOST, "no room for {count} at {place:?} on {free:?}");
                                continue;
                            };
                            let mut dock = Dock::new(Bell::new(Default::default(), 0));
                            dock.spot = Some(spot);
                            check(&dock, free, bar, notch, scale);
                            found += 1;
                        }
                    }
                }
            }
        }
        found
    }

    #[test]
    fn it_never_touches_the_taskbar_or_the_notch() {
        let found = each(|dock, free, bar, notch, _| {
            let panel = dock.spot.expect("placed").panel;
            assert!(inside(panel, free), "{panel:?} leaves {free:?}");
            assert!(!overlap(panel, bar) && !overlap(panel, notch), "{panel:?}");
        });
        assert!(found > 4000, "{found}");
    }

    #[test]
    fn it_takes_no_click_that_is_meant_for_the_taskbar_also_while_it_slides() {
        each(|dock, free, bar, _, scale| {
            let (spot, bell) = (dock.spot, Bell::new(Default::default(), 0));
            for open in [0.0, 0.1, 0.5, 0.9, 1.0] {
                // A name can be anywhere in the window.
                let label = Some(Rect::new(0.0, 0.0, 4000.0, 4000.0));
                let dock = Dock { spot, open, label, ..Dock::new(bell) };
                for part in dock.reach(free, scale) {
                    let both = part.intersect(bar);
                    assert!(both.w <= 0.0 || both.h <= 0.0, "{part:?} is on the taskbar {bar:?}");
                }
            }
        });
    }

    #[test]
    fn a_tucked_dock_leaves_a_thin_line_at_edges_and_nothing_elsewhere() {
        each(|dock, free, _, _, scale| {
            let spot = dock.spot.expect("placed");
            let left = dock.reach(free, scale);
            assert_eq!(left.len(), usize::from(spot.place.at_edge()), "{:?}", spot.place);
            // It can always come back: by the line, or because it only goes away from windows.
            assert!(spot.has_lip || spot.rests_out(Hiding::Always, false));
            for line in left {
                assert!(line.w.min(line.h) <= 4.0 * scale + 1.0 && line.w.max(line.h) <= 120.0 * scale + 1.0);
            }
        });
    }

    #[test]
    fn beside_a_taskbar_that_hides_there_is_no_line_to_hit_by_mistake() {
        let free = Rect::new(0.0, 0.0, 1920.0, 1140.0);
        let bar = Some(Rect::new(0.0, 1140.0, 1920.0, 60.0));
        for (place, stays) in [(Place::Bottom, false), (Place::Top, true), (Place::Left, true)] {
            let options = Options { place, ..Default::default() };
            let mut spot = arrange(free, None, &options, 4, 1.25).expect("placed");
            spot.mind(bar);
            assert_eq!(spot.lip(1.25).is_some(), stays, "{place:?}");
        }
    }

    #[test]
    fn a_screen_that_is_too_small_gets_no_dock() {
        let options = Options::default();
        assert!(arrange(Rect::new(0.0, 0.0, 200.0, 900.0), None, &options, 20, 1.0).is_none());
        assert!(arrange(Rect::new(0.0, 0.0, 1900.0, 70.0), None, &options, 4, 1.0).is_none());
    }

    #[test]
    fn it_keeps_each_item_once_and_not_too_many() {
        let mut options = Options::default();
        assert_eq!(options.add([r"C:\A.exe", r"c:\a.EXE", r"C:\B.lnk"].map(str::to_owned)), 2);
        options.add((0..99).map(|i| format!("C:\\{i}.txt")));
        assert_eq!(options.items.len(), MOST);
        assert_eq!(plain_name(r"C:\Gone\Old game.lnk"), "Old game");
        assert_eq!(plain_name("shell:Odd"), "shell:Odd");
    }

    #[test]
    fn sliding_ends_and_can_be_switched_off() {
        let design = mochi_design::Preferences::default().resolve(true);
        let mut dock = Dock::new(Bell::new(Default::default(), 0));
        dock.wanted = true;
        assert!(!dock.step(&design, Pace::Off, false, 8.0) && dock.open == 1.0);
        dock.wanted = false;
        assert!(!dock.step(&design, Pace::Slow, true, 8.0) && dock.tucked(), "calm means at once");
        dock.wanted = true;
        let frames = (0..400).take_while(|_| dock.step(&design, Pace::Slow, false, 16.0)).count();
        assert!((3..200).contains(&frames), "{frames}");
        // The Windows switch "Animation effects" is off.
        let still = mochi_design::Preferences::default().resolve(false);
        dock.wanted = false;
        assert!(!dock.step(&still, Pace::Slow, false, 8.0) && dock.tucked());
    }
}
