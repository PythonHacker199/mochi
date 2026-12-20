//! Which part of a panel the pointer is on.

use mochi_design::components::State;
use mochi_design::icons::Icon;
use mochi_design::prefs::Design;
use mochi_paint::{Canvas, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Menu,
    CloseFront,
    MinimiseFront,
    ZoomFront,
    TogglePlayer,
    QuickSettings,
    Calendar,
    Tile(usize),
    Previous,
    PlayPause,
    Next,
    NextStyle,
    HidePlayer,
    ResizePlayer,
    AllowLyrics,
    RetryLyrics,
    /// The progress bar; the pointer says where to.
    Scrub,
    /// Jump to a line of the lyrics.
    Line(usize),
}

#[derive(Default)]
pub struct Touch {
    pub pointer: Option<(f32, f32)>,
    pub pressed: Option<Action>,
    /// Filled while drawing. Later targets lie on top of earlier ones.
    pub targets: Vec<(Rect, Action)>,
}

impl Touch {
    pub fn hit(&self) -> Option<(Rect, Action)> {
        let (x, y) = self.pointer?;
        self.targets.iter().rev().find(|(rect, _)| rect.contains(x, y)).copied()
    }

    /// Registers a target and tells how it should look.
    pub fn target(&mut self, rect: Rect, action: Action) -> State {
        self.targets.push((rect, action));
        let on = |yes: bool| f32::from(u8::from(yes));
        let over = self.pointer.is_some_and(|(x, y)| rect.contains(x, y));
        State { hover: on(over), press: on(over && self.pressed == Some(action)), ..State::default() }
    }
}

/// Close, minimise and zoom as three soft dots.
///
/// The signs are always visible, because colour alone would not say which is which.
pub fn lights(
    canvas: &Canvas,
    design: &Design,
    touch: &mut Touch,
    x: f32,
    middle: f32,
    buttons: &[(Action, Icon)],
    enabled: bool,
) -> f32 {
    let theme = &design.theme;
    let tones = [theme.danger, theme.warning, theme.success];
    for (index, ((action, icon), tone)) in buttons.iter().zip(tones).enumerate() {
        let target = Rect::new(x + index as f32 * 24.0, middle - 12.0, 24.0, 24.0);
        let (cx, cy) = (target.x + 12.0, middle);
        if !enabled {
            canvas.circle(cx, cy, 7.5, theme.color.surface_sunken);
            canvas.outline(Rect::new(cx - 7.5, cy - 7.5, 15.0, 15.0), 7.5, 1.0, theme.color.border);
            continue;
        }
        let state = touch.target(target, *action);
        let radius = 7.5 + state.hover - state.press;
        canvas.circle(cx, cy, radius, tone.fill);
        let ring = Rect::new(cx - radius, cy - radius, radius * 2.0, radius * 2.0);
        canvas.outline(ring, radius, 1.0, tone.ink.fade(0.25 + 0.5 * state.hover));
        canvas.icon(*icon, cx, cy, 10.0, tone.ink, tone.ink.fade(0.0), design.icons);
    }
    x + buttons.len() as f32 * 24.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_topmost_target_wins_and_press_needs_the_same_one() {
        let mut touch = Touch { pointer: Some((5.0, 5.0)), ..Default::default() };
        touch.target(Rect::new(0.0, 0.0, 10.0, 10.0), Action::Menu);
        touch.target(Rect::new(4.0, 4.0, 4.0, 4.0), Action::Next);
        assert_eq!(touch.hit().map(|(_, a)| a), Some(Action::Next));
        touch.pressed = Some(Action::Menu);
        assert_eq!(touch.target(Rect::new(0.0, 0.0, 10.0, 10.0), Action::Menu).press, 1.0);
        assert_eq!(touch.target(Rect::new(0.0, 0.0, 10.0, 10.0), Action::Next).press, 0.0);
        touch.pointer = None;
        assert_eq!(touch.hit(), None);
    }
}
