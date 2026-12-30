//! Pictures from and to files. Writing is used to review designs and for `docs/`.

use std::path::Path;

use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{HSTRING, Result, w};

use crate::Resources;

/// Width, height, and rows of premultiplied BGRA.
pub type Raw = (u32, u32, Vec<u8>);

/// Reads a picture file, made smaller so that its longest side is at most `longest`.
pub fn read_picture(file: &Path, longest: u32) -> Result<Raw> {
    let wic = PngWriter::new()?.wic;
    // SAFETY: the name outlives the call.
    let decoder = unsafe {
        wic.CreateDecoderFromFilename(
            &HSTRING::from(file),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?
    };
    decode(&wic, &decoder, longest)
}

/// The same for a picture that is in memory already, as it would be in a file.
pub fn read_bytes(bytes: &[u8], longest: u32) -> Result<Raw> {
    let wic = PngWriter::new()?.wic;
    // SAFETY: the stream reads from `bytes`, which outlive it and the decoder.
    unsafe {
        let stream = wic.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let decoder =
            wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        decode(&wic, &decoder, longest)
    }
}

/// A PNG file in memory, of rows of BGRA without transparency.
pub fn to_png(width: u32, height: u32, pixels: &[u8]) -> Result<Vec<u8>> {
    let wic = PngWriter::new()?.wic;
    // SAFETY: every object is created here; the pixels are checked against the size by
    // `CreateBitmapFromMemory`, which copies them.
    unsafe {
        let whole =
            wic.CreateBitmapFromMemory(width, height, &GUID_WICPixelFormat32bppBGR, width * 4, pixels)?;
        let stream = SHCreateMemStream(None).ok_or_else(windows::core::Error::empty)?;
        let encoder = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(windows::core::Error::empty)?;
        frame.Initialize(None)?;
        frame.SetSize(width, height)?;
        frame.SetPixelFormat(&mut GUID_WICPixelFormat24bppBGR.clone())?;
        frame.WriteSource(&whole, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()?;
        let mut size = 0;
        stream.Seek(0, STREAM_SEEK_END, Some(&mut size))?;
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut bytes = vec![0; size as usize];
        let mut read = 0;
        stream.Read(bytes.as_mut_ptr().cast(), bytes.len() as u32, Some(&mut read)).ok()?;
        bytes.truncate(read as usize);
        Ok(bytes)
    }
}

fn decode(wic: &IWICImagingFactory, decoder: &IWICBitmapDecoder, longest: u32) -> Result<Raw> {
    // SAFETY: every object is created here; the buffer has the size that is given.
    unsafe {
        let frame = decoder.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let scale = (f64::from(longest) / f64::from(w.max(h).max(1))).min(1.0);
        let fit = |v: u32| ((f64::from(v) * scale).round() as u32).max(1);
        let small = wic.CreateBitmapScaler()?;
        small.Initialize(&frame, fit(w), fit(h), WICBitmapInterpolationModeFant)?;
        let plain = wic.CreateFormatConverter()?;
        plain.Initialize(
            &small,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        // Phones store how the camera was held instead of turning the picture.
        let held = frame
            .GetMetadataQueryReader()
            .and_then(|facts| {
                let mut value = PROPVARIANT::default();
                facts.GetMetadataByName(w!("/app1/ifd/{ushort=274}"), &mut value)?;
                u16::try_from(&value)
            })
            .unwrap_or(1);
        let turn = match held {
            3 => WICBitmapTransformRotate180,
            6 => WICBitmapTransformRotate90,
            8 => WICBitmapTransformRotate270,
            _ => WICBitmapTransformRotate0,
        };
        // Turning needs the whole picture, so keep it in memory.
        let whole = wic.CreateBitmapFromSource(&plain, WICBitmapCacheOnLoad)?;
        let upright = wic.CreateBitmapFlipRotator()?;
        upright.Initialize(&whole, turn)?;
        upright.GetSize(&mut w, &mut h)?;
        let mut pixels = vec![0; w as usize * h as usize * 4];
        upright.CopyPixels(std::ptr::null(), w * 4, &mut pixels)?;
        Ok((w, h, pixels))
    }
}

pub struct PngWriter {
    wic: IWICImagingFactory,
}

impl PngWriter {
    pub fn new() -> Result<Self> {
        // SAFETY: initialising COM twice on a thread is allowed, and a thread that
        // already uses another model can still create WIC objects.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            Ok(Self { wic: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? })
        }
    }

    /// Draws without a graphics card and gives back the pixels.
    pub fn pixels(
        &self,
        res: &Resources,
        size: (u32, u32),
        draw: impl FnOnce(&ID2D1RenderTarget) -> Result<()>,
    ) -> Result<Raw> {
        let (w, h) = size;
        // SAFETY: every object is created here; the buffer has the size that is given.
        unsafe {
            let bitmap = self.wic.CreateBitmap(w, h, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
            draw(&self.target(res, &bitmap, 1.0)?)?;
            let mut pixels = vec![0; w as usize * h as usize * 4];
            bitmap.CopyPixels(std::ptr::null(), w * 4, &mut pixels)?;
            Ok((w, h, pixels))
        }
    }

    fn target(&self, res: &Resources, bitmap: &IWICBitmap, scale: f32) -> Result<ID2D1RenderTarget> {
        let properties = D2D1_RENDER_TARGET_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0 * scale,
            dpiY: 96.0 * scale,
            ..Default::default()
        };
        // SAFETY: the bitmap is live, and the target keeps its own reference to it.
        unsafe { res.d2d.CreateWicBitmapRenderTarget(bitmap, &properties) }
    }

    /// `size` is in DIPs; the file has `size * scale` pixels.
    pub fn write(
        &self,
        res: &Resources,
        size: (u32, u32),
        scale: f32,
        file: &Path,
        draw: impl FnOnce(&ID2D1RenderTarget) -> Result<()>,
    ) -> Result<()> {
        let (w, h) = ((size.0 as f32 * scale) as u32, (size.1 as f32 * scale) as u32);
        // SAFETY: every object is created here and outlives its uses.
        unsafe {
            let bitmap = self.wic.CreateBitmap(w, h, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
            draw(&self.target(res, &bitmap, scale)?)?;

            let stream = self.wic.CreateStream()?;
            stream.InitializeFromFilename(&HSTRING::from(file), GENERIC_WRITE.0)?;
            let encoder = self.wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
            encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let mut frame = None;
            encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
            let frame = frame.ok_or_else(windows::core::Error::empty)?;
            frame.Initialize(None)?;
            frame.SetSize(w, h)?;
            frame.SetPixelFormat(&mut GUID_WICPixelFormat32bppBGRA.clone())?;
            frame.WriteSource(&bitmap, std::ptr::null())?;
            frame.Commit()?;
            encoder.Commit()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_survives_being_a_png_in_memory() {
        let pixels: Vec<u8> = (0..6 * 4).flat_map(|i| [i as u8 * 9, 200, 255 - i as u8, 255]).collect();
        let png = to_png(6, 4, &pixels).expect("a file");
        assert_eq!(&png[1..4], b"PNG");
        assert_eq!(read_bytes(&png, 99).expect("a picture"), (6, 4, pixels));
        assert_eq!(read_bytes(&png, 3).map(|(w, h, _)| (w, h)).ok(), Some((3, 2)));
        assert!(read_bytes(b"not a picture", 9).is_err());
    }
}
