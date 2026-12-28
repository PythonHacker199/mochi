//! The timing page: how well the lyrics fit, a correction, and the editor.

use mochi_design::tokens::Text;
use mochi_music::{Sync, Trust, sheet::stamp};
use mochi_paint::{Align, Rect};

use super::*;
use crate::media::{Playing, Words};
use crate::menu::STEPS;
use crate::verse::desk::ROWS;
use crate::verse::{Change, Desk, MOST_DELAY};

const LINE: f32 = 31.0;

/// A correction as people read it.
fn later(by: i32) -> String {
    match by {
        0 => "0 ms".to_owned(),
        by if by < 0 => format!("{by} ms, sooner"),
        by => format!("+{by} ms, later"),
    }
}

impl Stage<'_> {
    pub(super) fn timing(&self, area: Rect, touch: &mut Touch) -> Next {
        let next = self.song_card(area, touch);
        let below = Rect { y: area.y + 78.0, h: area.h - 78.0, ..area };
        match self.desk {
            Some(_) => self.editor(below, touch),
            None => self.calibration(below, touch),
        }
        next
    }

    fn work(&self, desk: Desk) -> Change {
        Change::Desk(desk)
    }

    /// What plays, where it is, and what is known about its lyrics.
    fn song_card(&self, area: Rect, touch: &mut Touch) -> Next {
        let (canvas, color) = (self.canvas, &self.design.theme.color);
        let card = Rect { h: 66.0, ..area };
        canvas.fill(card, 0.0, color.surface);
        let Some(playing) = self.view.playing else {
            let text = "Play a song in any app. Then its lyrics can be put in time here.";
            canvas.text(card, text, Text::Body, color.text_secondary, Align::Center);
            return Next::Never;
        };
        let play = Rect::new(card.x + 14.0, card.y + 13.0, 40.0, 40.0);
        let state = touch.target(play, Action::PlayPause);
        canvas.circle(
            play.x + 20.0,
            play.y + 20.0,
            20.0,
            color.text.mix(color.background, 0.12 * state.hover),
        );
        let icon = if playing.playing { Icon::Pause } else { Icon::Play };
        let ink = color.background;
        canvas.icon(icon, play.x + 20.0, play.y + 20.0, 18.0, ink, ink, IconStyle::Duotone);
        let x = play.right() + 16.0;
        let names = format!("{}  ·  {}", playing.track.title, playing.track.artist);
        canvas.text(Rect::new(x, card.y + 11.0, 400.0, 22.0), &names, Text::Label, color.text, Align::Left);
        let (kind, about) = self.known(playing);
        let row = Rect::new(x, card.y + 34.0, card.right() - x - 130.0, 18.0);
        canvas.text(row, &format!("{kind}. {about}"), Text::Caption, color.text_secondary, Align::Left);
        let time = Rect::new(card.right() - 124.0, card.y + 17.0, 110.0, 30.0);
        canvas.text(time, &stamp(playing.position()), Text::Title, color.text, Align::Right);
        if playing.runs() { Next::After(0.05) } else { Next::Never }
    }

    /// What is known about the times, said without promising more.
    fn known(&self, playing: &Playing) -> (&'static str, String) {
        let Words::Found(lyrics) = self.view.words else {
            return ("No lyrics", "Take them from a file or write them.".to_owned());
        };
        let kind = match lyrics.sync {
            Sync::Words => "In time word by word",
            Sync::Lines => "In time line by line",
            Sync::None => {
                return (
                    "Lyrics without times",
                    "Open the editor and tap along to give them some.".to_owned(),
                );
            }
        };
        // The most important doubt only.
        let about = if lyrics.gap.abs() >= 1.5 {
            let longer = if lyrics.gap > 0.0 { "longer" } else { "shorter" };
            format!(
                "They were made for a recording that is {:.0} s {longer}, so they can be off.",
                lyrics.gap.abs()
            )
        } else {
            match playing.clock.trust() {
                Trust::Good => "The music app tells where the song is.".to_owned(),
                Trust::Coarse => {
                    "The music app only tells whole seconds, so they can be half a second off.".to_owned()
                }
                Trust::Guess => "The music app has not said yet where the song is.".to_owned(),
            }
        };
        (kind, about)
    }

    /// A slider with its middle at 0.
    fn slider(&self, touch: &mut Touch, rect: Rect, by: i32, action: Action) {
        let (canvas, color) = (self.canvas, &self.design.theme.color);
        let state = touch.target(rect, action);
        let y = rect.y + rect.h / 2.0;
        let line = Rect::new(rect.x, y - 2.0, rect.w, 4.0);
        canvas.fill(line, 2.0, color.surface_sunken);
        canvas.outline(line, 2.0, 1.0, color.border_strong);
        let middle = rect.x + rect.w / 2.0;
        let at = middle + rect.w / 2.0 * by as f32 / MOST_DELAY as f32;
        canvas.fill(Rect::new(middle - 1.0, y - 7.0, 2.0, 14.0), 1.0, color.border_strong);
        canvas.fill(
            Rect::new(at.min(middle), y - 2.0, (at - middle).abs(), 4.0),
            2.0,
            self.design.accent_ink,
        );
        canvas.circle(at, y, 9.0 + state.hover, self.design.accent_ink);
        canvas.circle(at, y, 4.0, color.surface_raised);
    }

    fn calibration(&self, area: Rect, touch: &mut Touch) {
        let (canvas, color) = (self.canvas, &self.design.theme.color);
        let mut y = area.y + 6.0;
        let synced = self.music.song.is_some_and(|(sync, _)| sync.is_some_and(|sync| sync != Sync::None));
        let by = self.music.song.map_or(0, |(_, by)| by);
        if synced {
            self.heading(area.x, &mut y, "This song");
            let mut x = area.x;
            for step in STEPS {
                let label = if step > 0 { format!("+{step} ms") } else { format!("{step} ms") };
                x += self.small_chip(touch, (x, y), &label, step == by, Change::LaterTo(step)) + 7.0;
            }
            y += 40.0;
            self.slider(touch, Rect::new(area.x + 9.0, y, 480.0, 24.0), by, Action::Later);
            canvas.text(
                Rect::new(area.x + 512.0, y, 220.0, 24.0),
                &later(by),
                Text::Label,
                color.text,
                Align::Left,
            );
            y += 30.0;
            let text = "Minus: the lyrics come sooner. Plus: they come later. This is kept for the song; the lyrics themselves are not changed.";
            canvas.paragraph(area.x, y, area.w, text, Text::Caption, color.text_secondary);
            y += 30.0;
            y = self.passing(area, y);
        }
        self.heading(area.x, &mut y, "All songs");
        let delay = self.settings.verse.delay;
        self.slider(touch, Rect::new(area.x + 9.0, y, 480.0, 24.0), delay, Action::Delay);
        canvas.text(
            Rect::new(area.x + 512.0, y, 220.0, 24.0),
            &later(delay),
            Text::Label,
            color.text,
            Align::Left,
        );
        y += 30.0;
        let text = "For speakers and headphones that play late, as many without a cable do. If every song is early by the same time, set it here.";
        canvas.paragraph(area.x, y, area.w, text, Text::Caption, color.text_secondary);
        y += 36.0;
        if self.view.playing.is_some() {
            self.heading(area.x, &mut y, "Words and times");
            let mut x = area.x;
            for (label, desk) in [
                ("Open the editor", Desk::Open),
                ("Take lyrics from a file…", Desk::Import),
                ("Write them…", Desk::New),
            ] {
                x += self.button(
                    touch,
                    (x, y),
                    label,
                    desk == Desk::Open,
                    Action::Choose(Choice::Music(self.work(desk))),
                ) + 10.0;
            }
        }
    }

    /// Three lines as they pass, to see and hear whether they fit.
    fn passing(&self, area: Rect, y: f32) -> f32 {
        let (canvas, color) = (self.canvas, &self.design.theme.color);
        let (Some(playing), Words::Found(lyrics)) = (self.view.playing, self.view.words) else { return y };
        let card = Rect::new(area.x, y, area.w, 104.0);
        canvas.fill(card, 0.0, color.surface);
        let now = playing.sung();
        let at = lyrics.line_at(now);
        for by in 0..3usize {
            let index = match (at, by) {
                (Some(at), by) => (at + by).checked_sub(1),
                (None, 0) => None,
                (None, by) => Some(by - 1),
            };
            let Some(line) = index.and_then(|index| lyrics.lines.get(index)) else { continue };
            let is = at.is_some() && by == 1;
            let row = Rect::new(card.x + 18.0, card.y + 11.0 + 28.0 * by as f32, 74.0, 26.0);
            let ink = if is { color.text } else { color.text_secondary.fade(0.8) };
            canvas.text(row, &stamp(line.start + playing.later), Text::Caption, ink, Align::Left);
            let words = Rect { x: row.right(), w: card.w - 110.0, ..row };
            canvas.text(words, &line.row(), if is { Text::Heading } else { Text::Body }, ink, Align::Left);
        }
        card.bottom() + 18.0
    }

    fn editor(&self, area: Rect, touch: &mut Touch) {
        let Some(desk) = self.desk else { return };
        let (canvas, color) = (self.canvas, &self.design.theme.color);
        let (sheet, choice) = (&desk.sheet, |desk| Action::Choose(Choice::Music(Change::Desk(desk))));
        let playing = self.view.playing.filter(|playing| desk.is_for(&playing.track));
        let delay = f64::from(self.settings.verse.delay) / 1000.0;
        let now = playing.map(|playing| playing.position() - delay);
        let at = sheet.at();

        // The line that waits for its time, and one large button.
        let y = area.y;
        let card = Rect::new(area.x, y, area.w, 74.0);
        canvas.fill(card, 0.0, color.surface);
        let row = sheet.rows().get(at);
        let about = format!("Line {} of {}", (at + 1).min(sheet.rows().len()), sheet.rows().len());
        let words = Rect::new(card.x + 18.0, card.y + 10.0, card.w - 200.0, 18.0);
        canvas.text(words, &about, Text::Caption, color.text_secondary, Align::Left);
        let text = row.map_or("", |row| if row.text.is_empty() { "(a break)" } else { row.text.as_str() });
        canvas.text(Rect { y: card.y + 30.0, h: 30.0, ..words }, text, Text::Title, color.text, Align::Left);
        let tap = Rect::new(card.right() - 170.0, card.y + 12.0, 156.0, 50.0);
        let state = touch.target(tap, choice(Desk::Tap));
        let free = playing.is_some();
        let fill = if free { color.accent } else { color.surface_sunken };
        canvas.fill(tap.inset(state.press), 3.0, fill.mix(color.text, 0.07 * state.hover));
        let ink = if free { self.design.on_accent } else { color.text_secondary };
        canvas.text(
            Rect { h: 30.0, y: tap.y + 4.0, ..tap },
            "It starts now",
            Text::Label,
            ink,
            Align::Center,
        );
        canvas.text(Rect { h: 16.0, y: tap.y + 28.0, ..tap }, "Space", Text::Caption, ink, Align::Center);

        // Tools.
        let y = card.bottom() + 10.0;
        let middle = y + 14.5;
        self.round(touch, (area.x + 14.0, middle), Icon::Undo, sheet.can_undo(), self.work(Desk::Undo));
        self.round(touch, (area.x + 44.0, middle), Icon::Redo, sheet.can_redo(), self.work(Desk::Redo));
        let mut x = area.x + 74.0;
        canvas.text(
            Rect::new(x, y, 52.0, 29.0),
            "All lines",
            Text::Caption,
            color.text_secondary,
            Align::Left,
        );
        x += 56.0;
        for (label, by) in [("-0.5 s", -500), ("-0.1 s", -100), ("+0.1 s", 100), ("+0.5 s", 500)] {
            x += self.small_chip(touch, (x, y), label, false, self.work(Desk::Shift(by))) + 5.0;
        }
        x += 10.0;
        let mut tools = vec![("File…", Desk::Import), ("Write…", Desk::New)];
        if desk.has_earlier() {
            tools.push(("Version before", Desk::Restore));
        }
        if sheet.is_changed() {
            tools.push(("Discard", Desk::Discard));
        }
        for (label, desk) in tools {
            x += self.small_chip(touch, (x, y), label, false, self.work(desk)) + 5.0;
        }
        let label = if sheet.is_changed() { "Save" } else { "Saved" };
        let w = canvas.measure(label, Text::Label) + 22.0;
        self.small_chip(touch, (area.right() - w, y), label, sheet.is_changed(), self.work(Desk::Save));
        let close = canvas.measure("Close", Text::Label) + 22.0;
        self.small_chip(touch, (area.right() - w - close - 6.0, y), "Close", false, self.work(Desk::Close));

        // The page.
        let top = y + 40.0;
        let sung = now.and_then(|now| {
            let known = sheet.rows().iter().enumerate().filter_map(|(i, row)| Some((i, row.time?)));
            known.filter(|(_, time)| *time <= now).max_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
        });
        for (place, (index, row)) in sheet.rows().iter().enumerate().skip(desk.first).take(ROWS).enumerate() {
            let line = Rect::new(area.x, top + LINE * place as f32, area.w, LINE - 3.0);
            let chosen = index == at;
            let state = touch.target(line, choice(Desk::Row(index)));
            let fill = if chosen { color.accent.fade(0.30) } else { color.text.fade(0.05 * state.hover) };
            canvas.fill(line, 0.0, fill);
            if sung == Some(index) {
                canvas.fill(
                    Rect::new(line.x + 2.0, line.y + 6.0, 3.0, line.h - 12.0),
                    1.5,
                    self.design.accent_ink,
                );
            }
            let time = Rect::new(line.x + 12.0, line.y, 78.0, line.h);
            let hover = touch.target(time, choice(Desk::Time(index))).hover;
            let early = sheet.is_early(index);
            let (label, ink) = match row.time {
                Some(time) if early => (stamp(time), self.design.theme.danger.ink),
                Some(time) => (stamp(time), color.text),
                None => ("no time".to_owned(), color.text_secondary),
            };
            canvas.text(time, &label, if hover > 0.0 { Text::Label } else { Text::Body }, ink, Align::Left);
            let tools = if chosen { 268.0 } else { 0.0 };
            let words = Rect::new(time.right() + 8.0, line.y, line.w - 106.0 - tools, line.h);
            let text = if row.text.is_empty() { "(a break)" } else { row.text.as_str() };
            let ink = if row.text.is_empty() { color.text_secondary } else { color.text };
            canvas.text(words, text, if chosen { Text::Label } else { Text::Body }, ink, Align::Left);
            if chosen {
                let y = line.y + line.h / 2.0;
                let x = line.right() - tools + 14.0;
                let (first, last) = (index == 0, index + 1 == sheet.rows().len());
                let timed = row.time.is_some();
                let signs = [
                    (Icon::Minus, timed, Desk::Nudge(index, -100)),
                    (Icon::Plus, timed, Desk::Nudge(index, 100)),
                    (Icon::Play, timed && free, Desk::Play(index)),
                    (Icon::Clock, free, Desk::Now(index)),
                    (Icon::Close, timed, Desk::Clear(index)),
                    (Icon::Text, true, Desk::Text(index)),
                    (Icon::Note, true, Desk::Add(index)),
                    (Icon::Up, !first, Desk::Up(index)),
                    (Icon::Down, !last, Desk::Down(index)),
                    (Icon::Trash, true, Desk::Remove(index)),
                ];
                for (i, (icon, free, desk)) in signs.into_iter().enumerate() {
                    self.round(touch, (x + 27.0 * i as f32, y), icon, free, self.work(desk));
                }
                self.tell_signs(touch, x, line, area);
            }
        }
        let count = sheet.rows().len();
        if count > ROWS {
            // How far down the page is.
            let bar = Rect::new(area.right() + 6.0, top, 4.0, LINE * ROWS as f32 - 3.0);
            canvas.fill(bar, 2.0, color.surface_sunken);
            let (part, from) = (ROWS as f32 / count as f32, desk.first as f32 / count as f32);
            canvas.fill(Rect { y: bar.y + bar.h * from, h: bar.h * part, ..bar }, 2.0, color.border_strong);
        }
        let foot = Rect::new(area.x, top + LINE * ROWS as f32 + 3.0, area.w, 18.0);
        let missing = sheet.missing();
        let early = (0..count).filter(|index| sheet.is_early(*index)).count();
        let says = if !desk.note.is_empty() {
            desk.note.clone()
        } else if playing.is_none() {
            format!("These are the lyrics of \"{}\". Play it to set times.", desk.track.title)
        } else if early > 0 {
            "A time in red is before the line above it.".to_owned()
        } else if missing > 0 {
            let lines = if missing == 1 { "One line has" } else { &format!("{missing} lines have") };
            format!("{lines} no time yet. Press Space when a line starts.")
        } else {
            "Space: it starts now. Up, Down: another line. - and +: a little sooner or later. Ctrl+Z, Ctrl+S."
                .to_owned()
        };
        canvas.text(foot, &says, Text::Caption, color.text_secondary, Align::Left);
    }

    /// What the signs of a row mean, under the pointer.
    fn tell_signs(&self, touch: &Touch, x: f32, line: Rect, area: Rect) {
        const NAMES: [&str; 10] = [
            "0.1 s sooner",
            "0.1 s later",
            "Play from here",
            "It starts now",
            "Forget its time",
            "Change the words",
            "Add a line below",
            "Move up",
            "Move down",
            "Delete",
        ];
        let Some((px, _)) = touch.pointer.filter(|(px, py)| line.contains(*px, *py) && *px >= x - 13.0)
        else {
            return;
        };
        let Some(name) = NAMES.get(((px - x + 13.0) / 27.0) as usize) else { return };
        let (canvas, color) = (self.canvas, &self.design.theme.color);
        let w = canvas.measure(name, Text::Caption).ceil() + 18.0;
        let left = (px - w / 2.0).clamp(area.x, area.right() - w);
        let plate = Rect::new(left, line.y - 25.0, w, 22.0);
        canvas.fill(plate, 0.0, color.text);
        canvas.text(plate, name, Text::Caption, color.background, Align::Center);
    }
}
