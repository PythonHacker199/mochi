//! Turns a cover into a soft backdrop that white text is readable on.

use mochi_design::Color;

use crate::apps::Pixels;

const CELLS: usize = 5;
const SIDE: usize = 96;
/// More than the 4.5 that text needs, because quiet lines are see-through.
const CONTRAST: f32 = 7.5;

/// A small blurred picture in the cover's colours, as premultiplied BGRA.
///
/// This gives the look of a large blur for almost no work: average the cover
/// into a few cells, then blend between them.
pub fn backdrop(cover: &Pixels) -> Pixels {
    let cells = cells(cover);
    let mut data = Vec::with_capacity(SIDE * SIDE * 4);
    let along = |v: usize| {
        let at = v as f32 / (SIDE - 1) as f32 * (CELLS - 1) as f32;
        let cell = (at as usize).min(CELLS - 2);
        let t = at - cell as f32;
        (cell, t * t * (3.0 - 2.0 * t))
    };
    for y in 0..SIDE {
        let (row, down) = along(y);
        for x in 0..SIDE {
            let (column, across) = along(x);
            let at = |r: usize, c: usize| cells[r * CELLS + c];
            let top = mix(at(row, column), at(row, column + 1), across);
            let bottom = mix(at(row + 1, column), at(row + 1, column + 1), across);
            // A fine pattern of half steps hides the bands that 8 bits would show.
            let grain = [0.1, 0.6, 0.85, 0.35][(y % 2) * 2 + x % 2];
            let [r, g, b] = mix(top, bottom, down).map(|v| (v + grain) as u8);
            data.extend([b, g, r, 255]);
        }
    }
    Pixels { width: SIDE as u32, height: SIDE as u32, data }
}

/// Red, green and blue, 0 to 255, with room for fractions.
type Tone = [f32; 3];

fn mix(a: Tone, b: Tone, t: f32) -> Tone {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn cells(cover: &Pixels) -> Vec<Tone> {
    let (w, h) = (cover.width as usize, cover.height as usize);
    let mut sums = vec![[0.0f32; 4]; CELLS * CELLS];
    let mut all = [0.0f32; 4];
    for (index, pixel) in cover.data.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (index % w, index / w);
        let [r, g, b] = [pixel[2], pixel[1], pixel[0]].map(f32::from);
        // Vivid pixels count for more, or everything averages to brown.
        let weight = 8.0 + r.max(g).max(b) - r.min(g).min(b);
        for sum in [&mut sums[(y * CELLS / h) * CELLS + x * CELLS / w], &mut all] {
            for (total, value) in sum.iter_mut().zip([r, g, b, 1.0]) {
                *total += value * weight;
            }
        }
    }
    let average = |sum: [f32; 4]| -> Tone { std::array::from_fn(|i| sum[i] / sum[3].max(1.0)) };
    // A share of the main colour in every cell keeps the whole in one mood.
    let main = average(all);
    sums.into_iter().map(|sum| calm(mix(average(sum), main, 0.4))).collect()
}

/// More vivid, then dark enough for white text. Darkening keeps the hue.
fn calm(tone: Tone) -> Tone {
    let grey = tone.iter().sum::<f32>() / 3.0;
    let mut vivid = tone.map(|v| (grey + (v - grey) * 1.7).clamp(0.0, 255.0));
    if let [r, g, b] = &mut vivid
        && *r >= *g
        && *g > *b
    {
        // Dark yellow looks olive. Leaning it towards red keeps it warm.
        *g = *b + (*g - *b) * 0.45;
    }
    (0..50)
        .map(|step| mix(vivid, [8.0, 8.0, 14.0], step as f32 / 49.0))
        .find(|tone| {
            let [r, g, b] = tone.map(|v| (v + 1.0) as u8);
            Color::WHITE.contrast(Color::rgb(r, g, b)) >= CONTRAST
        })
        .unwrap_or([8.0, 8.0, 14.0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn white_text_is_readable_on_any_cover() {
        for (width, height) in [(1u32, 1u32), (3, 200), (64, 64)] {
            for kind in 0..4u32 {
                let data = (0..width * height)
                    .flat_map(|i| match kind {
                        0 => [255, 255, 255, 255],
                        1 => [0, 255, 255, 255],
                        2 => [(i * 7) as u8, (i * 13) as u8, (i * 29) as u8, 255],
                        _ => [0, 0, 0, 0],
                    })
                    .collect();
                let soft = backdrop(&Pixels { width, height, data });
                for p in soft.data.as_chunks::<4>().0.iter() {
                    let ratio = Color::WHITE.contrast(Color::rgb(p[2], p[1], p[0]));
                    assert!(ratio >= CONTRAST - 0.3, "{width}x{height} kind {kind}: {ratio}");
                }
            }
        }
    }
}
