//! Draws the bar, dock and player with sample content into PNG files.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use mochi_design::{Preferences, ThemeId};
use mochi_music::{Lyrics, Style, Track};
use mochi_paint::{Canvas, PngWriter, Rect, Resources};
use windows::Win32::Foundation::HWND;
use windows::core::Result;

use crate::apps::{App, Identity, Pixels};
use crate::bar;
use crate::dock::{self, Dock, Tile};
use crate::media::{Playing, Words};
use crate::player::{self, Player};
use crate::settings::DockShape;
use crate::touch::Touch;

const SCREEN: (f32, f32) = (1536.0, 960.0);
/// Written for this preview.
const SONG: &str = "[00:06.00]Morning light on quiet screens\n[00:10.00]Little clouds in blue and cream\n\
    [00:14.00]Stay a while, the day is new\n[00:18.00]I saved a patch of sky for you\n\
    [00:22.00]Soft and slow we drift along\n[00:26.00]Humming half a sleepy song\n[00:40.00]Stay a while";

fn cover() -> Arc<Pixels> {
    let side = 96u32;
    let data = (0..side * side)
        .flat_map(|i| {
            let (x, y) = ((i % side) as f32 / 96.0, (i / side) as f32 / 96.0);
            let sun = ((x - 0.68).powi(2) + (y - 0.34).powi(2)).sqrt() < 0.17;
            let hill = y > 0.72 - 0.12 * (x * 7.0).sin();
            let [r, g, b] = match (hill, sun) {
                (true, _) => [58.0, 62.0 + 40.0 * x, 128.0],
                (_, true) => [255.0, 226.0, 180.0],
                _ => [240.0 - 60.0 * y, 140.0 + 40.0 * y, 170.0 + 50.0 * x],
            };
            [b as u8, g as u8, r as u8, 255]
        })
        .collect();
    Arc::new(Pixels { width: side, height: side, data })
}

fn song(position: f64, art: bool) -> Playing {
    let track = Track {
        title: "Patch of Sky".into(),
        artist: "The Quiet Clouds".into(),
        album: "Preview".into(),
        duration: 184.0,
    };
    let mut playing = Playing::new(track, true, position);
    playing.art = art.then(cover);
    playing
}

fn sample_dock(shape: DockShape) -> Dock {
    let app = |name: &str, open: usize| Tile::App {
        app: App { name: name.into(), launch: name.into(), identity: Identity::default() },
        windows: (1..=open).map(|n| HWND((n * 16 + name.len()) as *mut _)).collect(),
        picture: None,
        kept: true,
        starting: None,
    };
    let tiles = vec![
        Tile::Start,
        app("Files", 1),
        app("Browser", 2),
        app("Mail", 0),
        app("Notes", 0),
        app("Photos", 1),
        Tile::Music,
        Tile::Bin,
    ];
    let mut dock = Dock::new(shape);
    (dock.tiles, dock.player_open, dock.front) = (tiles, true, Some(HWND((16 + 5) as *mut _)));
    dock
}

pub fn write(folder: &Path) -> Result<()> {
    std::fs::create_dir_all(folder)?;
    let res = Resources::new()?;
    let png = PngWriter::new()?;
    let lyrics = Words::Found(Arc::new(Lyrics::parse(SONG, 184.0)));

    for (theme, shape) in ThemeId::ALL.into_iter().zip(DockShape::ALL) {
        let design = Preferences { theme, ..Default::default() }.resolve(true);
        let file = folder.join(format!("desktop-{}.png", theme.slug()));
        png.write(&res, (SCREEN.0 as u32, SCREEN.1 as u32), 1.0, &file, |target| {
            let canvas = Canvas::begin(target, &res, &design)?;
            canvas.scene(Rect::new(0.0, 0.0, SCREEN.0, SCREEN.1), 0.0, &design.theme.scene);
            let view = bar::View {
                app: "Files",
                title: "Holiday photos",
                has_window: true,
                song: Some("Stay a while, the day is new"),
                battery: Some((82, false)),
                clock: "Sun 20 Dec  10:24",
            };
            bar::draw(&canvas, &design, SCREEN.0, &view, &mut Touch::default());

            let mut dock = sample_dock(shape);
            let width = dock.window_width(SCREEN.0);
            let over = width / 2.0 - 60.0;
            let mut touch = Touch { pointer: Some((over, dock::HEIGHT - 40.0)), ..Default::default() };
            dock.step(&design, &touch, 1000.0);
            let left = (SCREEN.0 - width) / 2.0;
            canvas.posed(0.0, 0.0, 1.0, (left, SCREEN.1 - dock::HEIGHT), || {
                dock.draw(&canvas, &design, width, SCREEN.0, &mut touch);
            });

            let small = shape == DockShape::Islands;
            let (w, _) = player::size(small);
            let playing = song(16.0, theme != ThemeId::CottonCandy);
            let view = player::View {
                playing: Some(&playing),
                words: &lyrics,
                style: Style::Flow,
                small,
                elapsed: 16.0,
            };
            canvas.posed(0.0, 0.0, 1.0, (SCREEN.0 - w - 12.0, bar::HEIGHT + 4.0), || {
                Player::default().draw(&canvas, &res, &design, &view, &mut Touch::default());
            });
            canvas.finish()
        })?;
    }

    let design = Preferences::default().resolve(true);
    // Moments that show each animation in the middle of a move.
    let moments = Style::ALL.map(|style| (style, if style == Style::Flow { 14.2 } else { 15.55 }));
    sheet(
        &res,
        &png,
        &folder.join("lyrics.png"),
        &design,
        false,
        &moments.map(|(style, at)| (song(at, true), lyrics.clone(), style)),
    )?;
    let states =
        [Words::Off, Words::Searching, Words::Missing, Words::Offline, lyrics.clone(), lyrics.clone()];
    let mut states = states.map(|words| (song(16.0, false), words, Style::Glow));
    // The last two: a break between lines, and an intro.
    (states[4].0, states[5].0) = (song(34.0, true), song(3.0, true));
    sheet(&res, &png, &folder.join("states.png"), &design, false, &states)?;
    sheet(
        &res,
        &png,
        &folder.join("small.png"),
        &design,
        true,
        &moments.map(|(style, at)| (song(at, true), lyrics.clone(), style)),
    )
}

fn sheet(
    res: &Resources,
    png: &PngWriter,
    file: &Path,
    design: &mochi_design::prefs::Design,
    small: bool,
    players: &[(Playing, Words, Style)],
) -> Result<()> {
    let (w, h) = player::size(small);
    let size = (w as u32 * 3, h as u32 * 2);
    png.write(res, size, 1.0, file, |target| {
        let canvas = Canvas::begin(target, res, design)?;
        canvas.scene(Rect::new(0.0, 0.0, size.0 as f32, size.1 as f32), 0.0, &design.theme.scene);
        let started = Instant::now();
        for (index, (playing, words, style)) in players.iter().enumerate() {
            let view = player::View { playing: Some(playing), words, style: *style, small, elapsed: 16.0 };
            let shift = ((index % 3) as f32 * w, (index / 3) as f32 * h);
            canvas.posed(0.0, 0.0, 1.0, shift, || {
                Player::default().draw(&canvas, res, design, &view, &mut Touch::default());
            });
        }
        eprintln!("{}: drawn in {:.1?}", file.display(), started.elapsed());
        canvas.finish()
    })
}
