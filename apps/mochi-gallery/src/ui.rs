//! Interactive controls: draws a component and answers "was it used?".
//!
//! Every frame the page is drawn from top to bottom and each control records
//! where it is. Input is matched against those places, and the control reports
//! the click the next time it is drawn. Nothing runs between frames.

use std::collections::HashMap;

use mochi_design::components::{self, BoxStyle, ButtonKind, ButtonSize, State, Tone};
use mochi_design::icons::Icon;
use mochi_design::prefs::Design;
use mochi_design::tokens::{Elevation, Motion, Radius, Text, approach, size, space};

use crate::painter::{Align, Canvas, Rect};

/// A control's name plus its position in a group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Id(pub &'static str, pub usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Button,
    /// One of a group; arrow keys move within the group.
    Choice {
        selected: bool,
    },
    Slider,
}

#[derive(Clone, Copy, Debug)]
struct Hit {
    id: Id,
    rect: Rect,
    kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Next,
    Previous,
    Activate,
    Less,
    More,
}

/// What the controls remember between frames.
#[derive(Default)]
pub struct Memory {
    hits: Vec<Hit>,
    pointer: Option<(f32, f32)>,
    pressed: Option<Id>,
    focus: Option<Id>,
    /// Focus rings show only after keyboard use.
    keyboard: bool,
    clicked: Option<Id>,
    /// Where a slider was let go. A quick release can arrive before the next
    /// frame, so the final position is kept until it has been drawn.
    dropped: Option<(Id, f32)>,
    nudge: i32,
    values: HashMap<(Id, &'static str), f32>,
    /// True while something is still moving and another frame is needed.
    pub animating: bool,
    /// Set by keyboard focus so the page can scroll it into view.
    pub reveal: Option<Rect>,
}

impl Memory {
    fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        self.hits.iter().rev().find(|h| h.rect.contains(x, y)).copied()
    }

    /// The control under the pointer, if any.
    pub fn hovered(&self) -> Option<Id> {
        self.pointer.and_then(|(x, y)| self.hit(x, y)).map(|h| h.id)
    }

    /// Returns true when a redraw is needed.
    pub fn pointer_moved(&mut self, at: Option<(f32, f32)>) -> bool {
        // While a button is held the pointer may leave the window; keep tracking it.
        if at.is_none() && self.pressed.is_some() {
            return false;
        }
        let before = self.hovered();
        self.pointer = at;
        before != self.hovered() || self.dragging()
    }

    fn dragging(&self) -> bool {
        self.pressed.is_some_and(|id| self.hits.iter().any(|h| h.id == id && h.kind == Kind::Slider))
    }

    pub fn pointer_down(&mut self) {
        self.pressed = self.hovered();
        self.focus = self.pressed;
        self.keyboard = false;
    }

    pub fn pointer_up(&mut self) {
        if self.dragging() {
            self.dropped = self.pressed.zip(self.pointer.map(|(x, _)| x));
        } else if self.pressed.is_some() && self.pressed == self.hovered() {
            self.clicked = self.pressed;
        }
        self.pressed = None;
    }

    /// The pointer's x position if it is, or just was, dragging `id`.
    fn drag(&self, id: Id) -> Option<f32> {
        if self.pressed == Some(id) {
            return self.pointer.map(|(x, _)| x);
        }
        self.dropped.filter(|(dropped, _)| *dropped == id).map(|(_, x)| x)
    }

    pub fn cancel_press(&mut self) {
        self.pressed = None;
    }

    pub fn key(&mut self, key: Key) {
        self.keyboard = true;
        let at = self.focus.and_then(|id| self.hits.iter().position(|h| h.id == id));
        match key {
            Key::Next | Key::Previous => {
                let stops: Vec<_> = (self.hits.iter().enumerate())
                    .filter(|(i, h)| h.kind != Kind::Choice { selected: false } || Some(*i) == at)
                    .map(|(i, _)| i)
                    .collect();
                let here = stops.iter().position(|i| Some(*i) == at);
                let count = stops.len();
                let next = match (key, here) {
                    (_, _) if count == 0 => return,
                    (Key::Next, None) => 0,
                    (Key::Next, Some(i)) => (i + 1) % count,
                    (_, None) => count - 1,
                    (_, Some(i)) => (i + count - 1) % count,
                };
                self.focus_on(stops[next]);
            }
            Key::Activate => self.clicked = self.focus,
            Key::Less | Key::More => {
                let Some(hit) = at.map(|i| self.hits[i]) else { return };
                let step = if key == Key::More { 1 } else { -1 };
                match hit.kind {
                    Kind::Slider => self.nudge = step,
                    Kind::Choice { .. } => {
                        let next = hit.id.1.checked_add_signed(step as isize);
                        let found = next.and_then(|n| self.hits.iter().position(|h| h.id == Id(hit.id.0, n)));
                        if let Some(index) = found {
                            self.focus_on(index);
                            self.clicked = self.focus;
                        }
                    }
                    Kind::Button => {}
                }
            }
        }
    }

    fn focus_on(&mut self, index: usize) {
        self.focus = Some(self.hits[index].id);
        self.reveal = Some(self.hits[index].rect);
    }
}

/// Duotone fill made from the icon's own colour, for icons on coloured surfaces.
fn soft(ink: mochi_design::Color) -> mochi_design::Color {
    ink.fade(0.22)
}

pub struct Ui<'a> {
    pub canvas: &'a Canvas<'a>,
    pub design: &'a Design,
    memory: &'a mut Memory,
    elapsed_ms: f32,
    /// Controls outside this area cannot be clicked.
    pub clip: Rect,
}

impl<'a> Ui<'a> {
    pub fn new(
        canvas: &'a Canvas<'a>,
        design: &'a Design,
        memory: &'a mut Memory,
        elapsed_ms: f32,
        clip: Rect,
    ) -> Self {
        memory.hits.clear();
        memory.animating = false;
        Self { canvas, design, memory, elapsed_ms, clip }
    }

    /// Clears one-frame input. Returns true if another frame is needed.
    pub fn end(self) -> bool {
        self.memory.clicked = None;
        self.memory.nudge = 0;
        self.memory.dropped = None;
        self.memory.animating
    }

    /// Asks for another frame, for example after state changed half way down the page.
    pub fn redraw(&mut self) {
        self.memory.animating = true;
    }

    /// A value that glides to `target`. The first time it is seen it starts there.
    pub fn glide(&mut self, id: Id, what: &'static str, target: f32, motion: Motion) -> f32 {
        let duration = self.design.duration(motion);
        let value = self.memory.values.entry((id, what)).or_insert(target);
        *value = approach(*value, target, self.elapsed_ms, duration);
        if *value != target {
            self.memory.animating = true;
        }
        *value
    }

    fn interact(&mut self, id: Id, rect: Rect, kind: Kind) -> (State, bool) {
        self.memory.hits.push(Hit { id, rect: rect.intersect(self.clip), kind });
        let hovered = self.memory.hovered() == Some(id);
        let held = self.memory.pressed == Some(id);
        let state = State {
            hover: self.glide(id, "hover", f32::from(u8::from(hovered || held)), Motion::Quick),
            press: self.glide(
                id,
                "press",
                f32::from(u8::from(held && (hovered || kind == Kind::Slider))),
                Motion::Quick,
            ),
            disabled: false,
        };
        let clicked = self.memory.clicked == Some(id);
        if clicked {
            self.redraw();
        }
        (state, clicked)
    }

    fn focus_ring(&self, id: Id, rect: Rect, radius: f32) {
        if self.memory.keyboard && self.memory.focus == Some(id) {
            let gap = size::FOCUS_GAP + size::FOCUS_RING;
            self.canvas.outline(
                rect.inset(-gap),
                radius + gap,
                size::FOCUS_RING,
                self.design.theme.color.focus,
            );
        }
    }

    pub fn surface(&self, rect: Rect, style: BoxStyle) {
        self.canvas.shadow(rect, style.radius, style.elevation, self.design.theme.color.shadow);
        self.canvas.fill(rect, style.radius, style.fill);
        self.canvas.outline(rect, style.radius, style.border_width, style.border);
    }

    pub fn button_width(&self, label: &str, icon: Option<Icon>, button_size: ButtonSize) -> f32 {
        let text = self.canvas.measure(label, components::button_text(button_size));
        let icon = if icon.is_some() { size::ICON + space::SM } else { 0.0 };
        (text + icon + button_size.padding() * 2.0).ceil()
    }

    /// Draws at `(x, y)`; returns its width and whether it was clicked.
    #[allow(clippy::too_many_arguments)]
    pub fn button(
        &mut self,
        id: Id,
        x: f32,
        y: f32,
        label: &str,
        icon: Option<Icon>,
        kind: ButtonKind,
        button_size: ButtonSize,
        enabled: bool,
    ) -> (f32, bool) {
        let rect = Rect::new(x, y, self.button_width(label, icon, button_size), button_size.height());
        let (state, clicked) = if enabled {
            self.interact(id, rect, Kind::Button)
        } else {
            (State { disabled: true, ..State::default() }, false)
        };
        let style = components::button(self.design, kind, button_size, state);
        self.surface(rect, style);
        let mut text = rect.inset(0.0);
        if let Some(icon) = icon {
            let left = rect.x + button_size.padding();
            self.canvas.icon(
                icon,
                left + size::ICON / 2.0,
                rect.y + rect.h / 2.0,
                size::ICON,
                style.ink,
                soft(style.ink),
                self.design.icons,
            );
            text.x = left + size::ICON + space::SM;
            text.w = rect.right() - button_size.padding() - text.x;
        }
        self.canvas.text(text, label, components::button_text(button_size), style.ink, Align::Center);
        self.focus_ring(id, rect, style.radius);
        (rect.w, clicked)
    }

    /// A switch with its label on the left, filling `width`. Returns true when toggled.
    pub fn toggle(&mut self, id: Id, x: f32, y: f32, width: f32, label: &str, on: &mut bool) -> bool {
        let row = Rect::new(x, y, width, 36.0);
        let (state, clicked) = self.interact(id, row, Kind::Button);
        if clicked {
            *on = !*on;
        }
        let amount = self.glide(id, "on", f32::from(u8::from(*on)), Motion::Gentle);
        let style = components::toggle(self.design, amount, state);
        self.canvas.text(row, label, Text::Body, self.design.theme.color.text, Align::Left);
        let (w, h) = size::TOGGLE;
        let track = Rect::new(row.right() - w, row.y + (row.h - h) / 2.0, w, h);
        self.canvas.fill(track, h / 2.0, style.track);
        self.canvas.outline(track, h / 2.0, style.outline_width, style.outline);
        let knob = h / 2.0 - 5.5 + state.hover * 0.8;
        self.canvas.circle(track.x + h / 2.0 + (w - h) * amount, track.y + h / 2.0, knob, style.knob);
        self.focus_ring(id, track, h / 2.0);
        clicked
    }

    pub fn checkbox(&mut self, id: Id, x: f32, y: f32, label: &str, on: &mut bool) -> bool {
        let side = size::CHECKBOX;
        let row = Rect::new(x, y, side + space::MD + self.canvas.measure(label, Text::Body), 32.0);
        let (state, clicked) = self.interact(id, row, Kind::Button);
        if clicked {
            *on = !*on;
        }
        let amount = self.glide(id, "on", f32::from(u8::from(*on)), Motion::Quick);
        let style = components::checkbox(self.design, amount, state);
        let square = Rect::new(x, y + (row.h - side) / 2.0, side, side);
        let radius = self.design.radius(Radius::Small);
        self.canvas.fill(square, radius, style.track);
        self.canvas.outline(square, radius, style.outline_width, style.outline);
        if amount > 0.0 {
            self.canvas.icon(
                Icon::Check,
                square.x + side / 2.0,
                square.y + side / 2.0,
                12.0 + 6.0 * amount,
                style.knob,
                style.knob,
                self.design.icons,
            );
        }
        let label_at = Rect::new(x + side + space::MD, y, row.w, row.h);
        self.canvas.text(label_at, label, Text::Body, self.design.theme.color.text, Align::Left);
        self.focus_ring(id, square, radius);
        clicked
    }

    /// A labelled slider for `0.0..=max`. `show` formats the value. Returns true when moved.
    #[allow(clippy::too_many_arguments)]
    pub fn slider(
        &mut self,
        id: Id,
        x: f32,
        y: f32,
        width: f32,
        label: &str,
        value: &mut f32,
        max: f32,
        show: impl Fn(f32) -> String,
    ) -> bool {
        let color = &self.design.theme.color;
        let (text, quiet) = (color.text, color.text_secondary);
        let caption = Rect::new(x, y, width, 20.0);
        self.canvas.text(caption, label, Text::Body, text, Align::Left);

        let area = Rect::new(x, y + 22.0, width, 28.0);
        let (state, _) = self.interact(id, area, Kind::Slider);
        let before = *value;
        let half = size::SLIDER_THUMB / 2.0;
        if let Some(pointer) = self.memory.drag(id) {
            *value = ((pointer - x - half) / (width - half * 2.0)).clamp(0.0, 1.0) * max;
        } else if self.memory.focus == Some(id) && self.memory.nudge != 0 {
            *value = (*value + self.memory.nudge as f32 * max / 20.0).clamp(0.0, max);
        }
        let changed = *value != before;
        if changed {
            self.redraw();
        }
        self.canvas.text(caption, &show(*value), Text::Caption, quiet, Align::Right);

        let style = components::slider(self.design, state);
        let middle = area.y + area.h / 2.0;
        let thumb = x + half + (width - half * 2.0) * (*value / max).clamp(0.0, 1.0);
        let track = Rect::new(x, middle - size::SLIDER_TRACK / 2.0, width, size::SLIDER_TRACK);
        self.canvas.fill(track, track.h / 2.0, style.track);
        self.canvas.fill(Rect { w: thumb - x, ..track }, track.h / 2.0, style.filled);
        let r = half * style.thumb_scale;
        self.canvas.circle(thumb, middle, r, style.thumb_outline);
        self.canvas.circle(thumb, middle, r - 2.0, style.thumb);
        self.focus_ring(id, Rect::new(thumb - r, middle - r, r * 2.0, r * 2.0), r);
        changed
    }

    /// One row in a sidebar.
    pub fn nav_item(&mut self, id: Id, rect: Rect, label: &str, icon: Icon, selected: bool) -> bool {
        let (state, clicked) = self.interact(id, rect, Kind::Choice { selected });
        let amount = self.glide(id, "selected", f32::from(u8::from(selected)), Motion::Quick);
        let style = components::choice(self.design, amount, state);
        self.surface(rect, BoxStyle { border_width: 0.0, ..style });
        let tint = self.design.theme.color.accent.fade(0.6).mix(soft(style.ink), amount);
        self.canvas.icon(
            icon,
            rect.x + space::MD + size::ICON / 2.0,
            rect.y + rect.h / 2.0,
            size::ICON,
            style.ink,
            tint,
            self.design.icons,
        );
        let left = space::MD + size::ICON + space::MD;
        let text = Rect::new(rect.x + left, rect.y, rect.w - left, rect.h);
        self.canvas.text(
            text,
            label,
            if selected { Text::Label } else { Text::Body },
            style.ink,
            Align::Left,
        );
        self.focus_ring(id, rect, style.radius);
        clicked
    }

    /// A segmented control. Returns the newly picked index.
    pub fn segments(
        &mut self,
        name: &'static str,
        rect: Rect,
        labels: &[&str],
        selected: usize,
    ) -> Option<usize> {
        let well = self.design.radius(Radius::Medium);
        self.canvas.fill(rect, well, self.design.theme.color.surface_sunken);
        let inner = rect.inset(3.0);
        let width = inner.w / labels.len() as f32;
        let mut picked = None;
        for (index, label) in labels.iter().enumerate() {
            let id = Id(name, index);
            let item = Rect::new(inner.x + width * index as f32, inner.y, width, inner.h);
            let chosen = index == selected;
            let (state, clicked) = self.interact(id, item, Kind::Choice { selected: chosen });
            let amount = self.glide(id, "selected", f32::from(u8::from(chosen)), Motion::Quick);
            let style = components::choice(self.design, amount, state);
            let radius = (well - 3.0).max(0.0);
            self.surface(item, BoxStyle { radius, ..style });
            self.canvas.text(
                item,
                label,
                if chosen { Text::Label } else { Text::Body },
                style.ink,
                Align::Center,
            );
            self.focus_ring(id, item, radius);
            if clicked {
                picked = Some(index);
            }
        }
        picked
    }

    /// A round colour swatch that can be chosen. The check mark, not only the
    /// ring, shows which one is active.
    pub fn swatch(&mut self, id: Id, x: f32, y: f32, color: mochi_design::Color, selected: bool) -> bool {
        let rect = Rect::new(x, y, 32.0, 32.0);
        let (state, clicked) = self.interact(id, rect, Kind::Choice { selected });
        let outline = self.design.theme.color.border_strong;
        self.canvas.circle(x + 16.0, y + 16.0, 16.0 + state.hover, outline);
        self.canvas.circle(x + 16.0, y + 16.0, 14.5 + state.hover, color);
        if selected {
            let ink = self.design.theme.color.text.readable_on(&[color], mochi_design::theme::TEXT_RATIO);
            self.canvas.icon(Icon::Check, x + 16.0, y + 16.0, 18.0, ink, ink, self.design.icons);
        }
        self.focus_ring(id, rect, 16.0);
        clicked
    }

    pub fn badge(&self, x: f32, y: f32, label: &str, tone: Tone) -> f32 {
        let style = components::badge(self.design, tone);
        let rect = Rect::new(x, y, self.canvas.measure(label, Text::Caption) + 20.0, 24.0);
        self.canvas.fill(rect, 12.0, style.fill);
        self.canvas.text(rect, label, Text::Caption, style.ink, Align::Center);
        rect.w
    }

    pub fn meter(&mut self, id: Id, x: f32, y: f32, width: f32, label: &str, load: f32) {
        let color = &self.design.theme.color;
        let caption = Rect::new(x, y, width, 20.0);
        self.canvas.text(caption, label, Text::Body, color.text, Align::Left);
        let status = match components::load_tone(load) {
            Tone::Danger => "Very high, ",
            Tone::Warning => "High, ",
            _ => "",
        };
        let value = format!("{status}{:.0}%", load * 100.0);
        self.canvas.text(caption, &value, Text::Caption, color.text_secondary, Align::Right);
        let shown = self.glide(id, "load", load, Motion::Settle);
        let track = Rect::new(x, y + 26.0, width, 8.0);
        self.canvas.fill(track, 4.0, self.design.theme.color.surface_sunken);
        let fill = Rect { w: (width * shown).max(8.0), ..track };
        self.canvas.fill(fill, 4.0, components::meter_fill(self.design, load));
    }

    /// A dock with clickable tiles, centred on `center_x`.
    pub fn dock(
        &mut self,
        name: &'static str,
        center_x: f32,
        bottom: f32,
        tile: f32,
        items: &[(Icon, &str, Tone)],
        running: &mut [bool],
    ) {
        let gap = space::SM;
        let pad = space::SM + 2.0;
        let width = items.len() as f32 * (tile + gap) - gap + pad * 2.0;
        let panel = Rect::new(center_x - width / 2.0, bottom - tile - pad * 2.0, width, tile + pad * 2.0);
        let style = components::panel(self.design);
        self.surface(panel, style);
        for (index, ((icon, label, tone), running)) in items.iter().zip(running).enumerate() {
            let id = Id(name, index);
            let cell = Rect::new(panel.x + pad + index as f32 * (tile + gap), panel.y + pad, tile, tile);
            let (state, clicked) = self.interact(id, cell, Kind::Button);
            if clicked {
                *running = !*running;
            }
            let (lift, scale) = components::dock_tile(state);
            let side = tile * scale;
            let rect =
                Rect::new(cell.x - (side - tile) / 2.0, cell.y - lift - (side - tile) / 2.0, side, side);
            let colors = components::badge(self.design, *tone);
            let radius = self.design.radius(Radius::Large) * tile / size::DOCK_TILE * 0.8;
            self.canvas.shadow(rect, radius, Elevation::Resting, self.design.theme.color.shadow);
            self.canvas.fill(rect, radius, colors.fill);
            self.canvas.icon(
                *icon,
                rect.x + side / 2.0,
                rect.y + side / 2.0,
                side * 0.5,
                colors.ink,
                soft(colors.ink),
                self.design.icons,
            );
            let dot = self.glide(id, "running", f32::from(u8::from(*running)), Motion::Gentle);
            let dot_rect = Rect::new(cell.x + tile / 2.0 - 4.0 * dot, panel.bottom() - 6.0, 8.0 * dot, 3.0);
            self.canvas.fill(dot_rect, 1.5, style.ink.fade(dot));
            if state.hover > 0.0 {
                let w = self.canvas.measure(label, Text::Caption) + 20.0;
                let tip =
                    Rect::new(cell.x + tile / 2.0 - w / 2.0, panel.y - 36.0 - 4.0 * state.hover, w, 26.0);
                self.canvas.fill(tip, 9.0, self.design.theme.color.surface_raised.fade(state.hover));
                self.canvas.text(
                    tip,
                    label,
                    Text::Caption,
                    self.design.theme.color.text.fade(state.hover),
                    Align::Center,
                );
            }
            self.focus_ring(id, rect, radius);
        }
    }

    /// The top bar. Values are samples; the real bar is fed by the core engine.
    pub fn bar(&self, rect: Rect) {
        let style = components::panel(self.design);
        self.surface(rect, BoxStyle { radius: style.radius.min(rect.h / 2.0), ..style });
        let middle = rect.y + rect.h / 2.0;
        self.canvas.mascot(
            rect.x + space::MD,
            middle - 12.5,
            30.0,
            Default::default(),
            0.0,
            &self.design.theme.mascot,
        );
        // Too narrow for everything: the time matters more than the name.
        if rect.w >= 420.0 {
            self.canvas.text(Rect { x: rect.x + 50.0, ..rect }, "Mochi", Text::Label, style.ink, Align::Left);
        }
        self.canvas.text(rect, "Sun 20 Dec   10:24", Text::Label, style.ink, Align::Center);
        let mut x = rect.right() - space::LG - size::ICON / 2.0;
        for icon in [Icon::Battery, Icon::Wifi, Icon::Moon] {
            self.canvas.icon(
                icon,
                x,
                middle,
                size::ICON,
                style.ink,
                self.design.theme.color.accent.fade(0.7),
                self.design.icons,
            );
            x -= size::ICON + space::MD;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory() -> Memory {
        let hit = |id, y, kind| Hit { id, rect: Rect::new(0.0, y, 10.0, 10.0), kind };
        Memory {
            hits: vec![
                hit(Id("tab", 0), 0.0, Kind::Choice { selected: false }),
                hit(Id("tab", 1), 10.0, Kind::Choice { selected: true }),
                hit(Id("go", 0), 20.0, Kind::Button),
                hit(Id("level", 0), 30.0, Kind::Slider),
            ],
            ..Memory::default()
        }
    }

    #[test]
    fn tab_visits_the_selected_choice_only_and_wraps() {
        let mut m = memory();
        let order: Vec<_> = (0..4)
            .map(|_| {
                m.key(Key::Next);
                m.focus
            })
            .collect();
        let expected = [Id("tab", 1), Id("go", 0), Id("level", 0), Id("tab", 1)].map(Some);
        assert_eq!(order, expected);
        m.key(Key::Previous);
        assert_eq!(m.focus, Some(Id("level", 0)));
    }

    #[test]
    fn arrows_move_inside_a_group_and_stop_at_its_ends() {
        let mut m = memory();
        m.key(Key::Next);
        m.key(Key::Less);
        assert_eq!((m.focus, m.clicked), (Some(Id("tab", 0)), Some(Id("tab", 0))));
        m.clicked = None;
        m.key(Key::Less);
        assert_eq!(m.clicked, None);
    }

    #[test]
    fn click_needs_press_and_release_on_the_same_control() {
        let mut m = memory();
        m.pointer_moved(Some((5.0, 25.0)));
        m.pointer_down();
        m.pointer_moved(Some((5.0, 5.0)));
        m.pointer_up();
        assert_eq!(m.clicked, None);
        m.pointer_moved(Some((5.0, 25.0)));
        m.pointer_down();
        m.pointer_up();
        assert_eq!(m.clicked, Some(Id("go", 0)));
    }

    #[test]
    fn slider_keeps_the_release_position_even_without_a_frame_in_between() {
        let mut m = memory();
        m.pointer_moved(Some((2.0, 35.0)));
        m.pointer_down();
        m.pointer_moved(None);
        m.pointer_moved(Some((90.0, 500.0)));
        m.pointer_up();
        assert_eq!(m.drag(Id("level", 0)), Some(90.0));
        assert_eq!(m.drag(Id("go", 0)), None);
        assert_eq!(m.clicked, None);
    }

    #[test]
    fn moving_within_one_control_does_not_redraw() {
        let mut m = memory();
        assert!(m.pointer_moved(Some((5.0, 25.0))));
        assert!(!m.pointer_moved(Some((6.0, 26.0))));
        assert!(m.pointer_moved(None));
    }
}
