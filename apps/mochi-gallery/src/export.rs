//! Renders pages to PNG without opening a window, and writes the mascot SVGs.
//! Used to review the design and to refresh the images in `docs/`.

use std::path::Path;

use mochi_design::mascot::{self, Expression};
use mochi_design::{Preferences, ThemeId};
use windows::Win32::Foundation::GENERIC_WRITE;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::core::{HSTRING, Result};

use crate::pages::{App, Page};
use crate::painter::{Canvas, Resources};

const WIDTH: u32 = 1180;

/// One PNG per page and theme, tall enough to show the whole page.
pub fn pages(folder: &Path) -> Result<()> {
    std::fs::create_dir_all(folder)?;
    // SAFETY: this thread makes no other COM calls before this.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
    let res = Resources::new()?;
    // SAFETY: COM is initialised.
    let wic: IWICImagingFactory =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };
    for theme in ThemeId::ALL {
        for page in Page::ALL {
            let mut app = App::new(Preferences { theme, ..Default::default() }, true);
            app.page = page;
            let name = format!("{}-{page:?}.png", theme.slug()).to_lowercase();
            let height = if matches!(page, Page::Welcome | Page::Personalise) { 760 } else { 1000 };
            render(&res, &wic, &mut app, height, &folder.join(name))?;
        }
    }
    Ok(())
}

fn render(res: &Resources, wic: &IWICImagingFactory, app: &mut App, height: u32, file: &Path) -> Result<()> {
    // SAFETY: every object is created here and outlives its uses.
    unsafe {
        let bitmap = wic.CreateBitmap(WIDTH, height, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
        let target = res.d2d.CreateWicBitmapRenderTarget(
            &bitmap,
            &D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            },
        )?;
        let canvas = Canvas::begin(&target, res, app.design())?;
        app.draw(&canvas, WIDTH as f32, height as f32, 16.0);
        canvas.finish()?;

        let stream = wic.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(file), GENERIC_WRITE.0)?;
        let encoder = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(windows::core::Error::empty)?;
        frame.Initialize(None)?;
        frame.SetSize(WIDTH, height)?;
        frame.SetPixelFormat(&mut GUID_WICPixelFormat32bppBGRA.clone())?;
        frame.WriteSource(&bitmap, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()
    }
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
