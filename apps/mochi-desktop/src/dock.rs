//! The dock: apps that swell under the pointer, with dots under the open ones.

use std::time::Instant;

use mochi_design::components::{self, Tone};
use mochi_design::icons::Icon;
use mochi_design::prefs::Design;
use mochi_design::tokens::{Elevation, Motion, Radius, Text, approach, size};
use mochi_paint::{Align, Canvas, Picture, Rect};
use windows::Win32::Foundation::HWND;

use crate::apps::App;
use crate::settings::DockShape;
use crate::touch::{Action, Touch};

/// Room for swollen icons and the name above them.
pub const HEIGHT: f32 = 152.0;
const LARGEST: f32 = 1.45;
/// How far the swelling reaches, in tiles.
const REACH: f32 = 2.6;
const GAP: f32 = 8.0;
const PAD: f32 = 10.0;
/// Space below the icons, for the dots.
const FOOT: f32 = 14.0;
const FLOAT: f32 = 10.0;
/// One hop of a starting app, in seconds.
const HOP: f32 = 0.52;

pub enum Tile {
    /// Opens the Windows start menu.
    Start,
    App {
        app: App,
        windows: Vec<HWND>,
        picture: Option<Picture>,
        /// Stays in the dock when closed.
        kept: bool,
        /// Set while the app is starting.
        starting: Option<Instant>,
    },
    Music,
    Bin,
}

impl Tile {
    fn label(&self) -> &str {
        match self {
            Self::Start => "All apps",
            Self::App { app, .. } => &app.name,
            Self::Music => "Music player",
            Self::Bin => "Recycle Bin",
        }
    }

    const fn is_tool(&self) -> bool {
        matches!(self, Self::Music | Self::Bin)
    }
}

#[derive(Default)]
pub struct Dock {
    pub tiles: Vec<Tile>,
    pub front: Option<HWND>,
    pub shape: DockShape,
    pub player_open: bool,
    /// 0 at rest, 1 with the pointer on the dock.
    swell: f32,
    last_x: f32,
}

/// Left edge and width of every tile. `split` is the extra space before `tools`.
fn arrange(
    count: usize,
    tools: usize,
    tile: f32,
    split: f32,
    center: f32,
    pointer: f32,
    swell: f32,
) -> Vec<(f32, f32)> {
    let extra = |index: usize| if tools > 0 && index == tools { split } else { 0.0 };
    let rest_width = count as f32 * (tile + GAP) - GAP + if tools > 0 && tools < count { split } else { 0.0 };
    // Swelling is worked out from where tiles rest. If it used where they are
    // now, tiles would run away from the pointer.
    let mut at = center - rest_width / 2.0;
    let sizes: Vec<f32> = (0..count)
        .map(|index| {
            at += extra(index);
            let distance = ((at + tile / 2.0 - pointer) / (tile + GAP)).abs();
            at += tile + GAP;
            let near = if distance < REACH {
                (distance / REACH * std::f32::consts::FRAC_PI_2).cos().powi(2)
            } else {
                0.0
            };
            tile * (1.0 + (LARGEST - 1.0) * near * swell)
        })
        .collect();
    let width: f32 = sizes.iter().sum::<f32>() + rest_width - count as f32 * tile;
    // Grow away from the pointer on both sides, so the tile under it stays put.
    let along = ((pointer - (center - rest_width / 2.0)) / rest_width).clamp(0.0, 1.0);
    let mut at = center - rest_width / 2.0 - (width - rest_width) * along;
    sizes
        .into_iter()
        .enumerate()
        .map(|(index, size)| {
            at += extra(index);
            let left = at;
            at += size + GAP;
            (left, size)
        })
        .collect()
}

impl Dock {
    pub fn new(shape: DockShape) -> Self {
        Self { shape, ..Self::default() }
    }

    fn tools(&self) -> usize {
        self.tiles.iter().position(Tile::is_tool).unwrap_or(0)
    }

    fn split(&self) -> f32 {
        if self.shape == DockShape::Islands { 30.0 } else { 12.0 }
    }

    /// Tiles shrink when there are too many for the screen.
    fn tile(&self, screen: f32) -> f32 {
        let count = self.tiles.len().max(1) as f32;
        ((screen * 0.9 - self.split()) / count - GAP).clamp(size::MIN_TARGET, size::DOCK_TILE)
    }

    /// The width of the resting panel, without shadow.
    pub fn rest_width(&self, screen: f32) -> f32 {
        self.tiles.len() as f32 * (self.tile(screen) + GAP) - GAP + self.split() + PAD * 2.0
    }

    /// How wide the window has to be so that nothing is cut off while swollen.
    pub fn window_width(&self, screen: f32) -> f32 {
        (self.rest_width(screen) + size::DOCK_TILE * REACH * LARGEST + 48.0).min(screen)
    }

    /// The part of the window that takes clicks while the dock rests.
    pub fn rest_area(&self, screen: f32, window: f32) -> Rect {
        let w = self.rest_width(screen);
        let top = self.floor() - self.tile(screen) - PAD;
        Rect::new((window - w) / 2.0, top, w, HEIGHT - top).inset(-16.0)
    }

    /// Where the icons stand.
    fn floor(&self) -> f32 {
        HEIGHT - FOOT - if self.shape == DockShape::Shelf { 0.0 } else { FLOAT }
    }

    /// Moves the animation on. Returns true while something moves.
    pub fn step(&mut self, design: &Design, touch: &Touch, elapsed: f32) -> bool {
        if let Some((x, _)) = touch.pointer {
            self.last_x = x;
        }
        // Without animation, icons do not change size under the pointer.
        let target = f32::from(u8::from(touch.pointer.is_some() && design.animation > 0.0));
        let before = self.swell;
        self.swell = approach(before, target, elapsed, design.duration(Motion::Gentle));
        let mut hopping = false;
        for tile in &mut self.tiles {
            if let Tile::App { windows, starting, .. } = tile
                && let Some(since) = starting
            {
                let age = since.elapsed().as_secs_f32();
                let landed = age % HOP < 0.03 && age > HOP;
                if design.animation == 0.0 || age > 8.0 || (landed && !windows.is_empty()) {
                    *starting = None;
                } else {
                    hopping = true;
                }
            }
        }
        hopping || self.swell != before
    }

    pub fn draw(&self, canvas: &Canvas, design: &Design, window: f32, screen: f32, touch: &mut Touch) {
        touch.targets.clear();
        let tile = self.tile(screen);
        let (tools, floor) = (self.tools(), self.floor());
        let cells =
            arrange(self.tiles.len(), tools, tile, self.split(), window / 2.0, self.last_x, self.swell);
        let (Some(first), Some(last)) = (cells.first(), cells.last()) else { return };
        let style = components::panel(design);
        let color = &design.theme.color;

        let panel = |from: f32, to: f32| {
            let bottom = if self.shape == DockShape::Shelf { HEIGHT + 60.0 } else { floor + FOOT };
            let top = floor - tile - PAD;
            let rect = Rect::new(from - PAD, top, to - from + PAD * 2.0, bottom - top);
            canvas.shadow(rect, style.radius, Elevation::Raised, color.shadow);
            canvas.fill(rect, style.radius, style.fill);
            canvas.outline(rect, style.radius, style.border_width, style.border);
        };
        let ends = |index: usize| cells[index].0 + cells[index].1;
        match self.shape {
            DockShape::Clear => {}
            DockShape::Islands if tools > 0 => {
                panel(first.0, ends(tools - 1));
                panel(cells[tools].0, ends(cells.len() - 1));
            }
            _ => {
                panel(first.0, last.0 + last.1);
                if tools > 0 {
                    let x = (ends(tools - 1) + cells[tools].0) / 2.0;
                    canvas.fill(
                        Rect::new(x - 0.5, floor - tile + 6.0, 1.0, tile - 12.0),
                        0.5,
                        style.ink.fade(0.18),
                    );
                }
            }
        }

        let mut named = None;
        for (index, (tile_now, (x, side))) in self.tiles.iter().zip(&cells).enumerate() {
            let (x, side) = (*x, *side);
            // The target reaches down to the dots, and to half the gap on each side.
            let target = Rect::new(x - GAP / 2.0, floor - side, side + GAP, side + FOOT);
            let state = touch.target(target, Action::Tile(index));
            if state.hover > 0.0 {
                named = Some((x + side / 2.0, floor - side, tile_now.label()));
            }
            let hop = match tile_now {
                Tile::App { starting: Some(since), .. } => {
                    (since.elapsed().as_secs_f32() / HOP * std::f32::consts::PI).sin().abs() * 20.0
                }
                _ => 0.0,
            };
            let pressed = side * 0.05 * state.press;
            let rect = Rect::new(x, floor - side - hop, side, side).inset(pressed);
            self.draw_tile(canvas, design, tile_now, rect);

            let (open, front) = match tile_now {
                Tile::App { windows, .. } => {
                    (windows.len().min(3), self.front.is_some_and(|f| windows.contains(&f)))
                }
                Tile::Music => (usize::from(self.player_open), false),
                _ => (0, false),
            };
            let dot = if front { 12.0 } else { 4.0 };
            let count = if front { 1 } else { open };
            let all = count as f32 * (dot + 3.0) - 3.0;
            for number in 0..count {
                let spot = Rect::new(
                    x + side / 2.0 - all / 2.0 + number as f32 * (dot + 3.0),
                    floor + FOOT / 2.0 - 2.0,
                    dot,
                    4.0,
                );
                if self.shape == DockShape::Clear {
                    // Straight on the wallpaper, so the dot brings its own background.
                    canvas.fill(spot.inset(-1.5), 4.0, color.surface_raised);
                }
                canvas.fill(spot, 2.0, style.ink);
            }
        }

        if let Some((x, top, name)) = named {
            let w = canvas.measure(name, Text::Caption).ceil().min(240.0) + 24.0;
            let tip = Rect::new((x - w / 2.0).clamp(4.0, (window - w - 4.0).max(4.0)), top - 36.0, w, 26.0);
            canvas.shadow(tip, 9.0, Elevation::Resting, color.shadow);
            canvas.fill(tip, 9.0, color.surface_raised);
            canvas.outline(tip, 9.0, 1.0, color.border);
            canvas.text(tip.inset(1.0), name, Text::Caption, color.text, Align::Center);
        }
    }

    fn draw_tile(&self, canvas: &Canvas, design: &Design, tile: &Tile, rect: Rect) {
        let theme = &design.theme;
        let radius = design.radius(Radius::Large) * 0.78 * rect.w / size::DOCK_TILE;
        let (icon, tone) = match tile {
            Tile::Start => (Icon::Grid, Tone::Info),
            Tile::App { picture: Some(picture), .. } => {
                canvas.shadow(rect, radius, Elevation::Resting, theme.color.shadow);
                canvas.fill(rect, radius, theme.color.surface);
                canvas.outline(rect, radius, 1.0, theme.color.border);
                canvas.picture(picture, rect.inset(rect.w * 0.15), 0.0, 1.0);
                return;
            }
            Tile::App { .. } => (Icon::Cloud, Tone::Neutral),
            Tile::Music => (Icon::Music, Tone::Danger),
            Tile::Bin => (Icon::Trash, Tone::Neutral),
        };
        let colors = components::badge(design, tone);
        canvas.shadow(rect, radius, Elevation::Resting, theme.color.shadow);
        canvas.fill(rect, radius, colors.fill);
        let (cx, cy) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        canvas.icon(icon, cx, cy, rect.w * 0.54, colors.ink, colors.ink.fade(0.2), design.icons);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TILE: f32 = 48.0;

    fn row(pointer: f32, swell: f32) -> Vec<(f32, f32)> {
        arrange(9, 7, TILE, 12.0, 500.0, pointer, swell)
    }

    #[test]
    fn resting_tiles_are_equal_and_centred() {
        let tiles = row(0.0, 0.0);
        assert!(tiles.iter().all(|t| t.1 == TILE));
        let (first, last) = (tiles[0], tiles[8]);
        assert!(((first.0 + last.0 + last.1) / 2.0 - 500.0).abs() < 0.01);
        assert!((tiles[7].0 - tiles[6].0 - (TILE + GAP + 12.0)).abs() < 0.01, "tools stand apart");
    }

    #[test]
    fn the_tile_under_the_pointer_stays_under_it_and_is_largest() {
        for (index, resting) in row(0.0, 0.0).into_iter().enumerate() {
            let pointer = resting.0 + TILE / 2.0;
            let tiles = row(pointer, 1.0);
            let (left, side) = tiles[index];
            assert!(left <= pointer && pointer <= left + side, "tile {index} moved away");
            assert!(tiles.iter().all(|t| t.1 <= side + 0.01), "tile {index} is not the largest");
        }
    }

    #[test]
    fn tiles_never_overlap_or_jump() {
        let mut before = row(200.0, 1.0);
        for step in 1..=600 {
            let tiles = row(200.0 + step as f32, 1.0);
            assert!(tiles.windows(2).all(|t| t[1].0 >= t[0].0 + t[0].1 + GAP - 0.01));
            assert!(tiles.iter().zip(&before).all(|(a, b)| (a.0 - b.0).abs() < 2.0));
            before = tiles;
        }
    }
}
