//! See-through windows drawn by the graphics card.
//!
//! One device serves every window. Each window has a swap chain that the desktop
//! compositor blends with what is behind it, so nothing is copied through the
//! processor and a window that does not change costs nothing.

use mochi_design::prefs::Design;
use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Interface, Result};

use crate::{Canvas, Resources};

const PIXELS: D2D1_PIXEL_FORMAT =
    D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };

pub struct Gpu {
    pub(crate) d3d: ID3D11Device,
    device: IDXGIDevice,
    context: ID2D1DeviceContext,
    composer: IDCompositionDevice,
}

impl Gpu {
    pub fn new(res: &Resources) -> Result<Self> {
        Self::with(res, D3D11_CREATE_DEVICE_FLAG(0))
    }

    /// One that can also play films. It needs a few megabytes more.
    pub fn for_video(res: &Resources) -> Result<Self> {
        Self::with(res, D3D11_CREATE_DEVICE_VIDEO_SUPPORT)
    }

    fn with(res: &Resources, wanted: D3D11_CREATE_DEVICE_FLAG) -> Result<Self> {
        // SAFETY: plain device creation; out pointers are to locals.
        unsafe {
            let create = |kind, extra| {
                let mut device: Option<ID3D11Device> = None;
                D3D11CreateDevice(
                    None::<&IDXGIAdapter>,
                    kind,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT | extra,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    None,
                )?;
                device.ok_or_else(windows::core::Error::empty)
            };
            // So little is drawn that the driver needs no threads and buffers for it.
            let calm = D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS;
            // WARP draws on the processor; slow, but it works without a graphics driver.
            let none = D3D11_CREATE_DEVICE_FLAG(0);
            let d3d = create(D3D_DRIVER_TYPE_HARDWARE, wanted | calm)
                .or_else(|_| create(D3D_DRIVER_TYPE_HARDWARE, none))
                .or_else(|_| create(D3D_DRIVER_TYPE_WARP, none))?;
            let device: IDXGIDevice = d3d.cast()?;
            let context = res
                .d2d
                .cast::<ID2D1Factory1>()?
                .CreateDevice(&device)?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let composer = DCompositionCreateDevice(&device)?;
            Ok(Self { d3d, device, context, composer })
        }
    }

    /// Gives back what was only kept to draw the next frame faster. Everything that
    /// was made from this device stays.
    pub fn trim(&self) {
        // SAFETY: no drawing is in progress, because that borrows `self` too.
        unsafe {
            if let Ok(device) = self.context.GetDevice() {
                device.ClearResources(0);
            }
            if let Ok(device) = self.device.cast::<IDXGIDevice3>() {
                device.Trim();
            }
        }
    }

    /// For making bitmaps. They can be drawn on every surface of this device.
    pub fn target(&self) -> Result<ID2D1RenderTarget> {
        self.context.cast()
    }
}

pub struct Surface {
    swap: IDXGISwapChain1,
    visual: IDCompositionVisual,
    /// Keeps the window connected to the visual.
    _target: IDCompositionTarget,
    size: (u32, u32),
}

impl Surface {
    /// `size` is in pixels.
    pub fn new(gpu: &Gpu, hwnd: HWND, size: (u32, u32)) -> Result<Self> {
        let size = (size.0.max(1), size.1.max(1));
        // SAFETY: `hwnd` is a live window of this process; the rest is created here.
        unsafe {
            let factory: IDXGIFactory2 = gpu.device.GetAdapter()?.GetParent()?;
            let swap = factory.CreateSwapChainForComposition(
                &gpu.device,
                &DXGI_SWAP_CHAIN_DESC1 {
                    Width: size.0,
                    Height: size.1,
                    Format: PIXELS.format,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    Scaling: DXGI_SCALING_STRETCH,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                    AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                    ..Default::default()
                },
                None::<&IDXGIOutput>,
            )?;
            let target = gpu.composer.CreateTargetForHwnd(hwnd, true)?;
            let visual = gpu.composer.CreateVisual()?;
            visual.SetContent(&swap)?;
            target.SetRoot(&visual)?;
            gpu.composer.Commit()?;
            Ok(Self { swap, visual, _target: target, size })
        }
    }

    pub fn resize(&mut self, size: (u32, u32)) -> Result<()> {
        let size = (size.0.max(1), size.1.max(1));
        if size != self.size {
            // SAFETY: `draw` releases every reference to the buffers before returning.
            unsafe {
                self.swap.ResizeBuffers(0, size.0, size.1, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?
            };
            self.size = size;
        }
        Ok(())
    }

    /// Lets `fill` write the next frame itself, for video. Nothing is shown if
    /// it returns false.
    pub(crate) fn raw(&self, fill: impl FnOnce(&ID3D11Texture2D, (u32, u32)) -> Result<bool>) -> Result<()> {
        // SAFETY: the buffer is released again before `Present`.
        unsafe {
            let filled = fill(&self.swap.GetBuffer(0)?, self.size)?;
            if filled { self.swap.Present(0, DXGI_PRESENT(0)).ok() } else { Ok(()) }
        }
    }

    /// Moves the picture inside the window without drawing it again. Pixels.
    pub fn shift(&self, gpu: &Gpu, y: f32) -> Result<()> {
        // SAFETY: the visual belongs to this composer.
        unsafe {
            self.visual.SetOffsetY2(y)?;
            gpu.composer.Commit()
        }
    }

    /// Draws and shows one frame. An error for which [`is_lost`] is true means
    /// the [`Gpu`] and everything made from it has to be created again.
    pub fn draw(
        &self,
        gpu: &Gpu,
        res: &Resources,
        design: &Design,
        dpi: f32,
        draw: impl FnOnce(&Canvas),
    ) -> Result<()> {
        // SAFETY: the buffer is released again before `Present`.
        unsafe {
            let buffer: IDXGISurface = self.swap.GetBuffer(0)?;
            let bitmap = gpu.context.CreateBitmapFromDxgiSurface(
                &buffer,
                Some(&D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: PIXELS,
                    dpiX: dpi,
                    dpiY: dpi,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                    ..Default::default()
                }),
            )?;
            gpu.context.SetTarget(&bitmap);
            gpu.context.SetDpi(dpi, dpi);
            let target = gpu.target()?;
            let canvas = Canvas::begin(&target, res, design)?;
            canvas.clear(mochi_design::Color { r: 0, g: 0, b: 0, a: 0 });
            draw(&canvas);
            let drawn = canvas.finish();
            gpu.context.SetTarget(None::<&ID2D1Image>);
            drawn?;
            self.swap.Present(0, DXGI_PRESENT(0)).ok()
        }
    }
}

/// The graphics device went away: driver update, sleep, or a crash in the driver.
pub fn is_lost(error: &windows::core::Error) -> bool {
    [D2DERR_RECREATE_TARGET, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET].contains(&error.code())
}
