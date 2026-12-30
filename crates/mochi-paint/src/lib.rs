//! Draws MOCHI Design primitives with Direct2D. All coordinates are DIPs.

mod outline;
mod png;
pub mod solid;
mod surface;
mod video;

pub use png::{PngWriter, read_bytes, read_picture, to_png};
pub use surface::{Gpu, Surface, is_lost};
pub use video::Video;

use std::cell::RefCell;
use std::collections::HashMap;

use mochi_design::Color;
use mochi_design::icons::{self, Icon};
use mochi_design::mascot::{self, Expression};
use mochi_design::prefs::{DEFAULT_FONT, Design, IconStyle};
use mochi_design::shape::{Path, Point, Segment, Shape};
use mochi_design::theme::{MascotPalette, Scene};
use mochi_design::tokens::{Elevation, Sign, Text, Weight, size};
use mochi_design::wordmark;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::{HSTRING, Interface, Result};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn inset(self, by: f32) -> Self {
        Self::new(self.x + by, self.y + by, (self.w - by * 2.0).max(0.0), (self.h - by * 2.0).max(0.0))
    }

    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub fn intersect(self, other: Self) -> Self {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let (r, b) = (self.right().min(other.right()), self.bottom().min(other.bottom()));
        Self::new(x, y, (r - x).max(0.0), (b - y).max(0.0))
    }

    fn d2d(self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.right(), bottom: self.bottom() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Align {
    Left,
    Center,
    Right,
}

fn color_f(color: Color) -> D2D1_COLOR_F {
    let f = |v: u8| f32::from(v) / 255.0;
    D2D1_COLOR_F { r: f(color.r), g: f(color.g), b: f(color.b), a: f(color.a) }
}

fn vec2(p: mochi_design::shape::Point) -> Vector2 {
    Vector2 { x: p.0, y: p.1 }
}

/// A picture on the graphics card.
#[derive(Clone)]
pub struct Picture(ID2D1Bitmap);

impl Picture {
    /// `pixels` are rows of premultiplied BGRA without padding.
    pub fn new(target: &ID2D1RenderTarget, width: u32, height: u32, pixels: &[u8]) -> Result<Self> {
        assert_eq!(pixels.len(), width as usize * height as usize * 4, "pixel data has the wrong length");
        let properties = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        let size = D2D_SIZE_U { width, height };
        // SAFETY: the length of `pixels` was checked against the size above.
        unsafe { target.CreateBitmap(size, Some(pixels.as_ptr().cast()), width * 4, &properties) }.map(Self)
    }

    fn size(&self) -> (f32, f32) {
        // SAFETY: the bitmap is live.
        let size = unsafe { self.0.GetSize() };
        (size.width.max(1.0), size.height.max(1.0))
    }
}

/// Laid-out text that can be drawn many times. Keep it while the text is the same.
#[derive(Clone)]
pub struct Block {
    layout: IDWriteTextLayout,
    pub width: f32,
    pub height: f32,
}

impl Block {
    /// Where part of the text sits, as a UTF-16 position and length.
    /// The part must not wrap; a wrapped part gives its first piece.
    pub fn part(&self, start: u32, length: u32) -> Result<Rect> {
        let mut hits = vec![DWRITE_HIT_TEST_METRICS::default(); 4];
        let (mut result, count) = self.hits(start, length, &mut hits);
        // In a very narrow place even one word has many pieces.
        if count > hits.len() {
            hits.resize(count, DWRITE_HIT_TEST_METRICS::default());
            result = self.hits(start, length, &mut hits).0;
        }
        result?;
        let hit = hits[0];
        Ok(Rect::new(hit.left, hit.top, hit.width, hit.height))
    }

    /// Fills in the pieces, and tells how many there are.
    fn hits(&self, start: u32, length: u32, hits: &mut [DWRITE_HIT_TEST_METRICS]) -> (Result<()>, usize) {
        let mut count = 0;
        // SAFETY: `hits` and `count` are valid out pointers.
        let done = unsafe { self.layout.HitTestTextRange(start, length, 0.0, 0.0, Some(hits), &mut count) };
        (done, count as usize)
    }
}

/// How large text is written, for clocks and other signs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lettering<'a> {
    pub font: &'a str,
    pub size: f32,
    /// From 100, thin, to 900, black.
    pub weight: i32,
    /// Asks for the narrow cut of the font, if it has one.
    pub narrow: bool,
    /// Extra room between letters, in DIPs.
    pub spacing: f32,
}

/// Factories and text formats. They survive a lost graphics device.
pub struct Resources {
    pub d2d: ID2D1Factory,
    dwrite: IDWriteFactory,
    round: ID2D1StrokeStyle,
    formats: RefCell<HashMap<(Text, String), IDWriteTextFormat>>,
}

impl Resources {
    pub fn new() -> Result<Self> {
        // SAFETY: plain factory creation; the arguments outlive the calls.
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let round = d2d.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.0,
                    ..Default::default()
                },
                None,
            )?;
            Ok(Self {
                d2d,
                dwrite: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                round,
                formats: RefCell::default(),
            })
        }
    }

    fn format(&self, style: Text, font: &str) -> Result<IDWriteTextFormat> {
        let spec = style.spec();
        // Segoe UI Variable has separate optical sizes for headings and text.
        let family = match (font, spec.size >= 20.0) {
            (DEFAULT_FONT, true) => "Segoe UI Variable Display",
            (DEFAULT_FONT, false) => "Segoe UI Variable Text",
            (custom, _) => custom,
        };
        let key = (style, family.to_owned());
        if let Some(format) = self.formats.borrow().get(&key) {
            return Ok(format.clone());
        }
        let weight = match spec.weight {
            Weight::Regular => DWRITE_FONT_WEIGHT_NORMAL,
            Weight::Semibold => DWRITE_FONT_WEIGHT_SEMI_BOLD,
        };
        // SAFETY: the strings outlive the call.
        let format = unsafe {
            let format = self.dwrite.CreateTextFormat(
                &HSTRING::from(family),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                spec.size,
                windows::core::w!("en-us"),
            )?;
            format.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, spec.line, spec.line * 0.76)?;
            format
        };
        self.formats.borrow_mut().insert(key, format.clone());
        Ok(format)
    }

    /// Lays out text of any size, for lyrics. Wraps at `width`.
    pub fn block(&self, text: &str, size: f32, width: f32, font: &str, align: Align) -> Result<Block> {
        let family = if font == DEFAULT_FONT { "Segoe UI Variable Display" } else { font };
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: all arguments outlive the calls.
        unsafe {
            let format = self.dwrite.CreateTextFormat(
                &HSTRING::from(family),
                None,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                windows::core::w!("en-us"),
            )?;
            let layout = self.dwrite.CreateTextLayout(&wide, &format, width, 10_000.0)?;
            layout.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, size * 1.28, size * 0.98)?;
            layout.SetTextAlignment(alignment(align))?;
            layout.GetMetrics(&mut metrics)?;
            Ok(Block { layout, width: metrics.widthIncludingTrailingWhitespace, height: metrics.height })
        }
    }

    /// Lays out one line in any weight and width.
    pub fn letters(&self, text: &str, how: &Lettering) -> Result<Block> {
        let mut block = self.wrapped(text, 10_000.0, Align::Left, how, 1.28)?;
        // The room after the last letter would push centred text to the left.
        block.width -= how.spacing;
        Ok(block)
    }

    /// The same with lines that wrap at `width`. A line is `leading` times as high as
    /// the letters.
    pub fn wrapped(
        &self,
        text: &str,
        width: f32,
        align: Align,
        how: &Lettering,
        leading: f32,
    ) -> Result<Block> {
        let family = if how.font == DEFAULT_FONT { "Segoe UI Variable Display" } else { how.font };
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut metrics = DWRITE_TEXT_METRICS::default();
        let stretch = if how.narrow { DWRITE_FONT_STRETCH_CONDENSED } else { DWRITE_FONT_STRETCH_NORMAL };
        // SAFETY: all arguments outlive the calls.
        unsafe {
            let format = self.dwrite.CreateTextFormat(
                &HSTRING::from(family),
                None,
                DWRITE_FONT_WEIGHT(how.weight),
                DWRITE_FONT_STYLE_NORMAL,
                stretch,
                how.size,
                windows::core::w!("en-us"),
            )?;
            let layout = self.dwrite.CreateTextLayout(&wide, &format, width, 10_000.0)?;
            let (line, base) = (how.size * leading, how.size * (0.98 + (leading - 1.28) / 2.0));
            layout.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line, base)?;
            if how.spacing != 0.0 {
                let range = DWRITE_TEXT_RANGE { startPosition: 0, length: wide.len() as u32 };
                layout.cast::<IDWriteTextLayout1>()?.SetCharacterSpacing(0.0, how.spacing, 0.0, range)?;
            }
            if align != Align::Left {
                layout.SetTextAlignment(alignment(align))?;
            }
            layout.GetMetrics(&mut metrics)?;
            Ok(Block { layout, width: metrics.widthIncludingTrailingWhitespace, height: metrics.height })
        }
    }

    fn layout(&self, text: &str, style: Text, font: &str, width: f32) -> Result<IDWriteTextLayout> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let format = self.format(style, font)?;
        // SAFETY: the slice and format are valid for the call.
        unsafe { self.dwrite.CreateTextLayout(&wide, &format, width, 10_000.0) }
    }
}

/// One frame on one render target.
///
/// Drawing calls in Direct2D report errors at `EndDraw`, so the methods here do
/// not return results. Text and path creation can fail early (out of memory);
/// the first such error is kept and returned by [`Canvas::finish`].
pub struct Canvas<'a> {
    target: &'a ID2D1RenderTarget,
    res: &'a Resources,
    brush: ID2D1SolidColorBrush,
    font: RefCell<String>,
    error: RefCell<Option<windows::core::Error>>,
}

impl<'a> Canvas<'a> {
    pub fn begin(target: &'a ID2D1RenderTarget, res: &'a Resources, design: &Design) -> Result<Self> {
        // SAFETY: `target` is a live render target; `finish` pairs with BeginDraw.
        let brush = unsafe {
            let brush = target.CreateSolidColorBrush(&color_f(Color::BLACK), None)?;
            target.BeginDraw();
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            target.SetTransform(&Matrix3x2::identity());
            brush
        };
        Ok(Self { target, res, brush, font: RefCell::new(design.font.clone()), error: RefCell::new(None) })
    }

    pub fn finish(self) -> Result<()> {
        // SAFETY: pairs with BeginDraw in `begin`.
        unsafe { self.target.EndDraw(None, None)? };
        self.error.into_inner().map_or(Ok(()), Err)
    }

    fn keep<T>(&self, result: Result<T>) -> Option<T> {
        result.map_err(|e| self.error.borrow_mut().get_or_insert(e).code()).ok()
    }

    fn paint(&self, color: Color) -> &ID2D1SolidColorBrush {
        // SAFETY: the brush belongs to this target.
        unsafe { self.brush.SetColor(&color_f(color)) };
        &self.brush
    }

    pub fn clear(&self, color: Color) {
        // SAFETY: called between BeginDraw and EndDraw.
        unsafe { self.target.Clear(Some(&color_f(color))) };
    }

    /// Uses another font for everything in `draw`.
    pub fn lettered(&self, font: &str, draw: impl FnOnce()) {
        let before = self.font.replace(font.to_owned());
        draw();
        self.font.replace(before);
    }

    pub fn clipped(&self, rect: Rect, draw: impl FnOnce()) {
        // SAFETY: push and pop are paired here.
        unsafe { self.target.PushAxisAlignedClip(&rect.d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
        draw();
        // SAFETY: as above.
        unsafe { self.target.PopAxisAlignedClip() };
    }

    /// Like [`Self::clipped`], with round corners.
    pub fn masked(&self, rect: Rect, radius: f32, draw: impl FnOnce()) {
        // SAFETY: push and pop are paired; the mask outlives the layer. The struct
        // holds its own reference to the mask, which is let go of at the end.
        unsafe {
            let mask = self.res.d2d.CreateRoundedRectangleGeometry(&rounded(rect, radius));
            let Some(mask) = self.keep(mask) else { return };
            let mut layer = D2D1_LAYER_PARAMETERS {
                contentBounds: rect.d2d(),
                geometricMask: std::mem::ManuallyDrop::new(mask.cast().ok()),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: 1.0,
                ..Default::default()
            };
            self.target.PushLayer(&layer, None);
            draw();
            self.target.PopLayer();
            std::mem::ManuallyDrop::drop(&mut layer.geometricMask);
        }
    }

    /// Runs `draw` and shows all of it together, see-through as one picture.
    pub fn faded(&self, rect: Rect, opacity: f32, draw: impl FnOnce()) {
        if opacity >= 0.995 {
            return draw();
        }
        if opacity <= 0.0 {
            return;
        }
        let layer = D2D1_LAYER_PARAMETERS {
            contentBounds: rect.d2d(),
            maskTransform: Matrix3x2::identity(),
            opacity,
            ..Default::default()
        };
        // SAFETY: push and pop are paired; the layer has no mask to let go of.
        unsafe {
            self.target.PushLayer(&layer, None);
            draw();
            self.target.PopLayer();
        }
    }

    pub fn fill(&self, rect: Rect, radius: f32, color: Color) {
        if color.a == 0 {
            return;
        }
        // SAFETY: called between BeginDraw and EndDraw with a live brush.
        unsafe { self.target.FillRoundedRectangle(&rounded(rect, radius), self.paint(color)) };
    }

    /// An outline that stays inside `rect`.
    pub fn outline(&self, rect: Rect, radius: f32, width: f32, color: Color) {
        if color.a == 0 || width <= 0.0 {
            return;
        }
        let shape = rounded(rect.inset(width / 2.0), (radius - width / 2.0).max(0.0));
        // SAFETY: as in `fill`.
        unsafe { self.target.DrawRoundedRectangle(&shape, self.paint(color), width, None) };
    }

    pub fn circle(&self, x: f32, y: f32, r: f32, color: Color) {
        self.fill(Rect::new(x - r, y - r, r * 2.0, r * 2.0), r, color);
    }

    /// A soft shadow made of stacked rounded rectangles.
    ///
    /// This avoids an offscreen blur: no extra surfaces, no effect graph.
    pub fn shadow(&self, rect: Rect, radius: f32, elevation: Elevation, color: Color) {
        let shadow = elevation.shadow();
        if shadow.strength <= 0.0 {
            return;
        }
        let layers = (shadow.blur / 2.0).clamp(4.0, 14.0) as u32;
        // Stacked layers multiply, so each one gets the matching share.
        let total = (color.opacity() * shadow.strength).min(0.95);
        let each = 1.0 - (1.0 - total).powf(1.0 / layers as f32);
        let tint = Color { a: 255, ..color }.fade(each.max(1.0 / 255.0));
        for layer in 0..layers {
            let spread = shadow.blur * (0.5 - (layer as f32 + 0.5) / layers as f32);
            let grown = rect.inset(-spread);
            let moved = Rect { y: grown.y + shadow.offset_y, ..grown };
            self.fill(moved, (radius + spread).max(0.0), tint);
        }
    }

    pub fn gradient(
        &self,
        rect: Rect,
        radius: f32,
        stops: &[(f32, Color)],
        from: (f32, f32),
        to: (f32, f32),
    ) {
        if let Some(brush) = self.keep(self.gradient_brush(stops, from, to)) {
            // SAFETY: the brush was just created on this target.
            unsafe { self.target.FillRoundedRectangle(&rounded(rect, radius), &brush) };
        }
    }

    fn gradient_brush(
        &self,
        stops: &[(f32, Color)],
        from: (f32, f32),
        to: (f32, f32),
    ) -> Result<ID2D1LinearGradientBrush> {
        let stops: Vec<_> = stops
            .iter()
            .map(|(position, color)| D2D1_GRADIENT_STOP { position: *position, color: color_f(*color) })
            .collect();
        let ends = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: Vector2 { x: from.0, y: from.1 },
            endPoint: Vector2 { x: to.0, y: to.1 },
        };
        // SAFETY: all arguments live across the calls.
        unsafe {
            let stops =
                self.target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            self.target.CreateLinearGradientBrush(&ends, None, &stops)
        }
    }

    /// The default MOCHI wallpaper: a sky with a few distant clouds.
    pub fn scene(&self, rect: Rect, radius: f32, scene: &Scene) {
        let stops = [(0.0, scene.top), (0.55, scene.middle), (1.0, scene.bottom)];
        self.gradient(rect, radius, &stops, (rect.x, rect.y), (rect.x + rect.w * 0.35, rect.bottom()));
        let haze = Color::WHITE.fade(if scene.top.luminance() > 0.3 { 0.28 } else { 0.07 });
        self.clipped(rect, || {
            // Position of the left end, then width, as fractions of the scene.
            for (x, y, w) in [(0.56, 0.20, 0.17), (0.80, 0.78, 0.15), (0.06, 0.82, 0.19)] {
                let width = rect.w * w;
                self.keep(self.distant_cloud(rect.x + rect.w * x, rect.y + rect.h * y, width, haze));
            }
        });
    }

    /// A see-through cloud. Its parts are one geometry, so overlaps do not show.
    pub fn cloud(&self, x: f32, y: f32, w: f32, color: Color) {
        self.keep(self.distant_cloud(x, y, w, color));
    }

    fn distant_cloud(&self, x: f32, y: f32, w: f32, color: Color) -> Result<()> {
        let pill = Rect::new(x, y, w, w * 0.24);
        let puff =
            |cx: f32, r: f32| Rect::new(x + w * (cx - r), y + w * (0.24 - r * 2.0), w * r * 2.0, w * r * 2.0);
        let parts = [(pill, pill.h / 2.0), (puff(0.36, 0.15), w), (puff(0.60, 0.20), w)];
        // SAFETY: all geometry comes from the factory that made this target.
        unsafe {
            let mut geometry = Vec::with_capacity(parts.len());
            for (part, radius) in parts {
                let shape = self.res.d2d.CreateRoundedRectangleGeometry(&rounded(part, radius))?;
                geometry.push(Some(shape.cast::<ID2D1Geometry>()?));
            }
            let cloud = self.res.d2d.CreateGeometryGroup(D2D1_FILL_MODE_WINDING, &geometry)?;
            self.target.FillGeometry(&cloud, self.paint(color), None);
        }
        Ok(())
    }

    pub fn measure(&self, text: &str, style: Text) -> f32 {
        self.metrics(text, style, 10_000.0).0
    }

    /// How tall [`Canvas::paragraph`] would be.
    pub fn text_height(&self, text: &str, style: Text, width: f32) -> f32 {
        self.metrics(text, style, width).1
    }

    fn metrics(&self, text: &str, style: Text, width: f32) -> (f32, f32) {
        let mut metrics = DWRITE_TEXT_METRICS::default();
        let Some(layout) = self.keep(self.res.layout(text, style, &self.font.borrow(), width)) else {
            return (0.0, 0.0);
        };
        // SAFETY: `metrics` is a valid out pointer.
        self.keep(unsafe { layout.GetMetrics(&mut metrics) });
        (metrics.widthIncludingTrailingWhitespace, metrics.height)
    }

    /// One line, vertically centred in `rect` and clipped to it.
    pub fn text(&self, rect: Rect, text: &str, style: Text, color: Color, align: Align) {
        // Something that opens can have less than no room for a moment.
        if rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let Some(layout) = self.keep(self.res.layout(text, style, &self.font.borrow(), rect.w)) else {
            return;
        };
        let origin = Vector2 { x: rect.x, y: rect.y + (rect.h - style.spec().line) / 2.0 };
        // SAFETY: the layout is live; called between BeginDraw and EndDraw.
        unsafe {
            self.keep(layout.SetTextAlignment(alignment(align)));
            self.keep(layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP));
            // Long names end in "…" instead of being cut mid-letter.
            if let Some(dots) = self.keep(self.res.dwrite.CreateEllipsisTrimmingSign(&layout)) {
                let trim = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    ..Default::default()
                };
                self.keep(layout.SetTrimming(&trim, &dots));
            }
            self.target.DrawTextLayout(origin, &layout, self.paint(color), D2D1_DRAW_TEXT_OPTIONS_NONE);
        }
    }

    /// Wrapped text. Returns its height.
    pub fn paragraph(&self, x: f32, y: f32, width: f32, text: &str, style: Text, color: Color) -> f32 {
        let Some(layout) = self.keep(self.res.layout(text, style, &self.font.borrow(), width)) else {
            return 0.0;
        };
        // SAFETY: the layout is live; called between BeginDraw and EndDraw.
        unsafe {
            self.target.DrawTextLayout(
                Vector2 { x, y },
                &layout,
                self.paint(color),
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }
        self.metrics(text, style, width).1
    }

    pub fn block(&self, block: &Block, x: f32, y: f32, color: Color) {
        if color.a == 0 {
            return;
        }
        // SAFETY: the layout is live; called between BeginDraw and EndDraw.
        unsafe {
            self.target.DrawTextLayout(
                Vector2 { x, y },
                &block.layout,
                self.paint(color),
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            );
        }
    }

    /// Text filled with a gradient from one point to another.
    pub fn gradient_block(
        &self,
        block: &Block,
        x: f32,
        y: f32,
        stops: &[(f32, Color)],
        from: (f32, f32),
        to: (f32, f32),
    ) {
        if let Some(brush) = self.keep(self.gradient_brush(stops, from, to)) {
            let at = Vector2 { x, y };
            // SAFETY: the layout and the brush are live; called between BeginDraw and EndDraw.
            unsafe { self.target.DrawTextLayout(at, &block.layout, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE) };
        }
    }

    /// Makes something that can fail, and keeps the error for [`Canvas::finish`].
    pub fn try_make<T>(&self, make: impl FnOnce() -> Result<T>) -> Option<T> {
        self.keep(make())
    }

    /// A picture that can be drawn on this canvas and others of the same device.
    pub fn make_picture(&self, width: u32, height: u32, pixels: &[u8]) -> Option<Picture> {
        self.keep(Picture::new(self.target, width, height, pixels))
    }

    /// Draws once into a picture of the given size, to be shown many times.
    pub fn snapshot(&self, size: (f32, f32), draw: impl FnOnce(&Canvas)) -> Option<Picture> {
        let size = D2D_SIZE_F { width: size.0, height: size.1 };
        // SAFETY: the size is a live local; begin and end are paired on the new target,
        // which belongs to the same device as this one.
        self.keep(unsafe {
            let options = D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE;
            self.target.CreateCompatibleRenderTarget(Some(&size), None, None, options).and_then(|target| {
                let brush = target.CreateSolidColorBrush(&color_f(Color::BLACK), None)?;
                target.BeginDraw();
                target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                target.Clear(None);
                let font = self.font.clone();
                let canvas =
                    Canvas { target: &target, res: self.res, brush, font, error: RefCell::new(None) };
                draw(&canvas);
                canvas.finish()?;
                target.GetBitmap().map(Picture)
            })
        })
    }

    /// Draws a picture over `rect`, cropped to fit, with round corners.
    pub fn picture(&self, picture: &Picture, rect: Rect, radius: f32, opacity: f32) {
        self.part(picture, rect, rect, radius, opacity);
    }

    /// Draws only the part of a picture that lies in `rect`, while all of it would
    /// cover `whole`. This is how a panel shows what is behind it.
    pub fn part(&self, picture: &Picture, whole: Rect, rect: Rect, radius: f32, opacity: f32) {
        let (w, h) = picture.size();
        let scale = (whole.w / w).max(whole.h / h);
        let place = Matrix3x2 {
            m11: scale,
            m12: 0.0,
            m21: 0.0,
            m22: scale,
            m31: whole.x + (whole.w - w * scale) / 2.0,
            m32: whole.y + (whole.h - h * scale) / 2.0,
        };
        // SAFETY: the bitmap was made for this device.
        unsafe {
            let brush = self.target.CreateBitmapBrush(
                &picture.0,
                Some(&D2D1_BITMAP_BRUSH_PROPERTIES {
                    extendModeX: D2D1_EXTEND_MODE_CLAMP,
                    extendModeY: D2D1_EXTEND_MODE_CLAMP,
                    interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                }),
                Some(&D2D1_BRUSH_PROPERTIES { opacity, transform: place }),
            );
            if let Some(brush) = self.keep(brush) {
                self.target.FillRoundedRectangle(&rounded(rect, radius), &brush);
            }
        }
    }

    /// Draws with everything scaled around the point `(x, y)` and then moved.
    pub fn posed(&self, x: f32, y: f32, scale: f32, shift: (f32, f32), draw: impl FnOnce()) {
        self.placed(x * (1.0 - scale) + shift.0, y * (1.0 - scale) + shift.1, scale, draw);
    }

    /// How many pixels there are for one unit here.
    pub fn pixels(&self) -> f32 {
        let (mut place, mut dpi, mut same) = (Matrix3x2::identity(), 96.0, 96.0);
        // SAFETY: valid out pointers.
        unsafe {
            self.target.GetTransform(&mut place);
            self.target.GetDpi(&mut dpi, &mut same);
        }
        place.m11.hypot(place.m12) * dpi / 96.0
    }

    /// Runs `draw` with the origin moved to `(x, y)` and everything scaled.
    pub fn placed(&self, x: f32, y: f32, scale: f32, draw: impl FnOnce()) {
        let mut before = Matrix3x2::identity();
        // SAFETY: `before` is a valid out pointer; the transform is restored below.
        unsafe {
            self.target.GetTransform(&mut before);
            let place = Matrix3x2 { m11: scale, m12: 0.0, m21: 0.0, m22: scale, m31: x, m32: y };
            self.target.SetTransform(&(place * before));
        }
        draw();
        // SAFETY: as above.
        unsafe { self.target.SetTransform(&before) };
    }

    fn path(&self, path: &Path) -> Result<ID2D1PathGeometry> {
        // SAFETY: the sink is closed before the geometry is used.
        unsafe {
            let geometry = self.res.d2d.CreatePathGeometry()?;
            let sink = geometry.Open()?;
            sink.BeginFigure(vec2(path.start), D2D1_FIGURE_BEGIN_FILLED);
            for segment in &path.segments {
                match *segment {
                    Segment::Line(p) => sink.AddLine(vec2(p)),
                    Segment::Curve(a, b, p) => {
                        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                            point1: vec2(a),
                            point2: vec2(b),
                            point3: vec2(p),
                        });
                    }
                }
            }
            sink.EndFigure(if path.closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
            sink.Close()?;
            Ok(geometry)
        }
    }

    /// Fills (`stroke` is `None`) or strokes a shape with any brush.
    fn shape(&self, shape: &Shape, brush: &ID2D1Brush, stroke: Option<f32>) {
        let style = &self.res.round;
        // SAFETY: brushes and geometry belong to this target and factory.
        unsafe {
            match shape {
                Shape::Ellipse { c, rx, ry } => {
                    let ellipse = D2D1_ELLIPSE { point: vec2(*c), radiusX: *rx, radiusY: *ry };
                    match stroke {
                        None => self.target.FillEllipse(&ellipse, brush),
                        Some(width) => self.target.DrawEllipse(&ellipse, brush, width, style),
                    }
                }
                Shape::RoundRect { x, y, w, h, r } => {
                    let shape = rounded(Rect::new(*x, *y, *w, *h), *r);
                    match stroke {
                        None => self.target.FillRoundedRectangle(&shape, brush),
                        Some(width) => self.target.DrawRoundedRectangle(&shape, brush, width, style),
                    }
                }
                Shape::Path(path) => {
                    let Some(geometry) = self.keep(self.path(path)) else { return };
                    match stroke {
                        None => self.target.FillGeometry(&geometry, brush, None),
                        Some(width) => self.target.DrawGeometry(&geometry, brush, width, style),
                    }
                }
            }
        }
    }

    /// A round patch of light that fades out towards its edge.
    pub fn light(&self, x: f32, y: f32, radius: f32, color: Color) {
        self.light_in(&Shape::circle(x, y, radius), (x, y), radius, color);
    }

    /// The same, but only where `shape` is.
    pub fn light_in(&self, shape: &Shape, (x, y): (f32, f32), radius: f32, color: Color) {
        let stops = [(0.0, color), (0.35, color.fade(0.45)), (0.7, color.fade(0.11)), (1.0, color.fade(0.0))];
        let stops = stops.map(|(position, color)| D2D1_GRADIENT_STOP { position, color: color_f(color) });
        let place = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
            center: Vector2 { x, y },
            radiusX: radius,
            radiusY: radius,
            ..Default::default()
        };
        // SAFETY: all arguments live across the calls.
        let brush = unsafe {
            self.target
                .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                .and_then(|stops| self.target.CreateRadialGradientBrush(&place, None, &stops))
        };
        if let Some(brush) = self.keep(brush) {
            self.shape(shape, &brush, None);
        }
    }

    /// Fills a shape with a gradient from one point to another.
    pub fn gradient_shape(&self, shape: &Shape, stops: &[(f32, Color)], from: (f32, f32), to: (f32, f32)) {
        if let Some(brush) = self.keep(self.gradient_brush(stops, from, to)) {
            self.shape(shape, &brush, None);
        }
    }

    /// Like [`Self::stroke_shape`], with a gradient from one point to another.
    pub fn gradient_stroke(
        &self,
        shape: &Shape,
        width: f32,
        stops: &[(f32, Color)],
        from: (f32, f32),
        to: (f32, f32),
    ) {
        if let Some(brush) = self.keep(self.gradient_brush(stops, from, to)) {
            self.shape(shape, &brush, Some(width));
        }
    }

    /// Many upright strips with the same gradient from top to bottom, each with
    /// its own place and opacity. Cheaper than one gradient for each.
    pub fn gradient_strips(&self, stops: &[(f32, Color)], strips: impl Iterator<Item = (Rect, f32)>) {
        let Some(brush) = self.keep(self.gradient_brush(stops, (0.0, 0.0), (0.0, 1.0))) else { return };
        // SAFETY: called between BeginDraw and EndDraw with a live brush.
        unsafe {
            self.target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            for (rect, opacity) in strips {
                brush.SetStartPoint(Vector2 { x: 0.0, y: rect.y });
                brush.SetEndPoint(Vector2 { x: 0.0, y: rect.bottom() });
                brush.SetOpacity(opacity);
                self.target.FillRectangle(&rect.d2d(), &brush);
            }
            self.target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
    }

    /// Runs `draw`, with a soft shadow or glow behind everything it draws.
    pub fn halo(&self, color: Color, blur: f32, draw: impl FnOnce()) {
        let mut draw = Some(draw);
        let mut recorded = || -> Result<()> {
            // SAFETY: the list is closed before it is used, and the old target is
            // put back before anything can return.
            unsafe {
                let context: ID2D1DeviceContext = self.target.cast()?;
                let effect = context.CreateEffect(&CLSID_D2D1Shadow)?;
                let list = context.CreateCommandList()?;
                let before = context.GetTarget()?;
                context.SetTarget(&list);
                if let Some(draw) = draw.take() {
                    draw();
                }
                context.SetTarget(&before);
                list.Close()?;
                effect.SetInput(0, &list, true);
                let rgba = color_f(color);
                let rgba: Vec<u8> =
                    [rgba.r, rgba.g, rgba.b, rgba.a].into_iter().flat_map(f32::to_ne_bytes).collect();
                let any = D2D1_PROPERTY_TYPE_UNKNOWN;
                effect.SetValue(
                    D2D1_SHADOW_PROP_BLUR_STANDARD_DEVIATION.0 as u32,
                    any,
                    &blur.to_ne_bytes(),
                )?;
                effect.SetValue(D2D1_SHADOW_PROP_COLOR.0 as u32, any, &rgba)?;
                let mode = D2D1_INTERPOLATION_MODE_LINEAR;
                // The recording already contains the transform of this canvas.
                let mut transform = Matrix3x2::identity();
                context.GetTransform(&mut transform);
                context.SetTransform(&Matrix3x2::identity());
                let over = D2D1_COMPOSITE_MODE_SOURCE_OVER;
                context.DrawImage(&effect.GetOutput()?, None, None, mode, over);
                context.DrawImage(&list, None, None, mode, over);
                context.SetTransform(&transform);
            }
            Ok(())
        };
        if recorded().is_err()
            && let Some(draw) = draw.take()
        {
            // Without effects the picture is plain, but complete.
            draw();
        }
    }

    /// Turns everything in `draw` around `(x, y)`, clockwise in radians.
    pub fn turned(&self, x: f32, y: f32, angle: f32, draw: impl FnOnce()) {
        let mut before = Matrix3x2::identity();
        let (sin, cos) = angle.sin_cos();
        // SAFETY: `before` is a valid out pointer; the transform is restored below.
        unsafe {
            self.target.GetTransform(&mut before);
            let turn = Matrix3x2 {
                m11: cos,
                m12: sin,
                m21: -sin,
                m22: cos,
                m31: x - x * cos + y * sin,
                m32: y - x * sin - y * cos,
            };
            self.target.SetTransform(&(turn * before));
        }
        draw();
        // SAFETY: as above.
        unsafe { self.target.SetTransform(&before) };
    }

    /// Draws the outline of a shape with round ends.
    pub fn stroke_shape(&self, shape: &Shape, width: f32, color: Color) {
        self.shape(shape, self.paint(color), Some(width));
    }

    pub fn fill_shape(&self, shape: &Shape, color: Color) {
        self.shape(shape, self.paint(color), None);
    }

    /// A line with round ends.
    pub fn line(&self, from: (f32, f32), to: (f32, f32), width: f32, color: Color) {
        let path = Path::start(from.0, from.1).to(to.0, to.1);
        self.shape(&Shape::Path(path), self.paint(color), Some(width));
    }

    /// Part of a ring, clockwise from the top. `part` runs from 0 to 1.
    pub fn ring(&self, x: f32, y: f32, radius: f32, width: f32, part: f32, color: Color) {
        let part = part.clamp(0.0, 1.0);
        if part <= 0.0 {
            return;
        }
        let path = Path::arc(Point(x, y), radius, radius, -90.0, part * 360.0);
        self.shape(&Shape::Path(path), self.paint(color), Some(width));
    }

    /// An icon centred on `(x, y)`. `tint` is the soft fill of the duotone style.
    #[allow(clippy::too_many_arguments)]
    pub fn icon(&self, icon: Icon, x: f32, y: f32, size_dip: f32, ink: Color, tint: Color, style: IconStyle) {
        let scale = size_dip / icons::GRID;
        self.placed(x - size_dip / 2.0, y - size_dip / 2.0, scale, || {
            // Keeps the line the same thickness at every icon size.
            let width = size::ICON_STROKE * (size::ICON / size_dip).max(0.6) * (icons::GRID / size::ICON);
            for stroke in icon.strokes() {
                if stroke.tint && style == IconStyle::Duotone {
                    self.shape(&stroke.shape, self.paint(tint), None);
                }
                self.shape(&stroke.shape, self.paint(ink), Some(width));
            }
        });
    }

    /// Large type with its top-left corner at `(x, y)`. It gets smaller if it would be wider
    /// than `most`. Returns the room it took.
    pub fn sign(&self, text: &str, sign: Sign, (x, y): (f32, f32), most: f32, color: Color) -> Rect {
        let spec = sign.spec();
        let font = self.font.borrow();
        let how = |size: f32| Lettering {
            font: &font,
            size,
            weight: spec.weight,
            narrow: false,
            spacing: spec.spacing * size / spec.size,
        };
        let made = self.try_make(|| {
            let block = self.res.wrapped(text, 10_000.0, Align::Left, &how(spec.size), spec.leading)?;
            if block.width <= most {
                return Ok(block);
            }
            self.res.wrapped(text, 10_000.0, Align::Left, &how(spec.size * most / block.width), spec.leading)
        });
        let Some(block) = made else { return Rect::new(x, y, 0.0, 0.0) };
        self.block(&block, x, y, color);
        Rect::new(x, y, block.width, block.height)
    }

    /// The word MOCHI, `height` DIPs high. With a palette the O is Mochi itself, and
    /// without one it is only the cloud in the colour of the letters. Returns its width.
    pub fn wordmark(
        &self,
        (x, y): (f32, f32),
        height: f32,
        ink: Color,
        mochi: Option<(&MascotPalette, Expression, f32)>,
    ) -> f32 {
        let scale = height / wordmark::HEIGHT;
        let (left, width) = wordmark::CLOUD;
        let part = width / mascot::WIDTH;
        // The base of the cloud stands where the letters stand.
        let top = wordmark::HEIGHT - 88.0 * part;
        self.placed(x, y, scale, || {
            for stroke in wordmark::strokes() {
                self.shape(&stroke, self.paint(ink), Some(wordmark::LINE));
            }
            match mochi {
                Some((palette, face, blink)) => self.mascot(left, top, width, face, blink, palette),
                None => self.placed(left, top, part, || {
                    for blob in mascot::silhouette() {
                        self.shape(&blob, self.paint(ink), None);
                    }
                }),
            }
        });
        wordmark::WIDTH * scale
    }

    /// Mochi, `width` DIPs wide with the top-left corner at `(x, y)`.
    pub fn mascot(
        &self,
        x: f32,
        y: f32,
        width: f32,
        expression: Expression,
        blink: f32,
        palette: &MascotPalette,
    ) {
        self.placed(x, y, width / mascot::WIDTH, || {
            let stops = [(0.0, palette.body_top), (1.0, palette.body_bottom)];
            let Some(body) =
                self.keep(self.gradient_brush(&stops, (0.0, mascot::BODY_TOP), (0.0, mascot::BODY_BOTTOM)))
            else {
                return;
            };
            for part in mascot::figure(expression, blink) {
                match part.ink.color(palette) {
                    None => self.shape(&part.shape, &body, part.stroke),
                    Some(color) => self.shape(&part.shape, self.paint(color), part.stroke),
                }
            }
        });
    }
}

fn alignment(align: Align) -> DWRITE_TEXT_ALIGNMENT {
    match align {
        Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
        Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
        Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
    }
}

fn rounded(rect: Rect, radius: f32) -> D2D1_ROUNDED_RECT {
    let r = radius.min(rect.w / 2.0).min(rect.h / 2.0).max(0.0);
    D2D1_ROUNDED_RECT { rect: rect.d2d(), radiusX: r, radiusY: r }
}
