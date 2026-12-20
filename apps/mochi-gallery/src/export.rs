//! Renders pages to PNG without opening a window, and writes the mascot SVGs.
//! Used to review the design and to refresh the images in `docs/`.

use std::path::Path;

use mochi_design::mascot::{self, Expression};
use mochi_design::{Preferences, ThemeId};
use mochi_paint::{Canvas, PngWriter, Resources};
use windows::core::Result;

use crate::pages::{App, Page};

const WIDTH: u32 = 1180;

/// One PNG per page and theme, tall enough to show the whole page.
pub fn pages(folder: &Path) -> Result<()> {
    std::fs::create_dir_all(folder)?;
    let res = Resources::new()?;
    let png = PngWriter::new()?;
    for theme in ThemeId::ALL {
        for page in Page::ALL {
            let mut app = App::new(Preferences { theme, ..Default::default() }, true);
            app.page = page;
            let name = format!("{}-{page:?}.png", theme.slug()).to_lowercase();
            let height = if matches!(page, Page::Welcome | Page::Personalise) { 760 } else { 1000 };
            png.write(&res, (WIDTH, height), 1.0, &folder.join(name), |target| {
                let canvas = Canvas::begin(target, &res, app.design())?;
                app.draw(&canvas, WIDTH as f32, height as f32, 16.0);
                canvas.finish()
            })?;
        }
    }
    Ok(())
}

pub fn mascots(folder: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    for theme in ThemeId::ALL {
        let palette = theme.load().mascot;
        for expression in Expression::ALL {
            let name = format!("mochi-{}-{}.svg", expression.name().to_lowercase(), theme.slug());
            std::fs::write(folder.join(name), mascot::to_svg(expression, &palette))?;
        }
    }
    Ok(())
}
