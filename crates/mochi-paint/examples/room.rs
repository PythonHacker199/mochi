//! Draws a few solid things into a PNG file, to look at light and materials.
//!
//! cargo run -p mochi-paint --example room -- room.png

use mochi_design::{Color, Preferences};
use mochi_paint::solid::{Material, Room, Solid, Studio, Thing};
use mochi_paint::{Align, Canvas, Lettering, PngWriter, Rect, Resources};

fn main() -> windows::core::Result<()> {
    let file = std::env::args().nth(1).unwrap_or_else(|| "room.png".into());
    let (res, png) = (Resources::new()?, PngWriter::new()?);
    let design = Preferences::default().resolve(true);
    let (w, h) = (700.0, 420.0);
    png.write(&res, (w as u32 * 2, h as u32 * 3), 1.0, std::path::Path::new(&file), |target| {
        let canvas = Canvas::begin(target, &res, &design)?;
        canvas.clear(Color::rgb(226, 223, 216));
        canvas.fill(Rect::new(w, 0.0, w, h * 3.0), 0.0, Color::rgb(16, 17, 20));
        let mut room = Room::new(&canvas)?;
        let how =
            Lettering { font: "Segoe UI Black", size: 100.0, weight: 900, narrow: false, spacing: -4.0 };
        let block = res.wrapped("cream", 2000.0, Align::Left, &how, 0.9)?;
        let text = room.mesh(&res.solid(&block, 34.0, 1.6)?)?;
        let how = Lettering { font: "Sitka Banner", weight: 600, ..how };
        let serif =
            room.mesh(&res.solid(&res.wrapped("Aa&", 2000.0, Align::Left, &how, 0.9)?, 20.0, 1.0)?)?;
        let disc = [(0.0, 0.012), (0.05, 0.012), (0.98, 0.012), (1.0, 0.0), (0.98, -0.012), (0.0, -0.012)];
        let record = room.mesh(&Solid::turned(&disc, 96, true))?;
        let ring = room.mesh(&Solid::ring(0.9, 0.22, 40))?;
        let ball = room.mesh(&Solid::ball(0.5, 40))?;
        let metals = [
            Material::new(Color::rgb(236, 232, 224), 0.0, 0.42),
            Material::new(Color::rgb(214, 216, 222), 1.0, 0.22),
            Material::new(Color::rgb(196, 60, 44), 0.0, 0.3),
            Material::new(Color::rgb(222, 178, 110), 1.0, 0.3),
        ];
        for (index, material) in metals.into_iter().enumerate() {
            let rect = Rect::new((index % 2) as f32 * w, (index / 2) as f32 * h, w, h);
            let mesh = if index == 3 { &serif } else { &text };
            let size = 4.2 / (mesh.high[0] - mesh.low[0]);
            let studio = Studio {
                around: 0.42,
                above: 0.18,
                floor: mesh.low[1] * size,
                shadow: 0.5,
                ..Studio::default()
            };
            let thing = Thing { mesh, at: [0.0; 3], turn: [0.0; 3], size: [size; 3], material, skin: None };
            room.draw(&canvas, index as u32, rect, &studio, &[thing], 2e6, 4)?;
        }
        for (index, dark) in [false, true].into_iter().enumerate() {
            let rect = Rect::new(index as f32 * w, h * 2.0, w, h);
            let studio = Studio {
                above: 0.5,
                around: 0.3,
                floor: -0.5,
                shadow: 0.5,
                mirror: dark,
                ..Studio::default()
            };
            let vinyl = Material { grooves: 260.0, ..Material::new(Color::rgb(14, 14, 16), 0.0, 0.32) };
            let thing =
                |mesh, at, turn, material| Thing { mesh, at, turn, size: [1.0; 3], material, skin: None };
            let all = [
                thing(&record, [-1.1, 0.35, 0.0], [1.15, 0.0, 0.2], vinyl),
                thing(&ring, [1.3, 0.3, 0.2], [1.2, 0.4, 0.0], metals[1]),
                thing(&ball, [0.55, 0.0, 1.0], [0.0; 3], metals[0]),
            ];
            room.draw(&canvas, 9 + index as u32, rect, &studio, &all, 2e6, 4)?;
        }
        canvas.finish()
    })
}
