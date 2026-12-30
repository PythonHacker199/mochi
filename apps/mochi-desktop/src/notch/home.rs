//! The first page: everything that is looked at all day, side by side.

use std::collections::VecDeque;

use mochi_paint::Picture;

use super::*;
use crate::pc::bytes;

const HERO: f32 = 98.0;
const TILE: f32 = 88.0;
const FOOT: f32 = 48.0;
const GAP: f32 = 8.0;
pub const HEIGHT: f32 = HERO + TILE + FOOT + GAP * 2.0 + 12.0;
/// As many apps as fit beside the tools.
pub const APPS: usize = 8;

/// The line that is being sung now.
fn sung(view: &View) -> Option<String> {
    let playing = view.playing.filter(|playing| playing.runs())?;
    let Words::Found(lyrics) = view.words else { return None };
    let now = playing.sung();
    let line = lyrics.line_at(now).map(|index| &lyrics.lines[index])?;
    (now < line.leave()).then(|| line.row())
}

impl Board<'_> {
    pub fn home(&self, player: &Player, touch: &mut Touch) -> Next {
        let field = self.field();
        let hero = Rect { h: HERO, ..field };
        let next = match self.view.playing {
            Some(playing) => self.song(player, playing, hero, touch),
            None => {
                self.day(hero);
                Next::Never
            }
        };
        // The rows follow each other while it opens.
        let late = |row: f32| (1.0 - self.large).powi(2) * 16.0 * row;
        let w = (field.w - GAP * 3.0) / 4.0;
        let y = hero.bottom() + GAP + late(1.0);
        let place = |index: usize| Rect::new(field.x + (w + GAP) * index as f32, y, w, TILE);
        self.gadget(place(0), touch);
        self.load(place(1), touch);
        self.network(place(2), touch);
        let ticks = self.timer(place(3), touch);
        self.foot(Rect::new(field.x, y + TILE + GAP + late(1.0), field.w, FOOT), touch);
        next.sooner(ticks)
    }

    fn song(&self, player: &Player, playing: &Playing, tile: Rect, touch: &mut Touch) -> Next {
        let Self { canvas, design, view, ink, large, .. } = *self;
        let state = touch.target(tile, Action::Tab(Tab::Music));
        let look = Look::ON_DARK.fade(large);
        self.tile(tile, state.hover);
        if !view.settings.notch_paint.is_gradient() {
            player.backdrop(canvas, tile, RADIUS, large * (0.55 + 0.1 * state.hover));
        }
        canvas.outline(tile, RADIUS, 1.0, ink.fade(0.08));
        let cover = Rect::new(tile.x + 13.0, tile.y + 13.0, HERO - 26.0, HERO - 26.0);
        player.draw_cover(canvas, design, &look, cover);
        let x = cover.right() + 14.0;
        let end = tile.right() - 136.0;
        let title = Rect::new(x, tile.y + 12.0, end - x, 22.0);
        canvas.text(title, &playing.track.title, Text::Heading, ink, Align::Left);
        let below = Rect { y: title.y + 23.0, h: 20.0, ..title };
        match sung(view) {
            Some(line) => {
                let y = below.y + 10.0;
                canvas.icon(
                    Icon::Microphone,
                    x + 6.0,
                    y,
                    13.0,
                    ink.fade(0.75),
                    ink.fade(0.0),
                    IconStyle::Duotone,
                );
                let line_at = Rect { x: x + 18.0, w: below.w - 18.0, ..below };
                canvas.text(line_at, &line, Text::Label, ink, Align::Left);
            }
            None => canvas.text(below, &playing.track.artist, Text::Body, ink.fade(0.85), Align::Left),
        }
        let bar = Rect::new(x, tile.bottom() - 32.0, end - x, 16.0);
        player.progress(canvas, touch, &look, playing, bar, false);
        let middle = tile.y + tile.h / 2.0;
        player.controls(canvas, touch, &look, playing, tile.right() - 68.0, middle, 19.0);
        progress_wake(playing)
    }

    /// The time, the day and the weather, when nothing plays.
    fn day(&self, tile: Rect) {
        let Self { canvas, view, ink, .. } = *self;
        self.tile(tile, 0.0);
        let time = self.number(&view.now.time, 60.0, tile.x + 16.0, tile.y + tile.h / 2.0 - 2.0);
        let x = time.right() + 24.0;
        let end = tile.right() - 76.0;
        canvas.text(
            Rect::new(x, tile.y + 26.0, end - x, 22.0),
            &view.now.date,
            Text::Heading,
            ink,
            Align::Left,
        );
        let text = match view.weather {
            Report::Found(sky) => format!("{:.0}° · {} · {}", sky.now, sky.sky.label(), sky.city),
            _ => view.now.greeting().to_owned(),
        };
        canvas.text(
            Rect::new(x, tile.y + 49.0, end - x, 20.0),
            &text,
            Text::Body,
            ink.fade(0.85),
            Align::Left,
        );
        if self.large > 0.5 {
            let face = if view.focus.running() { Expression::Delighted } else { Expression::Calm };
            canvas.mascot(tile.right() - 74.0, tile.y + 21.0, 56.0, face, 0.0, &self.design.theme.mascot);
        }
    }

    /// The battery of the headphones, or of this PC, or how long it is on.
    fn gadget(&self, tile: Rect, touch: &mut Touch) {
        let state = touch.target(tile, Action::Tab(Tab::Pc));
        self.tile(tile, state.hover);
        let gadget = self.view.extra.gadgets.first();
        let (name, percent, live) = match (gadget, self.view.battery) {
            (Some(Gadget { name, percent: Some(percent) }), _) => (name.as_str(), Some(*percent), false),
            (_, Some(battery)) => ("Battery", Some(battery.percent), battery.charging),
            (Some(gadget), _) => (gadget.name.as_str(), None, false),
            _ => ("On for", None, false),
        };
        self.head(tile, name);
        let below = Rect::new(tile.x + 12.0, tile.bottom() - 40.0, tile.w - 24.0, 28.0);
        let Some(percent) = percent else {
            let text = if gadget.is_some() { "Connected".to_owned() } else { on_for(self.view.pc.on_for) };
            return self.canvas.text(below, &text, Text::Heading, self.ink, Align::Left);
        };
        let color = match percent {
            _ if live => live::CAMERA,
            0..=20 => live::LOW,
            _ => self.marks[0],
        };
        let number = self.number(&percent.to_string(), 30.0, below.x - 1.0, tile.bottom() - 28.0);
        let unit = Rect::new(number.right() + 3.0, tile.bottom() - 34.0, 16.0, 18.0);
        self.canvas.text(unit, "%", Text::Caption, self.ink.fade(0.8), Align::Left);
        let (x, y) = (tile.right() - 29.0, tile.bottom() - 28.0);
        self.canvas.ring(x, y, 13.0, 4.0, 1.0, self.ink.fade(0.16));
        self.canvas.ring(x, y, 13.0, 4.0, (f32::from(percent) / 100.0).max(0.01), color.fade(self.alpha()));
        if live {
            self.canvas.icon(Icon::Bolt, x, y, 12.0, self.ink, self.ink, IconStyle::Duotone);
        }
    }

    fn load(&self, tile: Rect, touch: &mut Touch) {
        let state = touch.target(tile, Action::Tab(Tab::Pc));
        self.tile(tile, state.hover);
        self.head(tile, "This PC");
        let load = self.view.load;
        for (index, (name, part)) in [("CPU", load.cpu), ("Memory", load.memory)].into_iter().enumerate() {
            let y = tile.y + 34.0 + 25.0 * index as f32;
            let row = Rect::new(tile.x + 12.0, y - 2.0, tile.w - 24.0, 18.0);
            self.canvas.text(row, name, Text::Caption, self.ink.fade(0.8), Align::Left);
            self.canvas.text(row, &format!("{:.0}%", part * 100.0), Text::Caption, self.ink, Align::Right);
            self.bar(Rect::new(row.x, y + 16.0, row.w, 4.0), part, self.marks[index]);
        }
    }

    fn network(&self, tile: Rect, touch: &mut Touch) {
        let state = touch.target(tile, Action::Tab(Tab::Pc));
        self.tile(tile, state.hover);
        self.head(tile, "Network");
        let pc = self.view.pc;
        let field = Rect::new(tile.x + 12.0, tile.y + 28.0, tile.w - 24.0, 18.0);
        let most = pc.down.iter().chain(&pc.up).fold(20_000.0f32, |most, speed| most.max(*speed));
        self.graph(field, &pc.up, most, self.marks[1]);
        self.graph(field, &pc.down, most, self.marks[0]);
        for (index, (icon, list)) in [(Icon::Down, &pc.down), (Icon::Up, &pc.up)].into_iter().enumerate() {
            let y = tile.y + 57.0 + 16.0 * index as f32;
            let color = self.marks[index].fade(self.alpha());
            self.canvas.icon(icon, tile.x + 17.0, y, 12.0, color, color, IconStyle::Line);
            let speed = format!("{}/s", bytes(f64::from(list.back().copied().unwrap_or(0.0))));
            let row = Rect::new(tile.x + 27.0, y - 9.0, tile.w - 39.0, 18.0);
            self.canvas.text(row, &speed, Text::Caption, self.ink, Align::Left);
        }
    }

    /// A line through the last values, the newest at the right end.
    pub fn graph(&self, field: Rect, list: &VecDeque<f32>, most: f32, color: Color) {
        if list.len() < 2 {
            return;
        }
        let step = field.w / (crate::pc::PAST - 1) as f32;
        let from = field.right() - step * (list.len() - 1) as f32;
        let at = |index: usize, value: f32| {
            (from + step * index as f32, field.bottom() - field.h * (value / most).clamp(0.0, 1.0))
        };
        let first = at(0, list[0]);
        let line =
            list.iter().enumerate().skip(1).fold(Path::start(first.0, first.1), |path, (index, value)| {
                let (x, y) = at(index, *value);
                path.to(x, y)
            });
        self.canvas.stroke_shape(&Shape::Path(line), 1.6, color.fade(self.alpha()));
    }

    fn timer(&self, tile: Rect, touch: &mut Touch) -> Next {
        let Self { canvas, view, .. } = *self;
        let state = touch.target(tile, Action::Tab(Tab::Focus));
        self.tile(tile, state.hover);
        let (focus, watch) = (view.focus, &view.extra.watch);
        // A stopwatch only takes the place while it is used.
        let counts = watch.running() && !focus.running();
        let name = match () {
            () if counts => "Stopwatch",
            () if view.extra.round.resting() => "Break",
            () => "Focus",
        };
        self.head(tile, name);
        let open = view.settings.own.tasks.iter().filter(|task| !task.done).count();
        if open > 0 {
            let place = Rect::new(tile.x + 12.0, tile.y + 9.0, tile.w - 24.0, 18.0);
            let text = if open == 1 { "1 task".to_owned() } else { format!("{open} tasks") };
            canvas.text(place, &text, Text::Caption, self.marks[0].fade(self.alpha()), Align::Right);
        }
        let text = if counts { watch.text() } else { focus.text() };
        self.number(&text, if text.len() > 5 { 20.0 } else { 28.0 }, tile.x + 11.0, tile.y + 51.0);
        let running = counts || focus.running();
        if !counts && focus.started() {
            let part = focus.left() / focus.length();
            self.bar(Rect::new(tile.x + 12.0, tile.bottom() - 12.0, tile.w - 24.0, 3.0), part, self.marks[0]);
        }
        let icon = if running { Icon::Pause } else { Icon::Play };
        let action = if counts { Action::WatchToggle } else { Action::FocusToggle };
        self.round(touch, icon, (tile.right() - 27.0, tile.y + 50.0), 15.0, action, true);
        if counts {
            Next::After(1.02 - watch.seconds().fract())
        } else if focus.running() {
            Next::After(focus.left().fract().max(0.02))
        } else {
            Next::Never
        }
    }

    /// The person's apps, and small tools.
    fn foot(&self, row: Rect, touch: &mut Touch) {
        let Self { canvas, ink, view, .. } = *self;
        self.tile(row, 0.0);
        let middle = row.y + row.h / 2.0;
        let mut name = None;
        let mut app = |index: usize, label: &str, picture: Option<&Picture>| {
            let place = Rect::new(row.x + 8.0 + 40.0 * index as f32, middle - 18.0, 36.0, 36.0);
            let state = touch.target(place, Action::Quick(index));
            if state.hover > 0.0 {
                canvas.fill(place, 10.0, ink.fade(0.10 + 0.06 * state.press));
                name = Some((label.to_owned(), place));
            }
            let side = 24.0 + 2.0 * state.hover - 2.0 * state.press;
            let at = Rect::new(place.x + 18.0 - side / 2.0, middle - side / 2.0, side, side);
            match picture {
                Some(picture) => canvas.picture(picture, at, 0.0, self.alpha()),
                None => canvas.icon(
                    Icon::Folder,
                    place.x + 18.0,
                    middle,
                    22.0,
                    ink,
                    ink.fade(0.3),
                    IconStyle::Duotone,
                ),
            }
        };
        if let Some(quick) = view.extra.quick {
            quick.each(canvas, |index, label, picture| {
                if index < APPS {
                    app(index, label, picture);
                }
            });
        }
        let mut tools = vec![(Icon::Camera, Action::Capture, "Whole screen", false)];
        tools.push((Icon::Crop, Action::CaptureArea, "Part of the screen", false));
        if let Some(silent) = view.extra.silent {
            let text = if silent { "Microphone is off" } else { "Microphone is on" };
            tools.push((Icon::Microphone, Action::Microphone, text, silent));
        }
        if let Some(volume) = view.volume {
            let icon = if volume.muted { Icon::Quiet } else { Icon::Speaker };
            tools.push((
                icon,
                Action::Mute,
                if volume.muted { "Sound is off" } else { "Sound is on" },
                volume.muted,
            ));
        }
        let start = row.right() - 6.0 - 38.0 * tools.len() as f32;
        canvas.fill(Rect::new(start - 5.0, middle - 11.0, 1.0, 22.0), 0.0, ink.fade(0.16));
        for (index, (icon, action, label, off)) in tools.into_iter().enumerate() {
            let place = Rect::new(start + 38.0 * index as f32, middle - 17.0, 34.0, 34.0);
            let state = touch.target(place, action);
            canvas.fill(place, 17.0, ink.fade(0.12 * state.hover + 0.06 * state.press));
            let (x, tint) = (place.x + 17.0, if off { live::LOW.fade(self.alpha()) } else { ink });
            canvas.icon(icon, x, middle, 17.0, tint, tint.fade(0.0), IconStyle::Duotone);
            if off && icon == Icon::Microphone {
                canvas.line((x - 7.0, middle - 7.5), (x + 7.0, middle + 7.5), 1.8, tint);
            }
            if state.hover > 0.0 {
                name = Some((label.to_owned(), place));
            }
        }
        if let Some((label, place)) = name {
            self.tip(&label, place);
        }
    }

    /// What a sign without words means, above it.
    fn tip(&self, text: &str, place: Rect) {
        let w = self.canvas.measure(text, Text::Caption).ceil().min(240.0) + 18.0;
        let field = self.field();
        let x = (place.x + place.w / 2.0 - w / 2.0).clamp(field.x, field.right() - w);
        let tip = Rect::new(x, place.y - 25.0, w, 23.0);
        self.canvas.fill(tip, 8.0, Color::rgb(38, 40, 52).fade(self.alpha()));
        self.canvas.outline(tip, 8.0, 1.0, self.ink.fade(0.14));
        self.canvas.text(tip, text, Text::Caption, self.ink, Align::Center);
    }
}

/// "3 h 12 min"
pub fn on_for(seconds: u64) -> String {
    let (days, hours, minutes) = (seconds / 86_400, seconds / 3600 % 24, seconds / 60 % 60);
    match (days, hours) {
        (0, 0) => format!("{minutes} min"),
        (0, _) => format!("{hours} h {minutes:02} min"),
        (1, _) => format!("1 day {hours} h"),
        _ => format!("{days} days {hours} h"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_since_the_start_is_easy_to_read() {
        assert_eq!(on_for(59), "0 min");
        assert_eq!(on_for(11_520), "3 h 12 min");
        assert_eq!((on_for(90_000), on_for(200_000)), ("1 day 1 h".into(), "2 days 7 h".into()));
    }
}
