//! Cover, controls and moving lyrics. The notch and the widgets are built from these.

use std::sync::Arc;

use mochi_design::Color;
use mochi_design::icons::Icon;
use mochi_design::prefs::{Design, IconStyle};
use mochi_design::tokens::{Motion, Radius, Text, approach};
use mochi_music::motion::{Unit, letters_stand_alone};
use mochi_music::{Line, Lyrics, Pose, Style, Sync};
use mochi_paint::{Align, Block, Canvas, Picture, Rect, Resources};

use crate::apps::Pixels;
use crate::art::backdrop;
use crate::colors::{Trio, of_cover};
use crate::media::{LIBRARY, Playing, Words};
use crate::touch::{Action, Touch};

/// When the next frame is needed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Next {
    Frame,
    After(f32),
    Never,
}

impl Next {
    pub fn sooner(self, other: Self) -> Self {
        match (self, other) {
            (Self::Frame, _) | (_, Self::Frame) => Self::Frame,
            (Self::After(a), Self::After(b)) => Self::After(a.min(b)),
            (Self::After(a), Self::Never) | (Self::Never, Self::After(a)) => Self::After(a),
            _ => Self::Never,
        }
    }
}

/// One word or letter, laid out once and then only moved.
struct Piece {
    block: Block,
    place: Rect,
    start: f64,
    end: f64,
}

/// The line on screen in the styles that show one line at a time.
struct Stage {
    key: (usize, Style, u32, u32),
    size: f32,
    height: f32,
    pieces: Vec<Piece>,
}

/// All lines, for the scrolling style.
struct List {
    lyrics: Arc<Lyrics>,
    blocks: Vec<Block>,
    tops: Vec<f32>,
    scroll: Option<f32>,
}

#[derive(Default)]
pub struct Player {
    stage: Option<Stage>,
    stage_lyrics: Option<Arc<Lyrics>>,
    list: Option<List>,
    cover: Option<(Arc<Pixels>, Picture, Picture)>,
    colors: Option<Trio>,
}

pub struct View<'a> {
    pub playing: &'a Playing,
    pub words: &'a Words,
    pub style: Style,
    /// Whether there is room for the whole list of lyrics.
    pub list: bool,
    /// Milliseconds since the last frame.
    pub elapsed: f32,
}

/// Colours for what lies directly on the background.
pub struct Look {
    pub ink: Color,
    /// Fill of the play button, and the sign on it.
    pub main: Color,
    pub on_main: Color,
}

impl Look {
    /// For black, and for a cover's backdrop.
    pub const ON_DARK: Self = Self { ink: Color::WHITE, main: Color::WHITE, on_main: Color::rgb(20, 20, 28) };

    pub fn fade(&self, by: f32) -> Self {
        Self { ink: self.ink.fade(by), main: self.main.fade(by), on_main: self.on_main.fade(by) }
    }

    /// For a panel in the theme's colours.
    pub fn on_panel(design: &Design) -> Self {
        Self { ink: design.theme.color.text, main: design.theme.color.accent, on_main: design.on_accent }
    }
}

impl Player {
    /// Drop everything that lives on the graphics card.
    pub fn forget(&mut self) {
        self.cover = None;
    }

    /// The strongest colours of the cover.
    pub fn colors(&self) -> Option<Trio> {
        self.colors
    }

    /// The cover's colours as a soft picture. Returns false without a cover.
    pub fn backdrop(&self, canvas: &Canvas, rect: Rect, radius: f32, opacity: f32) -> bool {
        self.cover.as_ref().is_some_and(|(_, _, soft)| {
            canvas.picture(soft, rect, radius, opacity);
            true
        })
    }

    /// Prepares the cover of the song. Call it before the other methods.
    pub fn take_cover(&mut self, canvas: &Canvas, playing: Option<&Playing>) {
        let art = playing.and_then(|p| p.art.as_ref());
        match (art, &self.cover) {
            (None, _) => (self.cover, self.colors) = (None, None),
            (Some(new), Some((old, _, _))) if Arc::ptr_eq(new, old) => {}
            (Some(new), _) => {
                let picture = |p: &Pixels| canvas.make_picture(p.width, p.height, &p.data);
                self.cover =
                    picture(new).zip(picture(&backdrop(new))).map(|(full, soft)| (new.clone(), full, soft));
                self.colors = of_cover(new);
            }
        }
    }

    /// The sharp cover as a background. Returns false without one.
    pub fn draw_whole(&self, canvas: &Canvas, rect: Rect, radius: f32) -> bool {
        self.cover.as_ref().is_some_and(|(_, full, _)| {
            canvas.picture(full, rect, radius, 1.0);
            true
        })
    }

    /// Everything fades together with `look.ink`.
    pub fn draw_cover(&self, canvas: &Canvas, design: &Design, look: &Look, rect: Rect) {
        let radius = design.radius(Radius::Medium).min(rect.w * 0.28);
        if let Some((_, cover, _)) = &self.cover {
            canvas.picture(cover, rect, radius, look.ink.opacity());
        } else {
            canvas.fill(rect, radius, look.main);
            let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
            canvas.icon(Icon::Music, x, y, rect.w * 0.5, look.on_main, look.on_main.fade(0.2), design.icons);
        }
        canvas.outline(rect, radius, 1.0, look.ink.fade(0.12));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn style_button(
        &self,
        canvas: &Canvas,
        design: &Design,
        view: &View,
        touch: &mut Touch,
        look: &Look,
        right: f32,
        middle: f32,
    ) {
        if !matches!(view.words, Words::Found(_)) {
            return;
        }
        let label = view.style.name();
        let w = canvas.measure(label, Text::Label).ceil() + 42.0;
        let rect = Rect::new(right - w, middle - 14.0, w, 28.0);
        let state = touch.target(rect, Action::NextStyle);
        canvas.fill(rect, 14.0, look.ink.fade(0.10 + 0.08 * state.hover + 0.06 * state.press));
        canvas.icon(Icon::Text, rect.x + 17.0, middle, 14.0, look.ink, look.ink.fade(0.0), design.icons);
        canvas.text(
            Rect::new(rect.x + 29.0, rect.y, w - 36.0, 28.0),
            label,
            Text::Label,
            look.ink,
            Align::Left,
        );
    }

    pub fn progress(
        &self,
        canvas: &Canvas,
        touch: &mut Touch,
        look: &Look,
        playing: &Playing,
        rect: Rect,
        times: bool,
    ) {
        let duration = playing.track.duration;
        if duration <= 0.0 {
            return;
        }
        let position = playing.position();
        let state = if playing.can_seek { touch.target(rect, Action::Scrub) } else { Default::default() };
        let thick = 4.0 + 2.0 * state.hover;
        let line = Rect::new(rect.x, rect.y + rect.h / 2.0 - thick / 2.0, rect.w, thick);
        let done = (position / duration) as f32;
        canvas.fill(line, thick / 2.0, look.ink.fade(0.28));
        canvas.fill(Rect { w: (line.w * done).max(thick), ..line }, thick / 2.0, look.ink);
        if state.hover > 0.0 {
            canvas.circle(line.x + line.w * done, rect.y + rect.h / 2.0, 7.0, look.ink);
        }
        if times {
            let below = Rect::new(rect.x, rect.bottom() - 4.0, rect.w, 18.0);
            canvas.text(below, &clock(position), Text::Caption, look.ink, Align::Left);
            canvas.text(below, &clock(duration), Text::Caption, look.ink, Align::Right);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn controls(
        &self,
        canvas: &Canvas,
        touch: &mut Touch,
        look: &Look,
        playing: &Playing,
        x: f32,
        y: f32,
        radius: f32,
    ) {
        let side = radius * 1.5;
        for (action, icon, at) in [
            (Action::Previous, Icon::Previous, x - radius - side * 0.8),
            (Action::Next, Icon::Next, x + radius + side * 0.8),
        ] {
            let state = touch.target(Rect::new(at - side / 2.0, y - side / 2.0, side, side), action);
            canvas.circle(at, y, side / 2.0, look.ink.fade(0.12 * state.hover + 0.10 * state.press));
            canvas.icon(icon, at, y, radius * 0.85, look.ink, look.ink, IconStyle::Duotone);
        }
        let state =
            touch.target(Rect::new(x - radius, y - radius, radius * 2.0, radius * 2.0), Action::PlayPause);
        canvas.circle(x, y, radius * (1.0 + 0.06 * state.hover - 0.08 * state.press), look.main);
        let icon = if playing.playing { Icon::Pause } else { Icon::Play };
        canvas.icon(icon, x, y, radius * 0.95, look.on_main, look.on_main, IconStyle::Duotone);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn lyrics(
        &mut self,
        canvas: &Canvas,
        res: &Resources,
        design: &Design,
        view: &View,
        touch: &mut Touch,
        look: &Look,
        area: Rect,
        sizes: &[f32],
    ) -> Next {
        let lyrics = match view.words {
            Words::Found(lyrics) => lyrics.clone(),
            other => {
                notice(canvas, design, touch, look, area, other);
                return Next::Never;
            }
        };
        // While the notch opens, there can be less than no room. Whoever moves asks for
        // the next picture, so nothing is missed.
        if area.w < 1.0 || area.h < 1.0 || lyrics.lines.is_empty() {
            return Next::Never;
        }
        let playing = view.playing;
        let now = playing.sung();
        let still = design.animation == 0.0;
        if lyrics.sync == Sync::None {
            return self.untimed(canvas, res, design, view, touch, look, area, &lyrics, sizes);
        }
        if view.style == Style::Flow && view.list {
            let current = lyrics.line_at(now);
            let since = current.map_or(9.0, |index| (now - lyrics.lines[index].start) as f32);
            let moving = self.flow(canvas, res, design, view, touch, look, area, &lyrics, current, since);
            let soon = lyrics.lines.iter().map(|l| l.start).find(|start| *start > now);
            let soon = soon.and_then(|start| playing.until(start)).map_or(Next::Never, Next::After);
            return if moving { Next::Frame } else { soon };
        }

        if let Some(done) = lyrics.break_at(now) {
            // Three dots fill up, so it is clear when singing starts again.
            for dot in 0..3u8 {
                let filled = (done * 3.0 - f32::from(dot)).clamp(0.0, 1.0);
                let x = area.x + area.w / 2.0 + (f32::from(dot) - 1.0) * 22.0;
                canvas.circle(
                    x,
                    area.y + area.h / 2.0,
                    5.0 + 1.5 * filled,
                    look.ink.fade(0.35 + 0.65 * filled),
                );
            }
            return if playing.runs() { Next::After(0.05) } else { Next::Never };
        }
        let Some(index) = lyrics.line_at(now) else { return Next::Never };
        let line = &lyrics.lines[index];
        // The scrolling list needs room. Without it, words light up instead.
        let style = if view.style == Style::Flow { Style::Glow } else { view.style };
        self.set_stage(canvas, res, design, &lyrics, index, style, area, sizes);
        if let Some(stage) = &self.stage {
            stage.draw(canvas, look, area, style, line, now, still);
        }
        if !playing.runs() {
            return Next::Never;
        }
        let next_start = lyrics.lines.get(index + 1).map_or(f64::INFINITY, |l| l.start);
        if !still && style.busy(line, now) {
            Next::Frame
        } else {
            let wake = if now < line.leave() - 0.3 {
                line.leave() - 0.3
            } else {
                next_start.min(line.leave() + 3.0)
            };
            playing.until(wake).map_or(Next::Never, |wait| Next::After(wait.max(0.005)))
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn set_stage(
        &mut self,
        canvas: &Canvas,
        res: &Resources,
        design: &Design,
        lyrics: &Arc<Lyrics>,
        index: usize,
        style: Style,
        area: Rect,
        sizes: &[f32],
    ) {
        let key = (index, style, area.w as u32, area.h as u32);
        let same_song = self.stage_lyrics.as_ref().is_some_and(|old| Arc::ptr_eq(old, lyrics));
        if same_song && self.stage.as_ref().is_some_and(|stage| stage.key == key) {
            return;
        }
        self.stage_lyrics = Some(lyrics.clone());
        self.stage = canvas.try_make(|| Stage::new(res, design, &lyrics.lines[index], key, area, sizes));
    }

    /// Lyrics that nobody gave times: they stand still, and the person turns them.
    #[allow(clippy::too_many_arguments)]
    fn untimed(
        &mut self,
        canvas: &Canvas,
        res: &Resources,
        design: &Design,
        view: &View,
        touch: &mut Touch,
        look: &Look,
        area: Rect,
        lyrics: &Arc<Lyrics>,
        sizes: &[f32],
    ) -> Next {
        let page = view.playing.page.min(lyrics.lines.len() - 1);
        let text = Rect { w: (area.w - 40.0).max(1.0), ..area };
        let mut moving = false;
        if view.list {
            let note = Rect { h: 18.0, ..text };
            canvas.text(note, "This song has no times", Text::Caption, look.ink.fade(0.7), Align::Left);
            let rest = Rect { y: area.y + 26.0, h: (area.h - 26.0).max(1.0), ..text };
            moving = self.flow(canvas, res, design, view, touch, look, rest, lyrics, Some(page), 9.0);
        } else {
            self.set_stage(canvas, res, design, lyrics, page, Style::Flow, text, sizes);
            if let Some(stage) = &self.stage {
                stage.draw(canvas, look, text, Style::Flow, &lyrics.lines[page], 0.0, true);
            }
        }
        let middle = area.y + area.h / 2.0;
        for (icon, by, y) in [(Icon::Up, -1, middle - 17.0), (Icon::Down, 1, middle + 17.0)] {
            let free = if by < 0 { page > 0 } else { page + 1 < lyrics.lines.len() };
            let button = Rect::new(area.right() - 32.0, y - 15.0, 30.0, 30.0);
            let state = if free { touch.target(button, Action::Turn(by)) } else { Default::default() };
            let ink = look.ink.fade(if free { 0.95 } else { 0.3 });
            canvas.circle(button.x + 15.0, y, 15.0, look.ink.fade(0.08 + 0.1 * state.hover));
            canvas.icon(icon, button.x + 15.0, y, 15.0, ink, ink, IconStyle::Line);
        }
        if moving { Next::Frame } else { Next::Never }
    }

    /// The scrolling list. Returns true while it moves.
    #[allow(clippy::too_many_arguments)]
    fn flow(
        &mut self,
        canvas: &Canvas,
        res: &Resources,
        design: &Design,
        view: &View,
        touch: &mut Touch,
        look: &Look,
        area: Rect,
        lyrics: &Arc<Lyrics>,
        current: Option<usize>,
        since: f32,
    ) -> bool {
        const SIZE: f32 = 25.0;
        const SPACE: f32 = 16.0;
        if !self.list.as_ref().is_some_and(|list| Arc::ptr_eq(&list.lyrics, lyrics)) {
            self.list = canvas.try_make(|| {
                let mut top = 0.0;
                let mut list =
                    List { lyrics: lyrics.clone(), blocks: Vec::new(), tops: Vec::new(), scroll: None };
                for line in &lyrics.lines {
                    let block = res.block(&line.text(), SIZE, area.w, &design.font, Align::Left)?;
                    list.tops.push(top);
                    top += block.height + SPACE;
                    list.blocks.push(block);
                }
                Ok(list)
            });
        }
        let Some(list) = &mut self.list else { return false };
        let untimed = lyrics.sync == Sync::None;
        let first = current.unwrap_or(0);
        let goal = list.tops[first] + list.blocks[first].height / 2.0 - area.h * 0.36;
        let duration = design.duration(Motion::Settle) * 2.2;
        let from = list.scroll.unwrap_or(goal);
        // A jump to another part of the song should not race through all lines.
        let from = from.clamp(goal - area.h * 1.5, goal + area.h * 1.5);
        let near = (from - goal).abs() < 0.3;
        let scroll = if near { goal } else { approach(from, goal, view.elapsed, duration) };
        list.scroll = Some(scroll);

        let t = if design.animation == 0.0 { 1.0 } else { (since / 0.35).clamp(0.0, 1.0) };
        let rise = t * t * (3.0 - 2.0 * t);
        let can_seek = view.playing.can_seek || untimed;
        canvas.clipped(area, || {
            for (index, (block, top)) in list.blocks.iter().zip(&list.tops).enumerate() {
                let y = area.y + top - scroll;
                if y > area.bottom() || y + block.height < area.y {
                    continue;
                }
                let light = match current.filter(|_| !untimed) {
                    Some(now) if now == index => rise,
                    Some(now) if now == index + 1 => 1.0 - rise,
                    _ => 0.0,
                };
                let visible = Rect::new(area.x, y, area.w, block.height).intersect(area);
                let state =
                    if can_seek { touch.target(visible, Action::Line(index)) } else { Default::default() };
                let edge = ((y + block.height - area.y).min(area.bottom() - y - 16.0) / 70.0).clamp(0.0, 1.0);
                let rest = if untimed { 0.92 } else { 0.5 };
                let alpha = (rest + 0.5 * light + 0.2 * state.hover).min(1.0) * edge;
                let scale = if untimed { 0.95 } else { 0.90 + 0.10 * light };
                canvas.posed(area.x, y + block.height / 2.0, scale, (0.0, 0.0), || {
                    canvas.block(block, area.x, y, look.ink.fade(alpha));
                });
            }
        });
        scroll != goal || t < 1.0
    }
}

impl Stage {
    fn new(
        res: &Resources,
        design: &Design,
        line: &Line,
        key: (usize, Style, u32, u32),
        area: Rect,
        sizes: &[f32],
    ) -> windows::core::Result<Self> {
        let text = line.text();
        let style = key.1;
        let font = &design.font;
        let longest =
            line.words.iter().map(|w| w.text.trim()).max_by_key(|w| w.chars().count()).unwrap_or("");
        let mut size = sizes[sizes.len() - 1];
        // One line at a smaller size reads better than a last word on its own.
        let mut one_line = false;
        for candidate in sizes {
            one_line = res.block(&text, *candidate, 10_000.0, font, Align::Left)?.width <= area.w;
            if one_line {
                size = *candidate;
                break;
            }
        }
        for candidate in sizes.iter().filter(|_| !one_line) {
            let fits_down = res.block(&text, *candidate, area.w, font, Align::Center)?.height <= area.h;
            let fits_across = res.block(longest, *candidate, 10_000.0, font, Align::Left)?.width <= area.w;
            if fits_down && fits_across {
                size = *candidate;
                break;
            }
        }
        let whole = res.block(&text, size, area.w, font, Align::Center)?;
        let letters = style.unit() == Unit::Letter && letters_stand_alone(&text);
        let mut pieces = Vec::new();
        let mut at = 0;
        let mut add = |text: &str, start, end, at: u32| -> windows::core::Result<()> {
            if !text.trim().is_empty() {
                let length = text.trim_end().encode_utf16().count() as u32;
                let block = res.block(text.trim_end(), size, 10_000.0, font, Align::Left)?;
                pieces.push(Piece { block, place: whole.part(at, length)?, start, end });
            }
            Ok(())
        };
        for word in &line.words {
            if letters {
                let count = word.text.chars().count().max(1) as f64;
                let each = (word.end - word.start) / count;
                for (number, letter) in word.text.chars().enumerate() {
                    let start = word.start + each * number as f64;
                    add(letter.encode_utf8(&mut [0; 4]), start, start + each, at)?;
                    at += letter.len_utf16() as u32;
                }
            } else {
                add(&word.text, word.start, word.end, at)?;
                at += word.text.encode_utf16().count() as u32;
            }
        }
        Ok(Self { key, size, height: whole.height, pieces })
    }

    #[allow(clippy::too_many_arguments)]
    fn draw(
        &self,
        canvas: &Canvas,
        look: &Look,
        area: Rect,
        style: Style,
        line: &Line,
        now: f64,
        still: bool,
    ) {
        let top = area.y + (area.h - self.height) / 2.0;
        let quiet = look.ink.fade(0.45);
        let mut caret = None;
        let last = self.pieces.len().saturating_sub(1).max(1) as f64;
        for (index, piece) in self.pieces.iter().enumerate() {
            let start = style.starts(line, piece.start, index as f64 / last);
            let pose = if still { Pose::REST } else { style.pose(now, start, line.leave()) };
            let (x, y) = (area.x + piece.place.x, top + piece.place.y);
            let middle = (x + piece.place.w / 2.0, y + piece.place.h * 0.55);
            let shift = (pose.dx * self.size, pose.dy * self.size);
            canvas.posed(middle.0, middle.1, pose.scale, shift, || {
                if style == Style::Glow && !still {
                    // Without word times the light goes on for the whole line.
                    let length = if line.timed { (piece.end - piece.start).max(0.05) } else { 0.18 };
                    let sung = ((now - piece.start) / length).clamp(0.0, 1.0) as f32;
                    if !line.timed {
                        canvas.block(&piece.block, x, y, quiet.mix(look.ink, sung).fade(pose.alpha));
                        return;
                    }
                    canvas.block(&piece.block, x, y, quiet.fade(pose.alpha));
                    if sung > 0.0 {
                        let part = Rect::new(x - 2.0, y, (piece.place.w + 4.0) * sung, piece.place.h);
                        canvas.clipped(part, || canvas.block(&piece.block, x, y, look.ink.fade(pose.alpha)));
                    }
                } else {
                    let color = quiet.mix(look.ink, pose.light);
                    canvas.block(&piece.block, x, y, color.fade(pose.alpha));
                }
            });
            if now >= start {
                caret = Some((x + piece.place.w + 3.0, y, pose.alpha));
            }
        }
        if style == Style::Type
            && !still
            && let Some((x, y, alpha)) = caret
        {
            let bar = Rect::new(x, y + self.size * 0.22, 3.0, self.size * 0.92);
            canvas.fill(bar, 1.5, look.ink.fade(alpha * 0.9));
        }
    }
}

/// What to say when there are no lyrics to show.
fn notice(canvas: &Canvas, design: &Design, touch: &mut Touch, look: &Look, area: Rect, words: &Words) {
    let text = |y: f32, text: &str, style| {
        canvas.text(Rect::new(area.x, y, area.w, 24.0), text, style, look.ink, Align::Center);
    };
    let button = |touch: &mut Touch, y: f32, label: &str, action| {
        let w = canvas.measure(label, Text::Label).ceil() + 40.0;
        let rect = Rect::new(area.x + (area.w - w) / 2.0, y, w, 36.0);
        let state = touch.target(rect, action);
        let radius = design.radius(Radius::Medium);
        canvas.fill(rect.inset(state.press), radius, look.main);
        canvas.outline(rect.inset(state.press), radius, 1.0, look.on_main.fade(0.3 * state.hover));
        canvas.text(rect, label, Text::Label, look.on_main, Align::Center);
    };
    let middle = area.y + area.h / 2.0;
    let roomy = area.h > 150.0;
    match words {
        // Wherever it is asked, it says what is sent and to whom.
        Words::Off if roomy => {
            text(middle - 76.0, "Sing along?", Text::Heading);
            text(middle - 46.0, "To find lyrics, MOCHI sends the song's", Text::Body);
            text(middle - 26.0, &format!("title and artist to {LIBRARY}."), Text::Body);
            button(touch, middle + 14.0, "Show lyrics", Action::AllowLyrics);
        }
        Words::Off => {
            button(touch, middle - 28.0, "Show lyrics", Action::AllowLyrics);
            text(middle + 10.0, &format!("Sends the title and artist to {LIBRARY}"), Text::Caption);
        }
        Words::Searching => text(middle - 12.0, "Looking for lyrics", Text::Body),
        Words::Missing => text(middle - 12.0, "No lyrics found for this song", Text::Body),
        Words::Instrumental => text(middle - 12.0, "No words in this one. Enjoy!", Text::Body),
        Words::Offline => {
            if roomy {
                text(middle - 40.0, "Could not reach the lyrics library", Text::Body);
            }
            button(touch, if roomy { middle } else { middle - 18.0 }, "Try again", Action::RetryLyrics);
        }
        Words::Found(_) => {}
    }
}

/// The progress bar and clock change about once a second.
pub fn progress_wake(playing: &Playing) -> Next {
    if playing.runs() && playing.track.duration > 0.0 {
        Next::After((1.02 - playing.position().fract() as f32) / playing.clock.speed() as f32)
    } else {
        Next::Never
    }
}

pub fn clock(seconds: f64) -> String {
    let whole = seconds.max(0.0) as u64;
    format!("{}:{:02}", whole / 60, whole % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_soonest_frame_wins() {
        assert_eq!(Next::Never.sooner(Next::After(1.0)), Next::After(1.0));
        assert_eq!(Next::After(2.0).sooner(Next::After(1.0)), Next::After(1.0));
        assert_eq!(Next::After(0.1).sooner(Next::Frame), Next::Frame);
    }

    #[test]
    fn times_read_as_minutes_and_seconds() {
        assert_eq!([0.0, 61.9, 3600.0, -1.0].map(clock), ["0:00", "1:01", "60:00", "0:00"]);
    }
}
