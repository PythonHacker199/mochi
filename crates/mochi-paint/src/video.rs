//! Plays a film silently in a loop on a [`Surface`].
//!
//! Windows does the work: the graphics card decodes, and each picture goes
//! straight into the window without passing through the processor.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D11::ID3D11Multithread;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::{BSTR, Interface, Result, implement};

use crate::{Gpu, Surface};

#[implement(IMFMediaEngineNotify)]
struct Listener(Arc<AtomicBool>);

impl IMFMediaEngineNotify_Impl for Listener_Impl {
    fn EventNotify(&self, event: u32, _: usize, _: u32) -> Result<()> {
        if event == MF_MEDIA_ENGINE_EVENT_ERROR.0 as u32 {
            self.0.store(true, Ordering::Relaxed);
        }
        Ok(())
    }
}

pub struct Video {
    engine: IMFMediaEngine,
    failed: Arc<AtomicBool>,
    last: i64,
}

impl Video {
    /// COM must be ready on this thread.
    pub fn open(gpu: &Gpu, file: &Path) -> Result<Self> {
        let failed = Arc::<AtomicBool>::default();
        // SAFETY: every object is created here; the engine keeps what it needs.
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
            // The engine uses the device from its own threads.
            let _ = gpu.d3d.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
            let (mut token, mut manager) = (0, None);
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager = manager.ok_or_else(windows::core::Error::empty)?;
            manager.ResetDevice(&gpu.d3d, token)?;
            let mut wishes = None;
            MFCreateAttributes(&mut wishes, 3)?;
            let wishes = wishes.ok_or_else(windows::core::Error::empty)?;
            let listener: IMFMediaEngineNotify = Listener(failed.clone()).into();
            wishes.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &listener)?;
            wishes.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &manager)?;
            wishes.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32)?;
            let factory: IMFMediaEngineClassFactory =
                CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
            let engine = factory.CreateInstance(0, &wishes)?;
            engine.SetMuted(true)?;
            engine.SetLoop(true)?;
            engine.SetAutoPlay(true)?;
            engine.SetSource(&BSTR::from(file.to_string_lossy().as_ref()))?;
            Ok(Self { engine, failed, last: -1 })
        }
    }

    /// Windows cannot play this file.
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }

    pub fn play(&self, on: bool) {
        // SAFETY: the engine is live. A film that is still loading starts by itself.
        let _ = unsafe { if on { self.engine.Play() } else { self.engine.Pause() } };
    }

    /// Shows the next picture if there is one. `place` gets the size of the film and of a
    /// surface, and says where the film goes there, as x, y, width and height.
    pub fn draw(
        &mut self,
        surfaces: &[&Surface],
        place: impl Fn((f32, f32), (f32, f32)) -> (f32, f32, f32, f32),
    ) -> Result<()> {
        // SAFETY: the texture is live during the call; pointers are to locals.
        unsafe {
            let time = self.engine.OnVideoStreamTick().unwrap_or(self.last);
            let (mut w, mut h) = (0, 0);
            // Without a new picture, some versions of Windows say zero.
            let old = time == self.last || (time == 0 && self.last > 0);
            if old || self.engine.GetNativeVideoSize(Some(&mut w), Some(&mut h)).is_err() {
                return Ok(());
            }
            self.last = time;
            for surface in surfaces {
                surface.raw(|texture, (width, height)| {
                    let (width, height) = (width as f32, height as f32);
                    let (x, y, across, down) = place((w as f32, h as f32), (width, height));
                    let (across, down) = (across.max(1.0), down.max(1.0));
                    // What would lie outside of the window is not taken from the film.
                    let (left, top) = (x.max(0.0), y.max(0.0));
                    let (right, bottom) = ((x + across).min(width), (y + down).min(height));
                    let part = MFVideoNormalizedRect {
                        left: (left - x) / across,
                        top: (top - y) / down,
                        right: (right - x) / across,
                        bottom: (bottom - y) / down,
                    };
                    let all = RECT {
                        left: left.round() as i32,
                        top: top.round() as i32,
                        right: right.round() as i32,
                        bottom: bottom.round() as i32,
                    };
                    let edge = MFARGB { rgbBlue: 0, rgbGreen: 0, rgbRed: 0, rgbAlpha: 255 };
                    self.engine.TransferVideoFrame(texture, Some(&part), &all, Some(&edge))?;
                    Ok(true)
                })?;
            }
            Ok(())
        }
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        // SAFETY: the last use of the engine; the calls are paired with `open`.
        unsafe {
            let _ = self.engine.Shutdown();
            let _ = MFShutdown();
        }
    }
}
