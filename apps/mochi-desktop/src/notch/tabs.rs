//! The pages of the open notch.

use mochi_design::shape::Point;

use super::*;
use crate::facts::Focus;
use crate::pc::bytes;
use crate::pocket::icon;

/// The row of signs at the top.
pub const STRIP: f32 = 42.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    /// The song, or the time.
    #[default]
    Home,
    Sound,
    Shelf,
    Copied,
    Focus,
    Pc,
}

impl Tab {
    pub const ALL: [Self; 6] = [Self::Home, Self::Sound, Self::Shelf, Self::Copied, Self::Focus, Self::Pc];

    const fn icon(self, music: bool) -> Icon {
        match self {
            Self::Home if music => Icon::Music,
            Self::Home => Icon::Cloud,
            Self::Sound => Icon::Speaker,
            Self::Shelf => Icon::Folder,
            Self::Copied => Icon::Copy,
            Self::Focus => Icon::Clock,
            Self::Pc => Icon::Chart,
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Home => "",
            Self::Sound => "Sound",
            Self::Shelf => "Shelf",
            Self::Copied => "Copied",
            Self::Focus => "Focus",
            Self::Pc => "This PC",
        }
    }

    /// Below the row of signs.
    pub fn height(self, view: &View) -> f32 {
        match self {
            Self::Home if view.playing.is_some() && view.settings.notch_tall => 404.0,
            Self::Home if view.playing.is_some() => 244.0,
            Self::Home => 158.0,
            Self::Sound => 64.0 + 36.0 * view.apps.len().max(1) as f32,
            Self::Shelf => match view.pocket.files.len() {
                0 => 124.0,
                1..=4 => 96.0,
                _ => 174.0,
            },
            Self::Copied => match view.pocket.texts.len() {
                _ if !view.settings.notch_texts => 142.0,
                0 => 124.0,
                count => 18.0 + 34.0 * count as f32,
            },
            Self::Focus => 156.0,
            Self::Pc => 146.0,
        }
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
}

impl Board<'_> {
    fn alpha(&self) -> f32 {
        self.ink.opacity()
    }

    fn top(&self) -> f32 {
        self.rect.y + STRIP
    }

    fn sides(&self) -> (f32, f32) {
        (self.rect.x + 22.0, self.rect.right() - 22.0)
    }

    fn centred(&self, y: f32, text: &str, style: Text, part: f32) {
        let line = Rect::new(self.rect.x + 16.0, y, self.rect.w - 32.0, 20.0);
        self.canvas.text(line, text, style, self.ink.fade(part), Align::Center);
    }

    /// A word that can be clicked. `x` is its right end.
    fn button(&self, touch: &mut Touch, x: f32, middle: f32, text: &str, action: Action) {
        let w = self.canvas.measure(text, Text::Caption).ceil() + 22.0;
        let rect = Rect::new(x - w, middle - 12.0, w, 24.0);
        let state = touch.target(rect, action);
        self.canvas.fill(rect, 12.0, self.ink.fade(0.12 + 0.10 * state.hover + 0.08 * state.press));
        self.canvas.text(rect, text, Text::Caption, self.ink, Align::Center);
    }

    /// `main` is the one button of a page that stands out.
    fn round(&self, touch: &mut Touch, icon: Icon, (x, y): (f32, f32), r: f32, action: Action, main: bool) {
        let state = touch.target(Rect::new(x - r, y - r, r * 2.0, r * 2.0), action);
        let (fill, ink) = if main {
            (self.ink, Color::rgb(20, 20, 28).fade(self.alpha()))
        } else {
            (self.ink.fade(0.12 + 0.10 * state.hover), self.ink)
        };
        self.canvas.circle(x, y, r * (1.0 + 0.06 * state.hover - 0.08 * state.press), fill);
        self.canvas.icon(icon, x, y, r * 1.05, ink, ink.fade(0.0), IconStyle::Duotone);
    }

    /// A bar that can be dragged. The whole of `rect` takes the pointer.
    fn slider(&self, touch: &mut Touch, rect: Rect, part: f32, action: Action) {
        let state = touch.target(rect, action);
        let thick = 8.0 + 2.0 * state.hover.max(state.press);
        let middle = rect.y + rect.h / 2.0;
        let bar = Rect::new(rect.x, middle - thick / 2.0, rect.w, thick);
        self.canvas.fill(bar, thick / 2.0, self.ink.fade(0.20));
        let part = part.clamp(0.0, 1.0);
        let full = Rect { w: (bar.w * part).max(thick), ..bar };
        if part > 0.0 {
            let colors = stops(self.marks, 0.0, self.alpha());
            self.canvas.gradient(full, thick / 2.0, &colors, (bar.x, 0.0), (bar.right(), 0.0));
        }
        if state.hover > 0.0 {
            self.canvas.circle(full.right().min(bar.right() - 4.0), middle, 8.0, self.ink);
        }
    }

    /// A ring in the colours of the gradient.
    fn ring(&self, x: f32, y: f32, radius: f32, width: f32, part: f32) {
        self.canvas.ring(x, y, radius, width, 1.0, self.ink.fade(0.16));
        let part = part.clamp(0.0, 1.0);
        if part > 0.004 {
            let arc = Path::arc(Point(x, y), radius, radius, -90.0, 359.9 * part);
            let colors = stops(self.marks, 0.0, self.alpha());
            let (from, to) = ((x - radius, y - radius), (x + radius, y + radius));
            self.canvas.gradient_stroke(&Shape::Path(arc), width, &colors, from, to);
        }
    }

    fn big(&self, text: &str, size: f32, x: f32, y: f32) {
        let make = || self.res.block(text, size, 10_000.0, &self.design.font, Align::Left);
        if let Some(block) = self.canvas.try_make(make) {
            self.canvas.block(&block, x - block.width / 2.0, y - block.height / 2.0, self.ink);
        }
    }

    /// The signs of all pages, and on the right what belongs to this one.
    pub fn strip(&self, now: Tab, touch: &mut Touch) {
        let middle = self.rect.y + 22.0;
        let music = self.view.playing.is_some();
        for (index, tab) in Tab::ALL.into_iter().enumerate() {
            let x = self.rect.x + 34.0 + 38.0 * index as f32;
            let place = Rect::new(x - 17.0, middle - 13.0, 34.0, 26.0);
            let state = touch.target(place, Action::Tab(tab));
            let part = if tab == now { 0.20 } else { 0.10 * state.hover };
            self.canvas.fill(place, 13.0, self.ink.fade(part));
            if tab == now {
                let line = Rect::new(x - 7.0, place.bottom() - 3.5, 14.0, 2.0);
                let colors = stops(self.marks, 0.0, self.alpha());
                self.canvas.gradient(line, 1.0, &colors, (line.x, 0.0), (line.right(), 0.0));
            }
            let ink = self.ink.fade(if tab == now { 1.0 } else { 0.78 });
            self.canvas.icon(tab.icon(music), x, middle, 16.0, ink, ink.fade(0.0), IconStyle::Duotone);
        }
        let (_, right) = self.sides();
        let time = &self.view.now.time;
        let text = match now {
            Tab::Shelf if !self.view.pocket.files.is_empty() => {
                return self.button(touch, right, middle, "Clear", Action::ClearFiles);
            }
            Tab::Copied if self.view.settings.notch_texts => {
                return self.button(touch, right, middle, "Turn off", Action::KeepTexts);
            }
            // Without a song, this page shows the time itself.
            Tab::Home if !music => return,
            Tab::Home => time.clone(),
            _ => format!("{} · {time}", now.label()),
        };
        let place = Rect::new(right - 150.0, middle - 10.0, 150.0, 20.0);
        self.canvas.text(place, &text, Text::Label, self.ink.fade(0.9), Align::Right);
    }

    pub fn page(&self, tab: Tab, touch: &mut Touch) -> Next {
        match tab {
            Tab::Home => return self.home(),
            Tab::Sound => self.sound(touch),
            Tab::Shelf => self.shelf(touch),
            Tab::Copied => self.copied(touch),
            Tab::Focus => return self.focus(touch),
            Tab::Pc => self.pc(),
        }
        Next::Never
    }

    /// The time, the week and the weather, when nothing plays.
    fn home(&self) -> Next {
        let Self { canvas, view, ink, .. } = *self;
        let (left, right) = self.sides();
        let top = self.top();
        canvas.text(Rect::new(left, top, 220.0, 42.0), &view.now.time, Text::Display, ink, Align::Left);
        let date = Rect::new(left, top + 42.0, 220.0, 20.0);
        canvas.text(date, &view.now.date, Text::Body, ink.fade(0.85), Align::Left);
        if self.alpha() > 0.5 {
            let face = if view.focus.done() { Expression::Delighted } else { Expression::Calm };
            canvas.mascot(right - 66.0, top - 2.0, 66.0, face, 0.0, &self.design.theme.mascot);
        }
        let facts = match (view.weather, view.battery) {
            (Report::Found(sky), _) => format!("{:.0}° {}", sky.now, sky.sky.label()),
            (_, Some(battery)) if battery.charging => format!("{}% charging", battery.percent),
            (_, Some(battery)) => format!("{}% battery", battery.percent),
            _ => String::new(),
        };
        let place = Rect::new(right - 236.0, top + 42.0, 160.0, 20.0);
        canvas.text(place, &facts, Text::Caption, ink.fade(0.85), Align::Right);

        let column = (right - left) / 7.0;
        for (index, (weekday, day, today)) in view.now.week().into_iter().enumerate() {
            let x = left + column * (index as f32 + 0.5);
            let place = Rect::new(x - 19.0, top + 73.0, 38.0, 46.0);
            if today {
                let colors = stops(self.marks, 0.0, self.alpha());
                canvas.gradient(place, 13.0, &colors, (place.x, place.y), (place.right(), place.bottom()));
            }
            // The gradient is light, so what lies on it is dark.
            let ink = if today { Color::rgb(12, 12, 18).fade(self.alpha()) } else { ink.fade(0.8) };
            let name: String = view.now.days[weekday].chars().take(2).collect();
            canvas.text(
                Rect { y: place.y + 4.0, h: 18.0, ..place },
                &name,
                Text::Caption,
                ink,
                Align::Center,
            );
            let number = Rect { y: place.y + 21.0, h: 20.0, ..place };
            canvas.text(number, &day.to_string(), Text::Label, ink, Align::Center);
        }
        let note = if view.focus.done() {
            "Focus finished. Nice work!".to_owned()
        } else if view.focus.started() {
            format!("Focus · {} left", view.focus.text())
        } else {
            "Scroll here for the volume, drop files to keep them".to_owned()
        };
        self.centred(top + 128.0, &note, Text::Caption, 0.75);
        if view.focus.running() { Next::After(1.0) } else { Next::Never }
    }

    fn sound(&self, touch: &mut Touch) {
        let Self { canvas, view, ink, .. } = *self;
        let (left, right) = self.sides();
        let row = self.top() + 22.0;
        let Some(volume) = view.volume else {
            return self.centred(self.top() + 36.0, "No speakers or headphones found", Text::Body, 0.85);
        };
        let percent = |y: f32, level: f32, style| {
            let place = Rect::new(right - 50.0, y - 10.0, 50.0, 20.0);
            canvas.text(place, &format!("{:.0}%", level * 100.0), style, ink, Align::Right);
        };
        let icon = if volume.muted { Icon::Quiet } else { Icon::Speaker };
        self.round(touch, icon, (left + 15.0, row), 15.0, Action::Mute, false);
        let level = if volume.muted { 0.0 } else { volume.level };
        let bar = Rect::new(left + 42.0, row - 14.0, right - left - 96.0, 28.0);
        self.slider(touch, bar, level, Action::Volume);
        percent(row, level, Text::Label);
        if view.apps.is_empty() {
            self.centred(row + 34.0, "Apps that play something show up here", Text::Caption, 0.75);
        }
        for (index, app) in view.apps.iter().enumerate() {
            let y = row + 40.0 + 36.0 * index as f32;
            let name = Rect::new(left + 4.0, y - 10.0, 118.0, 20.0);
            canvas.text(name, &app.name, Text::Label, ink.fade(0.9), Align::Left);
            let bar = Rect::new(left + 130.0, y - 13.0, right - left - 184.0, 26.0);
            let level = if app.volume.muted { 0.0 } else { app.volume.level };
            self.slider(touch, bar, level, Action::AppVolume(index));
            percent(y, level, Text::Caption);
        }
    }

    fn shelf(&self, touch: &mut Touch) {
        let Self { canvas, ink, .. } = *self;
        let (left, right) = self.sides();
        let files = &self.view.pocket.files;
        if files.is_empty() {
            let (x, y) = (self.rect.x + self.rect.w / 2.0, self.top());
            let tint = self.marks[0].fade(self.alpha());
            canvas.icon(Icon::Folder, x, y + 26.0, 32.0, ink, tint, IconStyle::Duotone);
            self.centred(y + 54.0, "Drop files on the notch to keep them at hand", Text::Label, 1.0);
            self.centred(y + 76.0, "Drag them out anywhere. The originals stay.", Text::Caption, 0.85);
            return;
        }
        let w = (right - left - 24.0) / 4.0;
        for (index, file) in files.iter().enumerate() {
            let x = left + (w + 8.0) * (index % 4) as f32;
            let tile = Rect::new(x, self.top() + 6.0 + 78.0 * (index / 4) as f32, w, 70.0);
            let state = touch.target(tile, Action::File(index));
            canvas.fill(tile, 14.0, ink.fade(0.10 + 0.08 * state.hover + 0.06 * state.press));
            let tint = self.marks[index % 3].fade(self.alpha());
            canvas.icon(icon(file), x + w / 2.0, tile.y + 25.0, 26.0, ink, tint, IconStyle::Duotone);
            let name = file.file_name().unwrap_or(file.as_os_str()).to_string_lossy();
            let below = Rect::new(x + 6.0, tile.bottom() - 25.0, w - 12.0, 18.0);
            canvas.text(below, &name, Text::Caption, ink, Align::Center);
            if state.hover > 0.0 {
                let corner = (tile.right() - 13.0, tile.y + 13.0);
                self.round(touch, Icon::Close, corner, 10.0, Action::ForgetFile(index), false);
            }
        }
    }

    fn copied(&self, touch: &mut Touch) {
        let Self { canvas, ink, .. } = *self;
        let (left, right) = self.sides();
        let y = self.top();
        if !self.view.settings.notch_texts {
            self.centred(y + 8.0, "Keep the last texts you copy?", Text::Label, 1.0);
            self.centred(
                y + 32.0,
                "Only in memory, until MOCHI ends or you turn it off.",
                Text::Caption,
                0.85,
            );
            self.centred(
                y + 50.0,
                "What password managers mark as private is left out.",
                Text::Caption,
                0.85,
            );
            let label = "Keep them";
            let half = (canvas.measure(label, Text::Caption).ceil() + 22.0) / 2.0;
            let x = self.rect.x + self.rect.w / 2.0 + half;
            return self.button(touch, x, y + 94.0, label, Action::KeepTexts);
        }
        let texts = &self.view.pocket.texts;
        if texts.is_empty() {
            self.centred(y + 34.0, "Copy a text and it shows up here", Text::Label, 1.0);
            return self.centred(y + 56.0, "Click it to copy it once more", Text::Caption, 0.85);
        }
        for (index, text) in texts.iter().enumerate() {
            let row = Rect::new(left, y + 6.0 + 34.0 * index as f32, right - left, 29.0);
            let state = touch.target(row, Action::CopyAgain(index));
            canvas.fill(row, 10.0, ink.fade(0.09 + 0.10 * state.hover + 0.06 * state.press));
            let start: String = text.trim_start().chars().take(120).collect();
            let line = start.split_whitespace().collect::<Vec<_>>().join(" ");
            let words = Rect { x: row.x + 12.0, w: row.w - 44.0, ..row };
            canvas.text(words, &line, Text::Caption, ink, Align::Left);
            let sign = ink.fade(0.5 + 0.5 * state.hover);
            let middle = row.y + row.h / 2.0;
            canvas.icon(
                Icon::Copy,
                row.right() - 17.0,
                middle,
                14.0,
                sign,
                sign.fade(0.0),
                IconStyle::Duotone,
            );
        }
    }

    fn focus(&self, touch: &mut Touch) -> Next {
        let Self { canvas, ink, .. } = *self;
        let focus = self.view.focus;
        let (left, right) = self.sides();
        let (x, y) = (left + 64.0, self.top() + 68.0);
        self.ring(x, y, 54.0, 9.0, focus.left() / focus.length());
        let text = if focus.done() { "Done".to_owned() } else { focus.text() };
        self.big(&text, 28.0, x, y);

        let start = left + 148.0;
        let words = if focus.running() { "One thing at a time" } else { "How many quiet minutes?" };
        let line = Rect::new(start, y - 56.0, right - start, 20.0);
        canvas.text(line, words, Text::Label, ink.fade(0.9), Align::Left);
        let w = (right - start - 24.0) / 4.0;
        for (index, minutes) in Focus::LENGTHS.into_iter().enumerate() {
            let chip = Rect::new(start + (w + 8.0) * index as f32, y - 28.0, w, 30.0);
            let state = touch.target(chip, Action::FocusFor(minutes));
            let on = focus.length() == f32::from(minutes) * 60.0;
            canvas.fill(chip, 15.0, ink.fade(if on { 0.30 } else { 0.10 + 0.08 * state.hover }));
            canvas.text(chip, &minutes.to_string(), Text::Label, ink, Align::Center);
        }
        let icon = if focus.running() { Icon::Pause } else { Icon::Play };
        self.round(touch, icon, (start + 18.0, y + 36.0), 18.0, Action::FocusToggle, true);
        if focus.started() {
            self.round(touch, Icon::Close, (start + 62.0, y + 36.0), 15.0, Action::FocusReset, false);
        }
        if focus.running() { Next::After(focus.left().fract().max(0.02)) } else { Next::Never }
    }

    fn pc(&self) {
        let Self { canvas, view, ink, .. } = *self;
        let (left, right) = self.sides();
        let y = self.top() + 50.0;
        let load = [("CPU", view.load.cpu), ("Memory", view.load.memory), ("Disk", view.load.disk)];
        for (index, (name, part)) in load.into_iter().enumerate() {
            let x = left + 42.0 + 98.0 * index as f32;
            self.ring(x, y, 36.0, 8.0, part);
            self.big(&format!("{:.0}%", part * 100.0), 18.0, x, y);
            let below = Rect::new(x - 45.0, y + 48.0, 90.0, 20.0);
            canvas.text(below, name, Text::Caption, ink.fade(0.85), Align::Center);
        }
        for (index, (name, list)) in [("Down", &view.pc.down), ("Up", &view.pc.up)].into_iter().enumerate() {
            let speed = format!("{}/s", bytes(f64::from(list.back().copied().unwrap_or(0.0))));
            let place = Rect::new(right - 110.0, y - 40.0 + 46.0 * index as f32, 110.0, 20.0);
            canvas.text(place, name, Text::Caption, ink.fade(0.8), Align::Right);
            canvas.text(Rect { y: place.y + 17.0, ..place }, &speed, Text::Label, ink, Align::Right);
        }
    }
}
