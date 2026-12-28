//! The controls of the immersive screen: a strip at its lower edge that is only there while
//! somebody wants it. The lyric never has to share the stage with a toolbar.

use mochi_design::Color;
use mochi_design::tokens::Text;
use mochi_paint::{Align, Canvas, Rect};

use super::piece::Piece;
use super::{Change, Dress, players};
use crate::menu::Choice;
use crate::touch::{Action, Touch};

/// The height of the row with the choices, and of the one with the buttons of the player.
const ROW: f32 = 40.0;
const PLAYER: f32 = 100.0;
/// How far up from the lower edge the pointer calls the controls.
const CALL: f32 = 110.0;
/// So long they stay when the pointer has left them, in seconds.
const STAY: f32 = 1.6;
/// The words at the beginning stay so long.
const HINT: f32 = 5.0;

/// When the controls are there.
#[derive(Clone, Copy, Debug, Default)]
pub struct Curtain {
    /// When the screen was entered.
    pub entered: Option<f32>,
    /// Until when they are shown.
    until: f32,
}

impl Curtain {
    /// Shows them without the pointer, for as long as it takes to look for it.
    pub fn call(&mut self, time: f32) {
        self.until = time + 6.0;
    }

    /// For how much longer they are there, if they are.
    pub fn open(&mut self, pointer: Option<(f32, f32)>, safe: Rect, time: f32) -> Option<f32> {
        let high = if self.until > time { ROW * 2.0 + PLAYER } else { CALL };
        if pointer.is_some_and(|(x, y)| safe.contains(x, y) && y > safe.bottom() - high) {
            self.until = self.until.max(time + STAY);
        }
        let left = self.until - time;
        (left > 0.0).then_some(left)
    }

    /// The same for the words at the beginning.
    pub fn hint(&self, time: f32) -> Option<f32> {
        self.entered.map(|entered| entered + HINT - time).filter(|left| *left > 0.0)
    }

    /// Whether a window that lets clicks through should take them here.
    pub fn takes((_, y): (f32, f32), safe: Rect, open: bool) -> bool {
        y < safe.bottom() && y > safe.bottom() - if open { ROW * 2.0 + PLAYER } else { CALL }
    }

    pub fn is_open(&self, time: f32) -> bool {
        self.until > time
    }
}

/// How to get out and where the controls are, only right after it was entered.
pub fn hint(canvas: &Canvas, safe: Rect, left: f32) {
    let text = "Esc leaves      Lower edge: controls";
    let w = canvas.measure(text, Text::Label) + 36.0;
    let r = Rect::new(safe.x + (safe.w - w) / 2.0, safe.bottom() - 62.0, w, 34.0);
    let part = left.min(1.0);
    canvas.fill(r, 2.0, Color::rgb(14, 14, 16).fade(0.88 * part));
    canvas.text(r, text, Text::Label, Color::WHITE.fade(part), Align::Center);
}

pub fn draw(
    stage: &players::Stage,
    player: &mut crate::player::Player,
    piece: &Piece,
    safe: Rect,
    touch: &mut Touch,
) {
    let canvas = stage.canvas;
    let voice = piece.seen().find(|layer| layer.kind.leads()).map_or("", |layer| layer.font.label());
    let switch = |on: bool| if on { "on" } else { "off" };
    let dress = Change::Dress;
    let all: [(String, Change); 11] = [
        ("‹".into(), dress(Dress::Previous)),
        (piece.from.label().into(), dress(Dress::Next)),
        ("›".into(), dress(Dress::Next)),
        (format!("Type: {voice}"), dress(Dress::Font)),
        (format!("Behind: {}", piece.backing().label()), dress(Dress::Back)),
        (format!("Solid: {} %", piece.ground), dress(Dress::Ground)),
        (format!("Movement: {}", piece.motion.label()), dress(Dress::Motion)),
        (format!("Artwork: {}", switch(piece.shows_art())), dress(Dress::Art)),
        (format!("Graphs: {}", switch(piece.shows_graphs())), dress(Dress::Graphs)),
        ("Compact player".into(), Change::Compact),
        ("Leave".into(), Change::Full),
    ];
    // In as many rows as the screen needs.
    let wide = |label: &str| canvas.measure(label, Text::Label).ceil() + 22.0;
    let room = safe.w - 48.0;
    let mut rows: Vec<Vec<(usize, f32)>> = vec![Vec::new()];
    let mut x = 0.0;
    for (index, (label, _)) in all.iter().enumerate() {
        let w = wide(label);
        if x + w > room && x > 0.0 {
            rows.push(Vec::new());
            x = 0.0;
        }
        x += w + 4.0;
        if let Some(row) = rows.last_mut() {
            row.push((index, w));
        }
    }
    let player_high = if stage.playing.is_some() { PLAYER } else { 0.0 };
    let high = ROW * rows.len() as f32 + player_high + 6.0;
    let strip = Rect::new(safe.x, safe.bottom() - high, safe.w, high);
    canvas.fill(strip, 0.0, Color::rgb(14, 14, 16));
    let mut y = strip.y + 4.0;
    for row in rows {
        let long: f32 = row.iter().map(|(_, w)| w + 4.0).sum();
        let mut x = safe.x + ((safe.w - long) / 2.0).max(24.0);
        for (index, w) in row {
            let (label, change) = &all[index];
            let r = Rect::new(x, y + 5.0, w, ROW - 10.0);
            let state = touch.target(r, Action::Choose(Choice::Music(*change)));
            canvas.fill(r, 2.0, Color::WHITE.fade(0.13 * state.hover));
            canvas.text(r, label, Text::Label, Color::WHITE.fade(0.80 + 0.20 * state.hover), Align::Center);
            x += w + 4.0;
        }
        y += ROW;
    }
    if let Some(playing) = stage.playing {
        canvas.fill(Rect::new(safe.x, y + 1.0, safe.w, 1.0), 0.0, Color::WHITE.fade(0.12));
        stage.buttons(player, touch, playing, (safe.x + 32.0, y + 4.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_come_at_the_lower_edge_and_go_by_themselves() {
        let safe = Rect::new(0.0, 0.0, 1920.0, 1152.0);
        let mut curtain = Curtain::default();
        assert!(curtain.open(Some((900.0, 400.0)), safe, 10.0).is_none(), "not in the middle of the lyric");
        assert!(curtain.open(Some((900.0, 1100.0)), safe, 11.0).is_some());
        // Open, they are higher, and stay as long as the pointer is on them.
        assert!(curtain.open(Some((900.0, 1000.0)), safe, 12.0).is_some());
        assert!(curtain.open(Some((900.0, 1000.0)), safe, 13.2).is_some());
        assert!(curtain.open(None, safe, 14.0).is_some());
        assert!(curtain.open(None, safe, 16.0).is_none());
        curtain.call(20.0);
        assert!(curtain.open(None, safe, 24.0).is_some() && curtain.open(None, safe, 27.0).is_none());
        assert!(!Curtain::takes((5.0, 1160.0), safe, true), "the taskbar is not ours");
    }
}
