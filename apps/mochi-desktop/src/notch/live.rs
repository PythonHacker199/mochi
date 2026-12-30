//! The closed notch that changes by itself: it is put together from whatever goes on.
//! Which of it fits together is decided in `brain.blood`.

use super::*;

/// Between two parts, and at both ends.
const GAP: f32 = 12.0;
const END: f32 = 12.0;
/// As narrow as it gets, and the longest line of a song.
const LEAST: f32 = 184.0;
const LINE: f32 = 320.0;

/// Orange for the microphone and green for the camera, as phones have it.
pub const MICROPHONE: Color = Color::rgb(255, 159, 67);
pub const CAMERA: Color = Color::rgb(74, 222, 128);
/// A battery that is nearly empty.
pub const LOW: Color = Color::rgb(255, 122, 89);

/// What the person would want to know now.
fn wishes(view: &View) -> u32 {
    let signs = view.extra.signs;
    let low = view.battery.is_some_and(|battery| battery.charging || battery.percent <= 20);
    [
        (view.song.is_some(), wish::SONG),
        (view.focus.running(), wish::TIMER),
        (view.extra.watch.running(), wish::WATCH),
        (!view.pocket.files.is_empty(), wish::FILES),
        (low, wish::BATTERY),
        (signs.is_some_and(|signs| signs.microphone.is_some()), wish::MICROPHONE),
        (signs.is_some_and(|signs| signs.camera.is_some()), wish::CAMERA),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .fold(0, |all, (_, wish)| all | wish)
}

/// One thing on the right side.
enum Part {
    Bars,
    /// How much of it is left, and the time. A stopwatch has no end.
    Timer(Option<f32>, String),
    Files(usize),
    Power(Battery),
    Time(String),
}

/// As wide as any time with as many digits, so the notch does not tremble.
fn steady(canvas: &Canvas, text: &str) -> f32 {
    let widest: String = text.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect();
    canvas.measure(&widest, Text::Label).ceil() + 1.0
}

impl Part {
    fn width(&self, canvas: &Canvas) -> f32 {
        match self {
            Self::Bars => 20.0,
            Self::Timer(_, text) => 21.0 + steady(canvas, text),
            Self::Files(_) => 16.0,
            Self::Power(battery) => 19.0 + steady(canvas, &format!("{}%", battery.percent)),
            Self::Time(text) => steady(canvas, text),
        }
    }
}

/// The parts from left to right.
fn parts(view: &View) -> Vec<Part> {
    let shown = brain::shown(wishes(view));
    let has = |wish: u32| shown & wish != 0;
    let mut all = Vec::new();
    if has(wish::SONG) {
        all.push(Part::Bars);
    }
    if has(wish::TIMER) {
        all.push(Part::Timer(Some(view.focus.left() / view.focus.length()), view.focus.text()));
    }
    if has(wish::WATCH) {
        all.push(Part::Timer(None, view.extra.watch.text()));
    }
    if has(wish::FILES) {
        all.push(Part::Files(view.pocket.files.len()));
    }
    if let Some(battery) = view.battery.filter(|_| has(wish::BATTERY)) {
        all.push(Part::Power(battery));
    }
    if has(wish::CLOCK) {
        all.push(Part::Time(view.now.time.clone()));
    }
    all
}

fn dots(view: &View) -> impl Iterator<Item = Color> {
    let signs = view.extra.signs;
    let microphone = signs.is_some_and(|signs| signs.microphone.is_some()).then_some(MICROPHONE);
    microphone.into_iter().chain(signs.is_some_and(|signs| signs.camera.is_some()).then_some(CAMERA))
}

/// Draws the signs, the last one at `x`. Returns how wide they are.
pub fn signs(canvas: &Canvas, view: &View, (x, middle): (f32, f32), alpha: f32) -> f32 {
    let mut used = 0.0;
    for color in dots(view) {
        canvas.circle(x - used - 3.0, middle, 3.0, color.fade(alpha));
        used += 10.0;
    }
    used
}

pub fn width(canvas: &Canvas, view: &View) -> f32 {
    let right: f32 = parts(view).iter().map(|part| part.width(canvas) + GAP).sum();
    let signs = dots(view).count() as f32 * 10.0;
    let song = view.song.map_or(0.0, |song| (canvas.measure(song, Text::Label).ceil() + 2.0).min(LINE) + GAP);
    (END * 2.0 + 24.0 + song + right + signs).max(LEAST)
}

impl Notch {
    /// `row` is as wide as the notch.
    pub(super) fn live(
        &mut self,
        canvas: &Canvas,
        design: &Design,
        view: &View,
        row: Rect,
        alpha: f32,
        marks: Trio,
    ) {
        let look = Look::ON_DARK.fade(alpha);
        let middle = row.y + row.h / 2.0;
        let start = row.x + END;
        if view.song.is_some() {
            self.player.draw_cover(canvas, design, &look, Rect::new(start - 1.0, middle - 11.0, 22.0, 22.0));
        } else if alpha > 0.5 {
            let face = if view.focus.running() { Expression::Delighted } else { Expression::Calm };
            canvas.mascot(start, middle - 11.0, 25.0, face, 0.0, &design.theme.mascot);
        }
        let mut x = row.right() - END;
        x -= signs(canvas, view, (x + 3.0, middle), alpha);
        for part in parts(view).iter().rev() {
            let w = part.width(canvas);
            x -= w;
            self.part(canvas, design, view, part, Rect::new(x, middle - 10.0, w, 20.0), alpha, marks);
            x -= GAP;
        }
        if let Some(song) = view.song {
            let from = start + 24.0 + GAP - 3.0;
            canvas.text(
                Rect::new(from, middle - 10.0, x - from + 3.0, 20.0),
                song,
                Text::Label,
                look.ink,
                Align::Center,
            );
        }
        // How far the song is, as a thin line at the lower edge.
        if let Some(playing) = view.playing.filter(|playing| playing.track.duration > 0.0) {
            let done = (playing.position() / playing.track.duration).clamp(0.0, 1.0) as f32;
            let line = Rect::new(row.x + 24.0, row.bottom() - 1.5, (row.w - 48.0) * done, 1.5);
            canvas.fill(line, 0.7, marks[0].fade(alpha));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn part(
        &mut self,
        canvas: &Canvas,
        design: &Design,
        view: &View,
        part: &Part,
        place: Rect,
        alpha: f32,
        marks: Trio,
    ) {
        let ink = Color::WHITE.fade(alpha);
        let middle = place.y + place.h / 2.0;
        match part {
            Part::Bars => self.equaliser(canvas, design, view, (place.x, middle), alpha, marks),
            Part::Timer(left, text) => {
                let x = place.x + 7.0;
                canvas.ring(x, middle, 6.0, 2.4, 1.0, ink.fade(0.22));
                match left {
                    Some(left) => canvas.ring(x, middle, 6.0, 2.4, left.max(0.01), marks[0].fade(alpha)),
                    // One round in a minute.
                    None => {
                        let turn = view.extra.watch.seconds() / 60.0 * std::f32::consts::TAU;
                        canvas.circle(
                            x + turn.sin() * 6.0,
                            middle - turn.cos() * 6.0,
                            2.2,
                            marks[0].fade(alpha),
                        );
                    }
                }
                canvas.text(
                    Rect { x: place.x + 20.0, w: place.w - 20.0, ..place },
                    text,
                    Text::Label,
                    ink,
                    Align::Left,
                );
            }
            Part::Files(count) => {
                canvas.circle(place.x + 8.0, middle, 8.0, marks[0].fade(alpha));
                let place = Rect { x: place.x - 2.0, w: 20.0, ..place };
                canvas.text(place, &count.to_string(), Text::Caption, FILL.fade(alpha), Align::Center);
            }
            Part::Power(battery) => {
                let (icon, color) =
                    if battery.charging { (Icon::Bolt, CAMERA) } else { (Icon::Battery, LOW) };
                let color = color.fade(alpha);
                canvas.icon(icon, place.x + 8.0, middle, 15.0, color, color.fade(0.4), IconStyle::Duotone);
                let text = format!("{}%", battery.percent);
                canvas.text(
                    Rect { x: place.x + 18.0, w: place.w - 18.0, ..place },
                    &text,
                    Text::Label,
                    ink,
                    Align::Left,
                );
            }
            Part::Time(text) => canvas.text(place, text, Text::Label, ink, Align::Right),
        }
    }
}
