//! The shapes of letters, to give them thickness.

use std::ffi::c_void;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use windows::Win32::Foundation::E_NOTIMPL;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::core::{BOOL, IUnknown, Interface, Ref, Result, implement};
use windows_numerics::{Matrix3x2, Vector2};

use crate::solid::Solid;
use crate::{Block, Resources};

/// Only one thread ever uses these lists, but COM asks for something that several could.
fn held<T>(list: &Mutex<T>) -> MutexGuard<'_, T> {
    list.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Collects the outline of every letter of a layout. Layouts choose other fonts for
/// letters that the first one does not have, so this works for all scripts.
#[implement(IDWriteTextRenderer)]
struct Letters {
    d2d: ID2D1Factory,
    shapes: Arc<Mutex<Vec<ID2D1Geometry>>>,
}

impl IDWritePixelSnapping_Impl for Letters_Impl {
    fn IsPixelSnappingDisabled(&self, _: *const c_void) -> Result<BOOL> {
        Ok(true.into())
    }

    fn GetCurrentTransform(&self, _: *const c_void, transform: *mut DWRITE_MATRIX) -> Result<()> {
        // SAFETY: DirectWrite gives a valid place for the answer.
        unsafe { *transform = DWRITE_MATRIX { m11: 1.0, m22: 1.0, ..Default::default() } };
        Ok(())
    }

    fn GetPixelsPerDip(&self, _: *const c_void) -> Result<f32> {
        Ok(1.0)
    }
}

impl IDWriteTextRenderer_Impl for Letters_Impl {
    fn DrawGlyphRun(
        &self,
        _: *const c_void,
        x: f32,
        y: f32,
        _: DWRITE_MEASURING_MODE,
        run: *const DWRITE_GLYPH_RUN,
        _: *const DWRITE_GLYPH_RUN_DESCRIPTION,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        // SAFETY: the run and its arrays are valid during this call, as DirectWrite
        // promises. The sink is closed before the shape is used.
        unsafe {
            let run = &*run;
            let Some(face) = run.fontFace.as_ref() else { return Ok(()) };
            let shape = self.d2d.CreatePathGeometry()?;
            let sink = shape.Open()?;
            face.GetGlyphRunOutline(
                run.fontEmSize,
                run.glyphIndices,
                (!run.glyphAdvances.is_null()).then_some(run.glyphAdvances),
                (!run.glyphOffsets.is_null()).then_some(run.glyphOffsets),
                run.glyphCount,
                run.isSideways.as_bool(),
                run.bidiLevel % 2 == 1,
                &sink,
            )?;
            sink.Close()?;
            let place = Matrix3x2 { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, m31: x, m32: y };
            let placed = self.d2d.CreateTransformedGeometry(&shape, &place)?;
            held(&self.shapes).push(placed.cast()?);
        }
        Ok(())
    }

    fn DrawUnderline(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: *const DWRITE_UNDERLINE,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn DrawStrikethrough(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: *const DWRITE_STRIKETHROUGH,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn DrawInlineObject(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: Ref<IDWriteInlineObject>,
        _: BOOL,
        _: BOOL,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}

#[implement(ID2D1TessellationSink)]
struct Faces(Arc<Mutex<Vec<[f32; 2]>>>);

impl ID2D1TessellationSink_Impl for Faces_Impl {
    fn AddTriangles(&self, triangles: *const D2D1_TRIANGLE, count: u32) {
        // SAFETY: Direct2D gives as many triangles as it says.
        let triangles = unsafe { std::slice::from_raw_parts(triangles, count as usize) };
        let points = triangles.iter().flat_map(|t| [t.point1, t.point2, t.point3]);
        held(&self.0).extend(points.map(|p| [p.x, p.y]));
    }

    fn Close(&self) -> Result<()> {
        Ok(())
    }
}

#[implement(ID2D1SimplifiedGeometrySink)]
struct Lines(Arc<Mutex<Vec<Vec<[f32; 2]>>>>);

impl ID2D1SimplifiedGeometrySink_Impl for Lines_Impl {
    fn SetFillMode(&self, _: D2D1_FILL_MODE) {}

    fn SetSegmentFlags(&self, _: D2D1_PATH_SEGMENT) {}

    fn BeginFigure(&self, start: &Vector2, _: D2D1_FIGURE_BEGIN) {
        held(&self.0).push(vec![[start.x, start.y]]);
    }

    fn AddLines(&self, points: *const Vector2, count: u32) {
        // SAFETY: Direct2D gives as many points as it says.
        let points = unsafe { std::slice::from_raw_parts(points, count as usize) };
        if let Some(line) = held(&self.0).last_mut() {
            line.extend(points.iter().map(|p| [p.x, p.y]));
        }
    }

    fn AddBeziers(&self, _: *const D2D1_BEZIER_SEGMENT, _: u32) {}

    fn EndFigure(&self, _: D2D1_FIGURE_END) {}

    fn Close(&self) -> Result<()> {
        Ok(())
    }
}

impl Resources {
    /// Laid-out text as a body. One unit is one DIP of the layout; the middle of the text
    /// is at 0, y points up. `depth` and `edge` are in the same units.
    pub fn solid(&self, block: &Block, depth: f32, edge: f32) -> Result<Solid> {
        let shapes = Arc::new(Mutex::new(Vec::new()));
        let letters: IDWriteTextRenderer = Letters { d2d: self.d2d.clone(), shapes: shapes.clone() }.into();
        // SAFETY: all objects are live during the calls, and sinks are closed before the
        // shapes are used.
        unsafe {
            block.layout.Draw(None, &letters, 0.0, 0.0)?;
            let shapes: Vec<_> = held(&shapes).iter().cloned().map(Some).collect();
            if shapes.is_empty() {
                return Ok(Solid::default());
            }
            let all = self.d2d.CreateGeometryGroup(D2D1_FILL_MODE_WINDING, &shapes)?;
            // Letters that overlap become one shape, and every line runs the same way around.
            let whole = self.d2d.CreatePathGeometry()?;
            let sink = whole.Open()?;
            // About a hundredth of a letter's height is not seen as a corner.
            let fine = (block.height * 0.004).clamp(0.02, 0.4);
            all.Outline(None, fine, &sink)?;
            sink.Close()?;
            let flip = Matrix3x2 {
                m11: 1.0,
                m12: 0.0,
                m21: 0.0,
                m22: -1.0,
                m31: -block.width / 2.0,
                m32: block.height / 2.0,
            };
            let (faces, lines) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())));
            let sink: ID2D1TessellationSink = Faces(faces.clone()).into();
            whole.Tessellate(Some(&flip), fine, &sink)?;
            let sink: ID2D1SimplifiedGeometrySink = Lines(lines.clone()).into();
            whole.Simplify(D2D1_GEOMETRY_SIMPLIFICATION_OPTION_LINES, Some(&flip), fine, &sink)?;
            for line in held(&lines).iter_mut() {
                // The same point twice has no direction.
                line.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-3);
                if line.len() > 1 {
                    let (first, last) = (line[0], line[line.len() - 1]);
                    if (first[0] - last[0]).hypot(first[1] - last[1]) < 1e-3 {
                        line.pop();
                    }
                }
            }
            Ok(Solid::extruded(&held(&faces), &held(&lines), depth, edge))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Align, Lettering};

    #[test]
    fn letters_of_any_script_become_bodies() {
        let res = Resources::new().expect("graphics");
        let how = Lettering { font: "Segoe UI", size: 100.0, weight: 700, narrow: false, spacing: 0.0 };
        for text in ["Boo 8", "\u{4f60}\u{597d}", "\u{0633}\u{0644}\u{0627}\u{0645}", "\u{0928}\u{092e}"] {
            let block = res.wrapped(text, 900.0, Align::Left, &how, 1.0).expect("text");
            let body = res.solid(&block, 20.0, 1.0).expect("a body");
            assert!(body.triangles.len() > 100, "{text}");
            let (low, high) = body.bounds();
            assert!((high[2] - low[2] - 20.0).abs() < 0.01 && high[0] - low[0] > 40.0, "{text}");
            // About in the middle, and nothing is out of all measure.
            assert!(low[0].abs() < 600.0 && high[1].abs() < 200.0, "{text}: {low:?} {high:?}");
        }
        let nothing = res.wrapped(" ", 900.0, Align::Left, &how, 1.0).expect("text");
        assert!(res.solid(&nothing, 20.0, 1.0).expect("nothing").is_empty());
    }
}
