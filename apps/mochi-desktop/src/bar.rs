//! The menu bar along the top of the screen.

use mochi_design::components;
use mochi_design::icons::Icon;
use mochi_design::prefs::Design;
use mochi_design::tokens::Text;
use mochi_paint::{Align, Canvas, Rect};

use crate::touch::{Action, Touch, lights};

pub const HEIGHT: f32 = 34.0;

pub struct View<'a> {
    /// The app in front.
    pub app: &'a str,
    pub title: &'a str,
    /// Whether the window buttons have something to act on.
    pub has_window: bool,
    /// The line being sung, or the song.
    pub song: Option<&'a str>,
    /// Percent, and whether it is charging.
    pub battery: Option<(u8, bool)>,
    pub clock: &'a str,
}

pub fn draw(canvas: &Canvas, design: &Design, width: f32, view: &View, touch: &mut Touch) {
    touch.targets.clear();
    let color = &design.theme.color;
    let ink = components::panel(design).ink;
    let middle = HEIGHT / 2.0;
    let area = Rect::new(0.0, 0.0, width, HEIGHT);
    canvas.fill(area, 0.0, design.panel_fill());
    canvas.fill(Rect::new(0.0, HEIGHT - 1.0, width, 1.0), 0.0, ink.fade(0.08));

    let hover = |touch: &mut Touch, rect: Rect, action| {
        let state = touch.target(rect, action);
        canvas.fill(rect.inset(3.0), design.corners * 8.0, ink.fade(0.08 * state.hover + 0.06 * state.press));
    };

    // Left: Mochi, the window buttons, the app in front.
    let logo = Rect::new(8.0, 0.0, 44.0, HEIGHT);
    hover(touch, logo, Action::Menu);
    canvas.mascot(logo.x + 8.0, middle - 11.7, 28.0, Default::default(), 0.0, &design.theme.mascot);
    let buttons = [
        (Action::CloseFront, Icon::Close),
        (Action::MinimiseFront, Icon::Minus),
        (Action::ZoomFront, Icon::Plus),
    ];
    let mut x = lights(canvas, design, touch, 60.0, middle, &buttons, view.has_window) + 12.0;
    let song_width = (width * 0.30).min(460.0);
    let left_end = (width - song_width) / 2.0 - 16.0;
    let name_width = canvas.measure(view.app, Text::Label).min(left_end - x).max(0.0).ceil();
    canvas.text(Rect::new(x, 0.0, name_width + 1.0, HEIGHT), view.app, Text::Label, ink, Align::Left);
    x += name_width + 16.0;
    if left_end - x > 60.0 {
        canvas.text(Rect::new(x, 0.0, left_end - x, HEIGHT), view.title, Text::Body, ink, Align::Left);
    }

    // Centre: the music.
    if let Some(song) = view.song {
        let wanted = canvas.measure(song, Text::Label).ceil() + 52.0;
        let w = wanted.min(song_width);
        let pill = Rect::new(((width - w) / 2.0).round(), 0.0, w, HEIGHT);
        hover(touch, pill, Action::TogglePlayer);
        canvas.icon(Icon::Music, pill.x + 20.0, middle, 16.0, ink, color.accent.fade(0.7), design.icons);
        let text = Rect::new(pill.x + 36.0, 0.0, w - 48.0, HEIGHT);
        canvas.text(text, song, Text::Label, ink, Align::Left);
    }

    // Right, from the edge inwards: clock, quick settings, battery.
    let clock_width = canvas.measure(view.clock, Text::Label).ceil() + 24.0;
    let clock = Rect::new(width - 8.0 - clock_width, 0.0, clock_width, HEIGHT);
    hover(touch, clock, Action::Calendar);
    canvas.text(clock, view.clock, Text::Label, ink, Align::Center);
    let quick = Rect::new(clock.x - 38.0, 0.0, 38.0, HEIGHT);
    hover(touch, quick, Action::QuickSettings);
    let tint = color.accent.fade(0.7);
    canvas.icon(Icon::Controls, quick.x + 19.0, middle, 18.0, ink, tint, design.icons);
    if let Some((percent, charging)) = view.battery {
        let label = if charging { format!("{percent}% charging") } else { format!("{percent}%") };
        let w = canvas.measure(&label, Text::Body).ceil() + 2.0;
        let text = Rect::new(quick.x - 8.0 - w, 0.0, w, HEIGHT);
        canvas.text(text, &label, Text::Body, ink, Align::Right);
        canvas.icon(Icon::Battery, text.x - 16.0, middle, 20.0, ink, tint, design.icons);
    }
}
